//! Keeps every model call under the context ceiling.
//!
//! **Compaction with hysteresis.** When the history of a call passes
//! [`HIGH_WATER_TOKENS`], the bodies of tool results older than the last
//! [`KEPT_TURNS`] turns are replaced by `{"elided": true, "tool": "...",
//! "citeAs": "..."}`. The history then sits well under the mark and nothing
//! more happens until it crosses again, so the provider's prompt cache breaks
//! once per crossing and not on every call.
//!
//! **Nothing is stored.** The compaction is a pure function of the stored
//! rows, replayed from the first message on every call, so later turns
//! reuse earlier compactions byte for byte. The rows are never rewritten,
//! so the citation catalogue still resolves every key an elided result
//! carried.
//!
//! **The ceiling.** If a window is still over [`CEILING_TOKENS`] after
//! compaction, tool results are elided oldest first, for this call only,
//! until it fits. If it cannot fit even then, [`ContextWindow::fits`] is
//! false.

use std::collections::HashMap;
use std::collections::HashSet;

use serde_json::Value;
use serde_json::json;

use super::citations::CitationCatalogue;

/// The most estimated tokens one model call may carry.
pub const CEILING_TOKENS: usize = 40_000;

/// The estimated tokens of history that start a compaction.
pub const HIGH_WATER_TOKENS: usize = 32_000;

/// How many of the newest turns keep their tool results.
pub const KEPT_TURNS: usize = 2;

/// The most estimated tokens one user message may carry.
pub const MAX_MESSAGE_TOKENS: usize = 4_000;

/// Tokens set aside for the request fields around the messages and tools.
pub const REQUEST_OVERHEAD_TOKENS: usize = 100;

/// A rough token count for `text`: its UTF-16 length divided by four,
/// rounded up. The budgets are estimates, so the server carries no
/// tokenizer.
#[must_use]
pub fn estimate_tokens(text: &str) -> usize {
	text.encode_utf16().count().div_ceil(4)
}

/// The estimated tokens of a JSON value as it is encoded on the wire.
#[must_use]
pub fn estimate_json_tokens(value: &Value) -> usize {
	estimate_tokens(&value.to_string())
}

/// One stored message, as compaction needs it.
#[derive(Clone, Debug)]
pub struct StoredMessage {
	pub role: String,
	pub content: String,
	pub tool_calls_json: Option<String>,
	pub tool_call_id: Option<String>,
}

impl From<&openbudget_db::AgentMessage> for StoredMessage {
	fn from(message: &openbudget_db::AgentMessage) -> Self {
		Self {
			role: message.role.clone(),
			content: message.content.clone(),
			tool_calls_json: message.tool_calls_json.clone(),
			tool_call_id: message.tool_call_id.clone(),
		}
	}
}

/// The conversation part of one model call after compaction.
#[derive(Clone, Debug)]
pub struct ContextWindow {
	/// The history as chat messages, oldest first.
	pub messages: Vec<Value>,
	/// The estimated tokens of [`Self::messages`].
	pub history_tokens: usize,
	/// The index in `messages` at which each compaction fired, oldest first.
	pub compaction_positions: Vec<usize>,
	/// How many tool results are replaced by an elision stub.
	pub elided_results: usize,
	/// How many of those were elided only to stay under the ceiling.
	pub squeezed_results: usize,
	/// False when even a history with every result elided is over the
	/// ceiling, so the call must not be made.
	pub fits: bool,
}

struct Entry {
	turn: usize,
	full: Value,
	full_tokens: usize,
	stub: Option<Value>,
	stub_tokens: usize,
	precedes_model_call: bool,
}

impl Entry {
	fn new(turn: usize, full: Value, stub: Option<Value>, precedes_model_call: bool) -> Self {
		let full_tokens = estimate_json_tokens(&full);
		let stub_tokens = stub.as_ref().map_or(0, estimate_json_tokens);
		Self {
			turn,
			full,
			full_tokens,
			stub,
			stub_tokens,
			precedes_model_call,
		}
	}

	/// A result smaller than its stub gains nothing from being elided.
	fn can_elide(&self) -> bool {
		self.stub.is_some() && self.stub_tokens < self.full_tokens
	}

	fn tokens_when_eliding_before(&self, elide_before: usize) -> usize {
		if self.can_elide() && self.turn < elide_before {
			self.stub_tokens
		} else {
			self.full_tokens
		}
	}
}

/// Builds the history of the next call from the stored `messages`, oldest
/// first. `fixed_tokens` estimates the system messages and tool definitions.
#[must_use]
pub fn window(messages: &[StoredMessage], fixed_tokens: usize) -> ContextWindow {
	let entries = entries_of(messages);
	let ceiling = CEILING_TOKENS
		.saturating_sub(fixed_tokens)
		.saturating_sub(REQUEST_OVERHEAD_TOKENS);
	let high_water = HIGH_WATER_TOKENS.min(ceiling);

	let mut elide_before = 0_usize;
	let mut positions = Vec::new();
	let mut tokens = 0_usize;
	for (index, entry) in entries.iter().enumerate() {
		tokens += entry.tokens_when_eliding_before(elide_before);
		// A model call follows a user message and a batch of tool results.
		if !entry.precedes_model_call || tokens <= high_water {
			continue;
		}
		let boundary = (entry.turn + 1).saturating_sub(KEPT_TURNS);
		if boundary <= elide_before {
			continue;
		}
		elide_before = boundary;
		positions.push(index);
		tokens = entries[..=index]
			.iter()
			.map(|e| e.tokens_when_eliding_before(elide_before))
			.sum();
	}

	let mut squeezed = HashSet::new();
	let mut overflow = tokens as i64 - ceiling as i64;
	for (index, entry) in entries.iter().enumerate() {
		if overflow <= 0 {
			break;
		}
		if !entry.can_elide() || entry.turn < elide_before {
			continue;
		}
		squeezed.insert(index);
		overflow -= (entry.full_tokens - entry.stub_tokens) as i64;
	}

	let mut output = Vec::with_capacity(entries.len());
	let mut output_tokens = 0;
	let mut elided = 0;
	for (index, entry) in entries.into_iter().enumerate() {
		let is_elided =
			entry.can_elide() && (entry.turn < elide_before || squeezed.contains(&index));
		if is_elided {
			elided += 1;
			output_tokens += entry.stub_tokens;
			output.push(entry.stub.expect("stub"));
		} else {
			output_tokens += entry.full_tokens;
			output.push(entry.full);
		}
	}

	ContextWindow {
		messages: output,
		history_tokens: output_tokens,
		compaction_positions: positions,
		elided_results: elided,
		squeezed_results: squeezed.len(),
		fits: overflow <= 0,
	}
}

fn entries_of(messages: &[StoredMessage]) -> Vec<Entry> {
	let mut entries = Vec::new();
	let mut tool_names: HashMap<String, String> = HashMap::new();
	let mut turn = 0;
	let mut seen_user = false;
	for message in messages {
		match message.role.as_str() {
			"user" => {
				if seen_user {
					turn += 1;
				}
				seen_user = true;
				entries.push(Entry::new(
					turn,
					json!({ "role": "user", "content": message.content }),
					None,
					true,
				));
			}
			"assistant" => {
				let tool_calls = decode_tool_calls(message.tool_calls_json.as_deref());
				for call in tool_calls.iter().flatten() {
					let id = call.get("id").and_then(Value::as_str);
					let name = call
						.get("function")
						.and_then(|f| f.get("name"))
						.and_then(Value::as_str);
					if let (Some(id), Some(name)) = (id, name) {
						tool_names.insert(id.to_owned(), name.to_owned());
					}
				}
				let mut full = json!({
					"role": "assistant",
					"content": if message.content.is_empty() {
						Value::Null
					} else {
						Value::String(message.content.clone())
					},
				});
				if let Some(calls) = tool_calls {
					full["tool_calls"] = Value::Array(calls);
				}
				entries.push(Entry::new(turn, full, None, false));
			}
			"tool" => {
				let Some(id) = &message.tool_call_id else { continue };
				let full = json!({ "role": "tool", "tool_call_id": id, "content": message.content });
				let stub = json!({
					"role": "tool",
					"tool_call_id": id,
					"content": stub_for(tool_names.get(id).map(String::as_str), &message.content),
				});
				entries.push(Entry::new(turn, full, Some(stub), true));
			}
			_ => {}
		}
	}
	entries
}

/// `{"elided": true, "tool": "...", "citeAs": "..."}`: what is left of a
/// tool result. The keys it made citable stay named.
fn stub_for(tool_name: Option<&str>, content: &str) -> String {
	let keys = CitationCatalogue::keys_of(content);
	let mut stub = serde_json::Map::new();
	stub.insert("elided".into(), Value::Bool(true));
	if let Some(name) = tool_name {
		stub.insert("tool".into(), Value::String(name.to_owned()));
	}
	match keys.len() {
		0 => {}
		1 => {
			stub.insert("citeAs".into(), Value::String(keys[0].clone()));
		}
		_ => {
			stub.insert("citeAs".into(), json!(keys));
		}
	}
	Value::Object(stub).to_string()
}

fn decode_tool_calls(json: Option<&str>) -> Option<Vec<Value>> {
	match serde_json::from_str::<Value>(json.filter(|j| !j.is_empty())?) {
		Ok(Value::Array(calls)) => Some(calls),
		_ => None,
	}
}
