//! Portable, read-only agent documents for a budget conversation.
//!
//! Create one [`ReplyView`] for each reply and source entity. Keep it while
//! that reply streams or is revisited; never share it between replies.

use std::collections::BTreeMap;
use std::fmt;

use leptoskit_agent_ui::AgentUi;
pub use leptoskit_agent_ui::Diagnostic;
pub use leptoskit_agent_ui::Rendered;
pub use leptoskit_agent_ui::Value;
pub use leptoskit_agent_ui::Widgets;
use leptoskit_native::Element;
use serde_json::Value as Json;

const MAX_ROWS: usize = 500;
const MAX_TEXT: usize = 4096;
const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

/// An invalid or oversized envelope data payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataError(pub &'static str);

impl fmt::Display for DataError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(self.0)
	}
}
impl std::error::Error for DataError {}

/// Validated `data.envelopes` from an envelope funding view.
///
/// Each field must be a bounded string. Minor-unit amounts remain strings;
/// an additional `<field>Chart` number is available only when exactly
/// representable as an f64 integer. Display strings come from the server.
#[derive(Debug, Clone)]
pub struct Envelopes(Vec<Value>);

impl Envelopes {
	/// No rows, for a document that asks a question instead of showing data.
	pub fn empty() -> Self {
		Self(Vec::new())
	}

	/// Validate the `data.envelopes` array before sharing it with a document.
	pub fn from_json(rows: &Json) -> Result<Self, DataError> {
		let rows = rows
			.as_array()
			.ok_or(DataError("envelopes must be an array"))?;
		if rows.len() > MAX_ROWS {
			return Err(DataError("too many envelopes"));
		}
		let mut result = Vec::with_capacity(rows.len());
		for row in rows {
			let row = row
				.as_object()
				.ok_or(DataError("envelope must be an object"))?;
			if row.len() > 32 {
				return Err(DataError("too many envelope fields"));
			}
			let mut record = BTreeMap::new();
			for (key, value) in row {
				if key.len() > 128 || key.ends_with("Chart") {
					return Err(DataError("invalid field name"));
				}
				let text = value
					.as_str()
					.ok_or(DataError("envelope fields must be strings"))?;
				if text.len() > MAX_TEXT {
					return Err(DataError("envelope field is too long"));
				}
				if key.ends_with("Minor") {
					let digits = text.strip_prefix('-').unwrap_or(text);
					if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
						return Err(DataError("minor units must be signed decimal integers"));
					}
					let amount: i64 = text
						.parse()
						.map_err(|_| DataError("minor units exceed i64"))?;
					if (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&amount) {
						record.insert(format!("{key}Chart"), Value::Number(amount as f64));
					}
				}
				record.insert(key.clone(), Value::from(text));
			}
			if !record.contains_key("id") || !record.contains_key("name") {
				return Err(DataError("envelope requires id and name"));
			}
			result.push(Value::Record(record));
		}
		Ok(Self(result))
	}
}

/// One reply's isolated renderer and local hypothetical inputs.
#[derive(Clone)]
pub struct ReplyView {
	ui: AgentUi,
}

impl ReplyView {
	/// Construct a fresh reply. Action buttons are disabled; local inputs work.
	pub fn new(envelopes: Envelopes, widgets: Widgets) -> Self {
		Self {
			ui: AgentUi::new()
				.show_errors(false)
				.widgets(widgets)
				.data("envelopes", envelopes.0),
		}
	}

	/// Replace authoritative data without resetting this reply's local inputs.
	pub fn set_envelopes(&self, envelopes: Envelopes) {
		self.ui.set_data("envelopes", envelopes.0);
	}

	/// Handle the document's `ask` buttons.
	///
	/// A button's `value` is passed back as its text, or as a whole number
	/// when it holds one. Every other action and value is ignored: a view
	/// can ask the reader a question, never perform a change.
	pub fn on_ask(self, handler: impl Fn(String) + Send + Sync + 'static) -> Self {
		Self {
			ui: self.ui.on_action(move |action| {
				if action.name != "ask" {
					return;
				}
				let answer = match &action.value {
					Value::Text(text) => text.clone(),
					Value::Number(number) if number.is_finite() => {
						if number.fract() == 0.0 && number.abs() < 1e15 {
							format!("{number:.0}")
						} else {
							number.to_string()
						}
					}
					_ => return,
				};
				handler(answer);
			}),
		}
	}

	/// Render a complete or partially streamed document, retaining diagnostics.
	pub fn render(&self, source: &str) -> Rendered {
		self.ui.render(source)
	}

	/// Render a reactive stream of document text.
	pub fn view(&self, source: impl Fn() -> String + Send + Sync + 'static) -> Element {
		self.ui.view(source)
	}

	/// Check a document for diagnostics without displaying them to the reader.
	pub fn check(&self, source: &str) -> Vec<Diagnostic> {
		self.ui.check(source)
	}

	/// Inspect a local input or formula value.
	pub fn value(&self, name: &str) -> Option<Value> {
		self.ui.value(name)
	}
}

/// Canonical generated reference for the configured built-in registry.
/// The sample establishes the shape of the read-only `envelopes` binding.
pub fn reference() -> String {
	let sample = serde_json::json!([{ "id": "example", "name": "Groceries", "assignedMinor": "5000", "assignedDisplay": "50.00 GBP", "goalUnderfundedMinor": "1234", "goalUnderfundedDisplay": "12.34 GBP" }]);
	ReplyView::new(
		Envelopes::from_json(&sample).expect("valid reference sample"),
		Widgets::All,
	)
	.ui
	.reference()
}
