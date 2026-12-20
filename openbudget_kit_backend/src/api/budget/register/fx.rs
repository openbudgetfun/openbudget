//! USD snapshots and implied rates use twelve significant digits. Converting
//! each amount is a separate half-up operation in its own minor-unit scale.
use super::*;
use num_bigint::BigUint;
use openbudget_money::convert_minor_units;
use openbudget_money::currency_for_code;

pub(super) fn exponent(code: &str) -> Result<u8> {
	currency_for_code(code)
		.map(|c| c.decimals)
		.ok_or_else(|| invalid(format!("Unsupported currency \"{code}\"")))
}
pub(super) fn convert(amount: i64, rate: &str, from: &str, to: &str) -> Result<i64> {
	convert_minor_units(amount, rate, exponent(from)?, exponent(to)?)
		.ok_or_else(|| invalid("Converted amount exceeds the safe minor-unit range"))
}
pub(super) fn decimal(raw: &str) -> Result<String> {
	let raw = raw.trim();
	if convert_minor_units(0, raw, 0, 0).is_none() || !raw.bytes().any(|b| matches!(b, b'1'..=b'9'))
	{
		return Err(invalid("FX rate must be a positive exact decimal"));
	}
	let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
	let w = whole.trim_start_matches('0');
	let mut text = if w.is_empty() { "0" } else { w }.to_owned();
	if !fraction.is_empty() {
		text.push('.');
		text.push_str(fraction)
	}
	Ok(text)
}
pub(super) fn simplified(s: &str) -> &str {
	if s.contains('.') {
		s.trim_end_matches('0').trim_end_matches('.')
	} else {
		s
	}
}
fn power(n: u32) -> BigUint {
	BigUint::from(10u8).pow(n)
}
fn ratio(n: BigUint, d: BigUint) -> String {
	let mut order = n.to_string().len() as i32 - d.to_string().len() as i32;
	if &n * power((-order).max(0) as u32) < &d * power(order.max(0) as u32) {
		order -= 1
	}
	let scale = 11 - order;
	let n = n * power(scale.max(0) as u32);
	let d = d * power((-scale).max(0) as u32);
	let rounded = (n * 2u8 + &d) / (d * 2u8);
	if scale <= 0 {
		return (rounded * power((-scale) as u32)).to_string();
	}
	let mut digits = format!("{:0width$}", rounded, width = scale as usize + 1);
	digits.insert(digits.len() - scale as usize, '.');
	simplified(&digits).to_owned()
}
fn parts(raw: &str) -> Option<(BigUint, BigUint)> {
	let s = decimal(raw).ok()?;
	Some((
		s.replace('.', "").parse().ok()?,
		power(s.split_once('.').map_or(0, |(_, f)| f.len()) as u32),
	))
}
pub(super) async fn market(tx: &Tx, from: &str, to: &str, date: Day) -> Result<(String, Day)> {
	let start = date
		.checked_sub_days(Days::new(7))
		.ok_or_else(|| invalid("Invalid rate date"))?;
	let rows = FxRate::query()
		.filter(|r| {
			r.currency_code
				.in_list(vec![from.to_owned(), to.to_owned()])
				& r.rate_date.lte(date)
				& r.rate_date.gt(start)
		})
		.order_by(|r| r.rate_date.desc())
		.all(tx)
		.await?;
	// Each currency can have a different latest usable day. Carry the
	// older day through to the posting so its stated age is conservative.
	let best = |code: &str| {
		rows.iter()
			.filter(|r| r.currency_code == code)
			.find_map(|r| parts(&r.rate).map(|fraction| (fraction, r.rate_date)))
	};
	if let (Some(((a, b), from_date)), Some(((c, d), to_date))) = (best(from), best(to)) {
		return Ok((ratio(c * b, a * d), from_date.min(to_date)));
	}
	Err(ApiError::fx_rate_unavailable(from, to, date))
}
/// The day a missing market rate was needed for, read back from the error.
pub(super) fn missing_day(err: &ApiError) -> Option<Day> {
	if err.code != "FxRateUnavailableException" {
		return None;
	}
	let raw = err.details.as_ref()?.get("date")?.as_str()?;
	parse_timestamp(raw).ok()
}
pub(super) struct Price {
	pub rate: String,
	pub date: Day,
	pub source: String,
	pub base: i64,
}
impl Price {
	pub fn stored(t: &Transaction) -> Self {
		Self {
			rate: t.fx_rate.clone(),
			date: t.fx_rate_date,
			source: t.fx_rate_source.clone(),
			base: t.base_amount_minor,
		}
	}
	pub fn implied(a: &Account, e: &Entity, amount: i64, base: i64, date: Day) -> Result<Self> {
		if base == 0 || amount == 0 {
			return Err(invalid("The transfer conversion rounds to zero"));
		}
		let n = BigUint::from(base.unsigned_abs()) * power(exponent(&a.currency_code)?.into());
		let d =
			BigUint::from(amount.unsigned_abs()) * power(exponent(&e.base_currency_code)?.into());
		Ok(Self {
			rate: ratio(n, d),
			date,
			source: "implied".into(),
			base,
		})
	}
	pub async fn resolve(
		tx: &Tx,
		a: &Account,
		e: &Entity,
		amount: i64,
		date: Day,
		manual: Option<&str>,
	) -> Result<Self> {
		let (from, to) = (&a.currency_code, &e.base_currency_code);
		let (rate, date, source) = if from == to {
			("1".to_owned(), date, "identity")
		} else if let Some(raw) = manual.filter(|s| !s.trim().is_empty()) {
			(decimal(raw)?, date, "manual")
		} else {
			let (rate, d) = market(tx, from, to, date).await?;
			(rate, d, "market")
		};
		Ok(Self {
			base: convert(amount, &rate, from, to)?,
			rate,
			date,
			source: source.into(),
		})
	}
}
