//! Races on a real PostgreSQL, run by `recovery/rehearse.py`. Each test
//! holds the budget's write lock, starts two writers through the real
//! routes, waits until PostgreSQL reports both blocked, then lets them go.
//! Without the lock each of these would let both writers through.

use openbudget_db::Statement;

use super::*;

async fn database() -> openbudget_db::Db {
	// Sole database transport is the private Unix socket created by the harness.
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

async fn server() -> T {
	T::in_db(database().await).await
}

fn start(t: &T, path: &'static str, args: Value) -> tokio::task::JoinHandle<Result<Value, Refused>> {
	let t = t.clone();
	tokio::spawn(async move { t.call(Some(&t.me), path, args).await })
}

/// Waits until PostgreSQL reports `count` sessions blocked on a lock while
/// running a statement that contains `like`.
async fn waiting(t: &T, like: &str, count: i64) {
	let query = format!(
		"SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock' AND query LIKE '{like}'"
	);
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = t
				.db()
				.fetch(Statement {
					sql: query.clone(),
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
	.expect("writers never waited on the lock");
}

async fn race(t: &T, eid: Id<Entity>, path: &'static str, a: Value, b: Value) -> (Result<Value, Refused>, Result<Value, Refused>) {
	let gate = begin_locked(&t.state, eid).await.unwrap();
	let left = start(t, path, a);
	let right = start(t, path, b);
	waiting(t, "%FOR UPDATE%", 2).await;
	gate.commit().await.unwrap();
	(left.await.unwrap(), right.await.unwrap())
}

fn one_refused(pair: (Result<Value, Refused>, Result<Value, Refused>)) -> (Value, Refused) {
	match pair {
		(Ok(row), Err(refused)) | (Err(refused), Ok(row)) => (row, refused),
		other => panic!("expected one refusal: {other:?}"),
	}
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_saves_of_one_receipt_make_one_draft() {
	let t = server().await;
	let bytes = text_pdf(&["RECEIPT", "Total: GBP 24.00"]);
	let stage = t.stage(t.book, false, &bytes, "application/pdf", "Receipt.pdf").await;
	let save = json!({"entityId":t.book,"receiptId":stage["receiptId"],"date":DATE,"lines":t.lines(2400),"review":{"currencyCode":"GBP","totalMinor":2400}});
	let (a, b) = race(&t, t.book, "receipt/saveDraft", save.clone(), save).await;
	assert_eq!(a.unwrap()["id"], b.unwrap()["id"]);
	assert_eq!(t.journals().await.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_keeps_of_one_upload_keep_it_once() {
	let t = server().await;
	let bytes = retriable_photo();
	let upload = t.stage(t.personal, true, &bytes, "image/jpeg", "Photo.jpg").await;
	let at = json!({"entityId":t.personal,"receiptId":upload["receiptId"]});
	let (a, b) = race(&t, t.personal, "receipt/keepInInbox", at.clone(), at).await;
	assert_eq!(a.unwrap(), b.unwrap());
	let row = t.row(&upload["receiptId"]).await.unwrap();
	assert!(row.optimized);
	assert!(!t.exists(&url_path(&upload_url(&upload))).await);
	assert!(t.exists(row.storage_path.as_deref().unwrap()).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn the_eighth_pending_stage_goes_to_one_of_two_callers() {
	let t = server().await;
	let begin = json!({"entityId":t.personal,"fileName":"Scan.pdf","mimeType":"application/pdf","sizeBytes":100});
	for _ in 0..7 {
		t.ok(&t.me, "receipt/beginInboxUpload", begin.clone()).await;
	}
	let (_, refused) = one_refused(race(&t, t.personal, "receipt/beginInboxUpload", begin.clone(), begin).await);
	assert_eq!(refused.code, BAD);
	assert_eq!(refused.message, "Finish or discard a pending receipt before choosing another.");
	let pending = ReceiptAttachment::query()
		.filter(|r| r.entity_id.eq(t.personal) & r.expires_at.is_not_null())
		.count(t.db())
		.await
		.unwrap();
	assert_eq!(pending, 8);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn the_twenty_fifth_receipt_goes_to_one_of_two_journals_callers() {
	let t = server().await;
	let posted = t.post(2400).await;
	let journal: Id<Journal> = id(&posted, "id").unwrap();
	for n in 0..24 {
		NewReceiptAttachment {
			entity_id: t.book,
			journal_id: Some(journal),
			file_name: format!("{n}.pdf"),
			mime_type: "application/pdf".into(),
			size_bytes: 100,
			expires_at: None,
			inbox_upload: false,
			inbox_kept_at: None,
			digest: Some("synthetic".into()),
			storage_path: None,
			optimized: false,
			original_size_bytes: None,
			review: None,
			title: None,
			page_count: None,
			read_date: None,
			read: false,
		}
		.insert(t.db())
		.await
		.unwrap();
	}
	let bytes = scanned_pdf();
	let a = t.stage(t.book, false, &bytes, "application/pdf", "A.pdf").await;
	let b = t.stage(t.book, false, &bytes, "application/pdf", "B.pdf").await;
	let attach = |s: &Value| json!({"entityId":t.book,"receiptId":s["receiptId"],"journalId":posted["id"]});
	let (_, refused) = one_refused(race(&t, t.book, "receipt/attach", attach(&a), attach(&b)).await);
	assert_eq!(refused.message, "This journal has reached its receipt limit.");
	let attached = ReceiptAttachment::query()
		.filter(|r| r.journal_id.eq(Some(journal)))
		.count(t.db())
		.await
		.unwrap();
	assert_eq!(attached, 25);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_identical_links_make_one() {
	let t = server().await;
	let upload = t.stage(t.personal, true, &scanned_pdf(), "application/pdf", "Scan.pdf").await;
	t.ok(&t.me, "receipt/keepInInbox", json!({"entityId":t.personal,"receiptId":upload["receiptId"]}))
		.await;
	let card = t.account(t.personal, "Card", "GBP").await;
	let link = json!({"entityId":t.personal,"documentId":upload["receiptId"],"accountId":card.id});
	let (a, b) = race(&t, t.personal, "document/link", link.clone(), link).await;
	assert_eq!(a.unwrap()["id"], b.unwrap()["id"]);
	let links = DocumentLink::query()
		.filter(|l| l.account_id.eq(Some(card.id)))
		.count(t.db())
		.await
		.unwrap();
	assert_eq!(links, 1);
}

/// A second upload of one stage waits for the first on the unique storage
/// path and is then refused, never stored twice.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_second_upload_waits_for_the_first_and_is_refused() {
	let t = server().await;
	let bytes = scanned_pdf();
	let upload = t
		.ok(&t.me, "receipt/beginInboxUpload", json!({"entityId":t.personal,"fileName":"Scan.pdf","mimeType":"application/pdf","sizeBytes":bytes.len()}))
		.await;
	let url = upload_url(&upload);
	// The first upload, still in flight: its object is written, not committed.
	let first = t.db().begin().await.unwrap();
	storage::put(&first, &url_path(&url), "application/pdf", &bytes).await.unwrap();
	let second = {
		let t = t.clone();
		let (url, bytes) = (url.clone(), bytes.clone());
		tokio::spawn(async move { t.binary(&url, Some(&bytes)).await.status })
	};
	waiting(&t, "%object_blob%", 1).await;
	first.commit().await.unwrap();
	assert_eq!(second.await.unwrap(), StatusCode::CONFLICT);
	let stored = openbudget_db::ObjectBlob::query()
		.filter(|b| b.storage_path.eq(url_path(&url)))
		.count(t.db())
		.await
		.unwrap();
	assert_eq!(stored, 1);
}
