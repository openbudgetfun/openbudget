//! A turn the client abandons while the provider is answering is still
//! settled against what the provider reported, instead of leaving its hold
//! to expire with the charge never recorded.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use async_trait::async_trait;
use openbudget_db::AgentUsageRecord;
use openbudget_db::AgentUsageReservation;

use super::support;
use crate::api::guide::testing::text_response_with;
use crate::api::guide::transport::GuideTransport;
use crate::api::guide::transport::ProviderRequest;
use crate::api::guide::transport::ProviderResponse;
use crate::api::guide::transport::TransportError;
use crate::api::guide::turn;
use crate::api::guide::usage;
use crate::billing::PLUS_PLAN_ID;

/// Answers each call only after the test lets it.
struct Held {
	entered: AtomicUsize,
	gate: tokio::sync::Semaphore,
	reply: Result<ProviderResponse, TransportError>,
}

#[async_trait]
impl GuideTransport for Held {
	async fn lookup(&self, _host: &str) -> std::io::Result<Vec<std::net::IpAddr>> {
		Ok(vec!["203.0.113.10".parse().expect("ip")])
	}

	async fn post(&self, _request: ProviderRequest) -> Result<ProviderResponse, TransportError> {
		self.entered.fetch_add(1, Ordering::SeqCst);
		self.gate.acquire().await.expect("gate").forget();
		self.reply.clone()
	}
}

async fn abandon(reply: Result<ProviderResponse, TransportError>) -> (crate::api::state::BackendState, openbudget_db::Id<leptoskit_auth::Account>) {
	let state = support::state().await;
	let (user, _) = support::person(&state, "left@openbudget.test").await;
	support::subscribe(&state, user, PLUS_PLAN_ID).await;
	let entity = support::entity_row(&state, user, "Household", "individual", "GB").await;
	let held = Arc::new(Held {
		entered: AtomicUsize::new(0),
		gate: tokio::sync::Semaphore::new(0),
		reply,
	});
	crate::api::guide::transport::install(&state, Arc::clone(&held) as Arc<dyn GuideTransport>);
	let turn = tokio::spawn({
		let state = state.clone();
		async move { turn::chat(&state, user, entity.id, None, "What is left in groceries?").await }
	});
	while held.entered.load(Ordering::SeqCst) == 0 {
		tokio::task::yield_now().await;
	}
	// The client goes away while the provider is still answering.
	turn.abort();
	assert!(turn.await.unwrap_err().is_cancelled());
	held.gate.add_permits(1);
	let finished = async {
		loop {
			let holds = AgentUsageReservation::query().filter(|r| r.user_id.eq(user)).all(&state.db).await.unwrap();
			if holds.iter().any(|h| h.state != usage::RESERVED) {
				return;
			}
			tokio::time::sleep(std::time::Duration::from_millis(5)).await;
		}
	};
	tokio::time::timeout(std::time::Duration::from_secs(10), finished).await.expect("the hold was finished");
	(state, user)
}

#[tokio::test]
async fn an_abandoned_turn_is_charged_what_the_provider_reported() {
	let body = serde_json::to_vec(&text_response_with("Groceries has 40 left.", 1000, None, 200)).unwrap();
	let (state, user) = abandon(Ok(ProviderResponse { status: 200, body, retry_after: None })).await;
	let holds = AgentUsageReservation::query().filter(|r| r.user_id.eq(user)).all(&state.db).await.unwrap();
	assert_eq!(holds.len(), 1);
	assert_eq!(holds[0].state, usage::SETTLED);
	let records = AgentUsageRecord::query().filter(|r| r.user_id.eq(user)).all(&state.db).await.unwrap();
	assert_eq!(records.len(), 1);
	assert_eq!((records[0].prompt_tokens, records[0].completion_tokens), (1000, 200));
	// 1000 x $0.30/M + 200 x $1.20/M.
	assert_eq!(records[0].cost_micro_usd, 540);
}

#[tokio::test]
async fn an_abandoned_turn_whose_call_failed_releases_its_hold() {
	let (state, user) = abandon(Err(TransportError::Timeout)).await;
	let holds = AgentUsageReservation::query().filter(|r| r.user_id.eq(user)).all(&state.db).await.unwrap();
	assert_eq!(holds[0].state, usage::RELEASED);
	assert!(AgentUsageRecord::query().filter(|r| r.user_id.eq(user)).all(&state.db).await.unwrap().is_empty());
}
