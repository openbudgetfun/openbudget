//! Ported from the earlier server's money_guide_citations_test: a reply's
//! citation keys resolve against what the conversation retrieved, and the
//! stored, returned and replayed text always agree.

use axum::http::StatusCode;
use serde_json::Value;
use serde_json::json;

use super::money_guide_cost_controls::Guide;
use super::money_guide_cost_controls::SINKING_FUNDS;
use super::money_guide_cost_controls::guide;
use super::support;
use crate::api::guide::testing::text_response;
use crate::api::guide::testing::tool_response;

const ZERO_BASED: &str = "universal-budgeting-zero-based-envelopes";

fn text_event(events: &[Value]) -> &Value {
	let mut texts = events.iter().filter(|e| e["kind"] == "textDelta");
	let text = texts.next().expect("one textDelta");
	assert!(texts.next().is_none());
	text
}

fn search(guide: &Guide, ids: &[&str]) -> Value {
	tool_response("search_knowledge", &json!({"entityId": guide.entity.id.to_string(), "ids": ids}), "call_1")
}

fn decode(raw: Option<&str>) -> Vec<Value> {
	serde_json::from_str::<Value>(raw.expect("citations")).unwrap().as_array().unwrap().clone()
}

async fn save_gb_profile(guide: &Guide) {
	support::ok(
		&guide.state,
		&guide.token,
		"/tax/saveProfile",
		json!({
			"entityId": guide.entity.id.to_string(),
			"jurisdiction": "GB",
			"entityKind": "individual",
			"profileJson": json!({"entityKind": "individual"}).to_string(),
		}),
	)
	.await;
}

// when the reply cites a retrieved card

#[tokio::test]
async fn then_the_key_resolves_and_its_sources_are_stored_and_streamed() {
	let guide = guide().await;
	let reply = format!("Set aside £60 a month for the £480 renewal [^{SINKING_FUNDS}].");
	guide.script(vec![search(&guide, &[SINKING_FUNDS]), text_response(&reply)]);

	let events = guide.chat_ok("How do I plan for my insurance renewal?", None).await;
	let text = text_event(&events);

	assert_eq!(text["text"], reply.as_str());
	let streamed = text["citations"].as_array().unwrap();
	assert!(!streamed.is_empty());
	assert!(streamed.iter().all(|c| c["key"] == SINKING_FUNDS));
	assert!(streamed[0]["url"].as_str().unwrap().starts_with("https://www.moneyhelper.org"));
	assert_eq!(streamed[0]["authority"], "moneyhelper.org.uk");
	assert_eq!(streamed[0]["grade"], "primary");
	assert_eq!(streamed[0]["announced"], false);
	assert_eq!(streamed[0]["verifiedOn"], "2026-11-13");
	assert_eq!(text["touchesTaxOrInvestment"], false);

	let conversation = events[0]["conversationId"].as_str().unwrap();
	let stored = guide.stored(conversation, Some("assistant")).await;
	let stored = stored.last().unwrap();
	assert_eq!(stored.content, reply);
	assert!(!stored.touches_tax_or_investment);
	let stored_citations = decode(stored.citations_json.as_deref());
	assert!(stored_citations.iter().all(|c| c["key"] == SINKING_FUNDS));
	let urls: Vec<&Value> = stored_citations.iter().map(|c| &c["url"]).collect();
	let streamed_urls: Vec<&Value> = streamed.iter().map(|c| &c["url"]).collect();
	assert_eq!(urls, streamed_urls);

	let (_, visible) = support::rpc(&guide.state, &guide.token, "getMessages", json!({"conversationId": conversation})).await;
	let last = visible.as_array().unwrap().last().unwrap();
	assert_eq!(last["citationsJson"].as_str(), stored.citations_json.as_deref());
}

// when the reply cites a card that was never retrieved

#[tokio::test]
async fn then_the_key_is_stripped_and_stored_and_streamed_text_agree() {
	let guide = guide().await;
	guide.script(vec![
		search(&guide, &[SINKING_FUNDS]),
		text_response(&format!(
			"A sinking fund spreads the cost [^{SINKING_FUNDS}]. Zero-based envelopes also help [^{ZERO_BASED}], and so does [^invented-key]."
		)),
	]);

	let events = guide.chat_ok("How do I plan for annual bills?", None).await;
	let text = text_event(&events);

	let expected = format!("A sinking fund spreads the cost [^{SINKING_FUNDS}]. Zero-based envelopes also help, and so does.");
	assert_eq!(text["text"], expected.as_str());
	let keys: Vec<&Value> = text["citations"].as_array().unwrap().iter().map(|c| &c["key"]).collect();
	assert!(keys.iter().all(|k| **k == SINKING_FUNDS) && !keys.is_empty());

	let stored = guide.stored(events[0]["conversationId"].as_str().unwrap(), Some("assistant")).await;
	let stored = stored.last().unwrap();
	assert_eq!(stored.content, expected);
	assert!(!stored.content.contains(ZERO_BASED));
	assert!(!stored.content.contains("invented-key"));
	assert!(decode(stored.citations_json.as_deref()).iter().all(|c| c["key"] == SINKING_FUNDS));
}

#[tokio::test]
async fn then_a_reply_with_no_tool_results_has_every_key_stripped() {
	let guide = guide().await;
	guide.script(vec![text_response(&format!("Rule one [^{SINKING_FUNDS}] and two."))]);

	let events = guide.chat_ok("Tell me about sinking funds.", None).await;
	let text = text_event(&events);

	assert_eq!(text["text"], "Rule one and two.");
	assert_eq!(text["citations"], json!([]));
	let stored = guide.stored(events[0]["conversationId"].as_str().unwrap(), Some("assistant")).await;
	assert_eq!(stored.last().unwrap().content, "Rule one and two.");
	assert!(stored.last().unwrap().citations_json.is_none());
}

// when the reply cites a tax report

#[tokio::test]
async fn then_report_2026_resolves_to_the_report_sources() {
	let guide = guide().await;
	save_gb_profile(&guide).await;
	guide.script(vec![
		tool_response("get_tax_report", &json!({"entityId": guide.entity.id.to_string(), "startYear": 2026}), "call_1"),
		text_response("Your estimate is in the report [^report-2026]."),
	]);

	let events = guide.chat_ok("What will I owe for 2026/27?", None).await;
	let text = text_event(&events);
	let conversation = events[0]["conversationId"].as_str().unwrap();

	let tool = guide.stored(conversation, Some("tool")).await;
	let report: Value = serde_json::from_str(&tool[0].content).unwrap();
	assert_eq!(report["citeAs"], "report-2026");
	let sources: Vec<&str> = report["sources"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
	assert!(!sources.is_empty());

	assert_eq!(text["text"], "Your estimate is in the report [^report-2026].");
	let citations = text["citations"].as_array().unwrap();
	assert!(citations.iter().all(|c| c["key"] == "report-2026"));
	let urls: Vec<&str> = citations.iter().map(|c| c["url"].as_str().unwrap()).collect();
	assert!(sources.iter().all(|s| urls.contains(s)));
	assert!(citations[0]["title"].as_str().unwrap().starts_with("Tax report 2026/27"));
	assert_eq!(text["touchesTaxOrInvestment"], true);

	let stored = guide.stored(conversation, Some("assistant")).await;
	assert!(stored.last().unwrap().touches_tax_or_investment);
}

#[tokio::test]
async fn then_the_summary_of_a_pack_country_can_be_cited() {
	let guide = guide().await;
	save_gb_profile(&guide).await;
	guide.script(vec![
		tool_response("get_tax_summary", &json!({"entityId": guide.entity.id.to_string(), "startYear": 2026}), "call_1"),
		text_response("Your totals are in the summary [^summary-2026]."),
	]);

	let events = guide.chat_ok("Show my tax-ready totals.", None).await;
	let text = text_event(&events);

	assert!(text["text"].as_str().unwrap().contains("[^summary-2026]"));
	assert!(!text["citations"].as_array().unwrap().is_empty());
	assert_eq!(text["touchesTaxOrInvestment"], true);
}

// when a later turn cites what an earlier turn retrieved

#[tokio::test]
async fn then_it_resolves_from_the_stored_tool_result() {
	let guide = guide().await;
	let transport = guide.script(vec![
		search(&guide, &[SINKING_FUNDS]),
		text_response(&format!("Spread it out [^{SINKING_FUNDS}] and [^{ZERO_BASED}].")),
		text_response(&format!("Yes, the same card still applies [^{SINKING_FUNDS}].")),
	]);

	let first = guide.chat_ok("How do I plan for annual bills?", None).await;
	let conversation = first[0]["conversationId"].as_str().unwrap().to_owned();
	let second = guide.chat_ok("Does that still apply?", Some(&conversation)).await;

	let text = text_event(&second);
	assert_eq!(text["text"], format!("Yes, the same card still applies [^{SINKING_FUNDS}].").as_str());
	assert!(!text["citations"].as_array().unwrap().is_empty());

	// The model sees the stripped text of the first reply, never the
	// unresolved key. The brief lists every card id, so check the replayed
	// assistant message rather than the whole request.
	let requests = transport.recorded();
	assert_eq!(requests.len(), 3);
	let last = &requests[2].raw_body;
	assert!(last.contains(&format!("\"content\":\"Spread it out [^{SINKING_FUNDS}] and.\"")), "{last}");
	assert!(!last.contains(&format!("[^{ZERO_BASED}]")));
}

// when the reply is only an unresolved key

#[tokio::test]
async fn then_it_is_treated_as_an_empty_reply() {
	let guide = guide().await;
	guide.script(vec![text_response("[^invented-key]"), text_response(""), text_response("")]);

	let (status, body) = guide.chat("Hello", None).await;
	assert_eq!(status, StatusCode::BAD_GATEWAY);
	assert_eq!(body["code"], "AgentProviderException");
}

// when the model says nothing the first time

#[tokio::test]
async fn an_empty_reply_is_asked_for_once_more() {
	let guide = guide().await;
	guide.script(vec![text_response(""), text_response("Hello.")]);

	let (status, events) = guide.chat("Hello", None).await;
	assert_eq!(status, StatusCode::OK, "{events}");
	let replies: Vec<&Value> = events
		.as_array()
		.unwrap()
		.iter()
		.filter(|event| event["kind"] == "textDelta")
		.collect();
	assert_eq!(replies.len(), 1);
	assert_eq!(replies[0]["text"], "Hello.");

	let script = guide.script(vec![text_response(""), text_response(""), text_response("Yes.")]);
	let (status, events) = guide.chat("Are you there?", None).await;
	assert_eq!(status, StatusCode::OK, "{events}");
	assert!(script.recorded()[2].raw_body.contains("Your last reply was empty"));
}
