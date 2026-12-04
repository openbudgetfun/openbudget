//! Validates and presents one server-resolved budget view or question.

use std::sync::Arc;

use leptoskit::prelude::*;
use openbudget_agent_views::Envelopes;
use openbudget_agent_views::ReplyView;
use openbudget_agent_views::Widgets;
use serde_json::Value;

use super::assistant_document;
use crate::components::calm;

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
pub struct Ask(Arc<dyn Fn(String) + Send + Sync>);

impl Ask {
	pub fn new(handler: impl Fn(String) + Send + Sync + 'static) -> Self {
		Self(Arc::new(handler))
	}

	fn answer(&self, text: String) {
		(self.0)(text);
	}
}

/// A validated view: either server-resolved budget rows or a question.
pub struct ValidatedView {
	kind: ViewKind,
}

enum ViewKind {
	Budget(BudgetView),
	Question(QuestionView),
}

/// A view with server data and model-authored document kept separate.
struct BudgetView {
	rows: Vec<(String, Vec<(String, String)>)>,
	document: Option<String>,
	envelopes: Envelopes,
	data_key: String,
	fallback: String,
	truncated: bool,
	month: i32,
	currency: String,
}

/// A question with the model document that offers its choices.
struct QuestionView {
	question: String,
	fallback: String,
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
		_ => return None,
	};
	Some(ValidatedView { kind })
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
	let mut names = Vec::new();
	for field in fields {
		let (key, label) = match field.as_str()? {
			"assignedMinor" => ("assignedDisplay", "Assigned"),
			"availableMinor" => ("availableDisplay", "Available"),
			"goalUnderfundedMinor" => ("goalUnderfundedDisplay", "Goal underfunded"),
			_ => return None,
		};
		if names.iter().any(|(existing, _)| *existing == key) {
			return None;
		}
		names.push((key, label));
	}
	let raw_rows = value.get("data")?.get("envelopes")?;
	let envelopes = Envelopes::from_json(raw_rows).ok()?;
	let data_key = serde_json::to_string(raw_rows).ok()?;
	let fallback = value.get("textFallback")?.as_str()?;
	if fallback.len() > 16_384 {
		return None;
	}
	let data = raw_rows.as_array()?;
	if data.len() > 50 {
		return None;
	}
	let mut rows = Vec::new();
	for row in data {
		let name = row.get("name")?.as_str()?;
		if name.is_empty() || row.get("id")?.as_str()?.is_empty() {
			return None;
		}
		let mut cells = Vec::new();
		for (key, label) in &names {
			let display = row.get(*key)?.as_str()?;
			let minor = key.replace("Display", "Minor");
			row.get(&minor)?.as_str()?;
			cells.push(((*label).to_owned(), display.to_owned()));
		}
		rows.push((name.to_owned(), cells));
	}
	let document = document(value)?;
	Some(BudgetView {
		rows,
		document,
		envelopes,
		data_key,
		fallback: fallback.to_owned(),
		truncated: value.get("truncated")?.as_bool()?,
		month,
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
	Some(QuestionView {
		question: question.to_owned(),
		fallback: fallback.to_owned(),
		document: document(value)?,
	})
}

fn document(value: &Value) -> Option<Option<String>> {
	match value.get("document")? {
		Value::Null => Some(None),
		Value::String(text) if text.len() <= 4096 => Some(Some(text.clone())),
		_ => None,
	}
}

/// Render trusted rows independently of a model document and its local inputs.
pub fn render(view: ValidatedView, key: &str, ask: &Ask) -> Element {
	match view.kind {
		ViewKind::Budget(view) => render_budget(view, key, ask),
		ViewKind::Question(view) => render_question(view, key, ask),
	}
}

fn render_budget(view: BudgetView, key: &str, ask: &Ask) -> Element {
	let mut card = View()
		.class("gap-2")
		.child(calm::section_heading("Budget data"))
		.child(Text(
			chrono::NaiveDate::from_ymd_opt(view.month / 100, (view.month % 100) as u32, 1)
				.map(|date| date.format("%B %Y").to_string())
				.unwrap_or_default(),
		))
		.child(Text(view.currency.clone()));
	if view.rows.is_empty() {
		card = card.child(Text("No envelopes match."));
	}
	for (name, cells) in view.rows {
		let mut row = View()
			.class("gap-1")
			.child(Text(name).class("font-semibold"));
		for (label, value) in cells {
			row = row.child(calm::data_row(&label, None, &value));
		}
		card = card.child(row);
	}
	if view.truncated {
		card = card.child(Text("Showing the first 50 matches."));
	}
	let mut rendered_document = None;
	if let Some(document) = view
		.document
		.filter(|document| assistant_document::supported(document))
	{
		let initial = view.envelopes.clone();
		let initial_key = view.data_key.clone();
		let handler = ask.clone();
		let remembered = remember_keyed(&key, || {
			(
				ReplyView::new(initial, Widgets::All)
					.on_ask(move |text| handler.answer(text)),
				initial_key,
			)
		});
		let (reply, previous_key) = remembered.get_untracked();
		if previous_key != view.data_key {
			reply.set_envelopes(view.envelopes);
			remembered.set((reply.clone(), view.data_key));
		}
		let rendered = reply.render(&document);
		if !rendered.partial && rendered.diagnostics.is_empty() {
			rendered_document = Some(reply.view(move || document.clone()));
		}
	}
	if let Some(document) = rendered_document {
		card = card
			.child(calm::section_heading("Assistant view"))
			.child(document);
	} else {
		card = card
			.child(calm::section_heading("Budget summary"))
			.child(Text(view.fallback));
	}
	card
}

fn render_question(view: QuestionView, key: &str, ask: &Ask) -> Element {
	let QuestionView {
		question,
		fallback,
		document,
	} = view;
	if let Some(document) = document.filter(|document| assistant_document::asks(document)) {
		let handler = ask.clone();
		let remembered = remember_keyed(&key, || {
			ReplyView::new(Envelopes::empty(), Widgets::All)
				.on_ask(move |text| handler.answer(text))
		});
		let reply = remembered.get_untracked();
		let rendered = reply.render(&document);
		if !rendered.partial && rendered.diagnostics.is_empty() {
			return View()
				.class("gap-2")
				.child(calm::section_heading("Choose an answer"))
				.child(reply.view(move || document.clone()));
		}
	}
	View()
		.class("gap-2")
		.child(calm::section_heading("One question"))
		.child(Text(question))
		.child(Text(fallback))
}
