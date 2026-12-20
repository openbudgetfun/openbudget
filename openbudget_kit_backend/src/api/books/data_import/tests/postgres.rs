//! Run serially in the dedicated rehearsal database. Each test starts independent
//! writers on a multi-thread runtime and observes their blocked database sessions.
use openbudget_db::Connection;
use openbudget_db::Read;
use openbudget_db::Statement;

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

async fn waiting(f: &F, count: i64) {
	let query = "SELECT count(*) FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock'
 AND query LIKE '%FOR UPDATE%'";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = f
				.db()
				.fetch(Statement {
					sql: query.into(),
					args: vec![],
				})
				.await
				.unwrap();
			if matches!(&rows[0][0],openbudget_db::Value::Int(n) if *n==count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("writers never waited on the entity row");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires a disposable PostgreSQL cluster"]
async fn racing_imports_share_source_links() {
	let f = std::sync::Arc::new(F::in_db(database().await).await);
	let a = f.ynab().await;
	let b = f.ynab().await;
	let gate = begin_locked(&f.state, f.k).await.unwrap();
	let start = |r: Value| {
		let f = f.clone();
		tokio::spawn(async move { f.ok("applyStep", json!({"importId":r["id"]})).await })
	};
	let left = start(a.clone());
	let right = start(b.clone());
	waiting(&f, 2).await;
	gate.commit().await.unwrap();
	let p = left.await.unwrap();
	let q = right.await.unwrap();
	assert_eq!(
		p["progress"]["accountsCreated"].as_i64().unwrap()
			+ q["progress"]["accountsCreated"].as_i64().unwrap(),
		4
	);
	f.apply(&a["id"]).await;
	f.apply(&b["id"]).await;
	assert_eq!(f.banks().await.len(), 4);
	assert_eq!(f.rows().await.len(), 5);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires a disposable PostgreSQL cluster"]
async fn concurrent_replacement_keeps_one_part() {
	let f = std::sync::Arc::new(F::in_db(database().await).await);
	let key = f.start("otherCsv").await;
	let gate = begin_locked(&f.state, f.k).await.unwrap();
	let start = |part: &'static str| {
		let f = f.clone();
		let args = json!({"importId":key,"fileName":"one.csv","partIndex":0,"base64Part":part});
		tokio::spawn(async move { f.ok("addFilePart", args).await })
	};
	let left = start("YQ==");
	let right = start("Yg==");
	waiting(&f, 2).await;
	gate.commit().await.unwrap();
	for r in [left.await.unwrap(), right.await.unwrap()] {
		assert_eq!(r["fileNames"], json!(["one.csv"]));
	}
	let parts = DataImportBlob::query()
		.filter(|p| {
			p.data_import_id
				.eq(id::<DataImport>(&json!({"id":key}), "id").unwrap())
		})
		.all(f.db())
		.await
		.unwrap();
	assert!(matches!(single(&parts).content.as_str(), "YQ==" | "Yg=="));
}
