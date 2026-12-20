//! Prices for wallet holdings: CoinGecko first, DefiLlama for what is still
//! missing at a confidence of at least 0.9, and a 15-minute cache in
//! `asset_price`. A port of `prices/*.dart`.
//!
//! Price services are sent asset ids (CoinGecko coin ids, platform plus
//! contract, DefiLlama `chain:address` keys) and never a wallet address.
//! The CoinGecko key travels in a header, never in the URL or a warning.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::time::Duration;

use chrono::DateTime;
use chrono::Utc;
use openbudget_db::AssetPrice;
use openbudget_db::Db;
use openbudget_db::DbError;
use openbudget_db::NewAssetPrice;
use serde_json::Map;
use serde_json::Value;

use super::http::HttpError;
use super::http::HttpRequest;
use super::http::HttpTransport;
use super::http::encode_component;
use super::jupiter::coerce_f64;
use super::network::Network;
use super::provider::source;
use super::vendor;

pub const CHUNK_SIZE: usize = 515;
pub const PRO_HOST: &str = "https://pro-api.coingecko.com";
pub const DEMO_HOST: &str = "https://api.coingecko.com";
pub const PRO_SETTING: &str = "COINGECKO_PRO_API_KEY";
pub const DEMO_SETTING: &str = "COINGECKO_DEMO_API_KEY";
pub const CONFIDENCE_THRESHOLD: f64 = 0.9;
pub const DEFILLAMA_BASE: &str = "https://coins.llama.fi/prices/current";
/// How long a fetched price is served from the cache.
pub const CACHE_LIFETIME: chrono::Duration = chrono::Duration::minutes(15);

/// The CoinGecko keys in effect: a pro key wins over a demo key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoinGeckoKeys {
	pub pro: Option<String>,
	pub demo: Option<String>,
}

impl CoinGeckoKeys {
	pub fn from_settings(settings: &dyn Fn(&str) -> Option<String>) -> Self {
		let read = |name: &str| {
			settings(name)
				.map(|v| v.trim().to_owned())
				.filter(|v| !v.is_empty())
		};
		Self {
			pro: read(PRO_SETTING),
			demo: read(DEMO_SETTING),
		}
	}

	pub fn base_url(&self) -> String {
		format!(
			"{}/api/v3",
			if self.pro.is_some() {
				PRO_HOST
			} else {
				DEMO_HOST
			}
		)
	}

	pub fn header_name(&self) -> Option<&'static str> {
		if self.pro.is_some() {
			Some("x-cg-pro-api-key")
		} else if self.demo.is_some() {
			Some("x-cg-demo-api-key")
		} else {
			None
		}
	}

	pub fn api_key(&self) -> Option<&str> {
		self.pro.as_deref().or(self.demo.as_deref())
	}
}

fn dedupe(values: impl IntoIterator<Item = String>) -> Vec<String> {
	let mut out: Vec<String> = Vec::new();
	for value in values {
		let value = value.trim().to_owned();
		if !value.is_empty() && !out.contains(&value) {
			out.push(value);
		}
	}
	out
}

async fn coingecko_json(
	http: &dyn HttpTransport,
	keys: &CoinGeckoKeys,
	url: String,
	prefix: &str,
	warnings: &mut Vec<String>,
) -> Option<Value> {
	vendor::record("coingecko");
	let mut request = HttpRequest::get(url, Duration::from_secs(15))
		.header("accept", "application/json")
		.header("user-agent", "openbudget/wallets");
	if let (Some(name), Some(key)) = (keys.header_name(), keys.api_key()) {
		request = request.header(name, key);
	}
	let response = match http.send(request).await {
		Ok(response) => response,
		Err(HttpError::Timeout) => {
			warnings.push(format!("{prefix} request timed out."));
			return None;
		}
		Err(HttpError::Network) => {
			warnings.push(format!("{prefix} request failed due to network error."));
			return None;
		}
	};
	if !(200..=299).contains(&response.status) {
		warnings.push(format!("{prefix} returned HTTP {}.", response.status));
		return None;
	}
	match serde_json::from_str(&response.body) {
		Ok(value @ Value::Object(_)) => Some(value),
		Ok(_) => {
			warnings.push(format!("{prefix} returned an unexpected payload."));
			None
		}
		Err(_) => {
			warnings.push(format!("{prefix} response could not be parsed."));
			None
		}
	}
}

/// `{id: {usd: price}}` to prices per id.
pub fn parse_simple_price_response(json: &Map<String, Value>, vs: &str) -> HashMap<String, f64> {
	let mut prices = HashMap::new();
	for (id, value) in json {
		let id = id.trim();
		if id.is_empty() {
			continue;
		}
		if let Value::Object(value) = value
			&& let Some(price) = coerce_f64(value.get(vs)).filter(|p| p.is_finite() && *p > 0.0)
		{
			prices.insert(id.to_owned(), price);
		}
	}
	prices
}

/// `{contract: {usd: price}}` to prices per lower-case contract.
pub fn parse_token_price_response(json: &Map<String, Value>, vs: &str) -> HashMap<String, f64> {
	parse_simple_price_response(json, vs)
		.into_iter()
		.map(|(contract, price)| (contract.to_lowercase(), price))
		.collect()
}

/// USD prices for CoinGecko coin ids, 515 to a request.
pub async fn fetch_simple_prices(
	http: &dyn HttpTransport,
	keys: &CoinGeckoKeys,
	ids: impl IntoIterator<Item = String>,
	warnings: &mut Vec<String>,
) -> HashMap<String, f64> {
	let mut prices = HashMap::new();
	for batch in dedupe(ids).chunks(CHUNK_SIZE) {
		let url = format!(
			"{}/simple/price?ids={}&vs_currencies=usd",
			keys.base_url(),
			batch
				.iter()
				.map(|id| encode_component(id))
				.collect::<Vec<_>>()
				.join(",")
		);
		if let Some(Value::Object(decoded)) =
			coingecko_json(http, keys, url, "CoinGecko simple/price", warnings).await
		{
			prices.extend(parse_simple_price_response(&decoded, "usd"));
		}
	}
	prices
}

/// USD prices for token contracts on one CoinGecko platform.
pub async fn fetch_token_prices(
	http: &dyn HttpTransport,
	keys: &CoinGeckoKeys,
	platform: &str,
	contracts: impl IntoIterator<Item = String>,
	warnings: &mut Vec<String>,
) -> HashMap<String, f64> {
	let mut prices = HashMap::new();
	for batch in dedupe(contracts).chunks(CHUNK_SIZE) {
		let url = format!(
			"{}/simple/token_price/{}?contract_addresses={}&vs_currencies=usd",
			keys.base_url(),
			encode_component(platform),
			batch
				.iter()
				.map(|id| encode_component(id))
				.collect::<Vec<_>>()
				.join(",")
		);
		if let Some(Value::Object(decoded)) =
			coingecko_json(http, keys, url, "CoinGecko simple/token_price", warnings).await
		{
			prices.extend(parse_token_price_response(&decoded, "usd"));
		}
	}
	prices
}

/// One DefiLlama quote.
#[derive(Clone, Debug, PartialEq)]
pub struct DefiLlamaPrice {
	pub key: String,
	pub price: f64,
	pub symbol: Option<String>,
	pub timestamp: Option<i64>,
	pub confidence: f64,
	pub decimals: Option<i64>,
}

impl DefiLlamaPrice {
	pub fn is_above_threshold(&self) -> bool {
		self.confidence >= CONFIDENCE_THRESHOLD
	}
}

fn loose_int(value: Option<&Value>) -> Option<i64> {
	match value? {
		Value::Number(number) => number.as_i64(),
		Value::String(text) => text.parse().ok(),
		_ => None,
	}
}

/// Parses a `prices/current` payload.
pub fn parse_defillama_response(json: &Map<String, Value>) -> BTreeMap<String, DefiLlamaPrice> {
	let container = match json.get("coins") {
		Some(Value::Object(coins)) => coins,
		_ => json,
	};
	let mut prices = BTreeMap::new();
	for (key, value) in container {
		let key = key.trim();
		let Value::Object(value) = value else {
			continue;
		};
		if key.is_empty() {
			continue;
		}
		let Some(price) = coerce_f64(value.get("price")).filter(|p| p.is_finite()) else {
			continue;
		};
		prices.insert(
			key.to_owned(),
			DefiLlamaPrice {
				key: key.to_owned(),
				price,
				symbol: value
					.get("symbol")
					.and_then(Value::as_str)
					.map(str::to_owned),
				timestamp: loose_int(value.get("timestamp")),
				confidence: coerce_f64(value.get("confidence")).unwrap_or(0.0),
				decimals: loose_int(value.get("decimals")),
			},
		);
	}
	prices
}

/// Keeps quotes at or above the confidence threshold.
pub fn filter_by_confidence(
	prices: BTreeMap<String, DefiLlamaPrice>,
) -> BTreeMap<String, DefiLlamaPrice> {
	prices
		.into_iter()
		.filter(|(_, price)| price.confidence >= CONFIDENCE_THRESHOLD)
		.collect()
}

/// DefiLlama quotes for `coins` keys, all in one request.
pub async fn fetch_defillama(
	http: &dyn HttpTransport,
	coins: impl IntoIterator<Item = String>,
	warnings: &mut Vec<String>,
) -> BTreeMap<String, DefiLlamaPrice> {
	let coins = dedupe(coins);
	if coins.is_empty() {
		return BTreeMap::new();
	}
	vendor::record("defillama");
	let prefix = "DefiLlama prices/current";
	let request = HttpRequest::get(
		format!(
			"{DEFILLAMA_BASE}/{}",
			coins
				.iter()
				.map(|key| encode_component(key))
				.collect::<Vec<_>>()
				.join(",")
		),
		Duration::from_secs(15),
	)
	.header("accept", "application/json")
	.header("user-agent", "openbudget/wallets");
	let response = match http.send(request).await {
		Ok(response) => response,
		Err(HttpError::Timeout) => {
			warnings.push(format!("{prefix} request timed out."));
			return BTreeMap::new();
		}
		Err(HttpError::Network) => {
			warnings.push(format!("{prefix} request failed due to network error."));
			return BTreeMap::new();
		}
	};
	if !(200..=299).contains(&response.status) {
		warnings.push(format!("{prefix} returned HTTP {}.", response.status));
		return BTreeMap::new();
	}
	match serde_json::from_str::<Value>(&response.body) {
		Ok(Value::Object(decoded)) => parse_defillama_response(&decoded),
		Ok(_) => {
			warnings.push(format!("{prefix} returned an unexpected payload."));
			BTreeMap::new()
		}
		Err(_) => {
			warnings.push(format!("{prefix} response could not be parsed."));
			BTreeMap::new()
		}
	}
}

/// A quote's number as the old server wrote it: Dart's `double.toString`,
/// which keeps a `.0` on whole numbers.
pub fn price_text(price: f64) -> String {
	let text = format!("{price}");
	if text.contains('.') || text.contains('e') {
		text
	} else {
		format!("{text}.0")
	}
}

/// One price the service resolved, and whether it came from the cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedPrice {
	pub network: Network,
	pub asset_id: String,
	pub symbol: Option<String>,
	pub currency_code: String,
	pub unit_price: String,
	pub source: String,
	pub fetched_at: DateTime<Utc>,
	pub expires_at: DateTime<Utc>,
	pub is_cached: bool,
}

/// Resolves USD prices for `(network, asset id)` keys: fresh cache rows
/// first, then CoinGecko, then DefiLlama, writing what was fetched back to
/// the cache. Runs outside any transaction, because it calls the network.
///
/// # Errors
///
/// When the cache cannot be read or written.
pub async fn resolve(
	db: &Db,
	http: &dyn HttpTransport,
	keys_setting: &CoinGeckoKeys,
	keys: impl IntoIterator<Item = (Network, String)>,
	now: DateTime<Utc>,
) -> Result<HashMap<(Network, String), Option<ResolvedPrice>>, DbError> {
	resolve_with_warnings(db, http, keys_setting, keys, now, &mut Vec::new()).await
}

pub(super) async fn resolve_with_warnings(
	db: &Db,
	http: &dyn HttpTransport,
	keys_setting: &CoinGeckoKeys,
	keys: impl IntoIterator<Item = (Network, String)>,
	now: DateTime<Utc>,
	warnings: &mut Vec<String>,
) -> Result<HashMap<(Network, String), Option<ResolvedPrice>>, DbError> {
	let mut normalized: Vec<(Network, String)> = Vec::new();
	for (network, asset) in keys {
		let asset = asset.trim().to_owned();
		if !asset.is_empty() && !normalized.contains(&(network, asset.clone())) {
			normalized.push((network, asset));
		}
	}
	let mut result = HashMap::new();
	if normalized.is_empty() {
		return Ok(result);
	}
	let networks: Vec<String> = dedupe(normalized.iter().map(|(n, _)| n.name().to_owned()));
	let assets: Vec<String> = dedupe(normalized.iter().map(|(_, a)| a.clone()));
	let rows = AssetPrice::query()
		.filter(|t| t.network.in_list(networks) & t.asset_id.in_list(assets))
		.all(db)
		.await?;
	let mut misses = Vec::new();
	for key in &normalized {
		let cached = rows
			.iter()
			.find(|row| row.network == key.0.name() && row.asset_id == key.1);
		match cached {
			Some(row) if row.expires_at >= now => {
				result.insert(key.clone(), Some(resolved_from_row(key.0, row, true)));
			}
			_ => {
				result.insert(key.clone(), None);
				misses.push(key.clone());
			}
		}
	}
	if misses.is_empty() {
		return Ok(result);
	}

	let mut to_write: Vec<ResolvedPrice> = Vec::new();
	let mut native_ids = Vec::new();
	let mut by_platform: Vec<(&'static str, Vec<String>)> = Vec::new();
	for (network, asset) in &misses {
		if asset == "native" {
			if let Some(id) = network.coingecko_id() {
				native_ids.push(id.to_owned());
			}
		} else if let Some(platform) = network.coingecko_platform() {
			match by_platform.iter_mut().find(|(p, _)| *p == platform) {
				Some((_, list)) => list.push(asset.clone()),
				None => by_platform.push((platform, vec![asset.clone()])),
			}
		}
	}
	let native_prices = if native_ids.is_empty() {
		HashMap::new()
	} else {
		fetch_simple_prices(http, keys_setting, native_ids, warnings).await
	};
	let mut token_prices: HashMap<&'static str, HashMap<String, f64>> = HashMap::new();
	for (platform, contracts) in by_platform {
		let prices = fetch_token_prices(http, keys_setting, platform, contracts, warnings).await;
		token_prices.insert(platform, prices);
	}
	let fresh =
		|network: Network, asset: &str, price: f64, source: &str, symbol: Option<String>| {
			ResolvedPrice {
				network,
				asset_id: asset.to_owned(),
				symbol,
				currency_code: "USD".into(),
				unit_price: price_text(price),
				source: source.to_owned(),
				fetched_at: now,
				expires_at: now + CACHE_LIFETIME,
				is_cached: false,
			}
		};
	let mut still_missing = Vec::new();
	for (network, asset) in &misses {
		let price = if asset == "native" {
			network
				.coingecko_id()
				.and_then(|id| native_prices.get(id).copied())
		} else {
			network
				.coingecko_platform()
				.and_then(|platform| token_prices.get(platform))
				.and_then(|prices| prices.get(&asset.to_lowercase()).copied())
		};
		match price.filter(|price| *price > 0.0) {
			Some(price) => {
				let row = fresh(*network, asset, price, source::COINGECKO, None);
				result.insert((*network, asset.clone()), Some(row.clone()));
				to_write.push(row);
			}
			None => still_missing.push((*network, asset.clone())),
		}
	}
	if !still_missing.is_empty() {
		let mut dl_keys: Vec<String> = Vec::new();
		let mut original: HashMap<String, (Network, String)> = HashMap::new();
		for (network, asset) in &still_missing {
			let key = if asset == "native" && network.coingecko_id().is_some() {
				network.coingecko_id().map(|id| format!("coingecko:{id}"))
			} else {
				network
					.defillama_chain()
					.map(|chain| format!("{chain}:{asset}"))
			};
			if let Some(key) = key {
				if !dl_keys.contains(&key) {
					dl_keys.push(key.clone());
				}
				original.insert(key, (*network, asset.clone()));
			}
		}
		let quotes = if dl_keys.is_empty() {
			BTreeMap::new()
		} else {
			fetch_defillama(http, dl_keys, warnings).await
		};
		for (key, quote) in quotes {
			let Some((network, asset)) = original.get(&key) else {
				continue;
			};
			if quote.confidence < CONFIDENCE_THRESHOLD || quote.price <= 0.0 {
				continue;
			}
			let row = fresh(
				*network,
				asset,
				quote.price,
				source::DEFILLAMA,
				quote.symbol.clone(),
			);
			result.insert((*network, asset.clone()), Some(row.clone()));
			to_write.push(row);
		}
	}
	for row in &to_write {
		write_cache(db, row).await?;
	}
	Ok(result)
}

fn resolved_from_row(network: Network, row: &AssetPrice, is_cached: bool) -> ResolvedPrice {
	ResolvedPrice {
		network,
		asset_id: row.asset_id.clone(),
		symbol: row.symbol.clone(),
		currency_code: row.currency_code.clone(),
		unit_price: row.unit_price.clone(),
		source: row.source.clone(),
		fetched_at: row.fetched_at,
		expires_at: row.expires_at,
		is_cached,
	}
}

/// Inserts or replaces the cache row of one asset.
///
/// # Errors
///
/// When the row cannot be written.
pub async fn write_cache(
	db: &impl openbudget_db::Connection,
	row: &ResolvedPrice,
) -> Result<(), DbError> {
	let network = row.network.name().to_owned();
	let asset = row.asset_id.clone();
	let existing = AssetPrice::query()
		.filter(|t| t.network.eq(network.clone()) & t.asset_id.eq(asset.clone()))
		.first(db)
		.await?;
	match existing {
		Some(mut existing) => {
			existing.symbol = row.symbol.clone();
			existing.currency_code = row.currency_code.clone();
			existing.unit_price = row.unit_price.clone();
			existing.source = row.source.clone();
			existing.fetched_at = row.fetched_at;
			existing.expires_at = row.expires_at;
			existing.save(db).await?;
		}
		None => {
			NewAssetPrice {
				network,
				asset_id: asset,
				symbol: row.symbol.clone(),
				currency_code: row.currency_code.clone(),
				unit_price: row.unit_price.clone(),
				source: row.source.clone(),
				fetched_at: row.fetched_at,
				expires_at: row.expires_at,
			}
			.insert(db)
			.await?;
		}
	}
	Ok(())
}
