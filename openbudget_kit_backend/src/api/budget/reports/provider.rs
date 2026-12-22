use std::collections::BTreeMap;
use std::time::Duration;

use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;
use serde_json::value::RawValue;
use url::Url;
use uuid::Uuid;

use super::*;
use crate::background;
use crate::background::JobLock;
use sha2::Digest;
use sha2::Sha256;

const BASE: &str = "https://api.currencyapi.com/v3";

pub(super) trait Source: Sync {
	fn fetch(&self, url: Url) -> impl Future<Output = Result<String>> + Send;
}
pub(super) struct CurrencyApi;
impl Source for CurrencyApi {
	async fn fetch(&self, url: Url) -> Result<String> {
		// Never propagate transport errors containing the credential-bearing URL.
		let error = |_| ApiError::validation("FX provider request failed");
		let response = reqwest::Client::builder()
			.redirect(reqwest::redirect::Policy::none())
			.timeout(Duration::from_secs(30))
			.build()
			.map_err(error)?
			.get(url)
			.header("Accept", "application/json")
			.send()
			.await
			.map_err(error)?;
		if !response.status().is_success() {
			return Err(ApiError::validation(format!(
				"FX provider request failed (status={})",
				response.status().as_u16()
			)));
		}
		response.text().await.map_err(error)
	}
}

pub(super) fn url(base: &str, key: &str, day: Option<Day>, codes: &[&str]) -> Result<Url> {
	let path = if day.is_some() {
		"historical"
	} else {
		"latest"
	};
	let mut url = Url::parse(&format!("{}/{path}", base.trim().trim_end_matches('/')))
		.map_err(|_| ApiError::validation("Invalid currency provider URL"))?;
	url.query_pairs_mut()
		.append_pair("apikey", key)
		.append_pair("base_currency", "USD");
	if !codes.is_empty() {
		url.query_pairs_mut()
			.append_pair("currencies", &codes.join(","));
	}
	if let Some(d) = day {
		url.query_pairs_mut().append_pair("date", &d.to_string());
	}
	Ok(url)
}

type Map<'a> = BTreeMap<String, &'a RawValue>;

fn decode(body: &str, now: Time) -> Result<(Time, BTreeMap<String, String>)> {
	let payload: Map = serde_json::from_str(body)
		.map_err(|_| ApiError::validation("FX provider returned invalid payload"))?;
	let data: Map = payload
		.get("data")
		.and_then(|raw| serde_json::from_str(raw.get()).ok())
		.ok_or_else(|| ApiError::validation("FX provider payload missing data map"))?;
	let fetched = payload
		.get("meta")
		.and_then(|raw| serde_json::from_str::<Value>(raw.get()).ok())
		.and_then(|v| v["last_updated_at"].as_str()?.parse::<Time>().ok())
		.unwrap_or(now);
	let mut rates = BTreeMap::from([("USD".to_owned(), "1".to_owned())]);
	for (key, raw) in data {
		let Ok(c) = currency(&key) else { continue };
		if c.code == "USD" {
			continue;
		}
		// Keep number tokens verbatim, including scientific notation.
		let wrapper = serde_json::from_str::<Map>(raw.get()).ok();
		let token = wrapper
			.as_ref()
			.and_then(|m| m.get("value"))
			.copied()
			.unwrap_or(raw)
			.get();
		let text = serde_json::from_str::<String>(token).ok();
		if let Some(rate) = fx::decimal(text.as_deref().unwrap_or(token)) {
			rates.insert(c.code.to_owned(), rate);
		}
	}
	Ok((fetched, rates))
}

pub(super) fn parse(body: &str, now: Time) -> Result<(Time, BTreeMap<String, String>)> {
	let (fetched, rates) = decode(body, now)?;
	if rates.len() == 1 {
		return Err(ApiError::validation("FX provider returned no usable rates"));
	}
	Ok((fetched, rates))
}

// The provider timestamp may be old even on success. Record attempts
// separately, including failures, using the existing shared limit table.
// The conflict predicate makes the window atomic across server instances.
async fn reserve_latest(state: &BackendState, now: Time) -> Result<bool> {
	let (table, marks, cutoff) = match state.db.dialect() {
		Dialect::Postgres => ("auth.rate_limits", "$1,$2,$3", "$4"),
		Dialect::Sqlite => ("auth_rate_limits", "?1,?2,?3", "?4"),
	};
	let changed = state
		.db
		.execute(Statement {
			sql: format!(
				"INSERT INTO {table} AS quota (id,key,window_start,count) VALUES ({marks},1)
 ON CONFLICT(key) DO UPDATE SET window_start=excluded.window_start,count=1
 WHERE quota.window_start <= {cutoff}"
			),
			args: vec![
				Sql::Uuid(Uuid::new_v4()),
				Sql::Bytes(Sha256::digest(b"openbudget.fx.latest").to_vec()),
				Sql::Timestamp(now),
				Sql::Timestamp(now - chrono::Duration::minutes(10)),
			],
		})
		.await?;
	Ok(changed == 1)
}

pub(super) async fn refresh(
	state: &BackendState,
	source: &impl Source,
	day: Option<Day>,
	now: Time,
) -> Result<Value> {
	let key = state.secret("CURRENCY_API_KEY").ok_or_else(|| {
		ApiError::validation("Missing currency provider credentials (CURRENCY_API_KEY).")
	})?;
	let base = state.secret("CURRENCY_API_BASE_URL");
	let date = day.unwrap_or(now.date_naive());
	if date > now.date_naive() {
		return Err(ApiError::validation("Cannot backfill a future date"));
	}
	let Some(_flight) = fx::Flight::claim(state, date) else {
		return fx::latest(state, now).await;
	};
	let Some(lock) = JobLock::acquire(state, &format!("fx-day-{date}"))
		.await
		.map_err(ApiError::internal)?
	else {
		return fx::latest(state, now).await;
	};
	let result = async {
		if day.is_none() && !reserve_latest(state, now).await? {
			return fx::latest(state, now).await;
		}
		let body = source
			.fetch(url(base.as_deref().unwrap_or(BASE), &key, day, &[])?)
			.await?;
		let (fetched, rates) = if day.is_some() {
			let response = decode(&body, now)?;
			if response.1.len() == 1 {
				return Ok(Value::Null);
			}
			response
		} else {
			parse(&body, now)?
		};
		store(state, date, fetched, rates).await
	}
	.await;
	lock.release().await;
	result
}

async fn store(
	state: &BackendState,
	date: Day,
	fetched: Time,
	rates: BTreeMap<String, String>,
) -> Result<Value> {
	let tx = state.db.begin().await?;
	let params = match tx.dialect() {
		Dialect::Postgres => "$1,$2,$3,$4,$5",
		Dialect::Sqlite => "?1,?2,?3,?4,?5",
	};
	let sql = format!(
		"INSERT INTO fx_rate (id,currency_code,rate_date,rate,fetched_at,provider)
 VALUES ({params},'currencyapi') ON CONFLICT(currency_code,rate_date)
 DO UPDATE SET rate=excluded.rate, fetched_at=excluded.fetched_at, provider=excluded.provider"
	);
	for (code, rate) in &rates {
		tx.execute(Statement {
			sql: sql.clone(),
			args: vec![
				Sql::Uuid(Uuid::new_v4()),
				Sql::Text(code.clone()),
				Sql::Timestamp(midnight(date)),
				Sql::Text(rate.clone()),
				Sql::Timestamp(fetched),
			],
		})
		.await?;
	}
	tx.commit().await?;
	if let Ok(mut cache) = state.fx_cache.write() {
		cache.retain(|(tag, _), _| tag == "backfill");
	}
	Ok(fx::snapshot(date, fetched, false, rates))
}

pub(super) async fn scheduled(
	state: &BackendState,
	source: &impl Source,
	day: Option<Day>,
	now: Time,
) -> Result<()> {
	if state.secret("CURRENCY_API_KEY").is_some() {
		refresh(state, source, day, now).await?;
	}
	Ok(())
}

pub(super) fn spawn(state: &BackendState) {
	const NAME: &str = "fx-refresh";
	if state.secret("CURRENCY_API_KEY").is_none() {
		background::off(NAME, "currency provider is not configured");
		return;
	}
	background::start(
		state,
		background::Job::new(
			NAME,
			Duration::from_secs(3600),
			Duration::from_secs(60),
			|s, now| async move {
				scheduled(&s, &CurrencyApi, None, now)
					.await
					.map_err(|error| error.code)?;
				Ok(background::Report {
					done: 1,
					..Default::default()
				})
			},
		),
	);
	let state = state.clone();
	tokio::spawn(async move {
		let mut queue = tokio::time::interval(Duration::from_secs(1));
		queue.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
		loop {
			queue.tick().await;
			let Some(day) = fx::next(&state) else {
				continue;
			};
			// A panic inside the fetch ends only this spawned task, not the loop.
			let s = state.clone();
			let fetched = tokio::spawn(async move {
				scheduled(&s, &CurrencyApi, Some(day), Utc::now()).await
			})
			.await;
			match fetched {
				Ok(Ok(())) => {}
				Ok(Err(error)) => eprintln!("background: fx-backfill failed ({})", error.code),
				Err(_) => eprintln!("background: fx-backfill failed (panicked)"),
			}
		}
	});
}
