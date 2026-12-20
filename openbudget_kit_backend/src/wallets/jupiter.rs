//! Jupiter's public price API for Solana mints. A port of
//! `jupiter_price_client.dart`. Only mint addresses are sent, never the
//! wallet's address.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::Map;
use serde_json::Value;

use super::http::HttpError;
use super::http::HttpRequest;
use super::http::HttpTransport;
use super::vendor;

const BASE: &str = "https://lite-api.jup.ag/price/v3";
const BATCH_SIZE: usize = 100;

/// Whether `mint` looks like a Base58 Solana mint (`^[1-9A-HJ-NP-Za-km-z]{32,44}$`).
pub fn is_base58_mint(mint: &str) -> bool {
	(32..=44).contains(&mint.len())
		&& mint
			.bytes()
			.all(|byte| byte.is_ascii_alphanumeric() && !matches!(byte, b'0' | b'O' | b'I' | b'l'))
}

pub(crate) fn coerce_f64(value: Option<&Value>) -> Option<f64> {
	match value? {
		Value::Number(number) => number.as_f64(),
		Value::String(text) => text.trim().parse().ok(),
		_ => None,
	}
}

/// USD prices per mint from one Jupiter payload, with or without a `data`
/// wrapper.
pub fn parse_usd_price_response(json: &Map<String, Value>) -> HashMap<String, f64> {
	let data = match json.get("data") {
		Some(Value::Object(data)) => data,
		_ => json,
	};
	let mut prices = HashMap::new();
	for (mint, value) in data {
		let mint = mint.trim();
		if mint.is_empty() {
			continue;
		}
		let price = match value {
			Value::Object(entry) => {
				coerce_f64(entry.get("price"))
					.or_else(|| coerce_f64(entry.get("usdPrice")))
					.or_else(|| coerce_f64(entry.get("pricePerToken")))
			}
			other => coerce_f64(Some(other)),
		};
		if let Some(price) = price.filter(|price| price.is_finite() && *price > 0.0) {
			prices.insert(mint.to_owned(), price);
		}
	}
	prices
}

/// USD prices for `mints`, in batches of 100. Failures become warnings.
pub async fn fetch_usd_prices(
	http: &dyn HttpTransport,
	mints: impl IntoIterator<Item = String>,
	warnings: &mut Vec<String>,
) -> HashMap<String, f64> {
	let mut cleaned: Vec<String> = Vec::new();
	for mint in mints {
		let mint = mint.trim().to_owned();
		if !mint.is_empty() && is_base58_mint(&mint) && !cleaned.contains(&mint) {
			cleaned.push(mint);
		}
	}
	let mut prices = HashMap::new();
	for batch in cleaned.chunks(BATCH_SIZE) {
		vendor::record("jupiter");
		let url = format!("{BASE}?ids={}", batch.join(","));
		let request =
			HttpRequest::get(url, Duration::from_secs(15)).header("accept", "application/json");
		let response = match http.send(request).await {
			Ok(response) => response,
			Err(HttpError::Timeout) => {
				warnings.push("Jupiter price API request timed out.".into());
				break;
			}
			Err(HttpError::Network) => {
				warnings.push("Jupiter price API request failed due to network error.".into());
				break;
			}
		};
		if !(200..=299).contains(&response.status) {
			warnings.push(format!(
				"Jupiter price API returned HTTP {}.",
				response.status
			));
			continue;
		}
		match serde_json::from_str::<Value>(&response.body) {
			Ok(Value::Object(decoded)) => prices.extend(parse_usd_price_response(&decoded)),
			Ok(_) => warnings.push("Jupiter price API returned an unexpected payload.".into()),
			Err(_) => {
				warnings.push("Jupiter price API response could not be parsed.".into());
				break;
			}
		}
	}
	prices
}
