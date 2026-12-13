//! Zero-sum envelope budgeting math: `MonthKey`, sparse single-pass envelope
//! folding (`fold_envelope_months` / `fold_envelope_month_range`), envelope
//! goal funding math, and recurring date stepping.

use std::collections::BTreeMap;
use std::collections::HashMap;

use chrono::Datelike;
use chrono::Duration;
use chrono::NaiveDate;
use serde::Deserialize;
use serde::Serialize;

/// Validates a `YYYYMM` month key (190001..=999912, month 01..=12).
pub fn validate_month_key(month: i32) -> Result<(i32, u32), String> {
	let year = month / 100;
	let m = month % 100;
	if !(1900..=9999).contains(&year) || !(1..=12).contains(&m) {
		return Err(format!("invalid month key {month}"));
	}
	Ok((year, m as u32))
}

/// Converts `(year, month)` to `YYYYMM`.
#[must_use]
pub const fn month_key(year: i32, month: u32) -> i32 {
	year * 100 + (month as i32)
}

/// Extracts `YYYYMM` from a `NaiveDate`.
#[must_use]
pub fn month_key_of(date: NaiveDate) -> i32 {
	month_key(date.year(), date.month())
}

/// Next calendar month after `YYYYMM`.
#[must_use]
pub fn next_month(month: i32) -> i32 {
	let year = month / 100;
	let m = month % 100;
	if m >= 12 {
		(year + 1) * 100 + 1
	} else {
		year * 100 + m + 1
	}
}

/// Previous calendar month before `YYYYMM`, or `None` at 190001.
#[must_use]
pub fn prev_month(month: i32) -> Option<i32> {
	if month <= 190_001 {
		return None;
	}
	let year = month / 100;
	let m = month % 100;
	if m <= 1 {
		Some((year - 1) * 100 + 12)
	} else {
		Some(year * 100 + m - 1)
	}
}

/// Whole months from `from` to `to` (inclusive when `to >= from`).
#[must_use]
pub fn months_between(from: i32, to: i32) -> i32 {
	let (fy, fm) = (from / 100, from % 100);
	let (ty, tm) = (to / 100, to % 100);
	(ty - fy) * 12 + (tm - fm)
}

/// One sparse month's allocation and activity for an envelope.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvelopeMonthAmounts {
	pub allocated_minor: i64,
	pub activity_minor: i64,
}

/// Derived envelope balance for one month.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvelopeMonthBalance {
	pub carryover_minor: i64,
	pub allocated_minor: i64,
	pub activity_minor: i64,
	pub available_minor: i64,
}

/// Derived entity-level summary totals for one month.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvelopeMonthTotals {
	pub allocated_minor: i64,
	pub activity_minor: i64,
	pub overspent_last_month_minor: i64,
	pub assigned_in_future_minor: i64,
	pub ready_to_assign_minor: i64,
	pub available_minor: i64,
}

/// Result of folding a single month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvelopeFoldResult {
	pub envelopes: HashMap<String, EnvelopeMonthBalance>,
	pub ready_to_assign_minor: i64,
	pub assigned_in_future_minor: i64,
	pub overspent_last_month_minor: i64,
	pub allocated_minor: i64,
	pub activity_minor: i64,
	pub available_minor: i64,
}

/// Result of folding an inclusive range of months in one pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvelopeMonthRangeResult {
	pub months: BTreeMap<i32, EnvelopeMonthTotals>,
	pub envelopes: HashMap<String, EnvelopeMonthBalance>,
}

/// Derives envelope balances and zero-sum Ready to Assign for `month`.
pub fn fold_envelope_months(
	month: i32,
	envelopes: &HashMap<String, BTreeMap<i32, EnvelopeMonthAmounts>>,
	flows: &BTreeMap<i32, i64>,
) -> Result<EnvelopeFoldResult, String> {
	let range = fold_envelope_month_range(month, month, envelopes, flows)?;
	let totals = range.months.get(&month).copied().unwrap_or_default();
	Ok(EnvelopeFoldResult {
		envelopes: range.envelopes,
		ready_to_assign_minor: totals.ready_to_assign_minor,
		assigned_in_future_minor: totals.assigned_in_future_minor,
		overspent_last_month_minor: totals.overspent_last_month_minor,
		allocated_minor: totals.allocated_minor,
		activity_minor: totals.activity_minor,
		available_minor: totals.available_minor,
	})
}

/// Single-pass envelope fold over `[from_month, to_month]`, matching OpenBudget's
/// zero-sum carryover semantics (positive available carries forward; overspending
/// deducts from next month's Ready to Assign).
pub fn fold_envelope_month_range(
	from_month: i32,
	to_month: i32,
	envelopes: &HashMap<String, BTreeMap<i32, EnvelopeMonthAmounts>>,
	flows: &BTreeMap<i32, i64>,
) -> Result<EnvelopeMonthRangeResult, String> {
	validate_month_key(from_month)?;
	validate_month_key(to_month)?;
	if to_month < from_month {
		return Err("to_month must be on or after from_month".to_owned());
	}

	let mut allocation_by_month: BTreeMap<i32, i64> = BTreeMap::new();
	let mut activity_by_month: BTreeMap<i32, i64> = BTreeMap::new();
	let mut total_allocations = 0i64;

	for months in envelopes.values() {
		for (&m, amounts) in months {
			validate_month_key(m)?;
			*allocation_by_month.entry(m).or_insert(0) += amounts.allocated_minor;
			*activity_by_month.entry(m).or_insert(0) += amounts.activity_minor;
			total_allocations += amounts.allocated_minor;
		}
	}
	for &m in flows.keys() {
		validate_month_key(m)?;
	}

	let mut available_by_month: BTreeMap<i32, i64> = BTreeMap::new();
	let mut overspent_by_month: BTreeMap<i32, i64> = BTreeMap::new();
	let mut final_balances: HashMap<String, EnvelopeMonthBalance> =
		HashMap::with_capacity(envelopes.len());

	for (env_id, months) in envelopes {
		let Some((&first, _)) = months.first_key_value() else {
			final_balances.insert(env_id.clone(), EnvelopeMonthBalance::default());
			continue;
		};
		if first > to_month {
			final_balances.insert(env_id.clone(), EnvelopeMonthBalance::default());
			continue;
		}

		let mut carryover = 0i64;
		let mut current = first;
		loop {
			let amounts = months.get(&current).copied().unwrap_or_default();
			let available = carryover + amounts.allocated_minor + amounts.activity_minor;
			*available_by_month.entry(current).or_insert(0) += available;
			let overspent = (-available).max(0);
			if overspent > 0 {
				*overspent_by_month.entry(current).or_insert(0) += overspent;
			}
			if current == to_month {
				final_balances.insert(
					env_id.clone(),
					EnvelopeMonthBalance {
						carryover_minor: carryover,
						allocated_minor: amounts.allocated_minor,
						activity_minor: amounts.activity_minor,
						available_minor: available,
					},
				);
				break;
			}
			carryover = available.max(0);
			current = next_month(current);
		}
	}

	let mut result = BTreeMap::new();
	let mut month = from_month;
	loop {
		let allocated_through: i64 = allocation_by_month
			.range(..=month)
			.map(|(_, &v)| v)
			.sum();
		let assigned_in_future = total_allocations - allocated_through;
		let flows_through: i64 = flows.range(..=month).map(|(_, &v)| v).sum();
		let overspent_before: i64 = overspent_by_month
			.range(..month)
			.map(|(_, &v)| v)
			.sum();
		let overspent_last_month = prev_month(month)
			.and_then(|p| overspent_by_month.get(&p).copied())
			.unwrap_or(0);

		result.insert(
			month,
			EnvelopeMonthTotals {
				allocated_minor: allocation_by_month.get(&month).copied().unwrap_or(0),
				activity_minor: activity_by_month.get(&month).copied().unwrap_or(0),
				overspent_last_month_minor: overspent_last_month,
				assigned_in_future_minor: assigned_in_future,
				ready_to_assign_minor: flows_through
					- allocated_through
					- overspent_before
					- assigned_in_future,
				available_minor: available_by_month.get(&month).copied().unwrap_or(0),
			},
		);

		if month == to_month {
			break;
		}
		month = next_month(month);
	}

	Ok(EnvelopeMonthRangeResult {
		months: result,
		envelopes: final_balances,
	})
}

/// Computes the underfunded minor units for an envelope goal in `month`.
#[must_use]
pub fn underfunded_for_goal(
	kind: &str,
	target_minor: i64,
	target_month: Option<i32>,
	current_month: i32,
	balance: EnvelopeMonthBalance,
) -> i64 {
	if target_minor <= 0 {
		return 0;
	}
	match kind {
		"monthlyAllocation" | "monthly" => (target_minor - balance.allocated_minor).max(0),
		"monthlySpending" | "neededForSpending" => {
			let funded = balance.carryover_minor.max(0) + balance.allocated_minor;
			(target_minor - funded).max(0)
		}
		"targetBalance" => (target_minor - balance.available_minor).max(0),
		"targetBalanceByDate" => {
			let remaining = (target_minor - balance.carryover_minor.max(0)).max(0);
			let months_left = target_month
				.map(|tm| (months_between(current_month, tm) + 1).max(1))
				.unwrap_or(1) as i64;
			// Ceiling division so the goal finishes on time.
			let monthly_needed = (remaining + months_left - 1) / months_left;
			(monthly_needed - balance.allocated_minor).max(0)
		}
		_ => (target_minor - balance.allocated_minor).max(0),
	}
}

/// Steps a recurring schedule date forward by one interval.
#[must_use]
pub fn step_recurrence(date: NaiveDate, frequency: &str) -> NaiveDate {
	match frequency {
		"daily" => date + Duration::days(1),
		"weekly" => date + Duration::days(7),
		"biweekly" | "fortnightly" => date + Duration::days(14),
		"monthly" => add_months(date, 1),
		"quarterly" => add_months(date, 3),
		"semiannually" | "halfYearly" => add_months(date, 6),
		"yearly" | "annually" => add_months(date, 12),
		_ => add_months(date, 1),
	}
}

fn add_months(date: NaiveDate, delta: i32) -> NaiveDate {
	let total = date.year() * 12 + (date.month0() as i32) + delta;
	let year = total.div_euclid(12);
	let month = (total.rem_euclid(12) + 1) as u32;
	let max_day = days_in_month(year, month);
	let day = date.day().min(max_day);
	NaiveDate::from_ymd_opt(year, month, day).unwrap_or(date)
}

fn days_in_month(year: i32, month: u32) -> u32 {
	let next = if month == 12 {
		NaiveDate::from_ymd_opt(year + 1, 1, 1)
	} else {
		NaiveDate::from_ymd_opt(year, month + 1, 1)
	};
	let first = NaiveDate::from_ymd_opt(year, month, 1).expect("valid date");
	(next.expect("valid next month") - first).num_days() as u32
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn fold_carries_positive_balance_and_deducts_overspending_next_month() {
		let mut envelopes = HashMap::new();
		let mut groceries = BTreeMap::new();
		groceries.insert(
			202611,
			EnvelopeMonthAmounts {
				allocated_minor: 30_000,
				activity_minor: -35_000,
			},
		);
		groceries.insert(
			202612,
			EnvelopeMonthAmounts {
				allocated_minor: 30_000,
				activity_minor: -10_000,
			},
		);
		envelopes.insert("groceries".into(), groceries);

		let mut flows = BTreeMap::new();
		flows.insert(202611, 100_000);
		flows.insert(202612, 100_000);

		let res = fold_envelope_months(202612, &envelopes, &flows).unwrap();
		assert_eq!(res.overspent_last_month_minor, 5_000);
		assert_eq!(res.ready_to_assign_minor, 200_000 - 60_000 - 5_000);
		let g = res.envelopes["groceries"];
		assert_eq!(g.carryover_minor, 0);
		assert_eq!(g.available_minor, 20_000);
	}
}
