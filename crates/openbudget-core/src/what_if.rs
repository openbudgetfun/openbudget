//! What-if forecasts: today's path against up to four scenarios, month by
//! month.
//!
//! Income and spending stay as they are today and each scenario adds its
//! events: money in or out once, a monthly change, or cash moved into an
//! investment that grows at an assumed yearly rate. Cash earns nothing and
//! inflation is left out, so the paths compare choices rather than predict
//! balances.
//!
//! Money stays in integer minor units. An investment pot is held in fixed
//! point (minor units with 20 fraction bits) so monthly growth does not lose
//! pence to rounding; only the growth factor itself comes from a float.

use openbudget_money::MAX_SAFE_MINOR;
use serde::Deserialize;

/// The longest forecast, in months.
pub const MAX_MONTHS: u32 = 600;
/// The most scenarios one forecast compares.
pub const MAX_SCENARIOS: usize = 4;
/// The most events one scenario holds.
pub const MAX_EVENTS: usize = 12;
/// The largest event: about 100 billion in a two-decimal currency.
pub const MAX_AMOUNT_MINOR: i64 = 10_000_000_000_000;
/// The largest assumed yearly return, up or down, in basis points.
pub const MAX_RETURN_BPS: i32 = 5_000;
/// The longest scenario or event label, in characters.
pub const MAX_LABEL_CHARS: usize = 60;

const POT_BITS: u32 = 20;
const FACTOR_BITS: u32 = 45;

/// The household today, in one currency.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WhatIfBaseline {
	pub cash_minor: i64,
	pub monthly_income_minor: i64,
	/// Everything spent in a month, debt payments included.
	pub monthly_spending_minor: i64,
	/// Assets that are not spendable cash.
	pub other_assets_minor: i64,
	/// What is owed. It is held at today's balance, because its payments
	/// already count as spending.
	pub debt_minor: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WhatIfEventKind {
	/// Money in or out once, such as a windfall, a bonus or a big bill.
	OneOff,
	/// Money in or out every month for a while, such as a raise or a cost.
	Monthly,
	/// Cash moved once into an investment that grows at an assumed rate.
	Invest,
	/// Cash moved into an investment every month for a while.
	InvestMonthly,
}

/// One change to the household's money.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WhatIfEvent {
	pub label: String,
	pub kind: WhatIfEventKind,
	/// One-off and monthly: positive is money in, negative is money out.
	/// The invest kinds: the positive amount moved out of cash.
	pub amount_minor: i64,
	/// The month it happens or starts, 1 for next month.
	#[serde(default = "first_month")]
	pub start_month: u32,
	/// How long a monthly event lasts; `None` runs it to the end.
	#[serde(default)]
	pub months: Option<u32>,
	/// The assumed yearly return of an investment, in basis points.
	#[serde(default)]
	pub annual_return_bps: i32,
}

const fn first_month() -> u32 {
	1
}

impl WhatIfEvent {
	const fn invests(&self) -> bool {
		matches!(self.kind, WhatIfEventKind::Invest | WhatIfEventKind::InvestMonthly)
	}

	fn active_in(&self, month: u32) -> bool {
		if month < self.start_month {
			return false;
		}
		match self.kind {
			WhatIfEventKind::OneOff | WhatIfEventKind::Invest => month == self.start_month,
			WhatIfEventKind::Monthly | WhatIfEventKind::InvestMonthly => {
				self.months.is_none_or(|n| month - self.start_month < n)
			}
		}
	}
}

/// A named set of events to compare with today's path.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WhatIfScenario {
	pub label: String,
	pub events: Vec<WhatIfEvent>,
}

/// One month of a path; month 0 is today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WhatIfPoint {
	pub month: u32,
	pub cash_minor: i64,
	pub invested_minor: i64,
	/// Cash, investments and other assets, less debts.
	pub net_worth_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhatIfPath {
	pub label: String,
	/// One point a month, from today to the last month.
	pub points: Vec<WhatIfPoint>,
}

impl WhatIfPath {
	/// The last month.
	///
	/// # Panics
	///
	/// Never for a path from [`forecast_scenarios`], which starts with today.
	#[must_use]
	pub fn end(&self) -> &WhatIfPoint {
		self.points.last().expect("a path starts with today")
	}

	/// The first month cash is below zero.
	#[must_use]
	pub fn first_month_cash_below_zero(&self) -> Option<u32> {
		self.points.iter().find(|p| p.cash_minor < 0).map(|p| p.month)
	}

	#[must_use]
	pub fn lowest_cash_minor(&self) -> i64 {
		self.points.iter().map(|p| p.cash_minor).min().unwrap_or(0)
	}
}

/// Today's path and every scenario's, over the same months.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioForecast {
	pub months: u32,
	/// Income less spending today.
	pub monthly_surplus_minor: i64,
	pub today: WhatIfPath,
	pub scenarios: Vec<WhatIfPath>,
}

/// Projects today's path and each scenario's for `months` months.
///
/// # Errors
///
/// A sentence naming the argument that is outside its limits, or that the
/// amounts grow past what the app can show exactly.
pub fn forecast_scenarios(
	baseline: &WhatIfBaseline,
	scenarios: &[WhatIfScenario],
	months: u32,
) -> Result<ScenarioForecast, String> {
	if !(1..=MAX_MONTHS).contains(&months) {
		return Err(format!("months must be 1 to {MAX_MONTHS}."));
	}
	if scenarios.is_empty() || scenarios.len() > MAX_SCENARIOS {
		return Err(format!("scenarios must list 1 to {MAX_SCENARIOS}."));
	}
	for scenario in scenarios {
		label(&scenario.label)?;
		if scenario.events.is_empty() || scenario.events.len() > MAX_EVENTS {
			return Err(format!("Each scenario needs 1 to {MAX_EVENTS} events."));
		}
		for event in &scenario.events {
			check(event, months)?;
		}
	}
	Ok(ScenarioForecast {
		months,
		monthly_surplus_minor: baseline
			.monthly_income_minor
			.checked_sub(baseline.monthly_spending_minor)
			.ok_or_else(too_large)?,
		today: run(baseline, "Today", &[], months)?,
		scenarios: scenarios
			.iter()
			.map(|s| run(baseline, s.label.trim(), &s.events, months))
			.collect::<Result<_, _>>()?,
	})
}

fn too_large() -> String {
	"These amounts grow past what OpenBudget can show exactly.".to_owned()
}

fn label(text: &str) -> Result<(), String> {
	if text.trim().is_empty() || text.trim().chars().count() > MAX_LABEL_CHARS {
		return Err(format!("label must be 1 to {MAX_LABEL_CHARS} characters."));
	}
	Ok(())
}

fn check(event: &WhatIfEvent, months: u32) -> Result<(), String> {
	label(&event.label)?;
	if event.amount_minor.unsigned_abs() > MAX_AMOUNT_MINOR.unsigned_abs() {
		return Err("amountMinor is too large.".to_owned());
	}
	if event.invests() && event.amount_minor <= 0 {
		return Err("amountMinor must be positive for an investment: it is the cash moved into it.".to_owned());
	}
	if !(1..=months).contains(&event.start_month) {
		return Err(format!("startMonth must be 1 to {months}."));
	}
	if event.months.is_some_and(|n| !(1..=MAX_MONTHS).contains(&n)) {
		return Err(format!("An event's months must be 1 to {MAX_MONTHS}."));
	}
	if event.annual_return_bps.unsigned_abs() > MAX_RETURN_BPS.unsigned_abs() {
		return Err(format!("annualReturnBps must be between -{MAX_RETURN_BPS} and {MAX_RETURN_BPS}."));
	}
	Ok(())
}

/// One month's growth at a yearly rate, in fixed point.
fn monthly_factor(annual_bps: i32) -> i128 {
	let yearly = 1.0 + f64::from(annual_bps) / 10_000.0;
	#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
	let factor = (yearly.powf(1.0 / 12.0) * (1_u64 << FACTOR_BITS) as f64).round() as i128;
	factor
}

fn rounded(pot: i128) -> i128 {
	(pot + (1 << (POT_BITS - 1))) >> POT_BITS
}

fn safe(amount: i128) -> Result<i64, String> {
	i64::try_from(amount)
		.ok()
		.filter(|n| n.unsigned_abs() <= MAX_SAFE_MINOR.unsigned_abs())
		.ok_or_else(too_large)
}

fn run(
	baseline: &WhatIfBaseline,
	label: &str,
	events: &[WhatIfEvent],
	months: u32,
) -> Result<WhatIfPath, String> {
	let surplus = i128::from(baseline.monthly_income_minor) - i128::from(baseline.monthly_spending_minor);
	let held = i128::from(baseline.other_assets_minor) - i128::from(baseline.debt_minor);
	let mut cash = i128::from(baseline.cash_minor);
	// One pot per investing event, so each grows at its own rate.
	let mut pots: Vec<(i128, i128)> = events
		.iter()
		.map(|e| (0, monthly_factor(e.annual_return_bps)))
		.collect();
	let point = |month: u32, cash: i128, pots: &[(i128, i128)]| -> Result<WhatIfPoint, String> {
		let invested: i128 = pots.iter().map(|(pot, _)| rounded(*pot)).sum();
		Ok(WhatIfPoint {
			month,
			cash_minor: safe(cash)?,
			invested_minor: safe(invested)?,
			net_worth_minor: safe(cash + invested + held)?,
		})
	};
	let mut points = Vec::with_capacity(months as usize + 1);
	points.push(point(0, cash, &pots)?);
	for month in 1..=months {
		cash += surplus;
		for (event, (pot, factor)) in events.iter().zip(&mut pots) {
			if event.invests() {
				// `point` keeps every pot inside the safe range, so this
				// product stays far inside an i128.
				*pot = (*pot * *factor + (1 << (FACTOR_BITS - 1))) >> FACTOR_BITS;
			}
			if !event.active_in(month) {
				continue;
			}
			let amount = i128::from(event.amount_minor);
			if event.invests() {
				cash -= amount;
				*pot += amount << POT_BITS;
			} else {
				cash += amount;
			}
		}
		points.push(point(month, cash, &pots)?);
	}
	Ok(WhatIfPath {
		label: label.to_owned(),
		points,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	// A made-up household: £2,500 in, £2,000 out, £48,000 cash, £10,000
	// held elsewhere and £1,200 owed.
	const BASELINE: WhatIfBaseline = WhatIfBaseline {
		cash_minor: 4_800_000,
		monthly_income_minor: 250_000,
		monthly_spending_minor: 200_000,
		other_assets_minor: 1_000_000,
		debt_minor: 120_000,
	};

	fn event(kind: WhatIfEventKind, amount_minor: i64) -> WhatIfEvent {
		WhatIfEvent {
			label: "Change".into(),
			kind,
			amount_minor,
			start_month: 1,
			months: None,
			annual_return_bps: 0,
		}
	}

	fn forecast(event: WhatIfEvent, months: u32) -> Result<ScenarioForecast, String> {
		forecast_scenarios(
			&BASELINE,
			&[WhatIfScenario { label: "What if".into(), events: vec![event] }],
			months,
		)
	}

	#[test]
	fn todays_path_saves_the_surplus() {
		let f = forecast(event(WhatIfEventKind::OneOff, 0), 24).unwrap();
		assert_eq!(f.monthly_surplus_minor, 50_000);
		assert_eq!(f.today.points.len(), 25);
		assert_eq!(f.today.points[0].net_worth_minor, 4_800_000 + 1_000_000 - 120_000);
		assert_eq!(f.today.end().cash_minor, 4_800_000 + 24 * 50_000);
		assert_eq!(f.today.first_month_cash_below_zero(), None);
		assert_eq!(f.today.lowest_cash_minor(), 4_800_000);
	}

	#[test]
	fn a_windfall_lands_once_in_its_month() {
		let mut bonus = event(WhatIfEventKind::OneOff, 500_000);
		bonus.start_month = 3;
		let f = forecast(bonus, 24).unwrap();
		let path = &f.scenarios[0];
		assert_eq!(path.label, "What if");
		assert_eq!(path.points[2].cash_minor, f.today.points[2].cash_minor);
		assert_eq!(path.points[3].cash_minor - f.today.points[3].cash_minor, 500_000);
		assert_eq!(path.end().net_worth_minor - f.today.end().net_worth_minor, 500_000);
	}

	#[test]
	fn a_monthly_change_runs_for_its_months_only() {
		let mut car = event(WhatIfEventKind::Monthly, -30_000);
		car.months = Some(10);
		let f = forecast(car, 24).unwrap();
		assert_eq!(f.today.end().cash_minor - f.scenarios[0].end().cash_minor, 300_000);
	}

	#[test]
	fn a_cost_above_the_surplus_names_the_month_cash_runs_out() {
		let f = forecast(event(WhatIfEventKind::Monthly, -500_000), 60).unwrap();
		// £48,000 falls by £4,500 a month.
		assert_eq!(f.scenarios[0].first_month_cash_below_zero(), Some(11));
		assert!(f.scenarios[0].lowest_cash_minor() < 0);
	}

	#[test]
	fn an_investment_leaves_cash_and_compounds_at_its_yearly_rate() {
		let mut fund = event(WhatIfEventKind::Invest, 1_000_000);
		fund.annual_return_bps = 500;
		let f = forecast(fund, 25).unwrap();
		let path = &f.scenarios[0];
		assert_eq!(f.today.points[1].cash_minor - path.points[1].cash_minor, 1_000_000);
		assert_eq!(path.points[1].invested_minor, 1_000_000);
		// Invested in month 1, so month 13 is a whole year of 5% and month
		// 25 two.
		assert_eq!(path.points[13].invested_minor, 1_050_000);
		assert_eq!(path.points[25].invested_minor, 1_102_500);
	}

	#[test]
	fn an_investment_can_lose_money() {
		let mut fund = event(WhatIfEventKind::Invest, 1_000_000);
		fund.annual_return_bps = -5_000;
		let f = forecast(fund, 13).unwrap();
		assert_eq!(f.scenarios[0].end().invested_minor, 500_000);
	}

	#[test]
	fn monthly_investing_adds_each_month() {
		let mut top_up = event(WhatIfEventKind::InvestMonthly, 10_000);
		top_up.months = Some(12);
		let f = forecast(top_up, 24).unwrap();
		let path = &f.scenarios[0];
		assert_eq!(path.points[12].invested_minor, 120_000);
		assert_eq!(path.end().invested_minor, 120_000);
		assert_eq!(f.today.end().cash_minor - path.end().cash_minor, 120_000);
		assert_eq!(path.end().net_worth_minor, f.today.end().net_worth_minor);
	}

	#[test]
	fn limits_are_enforced() {
		assert!(forecast_scenarios(&BASELINE, &[], 12).is_err());
		assert!(forecast_scenarios(&BASELINE, &[WhatIfScenario { label: "x".into(), events: vec![] }], 12).is_err());
		assert!(forecast(event(WhatIfEventKind::Invest, -1), 12).is_err());
		assert!(forecast(event(WhatIfEventKind::OneOff, 1), 0).is_err());
		assert!(forecast(event(WhatIfEventKind::OneOff, 1), 601).is_err());
		assert!(forecast(event(WhatIfEventKind::OneOff, i64::MIN), 12).is_err());
		let mut late = event(WhatIfEventKind::OneOff, 1);
		late.start_month = 13;
		assert!(forecast(late, 12).is_err());
		let mut steep = event(WhatIfEventKind::Invest, 1);
		steep.annual_return_bps = 5_001;
		assert!(forecast(steep, 12).is_err());
	}

	#[test]
	fn growth_past_the_exact_range_is_refused_rather_than_wrong() {
		let mut fund = event(WhatIfEventKind::Invest, MAX_AMOUNT_MINOR);
		fund.annual_return_bps = MAX_RETURN_BPS;
		assert_eq!(forecast(fund, 600), Err(too_large()));
	}

	#[test]
	fn an_event_reads_its_defaults_and_refuses_unknown_fields() {
		let read: WhatIfEvent =
			serde_json::from_str(r#"{"label":"Bonus","kind":"oneOff","amountMinor":5}"#).unwrap();
		assert_eq!((read.start_month, read.months, read.annual_return_bps), (1, None, 0));
		assert!(serde_json::from_str::<WhatIfEvent>(
			r#"{"label":"Bonus","kind":"oneOff","amountMinor":5,"amount":1}"#
		)
		.is_err());
	}
}
