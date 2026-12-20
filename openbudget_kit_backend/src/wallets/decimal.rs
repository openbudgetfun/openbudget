//! An exact, positive decimal: the old `ExactDecimal` from
//! `openbudget_core/lib/src/ledger/exchange_rate.dart`.
//!
//! Prices are carried as decimal strings and never as floats. A provider's
//! JSON number is converted once, at its boundary, with
//! [`ExactDecimal::from_f64`]; every later step runs on big integers and the
//! single rounding step is half up.

use num_bigint::BigInt;
use num_bigint::Sign;

/// A positive exact decimal `numerator / denominator`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExactDecimal {
	pub numerator: BigInt,
	pub denominator: BigInt,
}

pub(crate) fn ten_pow(exponent: u32) -> BigInt {
	BigInt::from(10u8).pow(exponent)
}

/// `numerator / denominator` rounded half up, for a non-negative numerator.
pub(crate) fn round_half_up(numerator: &BigInt, denominator: &BigInt) -> BigInt {
	let doubled = numerator * 2 + denominator;
	doubled / (denominator * 2)
}

impl ExactDecimal {
	pub fn new(numerator: BigInt, denominator: BigInt) -> Self {
		debug_assert!(
			denominator.sign() == Sign::Plus,
			"denominator must be positive"
		);
		Self {
			numerator,
			denominator,
		}
	}

	pub fn one() -> Self {
		Self::new(BigInt::from(1), BigInt::from(1))
	}

	/// Parses `"1.234567"`-style text. Signs, exponents, separators, empty
	/// text and zero are all refused.
	pub fn parse(raw: &str) -> Option<Self> {
		let text = raw.trim();
		let (whole, fraction) = match text.split_once('.') {
			Some((whole, fraction)) => {
				if fraction.is_empty() {
					return None;
				}
				(whole, fraction)
			}
			None => (text, ""),
		};
		if whole.is_empty()
			|| !whole.bytes().all(|b| b.is_ascii_digit())
			|| !fraction.bytes().all(|b| b.is_ascii_digit())
		{
			return None;
		}
		let digits = format!("{whole}{fraction}");
		if digits.bytes().all(|b| b == b'0') {
			return None;
		}
		Some(Self::new(
			digits.parse().ok()?,
			ten_pow(fraction.len() as u32),
		))
	}

	/// Normalises a provider JSON number to 15 significant digits. Never used
	/// for money arithmetic, only to read a quote once.
	pub fn from_f64(value: f64) -> Option<Self> {
		if !value.is_finite() || value <= 0.0 {
			return None;
		}
		let text = format!("{value:.14e}");
		let (mantissa, exponent) = text.split_once('e')?;
		let exponent: i64 = exponent.parse().ok()?;
		let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
		let digits: BigInt = format!("{whole}{fraction}").parse().ok()?;
		let scale = fraction.len() as i64 - exponent;
		let (mut n, mut d) = if scale < 0 {
			(digits * ten_pow((-scale) as u32), BigInt::from(1))
		} else {
			(digits, ten_pow(scale as u32))
		};
		let ten = BigInt::from(10);
		let zero = BigInt::from(0);
		let one = BigInt::from(1);
		while d > one && &n % &ten == zero {
			n /= &ten;
			d /= &ten;
		}
		Some(Self::new(n, d))
	}

	/// Divides, rounding once to `significant_digits`.
	pub fn divide(&self, other: &Self, significant_digits: u32) -> Self {
		assert!(
			significant_digits >= 1 && other.numerator.sign() == Sign::Plus,
			"Positive precision and divisor required."
		);
		let n = &self.numerator * &other.denominator;
		let d = &self.denominator * &other.numerator;
		let mut order = n.to_string().len() as i64 - d.to_string().len() as i64;
		let below = if order >= 0 {
			n < &d * ten_pow(order as u32)
		} else {
			&n * ten_pow((-order) as u32) < d
		};
		if below {
			order -= 1;
		}
		let scale = significant_digits as i64 - 1 - order;
		if scale >= 0 {
			let factor = ten_pow(scale as u32);
			Self::new(round_half_up(&(&n * &factor), &d), factor)
		} else {
			let factor = ten_pow((-scale) as u32);
			Self::new(round_half_up(&n, &(&d * &factor)) * factor, BigInt::from(1))
		}
	}
}

impl std::fmt::Display for ExactDecimal {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		if self.denominator == BigInt::from(1) {
			return write!(f, "{}", self.numerator);
		}
		let mut text = self.numerator.to_string();
		let scale = self.denominator.to_string().len() - 1;
		if text.len() <= scale {
			text = format!("{text:0>width$}", width = scale + 1);
		}
		let dot = text.len() - scale;
		write!(f, "{}.{}", &text[..dot], &text[dot..])
	}
}
