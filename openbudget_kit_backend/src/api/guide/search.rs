//! The guide's `search_transactions`: the earlier server's inputs and
//! result, read through the register's own page query so the guide filters
//! in SQL exactly as `transaction/list` does and checks the same role.

use chrono::DateTime;
use chrono::Days;
use chrono::NaiveDate;
use chrono::NaiveTime;
use chrono::Utc;
use serde_json::Value;
use serde_json::json;

use super::tools::ToolContext;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

/// The earlier server's default and largest page.
const DEFAULT_LIMIT: i64 = 25;
const MAX_LIMIT: i64 = 50;

/// One bound of the date filter as the register's inclusive calendar days.
/// A plain date is a whole civil day. A date with a time keeps the earlier
/// server's comparison against the stored midnight: `from` includes a day
/// whose midnight is at or after it, `to` a day whose midnight is before it.
fn bound(args: &Value, key: &str, upper: bool) -> Result<Option<NaiveDate>, ApiError> {
	let invalid = || ApiError::validation(format!("Argument \"{key}\" must be an ISO 8601 date."));
	let raw = match args.get(key) {
		None | Some(Value::Null) => return Ok(None),
		Some(Value::String(s)) if s.trim().is_empty() => return Ok(None),
		Some(Value::String(s)) => s.trim(),
		Some(_) => return Err(invalid()),
	};
	if raw.len() == 10 {
		return NaiveDate::parse_from_str(raw, "%Y-%m-%d").map(Some).map_err(|_| invalid());
	}
	let at = DateTime::parse_from_rfc3339(raw).map_err(|_| invalid())?.with_timezone(&Utc);
	let day = at.date_naive();
	let midnight = at.time() == NaiveTime::MIN;
	Ok(Some(match (upper, midnight) {
		(true, true) => day.checked_sub_days(Days::new(1)).ok_or_else(invalid)?,
		(false, false) => day.checked_add_days(Days::new(1)).ok_or_else(invalid)?,
		_ => day,
	}))
}

/// Searches the conversation's budget, or `entityId` when given, by text and
/// date range, newest first.
///
/// # Errors
///
/// `ValidationException` for a bad argument, and whatever the register
/// answers for a budget the caller cannot read.
pub async fn search_transactions(state: &BackendState, context: ToolContext, args: &Value) -> Result<Value, ApiError> {
	let entity_id = match args.get("entityId") {
		None | Some(Value::Null) => context
			.entity_id
			.ok_or_else(|| ApiError::validation("Argument \"entityId\" is required."))?,
		Some(Value::String(raw)) => crate::api::state::parse_id(raw.trim(), "entityId")
			.map_err(|_| ApiError::validation("Argument \"entityId\" must be a UUID."))?,
		Some(_) => return Err(ApiError::validation("Argument \"entityId\" must be a UUID.")),
	};
	let limit = match args.get("limit") {
		None | Some(Value::Null) => DEFAULT_LIMIT,
		Some(value) => value.as_i64().ok_or_else(|| ApiError::validation("Argument \"limit\" must be an integer."))?,
	};
	if !(1..=MAX_LIMIT).contains(&limit) {
		return Err(ApiError::validation(format!("limit must be between 1 and {MAX_LIMIT}.")));
	}
	let search = match args.get("query") {
		None | Some(Value::Null) => None,
		Some(Value::String(s)) => Some(s.trim().to_owned()).filter(|s| !s.is_empty()),
		Some(_) => return Err(ApiError::validation("Argument \"query\" must be a string.")),
	};
	let from = bound(args, "fromDate", false)?;
	let to = bound(args, "toDate", true)?;
	let (entity, _) = state.require_entity(context.user_id, entity_id, RoleLevel::Viewer).await?;
	if from.zip(to).is_some_and(|(from, to)| from > to) {
		return Ok(json!({"count": 0, "baseCurrencyCode": entity.base_currency_code, "transactions": []}));
	}
	let query = json!({
		"entityId": entity_id.to_string(),
		"search": search,
		"fromDate": from.map(|d| d.to_string()),
		"toDate": to.map(|d| d.to_string()),
		"limit": limit,
	});
	let page = crate::api::budget::list_transactions(state, context.user_id, &query).await?;
	let items = page["items"].as_array().cloned().unwrap_or_default();
	let transactions: Vec<Value> = items
		.iter()
		.map(|item| {
			let t = &item["transaction"];
			let lines: Vec<Value> = item["lines"]
				.as_array()
				.map(Vec::as_slice)
				.unwrap_or_default()
				.iter()
				.map(|l| {
					json!({
						"id": l["id"],
						"amountMinor": l["amountMinor"],
						"envelopeId": l["envelopeId"],
						"taxCategoryCode": l["taxCategoryCode"],
						"businessUsePercent": l["businessUsePercent"],
					})
				})
				.collect();
			json!({
				"id": t["id"],
				"description": t["description"],
				"amountMinor": t["amountMinor"],
				"currencyCode": item["accountCurrencyCode"],
				"baseAmountMinor": t["baseAmountMinor"],
				"date": t["date"],
				"status": t["status"],
				"memo": t["memo"],
				"lines": lines,
			})
		})
		.collect();
	Ok(json!({
		"count": transactions.len(),
		"baseCurrencyCode": entity.base_currency_code,
		"transactions": transactions,
	}))
}
