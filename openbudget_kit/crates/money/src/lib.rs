//! Exact client-side currency entry and display in signed 64-bit minor units.

use std::collections::BTreeMap;

use num_bigint::BigUint;

/// Largest minor-unit amount accepted by the Dart ledger and exact on the web.
pub const MAX_SAFE_MINOR: i64 = 9_007_199_254_740_991;

/// A currency supported by the Flutter client.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Currency {
	pub code: &'static str,
	pub display_name: &'static str,
	pub symbol: &'static str,
	pub decimals: u8,
}

include!(concat!(env!("OUT_DIR"), "/currencies.rs"));

/// Trim and uppercase a raw currency code, retaining unsupported codes.
pub fn normalize_currency_code(code: &str) -> String {
	code.trim().to_uppercase()
}

/// Find a supported currency after normalizing its code.
pub fn currency_for_code(code: &str) -> Option<&'static Currency> {
	let code = normalize_currency_code(code);
	CURRENCIES.iter().find(|currency| currency.code == code)
}

/// Return a currency's precision, or two decimals for an unknown code.
pub fn currency_decimals_for_code(code: &str) -> u8 {
	currency_for_code(code).map_or(2, |currency| currency.decimals)
}

/// Return a currency's symbol, or the normalized code when unsupported.
pub fn currency_symbol_for_code(code: &str) -> String {
	currency_for_code(code).map_or_else(|| normalize_currency_code(code), |c| c.symbol.to_owned())
}

/// Parse exact typed money into signed minor units. Commas and ASCII spaces
/// are ignored, as in the client. Overflow and excess precision are rejected.
pub fn parse_money_input(text: &str, decimals: u8, allow_negative: bool) -> Option<i64> {
	let text = text.trim();
	let (negative, text) = match text.strip_prefix('-') {
		Some(rest) if allow_negative => (true, rest.trim()),
		Some(_) => return None,
		None => (false, text),
	};
	let cleaned: String = text.chars().filter(|c| *c != ',' && *c != ' ').collect();
	let (whole, fraction) = cleaned.split_once('.').unwrap_or((&cleaned, ""));
	if (whole.is_empty() && fraction.is_empty())
		|| !whole.bytes().all(|c| c.is_ascii_digit())
		|| !fraction.bytes().all(|c| c.is_ascii_digit())
		|| fraction.len() > usize::from(decimals)
	{
		return None;
	}
	let mut magnitude = 0u64;
	for digit in whole.bytes().chain(fraction.bytes()) {
		magnitude = magnitude
			.checked_mul(10)?
			.checked_add(u64::from(digit - b'0'))?;
	}
	for _ in fraction.len()..usize::from(decimals) {
		magnitude = magnitude.checked_mul(10)?;
	}
	if negative {
		if magnitude == (i64::MAX as u64) + 1 {
			Some(i64::MIN)
		} else {
			i64::try_from(magnitude).ok().map(|value| -value)
		}
	} else {
		i64::try_from(magnitude).ok()
	}
}

/// Parse a non-negative plain amount into minor units.
pub fn parse_minor_units(text: &str, decimals: u8) -> Option<i64> {
	parse_money_input(text, decimals, false)
}

/// Convert at an exact positive decimal rate, rounding half up on magnitude.
/// Returns `None` for an invalid rate or a result outside the ledger range.
pub fn convert_minor_units(
	minor: i64,
	rate: &str,
	from_decimals: u8,
	to_decimals: u8,
) -> Option<i64> {
	if !(-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(&minor) {
		return None;
	}

	let rate = rate.trim();
	let (whole, fraction) = match rate.split_once('.') {
		Some((whole, fraction)) if !fraction.is_empty() => (whole, fraction),
		Some(_) => return None,
		None => (rate, ""),
	};
	if whole.is_empty()
		|| !whole
			.bytes()
			.chain(fraction.bytes())
			.all(|b| b.is_ascii_digit())
	{
		return None;
	}

	let numerator = BigUint::parse_bytes(format!("{whole}{fraction}").as_bytes(), 10)?;
	if numerator == BigUint::ZERO {
		return None;
	}

	let ten = BigUint::from(10u8);
	let scale = u32::try_from(fraction.len())
		.ok()?
		.checked_add(u32::from(from_decimals))?;
	let denominator = ten.pow(scale);
	let scaled = BigUint::from(minor.unsigned_abs()) * numerator * ten.pow(u32::from(to_decimals));
	let rounded = (scaled + &denominator / 2u8) / denominator;
	let magnitude = i64::try_from(rounded)
		.ok()
		.filter(|&amount| amount <= MAX_SAFE_MINOR)?;
	Some(if minor < 0 { -magnitude } else { magnitude })
}

/// Return the supplied validation message for invalid nonempty input.
pub fn money_input_error<'a>(
	text: &str,
	decimals: u8,
	allow_negative: bool,
	message: &'a str,
) -> Option<&'a str> {
	if text.trim().is_empty() || parse_money_input(text, decimals, allow_negative).is_some() {
		None
	} else {
		Some(message)
	}
}

fn format_amount(minor: i128, decimals: u8, grouping: bool) -> String {
	let digits = minor.unsigned_abs().to_string();
	let precision = usize::from(decimals);
	let padded = format!("{:0>width$}", digits, width = precision + 1);
	let split = padded.len() - precision;
	let whole = &padded[..split];
	let mut output = String::new();
	if minor < 0 {
		output.push('-');
	}
	for (index, digit) in whole.bytes().enumerate() {
		if grouping && index > 0 && (whole.len() - index) % 3 == 0 {
			output.push(',');
		}
		output.push(char::from(digit));
	}
	if precision > 0 {
		output.push('.');
		output.push_str(&padded[split..]);
	}
	output
}

/// Format minor units for editing, without a symbol or grouping.
pub fn format_minor_units(minor: i64, decimals: u8) -> String {
	format_amount(minor.into(), decimals, false)
}

/// Format a supported currency with its symbol and grouping.
pub fn format_minor(minor: i64, currency: &Currency) -> String {
	format_currency_amount(minor.into(), currency)
}

fn format_currency_amount(minor: i128, currency: &Currency) -> String {
	let amount = format_amount(minor, currency.decimals, true);
	match amount.strip_prefix('-') {
		Some(unsigned) => format!("-{}{unsigned}", currency.symbol),
		None => format!("{}{amount}", currency.symbol),
	}
}

/// Format a grouped, two-decimal amount without a currency symbol.
pub fn format_plain_minor(minor: i64) -> String {
	format_amount(minor.into(), 2, true)
}

/// Format a code, retaining unsupported codes rather than substituting USD.
pub fn format_minor_for_code(minor: i64, code: &str) -> String {
	format_minor_total_for_code(minor.into(), code)
}

/// Format a total of minor units that may exceed a single signed 64-bit amount.
pub fn format_minor_total_for_code(minor: i128, code: &str) -> String {
	if let Some(currency) = currency_for_code(code) {
		return format_currency_amount(minor, currency);
	}
	let code = normalize_currency_code(code);
	let amount = format_amount(minor, 2, true);
	if code.is_empty() {
		amount
	} else {
		format!("{code} {amount}")
	}
}

/// Aggregate signed minor units by normalized code. Returns `None` on overflow.
pub fn aggregate_minor_by_currency<'a>(
	items: impl IntoIterator<Item = (&'a str, i64)>,
) -> Option<BTreeMap<String, i64>> {
	let mut totals = BTreeMap::<String, i64>::new();
	for (code, amount) in items {
		let total = totals.entry(normalize_currency_code(code)).or_default();
		*total = total.checked_add(amount)?;
	}
	Some(totals)
}

/// Format sorted currency totals, optionally prefixing supported codes.
pub fn format_currency_breakdown(
	totals: &BTreeMap<String, i64>,
	include_currency_code: bool,
	separator: &str,
) -> String {
	totals
		.iter()
		.map(|(code, minor)| {
			let amount = format_minor_for_code(*minor, code);
			if include_currency_code && !code.is_empty() && currency_for_code(code).is_some() {
				format!("{code} {amount}")
			} else {
				amount
			}
		})
		.collect::<Vec<_>>()
		.join(separator)
}
