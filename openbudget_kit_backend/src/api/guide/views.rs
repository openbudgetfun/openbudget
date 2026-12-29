//! The view tools of an entity-scoped guide conversation: a server-resolved
//! envelope funding dataset, a clarifying question with answer buttons, and
//! the Agent UI Markdown reference.
//!
//! A model-authored document is untrusted: it travels as `document` with
//! `documentTrust: "model"`, and the app checks it before showing it. The
//! figures come only from the server-resolved `data`, never from the
//! document, and a view cannot apply a proposal.

use std::collections::HashMap;

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;

use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

/// The tools whose result carries a `view` the app can show.
pub const VIEW_TOOL_NAMES: [&str; 5] = [
	"compose_budget_view",
	"ask_budget_question",
	super::widgets::SHOW,
	super::widgets::MAKE,
	super::widgets::OPEN,
];

/// The most views one turn may attach.
pub const MAX_VIEWS_PER_TURN: usize = 3;

/// The most rows a funding view carries.
const MAX_ROWS: usize = 50;

/// The Agent UI Markdown language reference, pinned for the shipped
/// renderer registry.
pub const AGENT_UI_REFERENCE: &str = include_str!("data/agent_ui_reference.md");

/// `{"reference": ...}`, for an entity the caller may read.
///
/// # Errors
///
/// `ValidationException` for any argument.
pub async fn ui_reference(state: &BackendState, user_id: Id<AuthAccount>, entity_id: Id<Entity>, args: &Value) -> Result<Value, ApiError> {
	if args.as_object().is_some_and(|a| !a.is_empty()) {
		return Err(ApiError::validation("This tool takes no arguments."));
	}
	state.require_entity(user_id, entity_id, RoleLevel::Viewer).await?;
	Ok(json!({"reference": AGENT_UI_REFERENCE}))
}

/// Amounts written the way the earlier server wrote them for the model:
/// plain minor units with the currency's decimals, then the code.
#[must_use]
pub fn format_amount(minor: i64, currency_code: &str) -> String {
	let decimals = openbudget_money::currency_for_code(currency_code).map_or(2, |c| c.decimals);
	format!("{} {currency_code}", openbudget_money::format_minor_units(minor, decimals))
}

/// Which currency the amounts of a tool's answer are in.
#[derive(Clone, Default)]
struct Currencies {
	own: Option<String>,
	base: Option<String>,
}

/// Puts each amount of `answer` beside its minor units as a person would
/// read it: `balanceDisplay` for `balanceMinor`. A model that is given only
/// 4744 has told people of £4,744.
///
/// An amount whose currency the answer does not name is left as it is.
pub(crate) fn write_amounts(answer: &mut Value) {
	write_amounts_in(answer, &Currencies::default());
}

/// Takes out what [`write_amounts`] put in, for a tool whose earlier answer
/// may be sent back to it changed.
pub(crate) fn drop_written_amounts(value: &mut Value) {
	match value {
		Value::Array(items) => items.iter_mut().for_each(drop_written_amounts),
		Value::Object(fields) => {
			let written: Vec<String> = fields
				.keys()
				.filter_map(|key| Some(format!("{}Display", key.strip_suffix("Minor")?)))
				.collect();
			for key in written {
				fields.remove(&key);
			}
			fields.values_mut().for_each(drop_written_amounts);
		}
		_ => {}
	}
}

fn write_amounts_in(value: &mut Value, outer: &Currencies) {
	match value {
		Value::Array(items) => items.iter_mut().for_each(|item| write_amounts_in(item, outer)),
		Value::Object(fields) => {
			let named = |keys: &[&str]| {
				keys.iter()
					.find_map(|key| fields.get(*key)?.as_str())
					.map(str::to_owned)
			};
			let within = Currencies {
				own: named(&["currencyCode", "currency", "accountCurrencyCode"]).or_else(|| outer.own.clone()),
				base: named(&["baseCurrencyCode"]).or_else(|| outer.base.clone()),
			};
			let named_for: HashMap<String, String> = fields
				.iter()
				.filter_map(|(key, value)| {
					let name = key.strip_suffix("CurrencyCode").filter(|name| *name != "base")?;
					Some((name.to_owned(), value.as_str()?.to_owned()))
				})
				.collect();
			let mut written = Vec::new();
			for (key, value) in fields.iter_mut() {
				let Some(name) = key.strip_suffix("Minor") else {
					write_amounts_in(value, &within);
					continue;
				};
				// `originalAmountMinor` beside `originalCurrencyCode`.
				let stated = named_for.get(name.strip_suffix("Amount").unwrap_or(name));
				let code = if stated.is_some() {
					stated
				} else if name.strip_prefix("base").is_some_and(|rest| rest.starts_with(char::is_uppercase)) {
					// `baseAmountMinor`, but not `baselineCashMinor`.
					within.base.as_ref()
				} else if name.starts_with("converted") {
					// Converted into what the rows around it are in.
					outer.own.as_ref().or(outer.base.as_ref())
				} else {
					within.own.as_ref().or(within.base.as_ref())
				};
				let Some(code) = code else { continue };
				let amount = match value {
					Value::Array(amounts) => amounts
						.iter()
						.map(|minor| minor.as_i64().map(|minor| format_amount(minor, code)))
						.collect::<Option<Vec<_>>>()
						.map(|amounts| json!(amounts)),
					_ => value.as_i64().map(|minor| json!(format_amount(minor, code))),
				};
				if let Some(amount) = amount {
					written.push((format!("{name}Display"), amount));
				}
			}
			for (key, amount) in written {
				fields.entry(key).or_insert(amount);
			}
		}
		_ => {}
	}
}

fn invalid_view() -> ApiError {
	ApiError::validation("Invalid budget view specification.")
}

/// The envelope funding view for one month of the conversation's entity.
///
/// # Errors
///
/// `ValidationException` for a specification outside the schema.
pub async fn compose_budget_view(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	args: &Value,
) -> Result<Value, ApiError> {
	const ALLOWED: [&str; 6] = ["dataset", "fields", "month", "filter", "order", "document"];
	const FIELDS: [&str; 3] = ["assignedMinor", "availableMinor", "goalUnderfundedMinor"];
	let object = args.as_object().ok_or_else(invalid_view)?;
	if object.keys().any(|k| !ALLOWED.contains(&k.as_str())) || args["dataset"] != "envelope_funding" {
		return Err(invalid_view());
	}
	let fields: Vec<&str> = match args["fields"].as_array() {
		Some(items) if !items.is_empty() && items.len() <= 3 => {
			let mut out = Vec::new();
			for item in items {
				let Some(name) = item.as_str().filter(|n| FIELDS.contains(n)) else {
					return Err(invalid_view());
				};
				if out.contains(&name) {
					return Err(invalid_view());
				}
				out.push(name);
			}
			out
		}
		_ => return Err(invalid_view()),
	};
	let filter = args["filter"].as_str().filter(|f| ["all", "underfunded"].contains(f)).ok_or_else(invalid_view)?;
	let order = args["order"]
		.as_str()
		.filter(|o| ["name", "underfundedDescending"].contains(o))
		.ok_or_else(invalid_view)?;
	let document = match args.get("document") {
		None | Some(Value::Null) => None,
		Some(Value::String(d)) if d.chars().count() <= 4096 => Some(d.clone()),
		Some(_) => return Err(invalid_view()),
	};
	let (entity, _) = state.require_entity(user_id, entity_id, RoleLevel::Viewer).await?;
	let month = match args.get("month") {
		None | Some(Value::Null) => super::tools::current_month(&entity),
		Some(value) => super::tools::month_arg(value, "month")?,
	};
	let data = crate::api::budget::month_for(state, &entity, month).await?;
	let currency = data.currency_code.clone();
	let mut rows: Vec<_> = data
		.envelopes
		.into_iter()
		.filter(|row| filter != "underfunded" || row.underfunded_minor > 0)
		.collect();
	rows.sort_by(|a, b| {
		let amount = b.underfunded_minor.cmp(&a.underfunded_minor);
		if order == "underfundedDescending" && amount.is_ne() {
			return amount;
		}
		a.envelope.name.cmp(&b.envelope.name).then_with(|| a.envelope.id.cmp(&b.envelope.id))
	});
	let has = |f: &str| fields.contains(&f);
	let shown = &rows[..rows.len().min(MAX_ROWS)];
	let result_rows: Vec<Value> = shown
		.iter()
		.map(|row| {
			let mut out = json!({"id": row.envelope.id, "name": row.envelope.name});
			if has("assignedMinor") {
				out["assignedMinor"] = json!(row.allocated_minor.to_string());
				out["assignedDisplay"] = json!(format_amount(row.allocated_minor, &currency));
			}
			if has("availableMinor") {
				out["availableMinor"] = json!(row.available_minor.to_string());
				out["availableDisplay"] = json!(format_amount(row.available_minor, &currency));
			}
			if has("goalUnderfundedMinor") {
				out["goalUnderfundedMinor"] = json!(row.underfunded_minor.to_string());
				out["goalUnderfundedDisplay"] = json!(format_amount(row.underfunded_minor, &currency));
			}
			out
		})
		.collect();
	let fallback_rows: Vec<String> = shown
		.iter()
		.map(|row| {
			let mut parts = Vec::new();
			if has("assignedMinor") {
				parts.push(format!("assigned {}", format_amount(row.allocated_minor, &currency)));
			}
			if has("availableMinor") {
				parts.push(format!("available {}", format_amount(row.available_minor, &currency)));
			}
			if has("goalUnderfundedMinor") {
				parts.push(format!("goal underfunded {}", format_amount(row.underfunded_minor, &currency)));
			}
			format!("{}: {}.", row.envelope.name, parts.join("; "))
		})
		.collect();
	let truncated = rows.len() > MAX_ROWS;
	let text_fallback = if rows.is_empty() {
		format!("No envelopes match for {month} ({currency}).")
	} else {
		format!(
			"Envelope funding for {month} ({currency}):\n{}{}",
			fallback_rows.join("\n"),
			if truncated { "\nShowing the first 50 matches." } else { "" }
		)
	};
	Ok(json!({
		"view": {
			"version": 1,
			"dataset": "envelope_funding",
			"fields": fields,
			"period": {"month": month},
			"currencyCode": currency,
			"source": {"type": "budget_month", "entityId": entity_id.to_string()},
			"filter": filter,
			"order": order,
			"truncated": truncated,
			"textFallback": text_fallback,
			"document": document,
			"documentTrust": "model",
			"data": {"envelopes": result_rows},
		}
	}))
}

/// One clarifying question with answer buttons. Pressing one sends the
/// answer as the next message, never a change to the budget.
///
/// # Errors
///
/// `ValidationException` for a question outside the schema.
pub async fn ask_budget_question(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	args: &Value,
) -> Result<Value, ApiError> {
	const ALLOWED: [&str; 3] = ["question", "document", "textFallback"];
	let invalid = || ApiError::validation("Invalid clarifying question.");
	let object = args.as_object().ok_or_else(invalid)?;
	if object.keys().any(|k| !ALLOWED.contains(&k.as_str())) {
		return Err(invalid());
	}
	let question = args["question"]
		.as_str()
		.filter(|q| !q.trim().is_empty() && q.chars().count() <= 500)
		.ok_or_else(invalid)?;
	let document = args["document"]
		.as_str()
		.filter(|d| d.chars().count() <= 4096 && d.contains("action=\"ask\""))
		.ok_or_else(invalid)?;
	let fallback = args["textFallback"]
		.as_str()
		.filter(|f| !f.trim().is_empty() && f.chars().count() <= 2000)
		.ok_or_else(invalid)?;
	state.require_entity(user_id, entity_id, RoleLevel::Viewer).await?;
	Ok(json!({
		"view": {
			"version": 1,
			"dataset": "budget_question",
			"source": {"type": "budget_conversation", "entityId": entity_id.to_string()},
			"question": question.trim(),
			"textFallback": fallback.trim(),
			"document": document,
			"documentTrust": "model",
		}
	}))
}

/// What `view` says when it cannot be drawn, or stands alone.
#[must_use]
pub fn fallback(view: &Value) -> String {
	view["textFallback"].as_str().unwrap_or_default().trim().to_owned()
}

/// The `view` of a tool result, if it carries one.
#[must_use]
pub fn view_from(output: &str) -> Option<Value> {
	serde_json::from_str::<Value>(output).ok()?.get("view").cloned()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn written(mut answer: Value) -> Value {
		write_amounts(&mut answer);
		answer
	}

	#[test]
	fn each_amount_is_written_in_its_own_currency() {
		let answer = written(json!({
			"currencyCode": "GBP",
			"netWorthMinor": 4744,
			"currencies": [{"currencyCode": "JPY", "nativeMinor": 1000, "convertedMinor": 512}],
			"originalAmountMinor": 999,
			"originalCurrencyCode": "USD",
			"pathMinor": [100, -250],
			"baselineCashMinor": 700,
			"missingMinor": null,
		}));
		assert_eq!(answer["netWorthDisplay"], "47.44 GBP");
		assert_eq!(answer["currencies"][0]["nativeDisplay"], "1000 JPY");
		assert_eq!(answer["currencies"][0]["convertedDisplay"], "5.12 GBP");
		assert_eq!(answer["originalAmountDisplay"], "9.99 USD");
		assert_eq!(answer["pathDisplay"], json!(["1.00 GBP", "-2.50 GBP"]));
		assert_eq!(answer["baselineCashDisplay"], "7.00 GBP");
		assert!(answer.get("missingDisplay").is_none());
	}

	#[test]
	fn a_transaction_is_in_its_accounts_currency_and_its_base_amounts_in_the_budgets() {
		let answer = written(json!({
			"accountCurrencyCode": "USD",
			"baseCurrencyCode": "GBP",
			"transaction": {"amountMinor": -1000, "baseAmountMinor": -800},
		}));
		assert_eq!(answer["transaction"]["amountDisplay"], "-10.00 USD");
		assert_eq!(answer["transaction"]["baseAmountDisplay"], "-8.00 GBP");
	}

	#[test]
	fn an_amount_without_a_currency_is_left_alone_and_writing_can_be_undone() {
		let bare = json!({"amountMinor": 5});
		assert_eq!(written(bare.clone()), bare);
		let plan = json!({"currency": "GBP", "flows": [{"amountMinor": 5}], "nameDisplay": "kept"});
		let mut sent_back = written(plan.clone());
		assert_ne!(sent_back, plan);
		drop_written_amounts(&mut sent_back);
		assert_eq!(sent_back, plan);
	}
}
