//! Ports of `unit/tax/tax_entry_builder_test.dart` and
//! `unit/tax/tax_fx_rates_test.dart`: pure functions, no database.

use chrono::Duration;
use chrono::NaiveDate;
use openbudget_db::Id;

use super::super::fx::Rates;
use super::super::fx::Request;
use super::super::lines::SourceLine;
use super::super::lines::build;
use super::super::lines::requests;
use super::super::midnight;
use super::date;

// ---- Entry builder ----

const START: (i32, u32, u32) = (2026, 4, 6);
const END: (i32, u32, u32) = (2027, 4, 6);

fn start() -> NaiveDate {
	date(START.0, START.1, START.2)
}

fn end() -> NaiveDate {
	date(END.0, END.1, END.2)
}

fn id(suffix: u64) -> Id<openbudget_db::TransactionLine> {
	Id::from_uuid(uuid::Uuid::parse_str(&format!("00000000-0000-4000-8000-{suffix:012}")).unwrap())
}

fn source(n: u64) -> SourceLine {
	SourceLine {
		id: id(n),
		date: date(2026, 5, 10),
		description: "Transaction".into(),
		currency_code: "GBP".into(),
		amount_minor: -10000,
		sales_tax_minor: None,
		business_use_percent: None,
		tax_category_code: None,
		envelope_tax_category_code: None,
		is_transfer: false,
		envelope_name: None,
		payee_name: None,
	}
}

fn coded(n: u64, amount: i64) -> SourceLine {
	SourceLine {
		amount_minor: amount,
		tax_category_code: Some("gb.ind.self_employment".into()),
		..source(n)
	}
}

fn rates(with_gbp: bool) -> Rates {
	let fetched = midnight(date(2026, 5, 9)) + Duration::hours(2);
	let mut rows = vec![("USD", date(2026, 5, 9), "1", fetched)];
	if with_gbp {
		rows.push(("GBP", date(2026, 5, 9), "0.8", fetched));
	}
	Rates::from_rows(&rows)
}

#[test]
fn each_line_of_a_split_transaction_gets_one_entry() {
	let built = build(
		&[coded(1, -4000), coded(2, -6000)],
		start(),
		end(),
		&rates(true),
		"GBP",
	)
	.unwrap();
	assert_eq!(
		built
			.entries
			.iter()
			.map(|e| e.amount_minor)
			.collect::<Vec<_>>(),
		[4000, 6000]
	);
	assert_eq!(
		built
			.entries
			.iter()
			.map(|e| e.source_id.clone().unwrap())
			.collect::<Vec<_>>(),
		[id(1).to_string(), id(2).to_string()]
	);
	assert_eq!(built.uncategorized_count, 0);
}

#[test]
fn the_line_category_wins_over_the_envelope_default() {
	let line = SourceLine {
		envelope_tax_category_code: Some("gb.ind.self_employment".into()),
		tax_category_code: Some("gb.ind.employment".into()),
		..source(1)
	};
	let built = build(&[line], start(), end(), &rates(true), "GBP").unwrap();
	assert_eq!(built.entries[0].category_code, "gb.ind.employment");
}

#[test]
fn the_envelope_default_applies_when_the_line_has_no_code() {
	let line = SourceLine {
		envelope_tax_category_code: Some("gb.ind.self_employment".into()),
		..source(1)
	};
	let built = build(&[line], start(), end(), &rates(true), "GBP").unwrap();
	assert_eq!(built.entries[0].category_code, "gb.ind.self_employment");
}

#[test]
fn a_line_with_no_code_on_either_side_only_moves_a_counter() {
	let built = build(&[source(1)], start(), end(), &rates(true), "GBP").unwrap();
	assert!(built.entries.is_empty());
	assert_eq!(built.uncategorized_count, 1);
}

#[test]
fn a_transfer_leg_is_outside_tax_and_asks_for_no_rate() {
	let leg = SourceLine {
		is_transfer: true,
		..coded(1, -10000)
	};
	let built = build(&[leg.clone()], start(), end(), &rates(true), "GBP").unwrap();
	assert!(built.entries.is_empty());
	assert_eq!(built.uncategorized_count, 0);
	let usd_leg = SourceLine {
		currency_code: "USD".into(),
		..leg
	};
	assert!(requests(&[&usd_leg], start(), end(), "GBP").is_empty());
}

#[test]
fn a_line_outside_the_year_is_skipped_before_all_counters() {
	let lines = [
		SourceLine {
			date: start() - Duration::days(1),
			..source(1)
		},
		SourceLine {
			date: end(),
			..source(2)
		},
		SourceLine {
			date: start(),
			..coded(3, -10000)
		},
		SourceLine {
			date: end() - Duration::days(1),
			..coded(4, -10000)
		},
	];
	let built = build(&lines, start(), end(), &rates(true), "GBP").unwrap();
	assert_eq!(built.entries.len(), 2);
	assert_eq!(built.uncategorized_count, 0);
	assert_eq!(
		built.entries.iter().map(|e| e.date).collect::<Vec<_>>(),
		[start(), end() - Duration::days(1)]
	);
}

#[test]
fn business_use_and_sales_tax_pass_through_exactly() {
	let line = SourceLine {
		business_use_percent: Some(50),
		sales_tax_minor: Some(-2000),
		description: "Mixed-use receipt".into(),
		..coded(1, -12345)
	};
	let built = build(&[line], start(), end(), &rates(true), "GBP").unwrap();
	let entry = &built.entries[0];
	assert_eq!(entry.amount_minor, 12345);
	assert_eq!(entry.business_use_percent, 50);
	assert_eq!(entry.sales_tax_minor, 2000);
	assert_eq!(entry.allowable_minor(), 5172);
	assert_eq!(entry.note.as_deref(), Some("Mixed-use receipt"));
}

#[test]
fn a_line_in_another_currency_is_converted_once() {
	let usd = SourceLine {
		currency_code: "USD".into(),
		..coded(1, -12500)
	};
	let built = build(&[usd, coded(2, -8000)], start(), end(), &rates(true), "GBP").unwrap();
	assert_eq!(
		built
			.entries
			.iter()
			.map(|e| e.amount_minor)
			.collect::<Vec<_>>(),
		[10000, 8000]
	);
	assert_eq!(built.converted_count, 1);
}

#[test]
fn sales_tax_in_another_currency_is_converted_once() {
	let usd = SourceLine {
		currency_code: "USD".into(),
		sales_tax_minor: Some(-2500),
		..coded(1, -12500)
	};
	let built = build(&[usd], start(), end(), &rates(true), "GBP").unwrap();
	assert_eq!(built.entries[0].amount_minor, 10000);
	assert_eq!(built.entries[0].sales_tax_minor, 2000);
}

#[test]
fn a_request_with_no_rate_fails_explicitly() {
	let usd = SourceLine {
		currency_code: "USD".into(),
		..coded(1, -10000)
	};
	let error = build(&[usd], start(), end(), &rates(false), "GBP").unwrap_err();
	assert_eq!(error.code, "FxRateUnavailableException");
}

// ---- FX rates ----

fn on() -> NaiveDate {
	date(2026, 1, 15)
}

fn table(rows: &[(&str, NaiveDate, &str)]) -> Rates {
	let rows = rows
		.iter()
		.map(|(code, day, rate)| (*code, *day, *rate, midnight(*day) + Duration::hours(2)))
		.collect::<Vec<_>>();
	Rates::from_rows(&rows)
}

fn request(from: &str, to: &str, day: NaiveDate) -> Request {
	Request {
		from: from.into(),
		to: to.into(),
		date: day,
	}
}

#[test]
fn matching_codes_need_no_stored_rate() {
	assert_eq!(
		table(&[]).convert(12345, "GBP", "GBP", on()).unwrap(),
		12345
	);
}

#[test]
fn both_directions_use_an_exact_cross_rate() {
	let rates = table(&[
		("USD", date(2026, 1, 14), "1"),
		("GBP", date(2026, 1, 14), "0.8"),
	]);
	assert_eq!(rates.convert(10000, "USD", "GBP", on()).unwrap(), 8000);
	assert_eq!(rates.convert(8000, "GBP", "USD", on()).unwrap(), 10000);
}

#[test]
fn yen_with_no_minor_unit_rescales_exactly() {
	let rates = table(&[
		("JPY", date(2026, 1, 14), "150"),
		("GBP", date(2026, 1, 14), "0.8"),
	]);
	assert_eq!(rates.convert(15000, "JPY", "GBP", on()).unwrap(), 8000);
	assert_eq!(rates.convert(8000, "GBP", "JPY", on()).unwrap(), 15000);
}

#[test]
fn three_decimal_dinar_rounds_once() {
	let rates = table(&[
		("KWD", date(2026, 1, 14), "0.307"),
		("GBP", date(2026, 1, 14), "0.8"),
	]);
	assert_eq!(rates.convert(10000, "KWD", "GBP", on()).unwrap(), 2606);
}

#[test]
fn a_newer_row_inside_the_window_wins() {
	let rates = table(&[
		("USD", date(2026, 1, 10), "1"),
		("GBP", date(2026, 1, 10), "0.8"),
		("GBP", date(2026, 1, 14), "0.9"),
	]);
	assert_eq!(rates.convert(10000, "USD", "GBP", on()).unwrap(), 9000);
}

#[test]
fn a_row_exactly_seven_days_old_is_outside_the_window() {
	let rates = table(&[
		("USD", date(2026, 1, 8), "1"),
		("GBP", date(2026, 1, 8), "0.8"),
	]);
	let wanted = request("USD", "GBP", on());
	assert_eq!(
		rates.missing(std::slice::from_ref(&wanted)).unwrap(),
		[wanted]
	);
}

#[test]
fn a_future_only_row_never_invents_a_quote() {
	let rates = table(&[
		("USD", date(2026, 1, 16), "1"),
		("GBP", date(2026, 1, 16), "0.8"),
	]);
	let wanted = request("USD", "GBP", on());
	assert_eq!(
		rates.missing(std::slice::from_ref(&wanted)).unwrap(),
		[wanted]
	);
	let error = rates.convert(10000, "USD", "GBP", on()).unwrap_err();
	assert_eq!(error.code, "FxRateUnavailableException");
	assert!(error.message.ends_with("on 2026-01-15T00:00:00.000Z."));
}

#[test]
fn one_missing_side_never_becomes_one_to_one() {
	let rates = table(&[("GBP", date(2026, 1, 14), "0.8")]);
	let wanted = request("USD", "GBP", on());
	assert_eq!(
		rates.missing(std::slice::from_ref(&wanted)).unwrap(),
		[wanted]
	);
}

#[test]
fn a_stored_zero_rate_is_ignored() {
	let rates = table(&[
		("USD", date(2026, 1, 14), "0"),
		("GBP", date(2026, 1, 14), "0.8"),
	]);
	let wanted = request("USD", "GBP", on());
	assert_eq!(
		rates.missing(std::slice::from_ref(&wanted)).unwrap(),
		[wanted]
	);
}

#[test]
fn repeated_requests_are_reported_missing_once() {
	let requests = [
		request("USD", "GBP", on()),
		request("USD", "GBP", on()),
		request("EUR", "GBP", on()),
		request("USD", "GBP", date(2026, 1, 16)),
		request("GBP", "GBP", on()),
	];
	assert_eq!(table(&[]).missing(&requests).unwrap().len(), 3);
}

#[test]
fn an_unknown_currency_is_refused_rather_than_guessed() {
	let error = table(&[])
		.missing(&[request("XXQ", "GBP", on())])
		.unwrap_err();
	assert!(
		error
			.message
			.contains("does not know the minor unit of XXQ")
	);
}
