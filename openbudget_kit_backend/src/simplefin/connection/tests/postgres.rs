//! Run serially in the dedicated rehearsal database by `recovery/rehearse.py`:
//! every scenario again on the database production uses.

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
			#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
			#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
			async fn $name() {
				Box::pin(scenarios::$name(Home::on(database().await).await)).await;
			}
		)+
	};
}

every_scenario!(on_postgres);
