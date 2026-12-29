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
	/// How much of it is in the month that is still under way.
	inflow_now: i64,
	outflow_now: i64,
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

/// Adds one report row to its group's totals. `now` is the month under way.
fn add_row(groups: &mut BTreeMap<String, Totals>, id: Option<String>, row: &Value, now: i32) -> Result<(), ApiError> {
	let (inflow, outflow) = (int(row, "inflowMinor")?, int(row, "outflowMinor")?);
	let total = groups.entry(id.clone().unwrap_or_default()).or_insert_with(|| Totals {
		name: row["name"].as_str().unwrap_or_default().to_owned(),
		id,
		..Totals::default()
	});
	total.inflow = add(total.inflow, inflow)?;
	total.outflow = add(total.outflow, outflow)?;
	if row["month"] == now {
		total.inflow_now = add(total.inflow_now, inflow)?;
		total.outflow_now = add(total.outflow_now, outflow)?;
	}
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
	// An average is of the full months since the budget began, as a widget's
	// usual month is. The ones before it are not months in which nothing was
	// spent, and the one under way is not over. A budget in its first month
	// has only that one.
	let began = crate::api::budget::reports::widgets::first_month(state, entity.id).await?.unwrap_or(to).min(to);
	let counted: Vec<i32> = keys.iter().copied().filter(|month| *month >= began).collect();
	let full = match counted.split_last() {
		Some((_, full)) if !full.is_empty() => full,
		_ => &counted[..],
	};
	let averaged = i64::try_from(full.len()).unwrap_or(1).max(1);
	let in_full = |all: i64, now: i64| if full.contains(&to) { all } else { all - now };
	let average = |all: i64, now: i64| in_full(all, now) / averaged;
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
	let by_category_month = crate::api::budget::reports::spending(state, user, &report("category", true)).await?;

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
		add_row(&mut by_envelope, id, &row, to)?;
	}
	for row in rows(&by_category_month) {
		add_row(&mut by_category, row["groupId"].as_str().map(str::to_owned), &row, to)?;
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
			"fullMonthsIncomeMinor": in_full(row.inflow, row.inflow_now),
			"fullMonthsSpendingMinor": in_full(row.outflow, row.outflow_now),
			"thisMonthSoFarIncomeMinor": row.inflow_now,
			"thisMonthSoFarSpendingMinor": row.outflow_now,
			"averageIncomeMinor": average(row.inflow, row.inflow_now),
			"averageSpendingMinor": average(row.outflow, row.outflow_now),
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
			other.inflow_now = add(other.inflow_now, row.inflow_now)?;
			other.outflow_now = add(other.outflow_now, row.outflow_now)?;
		}
		envelopes_json.push(row_json(&other));
	}
	let categories_json: Vec<Value> = sorted(by_category).iter().map(row_json).collect();

	let total_income = income_by_month.values().try_fold(0, |sum, v| add(sum, *v))?;
	let total_spending = outflow_by_month.values().try_fold(0, |sum, v| add(sum, *v))?;
	let of = |month: &BTreeMap<i32, i64>| month.get(&to).copied().unwrap_or(0);
	let trend = (counted.len() >= 6)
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
		"fromMonth": counted.first().copied().unwrap_or(from),
		"toMonth": to,
		"totalIncomeMinor": total_income,
		"totalSpendingMinor": total_spending,
		"averagedOverMonths": full,
		"note": (!full.contains(&to))
			.then_some("A total includes toMonth, which is still under way. fullMonths is what was spent or came in over averagedOverMonths alone, and an average is that divided by them."),
		"fullMonthsIncomeMinor": in_full(total_income, of(&income_by_month)),
		"fullMonthsSpendingMinor": in_full(total_spending, of(&outflow_by_month)),
		"thisMonthSoFarIncomeMinor": of(&income_by_month),
		"thisMonthSoFarSpendingMinor": of(&outflow_by_month),
		"averageIncomeMinor": average(total_income, of(&income_by_month)),
		"averageSpendingMinor": average(total_spending, of(&outflow_by_month)),
		"trendRatePerMillion": trend,
		"envelopes": envelopes_json,
		"categoryGroups": categories_json,
		"guidance": guidance::block(entity.tax_country().unwrap_or_default(), None, None, false),
	}))
}
