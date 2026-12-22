//! `forecast_what_if`: today's path against the scenarios the model asked
//! about, with the view that draws them.
//!
//! Labels the person or the model wrote travel in the view's data, never in
//! the document's text, so no label can change what the document does.

use chrono::Datelike;
use chrono::NaiveDate;
use chrono::Utc;
use openbudget_core::what_if::ScenarioForecast;
use openbudget_core::what_if::WhatIfPath;
use openbudget_core::what_if::WhatIfPoint;
use openbudget_core::what_if::WhatIfScenario;
use openbudget_core::what_if::forecast_scenarios;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::currency_symbol_for_code;
use openbudget_money::format_minor_for_code;
use serde_json::Value;
use serde_json::json;
use std::fmt::Write;

use super::Call;
use super::clip;
use super::entity_arg;
use super::s_opt;
use crate::api::codec::ApiError;
use crate::api::guide::jurisdiction::entity_today;
use crate::api::planning::what_if_baseline;
use crate::api::state::RoleLevel;

const DEFAULT_MONTHS: u32 = 60;

const DATED_CASH: &str =
	"Month ends can hide a shortfall before payday. Use forecast_project for dated payments.";
const ASSUMPTIONS: &str = "Investment returns are assumptions, not predictions, and can be negative. \
	Cash earns nothing here and inflation is left out.";
const DEBTS_HELD: &str = "Debts are held at today's balance: their payments already count as spending.";
const DISCLAIMER: &str = "Guidance to help the person think, not regulated financial advice. \
	Do not recommend a specific investment or product.";

fn whole(args: &Value, key: &str) -> Result<Option<i64>, ApiError> {
	match args.get(key) {
		None | Some(Value::Null) => Ok(None),
		Some(value) => value
			.as_i64()
			.map(Some)
			.ok_or_else(|| ApiError::validation(format!("{key} must be a whole number."))),
	}
}

pub(super) async fn run(call: &Call<'_>, args: &Value) -> Result<Value, ApiError> {
	let id = entity_arg(args)?;
	let (entity, _) = call.state.require_entity(call.user, id, RoleLevel::Viewer).await?;
	let months = match whole(args, "months")? {
		None => DEFAULT_MONTHS,
		Some(months) => u32::try_from(months).unwrap_or(0),
	};
	let scenarios: Vec<WhatIfScenario> = serde_json::from_value(args["scenarios"].clone())
		.map_err(|error| ApiError::validation(format!("scenarios are not valid: {error}")))?;
	let (baseline, mut notes) = what_if_baseline(
		call.state,
		&entity,
		whole(args, "cashMinor")?,
		whole(args, "monthlyIncomeMinor")?,
	)
	.await?;
	let forecast = forecast_scenarios(&baseline, &scenarios, months).map_err(ApiError::validation)?;

	notes.insert(0, DATED_CASH.to_owned());
	if baseline.debt_minor > 0 {
		notes.push(DEBTS_HELD.to_owned());
	}
	notes.push(ASSUMPTIONS.to_owned());
	let title = clip(&s_opt(args, "title").map_or_else(
		|| {
			let labels: Vec<&str> = forecast.scenarios.iter().map(|s| s.label.as_str()).collect();
			format!("What if: {}", labels.join(" or "))
		},
		str::to_owned,
	));
	let currency = entity.base_currency_code.as_str();
	let today_end = *forecast.today.end();
	let mut out = json!({
		"currencyCode": currency,
		"months": forecast.months,
		"baseline": {
			"cashMinor": baseline.cash_minor,
			"monthlyIncomeMinor": baseline.monthly_income_minor,
			"monthlySpendingMinor": baseline.monthly_spending_minor,
			"monthlySurplusMinor": forecast.monthly_surplus_minor,
			"otherAssetsMinor": baseline.other_assets_minor,
			"debtMinor": baseline.debt_minor,
		},
		"today": summary(&forecast.today, &today_end),
		"scenarios": forecast.scenarios.iter().map(|path| summary(path, &today_end)).collect::<Vec<_>>(),
		"yearly": yearly(&forecast),
		"notes": notes,
		"disclaimer": DISCLAIMER,
	});
	let start = entity_today(&entity.time_zone, Utc::now());
	let (document, data) = view(&forecast, &title, currency, start);
	call.show(&mut out, Some(id), &title, document, data).await?;
	let ends: Vec<String> = std::iter::once(&forecast.today)
		.chain(&forecast.scenarios)
		.map(|path| {
			format!(
				"{} {}",
				path.label,
				format_minor_for_code(path.end().net_worth_minor, currency)
			)
		})
		.collect();
	out["summaryText"] = json!(format!(
		"Net worth after {} month(s): {}. View: {}",
		forecast.months,
		ends.join("; "),
		out["url"].as_str().unwrap_or_default(),
	));
	Ok(out)
}

fn summary(path: &WhatIfPath, today: &WhatIfPoint) -> Value {
	let end = path.end();
	let mut out = json!({
		"label": path.label,
		"endCashMinor": end.cash_minor,
		"endInvestedMinor": end.invested_minor,
		"endNetWorthMinor": end.net_worth_minor,
		"netWorthDifferenceMinor": end.net_worth_minor - today.net_worth_minor,
		"lowestCashMinor": path.lowest_cash_minor(),
	});
	if let Some(month) = path.first_month_cash_below_zero() {
		out["firstMonthCashBelowZero"] = json!(month);
	}
	out
}

/// Net worth every twelve months, so the model can talk about years without
/// reading every month.
fn yearly(forecast: &ScenarioForecast) -> Vec<Value> {
	(12..=forecast.months)
		.step_by(12)
		.map(|month| {
			let at = |path: &WhatIfPath| path.points[month as usize].net_worth_minor;
			json!({
				"month": month,
				"todayNetWorthMinor": at(&forecast.today),
				"scenarioNetWorthMinor": forecast.scenarios.iter().map(at).collect::<Vec<_>>(),
			})
		})
		.collect()
}

/// Every month up to three years, then every quarter up to ten, then every
/// year, always with the last month.
fn sampled(months: u32) -> Vec<u32> {
	let step = match months {
		0..=36 => 1,
		37..=120 => 3,
		_ => 12,
	};
	let mut picks: Vec<u32> = (0..=months).step_by(step).collect();
	if picks.last() != Some(&months) {
		picks.push(months);
	}
	picks
}

fn month_label(start: NaiveDate, month: u32) -> String {
	if month == 0 {
		return "Now".to_owned();
	}
	const NAMES: [&str; 12] = [
		"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
	];
	let index = start.month0() + month;
	let year = i64::from(start.year()) + i64::from(index / 12);
	format!("{} '{:02}", NAMES[(index % 12) as usize], year.rem_euclid(100))
}

fn horizon(months: u32) -> String {
	match (months % 12, months / 12) {
		(0, 1) => "year".to_owned(),
		(0, years) => format!("{years} years"),
		_ if months == 1 => "month".to_owned(),
		_ => format!("{months} months"),
	}
}

/// Whole units of `minor`, to the nearest: they read better over years, and
/// the gap between paths is far larger than a penny.
pub(super) fn whole_units(minor: i64, currency: &str) -> i64 {
	let unit = 10_i64.pow(u32::from(currency_decimals_for_code(currency)));
	let half = unit / 2;
	(minor + if minor < 0 { -half } else { half }) / unit
}

/// The view of `forecast`: net worth and cash on today's path against each
/// scenario. `start` is this month, for the labels.
fn view(forecast: &ScenarioForecast, title: &str, currency: &str, start: NaiveDate) -> (String, Value) {
	let picks = sampled(forecast.months);
	let series = |path: &WhatIfPath, of: fn(&WhatIfPoint) -> i64| -> Vec<i64> {
		picks
			.iter()
			.map(|month| whole_units(of(&path.points[*month as usize]), currency))
			.collect()
	};
	let worth: fn(&WhatIfPoint) -> i64 = |point| point.net_worth_minor;
	let cash: fn(&WhatIfPoint) -> i64 = |point| point.cash_minor;
	let runs_out = |path: &WhatIfPath| path.first_month_cash_below_zero().unwrap_or(0);

	let mut data = json!({
		"title": title,
		"currency": currency,
		"labels": picks.iter().map(|month| month_label(start, *month)).collect::<Vec<_>>(),
		"names": forecast.scenarios.iter().map(|path| path.label.as_str()).collect::<Vec<_>>(),
		"horizon": horizon(forecast.months),
		"todayWorth": series(&forecast.today, worth),
		"todayCash": series(&forecast.today, cash),
		"runsOut": forecast.scenarios.iter().map(runs_out).collect::<Vec<_>>(),
		"todayRunsOut": runs_out(&forecast.today),
	});
	let symbol = currency_symbol_for_code(currency);
	let last = |name: &str| format!("get({name}, len({name}) - 1)");
	let (mut stats, mut worth_lines, mut cash_lines, mut warnings) =
		(String::new(), String::new(), String::new(), String::new());
	for (i, path) in forecast.scenarios.iter().enumerate() {
		data[format!("worth{i}")] = json!(series(path, worth));
		data[format!("cash{i}")] = json!(series(path, cash));
		let (end, today) = (last(&format!("worth{i}")), last("todayWorth"));
		writeln!(
			stats,
			"<Stat label={{names[{i}]}} value={{{end}}} delta={{{end} - {today}}} format=\"money\" symbol=\"{symbol}\" />"
		)
		.expect("writing to a string");
		writeln!(worth_lines, "  <Series name={{names[{i}]}} values={{worth{i}}} />").expect("writing to a string");
		writeln!(cash_lines, "  <Series name={{names[{i}]}} values={{cash{i}}} />").expect("writing to a string");
		write!(
			warnings,
			"<Show when={{runsOut[{i}] > 0}}>\n\n<Callout kind=\"warning\">\n\n\
			 With {{names[{i}]}}, cash runs out in month {{runsOut[{i}]}}.\n\n\
			 </Callout>\n\n</Show>\n\n"
		)
		.expect("writing to a string");
	}
	let today = last("todayWorth");
	// Content on lines of its own is Markdown, which wraps.
	let document = format!(
		r#"# {{title}}

Over the next {{horizon}}, compared with carrying on as you are. Amounts in {{currency}}. These monthly totals can hide a shortfall before payday. Use Projects to check exact payment dates.

<Row equal>

<Stat label="Net worth, as you are" value={{{today}}} format="money" symbol="{symbol}" />
{stats}
</Row>

<Chart type="line" title="Net worth" labels={{labels}} format="money" symbol="{symbol}">
  <Series name="As you are" values={{todayWorth}} />
{worth_lines}</Chart>

<Chart type="line" title="Cash" labels={{labels}} format="money" symbol="{symbol}">
  <Series name="As you are" values={{todayCash}} />
{cash_lines}</Chart>

{warnings}<Show when={{todayRunsOut > 0}}>

<Callout kind="warning">

As you are, cash runs out in month {{todayRunsOut}}.

</Callout>

</Show>

<Callout kind="note" title="How this is worked out">

Income and spending stay at the average of the last three complete months, unless another figure was given. Amounts are what lands in or leaves your account, so a bonus or raise is after tax. Debts stay at today's balance. Investment returns are assumptions, not predictions, and can be negative. Cash earns nothing here and inflation is left out. This is guidance, not financial advice.

</Callout>
"#
	);
	(document, data)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn long_forecasts_are_sampled_and_always_end_on_the_last_month() {
		assert_eq!(sampled(3), [0, 1, 2, 3]);
		assert_eq!(sampled(36).len(), 37);
		assert_eq!(sampled(38), [0, 3, 6, 9, 12, 15, 18, 21, 24, 27, 30, 33, 36, 38]);
		assert_eq!(sampled(125).last(), Some(&125));
		assert_eq!(sampled(600).len(), 51);
	}

	#[test]
	fn labels_roll_over_the_year() {
		let start = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
		assert_eq!(month_label(start, 0), "Now");
		assert_eq!(month_label(start, 1), "Jan '27");
		assert_eq!(month_label(start, 12), "Dec '27");
		assert_eq!(month_label(start, 1200 / 2), "Dec '76");
	}

	#[test]
	fn whole_units_follow_the_currency_and_round_to_the_nearest() {
		assert_eq!(whole_units(12_350, "GBP"), 124);
		assert_eq!(whole_units(-12_350, "GBP"), -124);
		assert_eq!(whole_units(12_349, "GBP"), 123);
		assert_eq!(whole_units(12_350, "JPY"), 12_350);
		assert_eq!(whole_units(12_350, "KWD"), 12);
	}

	#[test]
	fn horizons_read_as_words() {
		assert_eq!(horizon(1), "month");
		assert_eq!(horizon(12), "year");
		assert_eq!(horizon(60), "5 years");
		assert_eq!(horizon(18), "18 months");
	}
}
