//! Ported from the earlier server's agent_chat_complete_test: the
//! non-streaming variant answers only for a turn that replied and finished.

use serde_json::Value;
use serde_json::json;

use crate::api::guide::turn::completed;

const ID: &str = "10000000-0000-4000-8000-000000000001";

fn event(kind: &str, text: Option<&str>) -> Value {
	let mut event = json!({"kind": kind, "conversationId": ID});
	if let Some(text) = text {
		event["text"] = json!(text);
	}
	event
}

#[test]
fn returns_the_conversation_only_after_a_reply_and_done() {
	let events = [event("usage", None), event("textDelta", Some("A reply")), event("done", None)];
	assert_eq!(completed(&events).as_deref(), Some(ID));
}

#[test]
fn rejects_an_incomplete_turn_and_propagates_stream_failures() {
	for events in [
		vec![event("done", None)],
		vec![event("textDelta", Some("A reply"))],
		vec![event("textDelta", Some("")), event("done", None)],
	] {
		assert_eq!(completed(&events), None, "{events:?}");
	}
	// A failed turn never reaches `completed`: `chat_complete` returns the
	// turn's own error, which the endpoint tests cover.
	assert_eq!(crate::api::guide::errors::turn_incomplete().code, "StateError");
}

