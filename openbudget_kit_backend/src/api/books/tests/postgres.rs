//! Run serially in the dedicated rehearsal database. Each test starts independent
//! writers on a multi-thread runtime and observes their blocked database sessions.
use super::*;
use openbudget_db::Read;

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

async fn book() -> F {
	F::in_db(database().await, "GBP").await
}

fn start(f: &F, m: &'static str, v: Value) -> tokio::task::JoinHandle<Outcome<Value>> {
	let caller = f.clone();
	tokio::spawn(async move { caller.call(m, v).await })
}

// A timed delay cannot prove contention. Use a separate connection and wait
// until PostgreSQL itself reports all writers blocked on the entity lock.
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

async fn race(f: &F, m: &'static str, a: Value, b: Value) -> (Outcome<Value>, Outcome<Value>) {
	let gate = begin_locked(&f.state, f.k).await.unwrap();
	let left = start(f, m, a);
	let right = start(f, m, b);
	waiting(f, 2).await;
	gate.commit().await.unwrap();
	(left.await.unwrap(), right.await.unwrap())
}
fn one_winner(pair: (Outcome<Value>, Outcome<Value>)) -> Value {
	match pair {
		(Ok(row), Err(err)) | (Err(err), Ok(row)) => {
			assert_eq!(err.code, BAD);
			row
		}
		other => panic!("expected one rejection: {other:?}"),
	}
}
async fn events(f: &F, action: &str) -> Vec<Value> {
	f.events()
		.await
		.into_iter()
		.filter(|r| r["action"] == action)
		.collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn enables_seed_one_chart() {
	let f = book().await;
	let (a, b) = race(&f, "enableLedger", json!({}), json!({})).await;
	assert_eq!(a.unwrap(), b.unwrap());
	let chart = f.ok("listAccounts", json!({})).await;
	let rows = chart.as_array().unwrap();
	assert_eq!(
		rows.len(),
		openbudget_core::ledger::chart_for_books("GB", "company")
			.unwrap()
			.len() + 1
	);
	for k in ["code", "systemRole"] {
		let fields = rows
			.iter()
			.filter_map(|r| r[k].as_str())
			.collect::<Vec<_>>();
		assert_eq!(
			fields.len(),
			fields
				.iter()
				.collect::<std::collections::HashSet<_>>()
				.len()
		);
	}
	let linked = f.acc().await.ledger_account_id.unwrap();
	assert_eq!(rows.iter().filter(|r| r["id"] == json!(linked)).count(), 1);
	assert_eq!(events(&f, "ledgerEnabled").await.len(), 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn posts_have_one_winner() {
	let f = book().await;
	let j = f.draft(&f.journal().await).await;
	let v = json!({"journalId":j["id"]});
	let winner = one_winner(race(&f, "postJournal", v.clone(), v).await);
	assert_eq!(winner["status"], "posted");
	assert_eq!(f.ok("listJournals", json!({})).await[0]["status"], "posted");
	assert_eq!(events(&f, "journalPosted").await.len(), 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn reviewed_post_waits_for_draft_save() {
	let f = book().await;
	let chart = f.chart().await;
	let a = account(&chart, "1001");
	let b = account(&chart, "3200");
	let old = f.post(&entry(&a, &b, 1000)).await;
	let original = entry(&a, &b, 5000);
	let j = f.draft(&original).await;
	let key = id::<Journal>(&j, "id").unwrap();
	let latest = merge(entry(&a, &b, 7500), json!({"reference":"Updated"}));
	let (tx, e) = write(&f.state, f.user, f.k, RoleLevel::Books, Operation::Ledger)
		.await
		.unwrap();
	let post = start(
		&f,
		"postReviewedJournal",
		json!({"journalId":key,"confirmation":original}),
	);
	waiting(&f, 1).await;
	journal::change(&tx, &e, f.user, "saveDraftJournal", &latest, Some(key))
		.await
		.unwrap();
	tx.commit().await.unwrap();
	assert_eq!(
		post.await.unwrap().unwrap_err().code,
		"JournalDraftChangedException"
	);
	let stored = Journal::query()
		.filter(|r| r.id.eq(key))
		.one(f.db())
		.await
		.unwrap();
	assert_eq!(stored.status, "draft");
	assert!(stored.posted_at.is_none() && stored.posted_by.is_none());
	let rows = f.lines(&j).await;
	assert_eq!(rows[0]["debitMinor"], 7500);
	assert_eq!(rows[1]["creditMinor"], 7500);
	let before = f.trial(D).await;
	assert_eq!(before["totalDebitMinor"], 1000);
	assert_eq!(before["totalCreditMinor"], 1000);
	let posted = events(&f, "journalPosted").await;
	assert_eq!(posted.len(), 1);
	assert_eq!(posted[0]["subjectId"], old["id"]);
	let confirmed = f
		.ok(
			"postReviewedJournal",
			json!({"journalId":key,"confirmation":latest}),
		)
		.await;
	assert_eq!(confirmed["reference"], "Updated");
	assert_eq!(confirmed["status"], "posted");
	let after = f.trial(D).await;
	assert_eq!(after["totalDebitMinor"], 8500);
	assert_eq!(after["totalCreditMinor"], 8500);
	assert_eq!(events(&f, "journalPosted").await.len(), 2);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn reversals_create_one_mirror() {
	let f = book().await;
	let chart = f.chart().await;
	let j = f
		.post(&entry(
			&account(&chart, "5600"),
			&account(&chart, "1001"),
			5000,
		))
		.await;
	let v = json!({"journalId":j["id"],"date":D});
	let rev = one_winner(race(&f, "reverseJournal", v.clone(), v).await);
	assert_eq!(rev["reversalOfJournalId"], j["id"]);
	let page = f.ok("listJournals", json!({})).await;
	let rows = page.as_array().unwrap();
	assert_eq!(rows.len(), 2);
	assert_eq!(
		rows.iter().find(|r| r["id"] == j["id"]).unwrap()["status"],
		"reversed"
	);
	let trial = f.trial(D).await;
	assert_eq!(trial["totalDebitMinor"], 10000);
	assert_eq!(trial["totalCreditMinor"], 10000);
	assert!(
		trial["rows"]
			.as_array()
			.unwrap()
			.iter()
			.all(|r| r["netMinor"] == 0)
	);
	assert_eq!(events(&f, "journalReversed").await.len(), 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn committed_lock_rejects_waiting_post() {
	let f = book().await;
	let j = f.draft(&f.journal().await).await;
	let (tx, e) = write(&f.state, f.user, f.k, RoleLevel::Books, Operation::Ledger)
		.await
		.unwrap();
	let post = start(&f, "postJournal", json!({"journalId":j["id"]}));
	waiting(&f, 1).await;
	journal::set_lock(&tx, &e, f.user, date(&json!({"d":D}), "d").unwrap())
		.await
		.unwrap();
	tx.commit().await.unwrap();
	assert_eq!(post.await.unwrap().unwrap_err().code, BAD);
	assert_eq!(f.ok("listJournals", json!({})).await[0]["status"], "draft");
	assert_eq!(f.ok("getLockDate", json!({})).await["lockDate"], j["date"]);
	assert!(events(&f, "journalPosted").await.is_empty());
	assert_eq!(events(&f, "lockSet").await.len(), 1);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn lock_writers_keep_one_row() {
	let f = book().await;
	f.chart().await;
	let (a, b) = race(
		&f,
		"setLockDate",
		json!({"lockDate":D}),
		json!({"lockDate":"2026-03-11"}),
	)
	.await;
	assert_eq!(a.unwrap()["id"], b.unwrap()["id"]);
	assert_eq!(
		LedgerPeriodLock::query()
			.filter(|l| l.entity_id.eq(f.k))
			.all(f.db())
			.await
			.unwrap()
			.len(),
		1
	);
	assert_eq!(events(&f, "lockSet").await.len(), 2);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn bank_selections_post_once() {
	let r = register::Register::in_db(database().await).await;
	let f = &r.f;
	let chart = f.chart().await;
	let t = r.imported(-1250).await["transaction"].clone();
	let v = json!({"accountId":f.a,"transactionId":t["id"],"revision":t["revision"],"categoryId":account(&chart,"5600")});
	let (a, b) = race(f, "bankJournal", v.clone(), v).await;
	assert_eq!(a.unwrap()["id"], b.unwrap()["id"]);
	assert_eq!(
		f.ok("listJournals", json!({}))
			.await
			.as_array()
			.unwrap()
			.len(),
		1
	);
	assert_eq!(events(f, "journalPosted").await.len(), 1);
	assert_eq!(f.trial(D).await["totalDebitMinor"], 1250);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn issues_allocate_sequential_numbers() {
	let f = book().await;
	f.ok("saveProfile", json!({"input":sales::profile()})).await;
	let c = f
		.ok("saveContact", json!({"input":sales::customer()}))
		.await;
	let a = sales::new_id(&f, &c).await;
	let b = sales::new_id(&f, &c).await;
	let (x, y) = race(&f, "issue", json!({"invoiceId":a}), json!({"invoiceId":b})).await;
	let mut serials =
		[x.unwrap(), y.unwrap()].map(|v| v["invoice"]["number"].as_str().unwrap().to_owned());
	serials.sort();
	assert_eq!(serials, ["INV-0001", "INV-0002"]);
	assert_eq!(
		f.ok("profile", json!({})).await["nextNumberPreview"],
		"INV-0003"
	);
}
