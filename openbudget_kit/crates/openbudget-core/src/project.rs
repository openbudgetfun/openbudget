//! Dated project cashflow forecasting and shortfall detection in private drafts.
//!
//! Civil dates, integer minor units, no ledger access or implicit income.
//! Limits keep expanded reports bounded and all totals exactly representable
//! in JavaScript / WASM clients. Interest uses an `i128` intermediate.

pub mod purchase;

use std::collections::BTreeMap;
use std::fmt;

use chrono::Datelike;
use chrono::NaiveDate;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

pub const KINDS: &[&str] = &["income", "cost", "deposit", "refund", "stage"];
pub const MAX_MONEY: i64 = 1_000_000_000_000;
pub const MAX_FLOWS: usize = 60;
pub const MAX_OCCURRENCES: usize = 120;
const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

/// Validation or bounds error produced while computing a project forecast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectError(pub String);

impl ProjectError {
	#[must_use]
	pub fn message(&self) -> &str {
		&self.0
	}
}

impl fmt::Display for ProjectError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

impl std::error::Error for ProjectError {}

#[derive(Clone)]
struct FlowOccurrence {
	date: String,
	phase: String,
	label: String,
	delta: i64,
	optional: bool,
	stage: bool,
}

fn err(msg: impl Into<String>) -> ProjectError {
	ProjectError(msg.into())
}

fn parse_date(value: Option<&Value>) -> Result<NaiveDate, ProjectError> {
	if let Some(Value::String(s)) = value {
		let bytes = s.as_bytes();
		if bytes.len() == 10
			&& bytes[0] == b'2'
			&& bytes[1] == b'0'
			&& bytes[2].is_ascii_digit()
			&& bytes[3].is_ascii_digit()
			&& bytes[4] == b'-'
			&& bytes[5].is_ascii_digit()
			&& bytes[6].is_ascii_digit()
			&& bytes[7] == b'-'
			&& bytes[8].is_ascii_digit()
			&& bytes[9].is_ascii_digit()
			&& let Ok(day) = NaiveDate::parse_from_str(s, "%Y-%m-%d")
			&& day.format("%Y-%m-%d").to_string() == *s
		{
			return Ok(day);
		}
	}
	Err(err("Use a real YYYY-MM-DD date in 2000–2099."))
}

fn parse_int(value: Option<&Value>, min: i64, max: i64) -> Result<i64, ProjectError> {
	if let Some(Value::Number(n)) = value
		&& let Some(v) = n.as_i64()
		&& v >= min
		&& v <= max
	{
		return Ok(v);
	}
	Err(err(format!(
		"Expected a whole number between {min} and {max}."
	)))
}

fn parse_label(value: Option<&Value>) -> Result<String, ProjectError> {
	if let Some(Value::String(s)) = value
		&& !s.trim().is_empty()
		&& s.chars().count() <= 60
		&& !s.chars().any(|c| (c as u32) < 0x20)
	{
		return Ok(s.clone());
	}
	Err(err("Use a name of 1–60 characters."))
}

fn parse_object<'a>(
	value: Option<&'a Value>,
	allowed_keys: &[&str],
) -> Result<&'a Map<String, Value>, ProjectError> {
	if let Some(Value::Object(map)) = value
		&& map.keys().all(|k| allowed_keys.contains(&k.as_str()))
	{
		return Ok(map);
	}
	Err(err("Unexpected project fields."))
}

const fn days_in_month(year: i32, month: u32) -> u32 {
	match month {
		1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
		4 | 6 | 9 | 11 => 30,
		2 => {
			if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
				29
			} else {
				28
			}
		}
		_ => 30,
	}
}

fn run_path<'a>(
	items: impl Iterator<Item = &'a FlowOccurrence>,
	opening: i64,
	buffer: i64,
	start_iso: &str,
) -> Value {
	// Conservative within a day: money owed must clear before receipts.
	let mut ordered: Vec<&FlowOccurrence> = items.collect();
	ordered.sort_by(|a, b| {
		a.date
			.cmp(&b.date)
			.then_with(|| a.delta.cmp(&b.delta))
			.then_with(|| a.label.cmp(&b.label))
	});

	let mut balance = opening;
	let mut low = opening;
	let mut date = start_iso.to_owned();
	let mut breach = if opening < buffer {
		Some(start_iso.to_owned())
	} else {
		None
	};
	let mut rows = Vec::with_capacity(ordered.len());
	let mut closes = BTreeMap::<String, i64>::new();

	for f in ordered {
		balance += f.delta;
		if balance < low {
			low = balance;
			date = f.date.clone();
		}
		if balance < buffer && breach.is_none() {
			breach = Some(f.date.clone());
		}
		closes.insert(f.date[..7].to_owned(), balance);
		rows.push(json!({
			"date": f.date,
			"phase": f.phase,
			"label": f.label,
			"deltaMinor": f.delta,
			"cashMinor": balance,
		}));
	}

	let mut out = Map::new();
	out.insert("lowMinor".to_owned(), json!(low));
	out.insert("lowDate".to_owned(), json!(date));
	out.insert("gapMinor".to_owned(), json!((buffer - low).max(0)));
	if let Some(b) = breach {
		out.insert("firstBreach".to_owned(), json!(b));
	}
	out.insert("endMinor".to_owned(), json!(balance));
	out.insert("closes".to_owned(), json!(closes));
	out.insert("rows".to_owned(), Value::Array(rows));
	Value::Object(out)
}

/// Validates `plan` against `currency` and computes the baseline, staged,
/// optional cash-now, and optional deferred-payoff cashflow paths.
pub fn calculate(plan: &Value, currency: &str) -> Result<Value, ProjectError> {
	calculate_inner(plan, currency, false)
}

fn calculate_inner(plan: &Value, currency: &str, standalone: bool) -> Result<Value, ProjectError> {
	let plan_obj = parse_object(
		Some(plan),
		&[
			"title",
			"scenario",
			"currency",
			"start",
			"openingMinor",
			"bufferMinor",
			"flows",
			"deferred",
		],
	)?;
	parse_label(plan_obj.get("title"))?;
	parse_label(plan_obj.get("scenario"))?;
	if plan_obj.get("currency").and_then(Value::as_str) != Some(currency) {
		return Err(err("Use the budget currency."));
	}
	let start = parse_date(plan_obj.get("start"))?;
	let start_iso = start.format("%Y-%m-%d").to_string();
	let opening = parse_int(plan_obj.get("openingMinor"), -MAX_MONEY, MAX_MONEY)?;
	let buffer = parse_int(plan_obj.get("bufferMinor"), 0, MAX_MONEY)?;

	let raw_flows = plan_obj
		.get("flows")
		.and_then(Value::as_array)
		.filter(|arr| (standalone || !arr.is_empty()) && arr.len() <= MAX_FLOWS)
		.ok_or_else(|| err("Add 1–60 dated items."))?;

	let mut flows = Vec::new();
	for row in raw_flows {
		let item = parse_object(
			Some(row),
			&[
				"phase",
				"label",
				"date",
				"kind",
				"amountMinor",
				"months",
				"optional",
			],
		)?;
		let first = parse_date(item.get("date"))?;
		let amount = parse_int(item.get("amountMinor"), 1, MAX_MONEY)?;
		let kind = item.get("kind").and_then(Value::as_str);
		let optional = item.get("optional").and_then(Value::as_bool);
		let count = parse_int(item.get("months"), 1, 60)? as usize;

		let (Some(kind), Some(optional)) = (kind, optional) else {
			return Err(err(
				"Check the item type and start date. Use at most 120 payments from opening onwards.",
			));
		};
		if first < start || !KINDS.contains(&kind) || flows.len() + count > MAX_OCCURRENCES {
			return Err(err(
				"Check the item type and start date. Use at most 120 payments from opening onwards.",
			));
		}

		let phase = parse_label(item.get("phase"))?;
		let label = parse_label(item.get("label"))?;
		let delta = if kind == "income" || kind == "refund" {
			amount
		} else {
			-amount
		};
		let stage = kind == "stage";

		for i in 0..count {
			// Anchor each month to the original day, even after February.
			let total_months = (first.year() * 12 + first.month0() as i32) + i as i32;
			let year = total_months / 12;
			let month = (total_months % 12) as u32 + 1;
			if year > 2099 {
				return Err(err("Dates must end before 2100."));
			}
			let day = first.day().min(days_in_month(year, month));
			let anchored = NaiveDate::from_ymd_opt(year, month, day)
				.ok_or_else(|| err("Dates must end before 2100."))?;
			flows.push(FlowOccurrence {
				date: anchored.format("%Y-%m-%d").to_string(),
				phase: phase.clone(),
				label: label.clone(),
				delta,
				optional,
				stage,
			});
		}
	}

	let mut result = Map::new();
	result.insert(
		"baseline".to_owned(),
		run_path(
			flows.iter().filter(|f| !f.optional),
			opening,
			buffer,
			&start_iso,
		),
	);
	result.insert(
		"staged".to_owned(),
		run_path(flows.iter(), opening, buffer, &start_iso),
	);

	let mut stages: Vec<&FlowOccurrence> = flows.iter().filter(|f| f.stage).collect();
	stages.sort_by(|a, b| a.date.cmp(&b.date));

	let empty_terms = Map::new();
	let terms = match plan_obj.get("deferred") {
		Some(v) => parse_object(Some(v), &["due", "clear", "feeMinor", "lateBps"])?,
		None => &empty_terms,
	};

	if stages.is_empty() {
		if !terms.is_empty() {
			return Err(err("Add a stage payment before modelling deferral."));
		}
		return Ok(Value::Object(result));
	}

	let principal: i64 = stages.iter().map(|f| -f.delta).sum();
	let rest: Vec<&FlowOccurrence> = flows.iter().filter(|f| !f.stage).collect();
	let purchase = |date: &str, label: &str, cost: i64| -> Value {
		let extra = FlowOccurrence {
			date: date.to_owned(),
			phase: "Purchase".to_owned(),
			label: label.to_owned(),
			delta: -cost,
			optional: false,
			stage: false,
		};
		run_path(
			rest.iter().copied().chain(std::iter::once(&extra)),
			opening,
			buffer,
			&start_iso,
		)
	};

	let first_iso = &stages[0].date;
	let first_date = NaiveDate::parse_from_str(first_iso, "%Y-%m-%d")
		.map_err(|_| err("Use a real YYYY-MM-DD date in 2000–2099."))?;
	result.insert("cash".to_owned(), purchase(first_iso, "Pay in full", principal));

	let due = if terms.contains_key("due") {
		Some(parse_date(terms.get("due"))?)
	} else {
		None
	};
	let clear = if terms.contains_key("clear") {
		Some(parse_date(terms.get("clear"))?)
	} else {
		None
	};
	let fee = if terms.contains_key("feeMinor") {
		Some(parse_int(terms.get("feeMinor"), 0, MAX_MONEY)?)
	} else {
		None
	};
	let rate = if terms.contains_key("lateBps") {
		Some(parse_int(terms.get("lateBps"), 0, 100_000)?)
	} else {
		None
	};

	if due.is_some_and(|d| d < first_date) || clear.is_some_and(|c| c < first_date) {
		return Err(err("Payment terms cannot precede the first stage."));
	}

	let (Some(due), Some(clear), Some(fee), Some(rate)) = (due, clear, fee, rate) else {
		result.insert(
			"warning".to_owned(),
			json!(
				"Deferred estimate unavailable. Enter due and clearing dates, fee and annual late rate, including explicit zeros."
			),
		);
		return Ok(Value::Object(result));
	};

	let late = (clear - due).num_days().max(0);
	// One payoff, flat fee and simple ACT/365 late interest on principal.
	let divisor = 3_650_000_i128;
	let interest = (((i128::from(principal) * (i128::from(rate) * i128::from(late)))
		+ (divisor >> 1))
		/ divisor) as i64;
	let total = principal + fee + interest;
	// Reserve room for opening cash, all other flows and the buffer.
	if total > MAX_SAFE_INTEGER - ((MAX_OCCURRENCES as i64 + 2) * MAX_MONEY) {
		return Err(err("Payoff exceeds the supported range."));
	}

	let clear_iso = clear.format("%Y-%m-%d").to_string();
	let mut deferred_val = purchase(&clear_iso, "Payoff including fee and interest", total);
	if let Some(obj) = deferred_val.as_object_mut() {
		obj.insert("lateDays".to_owned(), json!(late));
		obj.insert("interestMinor".to_owned(), json!(interest));
		obj.insert("payoffMinor".to_owned(), json!(total));
	}
	result.insert("deferred".to_owned(), deferred_val);
	result.insert(
		"warning".to_owned(),
		json!(format!(
			"Unverified terms. {late} days late. Simple late interest only. No credit or returns assumed."
		)),
	);

	Ok(Value::Object(result))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn flow(date: &str, kind: &str, amount: i64, optional: bool, months: i64) -> Value {
		json!({
			"phase": "Move",
			"label": kind,
			"date": format!("2027-{date}"),
			"kind": kind,
			"amountMinor": amount,
			"months": months,
			"optional": optional,
		})
	}

	fn run(flows: Vec<Value>, terms: Option<Value>, buffer: i64) -> Result<Value, ProjectError> {
		let mut plan = json!({
			"title": "Move",
			"currency": "GBP",
			"scenario": "Overlap",
			"start": "2027-01-01",
			"openingMinor": 230_000,
			"bufferMinor": buffer,
			"flows": flows,
		});
		if let Some(t) = terms {
			plan.as_object_mut()
				.unwrap()
				.insert("deferred".to_owned(), t);
		}
		calculate(&plan, "GBP")
	}

	#[test]
	fn positive_close_does_not_hide_a_gap_before_payday() {
		let result = run(
			vec![
				flow("01-28", "income", 200_000, false, 1),
				flow("01-08", "cost", 85_000, false, 1),
				flow("01-08", "deposit", 98_000, false, 1),
				flow("01-12", "cost", 60_000, true, 1),
				flow("02-05", "refund", 50_000, false, 1),
			],
			None,
			0,
		)
		.unwrap();
		let path = &result["staged"];
		assert_eq!(path["lowMinor"], -13_000);
		assert_eq!(path["lowDate"], "2027-01-12");
		assert_eq!(path["gapMinor"], 13_000);
		assert_eq!(
			path["closes"],
			json!({"2027-01": 187_000, "2027-02": 237_000})
		);
		assert_eq!(result["baseline"]["lowMinor"], 47_000);
	}

	#[test]
	fn monthly_anchors_same_day_outflows_first_buffer_and_first_breach() {
		let result = run(
			vec![
				flow("01-31", "cost", 100_000, false, 3),
				flow("02-28", "income", 120_000, false, 1),
			],
			None,
			60_000,
		)
		.unwrap();
		let p = &result["staged"];
		assert_eq!(p["lowDate"], "2027-02-28");
		assert_eq!(p["gapMinor"], 30_000);
		assert_eq!(p["firstBreach"], "2027-02-28");
		assert_eq!(
			p["rows"].as_array().unwrap().last().unwrap()["date"],
			"2027-03-31"
		);
	}

	#[test]
	fn replaces_stages_once_and_charges_rounded_simple_overdue_interest() {
		let stages = vec![
			flow("01-10", "stage", 60_000, false, 1),
			flow("01-30", "stage", 40_000, false, 1),
		];
		let terms = json!({
			"due": "2027-02-01",
			"clear": "2027-02-11",
			"feeMinor": 500,
			"lateBps": 3650,
		});
		let result = run(stages.clone(), Some(terms.clone()), 0).unwrap();
		let p = &result["deferred"];
		assert_eq!(p["payoffMinor"], 101_500);
		assert_eq!(p["endMinor"], 128_500);
		assert_eq!(p["interestMinor"], 1_000);
		assert_eq!(p["rows"].as_array().unwrap().len(), 1);
		assert_eq!(result["cash"]["lowDate"], "2027-01-10");
		assert_eq!(result["staged"]["lowDate"], "2027-01-30");

		let mut on_time = terms.clone();
		on_time["clear"] = json!("2027-02-01");
		let on_time_res = run(stages.clone(), Some(on_time), 0).unwrap();
		assert_eq!(on_time_res["deferred"]["interestMinor"], 0);

		let partial = run(stages.clone(), Some(json!({ "feeMinor": 0 })), 0).unwrap();
		assert!(partial.get("deferred").is_none());
		assert!(partial["warning"].as_str().unwrap().contains("unavailable"));

		let mut early = terms;
		early["clear"] = json!("2027-01-03");
		assert!(run(stages, Some(early), 0).is_err());
	}

	#[test]
	fn rejects_invalid_or_unbounded_input() {
		let mut float_amount = flow("01-01", "income", 1, false, 1);
		float_amount["amountMinor"] = json!(1.25);
		let mut spoofed = flow("01-01", "cost", 1, false, 1);
		spoofed["userId"] = json!("spoof");

		for bad in [
			flow("02-30", "income", 1, false, 1),
			flow("01-01", "credit", 1, false, 1),
			flow("01-01", "income", -1, false, 1),
			flow("01-01", "cost", 1, false, 61),
			float_amount,
			spoofed,
		] {
			assert!(run(vec![bad], None, 0).is_err());
		}
	}
}
