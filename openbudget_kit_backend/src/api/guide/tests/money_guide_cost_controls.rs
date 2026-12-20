//! Ported from the earlier server's money_guide_cost_controls_test: a long
//! conversation stays under the context ceiling, compacts rarely, and never
//! rewrites what it stored.

use std::sync::Arc;

use axum::http::StatusCode;
use openbudget_db::AgentConversation;
use openbudget_db::AgentMessage;
use openbudget_db::Entity;
use openbudget_db::Id;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::support;
use crate::api::guide::context::CEILING_TOKENS;
use crate::api::guide::context::HIGH_WATER_TOKENS;
use crate::api::guide::context::MAX_MESSAGE_TOKENS;
use crate::api::guide::context::estimate_tokens;
use crate::api::guide::testing::Recorded;
use crate::api::guide::testing::ScriptedTransport;
use crate::api::guide::testing::text_response;
use crate::api::guide::testing::tool_calls_response;
use crate::api::state::BackendState;

pub const SINKING_FUNDS: &str = "universal-budgeting-sinking-funds";

/// The other four sample cards. Asking for all of them at once, three
/// times, makes each turn after the first carry a typical turn's results.
pub const OTHER_CARDS: [&str; 4] = [
	"universal-budgeting-zero-based-envelopes",
	"universal-crypto-crypto-tax-reporting",
	"universal-money-what-aer-means",
	"universal-money-emergency-fund",
];

const TURNS: usize = 12;

pub struct Guide {
	pub state: BackendState,
	pub token: String,
	pub entity: Entity,
}

/// A person on their own provider, which needs no subscription, and one GB
/// budget.
pub async fn guide() -> Guide {
	let state = support::state().await;
	let email = format!("{}@openbudget.test", uuid::Uuid::new_v4().simple());
	let (user, token) = support::person(&state, &email).await;
	support::ok(
		&state,
		&token,
		"/agent/saveProviderSettings",
		json!({"baseUrl": "https://api.example.test/v1", "model": "byo-model", "apiKey": "sk-test-secret-1234"}),
	)
	.await;
	let entity = support::entity_row(&state, user, "Household", "individual", "GB").await;
	Guide { state, token, entity }
}

impl Guide {
	pub fn script(&self, responses: Vec<Value>) -> Arc<ScriptedTransport> {
		let transport = ScriptedTransport::new(responses);
		support::script(&self.state, &transport);
		transport
	}

	pub async fn chat(&self, message: &str, conversation: Option<&str>) -> (StatusCode, Value) {
		support::rpc(
			&self.state,
			&self.token,
			"chat",
			json!({"entityId": self.entity.id.to_string(), "conversationId": conversation, "message": message}),
		)
		.await
	}

	pub async fn chat_ok(&self, message: &str, conversation: Option<&str>) -> Vec<Value> {
		let (status, body) = self.chat(message, conversation).await;
		assert_eq!(status, StatusCode::OK, "{body}");
		body.as_array().expect("events").clone()
	}

	pub async fn stored(&self, conversation: &str, role: Option<&str>) -> Vec<AgentMessage> {
		let id: Id<AgentConversation> = Id::parse(conversation).unwrap();
		let mut rows = AgentMessage::query()
			.filter(|m| m.conversation_id.eq(id))
			.all(&self.state.db)
			.await
			.unwrap();
		rows.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
		rows.retain(|m| role.is_none_or(|r| m.role == r));
		rows
	}
}

/// An assistant reply that asks for several `search_knowledge` calls at once.
pub fn search_response(entity_id: &str, turn: usize, groups: &[&[&str]]) -> Value {
	let calls: Vec<(String, Value, String)> = groups
		.iter()
		.enumerate()
		.map(|(index, ids)| {
			(
				"search_knowledge".to_owned(),
				json!({"entityId": entity_id, "ids": ids}),
				format!("call_{turn}_{index}"),
			)
		})
		.collect();
	let borrowed: Vec<(&str, Value, &str)> = calls.iter().map(|(n, a, i)| (n.as_str(), a.clone(), i.as_str())).collect();
	tool_calls_response(&borrowed)
}

/// The estimated tokens of a whole request, as the doc measures a call.
fn tokens_of(request: &Recorded) -> usize {
	estimate_tokens(&request.raw_body)
}

fn messages_of(request: &Recorded) -> Vec<Value> {
	request.body["messages"].as_array().cloned().unwrap_or_default()
}

/// The tool results of a request, by the call that asked for them.
fn tool_results(request: &Recorded) -> Map<String, Value> {
	messages_of(request)
		.into_iter()
		.filter(|m| m["role"] == "tool")
		.map(|m| {
			let id = m["tool_call_id"].as_str().unwrap().to_owned();
			(id, serde_json::from_str(m["content"].as_str().unwrap()).unwrap())
		})
		.collect()
}

/// The requests that changed a message an earlier request had already sent.
/// The history is append-only except when compacted, so each one is a
/// compaction and breaks the provider's cache once.
fn compacting_requests(requests: &[Recorded]) -> Vec<usize> {
	(1..requests.len())
		.filter(|&index| {
			let sent = messages_of(&requests[index - 1]);
			let next = messages_of(&requests[index]);
			sent.iter().enumerate().any(|(position, message)| next.get(position) != Some(message))
		})
		.collect()
}

/// Turn 1 reads the sinking-funds card; every later turn reads the other
/// four cards three times, and the last turn cites turn 1's card.
fn script_twelve_turns(entity_id: &str) -> Vec<Value> {
	let mut responses = Vec::new();
	for turn in 1..=TURNS {
		let groups: Vec<&[&str]> = if turn == 1 {
			vec![&[SINKING_FUNDS]]
		} else {
			vec![&OTHER_CARDS, &OTHER_CARDS, &OTHER_CARDS]
		};
		responses.push(search_response(entity_id, turn, &groups));
		responses.push(text_response(&if turn == TURNS {
			format!("Spread the renewal over twelve months [^{SINKING_FUNDS}].")
		} else {
			format!("Answer for turn {turn}.")
		}));
	}
	responses
}

async fn run_twelve_turns(guide: &Guide) -> (Vec<Value>, Vec<Recorded>) {
	let transport = guide.script(script_twelve_turns(&guide.entity.id.to_string()));
	let mut conversation: Option<String> = None;
	let mut last = Vec::new();
	for turn in 1..=TURNS {
		last = guide.chat_ok(&format!("Question {turn} about my plan?"), conversation.as_deref()).await;
		conversation = last[0]["conversationId"].as_str().map(str::to_owned);
	}
	(last, transport.recorded())
}

// when twelve turns each fetch a typical set of cards

#[tokio::test]
async fn then_no_call_is_over_40000_estimated_tokens() {
	let guide = guide().await;
	let (_, requests) = run_twelve_turns(&guide).await;

	assert_eq!(requests.len(), TURNS * 2);
	for request in &requests {
		assert!(tokens_of(request) <= CEILING_TOKENS, "{}", tokens_of(request));
	}
}

#[tokio::test]
async fn then_the_script_really_would_have_outgrown_the_ceiling() {
	let guide = guide().await;
	let (events, requests) = run_twelve_turns(&guide).await;
	let stored = guide.stored(events[0]["conversationId"].as_str().unwrap(), None).await;

	// Without compaction the last call would carry every stored message on
	// top of the rules, the brief and the tool definitions, which the first
	// call shows with a single short question.
	let uncompacted = stored.iter().fold(tokens_of(&requests[0]), |sum, m| sum + estimate_tokens(&m.content));
	assert!(uncompacted > CEILING_TOKENS, "{uncompacted}");
	assert!(requests.iter().map(tokens_of).max().unwrap() > HIGH_WATER_TOKENS);
}

#[tokio::test]
async fn then_the_history_is_compacted_once_per_crossing() {
	let guide = guide().await;
	let (_, requests) = run_twelve_turns(&guide).await;

	// The request a crossing lands on depends on the estimate, so this
	// asserts the shape the cache relies on: a bounded number of
	// compactions, each separated by the gap compaction buys back.
	let compacting = compacting_requests(&requests);
	assert!((2..=3).contains(&compacting.len()), "{compacting:?}");
	for pair in compacting.windows(2) {
		assert!(pair[1] - pair[0] >= 4, "{compacting:?}");
	}
}

#[tokio::test]
async fn then_the_first_turns_result_is_elided_and_still_named() {
	let guide = guide().await;
	let (_, requests) = run_twelve_turns(&guide).await;

	assert!(tool_results(&requests[0]).is_empty());
	// Before the crossing the card is whole; after it only the stub is left.
	let early = &tool_results(&requests[2])["call_1_0"];
	assert!(early.get("elided").is_none());
	assert!(!early["cards"].as_array().unwrap().is_empty());
	let late = &tool_results(requests.last().unwrap())["call_1_0"];
	assert_eq!(*late, json!({"elided": true, "tool": "search_knowledge", "citeAs": SINKING_FUNDS}));
	// The most recent results are still whole.
	let recent = &tool_results(requests.last().unwrap())["call_12_0"];
	assert!(!recent["cards"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn then_the_stored_tool_results_are_never_rewritten() {
	let guide = guide().await;
	let (events, _) = run_twelve_turns(&guide).await;

	let stored = guide.stored(events[0]["conversationId"].as_str().unwrap(), Some("tool")).await;
	assert!(!stored.is_empty());
	assert!(!stored.iter().any(|m| m.content.contains("\"elided\"")));
}

#[tokio::test]
async fn then_a_card_read_in_turn_1_and_cited_in_turn_12_resolves() {
	let guide = guide().await;
	let (events, _) = run_twelve_turns(&guide).await;

	let text = events.iter().find(|e| e["kind"] == "textDelta").unwrap();
	let expected = format!("Spread the renewal over twelve months [^{SINKING_FUNDS}].");
	assert_eq!(text["text"], expected.as_str());
	let citations = text["citations"].as_array().unwrap();
	assert!(!citations.is_empty());
	assert!(citations.iter().all(|c| c["key"] == SINKING_FUNDS));

	let stored = guide.stored(events[0]["conversationId"].as_str().unwrap(), Some("assistant")).await;
	let last = stored.last().unwrap();
	assert_eq!(last.content, expected);
	assert!(last.citations_json.is_some());
}

// when one turn alone fetches more than the ceiling

#[tokio::test]
async fn then_the_oldest_results_of_the_turn_are_elided_to_fit() {
	let guide = guide().await;
	// 24 parallel searches of four cards each are more than the ceiling in
	// one turn, and no older turn exists to compact.
	let groups: Vec<&[&str]> = (0..24).map(|_| &OTHER_CARDS[..]).collect();
	let transport = guide.script(vec![
		search_response(&guide.entity.id.to_string(), 1, &groups),
		text_response("That was a lot of cards."),
	]);

	let events = guide.chat_ok("Read everything you have.", None).await;

	assert_eq!(events.last().unwrap()["kind"], "done");
	let requests = transport.recorded();
	assert_eq!(requests.len(), 2);
	assert!(tokens_of(requests.last().unwrap()) <= CEILING_TOKENS);
	let results = tool_results(requests.last().unwrap());
	assert_eq!(results.len(), 24);
	assert_eq!(results["call_1_0"]["elided"], true);
	assert!(results["call_1_23"].get("elided").is_none());
	assert!(compacting_requests(&requests).is_empty());
}

// when a message is longer than the limit

#[tokio::test]
async fn then_it_is_refused_before_any_call_is_made() {
	let guide = guide().await;
	let transport = guide.script(vec![text_response("This will not be reached.")]);
	let too_long = "x".repeat(MAX_MESSAGE_TOKENS * 4 + 1);

	let (status, body) = guide.chat(&too_long, None).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(body["code"], "ValidationException");
	assert!(transport.recorded().is_empty());
}

#[tokio::test]
async fn then_a_message_at_the_limit_is_accepted() {
	let guide = guide().await;
	let transport = guide.script(vec![text_response("Fine.")]);
	let at_limit = "x".repeat(MAX_MESSAGE_TOKENS * 4);

	let events = guide.chat_ok(&at_limit, None).await;

	assert_eq!(events.last().unwrap()["kind"], "done");
	assert_eq!(transport.recorded().len(), 1);
}
