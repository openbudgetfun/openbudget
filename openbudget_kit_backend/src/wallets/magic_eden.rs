//! Magic Eden fallback prices for Solana NFTs: a listing, else the last
//! sale, else the collection floor. A port of
//! `magic_eden_nft_price_client.dart`. Only mint addresses and collection
//! symbols are sent.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::Map;
use serde_json::Value;

use super::http::HttpError;
use super::http::HttpRequest;
use super::http::HttpTransport;
use super::jupiter::coerce_f64;
use super::jupiter::is_base58_mint;
use super::vendor;

const BASE: &str = "https://api-mainnet.magiceden.dev";
const LAMPORTS_PER_SOL: f64 = 1_000_000_000.0;
const ACTIVITIES_LIMIT: u32 = 25;

/// One NFT quote in USD and SOL.
#[derive(Clone, Debug, PartialEq)]
pub struct NftQuote {
	pub mint: String,
	pub usd_price: f64,
	pub sol_price: f64,
	pub source: &'static str,
	pub confidence: &'static str,
	pub collection_symbol: Option<String>,
}

pub fn parse_listing_price_sol(json: &Map<String, Value>) -> Option<f64> {
	coerce_f64(json.get("price")).filter(|value| value.is_finite() && *value > 0.0)
}

pub fn parse_collection_symbol(json: &Map<String, Value>) -> Option<String> {
	match json.get("collection") {
		Some(Value::String(text)) => Some(text.trim().to_owned()).filter(|text| !text.is_empty()),
		_ => None,
	}
}

pub fn parse_recent_sale_price_sol(activities: &[Value]) -> Option<f64> {
	activities.iter().find_map(|activity| {
		let Value::Object(activity) = activity else {
			return None;
		};
		let Some(Value::String(kind)) = activity.get("type") else {
			return None;
		};
		if !matches!(
			kind.to_lowercase().as_str(),
			"buynow" | "acceptbid" | "sale" | "purchase"
		) {
			return None;
		}
		coerce_f64(activity.get("price")).filter(|price| price.is_finite() && *price > 0.0)
	})
}

pub fn parse_collection_floor_price_sol(json: &Map<String, Value>) -> Option<f64> {
	coerce_f64(json.get("floorPrice"))
		.filter(|value| value.is_finite() && *value > 0.0)
		.map(|lamports| lamports / LAMPORTS_PER_SOL)
}

async fn request_json(
	http: &dyn HttpTransport,
	url: String,
	prefix: &str,
	warnings: &mut Vec<String>,
) -> Option<Value> {
	vendor::record("magiceden");
	let request = HttpRequest::get(url, Duration::from_secs(15))
		.header("accept", "application/json")
		.header("user-agent", "openbudget/solana");
	let response = match http.send(request).await {
		Ok(response) => response,
		Err(HttpError::Timeout) => {
			warnings.push(format!("{prefix} (timeout)."));
			return None;
		}
		Err(HttpError::Network) => {
			warnings.push(format!("{prefix} (network error)."));
			return None;
		}
	};
	if !(200..=299).contains(&response.status) {
		warnings.push(format!("{prefix} (HTTP {}).", response.status));
		return None;
	}
	match serde_json::from_str(&response.body) {
		Ok(value) => Some(value),
		Err(_) => {
			warnings.push(format!("{prefix} (invalid JSON)."));
			None
		}
	}
}

fn quote(
	mint: &str,
	sol_price: f64,
	sol_usd: f64,
	source: &'static str,
	confidence: &'static str,
	collection: Option<String>,
) -> Option<NftQuote> {
	if !sol_price.is_finite() || sol_price <= 0.0 {
		return None;
	}
	let usd = sol_price * sol_usd;
	(usd.is_finite() && usd > 0.0).then(|| {
		NftQuote {
			mint: mint.to_owned(),
			usd_price: usd,
			sol_price,
			source,
			confidence,
			collection_symbol: collection,
		}
	})
}

/// USD quotes for up to `max_mints` NFT mints. Needs the SOL/USD price.
pub async fn fetch_usd_quotes(
	http: &dyn HttpTransport,
	mints: impl IntoIterator<Item = String>,
	sol_usd_price: Option<f64>,
	max_mints: usize,
	warnings: &mut Vec<String>,
) -> HashMap<String, NftQuote> {
	let mut cleaned: Vec<String> = Vec::new();
	for mint in mints {
		let mint = mint.trim().to_owned();
		if !mint.is_empty() && is_base58_mint(&mint) && !cleaned.contains(&mint) {
			cleaned.push(mint);
		}
	}
	if cleaned.is_empty() {
		return HashMap::new();
	}
	let Some(sol_usd) = sol_usd_price.filter(|price| price.is_finite() && *price > 0.0) else {
		warnings.push(
			"Skipping NFT marketplace fallback pricing because SOL/USD price is unavailable."
				.into(),
		);
		return HashMap::new();
	};
	let mut quotes = HashMap::new();
	let mut floors: HashMap<String, Option<f64>> = HashMap::new();
	for mint in cleaned.iter().take(max_mints) {
		let token = match request_json(
			http,
			format!("{BASE}/v2/tokens/{mint}"),
			"Magic Eden token endpoint failed",
			warnings,
		)
		.await
		{
			Some(Value::Object(token)) => Some(token),
			_ => None,
		};
		let collection = token.as_ref().and_then(parse_collection_symbol);
		if let Some(listing) = token.as_ref().and_then(parse_listing_price_sol) {
			if let Some(found) = quote(
				mint,
				listing,
				sol_usd,
				"magiceden_listing",
				"high",
				collection.clone(),
			) {
				quotes.insert(mint.clone(), found);
			}
			continue;
		}
		let activities = request_json(
			http,
			format!("{BASE}/v2/tokens/{mint}/activities?offset=0&limit={ACTIVITIES_LIMIT}"),
			"Magic Eden activities endpoint failed",
			warnings,
		)
		.await;
		if let Some(Value::Array(activities)) = &activities
			&& let Some(sale) = parse_recent_sale_price_sol(activities)
		{
			if let Some(found) = quote(
				mint,
				sale,
				sol_usd,
				"magiceden_last_sale",
				"medium",
				collection.clone(),
			) {
				quotes.insert(mint.clone(), found);
			}
			continue;
		}
		let Some(collection) = collection else {
			continue;
		};
		let floor = match floors.get(&collection).copied().flatten() {
			Some(floor) => Some(floor),
			None => {
				match request_json(
					http,
					format!(
						"{BASE}/v2/collections/{}/stats",
						super::http::encode_component(&collection)
					),
					"Magic Eden collection stats endpoint failed",
					warnings,
				)
				.await
				{
					Some(Value::Object(stats)) => parse_collection_floor_price_sol(&stats),
					_ => None,
				}
			}
		};
		floors.insert(collection.clone(), floor);
		if let Some(floor) = floor
			&& let Some(found) = quote(
				mint,
				floor,
				sol_usd,
				"magiceden_collection_floor",
				"low",
				Some(collection),
			) {
			quotes.insert(mint.clone(), found);
		}
	}
	quotes
}
