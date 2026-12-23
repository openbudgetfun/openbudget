//! Ported from the earlier server's reader_usage_test: the reservation
//! ledger behind the guide's chat holds and the reader's managed holds,
//! and the chat turns that spend it. Its attempt races are PostgreSQL
//! races in `postgres.rs`. The earlier reader's metering HTTP route and
//! WebSocket cancellation have no native counterpart; this slice's report
//! lists them.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentUsageReservation;
use openbudget_db::Id;
use openbudget_db::NewAgentUsageRecord;
use openbudget_db::NewEntitlement;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use super::support;
use crate::api::guide::completions::CompletionUsage;
use crate::api::guide::transport::GuideTransport;
use crate::api::guide::transport::ProviderRequest;
use crate::api::guide::transport::ProviderResponse;
use crate::api::guide::transport::TransportError;
use crate::api::guide::usage;
use crate::api::guide::usage::Charge;
use crate::api::guide::usage::Purpose;
use crate::api::guide::usage::ReservationFailure;
use crate::api::guide::usage::UsageError;
use crate::api::state::BackendState;
use crate::billing::EntitlementSource;
use crate::billing::EntitlementStatus;
use crate::billing::SubscriptionUpdate;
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
			provider_event_at: None,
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

	crate::background::prune_usage_holds(&r.state, Utc::now()).await.expect("prune");
	crate::background::prune_usage_holds(&r.state, Utc::now()).await.expect("prune again");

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

// ---------------------------------------------------------------------------
// The rest of the earlier ledger suite. The attempt races it ran with two
// sessions are real PostgreSQL races in `postgres.rs`; the in-memory SQLite
// tests here prove the same rules one call after another.
// ---------------------------------------------------------------------------

fn record_update(user: Id<AuthAccount>, source: EntitlementSource, external: &str, status: EntitlementStatus, start: DateTime<Utc>, end: DateTime<Utc>) -> SubscriptionUpdate {
	SubscriptionUpdate {
		user_id: user,
		source,
		external_id: external.to_owned(),
		status,
		current_period_start: start,
		current_period_end: end,
		plan_id: None,
	}
}

/// The earlier suite subscribed through the entitlement service, as a
/// payment rail reports it.
async fn rail(state: &BackendState, update: SubscriptionUpdate) {
	crate::billing::record(&state.db, &update).await.expect("entitlement");
}

fn close(a: DateTime<Utc>, b: DateTime<Utc>) -> bool {
	(a - b).num_milliseconds().abs() < 1
}

async fn used(r: &Reader, at: DateTime<Utc>) -> i64 {
	usage::view(&r.state.db, r.user, at).await.expect("view")["usedMicroUsd"].as_i64().expect("used")
}

#[tokio::test]
async fn reserves_a_server_priced_ceiling_and_replays_the_same_lease() {
	let r = reader().await;
	let starts = r.now - Duration::days(1);
	r.subscribe(starts).await;
	r.leave(usage::reader_reservation_micro_usd()).await;
	let first = r.reserve().await.expect("hold");
	let replay = r.reserve_as(r.attempt, r.user, Purpose::Reader, r.now + Duration::seconds(10)).await.expect("replay");
	assert_eq!(first.reserved_micro_usd, 319_661);
	assert_eq!(first.state, usage::RESERVED);
	assert!(close(first.period_start, starts));
	assert!(close(first.expires_at, r.now + Duration::minutes(5)));
	assert_eq!(replay.id, first.id);
	assert_eq!(replay.expires_at, first.expires_at);
}

#[tokio::test]
async fn uses_the_final_positive_balance_for_one_reader_attempt() {
	let r = reader().await;
	r.subscribe(r.now - Duration::days(1)).await;
	r.leave(1).await;
	assert_eq!(r.reserve().await.expect("hold").reserved_micro_usd, 1);
	assert_eq!(
		code(r.reserve_as(Uuid::new_v4(), r.user, Purpose::Reader, r.now).await),
		"AgentAllowanceExhaustedException"
	);
}

#[tokio::test]
async fn allows_separate_reader_holds_while_the_balance_covers_both() {
	let r = reader().await;
	r.subscribe(r.now - Duration::days(1)).await;
	r.leave(usage::reader_reservation_micro_usd() * 2).await;
	r.reserve().await.expect("first");
	let second = r.reserve_as(Uuid::new_v4(), r.user, Purpose::Reader, r.now).await.expect("second");
	assert_eq!(second.state, usage::RESERVED);
	assert_eq!(
		code(r.reserve_as(Uuid::new_v4(), r.user, Purpose::Reader, r.now).await),
		"AgentAllowanceExhaustedException"
	);
}

#[tokio::test]
async fn lets_chat_spend_the_final_positive_balance_and_records_actual_cost() {
	let r = reader().await;
	r.subscribe(r.now - Duration::days(1)).await;
	r.leave(1).await;
	let hold = r.reserve_as(r.attempt, r.user, Purpose::Chat, r.now).await.expect("hold");
	assert_eq!(hold.reserved_micro_usd, 1);
	usage::settle(&r.state.db, r.attempt, r.user, Purpose::Chat, Charge::zen(USAGE, None), r.now).await.expect("settle");
	assert_eq!(used(&r, r.now).await, ALLOWANCE - 1 + 393);
}

#[tokio::test]
async fn charges_token_usage_once_including_repeated_and_late_replays() {
	let r = reader().await;
	let starts = r.now - Duration::days(1);
	r.subscribe(starts).await;
	r.reserve().await.expect("hold");
	let both = [r.settle(r.now).await.expect("settle"), r.settle(r.now).await.expect("again")];
	let replay = r.settle(r.now + Duration::minutes(6)).await.expect("late replay");
	let user = r.user;
	let rows = openbudget_db::AgentUsageRecord::query().filter(|u| u.user_id.eq(user)).all(&r.state.db).await.expect("rows");
	assert!(both.iter().all(|b| b.state == usage::SETTLED && b.usage_record_id == replay.usage_record_id));
	assert_eq!(replay.updated_at, both[0].updated_at);
	assert_eq!(rows.len(), 1);
	assert_eq!(Some(rows[0].id), replay.usage_record_id);
	assert_eq!(rows[0].conversation_id, None);
	assert_eq!(rows[0].provider, "zen");
	assert_eq!(rows[0].model, crate::api::guide::pricing::ZEN_MODEL);
	assert_eq!(rows[0].cost_micro_usd, 393);
	assert!(rows[0].allowance_period_start.is_some_and(|s| close(s, starts)));
	assert_eq!(r.release().await.expect("release").state, usage::SETTLED);
	let empty = CompletionUsage {
		prompt_tokens: 0,
		cached_tokens: 0,
		completion_tokens: 0,
	};
	assert_eq!(
		failure(usage::settle(&r.state.db, r.attempt, r.user, Purpose::Reader, Charge::zen(empty, None), r.now).await),
		ReservationFailure::AttemptConflict
	);
}

#[tokio::test]
async fn expiry_frees_the_balance_and_a_late_overshoot_still_settles_once() {
	let r = reader().await;
	r.subscribe(r.now - Duration::days(1)).await;
	r.leave(usage::reader_reservation_micro_usd()).await;
	let first = r.reserve().await.expect("hold");
	let expiry = first.expires_at;
	assert_eq!(
		r.reserve_as(Uuid::new_v4(), r.user, Purpose::Reader, expiry).await.expect("after expiry").state,
		usage::RESERVED
	);
	let id = first.id;
	let stale = AgentUsageReservation::query().filter(|h| h.id.eq(id)).one(&r.state.db).await.expect("stale");
	assert_eq!(stale.state, usage::RESERVED);
	assert_eq!(r.reserve_as(r.attempt, r.user, Purpose::Reader, expiry).await.expect("replay").expires_at, expiry);
	let overshoot = CompletionUsage {
		prompt_tokens: 2_000_000,
		cached_tokens: 0,
		completion_tokens: 131_072,
	};
	let settle = || usage::settle(&r.state.db, r.attempt, r.user, Purpose::Reader, Charge::zen(overshoot, None), expiry);
	let late = settle().await.expect("late");
	let replay = settle().await.expect("replay");
	assert_eq!(late.state, usage::SETTLED);
	assert_eq!(replay.usage_record_id, late.usage_record_id);
	let charge_id = late.usage_record_id.expect("charge");
	let charge = openbudget_db::AgentUsageRecord::query().filter(|u| u.id.eq(charge_id)).one(&r.state.db).await.expect("charge");
	assert_eq!(charge.cost_micro_usd, 757_287);
}

#[tokio::test]
async fn a_completion_crossing_renewal_is_charged_to_its_original_period() {
	let r = reader().await;
	let starts = r.now - Duration::days(1);
	let renewal = r.now + Duration::minutes(1);
	let external = format!("reader-usage-{}", r.user);
	rail(&r.state, record_update(r.user, EntitlementSource::Stripe, &external, EntitlementStatus::Active, starts, renewal)).await;
	r.leave(usage::reader_reservation_micro_usd()).await;
	r.reserve().await.expect("hold");
	rail(&r.state, record_update(r.user, EntitlementSource::Stripe, &external, EntitlementStatus::Active, renewal, r.now + Duration::days(30))).await;
	let next = r.reserve_as(Uuid::new_v4(), r.user, Purpose::Reader, renewal).await.expect("next period");
	assert!(close(next.period_start, renewal));
	let settled = r.settle(renewal).await.expect("settle");
	let charge_id = settled.usage_record_id.expect("charge");
	let row = openbudget_db::AgentUsageRecord::query().filter(|u| u.id.eq(charge_id)).one(&r.state.db).await.expect("charge");
	assert!(row.allowance_period_start.is_some_and(|s| close(s, starts)));
	assert!(row.allowance_period_end.is_some_and(|e| close(e, renewal)));
	// The earlier test also pinned the row's creation time to the renewal;
	// native rows take their creation time from the database clock.
	assert_eq!(used(&r, renewal).await, 0);
}

#[tokio::test]
async fn overlapping_rails_preserve_spend_and_holds_in_both_directions() {
	let r = reader().await;
	let starts = r.now - Duration::days(1);
	let ends = r.now + Duration::days(30);
	let ceiling = usage::reader_reservation_micro_usd();
	rail(&r.state, record_update(r.user, EntitlementSource::Stripe, &format!("reader-usage-{}", r.user), EntitlementStatus::Active, starts, ends)).await;
	r.leave(ceiling + 393).await;
	r.reserve().await.expect("hold");
	r.settle(r.now).await.expect("settle");
	r.reserve_as(Uuid::new_v4(), r.user, Purpose::Reader, r.now).await.expect("second hold");
	let other_start = starts + Duration::hours(12);
	let other_end = r.now + Duration::days(31);
	rail(&r.state, record_update(r.user, EntitlementSource::Solana, &format!("reader-other-rail-{}", r.user), EntitlementStatus::Active, other_start, other_end)).await;
	assert_eq!(used(&r, r.now).await, ALLOWANCE - ceiling);
	assert_eq!(
		code(r.reserve_as(Uuid::new_v4(), r.user, Purpose::Reader, r.now).await),
		"AgentAllowanceExhaustedException"
	);

	// Settle a charge under the later rail, then fall back to the earlier one.
	let b = support::user(&r.state, &format!("{}@openbudget.test", Uuid::new_v4().simple())).await;
	rail(&r.state, record_update(b, EntitlementSource::Stripe, &format!("reader-usage-{b}"), EntitlementStatus::Active, starts, ends)).await;
	let b_rail = format!("reader-other-rail-{b}");
	rail(&r.state, record_update(b, EntitlementSource::Solana, &b_rail, EntitlementStatus::Active, other_start, other_end)).await;
	let id = Uuid::new_v4();
	usage::reserve(&r.state.db, id, b, Purpose::Reader, None, r.now).await.expect("b hold");
	usage::settle(&r.state.db, id, b, Purpose::Reader, Charge::zen(USAGE, None), r.now).await.expect("b settle");
	rail(&r.state, record_update(b, EntitlementSource::Solana, &b_rail, EntitlementStatus::Expired, other_start, other_end)).await;
	let view = usage::view(&r.state.db, b, r.now).await.expect("view");
	assert_eq!(view["usedMicroUsd"], 393);
}

#[tokio::test]
async fn byo_preference_forbids_reader_zen_regardless_of_entitlement() {
	let r = reader().await;
	openbudget_db::NewAgentProviderSettings {
		user_id: r.user,
		base_url: "https://example.invalid".into(),
		model: "fixture".into(),
		encrypted_api_key: "unused".into(),
		nonce: "unused".into(),
		key_hint: "used".into(),
	}
	.insert(&r.state.db)
	.await
	.expect("settings");
	assert_eq!(failure(r.reserve().await), ReservationFailure::ByoRequired);
	r.subscribe(r.now - Duration::days(1)).await;
	assert_eq!(failure(r.reserve().await), ReservationFailure::ByoRequired);
	let user = r.user;
	let holds = AgentUsageReservation::query().filter(|h| h.user_id.eq(user)).count(&r.state.db).await.expect("count");
	assert_eq!(holds, 0);
}

#[tokio::test]
async fn a_second_chat_waits_for_the_first_hold_and_checks_the_actual_balance() {
	let r = reader().await;
	r.subscribe(r.now - Duration::days(1)).await;
	r.leave(1).await;
	r.reserve_as(r.attempt, r.user, Purpose::Chat, r.now).await.expect("first chat");
	let (db, user) = (r.state.db.clone(), r.user);
	let second = tokio::spawn(async move { usage::reserve_chat(&db, Uuid::new_v4(), user).await });
	tokio::time::sleep(std::time::Duration::from_millis(300)).await;
	assert!(!second.is_finished(), "the second chat dispatched while the first held the allowance");
	usage::release(&r.state.db, r.attempt, r.user, Purpose::Chat).await.expect("release");
	let held = tokio::time::timeout(std::time::Duration::from_secs(5), second).await.expect("waited out").expect("join");
	assert_eq!(held.expect("second chat").reserved_micro_usd, 1);
}

// --- Chat turns against the same ledger, with a provider that acts mid-call.

type Hook = Box<dyn Fn(usize) -> Pin<Box<dyn Future<Output = ProviderResponse> + Send>> + Send + Sync>;

/// A provider whose `n`th call runs `hook`, which may change the database
/// before it answers.
struct Hooked {
	calls: AtomicUsize,
	bodies: std::sync::Mutex<Vec<Value>>,
	hook: Hook,
}

#[async_trait::async_trait]
impl GuideTransport for Hooked {
	async fn lookup(&self, _host: &str) -> std::io::Result<Vec<std::net::IpAddr>> {
		Ok(vec!["203.0.113.10".parse().expect("ip")])
	}

	async fn post(&self, request: ProviderRequest) -> Result<ProviderResponse, TransportError> {
		self.bodies.lock().expect("lock").push(serde_json::from_slice(&request.body).unwrap_or(Value::Null));
		let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
		Ok((self.hook)(n).await)
	}
}

fn hooked(state: &BackendState, hook: Hook) -> Arc<Hooked> {
	let transport = Arc::new(Hooked {
		calls: AtomicUsize::new(0),
		bodies: std::sync::Mutex::new(Vec::new()),
		hook,
	});
	crate::api::guide::transport::install(state, Arc::clone(&transport) as Arc<dyn GuideTransport>);
	transport
}

fn answer(status: u16, body: &Value) -> ProviderResponse {
	ProviderResponse {
		status,
		body: serde_json::to_vec(body).expect("json"),
		retry_after: None,
	}
}

/// The earlier suite's provider reply: `content`, billed at 393.
fn reply(content: Value) -> Value {
	json!({
		"choices": [{"message": {"content": content}}],
		"usage": {"prompt_tokens": 1000, "prompt_tokens_details": {"cached_tokens": 500}, "completion_tokens": 200},
	})
}

fn tool_reply() -> Value {
	json!({
		"choices": [{"message": {"tool_calls": [{"id": "test", "type": "function", "function": {"name": "list_entities", "arguments": "{}"}}]}}],
		"usage": {"prompt_tokens": 1000, "completion_tokens": 100},
	})
}

/// A reader with a session token and a budget to chat about.
async fn chatter() -> (Reader, String, openbudget_db::Entity) {
	let state = support::state().await;
	let (user, token) = support::person(&state, &format!("{}@openbudget.test", Uuid::new_v4().simple())).await;
	let entity = support::entity_row(&state, user, "Reader test", "individual", "GB").await;
	let r = Reader {
		state,
		user,
		attempt: Uuid::new_v4(),
		now: Utc::now(),
	};
	(r, token, entity)
}

async fn chat(r: &Reader, token: &str, entity: &openbudget_db::Entity, message: &str) -> (axum::http::StatusCode, Value) {
	support::rpc(&r.state, token, "chat", json!({"entityId": entity.id.to_string(), "conversationId": null, "message": message})).await
}

async fn chat_holds(r: &Reader) -> Vec<AgentUsageReservation> {
	let user = r.user;
	AgentUsageReservation::query()
		.filter(|h| h.user_id.eq(user) & h.purpose.eq("chat".to_owned()))
		.all(&r.state.db)
		.await
		.expect("holds")
}

#[tokio::test]
async fn chat_can_finish_a_tool_turn_while_reader_holds_the_positive_balance() {
	let (r, token, entity) = chatter().await;
	r.subscribe(r.now - Duration::days(1)).await;
	r.leave(usage::reader_reservation_micro_usd()).await;
	r.reserve().await.expect("reader hold");
	let transport = hooked(
		&r.state,
		Box::new(|n| Box::pin(async move { answer(200, &if n == 1 { tool_reply() } else { reply(json!("Finished.")) }) })),
	);
	let (status, events) = chat(&r, &token, &entity, "Review my accounts.").await;
	assert_eq!(status, axum::http::StatusCode::OK, "{events}");
	assert_eq!(transport.calls.load(Ordering::SeqCst), 2);
	assert!(transport.bodies.lock().expect("lock").iter().all(|b| b["max_tokens"] == 16_384));
	let events = events.as_array().expect("events");
	assert_eq!(events.iter().filter(|e| e["kind"] == "usage").count(), 2);
	assert_eq!(events.last().expect("last")["kind"], "done");
}

#[tokio::test]
async fn an_in_flight_zen_chat_blocks_a_reader_hold_and_bills_a_malformed_reply_once() {
	let (r, token, entity) = chatter().await;
	r.subscribe(r.now - Duration::days(1)).await;
	r.leave(usage::reader_reservation_micro_usd()).await;
	let (db, user) = (r.state.db.clone(), r.user);
	let refused = Arc::new(std::sync::Mutex::new(None));
	let seen = Arc::clone(&refused);
	hooked(
		&r.state,
		Box::new(move |_| {
			let (db, seen) = (db.clone(), Arc::clone(&seen));
			Box::pin(async move {
				// While the chat call is out, a reader hold cannot also take the
				// balance the chat holds.
				let result = usage::reserve(&db, Uuid::new_v4(), user, Purpose::Reader, None, Utc::now()).await;
				*seen.lock().expect("lock") = Some(code(result));
				answer(200, &json!({"choices": [], "usage": {"prompt_tokens": 1000, "prompt_tokens_details": {"cached_tokens": 500}, "completion_tokens": 200}}))
			})
		}),
	);
	let (status, body) = chat(&r, &token, &entity, "Review the budget.").await;
	assert_eq!(status, axum::http::StatusCode::BAD_GATEWAY, "{body}");
	assert_eq!(body["code"], "AgentProviderException");
	assert_eq!(*refused.lock().expect("lock"), Some("AgentAllowanceExhaustedException"));
	let charges = openbudget_db::AgentUsageRecord::query()
		.filter(|u| u.user_id.eq(user) & u.conversation_id.is_not_null())
		.all(&r.state.db)
		.await
		.expect("charges");
	assert_eq!(charges.len(), 1);
	assert_eq!(charges[0].cost_micro_usd, 393);
	let hold = chat_holds(&r).await.remove(0);
	assert_eq!(hold.state, usage::SETTLED);
	assert_eq!(hold.usage_record_id, Some(charges[0].id));
}

#[tokio::test]
async fn provider_failure_releases_the_chat_hold_without_creating_a_charge() {
	let (r, token, entity) = chatter().await;
	r.subscribe(r.now - Duration::days(1)).await;
	r.leave(1).await;
	hooked(&r.state, Box::new(|_| Box::pin(async { ProviderResponse { status: 502, body: Vec::new(), retry_after: None } })));
	let (status, body) = chat(&r, &token, &entity, "Try chat.").await;
	assert_eq!(status, axum::http::StatusCode::BAD_GATEWAY, "{body}");
	assert_eq!(body["code"], "AgentProviderException");
	assert!(body["message"].as_str().is_some_and(|m| m.contains("502")), "{body}");
	assert_eq!(chat_holds(&r).await[0].state, usage::RELEASED);
	assert_eq!(r.reserve().await.expect("reader hold").reserved_micro_usd, 1);
	assert_eq!(used(&r, r.now).await, ALLOWANCE - 1);
}

async fn rechecks_before_the_next_tool_completion(expired: bool) {
	let (r, token, entity) = chatter().await;
	let external = format!("reader-usage-{}", r.user);
	let (starts, ends) = (r.now - Duration::days(1), r.now + Duration::days(30));
	rail(&r.state, record_update(r.user, EntitlementSource::Stripe, &external, EntitlementStatus::Active, starts, ends)).await;
	if !expired {
		r.leave(1).await;
	}
	let (state, user) = (r.state.clone(), r.user);
	let transport = hooked(
		&r.state,
		Box::new(move |_| {
			let (state, external) = (state.clone(), external.clone());
			Box::pin(async move {
				if expired {
					rail(&state, record_update(user, EntitlementSource::Stripe, &external, EntitlementStatus::Expired, starts, ends)).await;
				}
				answer(200, &tool_reply())
			})
		}),
	);
	let (status, body) = chat(&r, &token, &entity, "Check chat.").await;
	let expected = if expired { "EntitlementRequiredException" } else { "AgentAllowanceExhaustedException" };
	assert_eq!(body["code"], expected, "{status} {body}");
	assert_eq!(transport.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn chat_rechecks_settled_balance_before_the_next_tool_completion() {
	rechecks_before_the_next_tool_completion(false).await;
}

#[tokio::test]
async fn chat_rechecks_entitlement_before_the_next_tool_completion() {
	rechecks_before_the_next_tool_completion(true).await;
}

#[tokio::test]
async fn malformed_assistant_content_still_records_its_managed_provider_usage() {
	let (r, token, entity) = chatter().await;
	r.subscribe(r.now - Duration::days(1)).await;
	hooked(&r.state, Box::new(|_| Box::pin(async { answer(200, &reply(json!(12))) })));
	let (status, body) = chat(&r, &token, &entity, "Check chat.").await;
	assert_eq!(body["code"], "AgentProviderException", "{status} {body}");
	assert_eq!(used(&r, r.now).await, 393);
}

#[tokio::test]
async fn a_numerically_impossible_provider_report_does_not_credit_the_allowance() {
	let (r, token, entity) = chatter().await;
	r.subscribe(r.now - Duration::days(1)).await;
	hooked(
		&r.state,
		Box::new(|_| {
			Box::pin(async {
				ProviderResponse {
					status: 200,
					body: br#"{"choices":[{"message":{"content":"Done"}}],"usage":{"prompt_tokens":1000,"completion_tokens":8000000000000}}"#.to_vec(),
					retry_after: None,
				}
			})
		}),
	);
	let (status, body) = chat(&r, &token, &entity, "Check chat.").await;
	assert_eq!(body["code"], "AgentProviderException", "{status} {body}");
	assert_eq!(used(&r, r.now).await, 0);
	assert_eq!(chat_holds(&r).await[0].state, usage::RELEASED);
}

async fn missing_hold_during_cleanup(successful_reply: bool) {
	let (r, token, entity) = chatter().await;
	r.subscribe(r.now - Duration::days(1)).await;
	let (db, user) = (r.state.db.clone(), r.user);
	hooked(
		&r.state,
		Box::new(move |_| {
			let db = db.clone();
			Box::pin(async move {
				AgentUsageReservation::query().filter(|h| h.user_id.eq(user)).delete(&db).await.expect("delete holds");
				if successful_reply {
					answer(200, &reply(json!("Done.")))
				} else {
					ProviderResponse { status: 502, body: Vec::new(), retry_after: None }
				}
			})
		}),
	);
	let (status, body) = chat(&r, &token, &entity, "Try chat.").await;
	assert_eq!(body["code"], "AgentProviderException", "{status} {body}");
	let expected = if successful_reply { "usage could not be recorded" } else { "502" };
	assert!(body["message"].as_str().is_some_and(|m| m.contains(expected)), "{body}");
}

#[tokio::test]
async fn missing_chat_hold_during_cleanup_preserves_a_typed_error_after_provider_failure() {
	missing_hold_during_cleanup(false).await;
}

#[tokio::test]
async fn missing_chat_hold_during_cleanup_preserves_a_typed_error_after_success() {
	missing_hold_during_cleanup(true).await;
}
