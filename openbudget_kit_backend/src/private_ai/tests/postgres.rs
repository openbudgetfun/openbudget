//! The relay's holds and the privacy switch under real contention, through
//! the real routes. Run serially by `recovery/rehearse.py` in a disposable
//! PostgreSQL database: each test holds the lock the writers take first,
//! starts them on a multi-thread runtime, waits until PostgreSQL reports
//! them blocked on it, then lets them race.
//!
//! The SQLite tests of the same rules prove sequential behaviour only.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::http::StatusCode;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Db;
use openbudget_db::Id;
use openbudget_db::NewAgentUsageRecord;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::UserSettings;
use openbudget_db::Value;
use serde_json::json;
use uuid::Uuid;

use super::fake;
use super::fake::FakeEnclave;
use super::fake::sealed;
use crate::api::guide::tests::support;
use crate::api::guide::usage;
use crate::api::state::BackendState;
use crate::billing::INCLUDED_AGENT_USAGE_MICRO_USD;
use crate::billing::PRIVATE_PLAN_ID;
use crate::private_ai::config;
use crate::private_ai::metrics;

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
	openbudget_db::connect_and_migrate(&url, 16).await.unwrap()
}

/// A Private subscriber in a fresh state over the rehearsal database.
async fn subscriber() -> (BackendState, Id<AuthAccount>, String) {
	let state = BackendState::new_with_providers(database().await, "https://app.openbudget.test", b"private-ai-postgres-races", None, |name| {
		(name == config::API_KEY).then(|| fake::KEY.to_owned())
	})
	.expect("state");
	let (user, token) = support::person(&state, &format!("{}@openbudget.test", Uuid::new_v4().simple())).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	(state, user, token)
}

/// Holds the advisory lock `key` in a transaction of its own.
async fn gate(db: &Db, key: String) -> openbudget_db::Tx {
	let gate = db.begin().await.unwrap();
	gate.fetch(Statement::new(
		"SELECT true FROM pg_advisory_xact_lock(hashtextextended($1, 0))",
		vec![Value::Text(key)],
	))
	.await
	.unwrap();
	gate
}

/// Waits until PostgreSQL itself reports `count` sessions blocked on an
/// advisory lock. Answers false when every writer finished without
/// waiting, which only happens if the lock is gone; the test then checks
/// its invariant before failing on the missing contention.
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

async fn spend_to(db: &Db, user: Id<AuthAccount>, left: i64) {
	NewAgentUsageRecord {
		user_id: user,
		conversation_id: None,
		provider: "zen".into(),
		model: "earlier".into(),
		prompt_tokens: 0,
		cached_tokens: 0,
		completion_tokens: 0,
		cost_micro_usd: INCLUDED_AGENT_USAGE_MICRO_USD - left,
		allowance_period_start: None,
		allowance_period_end: None,
	}
	.insert(db)
	.await
	.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn six_racing_sealed_requests_forward_at_most_four() {
	let (state, user, token) = subscriber().await;
	let enclave = FakeEnclave::gated(|_| sealed(Some("prompt=10,completion=10,cost_usd=0.0001"), 200));
	let router = fake::router(&state, &enclave);
	let gate = gate(&state.db, format!("agent-usage-owner:{user}")).await;
	let calls: Vec<_> = (0..6)
		.map(|_| {
			let router = router.clone();
			let request = fake::chat(Some(&token), &[], 2000);
			tokio::spawn(async move { fake::send(&router, request).await.status })
		})
		.collect();
	let contended = blocked(&state.db, 6, || calls.iter().all(|c| c.is_finished())).await;
	gate.commit().await.unwrap();

	// Four reach the enclave and wait there; the rest are refused.
	let wait_for_four = async {
		while enclave.entered.load(Ordering::SeqCst) < usage::MAX_PRIVATE_HOLDS
			&& calls.iter().filter(|c| c.is_finished()).count() < 6 - usage::MAX_PRIVATE_HOLDS
		{
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	};
	tokio::time::timeout(std::time::Duration::from_secs(30), wait_for_four).await.expect("progress");
	enclave.open(6);
	let mut statuses = Vec::new();
	for call in calls {
		statuses.push(call.await.unwrap());
	}
	let forwarded = statuses.iter().filter(|s| **s == StatusCode::OK).count();
	let refused = statuses.iter().filter(|s| **s == StatusCode::TOO_MANY_REQUESTS).count();
	assert_eq!(enclave.sent_count(), usage::MAX_PRIVATE_HOLDS, "{statuses:?}");
	assert_eq!((forwarded, refused), (4, 2), "{statuses:?}");
	let holds = fake::holds(&state, user).await;
	assert_eq!(holds.len(), 4);
	assert!(holds.iter().all(|h| h.state == usage::SETTLED));
	assert_eq!(fake::charges(&state, user).await.iter().map(|c| c.cost_micro_usd).sum::<i64>(), 400);
	assert!(contended, "the requests never waited on the owner's metering lock");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_racing_requests_cannot_both_hold_the_last_of_the_allowance() {
	let (state, user, token) = subscriber().await;
	let hold = metrics::chat_hold_micro_usd(config::CHAT_MODELS[0].1, 2000);
	// What is left covers one whole hold, and half of a second.
	spend_to(&state.db, user, hold + hold / 2).await;
	let enclave = FakeEnclave::answering(|_| sealed(None, 200));
	let router = fake::router(&state, &enclave);
	let gate = gate(&state.db, format!("agent-usage-owner:{user}")).await;
	let calls: Vec<_> = (0..2)
		.map(|_| {
			let router = router.clone();
			let request = fake::chat(Some(&token), &[], 2000);
			tokio::spawn(async move { fake::send(&router, request).await.status })
		})
		.collect();
	let contended = blocked(&state.db, 2, || calls.iter().all(|c| c.is_finished())).await;
	gate.commit().await.unwrap();
	let mut statuses = Vec::new();
	for call in calls {
		statuses.push(call.await.unwrap());
	}
	statuses.sort();
	// The first to hold took a whole hold; the second saw it, and what was
	// left no longer covered another.
	assert_eq!(statuses, [StatusCode::OK, StatusCode::TOO_MANY_REQUESTS]);
	assert_eq!(enclave.sent_count(), 1);
	let charged: i64 = fake::charges(&state, user).await.iter().filter(|c| c.provider == "enclave").map(|c| c.cost_micro_usd).sum();
	assert_eq!(charged, hold);
	assert!(contended, "the requests never waited on the owner's metering lock");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_caller_who_leaves_is_settled_and_a_failure_is_released() {
	let (state, user, token) = subscriber().await;
	let enclave = FakeEnclave::gated(|request| {
		if request.headers.iter().any(|(n, v)| n == "x-tinfoil-max-output-tokens" && v == "7") {
			Err(crate::private_ai::transport::EnclaveError::NotSent)
		} else {
			sealed(Some("prompt=3,completion=4,cost_usd=0.000042"), 200)
		}
	});
	let router = fake::router(&state, &enclave);
	let left = tokio::spawn({
		let (router, request) = (router.clone(), fake::chat(Some(&token), &[], 2000));
		async move { fake::send(&router, request).await }
	});
	let failing = tokio::spawn({
		let (router, request) = (router.clone(), fake::chat(Some(&token), &[("x-tinfoil-max-output-tokens", "7")], 2000));
		async move { fake::send(&router, request).await.status }
	});
	while enclave.entered.load(Ordering::SeqCst) < 2 {
		tokio::time::sleep(std::time::Duration::from_millis(5)).await;
	}
	left.abort();
	enclave.open(2);
	assert_eq!(failing.await.unwrap(), StatusCode::BAD_GATEWAY);
	let settled = async {
		loop {
			let holds = fake::holds(&state, user).await;
			if holds.iter().any(|h| h.state == usage::SETTLED) && holds.iter().any(|h| h.state == usage::RELEASED) {
				return;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	};
	tokio::time::timeout(std::time::Duration::from_secs(30), settled).await.expect("both finished");
	let charges = fake::charges(&state, user).await;
	assert_eq!(charges.len(), 1);
	assert_eq!(charges[0].cost_micro_usd, 42);
	let _ = Arc::clone(&enclave);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_first_switch_and_a_first_settings_read_make_one_settings_row() {
	let (state, user, token) = subscriber().await;
	let gate = gate(&state.db, format!("user-settings:{user}")).await;
	let switch = tokio::spawn({
		let (state, token) = (state.clone(), token.clone());
		async move { support::call(&state, &token, "/privateAi/setEnabled", json!({"enabled": true})).await.0 }
	});
	let read = tokio::spawn({
		let (state, token) = (state.clone(), token.clone());
		async move { support::call(&state, &token, "/settings/get", json!({})).await.0 }
	});
	let contended = blocked(&state.db, 2, || switch.is_finished() && read.is_finished()).await;
	gate.commit().await.unwrap();
	assert_eq!(switch.await.unwrap(), StatusCode::OK);
	assert_eq!(read.await.unwrap(), StatusCode::OK);
	let rows = UserSettings::query().filter(|s| s.user_id.eq(user)).all(&state.db).await.unwrap();
	assert_eq!(rows.len(), 1);
	assert!(rows[0].private_guide);
	assert!(contended, "the first writes never waited on the settings lock");
}
