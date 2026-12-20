//! Ported in part from the earlier server's reader_usage_test: the
//! reservation ledger the reader and the guide share. The reader's HTTP and
//! WebSocket routes, its job store and its attempt races belong to the
//! reader workstream and are listed as not ported in this slice's report.

use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentUsageReservation;
use openbudget_db::Id;
use openbudget_db::NewAgentUsageRecord;
use openbudget_db::NewEntitlement;
use uuid::Uuid;

use super::support;
use crate::api::guide::completions::CompletionUsage;
use crate::api::guide::usage;
use crate::api::guide::usage::Charge;
use crate::api::guide::usage::Purpose;
use crate::api::guide::usage::ReservationFailure;
use crate::api::guide::usage::UsageError;
use crate::api::state::BackendState;
use crate::billing::INCLUDED_AGENT_USAGE_MICRO_USD as ALLOWANCE;

/// The reader call the earlier suite settled: 393 micro-dollars.
const USAGE: CompletionUsage = CompletionUsage {
	prompt_tokens: 1000,
	cached_tokens: 500,
	completion_tokens: 200,
};

struct Reader {
	state: BackendState,
	user: Id<AuthAccount>,
	attempt: Uuid,
	now: DateTime<Utc>,
}

async fn reader() -> Reader {
	let state = support::state().await;
	let user = support::user(&state, &format!("{}@openbudget.test", Uuid::new_v4().simple())).await;
	Reader {
		state,
		user,
		attempt: Uuid::new_v4(),
		now: Utc::now(),
	}
}

impl Reader {
	async fn subscribe(&self, starts: DateTime<Utc>) {
		NewEntitlement {
			user_id: self.user,
			source: "stripe".into(),
			external_id: format!("sub-{}", self.user),
			status: "active".into(),
			plan_id: Some(crate::billing::PLUS_PLAN_ID.to_owned()),
			current_period_start: starts,
			current_period_end: self.now + Duration::days(30),
		}
		.insert(&self.state.db)
		.await
		.expect("entitlement");
	}

	/// Spends the allowance down to `remaining`.
	async fn leave(&self, remaining: i64) {
		NewAgentUsageRecord {
			user_id: self.user,
			conversation_id: None,
			provider: "zen".into(),
			model: crate::api::guide::pricing::ZEN_MODEL.into(),
			prompt_tokens: 0,
			cached_tokens: 0,
			completion_tokens: 0,
			cost_micro_usd: ALLOWANCE - remaining,
			allowance_period_start: None,
			allowance_period_end: None,
		}
		.insert(&self.state.db)
		.await
		.expect("usage");
	}

	async fn reserve_as(
		&self,
		attempt: Uuid,
		owner: Id<AuthAccount>,
		purpose: Purpose,
		at: DateTime<Utc>,
	) -> Result<AgentUsageReservation, UsageError> {
		usage::reserve(&self.state.db, attempt, owner, purpose, None, at).await
	}

	async fn reserve(&self) -> Result<AgentUsageReservation, UsageError> {
		self.reserve_as(self.attempt, self.user, Purpose::Reader, self.now).await
	}

	async fn settle(&self, at: DateTime<Utc>) -> Result<AgentUsageReservation, UsageError> {
		usage::settle(&self.state.db, self.attempt, self.user, Purpose::Reader, Charge::zen(USAGE, None), at).await
	}

	async fn release(&self) -> Result<AgentUsageReservation, UsageError> {
		usage::release(&self.state.db, self.attempt, self.user, Purpose::Reader).await
	}
}

fn failure(result: Result<AgentUsageReservation, UsageError>) -> ReservationFailure {
	match result {
		Err(UsageError::Failure(failure)) => failure,
		other => panic!("expected a reservation failure, got {other:?}"),
	}
}

fn code(result: Result<AgentUsageReservation, UsageError>) -> &'static str {
	match result {
		Err(UsageError::Api(error)) => error.code,
		other => panic!("expected an API error, got {other:?}"),
	}
}

#[tokio::test]
async fn counts_both_reader_and_chat_holds_against_one_balance() {
	let r = reader().await;
	r.subscribe(r.now - Duration::days(1)).await;
	r.leave(usage::reader_reservation_micro_usd()).await;
	r.reserve().await.expect("reader hold");
	let chat_id = Uuid::new_v4();
	let chat = r.reserve_as(chat_id, r.user, Purpose::Chat, r.now).await.expect("chat hold");
	assert_eq!(chat.reserved_micro_usd, 67_661);
	assert_eq!(
		code(r.reserve_as(Uuid::new_v4(), r.user, Purpose::Reader, r.now).await),
		"AgentAllowanceExhaustedException"
	);
	usage::release(&r.state.db, chat_id, r.user, Purpose::Chat).await.expect("release");
	assert_eq!(r.reserve().await.expect("replay").state, "reserved");
}

#[tokio::test]
async fn rejects_attempts_reused_across_owners_or_purposes() {
	let r = reader().await;
	r.subscribe(r.now - Duration::days(1)).await;
	r.reserve().await.expect("hold");
	let other = support::user(&r.state, &format!("{}@openbudget.test", Uuid::new_v4().simple())).await;
	assert_eq!(
		failure(r.reserve_as(r.attempt, other, Purpose::Reader, r.now).await),
		ReservationFailure::AttemptConflict
	);
	assert_eq!(
		failure(r.reserve_as(r.attempt, r.user, Purpose::Chat, r.now).await),
		ReservationFailure::AttemptConflict
	);
}

#[tokio::test]
async fn rejects_settlement_and_release_of_a_missing_reservation() {
	let r = reader().await;
	assert_eq!(failure(r.settle(r.now).await), ReservationFailure::ReservationMissing);
	assert_eq!(failure(r.release().await), ReservationFailure::ReservationMissing);
}

#[tokio::test]
async fn releases_a_hold_and_refuses_to_charge_it_later() {
	let r = reader().await;
	r.subscribe(r.now - Duration::days(1)).await;
	r.leave(usage::reader_reservation_micro_usd()).await;
	r.reserve().await.expect("hold");
	let released = r.release().await.expect("release");
	assert_eq!(released.state, "released");
	assert_eq!(r.release().await.expect("again").updated_at, released.updated_at);
	assert_eq!(r.reserve().await.expect("replay").state, "released");
	assert_eq!(failure(r.settle(r.now).await), ReservationFailure::AttemptConflict);
	assert_eq!(
		r.reserve_as(Uuid::new_v4(), r.user, Purpose::Reader, r.now).await.expect("new hold").state,
		"reserved"
	);
}

#[tokio::test]
async fn requires_entitlement_for_both_managed_features() {
	let r = reader().await;
	assert_eq!(code(r.reserve().await), "EntitlementRequiredException");
	assert_eq!(
		code(r.reserve_as(r.attempt, r.user, Purpose::Chat, r.now).await),
		"EntitlementRequiredException"
	);
}

#[tokio::test]
async fn pruning_retains_recent_replay_ids_and_all_settled_spend() {
	let r = reader().await;
	r.subscribe(r.now - Duration::days(60)).await;
	let old = r.now - Duration::days(32);
	let settled = r.reserve_as(r.attempt, r.user, Purpose::Reader, old).await.expect("hold");
	r.settle(old).await.expect("settle");
	let expired = r.reserve_as(Uuid::new_v4(), r.user, Purpose::Reader, old).await.expect("expired");
	let recent = r
		.reserve_as(Uuid::new_v4(), r.user, Purpose::Reader, r.now - Duration::days(1))
		.await
		.expect("recent");

	crate::api::guide::prune(&r.state).await.expect("prune");
	crate::api::guide::prune(&r.state).await.expect("prune again");

	let exists = |id: Id<AgentUsageReservation>| {
		let db = r.state.db.clone();
		async move {
			AgentUsageReservation::query()
				.filter(|row| row.id.eq(id))
				.first(&db)
				.await
				.expect("read")
				.is_some()
		}
	};
	assert!(!exists(settled.id).await);
	assert!(!exists(expired.id).await);
	assert!(exists(recent.id).await);
	let view = usage::view(&r.state.db, r.user, r.now).await.expect("view");
	assert_eq!(view["usedMicroUsd"], 393);
	assert_eq!(failure(r.settle(r.now).await), ReservationFailure::ReservationMissing);
}
