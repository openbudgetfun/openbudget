//! The plain reads: budgets, accounts, the plan, payees, one transaction,
//! goals, schedules, suggestions and net worth.
//!
//! Each one calls the handler behind the app's own screen, so roles,
//! ordering and figures match the app, and answers in the shape the tool's
//! description promises.

use openbudget_money::format_minor_for_code;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::Call;
use super::base_currency;
use super::entity_arg;
use super::s_opt;
use super::say_account_currency;
use super::say_base_currency;
use crate::api::budget::household_call;
use crate::api::budget::list_entities;
use crate::api::budget::register_call;
use crate::api::budget::reports::net_worth;
use crate::api::codec::ApiError;
use crate::api::guide;
use crate::api::guide::tools::current_month;
use crate::api::guide::tools::month_arg;
use crate::api::state::RoleLevel;

pub(super) const TOOLS: [&str; 12] = [
	"list_entities",
	"list_accounts",
	"get_account",
	"list_categories",
	"list_envelopes",
	"list_payees",
	"list_unsorted",
	"get_transaction",
	"list_goals",
	"list_recurring",
	"list_proposals",
	"get_net_worth",
];

pub(super) async fn run(call: &Call<'_>, name: &str, args: &Value) -> Result<Value, ApiError> {
	match name {
		"list_entities" => entities(call).await,
		"list_accounts" => accounts(call, args).await,
		"get_account" => account(call, args).await,
		"list_categories" => categories(call, args).await,
		"list_envelopes" => envelopes(call, args).await,
		"list_payees" => payees(call, args).await,
		"list_unsorted" => unsorted(call, args).await,
		"get_transaction" => {
			let input = json!({ "transactionId": args["transactionId"] });
			let mut view = register_call(call.state, call.user, "transaction", "get", &input).await?;
			say_base_currency(call.state, &mut view).await?;
			Ok(view)
		}
		"list_goals" => {
			let goals = household(call, "envelopeGoal", "list", args).await?;
			Ok(json!({
				"summaryText": count(&goals, "envelope goal(s)"),
				"currencyCode": base_currency(call.state, entity_arg(args)?).await?,
				"goals": goals,
			}))
		}
		"list_recurring" => {
			let mut schedules = household(call, "recurringTransaction", "list", args).await?;
			if let Some(rows) = schedules.as_array_mut() {
				say_account_currency(call.state, rows).await?;
			}
			Ok(json!({ "summaryText": count(&schedules, "schedule(s)"), "recurring": schedules }))
		}
		"list_proposals" => proposals(call, args).await,
		"get_net_worth" => worth(call, args).await,
		other => Err(ApiError::validation(format!("Unknown tool: {other}"))),
	}
}

/// One household read for the budget in `args.entityId`.
async fn household(call: &Call<'_>, endpoint: &str, method: &str, args: &Value) -> Result<Value, ApiError> {
	let input = json!({ "entityId": entity_arg(args)?.to_string() });
	household_call(call.state, call.user, endpoint, method, &input).await
}

fn rows(value: &Value) -> impl Iterator<Item = &Value> {
	value.as_array().into_iter().flatten()
}

fn count(rows: &Value, what: &str) -> String {
	format!("{} {what}.", rows.as_array().map_or(0, Vec::len))
}

/// The named fields of `row`, without the ones that hold nothing.
fn pick(row: &Value, keys: &[&str]) -> Map<String, Value> {
	keys.iter()
		.filter_map(|key| {
			let value = row.get(*key).filter(|value| !value.is_null())?;
			Some(((*key).to_owned(), value.clone()))
		})
		.collect()
}

async fn entities(call: &Call<'_>) -> Result<Value, ApiError> {
	let rows: Vec<Value> = list_entities(call.state, call.user)
		.await?
		.into_iter()
		.map(|(entity, role)| {
			json!({
				"id": entity.id.to_string(),
				"name": entity.name,
				"kind": entity.kind,
				// The main country it pays tax in; null until someone has said.
				"countryCode": entity.tax_country(),
				"baseCurrencyCode": entity.base_currency_code,
				"isArchived": entity.archived_at.is_some(),
				"role": role,
			})
		})
		.collect();
	Ok(json!({ "summaryText": format!("{} budget(s).", rows.len()), "entities": rows }))
}

/// An account as the tools show it: money, how its balance is kept, and
/// whether it is on the plan. Bank links and sync details stay in the app.
fn account_view(account: &Value) -> Value {
	let mut view = pick(
		account,
		&["id", "name", "kind", "currencyCode", "balanceMinor", "balanceSource", "onBudget", "note"],
	);
	view.insert("closed".into(), json!(!account["closedAt"].is_null()));
	Value::Object(view)
}

async fn accounts(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let with_closed = args["includeClosed"] == true;
	let found = household(call, "account", "list", args).await?;
	let shown: Vec<Value> = rows(&found)
		.filter(|account| with_closed || account["closedAt"].is_null())
		.map(account_view)
		.collect();
	Ok(json!({ "summaryText": format!("{} account(s).", shown.len()), "accounts": shown }))
}

async fn account(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let input = json!({ "accountId": args["accountId"] });
	let account = household_call(call.state, call.user, "account", "get", &input).await?;
	let balances = household_call(call.state, call.user, "account", "getBalances", &input).await?;
	Ok(json!({
		"summaryText": format!(
			"{}: {}.",
			account["name"].as_str().unwrap_or_default(),
			money(&balances["balanceMinor"], &balances["currencyCode"]),
		),
		"account": account_view(&account),
		"balances": balances,
	}))
}

async fn categories(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let categories = household(call, "category", "list", args).await?;
	let envelopes = household(call, "envelope", "list", args).await?;
	let shown: Vec<Value> = rows(&categories)
		.map(|category| {
			let mut view = pick(category, &["id", "name", "isHidden"]);
			let inside: Vec<Value> = rows(&envelopes)
				.filter(|envelope| envelope["categoryId"] == category["id"])
				.map(|envelope| {
					Value::Object(pick(envelope, &["id", "name", "isHidden", "note", "taxCategoryCode"]))
				})
				.collect();
			view.insert("envelopes".into(), Value::Array(inside));
			Value::Object(view)
		})
		.collect();
	Ok(json!({
		"summaryText": format!(
			"{} categories with {} envelope(s).",
			shown.len(),
			envelopes.as_array().map_or(0, Vec::len),
		),
		"categories": shown,
	}))
}

async fn envelopes(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let id = entity_arg(args)?;
	let (entity, _) = call.state.require_entity(call.user, id, RoleLevel::Viewer).await?;
	let month = match args.get("month") {
		None | Some(Value::Null) => current_month(&entity),
		Some(month) => month_arg(month, "month")?,
	};
	let input = json!({ "entityId": id.to_string(), "month": month });
	let plan = household_call(call.state, call.user, "budget", "getMonth", &input).await?;
	let summary = &plan["summary"];
	let shown: Vec<Value> = rows(&plan["envelopes"])
		.map(|row| {
			let category = rows(&plan["categories"])
				.find(|category| category["id"] == row["envelope"]["categoryId"])
				.map(|category| &category["name"]);
			json!({
				"id": row["envelope"]["id"],
				"name": row["envelope"]["name"],
				"category": category,
				"goalUnderfundedMinor": row["goalUnderfundedMinor"],
				"carryoverMinor": row["carryoverMinor"],
				"assignedMinor": row["allocatedMinor"],
				"activityMinor": row["activityMinor"],
				"availableMinor": row["availableMinor"],
			})
		})
		.collect();
	Ok(json!({
		"summaryText": format!(
			"{} in {month}: {} Ready to Assign, {} envelope(s).",
			entity.name,
			money(&summary["readyToAssignMinor"], &plan["currencyCode"]),
			shown.len(),
		),
		"entityId": id.to_string(),
		"entityName": entity.name,
		"month": month,
		"currencyCode": plan["currencyCode"],
		"readyToAssignMinor": summary["readyToAssignMinor"],
		"incomeMinor": summary["incomeMinor"].as_i64().unwrap_or(0) - summary["startingMinor"].as_i64().unwrap_or(0),
		"startingBalancesMinor": summary["startingMinor"],
		"assignedMinor": summary["allocatedMinor"],
		"activityMinor": summary["activityMinor"],
		"overspentLastMonthMinor": summary["overspentLastMonthMinor"],
		"assignedInFutureMinor": summary["assignedInFutureMinor"],
		"envelopes": shown,
	}))
}

async fn payees(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let input = json!({ "entityId": entity_arg(args)?.to_string() });
	let found = register_call(call.state, call.user, "payee", "list", &input).await?;
	let shown: Vec<Value> = rows(&found)
		.map(|payee| Value::Object(pick(payee, &["id", "name"])))
		.collect();
	Ok(json!({ "summaryText": format!("{} payee(s).", shown.len()), "payees": shown }))
}

/// Payments with no envelope, by payee: the app's own list. A page is short
/// because each payee carries examples and a suggestion.
async fn unsorted(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	entity_arg(args)?;
	let mut input = pick(args, &["entityId", "cursor", "limit"]);
	input.entry("limit").or_insert(json!(20));
	let mut found = register_call(call.state, call.user, "sorting", "list", &Value::Object(input)).await?;
	found["summaryText"] = json!(format!(
		"{} payment(s) to {} payee(s) have no envelope.",
		found["entryCount"], found["groupCount"]
	));
	Ok(found)
}

async fn proposals(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let pending_only = args["pendingOnly"] != false;
	let shown: Vec<Value> = guide::proposals::list(call.state, call.user, entity_arg(args)?, pending_only)
		.await?
		.iter()
		.map(|proposal| {
			json!({
				"id": proposal.id.to_string(),
				"kind": proposal.kind,
				"summary": proposal.summary,
				"status": proposal.status,
				"createdAt": proposal.created_at.to_rfc3339(),
			})
		})
		.collect();
	Ok(json!({ "summaryText": format!("{} suggestion(s).", shown.len()), "proposals": shown }))
}

async fn worth(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let mut input = json!({});
	if args.get("entityId").is_some_and(|id| !id.is_null()) {
		input["entityIds"] = json!([entity_arg(args)?.to_string()]);
	}
	if let Some(code) = s_opt(args, "currencyCode") {
		input["currencyCode"] = json!(code);
	}
	let report = net_worth(call.state, call.user, &input).await?;
	let mut out = pick(
		&report,
		&[
			"currencyCode",
			"asOf",
			"netWorthMinor",
			"assetsMinor",
			"liabilitiesMinor",
			"isComplete",
			"missingCurrencyCodes",
			"hasStaleRates",
		],
	);
	let entities: Vec<Value> = rows(&report["entities"])
		.map(|row| Value::Object(pick(row, &["entityId", "name", "kind", "netWorthMinor", "isComplete"])))
		.collect();
	let currencies: Vec<Value> = rows(&report["currencies"])
		.map(|row| {
			Value::Object(pick(row, &["currencyCode", "nativeMinor", "convertedMinor", "fxRate", "isStale"]))
		})
		.collect();
	let gap = if report["isComplete"] == false {
		" Some currencies have no exchange rate and are left out."
	} else {
		""
	};
	out.insert(
		"summaryText".into(),
		json!(format!("Net worth: {}.{gap}", money(&report["netWorthMinor"], &report["currencyCode"]))),
	);
	out.insert("entities".into(), Value::Array(entities));
	out.insert("currencies".into(), Value::Array(currencies));
	Ok(Value::Object(out))
}

fn money(minor: &Value, code: &Value) -> String {
	format_minor_for_code(minor.as_i64().unwrap_or(0), code.as_str().unwrap_or_default())
}
