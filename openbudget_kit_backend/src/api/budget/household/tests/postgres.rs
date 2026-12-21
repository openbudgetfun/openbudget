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

use super::*;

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
async fn book() -> (Book, String) {
	let db = database().await;
	let state = BackendState::new(db, "https://app.openbudget.test", b"household-test-key", None).unwrap();
	let (user, token) = signed_up(&state).await;
	let entity = entity_row(user).insert(&state.db).await.unwrap();
	(Book { state, user, entity }, token)
}

/// Holds the book's entity row until committed. Every household and
/// register write locks that row first, so both writers queue behind it.
async fn hold(book: &Book) -> Tx {
	let tx = book.state.db.begin().await.unwrap();
	tx.execute(Statement {
		sql: "SELECT id FROM entity WHERE id=$1 FOR UPDATE".into(),
		args: vec![Sql::Uuid(book.entity.id.uuid())],
	})
	.await
	.unwrap();
	tx
}

// A delay proves nothing. Ask PostgreSQL on another connection until it
// reports `count` sessions waiting on a row lock.
async fn waiting(book: &Book, count: i64) {
	let query = "SELECT count(*) FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock'
 AND query LIKE '%FOR%UPDATE%' AND query NOT LIKE '%pg_stat_activity%'";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = book
				.state
				.db
				.fetch(Statement {
					sql: query.into(),
					args: vec![],
				})
				.await
				.unwrap();
			if matches!(&rows[0][0], Sql::Int(n) if *n == count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the writers never waited on the entity row");
}

type Pending = tokio::task::JoinHandle<Result<Value, ApiError>>;

/// A household RPC as the owner, on its own task.
fn household(book: &Book, endpoint: &'static str, method: &'static str, args: Value) -> Pending {
	let (state, user) = (book.state.clone(), book.user);
	tokio::spawn(async move { call(&state, user, endpoint, method, args).await })
}

/// A register RPC through the router with the owner's session, on its own task.
fn routed(book: &Book, token: &str, endpoint: &'static str, method: &'static str, args: Value) -> Pending {
	let (state, token) = (book.state.clone(), token.to_owned());
	tokio::spawn(async move { call_signed_in(&state, &token, endpoint, method, args).await })
}

/// Releases two queued writers and answers both results.
async fn release(book: &Book, gate: Tx, left: Pending, right: Pending) -> (Result<Value, ApiError>, Result<Value, ApiError>) {
	waiting(book, 2).await;
	gate.commit().await.unwrap();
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
	let legs: Vec<Id<Transaction>> = left.iter().map(|t| t.id).collect();
	let transfers = Transfer::query()
		.filter(|t| t.from_transaction_id.in_list(legs.clone()) | t.to_transaction_id.in_list(legs))
		.count(&book.state.db)
		.await
		.unwrap();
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
	let args = json!({"entityId": book.eid()});
	let left = household(&book, "recurringTransaction", "postDue", args.clone());
	let right = household(&book, "recurringTransaction", "postDue", args);
	let (left, right) = release(&book, gate, left, right).await;
	let posted = [left, right]
		.into_iter()
		.map(|r| r.expect("a sweep never fails on a race").as_i64().expect("count"))
		.sum::<i64>();
	assert_eq!(posted, 1);
	let rows = Transaction::query()
		.filter(|t| t.recurring_transaction_id.eq(Some(schedule.id)))
		.all(&book.state.db)
		.await
		.unwrap();
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].date, schedule.next_date);
	let stored = RecurringTransaction::query().filter(|r| r.id.eq(schedule.id)).one(&book.state.db).await.unwrap();
	assert!(stored.next_date > schedule.next_date);
	assert_eq!(book.reload(account.id).await.balance_minor, -1000);
	book.expect_balances_consistent().await;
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
	match written {
		Ok(_) => {
			assert_eq!(lines.len(), 1);
			assert_eq!(lines[0].envelope_id, Some(destination.id));
		}
		Err(error) => {
			assert!([NOT_FOUND, VALIDATION, FORBIDDEN].contains(&error.code), "{} {}", error.code, error.message);
			assert!(lines.is_empty());
		}
	}
	assert!(Envelope::query().filter(|e| e.id.eq(source.id)).first(&book.state.db).await.unwrap().is_none());
	book.expect_balances_consistent().await;
}

// ---- review findings 1, 2 and 4 on real locks ----

/// Waits until PostgreSQL reports `count` sessions waiting on any lock.
async fn waiting_for_any(book: &Book, count: i64) {
	let query = "SELECT count(*) FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock' AND query NOT LIKE '%pg_stat_activity%'";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = book.state.db.fetch(Statement { sql: query.into(), args: vec![] }).await.unwrap();
			if matches!(&rows[0][0], Sql::Int(n) if *n == count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the writers never waited");
}

/// A household RPC as `user`, on its own task.
fn as_user(book: &Book, user: Id<AuthAccount>, endpoint: &'static str, method: &'static str, args: Value) -> Pending {
	let state = book.state.clone();
	tokio::spawn(async move { call(&state, user, endpoint, method, args).await })
}

/// Holds the book's entity row and, in the same transaction, runs
/// `change`, so the change commits exactly when the gate opens.
async fn hold_with(book: &Book, sql: &str, args: Vec<Sql>) -> Tx {
	let gate = hold(book).await;
	gate.execute(Statement { sql: sql.into(), args }).await.unwrap();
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
	waiting(book, 1).await;
	gate.commit().await.unwrap();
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
	waiting(&book, 1).await;
	gate.commit().await.unwrap();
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
	waiting(&book, 1).await;
	gate.commit().await.unwrap();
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
	let gate = book.state.db.begin().await.unwrap();
	gate.execute(Statement {
		sql: "SELECT id FROM account WHERE id=$1 FOR UPDATE".into(),
		args: vec![Sql::Uuid(peer.id.uuid())],
	})
	.await
	.unwrap();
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
	waiting_for_any(&book, 1).await;
	let delete = household(&book, "account", "delete", json!({"accountId": target.id.to_string()}));
	waiting_for_any(&book, 2).await;
	gate.commit().await.unwrap();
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
