//! Run serially in the dedicated rehearsal database by `recovery/rehearse.py`:
//! every scenario again on the database production uses, and what only it
//! can show, two writers at once.

use openbudget_db::Connection as _;
use openbudget_db::Read as _;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;

use super::*;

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
	openbudget_db::connect_and_migrate(&url, 6).await.unwrap()
}

macro_rules! on_postgres {
	($($name:ident),+ $(,)?) => {
		$(
			#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
			#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
			async fn $name() {
				Box::pin(scenarios::$name(Book::on(database().await).await)).await;
			}
		)+
	};
}

every_scenario!(on_postgres);

/// Waits until PostgreSQL reports `count` sessions blocked on a budget's
/// row: a timed delay cannot prove contention.
async fn blocked(db: &Db, count: i64) {
	let query = "SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() \
		AND wait_event_type='Lock' AND query LIKE '%FROM entity%'";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = db.fetch(Statement::new(query, vec![])).await.unwrap();
			if rows[0][0] == Sql::Int(count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the writers never waited for the budget");
}

/// Two readings of one bank and an entry the person types, all at once:
/// each payment is in the account once, and the balance is exact.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn readings_and_an_entry_at_once_add_each_payment_once() {
	let b = std::sync::Arc::new(Book::on(database().await).await);
	let account = b.account("Everyday", Some((20_000, 9))).await;
	let connection = Uuid::now_v7();
	let first = Bank {
		connection,
		..Bank::holding(0, &[("start", 5, -100, "Cafe")])
	};
	b.link(&first, &account).await;
	let gate = b.state.db.begin().await.unwrap();
	gate.execute(Statement::new(
		"SELECT id FROM entity WHERE id=$1 FOR UPDATE",
		vec![Sql::Uuid(b.entity.uuid())],
	))
	.await
	.unwrap();
	let read = || {
		let b = b.clone();
		tokio::spawn(async move {
			let bank = Bank {
				connection,
				..Bank::holding(
					0,
					&[
						("start", 5, -150, "Cafe"),
						("a", 2, -10, "Bus"),
						("b", 2, -10, "Bus"),
						("c", 1, -7, "Shop"),
					],
				)
			};
			b.read(&bank).await
		})
	};
	let (one, two) = (read(), read());
	let typed = {
		let (b, account) = (b.clone(), account.clone());
		tokio::spawn(async move { b.typed(&account, 0, -1_000, "Dinner").await })
	};
	blocked(&b.state.db, 3).await;
	gate.commit().await.unwrap();
	one.await.unwrap().unwrap();
	two.await.unwrap().unwrap();
	typed.await.unwrap();
	assert_eq!(
		b.balance(&account).await,
		20_000 - 150 - 10 - 10 - 7 - 1_000
	);
	assert_eq!(b.rows(&account).await.len(), 6);
}
