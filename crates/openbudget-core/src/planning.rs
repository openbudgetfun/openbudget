//! Financial planning calculators: life goals, home & car purchase planners,
//! mortgage amortization, rent-vs-buy, what-if cashflow forecasting, and
//! imagine-future take-home estimates.

use serde::Deserialize;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalPlanResult {
	pub target_minor: i64,
	pub current_saved_minor: i64,
	pub remaining_minor: i64,
	pub months_remaining: i32,
	pub monthly_needed_minor: i64,
	pub projected_at_current_pace_minor: i64,
	pub on_track: bool,
}

/// Computes integer-minor-unit monthly saving needed for a life goal.
#[must_use]
pub fn compute_goal_plan(
	target_minor: i64,
	current_saved_minor: i64,
	months_remaining: i32,
	current_monthly_contribution_minor: i64,
	annual_growth_bps: i32,
) -> GoalPlanResult {
	let months = months_remaining.max(1);
	let remaining = (target_minor - current_saved_minor).max(0);
	let monthly_needed = (remaining + i64::from(months) - 1) / i64::from(months);

	// Simple monthly compounding projection in integer minor units.
	let mut balance = current_saved_minor.max(0);
	for _ in 0..months {
		let interest = (i128::from(balance) * i128::from(annual_growth_bps.max(0)) / (12 * 10_000)) as i64;
		balance = balance.saturating_add(interest).saturating_add(current_monthly_contribution_minor.max(0));
	}

	GoalPlanResult {
		target_minor,
		current_saved_minor,
		remaining_minor: remaining,
		months_remaining: months,
		monthly_needed_minor: monthly_needed,
		projected_at_current_pace_minor: balance,
		on_track: balance >= target_minor,
	}
}

/// Computes fixed-rate monthly mortgage/loan repayment in minor units.
#[must_use]
pub fn monthly_loan_payment_minor(principal_minor: i64, annual_rate_bps: i32, term_months: i32) -> i64 {
	if principal_minor <= 0 || term_months <= 0 {
		return 0;
	}
	if annual_rate_bps <= 0 {
		return (principal_minor + i64::from(term_months) - 1) / i64::from(term_months);
	}
	let r = f64::from(annual_rate_bps) / 10_000.0 / 12.0;
	let n = f64::from(term_months);
	let factor = (1.0 + r).powf(n);
	let payment = (principal_minor as f64) * (r * factor) / (factor - 1.0);
	payment.ceil() as i64
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastPoint {
	pub month_index: i32,
	pub net_cashflow_minor: i64,
	pub cumulative_balance_minor: i64,
}

/// Projects a simple what-if monthly balance trajectory.
#[must_use]
pub fn forecast_what_if(
	starting_balance_minor: i64,
	monthly_income_minor: i64,
	monthly_expenses_minor: i64,
	monthly_spending_cut_minor: i64,
	annual_return_bps: i32,
	months: i32,
) -> Vec<ForecastPoint> {
	let count = months.clamp(1, 360);
	let mut balance = starting_balance_minor;
	let mut points = Vec::with_capacity(count as usize);
	let net_monthly = monthly_income_minor - (monthly_expenses_minor - monthly_spending_cut_minor).max(0);
	for m in 1..=count {
		let growth = if balance > 0 && annual_return_bps > 0 {
			(i128::from(balance) * i128::from(annual_return_bps) / (12 * 10_000)) as i64
		} else {
			0
		};
		balance = balance.saturating_add(net_monthly).saturating_add(growth);
		points.push(ForecastPoint {
			month_index: m,
			net_cashflow_minor: net_monthly + growth,
			cumulative_balance_minor: balance,
		});
	}
	points
}

/// Estimates monthly take-home pay for "Imagine future" scenarios using the
/// jurisdiction's tax pack.
#[must_use]
pub fn estimate_monthly_take_home_minor(
	country_code: &str,
	currency_code: &str,
	annual_gross_minor: i64,
) -> i64 {
	let profile = crate::tax::TaxProfileConfig {
		jurisdiction: country_code.to_owned(),
		entity_kind: "individual".into(),
		..Default::default()
	};
	let report = crate::tax::compute_tax_report(
		&profile,
		currency_code,
		2026,
		&crate::tax::TaxCategoryTotals {
			employment_income_minor: annual_gross_minor.max(0),
			..Default::default()
		},
	);
	((annual_gross_minor - report.total_liability_minor).max(0)) / 12
}
