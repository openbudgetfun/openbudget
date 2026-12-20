//! The guide's `get_spending_summary` tool: income and spending over the
//! last months, per envelope and per category, in the budget's base
//! currency.
//!
//! The native MCP tool of the same name answers only with total inflow and
//! outflow; the guide keeps the earlier server's fuller answer. It counts
//! what the spending report counts: lines of on-budget accounts, in base
//! currency, leaving out transfers between two on-budget accounts of the
//! same budget.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;

use chrono::Datelike;
use chrono::NaiveDate;
use chrono::TimeZone;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_core::budgeting::month_key_of;
use openbudget_db::Account;
use openbudget_db::Category;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::Transfer;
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

fn first_day(key: i32) -> chrono::DateTime<Utc> {
	let date = NaiveDate::from_ymd_opt(key / 100, u32::try_from(key % 100).unwrap_or(1), 1).unwrap_or_default();
	Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0).unwrap_or_default())
}

fn next_month(key: i32) -> i32 {
	if key % 100 == 12 { (key / 100 + 1) * 100 + 1 } else { key + 1 }
}

fn add(a: i64, b: i64) -> Result<i64, ApiError> {
	a.checked_add(b)
		.filter(|n| n.unsigned_abs() <= openbudget_money::MAX_SAFE_MINOR.unsigned_abs())
		.ok_or_else(|| ApiError::validation("Spending exceeds the safe minor-unit range"))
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
	let (start, end) = (first_day(from), first_day(next_month(to)));
	let eid = entity.id;
	let db = &state.db;

	let accounts = Account::query().filter(|a| a.entity_id.eq(eid)).all(db).await?;
	let on_budget: HashSet<Id<Account>> = accounts.iter().filter(|a| a.on_budget).map(|a| a.id).collect();
	let all = Transaction::query()
		.filter(|t| t.entity_id.eq(eid) & t.date.gte(start) & t.date.lt(end))
		.all(db)
		.await?;
	let counted_ids: Vec<Id<Transaction>> = all.iter().filter(|t| on_budget.contains(&t.account_id)).map(|t| t.id).collect();
	// A transfer between two on-budget accounts of this budget moves money
	// without spending it.
	let entity_tx = Transaction::query().filter(|t| t.entity_id.eq(eid)).all(db).await?;
	let on_budget_tx: HashSet<Id<Transaction>> =
		entity_tx.iter().filter(|t| on_budget.contains(&t.account_id)).map(|t| t.id).collect();
	let mut internal: HashSet<Id<Transaction>> = HashSet::new();
	if !counted_ids.is_empty() {
		let mut transfers = Transfer::query()
			.filter(|f| f.from_transaction_id.in_list(counted_ids.clone()))
			.all(db)
			.await?;
		transfers.extend(Transfer::query().filter(|f| f.to_transaction_id.in_list(counted_ids.clone())).all(db).await?);
		for transfer in transfers {
			if on_budget_tx.contains(&transfer.from_transaction_id) && on_budget_tx.contains(&transfer.to_transaction_id) {
				internal.insert(transfer.from_transaction_id);
				internal.insert(transfer.to_transaction_id);
			}
		}
	}
	let counted: Vec<&Transaction> = all
		.iter()
		.filter(|t| on_budget.contains(&t.account_id) && !internal.contains(&t.id))
		.collect();
	let ids: Vec<Id<Transaction>> = counted.iter().map(|t| t.id).collect();
	let lines = if ids.is_empty() {
		Vec::new()
	} else {
		TransactionLine::query().filter(|l| l.transaction_id.in_list(ids.clone())).all(db).await?
	};
	let envelopes = Envelope::query().filter(|e| e.entity_id.eq(eid)).all(db).await?;
	let categories = Category::query().filter(|c| c.entity_id.eq(eid)).all(db).await?;
	let envelope_of: HashMap<Id<Envelope>, &Envelope> = envelopes.iter().map(|e| (e.id, e)).collect();
	let category_of: HashMap<Id<Category>, &Category> = categories.iter().map(|c| (c.id, c)).collect();
	let mut lines_of: HashMap<Id<Transaction>, Vec<&TransactionLine>> = HashMap::new();
	for line in &lines {
		lines_of.entry(line.transaction_id).or_default().push(line);
	}

	let mut income_by_month: BTreeMap<i32, i64> = keys.iter().map(|k| (*k, 0)).collect();
	let mut outflow_by_month: BTreeMap<i32, i64> = keys.iter().map(|k| (*k, 0)).collect();
	let mut by_envelope: BTreeMap<String, Totals> = BTreeMap::new();
	let mut by_category: BTreeMap<String, Totals> = BTreeMap::new();
	for transaction in &counted {
		let month = month_key_of(transaction.date.date_naive());
		// A transaction without lines counts as one line without an envelope.
		let amounts: Vec<(Option<Id<Envelope>>, i64)> = match lines_of.get(&transaction.id) {
			Some(lines) if !lines.is_empty() => lines.iter().map(|l| (l.envelope_id, l.base_amount_minor)).collect(),
			_ => vec![(None, transaction.base_amount_minor)],
		};
		for (envelope_id, amount) in amounts {
			let envelope = envelope_id.and_then(|id| envelope_of.get(&id).copied());
			let (inflow, outflow) = if amount > 0 { (amount, 0) } else { (0, amount) };
			if let Some(total) = outflow_by_month.get_mut(&month) {
				*total = add(*total, outflow)?;
			}
			if envelope.is_none()
				&& let Some(total) = income_by_month.get_mut(&month)
			{
				*total = add(*total, inflow)?;
			}
			let envelope_key = envelope.map(|e| e.id.to_string()).unwrap_or_default();
			let row = by_envelope.entry(envelope_key).or_insert_with(|| Totals {
				id: envelope.map(|e| e.id.to_string()),
				name: envelope.map_or_else(|| "No envelope".to_owned(), |e| e.name.clone()),
				..Totals::default()
			});
			row.inflow = add(row.inflow, inflow)?;
			row.outflow = add(row.outflow, outflow)?;
			let category = envelope.and_then(|e| category_of.get(&e.category_id).copied());
			let category_key = category.map(|c| c.id.to_string()).unwrap_or_default();
			let row = by_category.entry(category_key).or_insert_with(|| Totals {
				id: category.map(|c| c.id.to_string()),
				name: category.map_or_else(|| "No category".to_owned(), |c| c.name.clone()),
				..Totals::default()
			});
			row.inflow = add(row.inflow, inflow)?;
			row.outflow = add(row.outflow, outflow)?;
		}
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
			"averageIncomeMinor": row.inflow / months,
			"averageSpendingMinor": row.outflow / months,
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
	let trend = (months >= 6)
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
		"averageIncomeMinor": total_income / months,
		"averageSpendingMinor": total_spending / months,
		"trendRatePerMillion": trend,
		"envelopes": envelopes_json,
		"categoryGroups": categories_json,
		"guidance": guidance::block(&entity.country_code, None, None, false),
	}))
}
