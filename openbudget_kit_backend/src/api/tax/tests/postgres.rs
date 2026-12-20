//! PostgreSQL races for the tax line writer, ported from the earlier server's
//! `tax_line_edit_lock_order_concurrency_test`, plus its report snapshot test.
//!
//! `recovery/rehearse.py` runs these serially in a disposable database. Each
//! race starts independent writers on a multi-thread runtime and proceeds
//! only once PostgreSQL itself reports them blocked on a lock: no sleep is
//! taken as proof of contention.
//!
//! The register writer locks the entity row `FOR UPDATE` before anything
//! else. The tax line writer must take that lock first too, so a tax edit
//! can only ever queue behind a money write and never hold a row the money
//! write still needs.

use std::sync::Arc;

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::header;
use openbudget_db::Connection;
use openbudget_db::Db;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::Value as Sql;
use serde_json::Value;
use serde_json::json;

use super::Book;
use super::Spec;
use super::line_with;

async fn database() -> Db {
	// Sole database transport is the private Unix socket created by the harness.
	let folder = std::env::var("HISTORY_SOCKET").unwrap();
	let token = folder.strip_prefix("/tmp/native-history-").unwrap();
	assert!(
		!token.is_empty()
			&& token
				.bytes()
				.all(|c| c.is_ascii_alphanumeric() || c == b'_')
	);
	let directory = std::path::Path::new(&folder);
	assert_eq!(directory.canonicalize().unwrap(), directory);
	let name = std::env::var("HISTORY_DB").unwrap();
	let suffix = name.strip_prefix("synthetic_history_").unwrap();
	assert!(suffix.len() == 32 && suffix.bytes().all(|c| c.is_ascii_hexdigit()));
	let socket = folder.replace('/', "%2F");
	let url = format!("postgres://synthetic@{socket}:5432/{name}?sslmode=disable");
	openbudget_db::connect_and_migrate(&url, 8).await.unwrap()
}

/// Waits until exactly `count` other sessions of this database are blocked
/// on a lock, as PostgreSQL reports it.
async fn waiting(db: &Db, count: i64) {
	let sql = "SELECT count(*) FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock' AND pid<>pg_backend_pid()";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = db.fetch(Statement::new(sql, vec![])).await.unwrap();
			if rows[0][0] == Sql::Int(count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.unwrap_or_else(|_| panic!("PostgreSQL never showed {count} blocked writer(s)"));
}

/// Holds one row lock in its own open transaction.
async fn hold(db: &Db, table: &str, id: uuid::Uuid) -> openbudget_db::Tx {
	let gate = db.begin().await.unwrap();
	gate.fetch(Statement::new(
		format!("SELECT id FROM \"{table}\" WHERE id=$1 FOR UPDATE"),
		vec![Sql::Uuid(id)],
	))
	.await
	.unwrap();
	gate
}

fn bearer(token: &str) -> HeaderMap {
	let mut headers = HeaderMap::new();
	headers.insert(
		header::AUTHORIZATION,
		HeaderValue::from_str(&format!("Bearer {token}")).unwrap(),
	);
	headers
}

async fn profiled() -> (Arc<Book>, String) {
	let (book, token) = Book::signed_in(database().await, Spec::default()).await;
	book.save_profile(&book.entity).await.unwrap();
	(Arc::new(book), token)
}

fn code_it(line: &TransactionLine) -> Value {
	json!({"transactionLineId": line.id.to_string(), "taxCategoryCode": "gb.ind.employment"})
}

async fn stored_line(book: &Book, line: &TransactionLine) -> Option<TransactionLine> {
	TransactionLine::query()
		.filter(|l| l.id.eq(line.id))
		.first(&book.state.db)
		.await
		.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_line_edit_queues_behind_a_create_on_the_entity_and_both_commit() {
	let (book, token) = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.plain(&account).await;

	// The create takes the entity lock, then stops on the account row its
	// new transaction refers to, still holding the entity.
	let gate = hold(&book.state.db, "account", account.id.uuid()).await;
	let creator = {
		let state = book.state.clone();
		let headers = bearer(&token);
		let body = Bytes::from(
			json!({"input": {
				"accountId": account.id.to_string(),
				"date": "2026-06-16",
				"amountMinor": -1500,
				"description": "Created while coding one line",
				"lines": [],
			}})
			.to_string(),
		);
		tokio::spawn(async move {
			Box::pin(crate::api::budget::dispatch(
				&state,
				"transaction",
				"create",
				&headers,
				&body,
			))
			.await
			.map(|response| response.expect("a register method").status())
		})
	};
	waiting(&book.state.db, 1).await;

	let coder = {
		let book = book.clone();
		let args = code_it(&target);
		tokio::spawn(async move { book.call("setLineTax", args).await })
	};
	// The tax edit is now queued on the entity row the create holds.
	waiting(&book.state.db, 2).await;

	gate.commit().await.unwrap();
	let created = creator.await.unwrap();
	let coded = coder.await.unwrap();
	assert!(
		created.as_ref().is_ok_and(|s| s.is_success()),
		"{created:?}"
	);
	assert!(coded.is_ok(), "{coded:?}");

	let stored = stored_line(&book, &target).await.unwrap();
	assert_eq!(
		stored.tax_category_code.as_deref(),
		Some("gb.ind.employment")
	);
	let rows = Transaction::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.all(&book.state.db)
		.await
		.unwrap();
	assert_eq!(rows.len(), 2, "both writes commit exactly once");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_line_edit_that_finds_its_header_moved_once_it_holds_the_entity_writes_nothing() {
	let (book, _) = profiled().await;
	let from = book.named_account(&book.entity, "GBP", "From").await;
	let to = book.named_account(&book.entity, "GBP", "To").await;
	let target = book.plain(&from).await;
	let header = Transaction::query()
		.filter(|t| t.id.eq(target.transaction_id))
		.one(&book.state.db)
		.await
		.unwrap();

	// The tax edit discovers the line and header, then waits for the entity.
	let gate = hold(&book.state.db, "entity", book.entity.id.uuid()).await;
	let coder = {
		let book = book.clone();
		let args = code_it(&target);
		tokio::spawn(async move { book.call("setLineTax", args).await })
	};
	waiting(&book.state.db, 1).await;

	// Move the header and its cached balance in one committed transaction,
	// keeping the discovered line: the exact stale state the edit must reject
	// once it holds the entity.
	let mover = book.state.db.begin().await.unwrap();
	for (sql, args) in [
		(
			"UPDATE \"transaction\" SET account_id=$1 WHERE id=$2",
			vec![Sql::Uuid(to.id.uuid()), Sql::Uuid(header.id.uuid())],
		),
		(
			"UPDATE account SET balance_minor=balance_minor-$1 WHERE id=$2",
			vec![Sql::Int(header.amount_minor), Sql::Uuid(from.id.uuid())],
		),
		(
			"UPDATE account SET balance_minor=balance_minor+$1 WHERE id=$2",
			vec![Sql::Int(header.amount_minor), Sql::Uuid(to.id.uuid())],
		),
	] {
		mover.execute(Statement::new(sql, args)).await.unwrap();
	}
	mover.commit().await.unwrap();

	gate.commit().await.unwrap();
	let error = coder.await.unwrap().expect_err("the moved header is stale");
	assert_eq!(error.code, "ValidationException");
	assert!(error.message.contains("concurrently"), "{}", error.message);

	let stored = stored_line(&book, &target).await.unwrap();
	assert_eq!(stored.tax_category_code, None);
	let moved = Transaction::query()
		.filter(|t| t.id.eq(header.id))
		.one(&book.state.db)
		.await
		.unwrap();
	assert_eq!(moved.account_id, to.id);
	let lines = TransactionLine::query()
		.filter(|l| l.transaction_id.eq(header.id))
		.all(&book.state.db)
		.await
		.unwrap();
	assert_eq!(
		lines.len(),
		1,
		"the rejected edit neither replaces nor duplicates lines"
	);
}

/// Port of "then every query sees one committed snapshot": a report taken
/// while a recoding write is still open reads only committed lines. This is
/// a snapshot test, not a race: PostgreSQL never shows uncommitted rows, so
/// no lock is involved and weakening one cannot make it fail.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_report_during_an_open_recode_reads_only_committed_lines() {
	let (book, _) = profiled().await;
	let account = book.account(&book.entity, "GBP").await;
	let target = book.coded(&account, 10000, "gb.ind.employment").await;
	let args = json!({"entityId": book.entity.id.to_string(), "startYear": 2026});

	let open = book.state.db.begin().await.unwrap();
	open.execute(Statement::new(
		"UPDATE transaction_line SET tax_category_code=$1 WHERE id=$2",
		vec![
			Sql::Text("gb.ind.self_employment".into()),
			Sql::Uuid(target.id.uuid()),
		],
	))
	.await
	.unwrap();
	let during = book.call("getReport", args.clone()).await.unwrap();
	open.commit().await.unwrap();
	let after = book.call("getReport", args).await.unwrap();

	assert_eq!(
		line_with(&during, "gb.ind.employment").unwrap()["amountMinor"],
		10000
	);
	assert!(line_with(&during, "gb.ind.self_employment").is_none());
	assert!(line_with(&after, "gb.ind.employment").is_none());
	assert_eq!(
		line_with(&after, "gb.ind.self_employment").unwrap()["amountMinor"],
		10000
	);
}
