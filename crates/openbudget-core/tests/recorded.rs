//! Regression cases recorded from the engine this crate replaced, which the
//! port matched on more than 200,000 random tax reports and 260,000 random
//! money calculations. Each line of a fixture is one `{case, expected}` pair.
//!
//! The cases are synthetic. Between them they reach every tax line, band and
//! opportunity that a wider random run reached for each country, year and kind
//! of budget, so a change to any figure shows up here. After a deliberate rule
//! change, check the new figures against the source, then rewrite the fixtures
//! with `RECORD=1 cargo test -p openbudget-core --test recorded` and review the
//! difference.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::PathBuf;

use chrono::NaiveDate;
use openbudget_core::budgeting::EnvelopeMonthAmounts;
use openbudget_core::budgeting::fold_envelope_month_range;
use openbudget_core::budgeting::step_recurrence;
use openbudget_core::invoicing::InvoiceLineInput;
use openbudget_core::invoicing::InvoiceTaxKind;
use openbudget_core::invoicing::InvoiceTaxRounding;
use openbudget_core::invoicing::compute_invoice_totals;
use openbudget_core::invoicing::derive_invoice_status;
use openbudget_core::invoicing::due_invoice_reminder;
use openbudget_core::invoicing::number_floor;
use openbudget_core::ledger::LedgerAccountType;
use openbudget_core::ledger::TrialBalanceEntry;
use openbudget_core::ledger::compute_trial_balance;
use openbudget_core::notices::FeePayment;
use openbudget_core::notices::NoticeKind;
use openbudget_core::notices::NoticeStatus;
use openbudget_core::notices::TrackedNotice;
use openbudget_core::notices::review_fines_and_fees;
use openbudget_core::planning::PayRules;
use openbudget_core::planning::amortise;
use openbudget_core::tax::model::TaxEntry;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_core::tax::model::TaxYear;
use openbudget_core::tax::pack::TaxInput;
use openbudget_core::tax::pack::TaxRulePack;
use openbudget_core::tax::profile::TaxProfile;
use openbudget_core::tax::rules::pack_for;
use serde_json::Value;
use serde_json::json;

/// Runs every case of `name` and reports the first few that differ.
fn check(name: &str, run: fn(&Value) -> Value) {
	let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("tests/fixtures")
		.join(name);
	let recorded = std::fs::read_to_string(&path).unwrap();
	let mut rewritten = String::new();
	let mut wrong = Vec::new();
	for (index, line) in recorded.lines().enumerate() {
		let row: Value = serde_json::from_str(line).unwrap();
		let (case, expected) = (&row["case"], &row["expected"]);
		let actual = run(case);
		if actual != *expected {
			wrong.push(format!(
				"line {}\n  case     {case}\n  expected {expected}\n  actual   {actual}",
				index + 1
			));
		}
		rewritten += &format!("{}\n", json!({"case": case, "expected": actual}));
	}
	if std::env::var_os("RECORD").is_some() {
		std::fs::write(&path, rewritten).unwrap();
		return;
	}
	assert!(
		wrong.is_empty(),
		"{} of {} cases in {name} changed:\n{}",
		wrong.len(),
		recorded.lines().count(),
		wrong[..wrong.len().min(3)].join("\n")
	);
}

fn int(value: &Value) -> i64 {
	value.as_i64().unwrap()
}
fn text(value: &Value) -> &str {
	value.as_str().unwrap()
}
fn day(value: &Value) -> NaiveDate {
	text(value).parse().unwrap()
}
fn rows(value: &Value) -> &[Value] {
	value.as_array().map_or(&[], Vec::as_slice)
}

#[test]
fn tax_reports_match_the_recorded_figures() {
	check("recorded-tax.jsonl", tax);
}

fn tax_input(pack: &dyn TaxRulePack, year: &TaxYear, case: &Value) -> TaxInput {
	TaxInput {
		profile: TaxProfile::from_json_for(
			pack.jurisdiction(),
			case["profile"].as_object().unwrap(),
		)
		.unwrap(),
		year: year.clone(),
		entries: rows(&case["entries"])
			.iter()
			.map(|e| {
				let mut entry = TaxEntry::new(day(&e[0]), int(&e[1]), text(&e[2]));
				entry.business_use_percent = int(&e[3]);
				entry.sales_tax_minor = int(&e[4]);
				entry
			})
			.collect(),
		linked: rows(&case["linked"])
			.iter()
			.map(|linked| tax_input(pack, year, linked))
			.collect(),
	}
}

fn tax(case: &Value) -> Value {
	let country = TaxJurisdiction::from_country_code(text(&case["country"])).unwrap();
	let pack = pack_for(country);
	let year = pack.tax_year(int(&case["year"]) as i32).unwrap();
	let input = tax_input(&*pack, &year, case);
	let report = pack.report(&input).unwrap();
	json!({
		"lines": report
			.lines
			.iter()
			.map(|l| match &l.code {
				Some(code) => json!([code, l.amount_minor]),
				None => json!([l.label, l.amount_minor]),
			})
			.collect::<Vec<_>>(),
		"liabilities": report
			.liabilities
			.iter()
			.map(|l| {
				let bands: Vec<_> = l.bands.iter().map(|b| b.tax_minor).collect();
				json!([l.label, l.amount_minor, bands])
			})
			.collect::<Vec<_>>(),
		"paid": report.already_paid_minor,
		"savings": pack
			.opportunities(&input, &report)
			.iter()
			.map(|o| json!([o.id, o.estimated_saving_minor]))
			.collect::<Vec<_>>(),
		"deadlines": pack
			.deadlines(&year, &input.profile)
			.unwrap()
			.iter()
			.map(|d| json!([d.id, d.due_date.to_string()]))
			.collect::<Vec<_>>(),
	})
}

#[test]
fn money_calculations_match_the_recorded_figures() {
	check("recorded-money.jsonl", money);
}

fn money(case: &Value) -> Value {
	match text(&case["op"]) {
		"fold" => fold(case),
		"invoice" => invoice(case),
		"status" => {
			let stored = match text(&case["stored"]) {
				"issued" if case["sent"] == true => "sent",
				stored => stored,
			};
			let status = derive_invoice_status(
				stored,
				int(&case["total"]),
				int(&case["paid"]),
				day(&case["due"]),
				day(&case["today"]),
			);
			json!(if status == "issued" { "awaitingPayment" } else { status })
		}
		"reminder" => json!(
			due_invoice_reminder(
				day(&case["issue"]),
				day(&case["due"]),
				day(&case["today"]),
				int(&case["sent"]) as usize,
			)
			.map(|step| json!([step.offset_days, step.sent_count_after, step.send]))
		),
		"counter" => json!(number_floor(
			text(&case["prefix"]),
			rows(&case["numbers"]).iter().map(text)
		)),
		"trial" => trial(case),
		"convert" => json!(openbudget_money::convert_minor_units(
			int(&case["amount"]),
			text(&case["rate"]),
			int(&case["from"]) as u8,
			int(&case["to"]) as u8,
		)),
		"recur" => json!(step_recurrence(day(&case["date"]), text(&case["frequency"])).to_string()),
		"loan" => loan(case),
		"fees" => fees(case),
		"pay" => pay(case),
		other => panic!("unknown case {other}"),
	}
}

fn fold(case: &Value) -> Value {
	let envelopes: HashMap<String, BTreeMap<i32, EnvelopeMonthAmounts>> = case["envelopes"]
		.as_object()
		.unwrap()
		.iter()
		.map(|(id, months)| {
			let months = rows(months)
				.iter()
				.map(|m| {
					let amounts = EnvelopeMonthAmounts {
						allocated_minor: int(&m[1]),
						activity_minor: int(&m[2]),
					};
					(int(&m[0]) as i32, amounts)
				})
				.collect();
			(id.clone(), months)
		})
		.collect();
	let flows = rows(&case["flows"])
		.iter()
		.map(|m| (int(&m[0]) as i32, int(&m[1])))
		.collect();
	let (from, to) = (int(&case["from"]) as i32, int(&case["to"]) as i32);
	let range = fold_envelope_month_range(from, to, &envelopes, &flows).unwrap();
	let balances: BTreeMap<_, _> = range.envelopes.iter().collect();
	json!({
		"months": range
			.months
			.iter()
			.map(|(month, t)| json!([
				month,
				t.allocated_minor,
				t.activity_minor,
				t.overspent_last_month_minor,
				t.assigned_in_future_minor,
				t.ready_to_assign_minor,
				t.available_minor,
			]))
			.collect::<Vec<_>>(),
		"envelopes": balances
			.iter()
			.map(|(id, b)| json!([
				id,
				b.carryover_minor,
				b.allocated_minor,
				b.activity_minor,
				b.available_minor,
			]))
			.collect::<Vec<_>>(),
	})
}

fn invoice(case: &Value) -> Value {
	let lines: Vec<_> = rows(&case["lines"])
		.iter()
		.map(|l| InvoiceLineInput {
			quantity_thousandths: int(&l[0]),
			unit_price_minor: int(&l[1]),
			discount_basis_points: int(&l[2]) as i32,
			tax_rate_basis_points: int(&l[3]) as i32,
			tax_kind: InvoiceTaxKind::parse(text(&l[4])),
		})
		.collect();
	let rounding = InvoiceTaxRounding::parse(text(&case["rounding"]));
	let totals = compute_invoice_totals(&lines, case["inclusive"] == true, rounding).unwrap();
	let lines: Vec<_> = totals
		.lines
		.iter()
		.map(|l| [l.net_minor, l.tax_minor, l.gross_minor])
		.collect();
	json!([lines, totals.subtotal_minor, totals.tax_minor, totals.total_minor])
}

fn trial(case: &Value) -> Value {
	let entries: Vec<_> = rows(&case["entries"])
		.iter()
		.map(|e| TrialBalanceEntry {
			account_code: text(&e[0]).to_owned(),
			account_name: String::new(),
			account_type: LedgerAccountType::Asset,
			functional_debit_minor: int(&e[1]),
			functional_credit_minor: int(&e[2]),
		})
		.collect();
	let balance = compute_trial_balance(&entries);
	let rows: Vec<_> = balance
		.rows
		.iter()
		.map(|r| json!([r.account_code, r.debit_minor, r.credit_minor, r.net_minor]))
		.collect();
	json!([
		rows,
		balance.total_debit_minor,
		balance.total_credit_minor,
		balance.is_balanced
	])
}

fn loan(case: &Value) -> Value {
	let term = int(&case["term"]) as usize;
	let rate = int(&case["rate"]);
	let schedule = amortise(
		int(&case["principal"]),
		int(&case["deferred"]),
		term,
		rate,
		case["fix"].as_u64().map_or(term, |months| months as usize),
		case["reset"].as_i64().unwrap_or(rate),
		int(&case["extra"]),
	);
	json!(
		schedule
			.iter()
			.map(|m| [m.payment, m.interest, m.extra, m.balance])
			.collect::<Vec<_>>()
	)
}

fn fees(case: &Value) -> Value {
	let payments: Vec<_> = rows(&case["payments"])
		.iter()
		.map(|p| FeePayment {
			date: day(&p[0]),
			amount_minor: int(&p[1]),
			currency_code: text(&p[2]).to_owned(),
			text: text(&p[3]).to_owned(),
		})
		.collect();
	let notices: Vec<_> = rows(&case["notices"])
		.iter()
		.map(|n| TrackedNotice {
			kind: NoticeKind::parse(text(&n[0])),
			status: NoticeStatus::parse(text(&n[1])),
			currency_code: text(&n[2]).to_owned(),
			full_amount_minor: int(&n[3]),
			paid_minor: n[4].as_i64(),
			issued_on: day(&n[5]),
			paid_on: (!n[6].is_null()).then(|| day(&n[6])),
		})
		.collect();
	json!(
		review_fines_and_fees(&payments, &notices, day(&case["from"]), day(&case["to"]))
			.iter()
			.map(|review| {
				let mut lines: Vec<_> = review
					.lines
					.iter()
					.map(|l| (l.kind.as_camel(), l.count, l.spent_minor, l.saving_up_to_minor))
					.collect();
				lines.sort_unstable();
				json!([
					review.currency_code,
					lines,
					review.spent_minor,
					review.could_have_saved_up_to_minor,
					review.has_saved_minor,
					review.monthly_up_to_minor(3),
				])
			})
			.collect::<Vec<_>>()
	)
}

fn pay(case: &Value) -> Value {
	let country = text(&case["country"]);
	let rules = PayRules {
		country,
		currency: match country {
			"GB" => "GBP",
			"US" => "USD",
			"DE" => "EUR",
			_ => "NGN",
		},
		year: int(&case["year"]) as i32,
		scottish: case["scottish"] == true,
	};
	let pay = rules.estimate(int(&case["gross"]), case["independent"] == true);
	json!({"year": pay.year, "lines": pay.lines, "net": pay.net()})
}
