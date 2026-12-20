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

pub(super) fn parse(body: &str, now: Time) -> Result<(Time, BTreeMap<String, String>)> {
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
	if rates.len() == 1 {
		return Err(ApiError::validation("FX provider returned no usable rates"));
	}
	Ok((fetched, rates))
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
	let body = source
		.fetch(url(base.as_deref().unwrap_or(BASE), &key, day, &[])?)
		.await?;
	let (fetched, rates) = parse(&body, now)?;
	let date = day.unwrap_or(now.date_naive());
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
	if state.secret("CURRENCY_API_KEY").is_none() {
		return;
	}
	let state = state.clone();
	tokio::spawn(async move {
		let mut hourly = tokio::time::interval(Duration::from_secs(3600));
		hourly.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
		hourly.tick().await;
		let mut queue = tokio::time::interval(Duration::from_secs(1));
		loop {
			let day = tokio::select! {
				_ = hourly.tick() => None,
				_ = queue.tick() => match fx::pending(&state) {
					Some(day) => Some(day),
					None => continue,
				},
			};
			if let Err(error) = scheduled(&state, &CurrencyApi, day, Utc::now()).await {
				eprintln!("FX refresh failed ({})", error.code);
			}
		}
	});
}
