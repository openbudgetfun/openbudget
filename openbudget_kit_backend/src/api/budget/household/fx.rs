//! Market quotes for converting an account amount into the book's base
//! currency, ported from the retired `FxService.rateOn` and
//! `FxQuoteSelection`.
//!
//! Stored rates are units of a currency per one USD. A pair needs a row for
//! both currencies inside the seven-day window `(date - 7, date]`; the latest
//! row on each side wins and the cross rate is rounded once, half up, to
//! twelve significant digits. A missing side is no quote at all: nothing
//! here invents a 1:1 rate.

use chrono::Duration;
use openbudget_db::FxRate;
use openbudget_db::Read;
use openbudget_db::Timestamp;
use openbudget_money::convert_minor_units;
use openbudget_money::currency_decimals_for_code;

use crate::api::codec::ApiError;

/// Days a stored rate stays usable for a later date.
const LOOKBACK_DAYS: i64 = 7;

/// Significant digits kept in a cross rate.
const CROSS_RATE_DIGITS: usize = 12;

/// The rate chosen for one pair on one date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Quote {
	/// Units of the target currency per one unit of the source, as plain
	/// decimal text.
	pub(super) rate: String,
	pub(super) rate_date: Timestamp,
	/// `identity` or `market`.
	pub(super) source: &'static str,
}

/// Finds the quote converting `from` into `to` on the civil `date`, or
/// `None` when either side has no usable row in the window.
pub(super) async fn rate_on(
	conn: &impl Read,
	from: &str,
	to: &str,
	date: Timestamp,
) -> Result<Option<Quote>, ApiError> {
	if from == to {
		return Ok(Some(Quote {
			rate: "1".to_owned(),
			rate_date: date,
			source: "identity",
		}));
	}
	let window_start = date - Duration::days(LOOKBACK_DAYS);
	let rows = FxRate::query()
		.filter(|f| {
			f.currency_code.in_list(vec![from.to_owned(), to.to_owned()])
				& f.rate_date.lte(date)
				& f.rate_date.gt(window_start)
		})
		.order_by(|f| f.rate_date.desc())
		.all(conn)
		.await?;
	Ok(select(&rows, from, to, date))
}

/// Chooses the quote for `from` into `to` on `date` from already loaded
/// rows, which may hold other currencies and dates.
pub(super) fn select(rows: &[FxRate], from: &str, to: &str, date: Timestamp) -> Option<Quote> {
	if from == to {
		return Some(Quote {
			rate: "1".to_owned(),
			rate_date: date,
			source: "identity",
		});
	}
	let window_start = date - Duration::days(LOOKBACK_DAYS);
	let latest = |code: &str| {
		rows.iter()
			.filter(|row| {
				row.currency_code == code
					&& row.rate_date > window_start
					&& row.rate_date <= date
					&& parse_decimal(&row.rate).is_some()
			})
			.max_by_key(|row| row.rate_date)
	};
	let (from_row, to_row) = (latest(from)?, latest(to)?);
	Some(Quote {
		rate: cross_rate(&from_row.rate, &to_row.rate)?,
		rate_date: from_row.rate_date.min(to_row.rate_date),
		source: "market",
	})
}

/// Loads every rate row for `codes` usable on any date in `[earliest, latest]`.
pub(super) async fn rows_for(
	conn: &impl Read,
	codes: Vec<String>,
	earliest: Timestamp,
	latest: Timestamp,
) -> Result<Vec<FxRate>, ApiError> {
	if codes.is_empty() {
		return Ok(Vec::new());
	}
	let window_start = earliest - Duration::days(LOOKBACK_DAYS);
	Ok(FxRate::query()
		.filter(|f| f.currency_code.in_list(codes) & f.rate_date.lte(latest) & f.rate_date.gt(window_start))
		.all(conn)
		.await?)
}

/// Like [`rate_on`], but a missing quote is `FxRateUnavailableException`.
pub(super) async fn require_rate(
	conn: &impl Read,
	from: &str,
	to: &str,
	date: Timestamp,
) -> Result<Quote, ApiError> {
	rate_on(conn, from, to, date).await?.ok_or_else(|| {
		ApiError::fx_unavailable(format!(
			"No {from} to {to} exchange rate is available for {}",
			date.format("%Y-%m-%d")
		))
	})
}

/// Converts `amount_minor` of `from` into `to` minor units at `rate`,
/// rounding half up on the magnitude. Out of the safe range is a
/// `ValidationException`.
pub(super) fn convert(amount_minor: i64, rate: &str, from: &str, to: &str) -> Result<i64, ApiError> {
	if rate == "1" && from == to {
		return Ok(amount_minor);
	}
	convert_minor_units(
		amount_minor,
		rate,
		currency_decimals_for_code(from),
		currency_decimals_for_code(to),
	)
	.ok_or_else(|| ApiError::validation("Converted amount exceeds the safe minor-unit range"))
}

/// A non-negative decimal as `(digits, scale)`: `value = digits / 10^scale`.
fn parse_decimal(text: &str) -> Option<(u128, u32)> {
	let text = text.trim();
	let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
	if whole.is_empty() && fraction.is_empty() {
		return None;
	}
	if !whole.bytes().chain(fraction.bytes()).all(|b| b.is_ascii_digit()) {
		return None;
	}
	let fraction = fraction.trim_end_matches('0');
	let digits: u128 = format!("{whole}{fraction}").trim_start_matches('0').parse().unwrap_or(0);
	let scale = u32::try_from(fraction.len()).ok()?;
	(digits > 0 && scale <= 30).then_some((digits, scale))
}

/// `to_per_usd / from_per_usd`, rounded half up to twelve significant
/// digits and printed without trailing zeros (`0.800000000000` is `0.8`).
pub(super) fn cross_rate(from_per_usd: &str, to_per_usd: &str) -> Option<String> {
	let (den, den_scale) = parse_decimal(from_per_usd)?;
	let (num, num_scale) = parse_decimal(to_per_usd)?;
	// value = (num / den) * 10^(den_scale - num_scale)
	let shift = i64::from(den_scale) - i64::from(num_scale);

	// Long division: the integer part's digits, then fraction digits, until
	// one digit past the significant ones decides the rounding.
	let integer = num / den;
	let mut remainder = num % den;
	let mut digits: Vec<u8> = if integer == 0 {
		Vec::new()
	} else {
		integer.to_string().bytes().map(|b| b - b'0').collect()
	};
	// Exponent of the first produced digit's place, before the shift.
	let mut point = i64::try_from(digits.len()).ok()?;
	while digits.len() <= CROSS_RATE_DIGITS {
		remainder *= 10;
		let digit = u8::try_from(remainder / den).ok()?;
		remainder %= den;
		if digits.is_empty() && digit == 0 {
			point -= 1;
			continue;
		}
		digits.push(digit);
	}
	let round_up = digits[CROSS_RATE_DIGITS] >= 5;
	digits.truncate(CROSS_RATE_DIGITS);
	if round_up {
		let mut i = CROSS_RATE_DIGITS;
		loop {
			if i == 0 {
				digits.insert(0, 1);
				digits.truncate(CROSS_RATE_DIGITS);
				point += 1;
				break;
			}
			i -= 1;
			if digits[i] == 9 {
				digits[i] = 0;
			} else {
				digits[i] += 1;
				break;
			}
		}
	}
	point += shift;
	Some(plain_decimal(&digits, point))
}

/// Prints `0.d1d2… × 10^point` as a plain decimal without trailing zeros.
fn plain_decimal(digits: &[u8], point: i64) -> String {
	let text: String = digits.iter().map(|d| char::from(b'0' + d)).collect();
	let (whole, fraction) = if point <= 0 {
		(
			"0".to_owned(),
			format!("{}{text}", "0".repeat(usize::try_from(-point).unwrap_or(0))),
		)
	} else {
		let point = usize::try_from(point).unwrap_or(0);
		if point >= text.len() {
			(format!("{text}{}", "0".repeat(point - text.len())), String::new())
		} else {
			(text[..point].to_owned(), text[point..].to_owned())
		}
	};
	let fraction = fraction.trim_end_matches('0');
	if fraction.is_empty() {
		whole
	} else {
		format!("{whole}.{fraction}")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn cross_rate_rounds_once_to_twelve_significant_digits() {
		assert_eq!(cross_rate("1", "0.8").as_deref(), Some("0.8"));
		assert_eq!(cross_rate("1.1", "0.8").as_deref(), Some("0.727272727273"));
		assert_eq!(cross_rate("0.8", "1.1").as_deref(), Some("1.375"));
		assert_eq!(cross_rate("3", "2").as_deref(), Some("0.666666666667"));
		assert_eq!(cross_rate("1", "1500").as_deref(), Some("1500"));
		assert_eq!(cross_rate("1500", "1").as_deref(), Some("0.000666666666667"));
		assert_eq!(cross_rate("0.999999999999", "1").as_deref(), Some("1"));
		assert_eq!(cross_rate("0", "1"), None);
		assert_eq!(cross_rate("x", "1"), None);
	}

	#[test]
	fn convert_rounds_half_up_on_the_magnitude() {
		assert_eq!(convert(-1000, "0.8", "USD", "GBP").unwrap(), -800);
		assert_eq!(convert(5, "0.5", "USD", "GBP").unwrap(), 3);
		assert_eq!(convert(-5, "0.5", "USD", "GBP").unwrap(), -3);
		assert_eq!(convert(100, "150", "USD", "JPY").unwrap(), 150);
	}
}
