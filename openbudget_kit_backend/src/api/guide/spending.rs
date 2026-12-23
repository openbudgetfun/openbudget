//! The guide's `get_spending_summary` tool: income and spending over the
//! last months, per envelope and per category, in the budget's base
//! currency.
//!
//! The native MCP tool of the same name answers only with total inflow and
//! outflow; the guide keeps the earlier server's fuller answer, built from
//! the spending report's own rows so the two never disagree.

use std::collections::BTreeMap;

use chrono::Datelike;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;

use super::guidance;
use super::jurisdiction;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

/// The most envelopes listed by name; the rest are summed as "Other".
pub const MAX_ENVELOPES: usize = 20;

/// The default and longest window, in months.
pub const MAX_MONTHS: i64 = 12;

#[derive(Default, Clone)]
struct Totals {
	id: Option<String>,
	name: String,
	inflow: i64,
	outflow: i64,
}

/// The last `months` plan months up to the entity's current one, oldest
/// first.
#[must_use]
pub fn last_months(entity: &Entity, months: u32) -> Vec<i32> {
	let today = jurisdiction::entity_today(&entity.time_zone, Utc::now());
	let (mut year, mut month) = (today.year(), today.month());
	let mut keys = Vec::new();
	for _ in 0..months {
		keys.push(year * 100 + i32::try_from(month).unwrap_or(1));
		month -= 1;
		if month == 0 {
			month = 12;
			year -= 1;
		}
	}
	keys.reverse();
	keys
}

fn add(a: i64, b: i64) -> Result<i64, ApiError> {
	a.checked_add(b)
		.filter(|n| n.unsigned_abs() <= openbudget_money::MAX_SAFE_MINOR.unsigned_abs())
		.ok_or_else(|| ApiError::validation("Spending exceeds the safe minor-unit range"))
}

fn int(row: &Value, key: &str) -> Result<i64, ApiError> {
	row[key].as_i64().ok_or_else(|| ApiError::internal("Invalid spending report row"))
}

/// Adds one report row to its group's totals.
fn add_row(groups: &mut BTreeMap<String, Totals>, id: Option<String>, row: &Value, inflow: i64, outflow: i64) -> Result<(), ApiError> {
	let total = groups.entry(id.clone().unwrap_or_default()).or_insert_with(|| Totals {
		name: row["name"].as_str().unwrap_or_default().to_owned(),
		id,
		..Totals::default()
	});
	total.inflow = add(total.inflow, inflow)?;
	total.outflow = add(total.outflow, outflow)?;
	Ok(())
}

/// Builds the summary for the entity the caller may read.
///
/// # Errors
///
/// `ValidationException` for months outside 1 to 12 and the access errors
/// of the budget.
pub async fn summary(state: &BackendState, user: Id<AuthAccount>, entity_id: Id<Entity>, args: &Value) -> Result<Value, ApiError> {
	let (entity, _) = state.require_entity(user, entity_id, RoleLevel::Viewer).await?;
	let months = match args.get("months") {
		None | Some(Value::Null) => MAX_MONTHS,
		Some(value) => value
			.as_i64()
			.ok_or_else(|| ApiError::validation("Argument \"months\" must be an integer."))?,
	};
	if !(1..=MAX_MONTHS).contains(&months) {
		return Err(ApiError::validation("months must be between 1 and 12."));
	}
	let keys = last_months(&entity, u32::try_from(months).unwrap_or(12));
	let (from, to) = (keys[0], keys[keys.len() - 1]);
	// An average counts the months since the budget began. The ones before
	// it are not months in which nothing was spent.
	let began = crate::api::budget::reports::widgets::first_month(state, entity.id).await?.unwrap_or(to);
	let counted = keys.iter().filter(|month| **month >= began).count().max(1);
	let averaged = i64::try_from(counted).unwrap_or(1);
	// The spending report counts the lines: on-budget accounts, base
	// currency, transfers between two on-budget accounts of this budget left
	// out, and a header without lines as one line without an envelope.
	let report = |grouping: &str, by_month: bool| {
		json!({
			"entityId": entity.id.to_string(),
			"fromMonth": from,
			"toMonth": to,
			"grouping": grouping,
			"byMonth": by_month,
		})
	};
	let by_envelope_month = crate::api::budget::reports::spending(state, user, &report("envelope", true)).await?;
	let by_category_rows = crate::api::budget::reports::spending(state, user, &report("category", false)).await?;

	let mut income_by_month: BTreeMap<i32, i64> = keys.iter().map(|k| (*k, 0)).collect();
	let mut outflow_by_month: BTreeMap<i32, i64> = keys.iter().map(|k| (*k, 0)).collect();
	let mut by_envelope: BTreeMap<String, Totals> = BTreeMap::new();
	let mut by_category: BTreeMap<String, Totals> = BTreeMap::new();
	let rows = |value: &Value| value.as_array().cloned().unwrap_or_default();
	for row in rows(&by_envelope_month) {
		let (inflow, outflow) = (int(&row, "inflowMinor")?, int(&row, "outflowMinor")?);
		let month = row["month"].as_i64().and_then(|m| i32::try_from(m).ok()).unwrap_or(0);
		let id = row["groupId"].as_str().map(str::to_owned);
		if let Some(total) = outflow_by_month.get_mut(&month) {
			*total = add(*total, outflow)?;
		}
		// Money in without an envelope is income; money in on an envelope is
		// a refund of spending.
		if id.is_none()
			&& let Some(total) = income_by_month.get_mut(&month)
		{
			*total = add(*total, inflow)?;
		}
		add_row(&mut by_envelope, id, &row, inflow, outflow)?;
	}
	for row in rows(&by_category_rows) {
		let (inflow, outflow) = (int(&row, "inflowMinor")?, int(&row, "outflowMinor")?);
		add_row(&mut by_category, row["groupId"].as_str().map(str::to_owned), &row, inflow, outflow)?;
	}

	let sorted = |rows: BTreeMap<String, Totals>| {
		let mut rows: Vec<Totals> = rows.into_values().collect();
		rows.sort_by(|a, b| a.outflow.cmp(&b.outflow).then_with(|| a.name.cmp(&b.name)));
		rows
	};
	let row_json = |row: &Totals| {
		json!({
			"id": row.id,
			"name": row.name,
			"totalIncomeMinor": row.inflow,
			"totalSpendingMinor": row.outflow,
			"averageIncomeMinor": row.inflow / averaged,
			"averageSpendingMinor": row.outflow / averaged,
		})
	};
	let envelope_rows = sorted(by_envelope);
	let mut envelopes_json: Vec<Value> = envelope_rows.iter().take(MAX_ENVELOPES).map(row_json).collect();
	if envelope_rows.len() > MAX_ENVELOPES {
		let mut other = Totals {
			name: "Other".to_owned(),
			..Totals::default()
		};
		for row in &envelope_rows[MAX_ENVELOPES..] {
			other.inflow = add(other.inflow, row.inflow)?;
			other.outflow = add(other.outflow, row.outflow)?;
		}
		envelopes_json.push(row_json(&other));
	}
	let categories_json: Vec<Value> = sorted(by_category).iter().map(row_json).collect();

	let total_income = income_by_month.values().try_fold(0, |sum, v| add(sum, *v))?;
	let total_spending = outflow_by_month.values().try_fold(0, |sum, v| add(sum, *v))?;
	let trend = (averaged >= 6)
		.then(|| {
			let sum = |range: &[i32]| range.iter().map(|k| outflow_by_month.get(k).copied().unwrap_or(0)).sum::<i64>();
			let last = sum(&keys[keys.len() - 3..]);
			let previous = sum(&keys[keys.len() - 6..keys.len() - 3]);
			(previous != 0).then(|| {
				let rate = (i128::from(last) - i128::from(previous)) * 1_000_000 / i128::from(previous);
				i64::try_from(rate).unwrap_or(i64::MAX)
			})
		})
		.flatten();

	Ok(json!({
		"entityId": entity.id.to_string(),
		"currencyCode": entity.base_currency_code,
		"months": months,
		"fromMonth": from,
		"toMonth": to,
		"totalIncomeMinor": total_income,
		"totalSpendingMinor": total_spending,
		"averagedOverMonths": averaged,
		"averageIncomeMinor": total_income / averaged,
		"averageSpendingMinor": total_spending / averaged,
		"trendRatePerMillion": trend,
		"envelopes": envelopes_json,
		"categoryGroups": categories_json,
		"guidance": guidance::block(&entity.country_code, None, None, false),
	}))
}
