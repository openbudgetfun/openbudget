//! Daily quotes are units per USD. Never assume parity for missing rates.
use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use leptoskit_db::Tx;
use num_bigint::BigUint;
use openbudget_db::FxRate;
use openbudget_money::convert_minor_units;
use openbudget_money::currency_decimals_for_code;

use super::ApiError;

fn decimal(text: &str) -> Option<(BigUint, u32)> {
	let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
	if text.len() > 128
		|| whole.is_empty()
		|| !whole
			.bytes()
			.chain(frac.bytes())
			.all(|b| b.is_ascii_digit())
	{
		return None;
	}
	let value = BigUint::parse_bytes(format!("{whole}{frac}").as_bytes(), 10)?;
	(value != BigUint::ZERO).then_some((value, frac.len() as u32))
}

/// Divide exactly, rounding once to twelve significant digits.
fn cross(from: (BigUint, u32), to: (BigUint, u32)) -> String {
	let ten = BigUint::from(10u8);
	let mut numerator = to.0 * ten.pow(from.1);
	let mut denominator = from.0 * ten.pow(to.1);
	let mut scale = 0i32;
	while numerator < denominator {
		numerator *= 10u8;
		scale += 1;
	}
	while numerator >= &denominator * 10u8 {
		denominator *= 10u8;
		scale -= 1;
	}
	scale += 11;
	let rounded = (numerator * ten.pow(11) + &denominator / 2u8) / denominator;
	let mut digits = rounded.to_string();
	if scale <= 0 {
		digits.push_str(&"0".repeat((-scale) as usize));
		return digits;
	}
	let places = scale as usize;
	if digits.len() <= places {
		digits = format!("{digits:0>width$}", width = places + 1);
	}
	digits.insert(digits.len() - places, '.');
	digits
		.trim_end_matches('0')
		.trim_end_matches('.')
		.to_owned()
}

pub(super) async fn quote(
	tx: &Tx,
	from: &str,
	to: &str,
	date: DateTime<Utc>,
	amount: i64,
) -> Result<(i64, String, DateTime<Utc>, String), ApiError> {
	if from == to {
		return Ok((amount, "1".into(), date, "identity".into()));
	}
	let rates = FxRate::query()
		.filter(|r| {
			r.currency_code
				.in_list(vec![from.to_owned(), to.to_owned()])
				& r.rate_date.gt(date - Duration::days(7))
				& r.rate_date.lte(date)
		})
		.order_by(|r| r.rate_date.desc())
		.all(tx)
		.await?;
	let missing =
		|| ApiError::fx_unavailable("A daily exchange rate is needed for the bank import.");
	let lookup = |code: &str| {
		rates
			.iter()
			.filter(|r| r.currency_code == code)
			.find_map(|r| Some((decimal(&r.rate)?, r.rate_date)))
			.ok_or_else(missing)
	};
	let (a, ad) = lookup(from)?;
	let (b, bd) = lookup(to)?;
	let rate = cross(a, b);
	let base = convert_minor_units(
		amount,
		&rate,
		currency_decimals_for_code(from),
		currency_decimals_for_code(to),
	)
	.ok_or_else(missing)?;
	Ok((base, rate, ad.min(bd), "market".into()))
}

#[test]
fn rounds_cross_rates_once() {
	for (a, b, result) in [
		("3", "2", "0.666666666667"),
		("1.25", "1", "0.8"),
		("0.001", "125", "125000"),
		("1000000000000", "1", "0.000000000001"),
	] {
		assert_eq!(cross(decimal(a).unwrap(), decimal(b).unwrap()), result);
	}
}
