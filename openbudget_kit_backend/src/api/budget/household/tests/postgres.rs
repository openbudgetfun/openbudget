//! Real races on PostgreSQL for the household writes that guard money or a
//! unique row. `recovery/rehearse.py` runs them serially in a disposable
//! database. Each test holds its book's entity row, starts two writers on a
//! multi-thread runtime, waits until PostgreSQL reports both blocked on that
//! lock, then releases them, so they contend for real.
//!
//! The SQLite tests of the same scenarios stay: one connection runs one
//! transaction at a time, so they prove the outcome for either order.

use openbudget_db::Connection;
use openbudget_db::Db;
use openbudget_db::MonthlyAllocation;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::TransactionLine;
use openbudget_db::Transfer;
use openbudget_db::Tx;
use openbudget_db::Value as Sql;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use super::*;

mod coverage;
mod facts;
mod month;
mod tax_countries;

async fn database() -> Db {
	// The harness's private Unix socket is the only transport.
	let folder = std::env::var("HISTORY_SOCKET").unwrap();
	let token = folder.strip_prefix("/tmp/native-history-").unwrap();
	assert!(!token.is_empty() && token.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'));
	let directory = std::path::Path::new(&folder);
	assert_eq!(directory.canonicalize().unwrap(), directory);
	let name = std::env::var("HISTORY_DB").unwrap();
	let suffix = name.strip_prefix("synthetic_history_").unwrap();
	assert!(suffix.len() == 32 && suffix.bytes().all(|c| c.is_ascii_hexdigit()));
	let socket = folder.replace('/', "%2F");
	let url = format!("postgres://synthetic@{socket}:5432/{name}?sslmode=disable");
	openbudget_db::connect_and_migrate(&url, 6).await.unwrap()
}

/// A new owner with a session and a GBP book in the rehearsal database.
pub(super) async fn book() -> (Book, String) {
	let db = database().await;
	let state = BackendState::new(db, "https://app.openbudget.test", b"household-test-key", None).unwrap();
	let (user, token) = signed_up(&state).await;
	let entity = entity_row(user).insert(&state.db).await.unwrap();
	(Book { state, user, entity }, token)
}

/// A transaction holding a lock, with the PostgreSQL backend it runs on,
/// so a test can ask exactly which sessions wait behind it.
pub(super) struct Gate {
	tx: Tx,
	pid: String,
}

impl Gate {
	/// Begins a transaction and runs `sql` in it, so its locks stay held
	/// until [`Gate::commit`].
	async fn open(book: &Book, sql: &str, args: Vec<Sql>) -> Gate {
		let tx = book.state.db.begin().await.unwrap();
		let rows = tx
			.fetch(Statement {
				sql: "SELECT pg_backend_pid()::text".into(),
				args: vec![],
			})
			.await
			.unwrap();
		let pid = match &rows[0][0] {
			Sql::Text(pid) => pid.clone(),
			other => panic!("backend pid {other:?}"),
		};
		let gate = Gate { tx, pid };
		gate.execute(sql, args).await;
		gate
	}

	/// Runs `sql` inside the gate, so its change commits when the gate opens.
	pub(super) async fn execute(&self, sql: &str, args: Vec<Sql>) {
		self.tx.execute(Statement { sql: sql.into(), args }).await.unwrap();
	}

	pub(super) async fn commit(self) {
		self.tx.commit().await.unwrap();
	}
}

/// The statement every book write starts with: the household's
/// `locks::entity` and the register's `lock_books` both select the entity
/// row by id for update (quotes are dropped before matching).
pub(super) const ENTITY_LOCK: &str = "FROM entity WHERE id";

/// Holds the book's entity row until committed. Every household and
/// register write locks that row first, so both writers queue behind it.
pub(super) async fn hold(book: &Book) -> Gate {
	Gate::open(book, "SELECT id FROM entity WHERE id=$1 FOR UPDATE", vec![Sql::Uuid(book.entity.id.uuid())]).await
}

/// Holds one row of `table` until committed.
pub(super) async fn hold_row(book: &Book, table: &str, id: Uuid, mode: &str) -> Gate {
	Gate::open(book, &format!("SELECT id FROM \"{table}\" WHERE id=$1 {mode}"), vec![Sql::Uuid(id)]).await
}

// A delay proves nothing, and nor does a count of any lock wait in the
// database: ask PostgreSQL on another connection until exactly `count`
// sessions running `statement` are blocked by the gate, directly or behind
// another session the gate blocks.
pub(super) async fn behind(book: &Book, gate: &Gate, statement: &str, count: usize) {
	let query = "SELECT pid::text, array_to_string(pg_blocking_pids(pid), ','), replace(query, '\"', '')
 FROM pg_stat_activity WHERE datname=current_database() AND pid <> pg_backend_pid()";
	let text = |value: &Sql| match value {
		Sql::Text(text) => text.clone(),
		Sql::Null => String::new(),
		other => panic!("pg_stat_activity {other:?}"),
	};
	let mut seen = Vec::new();
	let found = tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = book.state.db.fetch(Statement { sql: query.into(), args: vec![] }).await.unwrap();
			seen = rows.iter().map(|row| (text(&row[0]), text(&row[1]), text(&row[2]))).collect::<Vec<_>>();
			// Every session whose wait leads back to the gate.
			let mut chain = std::collections::HashSet::from([gate.pid.clone()]);
			loop {
				let before = chain.len();
				for (pid, blockers, _) in &seen {
					if !blockers.is_empty() && blockers.split(',').any(|b| chain.contains(b)) {
						chain.insert(pid.clone());
					}
				}
				if chain.len() == before {
					break;
				}
			}
			let waiting = seen
				.iter()
				.filter(|(pid, _, sql)| *pid != gate.pid && chain.contains(pid) && sql.contains(statement))
				.count();
			if waiting == count {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await;
	assert!(found.is_ok(), "never {count} sessions waiting on `{statement}` behind {}: {seen:?}", gate.pid);
}

type Pending = tokio::task::JoinHandle<Result<Value, ApiError>>;

/// A household RPC as the owner, on its own task.
fn household(book: &Book, endpoint: &'static str, method: &'static str, args: Value) -> Pending {
	let (state, user) = (book.state.clone(), book.user);
	tokio::spawn(async move { call(&state, user, endpoint, method, args).await })
}

/// A register RPC through the router with the owner's session, on its own task.
pub(super) fn routed(book: &Book, token: &str, endpoint: &'static str, method: &'static str, args: Value) -> Pending {
	let (state, token) = (book.state.clone(), token.to_owned());
	tokio::spawn(async move { call_signed_in(&state, &token, endpoint, method, args).await })
}

/// Releases two queued writers and answers both results.
async fn release(book: &Book, gate: Gate, left: Pending, right: Pending) -> (Result<Value, ApiError>, Result<Value, ApiError>) {
	behind(book, &gate, ENTITY_LOCK, 2).await;
	gate.commit().await;
	(left.await.unwrap(), right.await.unwrap())
}

fn today(book: &Book) -> String {
	book.day(0).date_naive().to_string()
}

/// Two allocation writes for one envelope and month leave one row holding
/// one of the two amounts, never two rows or a sum.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn racing_allocations_for_one_envelope_and_month_keep_one_row() {
	let (book, _) = book().await;
	let envelope = book.add_envelope("Rent").await;
	let write = |amount: i64| {
		json!({"entityId": book.eid(), "month": 202612, "allocations": [
			{"envelopeId": envelope.id.to_string(), "allocatedMinor": amount},
		]})
	};
	let gate = hold(&book).await;
	let left = household(&book, "budget", "setAllocations", write(1_000));
	let right = household(&book, "budget", "setAllocations", write(2_000));
	let (left, right) = release(&book, gate, left, right).await;
	left.expect("first write");
	right.expect("second write");
	let rows = MonthlyAllocation::query()
		.filter(|m| m.entity_id.eq(book.entity.id) & m.envelope_id.eq(envelope.id) & m.month.eq(202612))
		.all(&book.state.db)
		.await
		.unwrap();
	assert_eq!(rows.len(), 1);
	assert!([1_000, 2_000].contains(&rows[0].allocated_minor), "{}", rows[0].allocated_minor);
	let month = call(&book.state, book.user, "budget", "getMonth", json!({"entityId": book.eid(), "month": 202612}))
		.await
		.unwrap();
	assert_eq!(n(&month["summary"], "allocatedMinor"), rows[0].allocated_minor);
}

/// A transfer into an account racing that account's delete never leaves a
/// one-legged transfer or a balance its rows do not explain. Exactly one of
/// the two lands.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn an_account_delete_racing_a_transfer_into_it_leaves_no_orphan_leg() {
	let (book, token) = book().await;
	let doomed = book.add_account(|a| a.name = "Closing".into()).await;
	let source = book.add_account(|a| a.name = "Current".into()).await;
	// Counted across the database before the race: the legs of a transfer
	// that lost are gone, so a count by their ids would always be zero.
	let links_before = Transfer::query().count(&book.state.db).await.unwrap();
	let gate = hold(&book).await;
	let delete = household(&book, "account", "delete", json!({"accountId": doomed.id.to_string()}));
	let transfer = routed(
		&book,
		&token,
		"transaction",
		"createTransfer",
		json!({"input": {
			"fromAccountId": source.id.to_string(),
			"toAccountId": doomed.id.to_string(),
			"date": today(&book),
			"fromAmountMinor": 500,
		}}),
	);
	let (deleted, moved) = release(&book, gate, delete, transfer).await;
	let left = Transaction::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.unwrap();
	let transfers = Transfer::query().count(&book.state.db).await.unwrap() - links_before;
	let gone = Account::query().filter(|a| a.id.eq(doomed.id)).first(&book.state.db).await.unwrap().is_none();
	match (deleted, moved) {
		// The delete took the book first: the transfer finds no account.
		(Ok(_), Err(error)) => {
			assert_eq!(error.code, NOT_FOUND, "{}", error.message);
			assert!(gone);
			assert!(left.is_empty(), "{left:?}");
			assert_eq!(transfers, 0);
			assert_eq!(book.reload(source.id).await.balance_minor, 0);
		}
		// The transfer took the book first: the delete, which discovered no
		// transfer, finds one under its locks and rolls back, as the
		// earlier server did.
		(Err(error), Ok(_)) => {
			assert_eq!(error.code, VALIDATION);
			assert_eq!(error.message, "A transfer was created while the account was being deleted; retry the delete");
			assert!(!gone);
			assert_eq!(left.len(), 2);
			assert_eq!(transfers, 1);
			assert_eq!(book.reload(source.id).await.balance_minor, -500);
			assert_eq!(book.reload(doomed.id).await.balance_minor, 500);
		}
		other => panic!("exactly one write lands: {other:?}"),
	}
	book.expect_balances_consistent().await;
}

/// Two sweeps of one due schedule post its occurrence once and advance it
/// once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn racing_sweeps_post_a_due_occurrence_once() {
	let (book, _) = book().await;
	let account = book.add_account(|_| {}).await;
	let schedule = book.add_recurring(&account, None, |_| {}).await;
	let gate = hold(&book).await;
	// The hourly job and a person's "post due" at once, as in production.
	let db = book.state.db.clone();
	let job: Pending = tokio::spawn(async move {
		let report = crate::api::budget::post_due_for_every_entity(&db).await;
		Ok(json!({"failed": report.failed + report.failed_entities}))
	});
	let manual = household(&book, "recurringTransaction", "postDue", json!({"entityId": book.eid()}));
	let (job, manual) = release(&book, gate, job, manual).await;
	assert_eq!(job.expect("the job never errors")["failed"], json!(0));
	let manual = manual.expect("a sweep never fails on a race").as_i64().expect("count");
	assert!([0, 1].contains(&manual), "{manual}");
	let rows = Transaction::query()
		.filter(|t| t.recurring_transaction_id.eq(Some(schedule.id)))
		.all(&book.state.db)
		.await
		.unwrap();
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].date, schedule.next_date);
	let stored = RecurringTransaction::query().filter(|r| r.id.eq(schedule.id)).one(&book.state.db).await.unwrap();
	assert_eq!(stored.next_date, super::super::recurring::next_occurrence("monthly", schedule.next_date).unwrap());
	assert_eq!(book.reload(account.id).await.balance_minor, -1000);
	book.expect_balances_consistent().await;
}

// The entity gate above serialises both writers before they reach their
// own rows, so it cannot show those later locks matter. These hold only
// the downstream row, change it in the gate, and require the writer to
// wait on that row's own statement and then see the change.

/// An allocation waits on its envelope's row (not the book's) while the
/// envelope is deleted, then finds it gone and writes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn an_allocation_waits_on_its_envelope_row_and_sees_the_envelope_deleted() {
	let (book, token) = book().await;
	let envelope = book.add_envelope("Rent").await;
	let gate = hold_row(&book, "envelope", envelope.id.uuid(), "FOR UPDATE").await;
	gate.execute("DELETE FROM envelope WHERE id=$1", vec![Sql::Uuid(envelope.id.uuid())]).await;
	let write = routed(
		&book,
		&token,
		"budget",
		"setAllocations",
		json!({"entityId": book.eid(), "month": 202612, "allocations": [{"envelopeId": envelope.id.to_string(), "allocatedMinor": 500}]}),
	);
	behind(&book, &gate, "SELECT id FROM envelope WHERE entity_id = $1 AND id IN ($2) ORDER BY id FOR UPDATE", 1).await;
	gate.commit().await;
	let error = write.await.unwrap().unwrap_err();
	assert_eq!((error.code, error.message.as_str()), (NOT_FOUND, "Envelope not found"));
	let rows = MonthlyAllocation::query().filter(|m| m.envelope_id.eq(envelope.id)).count(&book.state.db).await.unwrap();
	assert_eq!(rows, 0);
}

/// A sweep waits on the schedule's row (not the book's) while another
/// writer advances it, then re-reads it, posts nothing and leaves the new
/// date exactly as written.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_sweep_waits_on_the_schedule_row_and_posts_nothing_once_it_has_moved() {
	let (book, token) = book().await;
	let account = book.add_account(|_| {}).await;
	let schedule = book.add_recurring(&account, None, |_| {}).await;
	let moved_to = super::super::recurring::next_occurrence("monthly", schedule.next_date).unwrap();
	let gate = hold_row(&book, "recurring_transaction", schedule.id.uuid(), "FOR UPDATE").await;
	gate.execute(
		"UPDATE recurring_transaction SET next_date=$2 WHERE id=$1",
		vec![Sql::Uuid(schedule.id.uuid()), Sql::Timestamp(moved_to)],
	)
	.await;
	let sweep = routed(&book, &token, "recurringTransaction", "postDue", json!({"entityId": book.eid()}));
	behind(
		&book,
		&gate,
		"SELECT id FROM recurring_transaction WHERE entity_id = $1 AND id IN ($2) ORDER BY id FOR UPDATE",
		1,
	)
	.await;
	gate.commit().await;
	assert_eq!(sweep.await.unwrap().unwrap(), json!(0));
	let posted = Transaction::query()
		.filter(|t| t.recurring_transaction_id.eq(Some(schedule.id)))
		.count(&book.state.db)
		.await
		.unwrap();
	assert_eq!(posted, 0);
	let stored = RecurringTransaction::query().filter(|r| r.id.eq(schedule.id)).one(&book.state.db).await.unwrap();
	assert_eq!(stored.next_date, moved_to);
	assert_eq!(book.reload(account.id).await.balance_minor, 0);
}

/// A register write to an envelope racing that envelope's delete with
/// reassignment ends with every line in the destination, or the write
/// refused; never a line on the deleted envelope.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn an_envelope_reassign_racing_a_write_to_it_leaves_no_line_behind() {
	let (book, token) = book().await;
	let account = book.add_account(|_| {}).await;
	let source = book.add_envelope("Groceries").await;
	let destination = book.add_envelope("Food").await;
	// A line already on the envelope, which the reassignment must move
	// whichever writer wins.
	let earlier = book.write(&account, book.day(0), -700, &[(-700, Some(&source))]).await;
	let gate = hold(&book).await;
	let delete = household(
		&book,
		"envelope",
		"delete",
		json!({"envelopeId": source.id.to_string(), "reassignToEnvelopeId": destination.id.to_string()}),
	);
	let write = routed(
		&book,
		&token,
		"transaction",
		"create",
		json!({"input": {
			"accountId": account.id.to_string(),
			"date": today(&book),
			"amountMinor": -2_500,
			"description": "Shop",
			"lines": [{"amountMinor": -2_500, "envelopeId": source.id.to_string()}],
		}}),
	);
	let (deleted, written) = release(&book, gate, delete, write).await;
	deleted.expect("the delete wins either way");
	let ids: Vec<Id<Transaction>> = Transaction::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.unwrap()
		.into_iter()
		.map(|t| t.id)
		.collect();
	let lines = TransactionLine::query()
		.filter(|l| l.transaction_id.in_list(ids.clone()))
		.all(&book.state.db)
		.await
		.unwrap();
	assert!(lines.iter().all(|l| l.envelope_id == Some(destination.id)), "{lines:?}");
	assert!(lines.iter().any(|l| l.transaction_id == earlier.id && l.amount_minor == -700));
	match written {
		// The write ran first: both lines were on the envelope and moved.
		Ok(_) => assert_eq!(lines.len(), 2),
		// The delete ran first: the write names an envelope that is gone.
		Err(error) => {
			assert_eq!((error.code, error.message.as_str()), (NOT_FOUND, "Envelope not found"));
			assert_eq!(lines.len(), 1);
		}
	}
	assert!(Envelope::query().filter(|e| e.id.eq(source.id)).first(&book.state.db).await.unwrap().is_none());
	book.expect_balances_consistent().await;
}

// ---- review findings 1, 2 and 4 on real locks ----

/// A household RPC as `user`, on its own task.
fn as_user(book: &Book, user: Id<AuthAccount>, endpoint: &'static str, method: &'static str, args: Value) -> Pending {
	let state = book.state.clone();
	tokio::spawn(async move { call(&state, user, endpoint, method, args).await })
}

/// Holds the book's entity row and, in the same transaction, runs
/// `change`, so the change commits exactly when the gate opens.
async fn hold_with(book: &Book, sql: &str, args: Vec<Sql>) -> Gate {
	let gate = hold(book).await;
	gate.execute(sql, args).await;
	gate
}

async fn member(book: &Book, role: &str) -> Id<AuthAccount> {
	let user = new_user(&book.state).await;
	openbudget_db::NewEntityMember {
		entity_id: book.entity.id,
		user_id: user,
		role: role.into(),
		invited_by_id: Some(book.user),
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	user
}

/// Starts `write` as a member who is removed while it waits for the book,
/// then answers its result once the removal has committed.
async fn removed_while_waiting(book: &Book, role: &str, endpoint: &'static str, method: &'static str, args: Value) -> Result<Value, ApiError> {
	let user = member(book, role).await;
	let gate = hold_with(
		book,
		"DELETE FROM entity_member WHERE entity_id=$1 AND user_id=$2",
		vec![Sql::Uuid(book.entity.id.uuid()), Sql::Uuid(user.uuid())],
	)
	.await;
	let write = as_user(book, user, endpoint, method, args);
	behind(book, &gate, ENTITY_LOCK, 1).await;
	gate.commit().await;
	write.await.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn an_account_write_queued_behind_the_callers_removal_is_refused() {
	let (book, _) = book().await;
	let account = book.add_account(|a| a.name = "Current".into()).await;
	let result = removed_while_waiting(&book, "editor", "account", "update", json!({"accountId": account.id.to_string(), "name": "Mine"})).await;
	assert_eq!(result.unwrap_err().code, FORBIDDEN);
	assert_eq!(book.reload(account.id).await.name, "Current");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_catalogue_write_queued_behind_the_callers_removal_is_refused() {
	let (book, _) = book().await;
	let result = removed_while_waiting(&book, "editor", "category", "create", json!({"entityId": book.eid(), "name": "Planted"})).await;
	assert_eq!(result.unwrap_err().code, FORBIDDEN);
	assert_eq!(Category::query().filter(|c| c.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_plan_write_queued_behind_the_callers_removal_is_refused() {
	let (book, _) = book().await;
	let envelope = book.add_envelope("Rent").await;
	let args = json!({"entityId": book.eid(), "month": 202612, "allocations": [
		{"envelopeId": envelope.id.to_string(), "allocatedMinor": 100},
	]});
	let result = removed_while_waiting(&book, "editor", "budget", "setAllocations", args).await;
	assert_eq!(result.unwrap_err().code, FORBIDDEN);
	assert_eq!(MonthlyAllocation::query().filter(|m| m.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_manual_post_queued_behind_the_callers_removal_is_refused() {
	let (book, _) = book().await;
	let account = book.add_account(|_| {}).await;
	let schedule = book.add_recurring(&account, None, |_| {}).await;
	let result = removed_while_waiting(&book, "editor", "recurringTransaction", "postDue", json!({"entityId": book.eid()})).await;
	assert_eq!(result.unwrap_err().code, FORBIDDEN);
	assert_eq!(Transaction::query().filter(|t| t.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap(), 0);
	let stored = RecurringTransaction::query().filter(|r| r.id.eq(schedule.id)).one(&book.state.db).await.unwrap();
	assert_eq!(stored.next_date, schedule.next_date);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn an_invite_queued_behind_the_callers_demotion_is_refused() {
	let (book, _) = book().await;
	let admin = member(&book, "admin").await;
	let gate = hold_with(
		&book,
		"UPDATE entity_member SET role='viewer' WHERE entity_id=$1 AND user_id=$2",
		vec![Sql::Uuid(book.entity.id.uuid()), Sql::Uuid(admin.uuid())],
	)
	.await;
	let invite = as_user(&book, admin, "member", "invite", json!({"entityId": book.eid(), "role": "viewer"}));
	behind(&book, &gate, ENTITY_LOCK, 1).await;
	gate.commit().await;
	assert_eq!(invite.await.unwrap().unwrap_err().code, FORBIDDEN);
	let invites = openbudget_db::EntityInvite::query().filter(|i| i.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap();
	assert_eq!(invites, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn an_entity_update_queued_behind_the_entitys_deletion_finds_it_gone() {
	let (book, _) = book().await;
	let gate = hold_with(&book, "DELETE FROM entity WHERE id=$1", vec![Sql::Uuid(book.entity.id.uuid())]).await;
	let update = household(&book, "entity", "update", json!({"entityId": book.eid(), "name": "Renamed"}));
	behind(&book, &gate, ENTITY_LOCK, 1).await;
	gate.commit().await;
	assert_eq!(update.await.unwrap().unwrap_err().code, NOT_FOUND);
	assert!(Entity::query().filter(|e| e.id.eq(book.entity.id)).first(&book.state.db).await.unwrap().is_none());
}

/// The earlier writer's late-transfer case: the transfer holds the book and
/// waits on its peer account while the delete, which found no transfer,
/// waits for the book. Once the transfer commits, the delete sees a leg on
/// an account it did not lock and rolls back with a retry message.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_transfer_committing_while_an_account_delete_waits_fails_the_delete_and_keeps_both_legs() {
	let (book, token) = book().await;
	let target = book.add_account(|a| a.name = "Target".into()).await;
	let peer = book.add_account(|a| a.name = "Peer".into()).await;
	let gate = hold_row(&book, "account", peer.id.uuid(), "FOR UPDATE").await;
	let create = routed(
		&book,
		&token,
		"transaction",
		"createTransfer",
		json!({"input": {
			"fromAccountId": target.id.to_string(),
			"toAccountId": peer.id.to_string(),
			"date": today(&book),
			"fromAmountMinor": 400,
		}}),
	);
	// The transfer holds the book and waits on the peer's balance row...
	behind(&book, &gate, "account", 1).await;
	let delete = household(&book, "account", "delete", json!({"accountId": target.id.to_string()}));
	// ...and the delete waits on the book the transfer holds.
	behind(&book, &gate, ENTITY_LOCK, 1).await;
	gate.commit().await;
	create.await.unwrap().expect("the transfer commits");
	let error = delete.await.unwrap().expect_err("the delete reports the new transfer");
	assert_eq!(error.code, VALIDATION);
	assert_eq!(error.message, "A transfer was created while the account was being deleted; retry the delete");
	assert_eq!(book.reload(target.id).await.balance_minor, -400);
	assert_eq!(book.reload(peer.id).await.balance_minor, 400);
	let legs: Vec<Id<Transaction>> = Transaction::query()
		.filter(|t| t.account_id.in_list(vec![target.id, peer.id]))
		.all(&book.state.db)
		.await
		.unwrap()
		.iter()
		.map(|t| t.id)
		.collect();
	assert_eq!(legs.len(), 2);
	let links = Transfer::query()
		.filter(|t| t.from_transaction_id.in_list(legs.clone()) | t.to_transaction_id.in_list(legs))
		.count(&book.state.db)
		.await
		.unwrap();
	assert_eq!(links, 1);
	book.expect_balances_consistent().await;
}

/// Deleting both ends of a transfer between two books at once: each delete
/// locks both books in id order before any account, so neither holds its
/// own account while waiting for the other's, and both finish.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn deleting_both_ends_of_a_transfer_between_two_books_at_once_never_deadlocks() {
	let (book, token) = book().await;
	let other = book.add_entity(|e| e.name = "Second".into()).await;
	let here = book.add_account(|a| a.name = "Here".into()).await;
	let there = account_row(&other).insert(&book.state.db).await.unwrap();
	call_signed_in(
		&book.state,
		&token,
		"transaction",
		"createTransfer",
		json!({"input": {
			"fromAccountId": here.id.to_string(),
			"toAccountId": there.id.to_string(),
			"date": today(&book),
			"fromAmountMinor": 400,
		}}),
	)
	.await
	.unwrap();
	let gate = hold(&book).await;
	let left = household(&book, "account", "delete", json!({"accountId": here.id.to_string()}));
	let right = household(&book, "account", "delete", json!({"accountId": there.id.to_string()}));
	let (left, right) = release(&book, gate, left, right).await;
	left.expect("first end");
	right.expect("second end");
	let remaining = Account::query()
		.filter(|a| a.id.in_list(vec![here.id, there.id]))
		.count(&book.state.db)
		.await
		.unwrap();
	assert_eq!(remaining, 0);
	let legs = Transaction::query()
		.filter(|t| t.entity_id.in_list(vec![book.entity.id, other.id]))
		.count(&book.state.db)
		.await
		.unwrap();
	assert_eq!(legs, 0);
}

/// Accepting an invite while its book is deleted: both take the book's row
/// before the invite, so they queue. The delete always lands; the accept
/// either ran first (and the member went with the book) or finds no invite.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn accepting_an_invite_while_its_book_is_deleted_never_deadlocks() {
	let (book, _) = book().await;
	let created = call(&book.state, book.user, "member", "invite", json!({"entityId": book.eid(), "role": "viewer"}))
		.await
		.unwrap();
	let invitee = new_user(&book.state).await;
	let gate = hold(&book).await;
	let accept = as_user(&book, invitee, "member", "acceptInvite", json!({"token": s(&created, "token")}));
	let delete = household(&book, "entity", "delete", json!({"entityId": book.eid(), "confirmName": book.entity.name}));
	let (accepted, deleted) = release(&book, gate, accept, delete).await;
	deleted.expect("the delete lands");
	if let Err(error) = accepted {
		assert_eq!(error.code, NOT_FOUND, "{}", error.message);
	}
	assert!(Entity::query().filter(|e| e.id.eq(book.entity.id)).first(&book.state.db).await.unwrap().is_none());
	let members = openbudget_db::EntityMember::query().filter(|m| m.entity_id.eq(book.entity.id)).count(&book.state.db).await.unwrap();
	assert_eq!(members, 0);
}

/// Revoking an invite while it is accepted: both hold the book, then the
/// invite, and re-read it. Exactly one wins; acceptance metadata is never
/// overwritten by a stale revoke.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn revoking_an_invite_while_it_is_accepted_leaves_one_outcome() {
	let (book, _) = book().await;
	let created = call(&book.state, book.user, "member", "invite", json!({"entityId": book.eid(), "role": "viewer"}))
		.await
		.unwrap();
	let invite_id = s(&created["invite"], "id");
	let invitee = new_user(&book.state).await;
	let gate = hold(&book).await;
	let accept = as_user(&book, invitee, "member", "acceptInvite", json!({"token": s(&created, "token")}));
	let revoke = household(&book, "member", "revokeInvite", json!({"inviteId": invite_id}));
	let (accepted, revoked) = release(&book, gate, accept, revoke).await;
	revoked.expect("a revoke of a used invite is a no-op");
	let row = openbudget_db::EntityInvite::query()
		.filter(|i| i.entity_id.eq(book.entity.id))
		.one(&book.state.db)
		.await
		.unwrap();
	let joined = openbudget_db::EntityMember::query()
		.filter(|m| m.entity_id.eq(book.entity.id) & m.user_id.eq(invitee))
		.count(&book.state.db)
		.await
		.unwrap();
	match accepted {
		Ok(_) => {
			assert_eq!(joined, 1);
			assert_eq!(row.accepted_by_id, Some(invitee));
			assert!(row.revoked_at.is_none());
		}
		Err(error) => {
			assert_eq!(error.code, NOT_FOUND, "{}", error.message);
			assert_eq!(joined, 0);
			assert!(row.accepted_at.is_none());
			assert!(row.revoked_at.is_some());
		}
	}
}

// ---- the old catalogue and entity-lock concurrency suites ----

/// The old lock contract: a book write holds the entity `FOR NO KEY
/// UPDATE`, which a transaction insert's foreign-key check (a key share)
/// does not wait for. A stronger lock here would stall every insert.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_transaction_insert_commits_while_a_book_write_holds_the_entity() {
	let (book, _) = book().await;
	let account = book.add_account(|_| {}).await;
	let gate = hold_row(&book, "entity", book.entity.id.uuid(), "FOR NO KEY UPDATE").await;
	let written = tokio::time::timeout(std::time::Duration::from_secs(10), book.write(&account, book.day(0), 300, &[]))
		.await
		.expect("the insert waited on a no-key-update lock");
	gate.commit().await;
	assert_eq!(written.amount_minor, 300);
	assert_eq!(book.reload(account.id).await.balance_minor, 300);
}

/// Two category creates queued behind the book get distinct positions.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn concurrent_category_creates_get_distinct_positions() {
	let (book, _) = book().await;
	let gate = hold(&book).await;
	let left = household(&book, "category", "create", json!({"entityId": book.eid(), "name": "Bills"}));
	let right = household(&book, "category", "create", json!({"entityId": book.eid(), "name": "Fun"}));
	let (left, right) = release(&book, gate, left, right).await;
	let mut orders = [n(&left.unwrap(), "sortOrder"), n(&right.unwrap(), "sortOrder")];
	orders.sort_unstable();
	assert_eq!(orders, [0, 1]);
}

/// Two envelope creates in one group queued behind the book get distinct
/// positions.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn concurrent_envelope_creates_get_distinct_positions() {
	let (book, _) = book().await;
	let category = book.add_category("Bills", 0).await;
	let args = |name: &str| json!({"categoryId": category.id.to_string(), "name": name});
	let gate = hold(&book).await;
	let left = household(&book, "envelope", "create", args("Rent"));
	let right = household(&book, "envelope", "create", args("Power"));
	let (left, right) = release(&book, gate, left, right).await;
	let mut orders = [n(&left.unwrap(), "sortOrder"), n(&right.unwrap(), "sortOrder")];
	orders.sort_unstable();
	assert_eq!(orders, [0, 1]);
}

/// A group delete and an envelope create in that group, queued behind the
/// book: exactly one lands and no envelope is left without its group.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_category_delete_and_an_envelope_create_never_orphan() {
	let (book, _) = book().await;
	let category = book.add_category("Bills", 0).await;
	let gate = hold(&book).await;
	let delete = household(&book, "category", "delete", json!({"categoryId": category.id.to_string()}));
	let create = household(&book, "envelope", "create", json!({"categoryId": category.id.to_string(), "name": "Rent"}));
	let (deleted, created) = release(&book, gate, delete, create).await;
	let group = Category::query().filter(|c| c.id.eq(category.id)).first(&book.state.db).await.unwrap();
	let envelopes = Envelope::query().filter(|e| e.category_id.eq(category.id)).count(&book.state.db).await.unwrap();
	match (deleted, created) {
		(Ok(_), Err(error)) => {
			assert_eq!(error.code, NOT_FOUND, "{}", error.message);
			assert!(group.is_none());
			assert_eq!(envelopes, 0);
		}
		(Err(error), Ok(_)) => {
			assert_eq!((error.code, error.message.as_str()), (VALIDATION, "A category with envelopes cannot be deleted"));
			assert!(group.is_some());
			assert_eq!(envelopes, 1);
		}
		other => panic!("exactly one lands: {other:?}"),
	}
}
