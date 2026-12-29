//! Run serially in the dedicated rehearsal database by `recovery/rehearse.py`.
//! Two syncs of one connection start on a multi-thread runtime while a gate
//! transaction holds the connection row, wait until PostgreSQL itself
//! reports both blocked, one on that row and one on the budget the first
//! holds, then the gate is released.
use std::sync::Arc;

use openbudget_db::Connection;
use openbudget_db::Read;
use openbudget_db::Statement;

use super::*;

async fn database() -> openbudget_db::Db {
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
	openbudget_db::connect_and_migrate(&url, 6).await.unwrap()
}

/// Answers by path, so two syncs can share it in any order.
struct Bank;
#[async_trait]
impl Provider for Bank {
	async fn post(&self, path: &str, _body: Value) -> Result<Vec<u8>, ApiError> {
		let reply = match path {
			"/accounts/get" => json!({"accounts":[
				{"account_id":"a","name":"Everyday","type":"depository","balances":{"current":"91.23","iso_currency_code":"GBP"}},
				{"account_id":"b","name":"Card","type":"credit","balances":{"current":10}}]}),
			"/transactions/sync" => {
				json!({"added":[movement("posted", "1.23")],"has_more":false,"next_cursor":"next"})
			}
			other => panic!("unexpected provider request {other}"),
		};
		Ok(reply.to_string().into_bytes())
	}
}

// A timed delay cannot prove contention. Use a separate connection and wait
// until PostgreSQL reports both syncs blocked: the first on the connection
// row, the second on the budget.
async fn waiting(db: &openbudget_db::Db, count: i64) {
	let query = "SELECT count(*) FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock'
 AND (query LIKE '%plaid_connection%' OR query LIKE '%FROM entity%')";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = db
				.fetch(Statement {
					sql: query.into(),
					args: vec![],
				})
				.await
				.unwrap();
			if matches!(&rows[0][0], openbudget_db::Value::Int(n) if *n == count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the syncs never waited on the connection");
}

/// Two syncs of one connection: one imports, the other is told the
/// connection changed. Each bank account and movement exists once, and the
/// connection is not marked failed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_syncs_of_one_connection_import_once() {
	let b = Book::in_db(database().await, "sandbox").await;
	b.fake.exchange();
	b.fake.queue("/accounts/get", json!({"accounts":[]}));
	b.fake.queue(
		"/transactions/sync",
		json!({"added":[],"has_more":false,"next_cursor":"start"}),
	);
	let linked = b
		.call("exchangePublicToken", json!({"publicToken":"race"}))
		.await
		.unwrap();
	let connection: Id<PlaidConnection> =
		parse_id(linked["id"].as_str().unwrap(), "id").unwrap();
	let db = b.state.db.clone();

	let gate = db.begin().await.unwrap();
	gate.execute(Statement {
		sql: "SELECT id FROM plaid_connection WHERE id=$1 FOR UPDATE".into(),
		args: vec![openbudget_db::Value::Uuid(connection.uuid())],
	})
	.await
	.unwrap();
	let start = || {
		let state = b.state.clone();
		let user = b.user;
		let args = json!({"connectionId": connection.to_string()});
		tokio::spawn(async move {
			let bank = Arc::new(Bank);
			handle(&state, user, "syncConnection", WireFormat::Json, args, Some(&*bank)).await
		})
	};
	let (left, right) = (start(), start());
	waiting(&db, 2).await;
	gate.commit().await.unwrap();
	let outcomes = [left.await.unwrap(), right.await.unwrap()];
	let refused: Vec<_> = outcomes.iter().filter_map(|r| r.as_ref().err()).collect();
	assert_eq!(outcomes.iter().filter(|r| r.is_ok()).count(), 1);
	assert_eq!(refused.len(), 1);
	assert_eq!(refused[0].code, "ValidationException");
	assert_eq!(refused[0].message, "The bank connection changed. Try again.");

	let accounts = Account::query()
		.filter(|a| a.plaid_connection_id.eq(Some(connection)))
		.all(&db)
		.await
		.unwrap();
	let mut ids: Vec<_> = accounts
		.iter()
		.filter_map(|a| a.plaid_account_id.clone())
		.collect();
	ids.sort();
	assert_eq!(ids, ["a", "b"]);
	let everyday = accounts
		.iter()
		.find(|a| a.plaid_account_id.as_deref() == Some("a"))
		.unwrap();
	let movements = Transaction::query()
		.filter(|t| t.account_id.eq(everyday.id) & t.external_id.eq(Some("posted".to_owned())))
		.all(&db)
		.await
		.unwrap();
	assert_eq!(movements.len(), 1);
	let row = PlaidConnection::query()
		.filter(|r| r.id.eq(connection))
		.one(&db)
		.await
		.unwrap();
	assert_eq!(row.sync_status, "synced");
	assert_eq!(row.transactions_cursor.as_deref(), Some("next"));
}
