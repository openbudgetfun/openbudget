//! Simple sums typed into a number field, worked out exactly.
//!
//! A field takes a plain figure, such as `12.50`, or a sum of figures joined
//! by `+`, `-`, `*` and `/` (or `−`, `×` and `÷`), such as `100*1.175` or
//! `1,000 + 250 / 2`. Multiplying and dividing go before adding and taking
//! away, and spaces and thousands commas are ignored. There are no brackets,
//! functions or percent signs.
//!
//! Every step is exact: figures are fractions of two 128-bit integers, never
//! floating point, and any step too large to hold is refused. The result is
//! rounded once, at the end, half away from zero, to the field's minor
//! digits, so `10/3` in pounds is `3.33` and a factor may have more decimals
//! than the currency. A plain figure is read exactly as
//! [`parse_money_input`](crate::parse_money_input) reads it.

use crate::parse_money_input;

/// Whether a figure may be below zero, and what a leading minus means.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Sign {
	/// Never below zero. A leading minus takes away from the held figure.
	Unsigned,
	/// May be below zero, and a leading minus makes it so.
	Signed,
	/// May end below zero, but a leading minus takes away from the held
	/// figure, as a Plan's assigned amount does.
	Relative,
}

/// Why typed text cannot be worked out into a figure.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Problem {
	/// Nothing was typed.
	Empty,
	/// Not a figure or a sum, such as `12x`, `(1+2)` or `1++2`.
	Invalid,
	/// A plain figure with more decimal places than the field takes, such
	/// as `1.234` in pounds.
	TooPrecise,
	/// A sum with nothing after its last sign, such as `100+`.
	Unfinished,
	/// A division by zero.
	DivideByZero,
	/// Too large to hold, at some step or in the result.
	TooLarge,
	/// Below zero where the figure cannot be.
	BelowZero,
}

/// Whether `ch` joins two figures in a sum.
fn is_operator(ch: char) -> bool {
	matches!(ch, '+' | '-' | '*' | '/' | '−' | '×' | '÷')
}

/// Whether `text` is a sum to work out rather than a plain figure: it has a
/// sign joining figures, or starts with one other than the minus a signed
/// figure may start with.
pub fn is_calculation(text: &str, sign: Sign) -> bool {
	let text = text.trim();
	let rest = match sign {
		Sign::Signed => text.strip_prefix('-').unwrap_or(text),
		Sign::Unsigned | Sign::Relative => text,
	};
	rest.chars().any(is_operator)
}

/// Works out `text` into signed minor units with `decimals` minor digits.
///
/// A sum that starts with `+`, `*` or `/` works from `held`, the figure the
/// field held when it was focused, so `+100` over `1000` is `1100`. One that
/// starts with a minus is a negative figure under [`Sign::Signed`] and takes
/// away from `held` otherwise. A field that held nothing passes `0`.
pub fn evaluate_input(text: &str, decimals: u8, sign: Sign, held: i64) -> Result<i64, Problem> {
	let text = text.trim();
	if text.is_empty() {
		return Err(Problem::Empty);
	}
	let result = if is_calculation(text, sign) {
		let scale = pow10(decimals).ok_or(Problem::TooLarge)?;
		round(work_out(text, sign, held, scale)?, scale)?
	} else {
		plain(text, decimals, sign)?
	};
	if result < 0 && sign == Sign::Unsigned {
		return Err(Problem::BelowZero);
	}
	Ok(result)
}

/// A plain figure, read strictly, or why it cannot be.
fn plain(text: &str, decimals: u8, sign: Sign) -> Result<i64, Problem> {
	if let Some(minor) = parse_money_input(text, decimals, sign == Sign::Signed) {
		return Ok(minor);
	}
	let unsigned = text.strip_prefix('-').map_or(text, str::trim);
	if unsigned.is_empty() {
		// A minus alone is a negative figure still being typed.
		return Err(Problem::Unfinished);
	}
	match literal(unsigned) {
		Some(Ok(Literal { places, .. })) if places > usize::from(decimals) => {
			Err(Problem::TooPrecise)
		}
		Some(Ok(_)) | Some(Err(Problem::TooLarge)) => Err(Problem::TooLarge),
		_ => Err(Problem::Invalid),
	}
}

fn pow10(power: u8) -> Option<i128> {
	10_i128.checked_pow(u32::from(power))
}

/// An exact fraction, kept in lowest terms with a positive denominator.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Fraction {
	numerator: i128,
	denominator: i128,
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
	a = a.abs();
	b = b.abs();
	while b != 0 {
		(a, b) = (b, a % b);
	}
	a
}

impl Fraction {
	const ZERO: Self = Self {
		numerator: 0,
		denominator: 1,
	};

	fn new(numerator: i128, denominator: i128) -> Result<Self, Problem> {
		if denominator == 0 {
			return Err(Problem::DivideByZero);
		}
		let divisor = gcd(numerator, denominator).max(1);
		let (mut numerator, mut denominator) = (numerator / divisor, denominator / divisor);
		if denominator < 0 {
			numerator = numerator.checked_neg().ok_or(Problem::TooLarge)?;
			denominator = denominator.checked_neg().ok_or(Problem::TooLarge)?;
		}
		Ok(Self {
			numerator,
			denominator,
		})
	}

	fn add(self, other: Self) -> Result<Self, Problem> {
		let shared = gcd(self.denominator, other.denominator);
		let left = self
			.numerator
			.checked_mul(other.denominator / shared)
			.ok_or(Problem::TooLarge)?;
		let right = other
			.numerator
			.checked_mul(self.denominator / shared)
			.ok_or(Problem::TooLarge)?;
		let denominator = (self.denominator / shared)
			.checked_mul(other.denominator)
			.ok_or(Problem::TooLarge)?;
		Self::new(
			left.checked_add(right).ok_or(Problem::TooLarge)?,
			denominator,
		)
	}

	fn negate(self) -> Result<Self, Problem> {
		Ok(Self {
			numerator: self.numerator.checked_neg().ok_or(Problem::TooLarge)?,
			denominator: self.denominator,
		})
	}

	fn multiply(self, other: Self) -> Result<Self, Problem> {
		// Cancelling across first keeps the products as small as they can be.
		let first = gcd(self.numerator, other.denominator).max(1);
		let second = gcd(other.numerator, self.denominator).max(1);
		let numerator = (self.numerator / first)
			.checked_mul(other.numerator / second)
			.ok_or(Problem::TooLarge)?;
		let denominator = (self.denominator / second)
			.checked_mul(other.denominator / first)
			.ok_or(Problem::TooLarge)?;
		Self::new(numerator, denominator)
	}

	fn divide(self, other: Self) -> Result<Self, Problem> {
		if other.numerator == 0 {
			return Err(Problem::DivideByZero);
		}
		self.multiply(Self::new(other.denominator, other.numerator)?)
	}
}

/// A figure as typed in a sum: its exact value and how many decimal places
/// it was written with.
struct Literal {
	value: Fraction,
	places: usize,
}

/// Reads one unsigned figure, such as `1,250.5`. `None` when it is not one,
/// `Some(Err(TooLarge))` when it has too many digits to hold.
fn literal(text: &str) -> Option<Result<Literal, Problem>> {
	let mut numerator = 0_i128;
	let mut places = 0_usize;
	let mut digits = false;
	let mut point = false;
	let mut too_large = false;
	for ch in text.chars() {
		match ch {
			',' | ' ' => {}
			'.' if !point => point = true,
			'0'..='9' => {
				digits = true;
				if point {
					places += 1;
				}
				let digit = i128::from(ch as u8 - b'0');
				match numerator.checked_mul(10).and_then(|n| n.checked_add(digit)) {
					Some(next) => numerator = next,
					None => too_large = true,
				}
			}
			_ => return None,
		}
	}
	if !digits {
		return None;
	}
	if too_large {
		return Some(Err(Problem::TooLarge));
	}
	let denominator = u8::try_from(places)
		.ok()
		.and_then(pow10)
		.ok_or(Problem::TooLarge);
	Some(denominator.and_then(|denominator| {
		Ok(Literal {
			value: Fraction::new(numerator, denominator)?,
			places,
		})
	}))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operator {
	Add,
	Subtract,
	Multiply,
	Divide,
}

fn operator(ch: char) -> Option<Operator> {
	match ch {
		'+' => Some(Operator::Add),
		'-' | '−' => Some(Operator::Subtract),
		'*' | '×' => Some(Operator::Multiply),
		'/' | '÷' => Some(Operator::Divide),
		_ => None,
	}
}

/// Works out a sum into an exact figure in whole units.
fn work_out(text: &str, sign: Sign, held: i64, scale: i128) -> Result<Fraction, Problem> {
	let held = Fraction::new(i128::from(held), scale)?;
	let mut figures = Vec::new();
	let mut operators = Vec::new();
	let mut rest = text;
	// A sum that starts with a sign works from the held figure, except that
	// a signed figure's leading minus is its own sign.
	if let Some(first) = rest.chars().next().and_then(operator) {
		figures.push(if first == Operator::Subtract && sign == Sign::Signed {
			Fraction::ZERO
		} else {
			held
		});
		operators.push(first);
		rest = &rest[rest.chars().next().map_or(0, char::len_utf8)..];
	}
	loop {
		let end = rest.find(is_operator).unwrap_or(rest.len());
		let (figure, after) = rest.split_at(end);
		if figure.trim().is_empty() {
			// Nothing after the last sign is a sum still being typed; two
			// signs together are not a sum at all.
			return Err(if after.is_empty() { Problem::Unfinished } else { Problem::Invalid });
		}
		figures.push(literal(figure).ok_or(Problem::Invalid)??.value);
		let mut chars = after.chars();
		match chars.next() {
			Some(next) => {
				operators.push(operator(next).ok_or(Problem::Invalid)?);
				rest = chars.as_str();
			}
			None => break,
		}
	}
	// Multiplying and dividing first, left to right, leaves terms to add.
	let mut terms = vec![figures[0]];
	let mut signs = Vec::new();
	for (operator, figure) in operators.into_iter().zip(figures.into_iter().skip(1)) {
		match operator {
			Operator::Multiply | Operator::Divide => {
				let last = terms.last_mut().expect("a sum starts with a term");
				*last = if operator == Operator::Multiply {
					last.multiply(figure)?
				} else {
					last.divide(figure)?
				};
			}
			Operator::Add | Operator::Subtract => {
				signs.push(operator);
				terms.push(figure);
			}
		}
	}
	let mut total = terms[0];
	for (operator, term) in signs.into_iter().zip(terms.into_iter().skip(1)) {
		total = total.add(if operator == Operator::Subtract {
			term.negate()?
		} else {
			term
		})?;
	}
	Ok(total)
}

/// Rounds an exact figure in whole units to minor units, half away from
/// zero.
fn round(value: Fraction, scale: i128) -> Result<i64, Problem> {
	let scaled = value
		.numerator
		.checked_mul(scale)
		.ok_or(Problem::TooLarge)?;
	let quotient = scaled / value.denominator;
	let remainder = (scaled % value.denominator).unsigned_abs();
	let half_or_more = remainder >= value.denominator.unsigned_abs() - remainder;
	let rounded = if half_or_more {
		quotient + scaled.signum()
	} else {
		quotient
	};
	i64::try_from(rounded).map_err(|_| Problem::TooLarge)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn fractions_stay_in_lowest_terms() {
		let third = Fraction::new(10, 30).unwrap();
		assert_eq!((third.numerator, third.denominator), (1, 3));
		let negative = Fraction::new(2, -4).unwrap();
		assert_eq!((negative.numerator, negative.denominator), (-1, 2));
		assert_eq!(Fraction::new(1, 0), Err(Problem::DivideByZero));
	}
}
