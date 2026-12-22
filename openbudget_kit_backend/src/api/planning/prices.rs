//! Regional prices are public. Only a validated slug and a month leave the server.
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::PoisonError;

use chrono::Datelike;
use chrono::Duration;
use chrono::Months;
use chrono::Utc;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use serde_json::value::RawValue;

use super::ApiError;
use super::BackendState;
use super::service::Result;
use super::service::Time;

type Cache = Mutex<HashMap<(String, String), (Time, Value)>>;
static CACHE: LazyLock<Cache> = LazyLock::new(Cache::default);
pub(super) trait Index {
	fn get(&self, url: &str) -> impl Future<Output = Result<(u16, String)>> + Send;
}
impl Index for reqwest::Client {
	async fn get(&self, url: &str) -> Result<(u16, String)> {
		let failed = |_| ApiError::validation("The house price index could not be reached.");
		let response = self
			.get(url)
			.header("accept", "application/json")
			.send()
			.await
			.map_err(failed)?;
		Ok((
			response.status().as_u16(),
			response.text().await.map_err(failed)?,
		))
	}
}
pub(super) fn slug(raw: &str) -> Result<String> {
	let s = raw.trim().to_ascii_lowercase();
	if s.len() > 60
		|| s.split('-')
			.any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_lowercase()))
	{
		return Err(ApiError::validation(
			"marketRegion must be a UK HPI region slug such as north-west.",
		));
	}
	Ok(s)
}
pub(super) async fn latest(s: &BackendState, raw: &str) -> Result<Value> {
	let key = slug(raw)?;
	let base = s
		.secret("UK_HPI_BASE_URL")
		.ok_or_else(|| ApiError::validation("The house price index is not configured."))?;
	let url = url::Url::parse(&base)
		.map_err(|_| ApiError::validation("Invalid house price index URL."))?;
	if url.scheme() != "https"
		|| url.host_str().is_none()
		|| !url.username().is_empty()
		|| url.password().is_some()
		|| url.query().is_some()
		|| url.fragment().is_some()
	{
		return Err(ApiError::validation("Invalid house price index URL."));
	}
	let client = reqwest::Client::builder()
		.timeout(std::time::Duration::from_secs(10))
		.redirect(reqwest::redirect::Policy::none())
		.build()
		.map_err(|_| ApiError::internal("Cannot start house price client."))?;
	fetch(&client, base.trim_end_matches('/'), &key, Utc::now()).await
}
pub(super) async fn fetch(index: &impl Index, base: &str, raw: &str, now: Time) -> Result<Value> {
	let slug = slug(raw)?;
	let key = (base.to_owned(), slug.clone());
	if let Some((at, v)) = CACHE.lock().unwrap_or_else(PoisonError::into_inner).get(&key)
		&& *at <= now
		&& now - *at < Duration::hours(24)
	{
		return Ok(v.clone());
	}
	for back in 1..=5 {
		let month = (now.date_naive().with_day(1).unwrap() - Months::new(back))
			.format("%Y-%m")
			.to_string();
		let (status, body) = index
			.get(&format!(
				"{base}/data/ukhpi/region/{slug}/month/{month}.json"
			))
			.await?;
		if status == 404 {
			continue;
		}
		if status != 200 {
			return Err(ApiError::validation(format!(
				"The house price index answered {status}."
			)));
		}
		if let Some(v) = parse(&body, &slug, &month, now) {
			let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
			cache.retain(|_, (t, _)| now - *t < Duration::hours(24));
			if cache.len() >= 1024 {
				cache.clear()
			}
			cache.insert(key, (now, v.clone()));
			return Ok(v);
		}
	}
	Err(ApiError::validation(format!(
		"No recent house price figures were found for \"{slug}\"."
	)))
}
#[derive(Deserialize)]
struct Root {
	result: ResultBody,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResultBody {
	primary_topic: HashMap<String, Box<RawValue>>,
}
fn hundredths(raw: &RawValue) -> Option<i64> {
	let s = raw.get();
	if s.starts_with('{') {
		return hundredths(
			serde_json::from_str::<HashMap<String, Box<RawValue>>>(s)
				.ok()?
				.get("_value")?,
		);
	}
	if s.starts_with('[') {
		return hundredths(
			serde_json::from_str::<Vec<Box<RawValue>>>(s)
				.ok()?
				.first()?,
		);
	}
	let s = s.trim_matches('"').trim();
	let (mantissa, power) = match s.split_once(['e', 'E']) {
		Some((a, b)) => (a, b.parse::<i32>().ok()?),
		None => (s, 0),
	};
	let (a, b) = mantissa.split_once('.').unwrap_or((mantissa, ""));
	if !b.bytes().all(|c| c.is_ascii_digit()) || a.is_empty() {
		return None;
	}
	let coefficient = format!("{a}{b}").parse::<i128>().ok()?;
	let shift = power.checked_add(2)?.checked_sub(b.len() as i32)?;
	let factor = 10i128.checked_pow(shift.unsigned_abs())?;
	let n = if shift >= 0 {
		coefficient.checked_mul(factor)?
	} else {
		coefficient.checked_abs()?.checked_add(factor / 2)? / factor * coefficient.signum()
	};
	n.try_into().ok()
}
fn label(v: &Value) -> Option<&str> {
	if let Some(items) = v.as_array() {
		return label(
			items
				.iter()
				.find(|i| i["_lang"] == "en")
				.or_else(|| items.first())?,
		);
	}
	v.as_str().or_else(|| v.get("_value").and_then(label))
}
fn parse(body: &str, slug: &str, month: &str, now: Time) -> Option<Value> {
	let data = serde_json::from_str::<Root>(body)
		.ok()?
		.result
		.primary_topic;
	let num = |k: &str| hundredths(data.get(k)?);
	let field = |k: &str| {
		data.get(k)
			.and_then(|v| serde_json::from_str::<Value>(v.get()).ok())
			.unwrap_or_default()
	};
	let name = label(&field("refRegion")["label"])
		.map(str::to_owned)
		.unwrap_or_else(|| {
			slug.split('-')
				.map(|p| p[..1].to_uppercase() + &p[1..])
				.collect::<Vec<_>>()
				.join(" ")
		});
	let month = label(&field("refMonth"))
		.unwrap_or(month)
		.chars()
		.take(7)
		.collect::<String>();
	Some(json!({
		"regionSlug": slug,
		"regionName": name,
		"month": month,
		"averagePriceMinor": num("averagePrice")?,
		"annualChangeBps": i32::try_from(num("percentageAnnualChange")?).ok()?,
		"firstTimeBuyerAverageMinor": num("averagePriceFirstTimeBuyer"),
		"sourceUrl": format!("https://landregistry.data.gov.uk/app/ukhpi/browse?location=https://landregistry.data.gov.uk/id/region/{slug}"),
		"fetchedAt": now
	}))
}
