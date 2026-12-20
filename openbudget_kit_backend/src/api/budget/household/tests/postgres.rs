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
/// one-legged transfer or a balance its rows do not explain.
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
	deleted.expect("the delete wins either way");
	// The transfer either landed first and was unwound by the delete, or
	// found the account gone.
	if let Err(error) = moved {
		assert!([NOT_FOUND, VALIDATION, FORBIDDEN].contains(&error.code), "{} {}", error.code, error.message);
	}
	let gone = Account::query().filter(|a| a.id.eq(doomed.id)).first(&book.state.db).await.unwrap();
	assert!(gone.is_none());
	let left = Transaction::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.unwrap();
	assert!(left.is_empty(), "{left:?}");
	let legs: Vec<Id<Transaction>> = left.iter().map(|t| t.id).collect();
	let transfers = Transfer::query()
		.filter(|t| t.from_transaction_id.in_list(legs.clone()) | t.to_transaction_id.in_list(legs))
		.count(&book.state.db)
		.await
		.unwrap();
	assert_eq!(transfers, 0);
	assert_eq!(book.reload(source.id).await.balance_minor, 0);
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
