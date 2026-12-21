//! Ported from the earlier server's agent_usage_estimate_test: how many
//! typical conversations the rest of the allowance buys.

use chrono::DateTime;
use chrono::Duration;
use chrono::TimeZone;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentConversation;
use openbudget_db::AgentUsageRecord;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewAgentConversation;
use openbudget_db::NewAgentProviderSettings;
use openbudget_db::NewAgentUsageRecord;
use openbudget_db::NewEntitlement;
use serde_json::Value;

use super::support;
use crate::api::guide::completions::CompletionUsage;
use crate::api::guide::usage;
use crate::api::guide::usage::CONVERSATIONS_IN_MEDIAN;
use crate::api::guide::usage::Charge;
use crate::api::guide::usage::Purpose;
use crate::api::guide::usage::conversations_left;
use crate::api::state::BackendState;
use crate::billing::INCLUDED_AGENT_USAGE_MICRO_USD as ALLOWANCE;

/// The day the view is read on, so the period never depends on the clock.
fn now() -> DateTime<Utc> {
	Utc.with_ymd_and_hms(2026, 11, 14, 9, 0, 0).unwrap()
}

fn at(y: i32, m: u32, d: u32) -> DateTime<Utc> {
	Utc.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap()
}

// AgentUsageService.conversationsLeft

#[test]
fn is_null_below_three_conversations() {
	assert_eq!(conversations_left(&[], ALLOWANCE), None);
	assert_eq!(conversations_left(&[200_000, 300_000], ALLOWANCE), None);
}

#[test]
fn divides_what_is_left_by_the_median_of_an_odd_count() {
	// The median of 200,000, 300,000 and 500,000 is 300,000, and
	// 4,000,000 / 300,000 rounds down to 13.
	assert_eq!(conversations_left(&[500_000, 200_000, 300_000], 4_000_000), Some(13));
}

#[test]
fn uses_the_mean_of_the_two_middle_costs_for_an_even_count() {
	// The median of 100,000, 200,000, 300,000 and 500,000 is 250,000.
	assert_eq!(conversations_left(&[300_000, 100_000, 500_000, 200_000], 4_000_000), Some(16));
}

#[test]
fn is_zero_once_nothing_is_left() {
	assert_eq!(conversations_left(&[200_000, 300_000, 500_000], 0), Some(0));
	assert_eq!(conversations_left(&[200_000, 300_000, 500_000], -50_000), Some(0));
}

#[test]
fn is_null_when_the_typical_conversation_costs_nothing() {
	assert_eq!(conversations_left(&[0, 0, 400_000], ALLOWANCE), None);
}

// Given a user with a subscription

struct Subscriber {
	state: BackendState,
	user: Id<AuthAccount>,
	entity: Entity,
}

async fn subscriber() -> Subscriber {
	let state = support::state().await;
	let user = support::user(&state, &format!("{}@openbudget.test", uuid::Uuid::new_v4().simple())).await;
	let entity = support::entity_row(&state, user, "Household", "individual", "GB").await;
	NewEntitlement {
		user_id: user,
		source: "stripe".into(),
		external_id: format!("sub-{user}"),
		status: "active".into(),
		plan_id: Some(crate::billing::PLUS_PLAN_ID.to_owned()),
		current_period_start: at(2026, 11, 1),
		current_period_end: at(2026, 12, 1),
		provider_event_at: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	Subscriber { state, user, entity }
}

impl Subscriber {
	async fn new_conversation(&self) -> Id<AgentConversation> {
		NewAgentConversation {
			user_id: self.user,
			entity_id: self.entity.id,
			title: "Conversation".into(),
		}
		.insert(&self.state.db)
		.await
		.unwrap()
		.id
	}

	async fn record(&self, cost: i64, when: DateTime<Utc>, conversation: Option<Id<AgentConversation>>, provider: &str) {
		let row = NewAgentUsageRecord {
			user_id: self.user,
			conversation_id: conversation,
			provider: provider.into(),
			model: "test-model".into(),
			prompt_tokens: 0,
			cached_tokens: 0,
			completion_tokens: 0,
			cost_micro_usd: cost,
			allowance_period_start: None,
			allowance_period_end: None,
		}
		.insert(&self.state.db)
		.await
		.unwrap();
		AgentUsageRecord::update()
			.filter(|r| r.id.eq(row.id))
			.set(|r| r.created_at, when)
			.run(&self.state.db)
			.await
			.unwrap();
	}

	/// A conversation whose calls cost `costs` in all.
	async fn conversation(&self, costs: &[i64], when: DateTime<Utc>) {
		let id = self.new_conversation().await;
		for cost in costs {
			self.record(*cost, when, Some(id), "zen").await;
		}
	}

	async fn view(&self) -> Value {
		usage::view(&self.state.db, self.user, now()).await.unwrap()
	}
}

#[tokio::test]
async fn then_two_conversations_give_no_estimate() {
	let s = subscriber().await;
	s.conversation(&[120_000, 80_000], at(2026, 11, 3)).await;
	s.conversation(&[300_000], at(2026, 11, 5)).await;

	let view = s.view().await;
	assert_eq!(view["usedMicroUsd"], 500_000);
	assert!(view["conversationsLeft"].is_null());
}

#[tokio::test]
async fn then_three_conversations_are_estimated_from_their_median() {
	let s = subscriber().await;
	s.conversation(&[120_000, 80_000], at(2026, 11, 3)).await;
	s.conversation(&[300_000], at(2026, 11, 5)).await;
	s.conversation(&[250_000, 250_000], at(2026, 11, 9)).await;

	let view = s.view().await;
	assert_eq!(view["allowanceMicroUsd"], ALLOWANCE);
	assert_eq!(view["usedMicroUsd"], 1_000_000);
	assert_eq!(view["conversationsLeft"], 13);
}

#[tokio::test]
async fn reader_spend_changes_the_estimate_without_joining_the_chat_median() {
	let s = subscriber().await;
	for cost in [100_000, 200_000, 300_000] {
		s.conversation(&[cost], now()).await;
	}
	let attempt = uuid::Uuid::new_v4();
	usage::reserve(&s.state.db, attempt, s.user, Purpose::Reader, None, now()).await.unwrap();
	let before = s.view().await;
	assert_eq!(before["usedMicroUsd"], 600_000);
	assert_eq!(before["conversationsLeft"], 22);

	let spent = CompletionUsage {
		prompt_tokens: 1000,
		cached_tokens: 500,
		completion_tokens: 200,
	};
	usage::settle(&s.state.db, attempt, s.user, Purpose::Reader, Charge::zen(spent, None), now()).await.unwrap();
	let after = s.view().await;
	assert_eq!(after["usedMicroUsd"], 600_393);
	assert_eq!(after["conversationsLeft"], 21);
}

#[tokio::test]
async fn then_an_earlier_period_still_counts_as_history() {
	let s = subscriber().await;
	s.conversation(&[100_000], at(2026, 10, 20)).await;
	s.conversation(&[120_000, 80_000], at(2026, 11, 3)).await;
	s.conversation(&[300_000], at(2026, 11, 5)).await;
	s.conversation(&[250_000, 250_000], at(2026, 11, 9)).await;

	let view = s.view().await;
	assert_eq!(view["usedMicroUsd"], 1_000_000);
	assert_eq!(view["conversationsLeft"], 16);
}

#[tokio::test]
async fn then_unmetered_and_orphaned_usage_is_not_a_conversation() {
	let s = subscriber().await;
	s.conversation(&[120_000, 80_000], at(2026, 11, 3)).await;
	s.conversation(&[300_000], at(2026, 11, 5)).await;
	let own = s.new_conversation().await;
	s.record(0, at(2026, 11, 6), Some(own), "byo").await;
	s.record(400_000, at(2026, 11, 7), None, "zen").await;

	assert!(s.view().await["conversationsLeft"].is_null());
}

#[tokio::test]
async fn then_the_estimate_reaches_zero_when_the_allowance_is_spent() {
	let s = subscriber().await;
	s.conversation(&[ALLOWANCE], at(2026, 11, 3)).await;
	s.conversation(&[1000], at(2026, 11, 4)).await;
	s.conversation(&[2000], at(2026, 11, 5)).await;

	let view = s.view().await;
	assert!(view["usedMicroUsd"].as_i64().unwrap() > ALLOWANCE);
	assert_eq!(view["conversationsLeft"], 0);
}

#[tokio::test]
async fn then_the_estimate_counts_only_the_newest_twenty_conversations() {
	let s = subscriber().await;
	s.conversation(&[2_000_000], at(2026, 11, 1)).await;
	for hour in 0..CONVERSATIONS_IN_MEDIAN {
		s.conversation(&[10_000], at(2026, 11, 2) + Duration::hours(i64::try_from(hour).unwrap())).await;
	}

	let view = s.view().await;
	// 2,000,000 + 20 × 10,000 used leaves 2,800,000; the newest twenty
	// cost 10,000 each.
	assert_eq!(view["usedMicroUsd"], 2_200_000);
	assert_eq!(view["conversationsLeft"], 280);
}

#[tokio::test]
async fn then_a_user_with_their_own_provider_gets_no_estimate() {
	let s = subscriber().await;
	for day in 3..=5 {
		s.conversation(&[100_000], at(2026, 11, day)).await;
	}
	NewAgentProviderSettings {
		user_id: s.user,
		base_url: "https://api.example.test/v1".into(),
		model: "byo-model".into(),
		encrypted_api_key: "ciphertext".into(),
		nonce: "nonce".into(),
		key_hint: "1234".into(),
	}
	.insert(&s.state.db)
	.await
	.unwrap();

	let view = s.view().await;
	assert_eq!(view["provider"], "byo");
	assert!(view["conversationsLeft"].is_null());
}
