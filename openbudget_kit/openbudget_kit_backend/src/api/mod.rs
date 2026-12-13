mod archive;
mod cards;
mod recurring;
static FISCAL: std::sync::LazyLock<V> = std::sync::LazyLock::new(|| {
	serde_json::from_str(include_str!("fiscal.json")).expect("fiscal defaults")
});
mod business;
mod evidence;
mod forecast;
mod goals;
mod projects;
#[cfg(test)]
pub(crate) use guide::supports;
// One transaction per command. Both app and agent calls enter through execute.
// Resolve the book from the persisted parent before accepting any child IDs.
mod budget;
mod guide;
mod identity;
mod imports;
mod ledger;
mod rates;
mod register;
mod reports;
mod sharing;

use axum::{
	Json, Router,
	extract::{Path, State},
	http::StatusCode,
	routing::post,
};
use chrono::{Datelike, NaiveDate, Utc};
use leptoskit_auth::{Auth, SignedIn};
use leptoskit_db::{Connection, Db, Read, Statement, Tx, Value as Sql};
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::Arc;
use uuid::Uuid;

type Result<T> = std::result::Result<T, StatusCode>;
const INVALID: StatusCode = StatusCode::BAD_REQUEST;
const DENIED: StatusCode = StatusCode::FORBIDDEN;
const MISSING: StatusCode = StatusCode::NOT_FOUND;
const CONFLICT: StatusCode = StatusCode::CONFLICT;
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const UNSUPPORTED: StatusCode = StatusCode::NOT_IMPLEMENTED;
fn text(v: &V) -> Result<&str> {
	v.as_str().filter(|s| !s.trim().is_empty()).ok_or(INVALID)
}
fn id(v: &V) -> Result<Uuid> {
	text(v)?.parse().map_err(|_| INVALID)
}
fn safe(n: i128) -> Result<i64> {
	if n.unsigned_abs() > openbudget_money::MAX_SAFE_MINOR as u128 {
		return Err(INVALID);
	}
	Ok(n as i64)
}
fn amount(v: &V) -> Result<i64> {
	safe(v.as_i64().ok_or(INVALID)? as i128)
}
fn date(v: &V) -> Result<NaiveDate> {
	let s = text(v)?;
	if s.len() > 10 && !s.ends_with("T00:00:00.000Z") && !s.ends_with("T00:00:00Z") {
		return Err(INVALID);
	}
	s.get(..10).ok_or(INVALID)?.parse().map_err(|_| INVALID)
}
fn name(v: &V) -> Result<&str> {
	let s = text(v)?.trim();
	if s.chars().count() > 160 {
		return Err(INVALID);
	}
	Ok(s)
}
fn now() -> String {
	Utc::now().to_rfc3339()
}
fn hash(s: &str) -> String {
	format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn stmt(sql: &str, args: Vec<Sql>) -> Statement {
	Statement {
		sql: sql.into(),
		args,
	}
}
fn decode(s: &Sql) -> Result<V> {
	if let Sql::Text(s) = s {
		serde_json::from_str(s).map_err(|_| INTERNAL)
	} else {
		Err(INTERNAL)
	}
}
fn string(s: &Sql) -> Result<&str> {
	if let Sql::Text(s) = s {
		Ok(s)
	} else {
		Err(INTERNAL)
	}
}
async fn rows(tx: &Tx, sql: &str, args: Vec<Sql>) -> Result<Vec<Vec<Sql>>> {
	tx.fetch(stmt(sql, args)).await.map_err(|_| INTERNAL)
}
async fn write(tx: &Tx, sql: &str, args: Vec<Sql>) -> Result<()> {
	tx.execute(stmt(sql, args)).await.map_err(|_| INTERNAL)?;
	Ok(())
}

#[derive(Clone)]
pub struct Store {
	db: Db,
}
pub async fn router() -> std::result::Result<Router, Box<dyn std::error::Error>> {
	let url = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is required")?;
	if !url.starts_with("postgresql://") && !url.starts_with("postgres://") {
		return Err("invalid DATABASE_URL".into());
	}
	let db = Db::connect(&url)
		.await
		.map_err(|_| "invalid DATABASE_URL or unreachable database")?;
	let config = leptoskit_config::LeptoskitConfig::from_toml(
		include_str!("../../../leptoskit.toml"),
		std::path::Path::new("openbudget_kit"),
	)?;
	let auth = Auth::from_config(&db, &config)?.build()?;
	db.migrate_startup(
		openbudget_kit_db::MIGRATIONS,
		Some(include_str!(
			"../../../migrations/20261213T141704_financial_reference/schema.json"
		)),
	)
	.await?;
	let store = Store { db };
	let settings = crate::mcp::McpSettings::from_env()?;
	let mcp = crate::mcp::Mcp::new(&settings, Arc::new(store.clone()))?;
	let mut api = Router::new();
	for service in [
		"entity",
		"budget",
		"account",
		"transaction",
		"envelope",
		"category",
		"envelopeGoal",
		"goal",
		"payee",
		"agent",
		"privateAi",
		"agentToken",
		"agentOAuth",
		"agentView",
		"ledger",
		"dataImport",
		"report",
		"member",
		"recurringTransaction",
		"project",
		"settings",
		"fxRate",
		"institution",
		"receipt",
		"document",
		"invoice",
		"tax",
		"transactionRule",
		"imagine",
		"wallet",
		"notice",
		"purchase",
	] {
		api = api.route(
			&format!("/{service}/{{method}}"),
			post(
				move |State(store): State<Store>,
				      me: SignedIn,
				      Path(method): Path<String>,
				      Json(args): Json<V>| async move {
					store
						.execute(me.account.uuid(), service, &method, args)
						.await
						.map(Json)
				},
			),
		);
	}
	Ok(api
		.with_state(store.clone())
		.merge(evidence::downloads(store))
		.merge(identity::routes(auth.clone()))
		.merge(auth.router())
		.layer(auth.layer())
		.merge(mcp.router()))
}

fn current_month(details: &V) -> Result<i32> {
	let zone: chrono_tz::Tz = text(&details["timeZone"])?.parse().map_err(|_| INVALID)?;
	let d = Utc::now().with_timezone(&zone);
	Ok(d.year() * 100 + d.month() as i32)
}

const BOOKS: &str = "SELECT b.id,b.details, CASE WHEN b.owner_id=$1 THEN 'owner' ELSE m.role END
 FROM books b LEFT JOIN memberships m ON m.book_id=b.id AND m.account_id=$1
 WHERE (b.owner_id=$1 OR m.account_id IS NOT NULL)";

impl Store {
	async fn execute(&self, user: Uuid, service: &str, method: &str, args: V) -> Result<V> {
		let tx = self.db.begin().await.map_err(|_| INTERNAL)?;
		let result = self.command(&tx, user, service, method, &args).await?;
		tx.commit().await.map_err(|_| INTERNAL)?;
		Ok(result)
	}
	async fn command(&self, tx: &Tx, user: Uuid, s: &str, m: &str, a: &V) -> Result<V> {
		if s == "wallet" {
			match m {
				"supportedNetworks" => return Ok(json!([])),
				"list"
				| "getForAccount"
				| "listHoldings"
				| "listTransactions"
				| "listTaxYearSummaries" => {}
				_ => return Err(UNSUPPORTED),
			}
		}
		if s == "agent" && m == "usageHistory" {
			return archive::usage(tx, user, a).await;
		}
		if s == "fxRate" {
			return rates::exchange(tx, m, a).await;
		}
		if s == "institution" && m == "list" {
			return rates::institutions(tx, a).await;
		}
		if s == "settings" {
			return business::settings(tx, user, m, a).await;
		}
		if s == "agent" && m == "chatComplete" {
			let personal = rows(
				tx,
				"SELECT payload FROM personal_records WHERE account_id=$1 AND kind='settings' FOR SHARE",
				vec![Sql::Uuid(user)],
			)
			.await?;
			for row in personal {
				// The private relay is unavailable. Never forward a private turn.
				if decode(&row[0])?["privateGuide"] != false {
					return Err(UNSUPPORTED);
				}
			}
		}
		if s == "privateAi" {
			// This deployment has no attested relay. Never downgrade a private request to chat.
			return if m == "status" {
				Ok(
					json!({"available":false,"entitled":false,"enabled":false,"models":[],"maxOutputTokens":0,"relayPath":"/private-ai"}),
				)
			} else {
				Err(UNSUPPORTED)
			};
		}
		if matches!(s, "agentToken" | "agentOAuth") {
			return guide::connections(tx, user, m, a).await;
		}
		if s == "member" && matches!(m, "acceptInvite" | "previewInvite") {
			return sharing::join(tx, user, m, a).await;
		}
		if s == "entity" && m == "create" {
			let key = Uuid::new_v4();
			let currency = text(&a["baseCurrencyCode"])?;
			if openbudget_money::currency_for_code(currency).is_none()
				|| !matches!(text(&a["kind"])?, "individual" | "company" | "soleTrader")
				|| text(&a["countryCode"])?.len() != 2
				|| !a["linkedPersonalEntityId"].is_null()
			{
				return Err(INVALID);
			}
			let defaults: &V = &FISCAL[text(&a["countryCode"])?];
			let (mut end_month, mut end_day) = (12, 31);
			if a["kind"] == "company" {
				let f = &defaults["companyYearEndDefault"];
				end_month = f["month"].as_u64().unwrap_or(12);
				end_day = f["day"].as_u64().unwrap_or(31);
			} else if defaults["individualTaxYear"]["calendar"] == "gregorian" {
				let f = &defaults["individualTaxYear"];
				let d = NaiveDate::from_ymd_opt(
					2025,
					amount(&f["startMonth"])? as u32,
					amount(&f["startDay"])? as u32,
				)
				.ok_or(INVALID)?
				.pred_opt()
				.ok_or(INVALID)?;
				end_month = d.month() as u64;
				end_day = d.day() as u64;
			}
			let month = a["fiscalYearEndMonth"].as_u64().unwrap_or(end_month);
			let day = a["fiscalYearEndDay"].as_u64().unwrap_or(end_day);
			if month > 12
				|| day > 31 || NaiveDate::from_ymd_opt(2024, month as u32, day as u32).is_none()
			{
				return Err(INVALID);
			}
			let data = json!({"id":key,"ownerId":user,"name":name(&a["name"])?,"kind":a["kind"],"countryCode":a["countryCode"],"baseCurrencyCode":currency,"timeZone":a["timeZone"],"accountingMode":"envelope","fiscalYearEndMonth":month,"fiscalYearEndDay":day,"includeInNetWorth":true,"sortOrder":0,"createdAt":now(),"updatedAt":now()});
			current_month(&data)?;
			write(
				tx,
				"INSERT INTO books(id,owner_id,details) VALUES($1,$2,$3)",
				vec![Sql::Uuid(key), Sql::Uuid(user), Sql::Text(data.to_string())],
			)
			.await?;
			return Ok(data);
		}
		if s == "entity" && matches!(m, "list" | "listSummaries")
			|| s == "account" && m == "listAll"
		{
			let mut result = vec![];
			for r in rows(tx, &format!("{BOOKS} ORDER BY b.id"), vec![Sql::Uuid(user)]).await? {
				let entity = decode(&r[1])?;
				if !entity["archivedAt"].is_null() && a["includeArchived"] != true {
					continue;
				}
				if m == "listAll" {
					for row in rows(
						tx,
						"SELECT payload FROM entries WHERE book_id=$1 AND kind='account'",
						vec![r[0].clone()],
					)
					.await?
					{
						result.push(decode(&row[0])?)
					}
				} else if m == "listSummaries" {
					result.push(
						json!({"entity":entity,"role":string(&r[2])?,"month":current_month(&entity)?}),
					)
				} else {
					result.push(entity)
				}
			}
			return Ok(result.into());
		}
		let key = if s == "report" && !a["entityIds"].is_null() {
			let ids = a["entityIds"].as_array().ok_or(INVALID)?;
			if ids.len() != 1 {
				return Err(UNSUPPORTED);
			}
			id(&ids[0])?
		} else if let Some(k) = a.get("entityId").or_else(|| a["query"].get("entityId")) {
			id(k)?
		} else {
			let child = [
				"walletId",
				"valuationId",
				"invoiceId",
				"ruleId",
				"templateId",
				"noticeId",
				"recurringTransactionId",
				"recurringId",
				"transactionId",
				"journalId",
				"importId",
				"proposalId",
				"conversationId",
				"inviteId",
				"viewId",
				"accountId",
				"envelopeId",
				"categoryId",
				"goalId",
				"payeeId",
				"fromAccountId",
			]
			.iter()
			.find_map(|k| {
				a.get(k)
					.or_else(|| a["input"].get(k))
					.filter(|v| !v.is_null())
			})
			.unwrap_or(&a["transactionIds"][0]);
			let r = rows(
				tx,
				"SELECT book_id FROM entries WHERE id=$1",
				vec![Sql::Uuid(id(child)?)],
			)
			.await?;
			match r.first().and_then(|v| v.first()) {
				Some(Sql::Uuid(k)) => *k,
				_ => return Err(MISSING),
			}
		};
		// Lock before checking membership. Role changes and all writes use the same lock.
		rows(
			tx,
			"SELECT id FROM books WHERE id=$1 FOR UPDATE",
			vec![Sql::Uuid(key)],
		)
		.await?;
		let result = rows(
			tx,
			&format!("{BOOKS} AND b.id=$2"),
			vec![Sql::Uuid(user), Sql::Uuid(key)],
		)
		.await?;
		let row = result.first().ok_or(MISSING)?;
		let mut book = Book {
			key,
			user,
			role: string(&row[2])?.into(),
			details: decode(&row[1])?,
			rates: rates::Rates::default(),
			records: BTreeMap::new(),
		};
		for r in rows(
			tx,
			"SELECT id,kind,payload FROM entries WHERE book_id=$1 ORDER BY id",
			vec![Sql::Uuid(key)],
		)
		.await?
		{
			let Sql::Uuid(k) = r[0] else {
				return Err(INTERNAL);
			};
			book.records
				.insert(k, (string(&r[1])?.to_owned(), decode(&r[2])?));
		}
		book.rates = book.load_rates(tx, s, m, a).await?;
		let prev = book.records.clone();
		let details = book.details.clone();
		let reply = match s {
			"wallet" => book.archive(m, a)?,
			"project" if m == "forecast" => book.project_endpoint(a)?,
			"receipt" => book.receipts(tx, m, a).await?,
			"document" => book.documents(m, a)?,
			"invoice" => book.invoices(m, a)?,
			"transactionRule" => book.rule(m, a)?,
			"tax" if m == "getProfile" => {
				book.list("taxProfile").next().cloned().unwrap_or_default()
			}
			"imagine" if m == "list" => {
				let mut views = book.list("scenario").collect::<Vec<_>>();
				views.sort_by_key(|v| std::cmp::Reverse(v["updatedAt"].as_str()));
				json!(views)
			}
			"member" => book.members(tx, m, a).await?,
			"agent" | "agentView" => book.agent(s, m, a).await?,
			"goal" => book.goals(m, a)?,
			"ledger" => book.ledger(m, a)?,
			"recurringTransaction" => book.recurring(m, a)?,
			"transaction" | "account" | "payee" => book.register(s, m, a)?,
			"dataImport" => book.import(m, a)?,
			_ => book.plan(s, m, a)?,
		};
		if !details["archivedAt"].is_null()
			&& (book.records != prev || book.details != details)
			&& !(s == "entity" && m == "unarchive")
		{
			return Err(CONFLICT);
		}
		// Check the persisted date as well as the proposed one. Import, transfers,
		// recurring jobs, deletes and reconciliations all share this commit path.
		// Archived balances are tied to the verified holding set. Also guard
		// indirect writes through generic account and valuation commands.
		for wallet in prev
			.values()
			.filter(|(kind, _)| kind == "wallet")
			.map(|(_, v)| v)
		{
			let account = id(&wallet["accountId"])?;
			if prev.get(&account) != book.records.get(&account) {
				return Err(CONFLICT);
			}
		}
		for (key, (kind, t)) in &prev {
			if kind == "transaction" && prev.get(key) != book.records.get(key) {
				book.unlocked(date(&t["date"])?)?;
				if book.list("invoice").any(|i| {
					i["payments"]
						.as_array()
						.is_some_and(|p| p.iter().any(|v| v["transactionId"] == t["id"]))
				}) {
					return Err(CONFLICT);
				}
				if book
					.list("journal")
					.any(|j| j["status"] == "posted" && j["sourceTransactionId"] == t["id"])
				{
					return Err(CONFLICT);
				}
			}
		}
		for (key, (kind, t)) in &book.records {
			if kind == "transaction" && prev.get(key) != book.records.get(key) {
				book.unlocked(date(&t["date"])?)?;
			}
			if kind == "account"
				&& !t["institutionId"].is_null()
				&& prev.get(key) != book.records.get(key)
				&& rows(
					tx,
					"SELECT id FROM institutions WHERE id=$1 FOR SHARE",
					vec![Sql::Uuid(id(&t["institutionId"])?)],
				)
				.await?
				.is_empty()
			{
				return Err(MISSING);
			}
		}
		if book.details != details {
			write(
				tx,
				"UPDATE books SET details=$1 WHERE id=$2",
				vec![Sql::Text(book.details.to_string()), Sql::Uuid(key)],
			)
			.await?;
		}
		for k in prev.keys().filter(|k| !book.records.contains_key(k)) {
			write(
				tx,
				"DELETE FROM entries WHERE book_id=$1 AND id=$2",
				vec![Sql::Uuid(key), Sql::Uuid(*k)],
			)
			.await?;
		}
		for (k, (kind, v)) in book.records.iter().filter(|(k, v)| prev.get(k) != Some(*v)) {
			let sql = if prev.contains_key(k) {
				"UPDATE entries SET payload=$4 WHERE id=$1 AND book_id=$2 AND kind=$3"
			} else {
				"INSERT INTO entries(id,book_id,kind,payload) VALUES($1,$2,$3,$4)"
			};
			write(
				tx,
				sql,
				vec![
					Sql::Uuid(*k),
					Sql::Uuid(key),
					Sql::Text(kind.clone()),
					Sql::Text(v.to_string()),
				],
			)
			.await?;
		}
		Ok(reply)
	}
}

struct Book {
	key: Uuid,
	user: Uuid,
	role: String,
	details: V,
	rates: rates::Rates,
	records: BTreeMap<Uuid, (String, V)>,
}
impl Book {
	fn editor(&self) -> Result<()> {
		if matches!(self.role.as_str(), "owner" | "admin" | "editor") {
			Ok(())
		} else {
			Err(DENIED)
		}
	}
	fn list<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a V> {
		self.records
			.values()
			.filter(move |(k, _)| k == kind)
			.map(|(_, v)| v)
	}
	fn get(&self, kind: &str, key: &V) -> Result<&V> {
		self.records
			.get(&id(key)?)
			.filter(|(k, _)| k == kind)
			.map(|(_, v)| v)
			.ok_or(MISSING)
	}
	fn put(&mut self, kind: &str, mut data: V) -> Result<V> {
		let key = if data["id"].is_null() {
			Uuid::new_v4()
		} else {
			self.get(kind, &data["id"])?;
			id(&data["id"])?
		};
		data["id"] = json!(key);
		data["entityId"] = json!(self.key);
		if data["createdAt"].is_null() {
			data["createdAt"] = now().into()
		}
		data["updatedAt"] = now().into();
		self.records.insert(key, (kind.to_owned(), data.clone()));
		Ok(data)
	}
	fn remove(&mut self, kind: &str, key: &V) -> Result<V> {
		self.get(kind, key)?;
		// Referenced evidence and imported source identities must remain resolvable.
		if self
			.list("documentLink")
			.any(|v| v["accountId"] == *key || v["transactionId"] == *key)
			|| self.list("valuation").any(|v| v["accountId"] == *key)
			|| self.list("receipt").any(|v| v["journalId"] == *key)
			|| self.list("invoice").any(|v| {
				v["payments"]
					.as_array()
					.is_some_and(|rows| rows.iter().any(|p| p["transactionId"] == *key))
			}) || self
			.list("rule")
			.any(|v| v["envelopeId"] == *key || v["payeeId"] == *key)
			|| self.list("importLink").any(|v| v["targetId"] == *key)
			|| self.list("proposal").any(|v| v["conversationId"] == *key)
		{
			return Err(CONFLICT);
		}
		self.records.remove(&id(key)?);
		Ok(V::Null)
	}
}
