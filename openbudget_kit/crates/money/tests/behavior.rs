use std::collections::BTreeMap;

use openbudget_money::*;

#[test]
fn parses_exact_amounts_and_rejects_invalid_input() {
	for (text, decimals, expected) in [
		("12.34", 2, 1234),
		("1,200.05", 2, 120005),
		(" 42.5 ", 2, 4250),
		(".5", 2, 50),
		("7.", 0, 7),
		("1.234", 3, 1234),
		("0.00000042", 8, 42),
		("1.2345", 4, 12345),
	] {
		assert_eq!(parse_minor_units(text, decimals), Some(expected), "{text}");
	}
	for text in [
		"", ".", "twelve", "-1", "1.2.3", "12.345", "1e3", "+1", "1\t2",
	] {
		assert_eq!(parse_minor_units(text, 2), None, "{text}");
	}
	assert_eq!(parse_minor_units("1.5", 0), None);
	assert_eq!(parse_money_input("-12.34", 2, false), None);
	assert_eq!(parse_money_input("-12.34", 2, true), Some(-1234));
	assert_eq!(parse_money_input("--12.34", 2, true), None);
	assert_eq!(parse_money_input("-", 2, true), None);
	assert_eq!(money_input_error("  ", 2, false, "invalid"), None);
	assert_eq!(
		money_input_error("12.345", 2, false, "invalid"),
		Some("invalid")
	);
}

#[test]
fn enforces_integer_protocol_bounds_and_formats_extremes() {
	for (text, expected) in [
		("92233720368547758.07", Some(i64::MAX)),
		("92233720368547758.08", None),
		("-92233720368547758.08", Some(i64::MIN)),
		("-92233720368547758.09", None),
		("999999999999999999999999999999", None),
	] {
		assert_eq!(parse_money_input(text, 2, true), expected, "{text}");
	}
	assert_eq!(format_minor_units(i64::MIN, 2), "-92233720368547758.08");
	assert_eq!(
		format_minor_for_code(i64::MIN, "USD"),
		"-$92,233,720,368,547,758.08"
	);
	for decimals in [0, 2, 3, 4, 8] {
		for minor in [i64::MIN, -1250, -1, 0, 1, 123456789, i64::MAX] {
			assert_eq!(
				parse_money_input(&format_minor_units(minor, decimals), decimals, true),
				Some(minor)
			);
		}
	}
}

#[test]
fn supports_currency_metadata_and_fallbacks() {
	assert!(CURRENCIES.len() > 160);
	for (code, symbol, decimals) in [
		(" usd ", "$", 2),
		("JPY", "¥", 0),
		("KWD", "KWD ", 3),
		("CLF", "CLF\u{a0}", 4),
		("BTC", "₿", 8),
		("XOF", "F\u{202f}CFA", 0),
	] {
		let currency = currency_for_code(code).unwrap();
		assert_eq!((currency.symbol, currency.decimals), (symbol, decimals));
	}
	assert_eq!(currency_for_code("XAU"), None);
	assert_eq!(currency_decimals_for_code("xyz"), 2);
	assert_eq!(currency_symbol_for_code(" xyz "), "XYZ");
	assert_eq!(format_minor_for_code(1250, "USD"), "$12.50");
	assert_eq!(format_minor_for_code(12345, "JPY"), "¥12,345");
	assert_eq!(format_minor_for_code(-1234, "KWD"), "-KWD 1.234");
	assert_eq!(format_minor_for_code(42, "BTC"), "₿0.00000042");
	assert_eq!(format_minor_for_code(-125000, "xyz"), "XYZ -1,250.00");
	assert_eq!(format_minor_for_code(0, ""), "0.00");
}

#[test]
fn groups_codes_without_losing_unknown_currencies() {
	let totals =
		aggregate_minor_by_currency([("USD", 100), ("XYZ", 250), ("xyz", 50), (" usd ", 25)])
			.unwrap();
	assert_eq!(
		totals,
		BTreeMap::from([("USD".to_owned(), 125), ("XYZ".to_owned(), 300)])
	);
	assert_eq!(
		format_currency_breakdown(&totals, true, " · "),
		"USD $1.25 · XYZ 3.00"
	);
	assert_eq!(
		aggregate_minor_by_currency([("USD", i64::MAX), ("usd", 1)]),
		None
	);
}

#[test]
fn converts_exact_rates_at_currency_precision_with_half_up_rounding() {
	for (minor, rate, from, to, expected) in [
		(123, "0.0205", 0, 3, 2522),
		(123, "0.0204999999999999999999999999999", 0, 3, 2521),
		(1500, "1", 3, 0, 2),
		(-1500, "1", 3, 0, -2),
		(1, "0.49", 0, 0, 0),
		(42, "100000000", 8, 0, 42),
		(MAX_SAFE_MINOR, "1", 3, 3, MAX_SAFE_MINOR),
	] {
		assert_eq!(convert_minor_units(minor, rate, from, to), Some(expected));
	}
	for rate in [".5", "2.", "-1", "+1", "1e2", "1,000", "0.000", "1.2.3"] {
		assert_eq!(convert_minor_units(1, rate, 0, 0), None, "{rate}");
	}
	assert_eq!(convert_minor_units(MAX_SAFE_MINOR, "2", 0, 0), None);
	assert_eq!(convert_minor_units(MAX_SAFE_MINOR + 1, "0.5", 0, 0), None);
}

#[test]
fn report_totals_keep_exact_digits_beyond_i64() {
	use openbudget_money::format_minor_total_for_code;

	let beyond_i64 = i128::from(i64::MAX) + 2;
	assert_eq!(
		format_minor_total_for_code(-beyond_i64, "GBP"),
		"-£92,233,720,368,547,758.09"
	);
	assert_eq!(
		format_minor_total_for_code(beyond_i64, "JPY"),
		"¥9,223,372,036,854,775,809"
	);
}
