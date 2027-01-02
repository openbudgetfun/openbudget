//! The authenticated register. Discover ownership before acquiring a connection
//! (SQLite may have only one), then recheck access inside the write transaction.
mod catalogue;
pub(in crate::api) mod feed;
mod fx;
mod parties;
mod query;
mod review;
mod sorting;
pub(crate) use sorting::arrived_unsorted;
mod statements;
#[cfg(test)]
mod tests;
mod transfers;
pub(in crate::api) mod verify;
mod writer;

use super::*;
use chrono::Datelike;
use chrono::Days;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::DocumentLink;
use openbudget_db::HISTORY;
#[cfg(test)]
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
	if v["status"].is_null() {
		return Ok("uncleared".into());
	}
	match v["status"].as_str().unwrap_or_default() {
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
/// What each commit touched, as tests observe it. Connected apps learn of
/// changes from the database's own triggers (`openbudget_db::changes`).
static CHANGES: LazyLock<broadcast::Sender<Change>> = LazyLock::new(|| broadcast::channel(1024).0);

pub(in crate::api) struct Register {
	#[cfg(test)]
	view_reads: std::sync::atomic::AtomicUsize,
	pub(in crate::api) tx: Tx,
	user: User,
	/// Whether this only reads: such a register has no balance to write.
	read: bool,
	/// Whether a connected AI app is asking, and not the person.
	by_app: bool,
	books: HashMap<Book, Entity>,
	changes: Vec<Change>,
	deltas: HashMap<Bank, i128>,
	/// Days a market rate was missing for. The exchange-rate module is asked
	/// to fill them once this register's transaction has ended.
	missing_rates: Vec<Day>,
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
	/// Whether the caller may read `k`, by the rule `require_entity` uses
	/// for viewers. Used for rows outside the books this call locked, such as
	/// the other leg of a transfer between two budgets.
	async fn readable(&self, k: Book) -> Result<bool> {
		if self.books.contains_key(&k) {
			return Ok(true);
		}
		crate::api::reads::reads_elsewhere();
		let Some(e) = Entity::query().filter(|e| e.id.eq(k)).first(&self.tx).await? else {
			return Ok(false);
		};
		if !crate::api::state::budget_granted(k) {
			return Ok(false);
		}
		Ok(e.owner_id == self.user
			|| EntityMember::query()
				.filter(|r| r.user_id.eq(self.user) & r.entity_id.eq(k))
				.first(&self.tx)
				.await?
				.is_some_and(|r| RoleLevel::Viewer.granted_to_member(&r.role)))
	}
	/// Adds each account's net change in one statement per account, in id
	/// order, so a concurrent edit of other account columns or of the balance
	/// itself is never overwritten. A result outside the safe range changes
	/// nothing and fails the call.
	async fn apply_balances(&mut self) -> Result<()> {
		let mut deltas = std::mem::take(&mut self.deltas)
			.into_iter()
			.filter(|(_, d)| *d != 0)
			.collect::<Vec<_>>();
		deltas.sort_by_key(|(k, _)| k.uuid());
		let sql = "UPDATE account SET balance_minor=balance_minor+$1, updated_at=$2 WHERE id=$3 \
			AND entity_id=$4 AND balance_minor+$1 BETWEEN $5 AND $6 RETURNING balance_minor";
		let sql = if self.tx.dialect() == Dialect::Sqlite {
			sql.replace('$', "?")
		} else {
			sql.to_owned()
		};
		for (k, delta) in deltas {
			let a = self.bank(k).await?;
			let delta = i64::try_from(delta)
				.map_err(|_| invalid("Account balance exceeds the safe minor-unit range"))?;
			let updated = self
				.tx
				.fetch(Statement {
					sql: sql.clone(),
					args: vec![
						openbudget_db::Value::Int(delta),
						openbudget_db::Value::Timestamp(Utc::now()),
						openbudget_db::Value::Uuid(k.uuid()),
						openbudget_db::Value::Uuid(a.entity_id.uuid()),
						openbudget_db::Value::Int(-MAX_SAFE_MINOR),
						openbudget_db::Value::Int(MAX_SAFE_MINOR),
					],
				})
				.await?;
			if updated.is_empty() {
				return Err(invalid("Account balance exceeds the safe minor-unit range"));
			}
		}
		Ok(())
	}
	pub(in crate::api) async fn finish(mut self) -> Result<()> {
		if self.read {
			return crate::api::reads::finish(self.tx).await;
		}
		self.apply_balances().await?;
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
		let bulk = matches!(m, "setStatus" | "bulkSetStatus" | "setFlag" | "deleteMany");
		let read = matches!(
			m,
			"get"
				| "list" | "findDuplicates"
				| "reviewImport"
				| "findMatchingEnvelope"
				| "lastUsedEnvelopeId"
				| "suggest" | "stats"
				| "count" | "sorted"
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
		Self::lock_books(state, user, ids, role, read).await
	}
	/// Begins the register transaction and locks `ids` in id order, checking
	/// the caller's `role` on each again under its lock. Account deletion in
	/// `household` opens its transaction here, so a transfer's other book is
	/// locked and checked the way a register delete does it.
	pub(in crate::api) async fn lock_books(
		state: &BackendState,
		user: User,
		mut ids: Vec<Book>,
		role: RoleLevel,
		read: bool,
	) -> Result<Self> {
		let db = &state.db;
		ids.sort_by_key(Id::uuid);
		ids.dedup();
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
			if !crate::api::state::budget_granted(k) {
				return Err(crate::api::state::outside_reach());
			}
			if e.owner_id != user
				&& !EntityMember::query()
					.filter(|r| r.user_id.eq(user) & r.entity_id.eq(k))
					.first(&tx)
					.await?
					.is_some_and(|r| role.granted_to_member(&r.role))
			{
				return Err(ApiError::forbidden("Access denied."));
			}
			books.insert(k, e);
		}
		Ok(Self {
			tx,
			user,
			read,
			by_app: false,
			books,
			#[cfg(test)]
			view_reads: Default::default(),
			changes: vec![],
			deltas: HashMap::new(),
			missing_rates: vec![],
		})
	}
	async fn run(&mut self, endpoint: &str, m: &str, v: &Value) -> Result<Value> {
		match endpoint {
			"payee" | "transactionRule" => self.parties(endpoint, m, v).await,
			"sorting" => self.sorting(m, v).await,
			_ => match m {
				"list" | "get" | "findDuplicates" => self.query(m, v).await,
				"reviewImport" => self.review_import(v).await,
				"create" | "update" => self.write(m, v).await,
				"delete" => self.delete(id(v, "transactionId")?).await,
				"deleteMany" => self.delete_many(v).await,
				"createTransfer" | "updateTransfer" => self.transfer(m, v).await,
				"reconcile" => self.reconcile(v).await,
				"importRows" => self.import(v).await,
				_ => self.bulk(m, v).await,
			},
		}
	}
}

/// One page of a budget's register for an in-process reader such as the
/// Money guide: the same role check, SQL filters (date, search, envelope,
/// account, cursor), order and row shape as `transaction/list`, without the
/// RPC's encoding.
///
/// # Errors
///
/// Whatever `transaction/list` answers for the same query.
pub(in crate::api) async fn list_transactions(state: &BackendState, user: User, query: &Value) -> Result<Value> {
	let r = Register::start(state, user, "transaction", "list", query).await?;
	let page = r.query("list", query).await?;
	r.finish().await?;
	Ok(page)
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
				| "deleteMany"
				| "list" | "get"
				| "createTransfer"
				| "updateTransfer"
				| "setFlag" | "setStatus"
				| "bulkSetStatus"
				| "findDuplicates"
				| "reviewImport"
				| "importRows"
				| "reconcile"
		) | (
			"payee",
			"create" | "update" | "delete" | "list" | "get" | "lastUsedEnvelopeId" | "merge" | "stats"
		) | (
			"transactionRule",
			"create" | "update" | "delete" | "list" | "get" | "findMatchingEnvelope" | "upsert"
				| "suggest"
		) | (
			"sorting",
			"list" | "count" | "sorted" | "file" | "fileKnown" | "undo" | "restore"
		)
	) {
		return Ok(None);
	}
	Ok(Some(encode_response(fmt, &call(state, user, endpoint, m, v).await?)))
}

/// One register method for an in-process caller, the MCP tools: the same
/// lookup, book locks, role recheck, rules, pricing, balances and audit as
/// the route, answering the value the route would encode.
///
/// # Errors
///
/// Whatever the route answers for the same arguments.
pub(crate) async fn call(state: &BackendState, user: User, endpoint: &str, m: &str, v: &Value) -> Result<Value> {
	call_for(state, user, false, endpoint, m, v).await
}

/// Files payments as `sorting/file` does, for a connected AI app that decided
/// by itself. They are marked as its choice, so they say nothing about where
/// the person puts a payee and can be taken back.
///
/// # Errors
///
/// Whatever the route answers for the same arguments.
pub(crate) async fn file_by_app(state: &BackendState, user: User, v: &Value) -> Result<Value> {
	let mut filed = call_for(state, user, true, "sorting", "file", v).await?;
	// Undoing a press is the app's own screen's.
	if let Some(filed) = filed.as_object_mut() {
		filed.remove("undo");
	}
	Ok(filed)
}

async fn call_for(
	state: &BackendState,
	user: User,
	by_app: bool,
	endpoint: &str,
	m: &str,
	v: &Value,
) -> Result<Value> {
	let mut r = Register::start(state, user, endpoint, m, v).await?;
	r.by_app = by_app;
	let result = Box::pin(r.run(endpoint, m, v)).await;
	let mut missing = std::mem::take(&mut r.missing_rates);
	let result = match result {
		Ok(result) => r.finish().await.map(|()| result),
		Err(err) => {
			drop(r);
			Err(err)
		}
	};
	if let Err(err) = &result {
		missing.extend(fx::missing_day(err));
	}
	// The transaction has ended: the request cannot see or block the fill.
	for d in missing {
		super::reports::request_rate_backfill(state, d.date_naive());
	}
	result
}

/// Deletes one transaction, and its transfer pair, for a caller that has to
/// ask twice: kept only when `expected` is the fingerprint of what would go,
/// and rolled back otherwise.
///
/// # Errors
///
/// Whatever `transaction/delete` answers for the same transaction.
pub(crate) async fn remove_transaction(
	state: &BackendState,
	user: User,
	args: &Value,
	expected: Option<&str>,
) -> Result<super::Removal> {
	let mut r = Register::start(state, user, "transaction", "delete", args).await?;
	let k = id(args, "transactionId")?;
	let removal = r.removal(k, expected).await?;
	r.delete(k).await?;
	if removal.done {
		r.finish().await?;
	} else {
		r.apply_balances().await?;
		r.tx.rollback().await?;
	}
	Ok(removal)
}

impl Register {
	/// What deleting `k` takes: the payment, its split, the other half of a
	/// transfer and the links to its documents.
	async fn removal(&self, k: Tid, expected: Option<&str>) -> Result<super::Removal> {
		let mut rows = vec![self.row(k).await?];
		if let Some(p) = link(&self.tx, k).await? {
			let other = if k == p.from_transaction_id {
				p.to_transaction_id
			} else {
				p.from_transaction_id
			};
			rows.push(self.row(other).await?);
		}
		let ids = rows.iter().map(|t| t.id).collect::<Vec<_>>();
		let mut documents = DocumentLink::query()
			.filter(|l| l.transaction_id.in_list(ids))
			.all(&self.tx)
			.await?
			.into_iter()
			.map(|l| l.id.to_string())
			.collect::<Vec<_>>();
		documents.sort_unstable();
		let views = self.views(&rows).await?;
		let shown = views
			.iter()
			.map(|view| {
				let t = &view["transaction"];
				let lines = view["lines"]
					.as_array()
					.into_iter()
					.flatten()
					.map(|line| {
						json!({
							"amountMinor": line["amountMinor"],
							"envelopeId": line["envelopeId"],
							"taxCategoryCode": line["taxCategoryCode"],
							"memo": line["memo"],
						})
					})
					.collect::<Vec<_>>();
				json!({
					"transactionId": t["id"],
					"date": t["date"],
					"amountMinor": t["amountMinor"],
					"currencyCode": view["accountCurrencyCode"],
					"accountName": view["accountName"],
					"payeeName": view["payeeName"],
					"description": t["description"],
					"memo": t["memo"],
					"status": t["status"],
					"lines": lines,
				})
			})
			.collect::<Vec<_>>();
		let mut shown = shown.into_iter();
		let mut going = json!({ "transaction": shown.next() });
		if let Some(other) = shown.next() {
			going["otherHalfOfTransfer"] = other;
		}
		if !documents.is_empty() {
			going["documentsUnlinked"] = json!(documents.len());
		}
		let rows = json!({ "views": views, "documents": documents });
		Ok(super::Removal::new(going, &rows, expected))
	}
	/// The books this register holds, locked and checked.
	pub(in crate::api) fn locked_book(&self, k: Book) -> Option<&Entity> {
		self.books.get(&k)
	}
	/// Deletes one transaction, and its transfer pair, under each leg's own
	/// book rules.
	pub(in crate::api) async fn delete_transaction(&mut self, k: Tid) -> Result<()> {
		self.delete(k).await.map(|_| ())
	}
	/// Writes the balance changes made so far, before a caller removes a row
	/// they would otherwise land on.
	pub(in crate::api) async fn settle_balances(&mut self) -> Result<()> {
		self.apply_balances().await
	}
	/// The register's refusals before a line of an ordinary movement `t`
	/// changes in place: its book's period lock and a posted import's
	/// journal. Envelope reassignment in `household` calls this, so a line
	/// moves under the same rules as an edit.
	pub(in crate::api) async fn require_line_edit(&self, t: &Transaction) -> Result<()> {
		self.open_period(self.book(t.entity_id)?, t.date).await?;
		self.unposted(t).await
	}
	/// The register's refusals before a transfer leg `t` changes: its book
	/// is locked here, not archived, the date is inside the writable window
	/// and after the period lock.
	pub(in crate::api) async fn require_transfer_leg_edit(&self, t: &Transaction) -> Result<()> {
		let e = self.book(t.entity_id)?;
		if e.archived_at.is_some() {
			return Err(invalid("An archived entity rejects transfers"));
		}
		writable_date(e, t.date, false)?;
		self.open_period(e, t.date).await
	}
	/// Records a line edit of `t`, as the register does: a ledger book's
	/// audit entry. Answers the revision step, one in ledger mode and zero
	/// in envelope mode.
	pub(in crate::api) async fn record_line_edit(&self, t: &Transaction, before: &[TransactionLine]) -> Result<i64> {
		self.audit(t, before, t.entity_id, "transactionEdited").await
	}
	/// The import service already owns the entity lock and checked the caller’s role.
	pub(in crate::api) fn for_import(tx: Tx, user: User, e: Entity) -> Self {
		Self {
			tx,
			user,
			read: false,
			by_app: false,
			books: HashMap::from([(e.id, e)]),
			changes: vec![],
			deltas: HashMap::new(),
			missing_rates: vec![],
			#[cfg(test)]
			view_reads: Default::default(),
		}
	}

	pub(in crate::api) async fn imported(
		&mut self,
		v: Value,
		external: Option<String>,
	) -> Result<(Uuid, bool)> {
		let row = if let Some(key) = external {
			let a: Bank = id(&v, "accountId")?;
			if let Some(existing) = Transaction::query()
				.filter(|r| r.account_id.eq(a) & r.external_id.eq(Some(key.clone())))
				.first(&self.tx)
				.await?
			{
				self.book(existing.entity_id)?;
				return Ok((existing.id.uuid(), false));
			}
			self.write_with_source("create", &v, Some(key)).await?
		} else {
			self.transfer("importTransfer", &v).await?[0].take()
		};
		Ok((id::<Transaction>(&row["transaction"], "id")?.uuid(), true))
	}
}

/// Check dates and cached conversion rates before the first import batch.
pub(in crate::api) async fn check_import(
	tx: &Tx,
	entity: &Entity,
	bundle: &openbudget_core::migration::Bundle,
) -> Result<()> {
	let currencies = bundle
		.accounts
		.iter()
		.map(|a| (&a.id, &a.currency))
		.collect::<HashMap<_, _>>();
	let mut rates = HashMap::new();
	for row in bundle.transactions.iter().chain(&bundle.transfers) {
		let date = row.date.and_time(chrono::NaiveTime::MIN).and_utc();
		let from = *currencies
			.get(&row.account)
			.ok_or_else(|| invalid("Unknown source account"))?;
		writable_date(entity, date, false)?;
		let to = &entity.base_currency_code;
		if from != to {
			let rate = match rates.entry((date, from)) {
				std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
				std::collections::hash_map::Entry::Vacant(e) => {
					let (rate, _) = fx::market(tx, from, to, date).await.map_err(|_| {
						invalid(format!("Missing exchange rate for {from} on {}", row.date))
					})?;
					e.insert(rate)
				}
			};
			let base = fx::convert(row.amount, rate, from, to)?;
			if row.to.is_some() && base == 0 {
				return Err(invalid("Transfer rounds to zero in the budget currency"));
			}
			for line in &row.lines {
				fx::convert(line.amount, rate, from, to)?;
			}
		}
	}
	Ok(())
}
