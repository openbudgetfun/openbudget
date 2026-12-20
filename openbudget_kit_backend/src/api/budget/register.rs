//! The authenticated register. Discover ownership before acquiring a connection
//! (SQLite may have only one), then recheck access inside the write transaction.
mod catalogue;
mod fx;
mod parties;
mod query;
mod statements;
#[cfg(test)]
mod tests;
mod transfers;
mod writer;

use super::*;
use chrono::Datelike;
use chrono::Days;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::FxRate;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Transfer;
use openbudget_db::Tx;
use openbudget_money::MAX_SAFE_MINOR;
use std::collections::HashSet;
use std::sync::LazyLock;
use tokio::sync::broadcast;

type Result<T> = std::result::Result<T, ApiError>;
type Day = DateTime<Utc>;
type User = Id<AuthAccount>;
type Book = Id<Entity>;
type Bank = Id<Account>;
type Tid = Id<Transaction>;

fn full_header(t: &Transaction) -> Value {
	let mut header = json!(transaction_json(t));
	header["externalId"] = json!(t.external_id);
	header["recurringTransactionId"] = json!(t.recurring_transaction_id);
	header
}

fn invalid(msg: impl Into<String>) -> ApiError {
	ApiError::validation(msg)
}
fn missing(item: &str) -> ApiError {
	ApiError::not_found(format!("{item} not found"))
}
fn id<T>(v: &Value, key: &str) -> Result<Id<T>> {
	parse_id(v[key].as_str().unwrap_or_default(), key)
}
fn optional<T>(v: &Value, key: &str) -> Result<Option<Id<T>>> {
	(!v[key].is_null()).then(|| id(v, key)).transpose()
}
fn string(v: &Value, key: &str) -> Option<String> {
	v[key].as_str().map(str::to_owned)
}
fn number(v: &Value, key: &str) -> Result<i64> {
	v[key]
		.as_i64()
		.ok_or_else(|| invalid(format!("{key} must be an integer")))
}
fn safe(n: i128, field: &str) -> Result<i64> {
	if n.abs() > i128::from(MAX_SAFE_MINOR) {
		return Err(invalid(format!(
			"{field} exceeds the safe minor-unit range"
		)));
	}
	Ok(n as i64)
}
fn day(v: &Value, key: &str) -> Result<Day> {
	let raw = v[key].as_str().unwrap_or_default();
	let bad = || invalid(format!("{key} must be a UTC calendar date"));
	if raw.len() != 10 && !raw.ends_with('Z') && !raw.ends_with("+00:00") {
		return Err(bad());
	}
	let d = parse_timestamp(raw).map_err(|_| bad())?;
	if d.time() != chrono::NaiveTime::MIN {
		return Err(bad());
	}
	Ok(d)
}
fn writable_date(e: &Entity, d: Day, statement: bool) -> Result<()> {
	let key = if statement { "statementDate" } else { "date" };
	if d.year() < 1900 {
		return Err(invalid(format!(
			"{key} is before the supported calendar range"
		)));
	}
	let today = jiff::Timestamp::now()
		.in_tz(&e.time_zone)
		.map_err(|_| invalid("Invalid entity time zone"))?
		.date();
	let today = NaiveDate::from_ymd_opt(
		today.year().into(),
		today.month() as u32,
		today.day() as u32,
	)
	.ok_or_else(|| invalid("Invalid calendar date"))?;
	if statement && d.date_naive() > today {
		return Err(invalid("statementDate cannot be after the entity today"));
	}
	if d.date_naive() > today + Days::new(1) {
		return Err(invalid(
			"A transaction cannot be dated after the entity today plus one",
		));
	}
	Ok(())
}
fn status(v: &Value) -> Result<String> {
	match v["status"].as_str().unwrap_or("uncleared") {
		s @ ("uncleared" | "cleared" | "reconciled") => Ok(s.to_owned()),
		_ => Err(invalid("Invalid transaction status")),
	}
}
fn flag(v: &Value) -> Result<Option<String>> {
	if v["flag"].is_null() {
		return Ok(None);
	}
	match v["flag"].as_str() {
		Some(s @ ("red" | "orange" | "yellow" | "green" | "blue" | "purple")) => {
			Ok(Some(s.to_owned()))
		}
		_ => Err(invalid("Invalid transaction flag")),
	}
}
async fn account(db: &impl Read, k: Bank) -> Result<Account> {
	Account::query()
		.filter(|a| a.id.eq(k))
		.first(db)
		.await?
		.ok_or_else(|| missing("Account"))
}
async fn header(db: &impl Read, k: Tid) -> Result<Transaction> {
	Transaction::query()
		.filter(|a| a.id.eq(k))
		.first(db)
		.await?
		.ok_or_else(|| missing("Transaction"))
}
async fn pair(db: &impl Read, k: Id<Transfer>) -> Result<Transfer> {
	Transfer::query()
		.filter(|a| a.id.eq(k))
		.first(db)
		.await?
		.ok_or_else(|| missing("Transfer"))
}
async fn link(db: &impl Read, k: Tid) -> Result<Option<Transfer>> {
	Ok(Transfer::query()
		.filter(|a| a.from_transaction_id.eq(k) | a.to_transaction_id.eq(k))
		.first(db)
		.await?)
}
fn bulk_ids(v: &Value) -> Result<Vec<Tid>> {
	let raw = v["transactionIds"]
		.as_array()
		.ok_or_else(|| invalid("transactionIds required"))?;
	let mut ids = raw
		.iter()
		.map(|x| parse_id(x.as_str().unwrap_or_default(), "transactionId"))
		.collect::<Result<Vec<_>>>()?;
	ids.sort_by_key(Id::uuid);
	ids.dedup();
	if ids.len() > 200 {
		return Err(invalid("A bulk transaction change accepts at most 200 ids"));
	}
	Ok(ids)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Change(Book, Option<Bank>, Option<i32>);
impl Change {
	fn row(t: &Transaction) -> Self {
		Self(
			t.entity_id,
			Some(t.account_id),
			Some(month_key_of(t.date.date_naive())),
		)
	}
}
// PARITY-SEAM: subscribe the native entity realtime transport to committed
// transaction scopes when that transport is available.
static CHANGES: LazyLock<broadcast::Sender<Change>> = LazyLock::new(|| broadcast::channel(1024).0);

struct Register {
	#[cfg(test)]
	view_reads: std::sync::atomic::AtomicUsize,
	tx: Tx,
	user: User,
	books: HashMap<Book, Entity>,
	changes: Vec<Change>,
	deltas: HashMap<Bank, i128>,
}
impl Register {
	fn book(&self, k: Book) -> Result<&Entity> {
		self.books
			.get(&k)
			.ok_or_else(|| ApiError::forbidden("Access denied."))
	}
	async fn bank(&self, k: Bank) -> Result<Account> {
		let a = account(&self.tx, k).await?;
		self.book(a.entity_id)?;
		Ok(a)
	}
	async fn row(&self, k: Tid) -> Result<Transaction> {
		let t = header(&self.tx, k).await?;
		self.book(t.entity_id)?;
		Ok(t)
	}
	fn delta(&mut self, k: Bank, n: i64) {
		*self.deltas.entry(k).or_default() += i128::from(n)
	}
	fn changed(&mut self, t: &Transaction, old: Option<&Transaction>) {
		let new = Change::row(t);
		self.changes.push(new);
		if let Some(before) = old.map(Change::row).filter(|c| *c != new) {
			self.changes.push(before)
		}
	}
	async fn finish(mut self) -> Result<()> {
		for (k, delta) in std::mem::take(&mut self.deltas) {
			if delta == 0 {
				continue;
			}
			let mut a = self.bank(k).await?;
			a.balance_minor = safe(i128::from(a.balance_minor) + delta, "Account balance")?;
			a.save(&self.tx).await?;
		}
		self.tx.commit().await?;
		for c in self.changes {
			let _ = CHANGES.send(c);
		}
		Ok(())
	}
	async fn start(
		state: &BackendState,
		user: User,
		endpoint: &str,
		m: &str,
		v: &Value,
	) -> Result<Self> {
		let db = &state.db;
		let input = v.get("input").unwrap_or(v);
		let mut ids = vec![];
		let bulk = matches!(m, "setStatus" | "bulkSetStatus" | "setFlag");
		let read = matches!(
			m,
			"get" | "list" | "findDuplicates" | "findMatchingEnvelope" | "lastUsedEnvelopeId"
		);
		match (endpoint, m) {
			("transaction", "list") => ids.push(id(v.get("query").unwrap_or(v), "entityId")?),
			("transaction", "createTransfer" | "updateTransfer") => {
				for key in ["fromAccountId", "toAccountId"] {
					ids.push(account(db, id(input, key)?).await?.entity_id)
				}
				if m == "updateTransfer" {
					let p = pair(db, id(v, "transferId")?).await?;
					for k in [p.from_transaction_id, p.to_transaction_id] {
						ids.push(header(db, k).await?.entity_id)
					}
				}
			}
			("transaction", _) if bulk => {
				let keys = bulk_ids(v)?;
				if !keys.is_empty() {
					let rows = Transaction::query()
						.filter(|t| t.id.in_list(keys.clone()))
						.all(db)
						.await?;
					if rows.len() != keys.len() {
						return Err(missing("Transaction"));
					}
					ids.extend(rows.into_iter().map(|t| t.entity_id));
				}
			}
			("transaction", "get" | "update" | "delete") => {
				let k = id(v, "transactionId")?;
				ids.push(header(db, k).await?.entity_id);
				if m == "update" {
					ids.push(account(db, id(input, "accountId")?).await?.entity_id)
				}
				if m == "delete"
					&& let Some(p) = link(db, k).await?
				{
					let other = if p.from_transaction_id == k {
						p.to_transaction_id
					} else {
						p.from_transaction_id
					};
					ids.push(header(db, other).await?.entity_id);
				}
			}
			("transaction", _) => ids.push(account(db, id(input, "accountId")?).await?.entity_id),
			("payee", "get" | "update" | "delete" | "merge") => {
				let key = if m == "merge" {
					"sourcePayeeId"
				} else {
					"payeeId"
				};
				ids.push(parties::payee(db, id(v, key)?).await?.entity_id)
			}
			("transactionRule", "get" | "update" | "delete") => {
				ids.push(parties::rule(db, id(v, "ruleId")?).await?.entity_id)
			}
			_ => ids.push(id(v, "entityId")?),
		}
		ids.sort_by_key(Id::uuid);
		ids.dedup();
		let role = if read {
			RoleLevel::Viewer
		} else {
			RoleLevel::Editor
		};
		for &k in &ids {
			if bulk && let Err(err) = state.require_entity(user, k, RoleLevel::Viewer).await {
				return Err(if err.code == "ForbiddenException" {
					missing("Transaction")
				} else {
					err
				});
			}
			state.require_entity(user, k, role).await?;
		}
		let tx = if read {
			db.begin_serializable().await?
		} else {
			db.begin().await?
		};
		let mut books = HashMap::new();
		// Acquire locks in one order, including both the old and new transfer books.
		// SQLite serializes writers. Reserve its write lock before taking a snapshot.
		if !read && tx.dialect() == Dialect::Sqlite {
			tx.execute(Statement {
				sql: "UPDATE entity SET sort_order=sort_order WHERE 0".into(),
				args: vec![],
			})
			.await?;
		}
		for k in ids {
			if !read && tx.dialect() == Dialect::Postgres {
				tx.execute(Statement {
					sql: "SELECT id FROM entity WHERE id=$1 FOR UPDATE".into(),
					args: vec![openbudget_db::Value::Uuid(k.uuid())],
				})
				.await?;
			}
			let e = Entity::query().filter(|e| e.id.eq(k)).one(&tx).await?;
			if e.owner_id != user
				&& !EntityMember::query()
					.filter(|r| r.user_id.eq(user) & r.entity_id.eq(k))
					.first(&tx)
					.await?
					.is_some_and(|r| RoleLevel::parse(&r.role) >= role)
			{
				return Err(ApiError::forbidden("Access denied."));
			}
			books.insert(k, e);
		}
		Ok(Self {
			tx,
			user,
			books,
			#[cfg(test)]
			view_reads: Default::default(),
			changes: vec![],
			deltas: HashMap::new(),
		})
	}
	async fn run(&mut self, endpoint: &str, m: &str, v: &Value) -> Result<Value> {
		match endpoint {
			"payee" | "transactionRule" => self.parties(endpoint, m, v).await,
			_ => match m {
				"list" | "get" | "findDuplicates" => self.query(m, v).await,
				"create" | "update" => self.write(m, v).await,
				"delete" => self.delete(id(v, "transactionId")?).await,
				"createTransfer" | "updateTransfer" => self.transfer(m, v).await,
				"reconcile" => self.reconcile(v).await,
				"importRows" => self.import(v).await,
				_ => self.bulk(m, v).await,
			},
		}
	}
}

pub(super) async fn dispatch(
	state: &BackendState,
	user: User,
	endpoint: &str,
	m: &str,
	fmt: WireFormat,
	v: &Value,
) -> Result<Option<Response>> {
	if !matches!(
		(endpoint, m),
		(
			"transaction",
			"create"
				| "update" | "delete"
				| "list" | "get"
				| "createTransfer"
				| "updateTransfer"
				| "setFlag" | "setStatus"
				| "bulkSetStatus"
				| "findDuplicates"
				| "importRows"
				| "reconcile"
		) | (
			"payee",
			"create" | "update" | "delete" | "list" | "get" | "lastUsedEnvelopeId" | "merge"
		) | (
			"transactionRule",
			"create" | "update" | "delete" | "list" | "get" | "findMatchingEnvelope" | "upsert"
		)
	) {
		return Ok(None);
	}
	let mut r = Register::start(state, user, endpoint, m, v).await?;
	let result = Box::pin(r.run(endpoint, m, v)).await?;
	r.finish().await?;
	Ok(Some(encode_response(fmt, &result)))
}
