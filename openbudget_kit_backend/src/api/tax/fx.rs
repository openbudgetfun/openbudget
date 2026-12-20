//! Exchange rates for tax entries, chosen as the register chooses them.
//!
//! Rates are stored per currency against USD. A cross rate takes the latest
//! row of each side in the seven days up to the entry date and divides them
//! to twelve significant digits. A missing side is never read as 1:1.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use chrono::DateTime;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Utc;
use num_bigint::BigUint;
use openbudget_db::FxRate;
use openbudget_db::Read;

use super::Result;
use super::midnight;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;

/// One conversion an entry needs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Request {
	pub from: String,
	pub to: String,
	pub date: NaiveDate,
}

impl Request {
	pub fn is_identity(&self) -> bool {
		self.from == self.to
	}
}

/// The rows a set of requests can use, by currency then day.
#[derive(Default)]
pub(super) struct Rates(BTreeMap<String, BTreeMap<NaiveDate, (String, DateTime<Utc>)>>);

/// The rate a conversion used and how fresh it was.
#[derive(Clone, Debug)]
pub(super) struct Quote {
	pub rate: String,
	pub rate_date: NaiveDate,
	pub source: &'static str,
	pub is_stale: bool,
}

impl Rates {
	/// Reads only the currencies and the date window `requests` touch.
	pub async fn load(db: &impl Read, requests: &[Request]) -> Result<Self> {
		let mut codes = BTreeSet::new();
		let mut dates = vec![];
		for request in requests.iter().filter(|r| !r.is_identity()) {
			codes.insert(request.from.clone());
			codes.insert(request.to.clone());
			dates.push(request.date);
		}
		let (Some(first), Some(last)) = (dates.iter().min(), dates.iter().max()) else {
			return Ok(Self::default());
		};
		let mut rates = Self::default();
		for row in FxRate::query()
			.filter(|f| {
				f.currency_code
					.in_list(codes.into_iter().collect::<Vec<_>>())
					& f.rate_date.gt(midnight(*first) - Duration::days(7))
					& f.rate_date.lte(midnight(*last))
			})
			.all(db)
			.await?
		{
			if let Some(rate) = stored_decimal(&row.rate) {
				rates
					.0
					.entry(row.currency_code)
					.or_default()
					.insert(row.rate_date.date_naive(), (rate, row.fetched_at));
			}
		}
		Ok(rates)
	}

	/// Rates from stored rows, as `load` would keep them.
	#[cfg(test)]
	pub fn from_rows(rows: &[(&str, NaiveDate, &str, DateTime<Utc>)]) -> Self {
		let mut rates = Self::default();
		for (code, day, raw, fetched) in rows {
			if let Some(rate) = stored_decimal(raw) {
				rates
					.0
					.entry((*code).to_owned())
					.or_default()
					.insert(*day, (rate, *fetched));
			}
		}
		rates
	}

	/// The cross rate for `request`, or none when either side has no row in
	/// the seven days up to the date. A later row is never used.
	pub fn rate(&self, request: &Request) -> Option<String> {
		self.quote(request, DateTime::<Utc>::MIN_UTC)
			.map(|q| q.rate)
	}

	/// The quote for `request` as seen at `now`: stale when a side is more
	/// than two days old, or a same-day row was fetched over 48 hours ago.
	pub fn quote(&self, request: &Request, now: DateTime<Utc>) -> Option<Quote> {
		if request.is_identity() {
			return Some(Quote {
				rate: "1".into(),
				rate_date: request.date,
				source: "identity",
				is_stale: false,
			});
		}
		let leg = |code: &str| {
			self.0
				.get(code)?
				.range(request.date - Duration::days(6)..=request.date)
				.next_back()
		};
		let (from_day, (from_rate, from_fetched)) = leg(&request.from)?;
		let (to_day, (to_rate, to_fetched)) = leg(&request.to)?;
		let rate_date = *from_day.min(to_day);
		let fetched = *from_fetched.min(to_fetched);
		Some(Quote {
			rate: cross(from_rate, to_rate),
			rate_date,
			source: "market",
			is_stale: request.date - rate_date > Duration::days(2)
				|| (rate_date == now.date_naive() && now - fetched > Duration::hours(48)),
		})
	}

	/// Requests with no rate, once each, in first-seen order.
	pub fn missing(&self, requests: &[Request]) -> Result<Vec<Request>> {
		let mut seen = BTreeSet::new();
		let mut out = vec![];
		for request in requests {
			if request.is_identity() {
				continue;
			}
			exponent(&request.from)?;
			exponent(&request.to)?;
			if self.rate(request).is_none() && seen.insert(request.clone()) {
				out.push(request.clone());
			}
		}
		Ok(out)
	}

	pub fn convert(&self, amount: i64, from: &str, to: &str, date: NaiveDate) -> Result<i64> {
		if from == to {
			return Ok(amount);
		}
		let request = Request {
			from: from.into(),
			to: to.into(),
			date,
		};
		let rate = self.rate(&request).ok_or_else(|| unavailable(&request))?;
		openbudget_money::convert_minor_units(amount, &rate, exponent(from)?, exponent(to)?)
			.ok_or_else(|| {
				ApiError::validation(format!(
					"Converting a {from} tax entry to {to} exceeds the safe minor-unit range."
				))
			})
	}
}

fn exponent(code: &str) -> Result<u8> {
	openbudget_money::currency_for_code(code)
		.map(|c| c.decimals)
		.ok_or_else(|| {
			ApiError::validation(format!(
				"OpenBudget does not know the minor unit of {code}, so it cannot convert a tax entry in it."
			))
		})
}

pub(super) fn unavailable(request: &Request) -> ApiError {
	ApiError {
		code: "FxRateUnavailableException",
		..ApiError::validation(format!(
			"No exchange rate is available to convert {} to {} on {}.",
			request.from,
			request.to,
			iso(midnight(request.date))
		))
	}
}

/// The earlier runtime's ISO-8601 form of a UTC instant.
fn iso(at: DateTime<Utc>) -> String {
	at.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// Asks the FX refresher for every distinct missing day, earliest first, then
/// reports the first missing pair.
pub(super) fn backfill_and_fail(state: &BackendState, missing: &[Request]) -> ApiError {
	let days: BTreeSet<_> = missing.iter().map(|r| r.date).collect();
	for day in days {
		if let Ok(mut cache) = state.fx_cache.write()
			&& cache.len() < 8192
		{
			cache.insert(("backfill".into(), day.to_string()), String::new());
		}
	}
	unavailable(&missing[0])
}

// Persisted legs must be plain positive decimals; anything else is ignored.
fn stored_decimal(raw: &str) -> Option<String> {
	let raw = raw.trim();
	if raw.is_empty() || raw.len() > 1024 || raw.contains(['e', 'E']) {
		return None;
	}
	let (whole, frac) = raw.split_once('.').unwrap_or((raw, ""));
	if whole.is_empty()
		|| raw.ends_with('.')
		|| !whole
			.bytes()
			.chain(frac.bytes())
			.all(|b| b.is_ascii_digit())
	{
		return None;
	}
	let n = format!("{whole}{frac}").parse::<BigUint>().ok()?;
	if n == BigUint::default() {
		return None;
	}
	Some(plain(n, frac.len() as i32))
}

fn plain(n: BigUint, scale: i32) -> String {
	let digits = n.to_string();
	if scale <= 0 {
		return digits + &"0".repeat((-scale) as usize);
	}
	let scale = scale as usize;
	let mut s = format!("{digits:0>width$}", width = scale + 1);
	s.insert(s.len() - scale, '.');
	s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// `to / from`, rounded once to twelve significant digits.
fn cross(from: &str, to: &str) -> String {
	fn parts(s: &str) -> (BigUint, u32) {
		(
			s.replace('.', "").parse().unwrap_or_default(),
			s.split_once('.').map_or(0, |(_, f)| f.len() as u32),
		)
	}
	let (f, fs) = parts(from);
	let (t, ts) = parts(to);
	let ten = BigUint::from(10u8);
	let mut n = t * ten.pow(fs);
	let mut d = f * ten.pow(ts);
	let mut scale = 11 + d.to_string().len() as i32 - n.to_string().len() as i32;
	if scale >= 0 {
		n *= ten.pow(scale as u32)
	} else {
		d *= ten.pow((-scale) as u32)
	}
	if n < &d * ten.pow(11) {
		n *= 10u8;
		scale += 1
	}
	plain((&n + (&d / 2u8)) / d, scale)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn cross_rates_keep_twelve_significant_digits() {
		assert_eq!(cross("1", "0.79"), "0.79");
		assert_eq!(cross("0.8", "1"), "1.25");
		assert_eq!(cross("3", "1"), "0.333333333333");
	}

	#[test]
	fn stored_rates_must_be_plain_positive_decimals() {
		assert_eq!(stored_decimal("0.790"), Some("0.79".into()));
		assert_eq!(stored_decimal("1e3"), None);
		assert_eq!(stored_decimal("0"), None);
		assert_eq!(stored_decimal("-1"), None);
	}

	#[test]
	fn the_missing_message_uses_the_earlier_iso_form() {
		let request = Request {
			from: "EUR".into(),
			to: "GBP".into(),
			date: NaiveDate::from_ymd_opt(2026, 6, 15).unwrap(),
		};
		let error = unavailable(&request);
		assert_eq!(error.code, "FxRateUnavailableException");
		assert_eq!(
			error.message,
			"No exchange rate is available to convert EUR to GBP on 2026-06-15T00:00:00.000Z."
		);
	}
}
