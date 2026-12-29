//! Run serially in the dedicated rehearsal database by `recovery/rehearse.py`:
//! every scenario again on the database production uses, and what only it
//! can show, two readers at the same instant.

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
				Box::pin(scenarios::$name(Home::on(database().await).await)).await;
			}
		)+
	};
}

every_scenario!(on_postgres);

/// Twelve readers let go at one instant, on as many threads as there are:
/// one has the connection, and one refresh is made.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn readers_on_every_thread_spend_a_refresh_token_once() {
	let h = std::sync::Arc::new(Home::on(database().await).await);
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let id = h.link(None).await;
	for _ in 0..5 {
		h.edit(id, |row| row.access_until = Some(leptoskit_db::now()))
			.await;
		h.monzo
			.set(|bank| bank.slow = std::time::Duration::from_millis(30));
		let start = std::sync::Arc::new(tokio::sync::Barrier::new(12));
		let readers = (0..12)
			.map(|_| {
				let (h, start) = (h.clone(), start.clone());
				tokio::spawn(async move {
					start.wait().await;
					h.read(id).await
				})
			})
			.collect::<Vec<_>>();
		for reader in readers {
			assert!(matches!(reader.await.unwrap(), Read::Done | Read::Busy));
		}
		h.monzo.set(|bank| assert_eq!(bank.spent_twice, 0));
		assert_eq!(h.read(id).await, Read::Done);
	}
}
