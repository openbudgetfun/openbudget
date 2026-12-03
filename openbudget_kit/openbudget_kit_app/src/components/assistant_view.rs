//! Validates and presents one server-resolved budget view.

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

/// A view with server data and model-authored document kept separate.
pub struct ValidatedView {
	rows: Vec<(String, Vec<(String, String)>)>,
	document: Option<String>,
	envelopes: Envelopes,
	data_key: String,
	fallback: String,
	truncated: bool,
	month: i32,
	currency: String,
}

/// Validate the complete envelope before either its rows or document are shown.
pub fn validate(value: &Value, context: &ViewContext) -> Option<ValidatedView> {
	let source = value.get("source")?;
	if value.get("version")?.as_u64()? != 1
		|| value.get("dataset")?.as_str()? != "envelope_funding"
		|| source.get("type")?.as_str()? != "budget_month"
		|| source.get("entityId")?.as_str()? != context.entity_id
		|| value.get("currencyCode")?.as_str()? != context.currency
		|| value.get("documentTrust")?.as_str()? != "model"
	{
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
	let document = match value.get("document")? {
		Value::Null => None,
		Value::String(text) if text.len() <= 4096 => Some(text.clone()),
		_ => return None,
	};
	Some(ValidatedView {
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

/// Render trusted rows independently of a model document and its local inputs.
pub fn render(view: ValidatedView, key: &str) -> Element {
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
		let remembered = remember_keyed(&key, || {
			(ReplyView::new(initial, Widgets::All), initial_key)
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
