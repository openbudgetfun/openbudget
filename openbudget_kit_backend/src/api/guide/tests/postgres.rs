//! The usage ledger's money guarantees under real contention. Run serially
//! by `recovery/rehearse.py` in a disposable PostgreSQL database: each test
//! holds the owner's advisory lock, starts writers on a multi-thread
//! runtime, waits until PostgreSQL reports them blocked on that lock, then
//! lets them race.
//!
//! The SQLite tests of the same ledger prove sequential idempotence only:
//! one in-memory connection runs every write one after the other.

use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentUsageRecord;
use openbudget_db::Connection;
use openbudget_db::AgentUsageReservation;
use openbudget_db::Db;
use openbudget_db::Id;
use openbudget_db::NewAgentUsageRecord;
use openbudget_db::NewAgentUsageReservation;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Value;
use uuid::Uuid;

use super::support;
use crate::api::guide::completions::CompletionUsage;
use crate::api::guide::usage;
use crate::api::guide::usage::Charge;
use crate::api::guide::usage::Purpose;
use crate::api::guide::usage::ReservationFailure;
use crate::api::guide::usage::UsageError;
use crate::api::state::BackendState;
use crate::billing::INCLUDED_AGENT_USAGE_MICRO_USD;
use crate::billing::PLUS_PLAN_ID;

async fn database() -> Db {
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
	openbudget_db::connect_and_migrate(&url, 8).await.unwrap()
}

/// A subscribed person in a fresh state over the rehearsal database.
async fn subscriber() -> (BackendState, Id<AuthAccount>) {
	let state = BackendState::new_with_providers(database().await, "https://app.openbudget.test", b"guide-postgres-races", None, |_| None)
		.expect("state");
	let (user, _) = support::person(&state, &format!("{}@openbudget.test", Uuid::new_v4().simple())).await;
	support::subscribe(&state, user, PLUS_PLAN_ID).await;
	(state, user)
}

/// Holds the owner's metering lock, the one every reserve, settle and
/// release takes first, in a transaction of its own.
async fn gate(db: &Db, user: Id<AuthAccount>) -> openbudget_db::Tx {
	let gate = db.begin().await.unwrap();
	gate.execute(Statement::new(
		"SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
		vec![Value::Text(format!("agent-usage-owner:{user}"))],
	))
	.await
	.unwrap();
	gate
}

/// Waits until PostgreSQL itself reports `count` sessions blocked on an
/// advisory lock (a timed delay cannot prove contention). Answers false
/// when every writer finished without ever waiting, which only happens if
/// the lock is gone; the test then checks its invariant before failing on
/// the missing contention, so a weakened lock shows what it breaks.
async fn blocked(db: &Db, count: i64, finished: impl Fn() -> bool) -> bool {
	let sql = "SELECT count(*) FROM pg_stat_activity
		WHERE datname=current_database() AND wait_event_type='Lock' AND wait_event='advisory'";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = db.fetch(Statement::new(sql, vec![])).await.unwrap();
			if rows[0][0] == Value::Int(count) {
				return true;
			}
			if finished() {
				return false;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the writers neither waited nor finished")
}

fn tokens() -> CompletionUsage {
	CompletionUsage {
		prompt_tokens: 12_000,
		cached_tokens: 0,
		completion_tokens: 400,
	}
}

async fn records(db: &Db, user: Id<AuthAccount>) -> Vec<AgentUsageRecord> {
	AgentUsageRecord::query().filter(|r| r.user_id.eq(user)).all(db).await.unwrap()
}

async fn holds(db: &Db, user: Id<AuthAccount>) -> Vec<AgentUsageReservation> {
	AgentUsageReservation::query().filter(|r| r.user_id.eq(user)).all(db).await.unwrap()
}

/// Spends the allowance down to `left`, as charges already settled.
async fn spend_to(db: &Db, user: Id<AuthAccount>, left: i64) {
	let spent = INCLUDED_AGENT_USAGE_MICRO_USD - left;
	if spent <= 0 {
		return;
	}
	NewAgentUsageRecord {
		user_id: user,
		conversation_id: None,
		provider: "zen".into(),
		model: "earlier".into(),
		prompt_tokens: 0,
		cached_tokens: 0,
		completion_tokens: 0,
		cost_micro_usd: spent,
		allowance_period_start: None,
		allowance_period_end: None,
	}
	.insert(db)
	.await
	.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_reader_holds_cannot_both_reserve_past_the_allowance() {
	let (state, user) = subscriber().await;
	let hold = usage::reader_reservation_micro_usd();
	// Room for one full hold and half of another: a second hold would
	// commit money the period does not have.
	spend_to(&state.db, user, hold.min(INCLUDED_AGENT_USAGE_MICRO_USD) * 3 / 2).await;
	let gate = gate(&state.db, user).await;
	let now = Utc::now();
	let spawn = |db: Db| tokio::spawn(async move { usage::reserve(&db, Uuid::new_v4(), user, Purpose::Reader, None, now).await });
	let (left, right) = (spawn(state.db.clone()), spawn(state.db.clone()));
	let contended = blocked(&state.db, 2, || left.is_finished() && right.is_finished()).await;
	gate.commit().await.unwrap();
	let outcomes = [left.await.unwrap(), right.await.unwrap()];
	let granted = outcomes.iter().filter(|o| o.is_ok()).count();
	assert_eq!(granted, 1, "{outcomes:?}");
	assert!(
		outcomes
			.iter()
			.any(|o| matches!(o, Err(UsageError::Api(e)) if e.code == "AgentAllowanceExhaustedException")),
		"{outcomes:?}"
	);
	let held: i64 = holds(&state.db, user).await.iter().map(|h| h.reserved_micro_usd).sum();
	let spent: i64 = records(&state.db, user).await.iter().map(|r| r.cost_micro_usd).sum();
	assert!(spent + held <= INCLUDED_AGENT_USAGE_MICRO_USD + hold, "held {held} after spending {spent}");
	assert!(contended, "the reserves never waited on the owner lock");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_chat_turns_for_one_owner_cannot_both_hold_the_allowance() {
	let (state, user) = subscriber().await;
	let gate = gate(&state.db, user).await;
	let now = Utc::now();
	let spawn = |db: Db| tokio::spawn(async move { usage::reserve(&db, Uuid::new_v4(), user, Purpose::Chat, None, now).await });
	let (left, right) = (spawn(state.db.clone()), spawn(state.db.clone()));
	let contended = blocked(&state.db, 2, || left.is_finished() && right.is_finished()).await;
	gate.commit().await.unwrap();
	let outcomes = [left.await.unwrap(), right.await.unwrap()];
	assert_eq!(outcomes.iter().filter(|o| o.is_ok()).count(), 1, "{outcomes:?}");
	assert!(outcomes.iter().any(|o| matches!(o, Err(UsageError::ChatInFlight))), "{outcomes:?}");
	assert_eq!(holds(&state.db, user).await.len(), 1);
	assert!(contended, "the reserves never waited on the owner lock");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_hold_settled_twice_at_once_is_charged_once() {
	let (state, user) = subscriber().await;
	let attempt = Uuid::new_v4();
	usage::reserve(&state.db, attempt, user, Purpose::Chat, None, Utc::now()).await.expect("hold");
	let gate = gate(&state.db, user).await;
	let spawn = |db: Db| {
		tokio::spawn(async move { usage::settle(&db, attempt, user, Purpose::Chat, Charge::zen(tokens(), None), Utc::now()).await })
	};
	let (left, right) = (spawn(state.db.clone()), spawn(state.db.clone()));
	let contended = blocked(&state.db, 2, || left.is_finished() && right.is_finished()).await;
	gate.commit().await.unwrap();
	let (left, right) = (left.await.unwrap().expect("settle"), right.await.unwrap().expect("replay"));
	assert_eq!(left.usage_record_id, right.usage_record_id);
	let charged = records(&state.db, user).await;
	assert_eq!(charged.len(), 1, "one completion, one charge");
	assert_eq!(charged[0].cost_micro_usd, tokens().cost_micro_usd().unwrap());
	assert_eq!(holds(&state.db, user).await[0].state, usage::SETTLED);
	assert!(contended, "the settlements never waited on the owner lock");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_hold_settled_and_released_at_once_ends_one_way() {
	let (state, user) = subscriber().await;
	let attempt = Uuid::new_v4();
	usage::reserve(&state.db, attempt, user, Purpose::Chat, None, Utc::now()).await.expect("hold");
	let gate = gate(&state.db, user).await;
	let db = state.db.clone();
	let settle =
		tokio::spawn(async move { usage::settle(&db, attempt, user, Purpose::Chat, Charge::zen(tokens(), None), Utc::now()).await });
	let db = state.db.clone();
	let release = tokio::spawn(async move { usage::release(&db, attempt, user, Purpose::Chat).await });
	let contended = blocked(&state.db, 2, || settle.is_finished() && release.is_finished()).await;
	gate.commit().await.unwrap();
	let (settled, released) = (settle.await.unwrap(), release.await.unwrap().expect("release"));
	let hold = holds(&state.db, user).await.remove(0);
	let charged = records(&state.db, user).await;
	match hold.state.as_str() {
		// Settled first: the release leaves the charge alone.
		usage::SETTLED => {
			assert!(settled.is_ok());
			assert_eq!(released.state, usage::SETTLED);
			assert_eq!(charged.len(), 1);
			assert_eq!(hold.usage_record_id, Some(charged[0].id));
		}
		// Released first: the late settlement is refused and charges nothing.
		usage::RELEASED => {
			assert!(matches!(settled, Err(UsageError::Failure(ReservationFailure::AttemptConflict))), "{settled:?}");
			assert!(charged.is_empty());
			assert_eq!(hold.usage_record_id, None);
		}
		other => panic!("the hold ended {other}"),
	}
	assert!(contended, "the settlement and release never waited on the owner lock");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn pruning_during_blocked_reserves_never_removes_a_live_hold() {
	let (state, user) = subscriber().await;
	let now = Utc::now();
	let live = usage::reserve(&state.db, Uuid::new_v4(), user, Purpose::Chat, None, now).await.expect("live chat hold");
	// A hold that expired long ago, past the retention window.
	let stale = NewAgentUsageReservation {
		attempt_id: Uuid::new_v4(),
		user_id: user,
		purpose: Purpose::Reader.as_str().into(),
		period_start: live.period_start,
		period_end: live.period_end,
		reserved_micro_usd: 1,
		state: usage::RESERVED.into(),
		reserved_at: now - Duration::days(usage::RESERVATION_RETENTION_DAYS + 2),
		expires_at: now - Duration::days(usage::RESERVATION_RETENTION_DAYS + 1),
		usage_record_id: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	let gate = gate(&state.db, user).await;
	let db = state.db.clone();
	let reader = tokio::spawn(async move { usage::reserve(&db, Uuid::new_v4(), user, Purpose::Reader, None, now).await });
	let contended = blocked(&state.db, 1, || reader.is_finished()).await;
	// The prune runs to completion while a reserve for the same owner is
	// mid-flight, and takes no lock the reserve holds.
	let pruned = usage::prune_reservations(&state.db, Utc::now()).await.expect("prune");
	gate.commit().await.unwrap();
	let fresh = reader.await.unwrap().expect("reader hold");
	assert!(pruned >= 1);
	let rows = holds(&state.db, user).await;
	assert!(rows.iter().all(|r| r.id != stale.id), "the stale hold is pruned");
	for id in [live.id, fresh.id] {
		let row = rows.iter().find(|r| r.id == id).expect("a live hold was pruned");
		assert_eq!(row.state, usage::RESERVED);
	}
	assert!(contended, "the reserve never waited on the owner lock");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn concurrent_owners_cannot_both_claim_the_same_attempt_id() {
	let (state, alice) = subscriber().await;
	let (bob, _) = support::person(&state, &format!("{}@openbudget.test", Uuid::new_v4().simple())).await;
	support::subscribe(&state, bob, PLUS_PLAN_ID).await;
	let attempt = Uuid::new_v4();
	// Each owner takes their own lock; the attempt lock is the one they share.
	let gate = state.db.begin().await.unwrap();
	gate.execute(Statement::new(
		"SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
		vec![Value::Text(format!("agent-usage-attempt:{attempt}"))],
	))
	.await
	.unwrap();
	let now = Utc::now();
	let spawn = |db: Db, owner: Id<AuthAccount>| tokio::spawn(async move { usage::reserve(&db, attempt, owner, Purpose::Reader, None, now).await });
	let (left, right) = (spawn(state.db.clone(), alice), spawn(state.db.clone(), bob));
	let contended = blocked(&state.db, 2, || left.is_finished() && right.is_finished()).await;
	gate.commit().await.unwrap();
	let outcomes = [left.await.unwrap(), right.await.unwrap()];
	assert_eq!(outcomes.iter().filter(|o| o.is_ok()).count(), 1, "{outcomes:?}");
	assert!(
		outcomes.iter().any(|o| matches!(o, Err(UsageError::Failure(ReservationFailure::AttemptConflict)))),
		"{outcomes:?}"
	);
	let claimed = AgentUsageReservation::query().filter(|r| r.attempt_id.eq(attempt)).count(&state.db).await.unwrap();
	assert_eq!(claimed, 1);
	assert!(contended, "the reserves never waited on the attempt lock");
}
