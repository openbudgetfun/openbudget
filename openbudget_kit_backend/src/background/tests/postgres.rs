//! Run serially in the dedicated rehearsal database by `recovery/rehearse.py`.
//! Each race starts two runners on a multi-thread runtime while a gate
//! transaction holds the row they need, waits until PostgreSQL itself
//! reports both blocked, then releases the gate. Without the row lock both
//! runners would read the row unstamped and both would send.
use openbudget_db::Read;
use openbudget_db::Tx;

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

async fn gate(db: &Db, table: &str, key: uuid::Uuid) -> Tx {
	let tx = db.begin().await.unwrap();
	tx.execute(Statement {
		sql: format!("SELECT id FROM \"{table}\" WHERE id=$1 FOR UPDATE"),
		args: vec![openbudget_db::Value::Uuid(key)],
	})
	.await
	.unwrap();
	tx
}

// A timed delay cannot prove contention. Use a separate connection and wait
// until PostgreSQL reports both runners blocked on the row lock.
async fn waiting(db: &Db, count: i64) {
	let query = "SELECT count(*) FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock'
 AND query LIKE '%FOR UPDATE%'";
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
	.expect("runners never waited on the row");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_runners_send_one_notice_reminder() {
	let out = Arc::new(Recorder::default());
	let s = state(database().await, Some(out.clone()));
	let owner = person(&s.db, Some("race-notice@example.com")).await;
	let e = budget(&s.db, owner, "Race", "Europe/London").await;
	let n = notice(&s, owner, &e, "Race Council", "RACE-1").await;
	let now = at("2026-12-11T09:00:00Z");

	let held = gate(&s.db, "notice", n.id.uuid()).await;
	let (a, b) = (s.clone(), s.clone());
	let left = tokio::spawn(async move { notice_reminders(&a, now).await });
	let right = tokio::spawn(async move { notice_reminders(&b, now).await });
	waiting(&s.db, 2).await;
	held.commit().await.unwrap();
	let (l, r) = (left.await.unwrap().unwrap(), right.await.unwrap().unwrap());

	let mine: Vec<_> = out
		.keyed()
		.into_iter()
		.filter(|(m, _)| m.to == "race-notice@example.com")
		.collect();
	assert_eq!(mine.len(), 1, "exactly one runner sent");
	assert_eq!(l.done + r.done, 1);
	let stamped = Notice::query()
		.filter(|r| r.id.eq(n.id))
		.one(&s.db)
		.await
		.unwrap();
	assert_eq!(stamped.last_reminded_on, Some(day("2026-12-11")));
}

// Count sessions blocked on any lock while touching the notice table: the
// edit waits either on its own row lock or, without one, on its UPDATE.
async fn waiting_on_notice(db: &Db, count: i64) {
	let query = "SELECT count(*) FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock'
 AND query LIKE '%notice%'";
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
	.expect("the runner and the edit never waited on the notice");
}

/// A reminder and a `notice/update` racing on one notice: the reminder is
/// queued first, the edit second. The edit must keep the reminder's
/// `last_reminded_on` (or the next sweep would email again the same day)
/// and the reminder must keep the edit's note.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_notice_edit_during_a_reminder_keeps_its_stamp() {
	let out = Arc::new(Recorder::default());
	let s = state(database().await, Some(out.clone()));
	let owner = person(&s.db, Some("race-edit@example.com")).await;
	let e = budget(&s.db, owner, "Race edit", "Europe/London").await;
	let n = notice(&s, owner, &e, "Edit Council", "EDIT-1").await;
	let now = at("2026-12-11T09:00:00Z");

	let held = gate(&s.db, "notice", n.id.uuid()).await;
	let a = s.clone();
	let runner = tokio::spawn(async move { notice_reminders(&a, now).await });
	waiting_on_notice(&s.db, 1).await;
	let b = s.clone();
	let id = n.id.to_string();
	let edit = tokio::spawn(async move {
		crate::api::planning::service_call(
			&b,
			owner,
			"notice",
			"update",
			&json!({"noticeId": id, "update": {"note": "Appeal posted"}}),
		)
		.await
	});
	waiting_on_notice(&s.db, 2).await;
	held.commit().await.unwrap();
	assert_eq!(runner.await.unwrap().unwrap().done, 1);
	let edited = edit.await.unwrap().unwrap();
	assert_eq!(edited["note"], "Appeal posted");

	let stored = Notice::query()
		.filter(|r| r.id.eq(n.id))
		.one(&s.db)
		.await
		.unwrap();
	assert_eq!(stored.last_reminded_on, Some(day("2026-12-11")));
	assert_eq!(stored.note.as_deref(), Some("Appeal posted"));
	// The next hourly sweep the same day sends nothing more.
	assert_eq!(
		notice_reminders(&s, at("2026-12-11T10:00:00Z"))
			.await
			.unwrap()
			.done,
		0
	);
	let mine = out
		.keyed()
		.into_iter()
		.filter(|(m, _)| m.to == "race-edit@example.com")
		.count();
	assert_eq!(mine, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_runners_send_one_invoice_reminder() {
	let out = Arc::new(Recorder::default());
	let s = state(database().await, Some(out.clone()));
	let owner = person(&s.db, Some("race-invoice@example.com")).await;
	let e = budget(&s.db, owner, "Race Ltd", "Europe/London").await;
	let i = sent_invoice(&s, owner, &e, "race-customer@example.com").await;
	let now = at("2026-12-28T12:00:00Z");

	let held = gate(&s.db, "invoice", i.id.uuid()).await;
	let (a, b) = (s.clone(), s.clone());
	let left = tokio::spawn(async move { invoice_reminders(&a, now).await });
	let right = tokio::spawn(async move { invoice_reminders(&b, now).await });
	waiting(&s.db, 2).await;
	held.commit().await.unwrap();
	left.await.unwrap().unwrap();
	right.await.unwrap().unwrap();

	let mine: Vec<_> = out
		.keyed()
		.into_iter()
		.filter(|(m, _)| m.to == "race-customer@example.com")
		.collect();
	assert_eq!(mine.len(), 1, "exactly one runner sent");
	let rows = InvoiceDelivery::query()
		.filter(|d| d.invoice_id.eq(i.id) & d.kind.eq("reminder".to_owned()))
		.count(&s.db)
		.await
		.unwrap();
	assert_eq!(rows, 1);
	let after = Invoice::query()
		.filter(|r| r.id.eq(i.id))
		.one(&s.db)
		.await
		.unwrap();
	assert_eq!(after.reminders_sent, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_instances_never_run_one_job_at_once() {
	let db = database().await;
	// Two server instances: separate states, separate pools, one database.
	let first = state(db.clone(), None);
	let second = state(database().await, None);
	let held = JobLock::acquire(&first, "notice-reminders")
		.await
		.unwrap()
		.expect("free");
	assert!(
		JobLock::acquire(&second, "notice-reminders")
			.await
			.unwrap()
			.is_none()
	);
	let job = Job::new(
		"notice-reminders",
		Duration::from_secs(60),
		Duration::from_secs(5),
		|_, _| async { panic!("must not run while another instance holds the job") },
	);
	assert_eq!(
		tick(&second, &job, at("2026-12-11T09:00:00Z")).await,
		Tick::Busy
	);
	// Another job is not held up.
	let other = JobLock::acquire(&second, "invoice-reminders")
		.await
		.unwrap()
		.expect("free");
	other.release().await;
	held.release().await;
	let again = JobLock::acquire(&second, "notice-reminders")
		.await
		.unwrap()
		.expect("released");
	again.release().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_sweeps_and_a_late_settlement_charge_an_expired_hold_once() {
	use crate::api::guide::completions::CompletionUsage;
	use crate::api::guide::usage;
	let db = database().await;
	let first = state(db.clone(), None);
	let second = state(database().await, None);
	let owner = person(&first.db, Some("race-expired-hold@example.com")).await;
	let now = chrono::Utc::now();
	let attempt = uuid::Uuid::new_v4();
	openbudget_db::NewAgentUsageReservation {
		attempt_id: attempt,
		user_id: owner,
		purpose: "privateAi".into(),
		period_start: now - chrono::Duration::days(1),
		period_end: now + chrono::Duration::days(29),
		reserved_micro_usd: 7_000,
		state: "reserved".into(),
		reserved_at: now - chrono::Duration::minutes(10),
		expires_at: now - chrono::Duration::minutes(5),
		usage_record_id: None,
	}
	.insert(&db)
	.await
	.unwrap();

	// Hold the owner's metering lock so all three wait on it together.
	let held = db.begin().await.unwrap();
	held.execute(Statement {
		sql: "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))".into(),
		args: vec![openbudget_db::Value::Text(format!("agent-usage-owner:{owner}"))],
	})
	.await
	.unwrap();
	let (a, b) = (first.clone(), second.clone());
	let left = tokio::spawn(async move { charge_expired_holds(&a, now).await });
	let right = tokio::spawn(async move { charge_expired_holds(&b, now).await });
	let late_db = first.db.clone();
	let late = tokio::spawn(async move {
		let charge = usage::Charge {
			usage: CompletionUsage {
				prompt_tokens: 3,
				cached_tokens: 0,
				completion_tokens: 4,
			},
			conversation_id: None,
			provider: "enclave",
			model: Some("deepseek-v4-1-flash"),
			cost_micro_usd: Some(42),
		};
		usage::settle(&late_db, attempt, owner, usage::Purpose::PrivateAi, charge, chrono::Utc::now()).await
	});
	let query = "SELECT count(*) FROM pg_stat_activity
 WHERE datname=current_database() AND wait_event_type='Lock'
 AND query LIKE '%pg_advisory_xact_lock%'";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = db.fetch(Statement { sql: query.into(), args: vec![] }).await.unwrap();
			if matches!(&rows[0][0], openbudget_db::Value::Int(n) if *n >= 3) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the sweeps and the settlement never waited on the owner's lock");
	held.commit().await.unwrap();
	let swept = left.await.unwrap().unwrap().done + right.await.unwrap().unwrap().done;
	let settled = late.await.unwrap();

	// First what was charged: one record, and the balance moved once.
	let records = openbudget_db::AgentUsageRecord::query()
		.filter(|r| r.user_id.eq(owner))
		.all(&db)
		.await
		.unwrap();
	assert_eq!(records.len(), 1, "one charge, whoever won: {records:?}");
	let spent: i64 = records.iter().map(|r| r.cost_micro_usd).sum();
	// Then who charged it, and that each caller says so.
	match spent {
		// A sweep won: it alone counts the hold, and the settlement is told
		// its counts do not match the recorded charge.
		7_000 => {
			assert_eq!(swept, 1, "the sweep that charged counts it, the other does not");
			assert!(matches!(settled, Err(usage::UsageError::Failure(usage::ReservationFailure::AttemptConflict))));
		}
		// The settlement won: neither sweep charged or counts anything.
		42 => {
			assert_eq!(swept, 0);
			assert!(settled.is_ok());
		}
		other => panic!("charged {other}"),
	}
}
