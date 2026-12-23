//! Validates and presents one server-resolved budget view or question.

use std::sync::Arc;

use leptoskit::prelude::*;
use crate::remember_keyed;
use openbudget_agent_views::Envelopes;
use openbudget_agent_views::ReplyView;
use openbudget_agent_views::Widgets;
use serde_json::Value;

use super::assistant_document;
use crate::components::calm;
use crate::components::widgets::Desk;
use crate::components::widgets::Inline;
use crate::components::widgets::Offer;
use crate::components::widgets::inline;
use crate::components::widgets::offer;

/// Context in which a reply was requested.
#[derive(Clone, Debug)]
pub struct ViewContext {
	pub entity_id: String,
	pub currency: String,
}

/// What pressing one of a view's `ask` buttons does.
///
/// Only the text of the answer leaves the view. Sending it as the next
/// message is the caller's decision, so a document can ask a question but
/// never change a budget by itself.
#[derive(Clone)]
pub struct Ask {
	handler: Arc<dyn Fn(String) + Send + Sync>,
	/// What a widget in a reply needs around it. Without it a widget shows
	/// only its summary.
	desk: Option<Desk>,
}

impl Ask {
	pub fn new(handler: impl Fn(String) + Send + Sync + 'static) -> Self {
		Self {
			handler: Arc::new(handler),
			desk: None,
		}
	}

	/// Lets widgets in replies be used, with `desk` to hear their buttons.
	pub(crate) fn with_desk(mut self, desk: Desk) -> Self {
		self.desk = Some(desk);
		self
	}

	fn answer(&self, text: String) {
		(self.handler)(text);
	}
}

/// A validated view: server-resolved budget rows, a question, a widget or
/// screens to open.
pub struct ValidatedView {
	kind: ViewKind,
}

enum ViewKind {
	Budget(BudgetView),
	Question(QuestionView),
	Widget(Inline),
	Screens(Offer),
}

/// A view with server data and model-authored document kept separate.
struct BudgetView {
	rows: Vec<(String, Vec<(&'static str, String)>)>,
	/// Model document already checked with `assistant_document::inspect`.
	document: Option<String>,
	envelopes: Envelopes,
	/// Length-prefixed 128-bit FNV-1a fingerprint of `data.envelopes`, avoiding
	/// JSON re-serialization and keeping `sha2` out of the Assistant split chunk.
	data_fingerprint: u128,
	fallback: String,
	truncated: bool,
	month_label: String,
	currency: String,
}

/// A question with the model document that offers its choices.
struct QuestionView {
	question: String,
	fallback: String,
	/// Model document already checked with `assistant_document::inspect`.
	document: Option<String>,
}

/// Validate the whole view before any of it is shown.
pub fn validate(value: &Value, context: &ViewContext) -> Option<ValidatedView> {
	let dataset = value.get("dataset")?.as_str()?;
	let source = value.get("source")?;
	let source_type = source.get("type")?.as_str()?;
	let expected_source = match dataset {
		"envelope_funding" => "budget_month",
		"budget_question" => "budget_conversation",
		"widget" => "budget_widget",
		"app_screens" => "app",
		_ => return None,
	};
	if value.get("version")?.as_u64()? != 1
		|| source_type != expected_source
		|| source.get("entityId")?.as_str()? != context.entity_id
		|| value.get("documentTrust")?.as_str()? != "model"
	{
		return None;
	}
	let kind = match dataset {
		"envelope_funding" => ViewKind::Budget(budget(value, context)?),
		"budget_question" => ViewKind::Question(question(value)?),
		"widget" => ViewKind::Widget(Inline::read(value)?),
		"app_screens" => ViewKind::Screens(Offer::read(value)?),
		_ => return None,
	};
	Some(ValidatedView { kind })
}

fn fnv1a_128_update(mut hash: u128, bytes: &[u8]) -> u128 {
	const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013B;
	for &byte in bytes {
		hash ^= u128::from(byte);
		hash = hash.wrapping_mul(PRIME);
	}
	hash
}

fn envelopes_fingerprint(rows: &[Value]) -> u128 {
	let mut hash: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
	hash = fnv1a_128_update(hash, &(rows.len() as u64).to_le_bytes());
	for row in rows {
		if let Some(map) = row.as_object() {
			hash = fnv1a_128_update(hash, &(map.len() as u64).to_le_bytes());
			for (key, value) in map {
				hash = fnv1a_128_update(hash, &(key.len() as u64).to_le_bytes());
				hash = fnv1a_128_update(hash, key.as_bytes());
				if let Some(text) = value.as_str() {
					hash = fnv1a_128_update(hash, &(text.len() as u64).to_le_bytes());
					hash = fnv1a_128_update(hash, text.as_bytes());
				}
			}
		}
	}
	hash
}

fn budget(value: &Value, context: &ViewContext) -> Option<BudgetView> {
	if value.get("currencyCode")?.as_str()? != context.currency {
		return None;
	}
	let month = i32::try_from(value.get("period")?.get("month")?.as_i64()?).ok()?;
	if !(1000..=9999).contains(&(month / 100)) || !(1..=12).contains(&(month % 100)) {
		return None;
	}
	let fields = value.get("fields")?.as_array()?;
	if fields.is_empty() || fields.len() > 3 {
		return None;
	}
	let mut names = Vec::with_capacity(fields.len());
	for field in fields {
		let (minor_key, display_key, label) = match field.as_str()? {
			"assignedMinor" => ("assignedMinor", "assignedDisplay", "Assigned"),
			"availableMinor" => ("availableMinor", "availableDisplay", "Available"),
			"goalUnderfundedMinor" => {
				("goalUnderfundedMinor", "goalUnderfundedDisplay", "Goal underfunded")
			}
			_ => return None,
		};
		if names.iter().any(|(_, existing, _)| *existing == display_key) {
			return None;
		}
		names.push((minor_key, display_key, label));
	}
	let raw_rows = value.get("data")?.get("envelopes")?;
	let data = raw_rows.as_array()?;
	if data.len() > 50 {
		return None;
	}
	let envelopes = Envelopes::from_json(raw_rows).ok()?;
	let fallback = value.get("textFallback")?.as_str()?;
	if fallback.len() > 16_384 {
		return None;
	}
	let mut rows = Vec::with_capacity(data.len());
	for row in data {
		let name = row.get("name")?.as_str()?;
		if name.is_empty() || row.get("id")?.as_str()?.is_empty() {
			return None;
		}
		let mut cells = Vec::with_capacity(names.len());
		for &(minor_key, display_key, label) in &names {
			let display = row.get(display_key)?.as_str()?;
			row.get(minor_key)?.as_str()?;
			cells.push((label, display.to_owned()));
		}
		rows.push((name.to_owned(), cells));
	}
	let truncated = value.get("truncated")?.as_bool()?;
	let document = document(value)?.filter(|doc| assistant_document::inspect(doc).supported);
	let data_fingerprint = if document.is_some() {
		envelopes_fingerprint(data)
	} else {
		0
	};
	let month_label = chrono::NaiveDate::from_ymd_opt(month / 100, (month % 100) as u32, 1)
		.map(|date| date.format("%B %Y").to_string())
		.unwrap_or_default();
	Some(BudgetView {
		rows,
		document,
		envelopes,
		data_fingerprint,
		fallback: fallback.to_owned(),
		truncated,
		month_label,
		currency: context.currency.clone(),
	})
}

fn question(value: &Value) -> Option<QuestionView> {
	let question = value.get("question")?.as_str()?;
	if question.is_empty() || question.len() > 500 {
		return None;
	}
	let fallback = value.get("textFallback")?.as_str()?;
	if fallback.is_empty() || fallback.len() > 2_000 {
		return None;
	}
	let document = document(value)?.filter(|doc| assistant_document::inspect(doc).asks);
	Some(QuestionView {
		question: question.to_owned(),
		fallback: fallback.to_owned(),
		document,
	})
}

fn document(value: &Value) -> Option<Option<String>> {
	match value.get("document")? {
		Value::Null => Some(None),
		Value::String(text) if text.len() <= 4096 => Some(Some(text.clone())),
		_ => None,
	}
}

impl ValidatedView {
	/// Whether this is a widget, which reads figures when it opens.
	pub(crate) const fn is_widget(&self) -> bool {
		matches!(self.kind, ViewKind::Widget(_))
	}
}

/// Render trusted rows independently of a model document and its local inputs.
pub fn render(view: ValidatedView, key: &str, ask: &Ask) -> Element {
	render_ref(&view, key, ask)
}

/// Render a pre-validated view by reference without re-validating or cloning
/// its outer container.
pub(crate) fn render_ref(view: &ValidatedView, key: &str, ask: &Ask) -> Element {
	render_in(view, key, ask, true)
}

/// [`render_ref`], for a reply that may not be the `newest` with a widget.
pub(crate) fn render_in(view: &ValidatedView, key: &str, ask: &Ask, newest: bool) -> Element {
	match &view.kind {
		ViewKind::Budget(view) => render_budget(view, key, ask),
		ViewKind::Question(view) => render_question(view, key, ask),
		ViewKind::Widget(view) => match &ask.desk {
			Some(desk) => inline(desk, key, view, newest),
			None => Text(view.summary().to_owned()),
		},
		// The reply's own words say where to go when nothing here can.
		ViewKind::Screens(view) => ask
			.desk
			.as_ref()
			.map_or_else(View, |desk| offer(desk, view)),
	}
}

fn render_budget(view: &BudgetView, key: &str, ask: &Ask) -> Element {
	let mut card = View()
		.class("gap-2")
		.child(calm::section_heading("Budget data"))
		.child(Text(view.month_label.clone()))
		.child(Text(view.currency.clone()));
	if view.rows.is_empty() {
		card = card.child(Text("No envelopes match."));
	}
	for (name, cells) in &view.rows {
		let mut row = View()
			.class("gap-1")
			.child(Text(name.clone()).class("font-semibold"));
		for (label, value) in cells {
			row = row.child(calm::data_row(label, None, value));
		}
		card = card.child(row);
	}
	if view.truncated {
		card = card.child(Text("Showing the first 50 matches."));
	}
	let mut rendered_document = None;
	if let Some(document) = view.document.as_deref() {
		let fingerprint = view.data_fingerprint;
		let remembered = remember_keyed(&key, || {
			let handler = ask.clone();
			(
				ReplyView::new(view.envelopes.clone(), Widgets::All)
					.on_ask(move |text| handler.answer(text)),
				fingerprint,
			)
		});
		let (reply, previous_fingerprint) = remembered.get_untracked();
		if previous_fingerprint != fingerprint {
			reply.set_envelopes(view.envelopes.clone());
			remembered.set((reply.clone(), fingerprint));
		}
		let rendered = reply.render(document);
		if !rendered.partial && rendered.diagnostics.is_empty() {
			rendered_document = Some(rendered.element);
		}
	}
	if let Some(document) = rendered_document {
		card = card
			.child(calm::section_heading("Assistant view"))
			.child(document);
	} else {
		card = card
			.child(calm::section_heading("Budget summary"))
			.child(Text(view.fallback.clone()));
	}
	card
}

fn render_question(view: &QuestionView, key: &str, ask: &Ask) -> Element {
	if let Some(document) = view.document.as_deref() {
		let remembered = remember_keyed(&key, || {
			let handler = ask.clone();
			ReplyView::new(Envelopes::empty(), Widgets::All)
				.on_ask(move |text| handler.answer(text))
		});
		let reply = remembered.get_untracked();
		let rendered = reply.render(document);
		if !rendered.partial && rendered.diagnostics.is_empty() {
			return View()
				.class("gap-2")
				.child(calm::section_heading("Choose an answer"))
				.child(rendered.element);
		}
	}
	View()
		.class("gap-2")
		.child(calm::section_heading("One question"))
		.child(Text(view.question.clone()))
		.child(Text(view.fallback.clone()))
}
