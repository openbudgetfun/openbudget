//! Exact client-side currency entry and display in signed 64-bit minor units.

use std::collections::BTreeMap;

mod calculate;

pub use calculate::Problem;
pub use calculate::Sign;
pub use calculate::evaluate_input;
pub use calculate::is_calculation;

/// Largest minor-unit amount accepted by the ledger and exact on the web.
pub const MAX_SAFE_MINOR: i64 = 9_007_199_254_740_991;

/// A currency supported by OpenBudget.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Currency {
	pub code: &'static str,
	pub display_name: &'static str,
	pub symbol: &'static str,
	pub decimals: u8,
	pub ambiguous_symbol: bool,
}

include!(concat!(env!("OUT_DIR"), "/currencies.rs"));

/// Trim and uppercase a raw currency code, retaining unsupported codes.
pub fn normalize_currency_code(code: &str) -> String {
	code.trim().to_uppercase()
}

/// Find a supported currency after normalizing its code.
pub fn currency_for_code(code: &str) -> Option<&'static Currency> {
	let bytes = code.trim().as_bytes();
	if bytes.len() != 3 {
		return None;
	}
	let key = [
		bytes[0].to_ascii_uppercase(),
		bytes[1].to_ascii_uppercase(),
		bytes[2].to_ascii_uppercase(),
	];
	CURRENCIES
		.binary_search_by(|currency| currency.code.as_bytes().cmp(&key))
		.ok()
		.map(|index| &CURRENCIES[index])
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
	let mut magnitude = 0u64;
	let mut has_digit = false;
	let mut seen_dot = false;
	let mut frac_digits = 0u8;
	for byte in text.bytes() {
		match byte {
			b',' | b' ' => continue,
			b'.' if !seen_dot => seen_dot = true,
			b'0'..=b'9' => {
				if seen_dot {
					if frac_digits >= decimals {
						return None;
					}
					frac_digits += 1;
				}
				has_digit = true;
				magnitude = magnitude
					.checked_mul(10)?
					.checked_add(u64::from(byte - b'0'))?;
			}
			_ => return None,
		}
	}
	if !has_digit {
		return None;
	}
	for _ in frac_digits..decimals {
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

fn trim_leading_zeros(mut bytes: &[u8]) -> &[u8] {
	while let [b'0', rest @ ..] = bytes {
		bytes = rest;
	}
	bytes
}

fn trim_trailing_zeros(mut bytes: &[u8]) -> &[u8] {
	while let [rest @ .., b'0'] = bytes {
		bytes = rest;
	}
	bytes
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

	let whole = trim_leading_zeros(whole.as_bytes());
	let fraction = trim_trailing_zeros(fraction.as_bytes());
	if whole.is_empty() && fraction.is_empty() {
		return None;
	}

	if minor == 0 {
		return Some(0);
	}

	let whole_len = whole.len();
	let total_len = whole_len + fraction.len();
	let (int_digits, trailing_int_zeros, leading_frac_zeros) = if to_decimals >= from_decimals {
		let shift = usize::from(to_decimals - from_decimals);
		if shift <= fraction.len() {
			(whole_len + shift, 0, 0)
		} else {
			(total_len, shift - fraction.len(), 0)
		}
	} else {
		let shift = usize::from(from_decimals - to_decimals);
		if shift <= whole_len {
			(whole_len - shift, 0, 0)
		} else {
			(0, 0, shift - whole_len)
		}
	};

	let digit_at = |idx: usize| -> u8 {
		if idx < whole_len {
			whole[idx] - b'0'
		} else {
			fraction[idx - whole_len] - b'0'
		}
	};

	// Exact right-to-left fractional pass: finishing at tenths (p = -1) leaves
	// `carry == floor(minor_abs * frac_part)` and `last_digit == floor(10 * frac(product))`,
	// so `last_digit >= 5` matches exact half-up rounding for arbitrary precision.
	let minor_abs = u128::from(minor.unsigned_abs());
	let mut carry = 0u128;
	let mut last_digit = 0u8;
	for idx in (int_digits..total_len).rev() {
		let value = carry + minor_abs * u128::from(digit_at(idx));
		last_digit = (value % 10) as u8;
		carry = value / 10;
	}
	for _ in 0..leading_frac_zeros {
		if carry == 0 {
			last_digit = 0;
			break;
		}
		last_digit = (carry % 10) as u8;
		carry /= 10;
	}

	let max_safe = MAX_SAFE_MINOR as u128;
	let mut total = 0u128;
	for idx in 0..int_digits {
		total = total
			.checked_mul(10)?
			.checked_add(minor_abs * u128::from(digit_at(idx)))?;
		if total > max_safe {
			return None;
		}
	}
	for _ in 0..trailing_int_zeros {
		total = total.checked_mul(10)?;
		if total > max_safe {
			return None;
		}
	}
	total = total
		.checked_add(carry)?
		.checked_add(u128::from(last_digit >= 5))?;
	if total > max_safe {
		return None;
	}
	let magnitude = i64::try_from(total).ok()?;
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

/// Format an unsigned minor-unit magnitude right-to-left into a 64-byte stack
/// buffer. Caller must guarantee `decimals <= 62` so the ASCII output fits.
fn format_unsigned_to_buf(mut abs: u128, decimals: u8, grouping: bool, buf: &mut [u8; 64]) -> &str {
	let mut pos = buf.len();
	if decimals > 0 {
		for _ in 0..decimals {
			pos -= 1;
			buf[pos] = b'0' + (abs % 10) as u8;
			abs /= 10;
		}
		pos -= 1;
		buf[pos] = b'.';
	}
	let mut group_count = 0u8;
	loop {
		if grouping && group_count == 3 {
			pos -= 1;
			buf[pos] = b',';
			group_count = 0;
		}
		pos -= 1;
		buf[pos] = b'0' + (abs % 10) as u8;
		abs /= 10;
		group_count += 1;
		if abs == 0 {
			break;
		}
	}
	std::str::from_utf8(&buf[pos..]).expect("ASCII digits")
}

fn format_signed_amount(minor: i128, symbol: &str, decimals: u8, grouping: bool) -> String {
	let neg = minor < 0;
	let abs = minor.unsigned_abs();
	let mut buf = [0u8; 64];
	if decimals <= 62 {
		let digits = format_unsigned_to_buf(abs, decimals, grouping, &mut buf);
		let mut output = String::with_capacity(usize::from(neg) + symbol.len() + digits.len());
		if neg {
			output.push('-');
		}
		output.push_str(symbol);
		output.push_str(digits);
		output
	} else {
		let mut pos = buf.len();
		let mut rem = abs;
		while rem > 0 {
			pos -= 1;
			buf[pos] = b'0' + (rem % 10) as u8;
			rem /= 10;
		}
		let digits = std::str::from_utf8(&buf[pos..]).expect("ASCII digits");
		let zeros = usize::from(decimals) - digits.len();
		let mut output =
			String::with_capacity(usize::from(neg) + symbol.len() + 2 + usize::from(decimals));
		if neg {
			output.push('-');
		}
		output.push_str(symbol);
		output.push_str("0.");
		for _ in 0..zeros {
			output.push('0');
		}
		output.push_str(digits);
		output
	}
}

fn push_uppercase(output: &mut String, text: &str) {
	if text.is_ascii() {
		for byte in text.bytes() {
			output.push(char::from(byte.to_ascii_uppercase()));
		}
	} else {
		for ch in text.chars() {
			for upper in ch.to_uppercase() {
				output.push(upper);
			}
		}
	}
}

fn format_amount(minor: i128, decimals: u8, grouping: bool) -> String {
	format_signed_amount(minor, "", decimals, grouping)
}

/// Presentation on the current UI thread. Wire amounts and editable decimal
/// strings always retain their original syntax.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct DisplayStyle {
	pub hidden: bool,
	pub european: bool,
	pub suffix: bool,
}

thread_local! {
	static STYLE: std::cell::Cell<DisplayStyle> = Default::default();
}

pub fn set_display_style(style: DisplayStyle) {
	STYLE.set(style);
}

/// Apply the same presentation to compact chart labels and token quantities.
pub fn present_quantity(text: String, code: Option<&str>) -> String {
	present(text, code.and_then(currency_for_code))
}

fn present(text: String, currency: Option<&Currency>) -> String {
	let style = STYLE.get();
	if style.hidden {
		return "••••".into();
	}
	if style == DisplayStyle::default() {
		return text;
	}
	let Some(start) = text.find(|c: char| c.is_ascii_digit()) else {
		return text;
	};
	let (prefix, digits) = text.split_at(start);
	let mut output = String::with_capacity(text.len() + 1);
	let suffix =
		currency.filter(|c| style.suffix && !c.symbol.is_empty() && prefix.ends_with(c.symbol));
	output.push_str(suffix.map_or(prefix, |c| &prefix[..prefix.len() - c.symbol.len()]));
	if style.european {
		output.extend(digits.chars().map(|c| match c {
			',' => '.',
			'.' => ',',
			c => c,
		}));
	} else {
		output.push_str(digits);
	}
	if let Some(c) = suffix {
		output.push(' ');
		output.push_str(c.symbol.trim());
	}
	output
}

/// Format minor units for editing, without a symbol or grouping.
pub fn format_minor_units(minor: i64, decimals: u8) -> String {
	format_amount(minor.into(), decimals, false)
}

/// Format a supported currency with its symbol and grouping.
pub fn format_minor(minor: i64, currency: &Currency) -> String {
	present(
		format_currency_amount(minor.into(), currency),
		Some(currency),
	)
}

fn format_currency_amount(minor: i128, currency: &Currency) -> String {
	format_signed_amount(minor, currency.symbol, currency.decimals, true)
}

/// Format a grouped, two-decimal amount without a currency symbol.
pub fn format_plain_minor(minor: i64) -> String {
	present(format_amount(minor.into(), 2, true), None)
}

/// Format a code, retaining unsupported codes rather than substituting USD.
pub fn format_minor_for_code(minor: i64, code: &str) -> String {
	format_minor_total_for_code(minor.into(), code)
}

/// Format a total of minor units that may exceed a single signed 64-bit amount.
pub fn format_minor_total_for_code(minor: i128, code: &str) -> String {
	if let Some(currency) = currency_for_code(code) {
		return present(format_currency_amount(minor, currency), Some(currency));
	}
	let trimmed = code.trim();
	if trimmed.is_empty() {
		return present(format_amount(minor, 2, true), None);
	}
	let neg = minor < 0;
	let mut buf = [0u8; 64];
	let digits = format_unsigned_to_buf(minor.unsigned_abs(), 2, true, &mut buf);
	let mut output = String::with_capacity(trimmed.len() + 1 + usize::from(neg) + digits.len());
	push_uppercase(&mut output, trimmed);
	output.push(' ');
	if neg {
		output.push('-');
	}
	output.push_str(digits);
	present(output, None)
}

fn format_prefixed_currency_amount(
	prefix: Option<&str>,
	minor: i128,
	currency: &Currency,
) -> String {
	let neg = minor < 0;
	let abs = minor.unsigned_abs();
	let mut buf = [0u8; 64];
	if currency.decimals <= 62 {
		let digits = format_unsigned_to_buf(abs, currency.decimals, true, &mut buf);
		let prefix_len = prefix.map_or(0, |p| p.len() + 1);
		let mut output = String::with_capacity(
			prefix_len + usize::from(neg) + currency.symbol.len() + digits.len(),
		);
		if let Some(code) = prefix {
			output.push_str(code);
			output.push(' ');
		}
		if neg {
			output.push('-');
		}
		output.push_str(currency.symbol);
		output.push_str(digits);
		output
	} else {
		let formatted = format_currency_amount(minor, currency);
		match prefix {
			Some(code) => format!("{code} {formatted}"),
			None => formatted,
		}
	}
}

/// Format an amount for budget tables, disambiguating in O(1) with a leading
/// currency code whenever another supported currency shares the same symbol.
pub fn format_budget_minor_for_code(minor: i64, code: &str) -> String {
	if let Some(currency) = currency_for_code(code) {
		let prefix = currency.ambiguous_symbol.then_some(code);
		return present(
			format_prefixed_currency_amount(prefix, minor.into(), currency),
			Some(currency),
		);
	}
	format_minor_total_for_code(minor.into(), code)
}

/// Format an amount that always names its currency code (e.g. `"GBP £1,240.00"`),
/// avoiding duplicate prefixes when the symbol or ambiguous format already names it.
pub fn format_named_minor_for_code(minor: i64, code: &str) -> String {
	if let Some(currency) = currency_for_code(code) {
		let prefix = (!currency.symbol.contains(code)).then_some(code);
		return present(
			format_prefixed_currency_amount(prefix, minor.into(), currency),
			Some(currency),
		);
	}
	let amount = format_minor_total_for_code(minor.into(), code);
	if STYLE.get().hidden || amount.contains(code) {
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
		let trimmed = code.trim();
		if trimmed.is_ascii() && trimmed.len() <= 32 {
			let mut buf = [0u8; 32];
			for (dst, src) in buf.iter_mut().zip(trimmed.bytes()) {
				*dst = src.to_ascii_uppercase();
			}
			let key = std::str::from_utf8(&buf[..trimmed.len()]).expect("ASCII code");
			if let Some(total) = totals.get_mut(key) {
				*total = total.checked_add(amount)?;
			} else {
				totals.insert(key.to_owned(), amount);
			}
		} else {
			let key = trimmed.to_uppercase();
			let total = totals.entry(key).or_default();
			*total = total.checked_add(amount)?;
		}
	}
	Some(totals)
}

/// Format sorted currency totals, optionally prefixing supported codes.
pub fn format_currency_breakdown(
	totals: &BTreeMap<String, i64>,
	include_currency_code: bool,
	separator: &str,
) -> String {
	if totals.is_empty() {
		return String::new();
	}
	totals
		.iter()
		.map(|(code, &minor)| {
			let amount = format_minor_for_code(minor, code);
			if include_currency_code && currency_for_code(code).is_some() && !STYLE.get().hidden {
				format!("{code} {amount}")
			} else {
				amount
			}
		})
		.collect::<Vec<_>>()
		.join(separator)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn masking_covers_named_values_breakdowns_and_charts_but_preserves_wire_input() {
		set_display_style(DisplayStyle {
			hidden: true,
			..Default::default()
		});
		for code in ["GBP", "JPY", "XYZ"] {
			assert_eq!(format_minor_total_for_code(i128::MIN, code), "••••");
			assert_eq!(format_budget_minor_for_code(i64::MAX, code), "••••");
			assert_eq!(format_named_minor_for_code(-123, code), "••••");
		}
		let totals = BTreeMap::from([("EUR".into(), 100), ("GBP".into(), -500)]);
		assert_eq!(
			format_currency_breakdown(&totals, true, " / "),
			"•••• / ••••"
		);
		assert_eq!(present_quantity("£1.5k".into(), Some("GBP")), "••••");
		assert_eq!(format_minor_units(-123, 2), "-1.23");
		set_display_style(DisplayStyle::default());
	}

	#[test]
	fn separators_and_symbol_placement_preserve_currency_sign_and_precision() {
		set_display_style(DisplayStyle {
			european: true,
			suffix: true,
			hidden: false,
		});
		assert_eq!(
			format_named_minor_for_code(-123456, "GBP"),
			"GBP -1.234,56 £"
		);
		assert_eq!(format_minor_for_code(-1234, "JPY"), "-1.234 ¥");
		assert_eq!(format_named_minor_for_code(1234, "SEK"), "SEK 12,34 kr");
		set_display_style(DisplayStyle::default());
	}

	#[test]
	fn precomputed_ambiguous_symbol_matches_full_scan_for_all_currencies() {
		for currency in CURRENCIES {
			let expected = CURRENCIES
				.iter()
				.any(|other| other.code != currency.code && other.symbol == currency.symbol);
			assert_eq!(
				currency.ambiguous_symbol, expected,
				"ambiguous_symbol mismatch for {} ({})",
				currency.code, currency.symbol
			);
		}
	}

	#[test]
	fn budget_and_named_formatters_match_expected_output() {
		assert_eq!(format_budget_minor_for_code(1234, "GBP"), "£12.34");
		assert_eq!(format_budget_minor_for_code(-1234, "JPY"), "-¥1,234");
		assert_eq!(
			format_budget_minor_for_code(1234, "SEK"),
			"SEK kr\u{a0}12.34"
		);
		assert_eq!(format_budget_minor_for_code(1234, "USD"), "$12.34");
		assert_eq!(format_budget_minor_for_code(1234, "XYZ"), "XYZ 12.34");
		assert_eq!(format_named_minor_for_code(124_000, "GBP"), "GBP £1,240.00");
		assert_eq!(
			format_named_minor_for_code(1234, "SEK"),
			"SEK kr\u{a0}12.34"
		);
		for currency in CURRENCIES {
			let legacy = {
				let formatted = format_minor_for_code(-123_456, currency.code);
				let ambiguous = CURRENCIES
					.iter()
					.any(|other| other.code != currency.code && other.symbol == currency.symbol);
				if ambiguous {
					format!("{} {formatted}", currency.code)
				} else {
					formatted
				}
			};
			assert_eq!(
				format_budget_minor_for_code(-123_456, currency.code),
				legacy,
				"budget parity failed for {}",
				currency.code
			);
			let legacy_named = if legacy.contains(currency.code) {
				legacy.clone()
			} else {
				format!("{} {legacy}", currency.code)
			};
			assert_eq!(
				format_named_minor_for_code(-123_456, currency.code),
				legacy_named,
				"named parity failed for {}",
				currency.code
			);
		}
	}
}
