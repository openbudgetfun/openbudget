//! Decimal text to whole minor units, exactly.

use openbudget_money::MAX_SAFE_MINOR;
use openbudget_money::parse_minor_units;

use super::accounts::Reason;

/// Converts provider text such as `-33293.43` or `-05.50`.
///
/// The money crate's parser also reads what people type, so it skips commas:
/// `1,23` would become 123. The digits are checked here first.
pub(super) fn minor_units(text: &str, decimals: u8) -> Result<i64, Reason> {
	let (negative, magnitude) = match text.strip_prefix('-') {
		Some(rest) => (true, rest),
		None => (false, text.strip_prefix('+').unwrap_or(text)),
	};
	let (whole, fraction) = magnitude.split_once('.').unwrap_or((magnitude, ""));
	let is_number = !(whole.is_empty() && fraction.is_empty())
		&& whole
			.bytes()
			.chain(fraction.bytes())
			.all(|byte| byte.is_ascii_digit());

	if !is_number {
		return Err(Reason::NotANumber);
	}

	// Dropping zeros changes no value: `8.00` yen is exactly 8.
	let fraction = fraction.trim_end_matches('0');

	if fraction.len() > usize::from(decimals) {
		return Err(Reason::TooManyDecimals);
	}

	let value = parse_minor_units(&format!("0{whole}.{fraction}"), decimals)
		.filter(|value| *value <= MAX_SAFE_MINOR)
		.ok_or(Reason::OutOfRange)?;

	Ok(if negative { -value } else { value })
}

#[test]
fn amounts_convert_exactly_or_say_why_not() {
	for (text, decimals, want) in [
		("100.23", 2, Ok(10_023)),
		("-33293.43", 2, Ok(-3_329_343)),
		("-05.50", 2, Ok(-550)),
		("00.00", 2, Ok(0)),
		("+7", 2, Ok(700)),
		(".5", 2, Ok(50)),
		("5.", 2, Ok(500)),
		("1.234", 3, Ok(1_234)),
		("1200", 0, Ok(1_200)),
		// Binary floating point turns these into 28 and 114.
		("0.29", 2, Ok(29)),
		("1.15", 2, Ok(115)),
		("90071992547409.91", 2, Ok(9_007_199_254_740_991)),
		("-90071992547409.91", 2, Ok(-9_007_199_254_740_991)),
		// Extra zeros are exact; any other extra digit is not.
		("8.00", 0, Ok(8)),
		("1.2300", 2, Ok(123)),
		("1.234", 2, Err(Reason::TooManyDecimals)),
		("0.001", 2, Err(Reason::TooManyDecimals)),
		("8.5", 0, Err(Reason::TooManyDecimals)),
		("90071992547409.92", 2, Err(Reason::OutOfRange)),
		("99999999999999999999999999", 2, Err(Reason::OutOfRange)),
		("", 2, Err(Reason::NotANumber)),
		("-", 2, Err(Reason::NotANumber)),
		(".", 2, Err(Reason::NotANumber)),
		("1,23", 2, Err(Reason::NotANumber)),
		("1,234.50", 2, Err(Reason::NotANumber)),
		("1 234", 2, Err(Reason::NotANumber)),
		("--1", 2, Err(Reason::NotANumber)),
		("1.2.3", 2, Err(Reason::NotANumber)),
		("1e2", 2, Err(Reason::NotANumber)),
		("NaN", 2, Err(Reason::NotANumber)),
		("$5", 2, Err(Reason::NotANumber)),
		("٣", 2, Err(Reason::NotANumber)),
	] {
		assert_eq!(minor_units(text, decimals), want, "{text} at {decimals}");
	}
}
