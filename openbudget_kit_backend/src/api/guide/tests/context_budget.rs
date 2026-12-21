//! Ported from the earlier server's context_budget_test.

use serde_json::Value;
use serde_json::json;

use crate::api::guide::context::CEILING_TOKENS;
use crate::api::guide::context::ContextWindow;
use crate::api::guide::context::HIGH_WATER_TOKENS;
use crate::api::guide::context::REQUEST_OVERHEAD_TOKENS;
use crate::api::guide::context::StoredMessage;
use crate::api::guide::context::estimate_json_tokens;
use crate::api::guide::context::window;

/// A fixed overhead of a call, standing in for the static rules and tools.
const FIXED_TOKENS: usize = 6500;

fn message(role: &str, content: &str) -> StoredMessage {
	StoredMessage {
		role: role.to_owned(),
		content: content.to_owned(),
		tool_calls_json: None,
		tool_call_id: None,
	}
}

/// A knowledge-card result, padded to about `tokens` estimated tokens.
fn card_result(cite_as: &str, tokens: usize) -> String {
	json!({
		"cards": [{
			"id": cite_as,
			"citeAs": cite_as,
			"sources": [{ "title": format!("Source of {cite_as}"), "url": format!("https://example.org/{cite_as}") }],
			"body": "x".repeat(tokens * 4),
		}],
	})
	.to_string()
}

fn tool_round(call_id: &str, result: &str) -> Vec<StoredMessage> {
	vec![
		StoredMessage {
			tool_calls_json: Some(
				json!([{
					"id": call_id,
					"type": "function",
					"function": { "name": "search_knowledge", "arguments": "{}" },
				}])
				.to_string(),
			),
			..message("assistant", "")
		},
		StoredMessage {
			tool_call_id: Some(call_id.to_owned()),
			..message("tool", result)
		},
	]
}

fn turn(index: usize, result: &str) -> Vec<StoredMessage> {
	let mut out = vec![message("user", &format!("Question {index}?"))];
	out.extend(tool_round(&format!("call_{index}"), result));
	out
}

fn reply(index: usize) -> StoredMessage {
	message("assistant", &format!("Answer {index}."))
}

fn conversation(count: usize, result_tokens: usize) -> Vec<StoredMessage> {
	let mut out = Vec::new();
	for index in 0..count {
		out.extend(turn(index, &card_result(&format!("card-{index}"), result_tokens)));
		out.push(reply(index));
	}
	out
}

/// One turn that fetches three results of 12,000 tokens, about 36,000 in all.
fn turn_with_three_large_results() -> Vec<StoredMessage> {
	let mut out = vec![message("user", "Show everything.")];
	for index in 0..3 {
		out.extend(tool_round(
			&format!("call_{index}"),
			&card_result(&format!("card-{index}"), 12000),
		));
	}
	out
}

fn tool_content(message: &Value) -> &str {
	message["content"].as_str().unwrap()
}

fn is_elided(message: &Value) -> bool {
	message["role"] == "tool"
		&& serde_json::from_str::<Value>(tool_content(message)).unwrap()["elided"] == json!(true)
}

fn tool_messages(window: &ContextWindow) -> Vec<&Value> {
	window.messages.iter().filter(|m| m["role"] == "tool").collect()
}

fn elided_flags(window: &ContextWindow) -> Vec<bool> {
	tool_messages(window).into_iter().map(is_elided).collect()
}

// below the high-water mark
#[test]
fn keeps_every_message_untouched() {
	let messages = conversation(4, 5000);
	let window = window(&messages, FIXED_TOKENS);
	assert!(window.fits);
	assert!(window.compaction_positions.is_empty());
	assert_eq!(window.elided_results, 0);
	assert_eq!(window.messages.len(), messages.len());
	assert!(!elided_flags(&window).contains(&true));
	assert!(window.history_tokens < HIGH_WATER_TOKENS);
}

// when the history crosses the high-water mark
#[test]
fn then_results_older_than_the_last_two_turns_are_elided() {
	let window = window(&conversation(6, 6000), FIXED_TOKENS);
	assert_eq!(elided_flags(&window), [true, true, true, true, false, false]);
	assert_eq!(window.elided_results, 4);
	assert_eq!(window.squeezed_results, 0);
}

#[test]
fn then_the_stub_names_the_tool_and_the_keys_it_carried() {
	let window = window(&conversation(6, 6000), FIXED_TOKENS);
	let first = tool_messages(&window)[0];
	assert_eq!(first["tool_call_id"], "call_0");
	assert_eq!(
		serde_json::from_str::<Value>(tool_content(first)).unwrap(),
		json!({ "elided": true, "tool": "search_knowledge", "citeAs": "card-0" })
	);
}

#[test]
fn then_it_happens_once_and_leaves_the_history_well_under_the_mark() {
	let window = window(&conversation(6, 6000), FIXED_TOKENS);
	assert_eq!(window.compaction_positions.len(), 1);
	assert!(window.history_tokens < 14000, "{}", window.history_tokens);
	assert!(window.fits);
}

#[test]
fn then_the_stored_rows_are_not_rewritten() {
	let messages = conversation(6, 6000);
	let _ = window(&messages, FIXED_TOKENS);
	assert!(
		messages
			.iter()
			.filter(|m| m.role == "tool")
			.all(|m| !m.content.contains("\"elided\""))
	);
}

// when the history keeps growing after a compaction
#[test]
fn then_nothing_more_is_elided_until_it_crosses_again() {
	let before = window(&conversation(6, 6000), FIXED_TOKENS);
	let after = window(&conversation(8, 6000), FIXED_TOKENS);
	assert_eq!(before.compaction_positions.len(), 1);
	assert_eq!(after.compaction_positions, before.compaction_positions);
	let tools = elided_flags(&after);
	assert!(tools[..4].iter().all(|e| *e));
	assert!(tools[4..].iter().all(|e| !*e));
}

#[test]
fn then_each_new_crossing_compacts_exactly_once() {
	let window = window(&conversation(12, 6000), FIXED_TOKENS);
	assert_eq!(window.compaction_positions.len(), 2);
	assert!(window.compaction_positions[0] < window.compaction_positions[1]);
	let tools = elided_flags(&window);
	assert!(tools[..8].iter().all(|e| *e));
	assert!(tools[8..].iter().all(|e| !*e));
}

#[test]
fn then_replaying_a_longer_conversation_keeps_the_earlier_prefix() {
	let shorter = window(&conversation(7, 6000), FIXED_TOKENS);
	let longer = window(&conversation(8, 6000), FIXED_TOKENS);
	assert_eq!(&longer.messages[..shorter.messages.len()], &shorter.messages[..]);
}

// when one turn is over the mark and nothing older can go
#[test]
fn then_calls_in_that_turn_do_not_compact() {
	let window = window(&turn_with_three_large_results(), FIXED_TOKENS);
	assert!(window.compaction_positions.is_empty());
}

// at the ceiling
#[test]
fn then_the_oldest_results_of_the_turn_are_elided_to_fit() {
	let window = window(&turn_with_three_large_results(), FIXED_TOKENS);
	assert!(window.fits);
	assert_eq!(window.squeezed_results, 1);
	assert_eq!(elided_flags(&window), [true, false, false]);
	assert!(window.history_tokens + FIXED_TOKENS + REQUEST_OVERHEAD_TOKENS <= CEILING_TOKENS);
}

#[test]
fn then_a_history_that_cannot_fit_even_elided_does_not_fit() {
	let mut messages = vec![message("user", &"y".repeat(4000))];
	messages.extend(turn_with_three_large_results().into_iter().skip(1));
	let window = window(&messages, CEILING_TOKENS - 500);
	assert!(!window.fits);
}

// stubs
#[test]
fn list_every_key_of_a_result_that_carried_several() {
	let cards: Vec<Value> = ["card-a", "card-b"]
		.iter()
		.map(|key| {
			json!({
				"id": key,
				"citeAs": key,
				"sources": [{ "title": key, "url": format!("https://example.org/{key}") }],
				"body": "x".repeat(40000),
			})
		})
		.collect();
	let several = json!({ "cards": cards }).to_string();
	let mut messages = turn(0, &several);
	messages.push(reply(0));
	messages.extend(conversation(3, 6000));
	let window = window(&messages, FIXED_TOKENS);
	assert!(!window.compaction_positions.is_empty());
	assert_eq!(
		serde_json::from_str::<Value>(tool_content(tool_messages(&window)[0])).unwrap(),
		json!({ "elided": true, "tool": "search_knowledge", "citeAs": ["card-a", "card-b"] })
	);
}

#[test]
fn are_not_used_for_a_result_that_is_already_smaller() {
	let tiny = r#"{"error":"no"}"#;
	let mut messages = turn(0, tiny);
	messages.push(reply(0));
	messages.extend(conversation(6, 6000));
	let window = window(&messages, FIXED_TOKENS);
	assert!(!window.compaction_positions.is_empty());
	assert_eq!(tool_content(tool_messages(&window)[0]), tiny);
}

#[test]
fn estimates_the_history_with_the_shared_token_estimate() {
	let window = window(&conversation(2, 1000), FIXED_TOKENS);
	let sum: usize = window.messages.iter().map(estimate_json_tokens).sum();
	assert_eq!(window.history_tokens, sum);
}
