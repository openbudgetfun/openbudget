use std::collections::BTreeMap;

use chrono::Duration;
use num_bigint::BigUint;
use openbudget_db::FxRate;
use openbudget_db::Read;
use serde::Serialize;

use super::*;

// A decimal is an unsigned coefficient times ten to the negative scale.
// Limit exponent expansion at the untrusted provider boundary.
pub(super) fn decimal(raw: &str) -> Option<String> {
	let raw = raw.trim();
	if raw.len() > 1024 {
		return None;
	}
	let (body, power) = match raw.split_once(['e', 'E']) {
		Some((s, e)) => (s, e.parse::<i32>().ok()?),
		None => (raw, 0),
	};
	if power.unsigned_abs() > 1024 {
		return None;
	}
	let (whole, frac) = body.split_once('.').unwrap_or((body, ""));
	if whole.is_empty()
		|| body.ends_with('.')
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
	let expanded = plain(n, frac.len() as i32 - power);
	(expanded.len() <= 1024).then_some(expanded)
}

// Only the provider can supply exponents. Persisted legs must be plain decimals.
pub(in crate::api::budget) fn stored_decimal(raw: &str) -> Option<String> {
	if raw.contains(['e', 'E']) {
		return None;
	}
	decimal(raw)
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

pub(in crate::api::budget) fn cross(from: &str, to: &str) -> String {
	fn parts(s: &str) -> (BigUint, u32) {
		(
			s.replace('.', "").parse().unwrap(),
			s.split_once('.').map_or(0, |(_, f)| f.len() as u32),
		)
	}
	let (f, fs) = parts(from);
	let (t, ts) = parts(to);
	let ten = BigUint::from(10u8);
	let mut n = t * ten.pow(fs);
	let mut d = f * ten.pow(ts);
	// Scale into [10^11, 10^12) and round exactly once.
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

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::api::budget) struct Quote {
	pub from_currency_code: &'static str,
	pub to_currency_code: &'static str,
	pub rate: String,
	pub rate_date: Day,
	pub source: &'static str,
	pub fetched_at: Option<Time>,
	pub is_stale: bool,
}
impl Quote {
	pub fn convert(&self, minor: i64, context: &str) -> Result<i64> {
		convert(
			minor,
			&self.rate,
			self.from_currency_code,
			self.to_currency_code,
		)
		.map_err(|_| ApiError::validation(format!("{context} exceeds the safe minor-unit range")))
	}
}

#[derive(Default)]
pub(in crate::api::budget) struct Rates(BTreeMap<String, BTreeMap<Day, (String, Time)>>);
impl Rates {
	pub async fn load(db: &impl Read, codes: Vec<String>, start: Day, end: Day) -> Result<Self> {
		let mut rates = Self::default();
		if codes.len() < 2 {
			return Ok(rates);
		}
		crate::api::reads::reads_elsewhere();
		#[cfg(test)]
		super::tests::record("fx");
		let rows = FxRate::query()
			.filter(|f| {
				f.currency_code.in_list(codes)
					& f.rate_date.gt(midnight(start) - Duration::days(7))
					& f.rate_date.lte(midnight(end))
			})
			.all(db)
			.await?;
		for row in rows {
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

	pub fn select(
		&self,
		from: &'static str,
		to: &'static str,
		day: Day,
		now: Time,
	) -> Option<Quote> {
		let mut q = Quote {
			from_currency_code: from,
			to_currency_code: to,
			rate: "1".into(),
			rate_date: day,
			source: "identity",
			fetched_at: None,
			is_stale: false,
		};
		if from != to {
			let leg = |c: &str| {
				self.0
					.get(c)?
					.range(day - Duration::days(6)..=day)
					.next_back()
			};
			let (fd, (fr, ft)) = leg(from)?;
			let (td, (tr, tt)) = leg(to)?;
			q.rate = cross(fr, tr);
			q.source = "market";
			q.rate_date = *fd.min(td);
			let fetched = *ft.min(tt);
			q.fetched_at = Some(fetched);
			q.is_stale = day - q.rate_date > Duration::days(2)
				|| (q.rate_date == now.date_naive() && now - fetched > Duration::hours(48));
		}
		Some(q)
	}
}

/// All writes price against their transaction, bypassing the display cache.
pub(in crate::api::budget) async fn require_rate(
	db: &impl Read,
	from: &str,
	to: &str,
	date: Time,
	now: Time,
) -> Result<Quote> {
	let from = currency(from)?.code;
	let to = currency(to)?.code;
	let day = date.date_naive();
	let codes = if from == to {
		vec![]
	} else {
		vec![from.into(), to.into()]
	};
	Rates::load(db, codes, day, day)
		.await?
		.select(from, to, day, now)
		.ok_or_else(|| ApiError::fx_rate_unavailable(from, to, midnight(day)))
}

pub(in crate::api::budget) fn convert(
	amount: i64,
	rate: &str,
	from: &str,
	to: &str,
) -> Result<i64> {
	openbudget_money::convert_minor_units(
		amount,
		rate,
		currency(from)?.decimals,
		currency(to)?.decimals,
	)
	.ok_or_else(|| ApiError::validation("Converted amount exceeds the safe minor-unit range"))
}

pub(in crate::api::budget) fn missing_day(err: &ApiError) -> Option<Time> {
	if err.code != "FxRateUnavailableException" {
		return None;
	}
	super::super::parse_timestamp(err.details.as_ref()?.get("date")?.as_str()?).ok()
}

pub(in crate::api::budget) fn backfill_error(state: &BackendState, err: &ApiError) {
	if let Some(date) = missing_day(err) {
		backfill(state, date.date_naive());
	}
}

pub(super) fn snapshot(
	day: Day,
	fetched: Time,
	stale: bool,
	rates: BTreeMap<String, String>,
) -> Value {
	let rates: Vec<_> = rates
		.into_iter()
		.map(|(code, rate)| json!({"currencyCode":code,"rate":rate}))
		.collect();
	json!({"baseCurrencyCode":"USD","rateDate":day,"fetchedAt":fetched,"isStale":stale,"rates":rates})
}
pub(super) async fn latest(state: &BackendState, now: Time) -> Result<Value> {
	let today = now.date_naive();
	let tx = state.db.begin_serializable().await?;
	let row = FxRate::query()
		.filter(|f| f.rate_date.lte(midnight(today)))
		.order_by(|f| f.rate_date.desc())
		.first(&tx)
		.await?;
	let Some(row) = row else {
		tx.commit().await?;
		return Ok(snapshot(
			today,
			now,
			true,
			BTreeMap::from([("USD".into(), "1".into())]),
		));
	};
	let rows = FxRate::query()
		.filter(|f| f.rate_date.eq(row.rate_date))
		.all(&tx)
		.await?;
	tx.commit().await?;
	let day = row.rate_date.date_naive();
	let fetched = rows
		.iter()
		.map(|r| r.fetched_at)
		.min()
		.unwrap_or(row.fetched_at);
	let rates = rows
		.into_iter()
		.filter(|r| stored_decimal(&r.rate).is_some())
		.map(|r| (r.currency_code, r.rate))
		.collect();
	Ok(snapshot(
		day,
		fetched,
		today - day > Duration::days(2) || now - fetched > Duration::hours(48),
		rates,
	))
}

// The cache belongs to this backend instance. Pending days have a reserved
// key so simultaneous misses for different pairs coalesce into one request.
pub(crate) fn backfill(state: &BackendState, day: Day) {
	enqueue(state, day, Utc::now());
}
pub(in crate::api::budget) fn enqueue(state: &BackendState, day: Day, now: Time) {
	if day > now.date_naive() {
		return;
	}
	if let Ok(mut cache) = state.fx_cache.write()
		&& cache.keys().filter(|(tag, _)| tag == "backfill").count() < QUEUE_LIMIT
	{
		cache
			.entry(("backfill".into(), day.to_string()))
			.or_default();
	}
}

// One maximum-length history response can fit. A claimed day keeps its
// slot through the fetch, including while the network future is suspended.
pub(super) const QUEUE_LIMIT: usize = 400;
pub(super) fn next(state: &BackendState) -> Option<Day> {
	let cache = state.fx_cache.read().ok()?;
	cache
		.iter()
		.filter(|((tag, _), status)| tag == "backfill" && status.is_empty())
		.filter_map(|((_, date), _)| date.parse().ok())
		.min()
}

pub(super) struct Flight<'a> {
	state: &'a BackendState,
	key: (String, String),
}
impl<'a> Flight<'a> {
	pub fn claim(state: &'a BackendState, day: Day) -> Option<Self> {
		let key = ("backfill".into(), day.to_string());
		let mut cache = state.fx_cache.write().ok()?;
		if cache.get(&key).is_some_and(|s| !s.is_empty()) {
			return None;
		}
		cache.insert(key.clone(), "fetching".into());
		Some(Self { state, key })
	}
}
impl Drop for Flight<'_> {
	fn drop(&mut self) {
		if let Ok(mut cache) = self.state.fx_cache.write() {
			cache.remove(&self.key);
		}
	}
}

#[cfg(test)]
pub(super) fn pending(state: &BackendState) -> Vec<Day> {
	let cache = state.fx_cache.read().unwrap();
	let mut dates: Vec<Day> = cache
		.iter()
		.filter(|((tag, _), status)| tag == "backfill" && status.is_empty())
		.map(|((_, date), _)| date.parse().unwrap())
		.collect();
	dates.sort();
	dates
}
async fn quote(
	state: &BackendState,
	from: &'static str,
	to: &'static str,
	day: Day,
	now: Time,
) -> Result<Value> {
	let key = (format!("{from}/{to}"), day.to_string());
	if let Ok(cache) = state.fx_cache.read()
		&& let Some(data) = cache.get(&key)
		&& let Ok((expiry, v)) = serde_json::from_str::<(Time, Value)>(data)
		&& expiry > now
	{
		return Ok(v);
	}
	let q = require_rate(&state.db, from, to, midnight(day), now)
		.await
		.inspect_err(|err| {
			if err.code == "FxRateUnavailableException" {
				enqueue(state, day, now);
			}
		})?;
	let value = json!(q);
	if let Ok(mut cache) = state.fx_cache.write() {
		if cache.len() >= 4096 {
			cache.retain(|(tag, _), _| tag == "backfill");
		}
		cache.insert(key, json!([now + Duration::minutes(10), value]).to_string());
	}
	Ok(value)
}
pub(super) async fn handle(
	state: &BackendState,
	method: &str,
	args: &Value,
	now: Time,
	source: &impl provider::Source,
) -> Result<Value> {
	let code = |field: &str| currency(args[field].as_str().unwrap_or_default()).map(|c| c.code);
	match method {
		"latest" => latest(state, now).await,
		"refresh" => provider::refresh(state, source, None, now).await,
		"quote" => {
			quote(
				state,
				code("fromCurrencyCode")?,
				code("toCurrencyCode")?,
				date(args, "date")?,
				now,
			)
			.await
		}
		_ => {
			let c = currency(args["currencyCode"].as_str().unwrap_or("USD"))?.code;
			let q = quote(state, "USD", c, now.date_naive(), now).await?;
			Ok(
				json!({"currencyCode":c,"rate":q["rate"],"rateDate":q["rateDate"],"provider":q["source"]}),
			)
		}
	}
}
