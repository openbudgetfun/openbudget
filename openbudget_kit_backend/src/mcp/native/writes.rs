//! The MCP tools that change a budget. Each one turns its arguments into the
//! input of the route the app calls for the same change and runs that
//! route's own handler in process: the register (`transaction/*`), the
//! household (`account/*`, `category/*`, `envelope/*`, `envelopeGoal/*`,
//! `budget/*`, `recurringTransaction/*`) or the guide's proposals. The
//! route's validation, book lock, role recheck under the lock, archived-book
//! and period-lock checks, exchange-rate pricing, cached balances, audit
//! entries and defaults are therefore the app's own, and nothing is written
//! here.
//!
//! Two checks are added for a caller that is a model. A delete takes two
//! calls ([`super::confirm`]), and a tax category code must be one the budget
//! has ([`crate::api::guide::tax::require_category`]).
//!
//! The argument mapping follows the tool catalog, as the earlier server's
//! control tools did. A few argument names the first native tools read are
//! still accepted beside the catalog's (`entityId` as a scope check,
//! `note` for a transfer memo, `balanceMinor` for a valuation, a single
//! `transactionId` for a status change, `envelopeId` with `allocatedMinor`
//! for one assignment, `targetMinor` for a goal, `envelopeId` to find the
//! goal to delete).

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Account;
use openbudget_db::Category;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::Id;
use openbudget_db::TransactionLine;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::base_currency;
use super::confirm::Confirmation;
use super::s_opt;
use super::say_account_currency;
use super::say_base_currency;
use crate::api::budget::Removal;
use crate::api::budget::household_call;
use crate::api::budget::file_by_app;
use crate::api::budget::household_remove;
use crate::api::budget::register_call;
use crate::api::budget::remove_transaction;
use crate::api::codec::ApiError;
use crate::api::guide::tax::require_category;
use crate::api::state::BackendState;
use crate::api::state::account_in;
use crate::api::state::envelope_in;
use crate::api::state::parse_id;
use crate::api::state::transaction_line_with_header;

/// The tools this module answers, all at the write level.
pub(super) const TOOLS: [&str; 23] = [
	"create_transaction",
	"update_transaction",
	"set_transaction_status",
	"delete_transaction",
	"file_payments",
	"create_transfer",
	"create_account",
	"update_account",
	"close_account",
	"reopen_account",
	"set_account_valuation",
	"create_category",
	"create_envelope",
	"update_envelope",
	"delete_envelope",
	"assign_money",
	"move_money",
	"set_envelope_goal",
	"delete_envelope_goal",
	"create_recurring",
	"delete_recurring",
	"set_envelope_tax_category",
	"set_transaction_tax_category",
];

/// Copies the named keys that are present (and not `null`) from `args`.
fn pick(args: &Value, keys: &[&str]) -> Map<String, Value> {
	keys.iter()
		.filter_map(|key| {
			args.get(*key)
				.filter(|value| !value.is_null())
				.map(|value| ((*key).to_owned(), value.clone()))
		})
		.collect()
}

/// The optional `entityId` the first native tools required: when a caller
/// still sends it, the account must belong to that budget, or the account
/// answers as missing, as the scoped lookups do.
async fn account_scope(state: &BackendState, args: &Value, key: &str) -> Result<(), ApiError> {
	let Some(raw) = s_opt(args, "entityId") else {
		return Ok(());
	};
	let entity = parse_id::<Entity>(raw, "entityId")?;
	let account = parse_id::<Account>(s_opt(args, key).unwrap_or_default(), key)?;
	account_in(&state.db, entity, account).await?;
	Ok(())
}

/// The same scope check for an envelope.
async fn envelope_scope(state: &BackendState, args: &Value, key: &str) -> Result<(), ApiError> {
	let Some(raw) = s_opt(args, "entityId") else {
		return Ok(());
	};
	let entity = parse_id::<Entity>(raw, "entityId")?;
	let envelope = parse_id::<Envelope>(s_opt(args, key).unwrap_or_default(), key)?;
	envelope_in(&state.db, entity, envelope).await?;
	Ok(())
}

/// A transaction's lines as the tool states them: `lines` when given,
/// otherwise one line of the whole `amount` to `envelopeId`, otherwise none
/// (the register then writes one unassigned line).
fn lines(args: &Value, amount: &Value) -> Value {
	if let Some(lines) = args.get("lines").and_then(Value::as_array).filter(|l| !l.is_empty()) {
		return Value::Array(lines.clone());
	}
	match args.get("envelopeId").filter(|v| !v.is_null()) {
		Some(envelope) => json!([{ "amountMinor": amount, "envelopeId": envelope }]),
		None => json!([]),
	}
}

/// `transaction/update`'s input: the stored transaction with the named
/// fields replaced, as the earlier server's tool merged them. A new amount
/// on a one-line transaction moves that line with it; `lines` or
/// `envelopeId` replace the split.
fn merged_input(current: &Value, args: &Value) -> Value {
	let t = &current["transaction"];
	let amount = args.get("amountMinor").filter(|v| !v.is_null()).unwrap_or(&t["amountMinor"]).clone();
	let stored: Vec<Value> = current["lines"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|line| {
			Value::Object(pick(
				line,
				&[
					"amountMinor",
					"envelopeId",
					"ledgerAccountId",
					"taxCategoryCode",
					"businessUsePercent",
					"salesTaxMinor",
					"memo",
				],
			))
		})
		.collect();
	let split = if args.get("lines").is_some_and(Value::is_array) || args.get("envelopeId").is_some() {
		lines(args, &amount)
	} else if amount != t["amountMinor"] && stored.len() == 1 {
		let mut line = stored[0].clone();
		line["amountMinor"] = amount.clone();
		json!([line])
	} else {
		Value::Array(stored)
	};
	let replaced = |key: &str| args.get(key).filter(|v| !v.is_null()).unwrap_or(&t[key]).clone();
	let mut input = json!({
		"accountId": t["accountId"],
		"date": replaced("date"),
		"amountMinor": amount,
		"description": replaced("description"),
		"status": replaced("status"),
		"lines": split,
	});
	if let Some(rate) = args.get("fxRate").filter(|v| !v.is_null()) {
		input["fxRate"] = rate.clone();
	}
	match s_opt(args, "payeeName") {
		Some(name) => input["payeeName"] = json!(name),
		None => input["payeeId"] = replaced("payeeId"),
	}
	input["memo"] = if args.get("memo").is_some() { args["memo"].clone() } else { t["memo"].clone() };
	input["flag"] = if args.get("flag").is_some() { args["flag"].clone() } else { t["flag"].clone() };
	input
}

/// The plan month as the earlier server's tool returned it.
fn month_summary(month: &Value) -> Value {
	let envelopes: Vec<Value> = month["envelopes"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|row| {
			json!({
				"id": row["envelope"]["id"],
				"name": row["envelope"]["name"],
				"assignedMinor": row["allocatedMinor"],
				"availableMinor": row["availableMinor"],
			})
		})
		.collect();
	json!({
		"month": month["month"],
		"currencyCode": month["currencyCode"],
		"readyToAssignMinor": month["summary"]["readyToAssignMinor"],
		"assignedMinor": month["summary"]["allocatedMinor"],
		"envelopes": envelopes,
	})
}

/// The answer of a delete tool: what went, or what would go and the code for
/// doing it.
fn removed(ask: &Confirmation<'_>, removal: &Removal, summary: &str) -> Value {
	if removal.done {
		return json!({ "ok": true, "deleted": true, "summaryText": summary });
	}
	let mut out = ask.ask(removal);
	out["deleted"] = json!(false);
	out
}

/// Checks the tax category codes in `args.lines` that the transaction does
/// not have already, before the register writes them.
async fn check_line_codes(
	state: &BackendState,
	user: Id<AuthAccount>,
	entity: Id<Entity>,
	args: &Value,
	stored: &Value,
) -> Result<(), ApiError> {
	let had: Vec<&str> = stored
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|line| s_opt(line, "taxCategoryCode"))
		.collect();
	let mut codes: Vec<&str> = args["lines"]
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|line| s_opt(line, "taxCategoryCode"))
		.filter(|code| !had.contains(code))
		.collect();
	codes.sort_unstable();
	codes.dedup();
	for code in codes {
		require_category(state, user, entity, code).await?;
	}
	Ok(())
}

/// Checks a tax category code for the envelope `args.envelopeId`. A missing
/// envelope is left for the write itself to answer.
async fn check_envelope_code(state: &BackendState, user: Id<AuthAccount>, args: &Value, code: &str) -> Result<(), ApiError> {
	let id = parse_id::<Envelope>(s_opt(args, "envelopeId").unwrap_or_default(), "envelopeId")?;
	match Envelope::query().filter(|e| e.id.eq(id)).first(&state.db).await? {
		Some(envelope) => require_category(state, user, envelope.entity_id, code).await,
		None => Ok(()),
	}
}

fn with_summary(mut out: Value, summary: impl Into<String>) -> Value {
	if let Value::Object(map) = &mut out {
		map.insert("summaryText".into(), json!(summary.into()));
	}
	out
}

/// Runs one write tool for `user`. The caller has already checked that the
/// connection may write.
pub(super) async fn run(state: &BackendState, user: Id<AuthAccount>, name: &str, args: &Value) -> Result<Value, ApiError> {
	let register = |method: &'static str, input: Value| async move {
		Box::pin(register_call(state, user, "transaction", method, &input)).await
	};
	let household = |endpoint: &'static str, method: &'static str, input: Value| async move {
		Box::pin(household_call(state, user, endpoint, method, &input)).await
	};
	match name {
		"create_transaction" => {
			account_scope(state, args, "accountId").await?;
			let mut input = pick(
				args,
				&[
					"accountId",
					"date",
					"amountMinor",
					"payeeId",
					"payeeName",
					"description",
					"memo",
					"status",
					"flag",
					"fxRate",
				],
			);
			let amount = args.get("amountMinor").cloned().unwrap_or(Value::Null);
			input.insert("lines".into(), lines(args, &amount));
			let account = parse_id::<Account>(s_opt(args, "accountId").unwrap_or_default(), "accountId")?;
			if let Some(account) = Account::query().filter(|a| a.id.eq(account)).first(&state.db).await? {
				check_line_codes(state, user, account.entity_id, args, &Value::Null).await?;
			}
			let mut view = register("create", json!({ "input": input })).await?;
			say_base_currency(state, &mut view).await?;
			Ok(json!({
				"id": view["transaction"]["id"],
				"created": view,
				"summaryText": "Created transaction.",
			}))
		}

		"update_transaction" => {
			let id = args.get("transactionId").cloned().unwrap_or(Value::Null);
			let current = register("get", json!({ "transactionId": id })).await?;
			let entity = current["transaction"]["entityId"].as_str().unwrap_or_default();
			check_line_codes(state, user, parse_id(entity, "entityId")?, args, &current["lines"]).await?;
			let input = merged_input(&current, args);
			let mut view = register("update", json!({ "transactionId": id, "input": input })).await?;
			say_base_currency(state, &mut view).await?;
			Ok(json!({
				"id": view["transaction"]["id"],
				"updated": view,
				"summaryText": "Updated transaction.",
			}))
		}

		"set_transaction_status" => {
			let ids = match args.get("transactionIds") {
				Some(ids) if !ids.is_null() => ids.clone(),
				_ => match args.get("transactionId").filter(|id| !id.is_null()) {
					Some(id) => json!([id]),
					None => return Err(ApiError::validation("transactionIds must list 1 to 200 ids.")),
				},
			};
			if ids.as_array().is_some_and(Vec::is_empty) {
				return Err(ApiError::validation("transactionIds must list 1 to 200 ids."));
			}
			let status = args.get("status").cloned().unwrap_or(Value::Null);
			let count = register("setStatus", json!({ "transactionIds": ids, "status": status })).await?;
			Ok(json!({
				"updated": count,
				"summaryText": format!("Updated {} transaction(s).", count.as_i64().unwrap_or(0)),
			}))
		}

		"delete_transaction" => {
			let id = args.get("transactionId").cloned().unwrap_or(Value::Null);
			let ask = Confirmation::read(state, user, name, args);
			let removal = remove_transaction(state, user, &json!({ "transactionId": id }), ask.expected()).await?;
			Ok(removed(&ask, &removal, "Deleted transaction."))
		}

		"file_payments" => {
			let input = pick(
				args,
				&["entityId", "payeeId", "description", "envelopeId", "transactionIds", "asOf", "remember"],
			);
			let filed = Box::pin(file_by_app(state, user, &Value::Object(input))).await?;
			let summary = format!("Filed {} payment(s).", filed["filedCount"]);
			Ok(with_summary(filed, summary))
		}

		"create_transfer" => {
			account_scope(state, args, "fromAccountId").await?;
			account_scope(state, args, "toAccountId").await?;
			let mut input = pick(
				args,
				&["fromAccountId", "toAccountId", "date", "toAmountMinor", "useMarketRate", "envelopeId", "memo"],
			);
			input.insert("fromAmountMinor".into(), args.get("amountMinor").cloned().unwrap_or(Value::Null));
			if !input.contains_key("memo")
				&& let Some(note) = args.get("note").filter(|v| !v.is_null())
			{
				input.insert("memo".into(), note.clone());
			}
			let mut legs = register("createTransfer", json!({ "input": input })).await?;
			for leg in legs.as_array_mut().into_iter().flatten() {
				say_base_currency(state, leg).await?;
			}
			Ok(json!({
				"id": legs[0]["transferPeer"]["transferId"],
				"created": legs,
				"summaryText": "Created transfer.",
			}))
		}

		// The household's own create: its validation, lock, role check,
		// opening balance and defaults, so a tool call makes the same account
		// the app would.
		"create_account" => {
			let account = crate::api::budget::create_household_account(state, user, args).await?;
			let summary = format!("Created account '{}'.", account["name"].as_str().unwrap_or_default());
			Ok(json!({ "id": account["id"], "created": account, "summaryText": summary }))
		}

		"update_account" => {
			let input = pick(args, &["accountId", "name", "kind", "onBudget", "note"]);
			let account = household("account", "update", Value::Object(input)).await?;
			Ok(json!({ "id": account["id"], "updated": account, "summaryText": "Updated account." }))
		}

		"close_account" | "reopen_account" => {
			let (method, key, summary) = if name == "close_account" {
				("close", "closed", "Closed account.")
			} else {
				("reopen", "reopened", "Reopened account.")
			};
			let account = household("account", method, Value::Object(pick(args, &["accountId"]))).await?;
			Ok(json!({ "id": account["id"], key: account, "summaryText": summary }))
		}

		"set_account_valuation" => {
			let mut input = pick(args, &["accountId", "valueMinor", "note"]);
			input.insert("valuationDate".into(), args.get("date").cloned().unwrap_or(Value::Null));
			if !input.contains_key("valueMinor")
				&& let Some(value) = args.get("balanceMinor").filter(|v| !v.is_null())
			{
				input.insert("valueMinor".into(), value.clone());
			}
			let mut valuation = household("account", "setValuation", Value::Object(input)).await?;
			say_account_currency(state, std::slice::from_mut(&mut valuation)).await?;
			Ok(json!({ "id": valuation["id"], "valuation": valuation, "summaryText": "Recorded account valuation." }))
		}

		"create_category" => {
			let category = household("category", "create", Value::Object(pick(args, &["entityId", "name"]))).await?;
			let summary = format!("Created category '{}'.", category["name"].as_str().unwrap_or_default());
			Ok(json!({ "id": category["id"], "created": category, "summaryText": summary }))
		}

		"create_envelope" => {
			let input = pick(args, &["entityId", "categoryId", "name", "note", "taxCategoryCode"]);
			if let Some(code) = s_opt(args, "taxCategoryCode") {
				let category = parse_id::<Category>(s_opt(args, "categoryId").unwrap_or_default(), "categoryId")?;
				if let Some(category) = Category::query().filter(|c| c.id.eq(category)).first(&state.db).await? {
					require_category(state, user, category.entity_id, code).await?;
				}
			}
			let envelope = household("envelope", "create", Value::Object(input)).await?;
			let summary = format!("Created envelope '{}'.", envelope["name"].as_str().unwrap_or_default());
			Ok(json!({ "id": envelope["id"], "created": envelope, "summaryText": summary }))
		}

		"update_envelope" => {
			let input = pick(args, &["envelopeId", "name", "categoryId", "note", "isHidden"]);
			let code = s_opt(args, "code").or_else(|| s_opt(args, "taxCategoryCode"));
			if let Some(code) = code {
				check_envelope_code(state, user, args, code).await?;
			}
			let mut envelope = household("envelope", "update", Value::Object(input)).await?;
			// A tax code is never written here with editor rights: it goes
			// through the tax writer, which needs the books permission.
			if let Some(code) = code {
				Box::pin(crate::api::tax::call(
					state,
					user,
					"setEnvelopeTaxCategory",
					&json!({ "envelopeId": envelope["id"], "code": code }),
				))
				.await
				?;
				envelope["taxCategoryCode"] = json!(code);
			}
			Ok(json!({ "id": envelope["id"], "updated": envelope, "summaryText": "Updated envelope." }))
		}

		"delete_envelope" => {
			let input = pick(args, &["envelopeId", "reassignToEnvelopeId"]);
			let ask = Confirmation::read(state, user, name, args);
			let removal = household_remove(state, user, "envelope", &Value::Object(input), ask.expected()).await?;
			Ok(removed(&ask, &removal, "Deleted envelope."))
		}

		"assign_money" => {
			let allocations: Vec<Value> = match args.get("allocations").filter(|v| !v.is_null()) {
				Some(Value::Array(rows)) => rows
					.iter()
					.map(|row| {
						let mut item = pick(row, &["envelopeId"]);
						item.insert("allocatedMinor".into(), row.get("assignedMinor").cloned().unwrap_or(Value::Null));
						Value::Object(item)
					})
					.collect(),
				Some(_) => return Err(ApiError::validation("allocations must list at least one envelope.")),
				None => match args.get("envelopeId").filter(|v| !v.is_null()) {
					Some(envelope) => vec![json!({
						"envelopeId": envelope,
						"allocatedMinor": args.get("allocatedMinor").cloned().unwrap_or(Value::Null),
					})],
					None => Vec::new(),
				},
			};
			if allocations.is_empty() {
				return Err(ApiError::validation("allocations must list at least one envelope."));
			}
			let mut input = pick(args, &["entityId", "month"]);
			input.insert("allocations".into(), Value::Array(allocations));
			let month = household("budget", "setAllocations", Value::Object(input)).await?;
			Ok(with_summary(month_summary(&month), "Updated envelope allocations."))
		}

		"move_money" => {
			let input = pick(args, &["entityId", "month", "fromEnvelopeId", "toEnvelopeId", "amountMinor"]);
			let month = household("budget", "moveMoney", Value::Object(input)).await?;
			Ok(with_summary(month_summary(&month), "Moved money between envelopes."))
		}

		"set_envelope_goal" => {
			envelope_scope(state, args, "envelopeId").await?;
			let mut input = pick(args, &["envelopeId", "kind", "amountMinor", "targetDate"]);
			if !input.contains_key("amountMinor")
				&& let Some(target) = args.get("targetMinor").filter(|v| !v.is_null())
			{
				input.insert("amountMinor".into(), target.clone());
			}
			let goal = household("envelopeGoal", "upsert", Value::Object(input)).await?;
			let entity = parse_id(goal["entityId"].as_str().unwrap_or_default(), "entityId")?;
			Ok(json!({
				"ok": true,
				"id": goal["id"],
				"currencyCode": base_currency(state, entity).await?,
				"goal": goal,
				"summaryText": "Saved envelope goal.",
			}))
		}

		"delete_envelope_goal" => {
			let goal = match s_opt(args, "goalId") {
				Some(goal) => goal.to_owned(),
				None => {
					// The first native tool named the goal by its envelope.
					let envelope = parse_id::<Envelope>(s_opt(args, "envelopeId").unwrap_or_default(), "goalId")?;
					EnvelopeGoal::query()
						.filter(|g| g.envelope_id.eq(envelope))
						.first(&state.db)
						.await?
						.ok_or_else(|| ApiError::not_found("Goal not found"))?
						.id
						.to_string()
				}
			};
			let ask = Confirmation::read(state, user, name, args);
			let removal =
				household_remove(state, user, "envelopeGoal", &json!({ "goalId": goal }), ask.expected()).await?;
			Ok(removed(&ask, &removal, "Removed envelope goal."))
		}

		"create_recurring" => {
			account_scope(state, args, "accountId").await?;
			let input = pick(
				args,
				&[
					"accountId",
					"description",
					"amountMinor",
					"frequency",
					"nextDate",
					"endDate",
					"envelopeId",
					"payeeId",
					"memo",
				],
			);
			let mut schedule = household("recurringTransaction", "create", Value::Object(input)).await?;
			say_account_currency(state, std::slice::from_mut(&mut schedule)).await?;
			Ok(json!({ "id": schedule["id"], "created": schedule, "summaryText": "Created recurring schedule." }))
		}

		"delete_recurring" => {
			let input = pick(args, &["recurringId", "recurringTransactionId"]);
			let ask = Confirmation::read(state, user, name, args);
			let removal =
				household_remove(state, user, "recurringTransaction", &Value::Object(input), ask.expected()).await?;
			Ok(removed(&ask, &removal, "Deleted recurring schedule."))
		}

		// A default tax category is a tax record: the tax writer checks the
		// books permission, the profile and the code.
		"set_envelope_tax_category" => {
			let envelope = args.get("envelopeId").cloned().unwrap_or(Value::Null);
			let code = args.get("code").cloned().unwrap_or(Value::Null);
			if let Some(code) = s_opt(args, "code") {
				check_envelope_code(state, user, args, code).await?;
			}
			let summary = if code.is_null() {
				"Cleared the envelope's tax category."
			} else {
				"Set the envelope's tax category."
			};
			let input = json!({ "envelopeId": envelope, "code": code });
			Box::pin(crate::api::tax::call(state, user, "setEnvelopeTaxCategory", &input)).await?;
			Ok(json!({ "id": envelope, "taxCategoryCode": code, "summaryText": summary }))
		}

		// Coding goes through the tax writer: it scopes the line to a budget
		// the caller keeps the books for, checks the code against the
		// profile, takes the register's locks and writes the audit.
		"set_transaction_tax_category" => {
			let mut input = json!({
				"transactionLineId": args.get("transactionLineId").cloned().unwrap_or(Value::Null),
				"businessUsePercent": args.get("businessUsePercent").cloned().unwrap_or(Value::Null),
			});
			let summary = match s_opt(args, "code") {
				Some(code) => {
					let line = s_opt(args, "transactionLineId").unwrap_or_default();
					let line = parse_id::<TransactionLine>(line, "transactionLineId")?;
					// A missing line is left for the write itself to answer.
					if let Ok((_, header)) = transaction_line_with_header(&state.db, line).await {
						require_category(state, user, header.entity_id, code).await?;
					}
					input["taxCategoryCode"] = json!(code);
					"Set the line's tax category."
				}
				None => {
					input["clearTaxCategoryCode"] = json!(true);
					"Cleared the line's tax category."
				}
			};
			Box::pin(crate::api::tax::call(state, user, "setLineTax", &input)).await?;
			Ok(json!({ "ok": true, "summaryText": summary }))
		}

		other => Err(ApiError::validation(format!("Unknown tool: {other}"))),
	}
}
