//! Ported from `test/unit/wallets/prices/coingecko_price_client_test.dart`,
//! `defillama_price_client_test.dart` and `price_service_test.dart`: the
//! price sources get asset ids only, the CoinGecko key travels in a header,
//! DefiLlama quotes below 0.9 confidence are dropped, and the 15-minute
//! cache answers before any request.

use chrono::DateTime;
use chrono::TimeZone;
use chrono::Utc;
use openbudget_db::AssetPrice;
use openbudget_db::Db;
use openbudget_db::NewAssetPrice;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use crate::wallets::http::FakeHttp;
use crate::wallets::http::HttpRequest;
use crate::wallets::http::HttpResponse;
use crate::wallets::network::Network;
use crate::wallets::prices::*;
use crate::wallets::provider::source;

const SIMPLE_NATIVES: &str = include_str!("fixtures/coingecko/simple_price_natives.json");
const TOKEN_ETHEREUM: &str = include_str!("fixtures/coingecko/simple_token_price_ethereum.json");
const DL_NATIVE_IDS: &str = include_str!("fixtures/defillama/prices_current_native_ids.json");
const DL_STABLECOINS: &str = include_str!("fixtures/defillama/prices_current_stablecoins.json");
const DL_TOKEN_CHAINS: &str = include_str!("fixtures/defillama/prices_current_token_chains.json");
const DL_UNTRACKED: &str = include_str!("fixtures/defillama/prices_current_untracked.json");

const PRO_KEY: &str = "pro-secret-key";
const DEMO_KEY: &str = "demo-secret-key";

fn object(text: &str) -> Map<String, Value> {
	match serde_json::from_str(text).unwrap() {
		Value::Object(map) => map,
		_ => panic!("fixture is not an object"),
	}
}

fn answering(body: &'static str) -> FakeHttp {
	FakeHttp::new(move |_| Ok(HttpResponse::ok(body)))
}

fn keys(pro: Option<&str>, demo: Option<&str>) -> CoinGeckoKeys {
	let pro = pro.map(str::to_owned);
	let demo = demo.map(str::to_owned);
	CoinGeckoKeys::from_settings(&move |name| {
		match name {
			PRO_SETTING => pro.clone(),
			DEMO_SETTING => demo.clone(),
			_ => None,
		}
	})
}

fn host(request: &HttpRequest) -> String {
	request
		.url
		.split("://")
		.nth(1)
		.and_then(|rest| rest.split('/').next())
		.unwrap_or_default()
		.to_owned()
}

fn query(request: &HttpRequest, name: &str) -> Option<String> {
	let (_, query) = request.url.split_once('?')?;
	query.split('&').find_map(|pair| {
		let (key, value) = pair.split_once('=')?;
		(key == name).then(|| value.to_owned())
	})
}

// ---- CoinGecko chunking ----

#[tokio::test]
async fn one_call_serves_515_ids() {
	let http = answering("{}");
	let ids = (0..515).map(|i| format!("id{i}"));
	fetch_simple_prices(&http, &CoinGeckoKeys::default(), ids, &mut Vec::new()).await;
	assert_eq!(http.seen().len(), 1);
}

#[tokio::test]
async fn ids_516_make_exactly_two_calls() {
	let http = answering("{}");
	let ids = (0..516).map(|i| format!("id{i}"));
	fetch_simple_prices(&http, &CoinGeckoKeys::default(), ids, &mut Vec::new()).await;
	assert_eq!(http.seen().len(), 2);
}

#[tokio::test]
async fn token_prices_chunk_at_515_too() {
	let http = answering("{}");
	let contracts = (0..516).map(|i| format!("0x{i:040}"));
	fetch_token_prices(
		&http,
		&CoinGeckoKeys::default(),
		"ethereum",
		contracts,
		&mut Vec::new(),
	)
	.await;
	assert_eq!(http.seen().len(), 2);
}

// ---- CoinGecko host and header selection ----

#[test]
fn pro_key_then_pro_host_and_x_cg_pro_api_key() {
	let keys = keys(Some(PRO_KEY), None);
	assert_eq!(keys.base_url(), "https://pro-api.coingecko.com/api/v3");
	assert_eq!(keys.header_name(), Some("x-cg-pro-api-key"));
	assert_eq!(keys.api_key(), Some(PRO_KEY));
}

#[test]
fn only_demo_key_then_demo_host_and_x_cg_demo_api_key() {
	let keys = keys(None, Some(DEMO_KEY));
	assert_eq!(keys.base_url(), "https://api.coingecko.com/api/v3");
	assert_eq!(keys.header_name(), Some("x-cg-demo-api-key"));
}

#[test]
fn both_keys_then_pro() {
	let keys = keys(Some(PRO_KEY), Some(DEMO_KEY));
	assert_eq!(keys.base_url(), "https://pro-api.coingecko.com/api/v3");
	assert_eq!(keys.header_name(), Some("x-cg-pro-api-key"));
	assert_eq!(keys.api_key(), Some(PRO_KEY));
}

#[tokio::test]
async fn key_never_appears_in_error_message() {
	let http = FakeHttp::new(|_| Ok(HttpResponse::status(401, "nope")));
	let mut warnings = Vec::new();
	fetch_simple_prices(
		&http,
		&keys(Some(PRO_KEY), None),
		["bitcoin".to_owned()],
		&mut warnings,
	)
	.await;
	let joined = warnings.join("\n");
	assert!(!joined.contains(PRO_KEY));
	assert!(joined.contains("HTTP 401"));
}

#[tokio::test]
async fn key_travels_in_header_not_url() {
	let http = answering("{}");
	fetch_simple_prices(
		&http,
		&keys(Some(PRO_KEY), None),
		["bitcoin".to_owned()],
		&mut Vec::new(),
	)
	.await;
	let seen = http.seen();
	assert_eq!(seen.len(), 1);
	assert_eq!(seen[0].header_value("x-cg-pro-api-key"), Some(PRO_KEY));
	assert!(!seen[0].url.contains(PRO_KEY));
}

// ---- CoinGecko parsing ----

#[test]
fn parses_simple_price_fixture() {
	let parsed = parse_simple_price_response(&object(SIMPLE_NATIVES), "usd");
	assert_eq!(parsed.len(), 15);
	assert_eq!(parsed["bitcoin"], 68830.0);
	assert_eq!(parsed["ethereum"], 1940.13);
}

#[test]
fn parses_token_price_fixture() {
	let parsed = parse_token_price_response(&object(TOKEN_ETHEREUM), "usd");
	assert_eq!(parsed.len(), 1);
	assert_eq!(
		parsed["0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48"],
		0.999551
	);
}

#[tokio::test]
async fn fixture_parse_via_fetch_simple_prices_maps_ids_to_prices() {
	let http = answering(SIMPLE_NATIVES);
	let prices = fetch_simple_prices(
		&http,
		&CoinGeckoKeys::default(),
		["bitcoin".to_owned(), "ethereum".to_owned()],
		&mut Vec::new(),
	)
	.await;
	assert_eq!(prices["bitcoin"], 68830.0);
	assert_eq!(prices["ethereum"], 1940.13);
}

// ---- CoinGecko: a symbol is never a key ----

#[tokio::test]
async fn request_url_contains_contract_not_bare_symbol() {
	let http = answering("{}");
	let contract = "0x1234567890123456789012345678901234567890";
	fetch_token_prices(
		&http,
		&CoinGeckoKeys::default(),
		"ethereum",
		[contract.to_owned()],
		&mut Vec::new(),
	)
	.await;
	let seen = http.seen();
	assert_eq!(seen.len(), 1);
	assert_eq!(
		query(&seen[0], "contract_addresses").as_deref(),
		Some(contract)
	);
	assert!(!seen[0].url.contains("USDC"));
}

// ---- DefiLlama threshold ----

#[test]
fn below_threshold_ignored_at_or_above_used() {
	let input = json!({
		"coins": {
			"low": {"price": 10.0, "confidence": 0.85},
			"edge": {"price": 10.0, "confidence": 0.9},
			"high": {"price": 10.0, "confidence": 0.999},
		},
	});
	let parsed = parse_defillama_response(input.as_object().unwrap());
	assert!(parsed["edge"].is_above_threshold());
	let filtered = filter_by_confidence(parsed);
	assert!(!filtered.contains_key("low"));
	assert!(filtered.contains_key("edge"));
	assert!(filtered.contains_key("high"));
}

#[test]
fn confidence_threshold_is_0_9() {
	assert_eq!(CONFIDENCE_THRESHOLD, 0.9);
}

// ---- DefiLlama fixtures ----

fn expect_fixture_parses(body: &str, count: usize) {
	let parsed = parse_defillama_response(&object(body));
	assert_eq!(parsed.len(), count);
	for price in parsed.values() {
		assert!(price.price > 0.0);
		assert!(price.confidence >= 0.0);
	}
}

#[test]
fn parses_prices_current_native_ids_json() {
	expect_fixture_parses(DL_NATIVE_IDS, 14);
}

#[test]
fn parses_prices_current_stablecoins_json() {
	expect_fixture_parses(DL_STABLECOINS, 9);
}

#[test]
fn parses_prices_current_token_chains_json() {
	expect_fixture_parses(DL_TOKEN_CHAINS, 3);
}

#[test]
fn parses_prices_current_untracked_json() {
	expect_fixture_parses(DL_UNTRACKED, 0);
}

#[test]
fn token_chains_fixture_keeps_0_9_entry_at_threshold() {
	let parsed = parse_defillama_response(&object(DL_TOKEN_CHAINS));
	// TON USDT at exactly 0.9 is included.
	assert_eq!(filter_by_confidence(parsed).len(), 3);
}

#[tokio::test]
async fn fetch_prices_uses_fixture_and_returns_confidences() {
	let http = answering(DL_STABLECOINS);
	let prices = fetch_defillama(
		&http,
		["ethereum:0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48".to_owned()],
		&mut Vec::new(),
	)
	.await;
	assert_eq!(prices.len(), 9);
	assert!(prices.values().next().unwrap().confidence >= 0.9);
}

// ---- DefiLlama privacy ----

#[tokio::test]
async fn defillama_encodes_each_key_as_one_path_component() {
	let http = answering(r#"{"coins":{}}"#);
	fetch_defillama(
		&http,
		["coingecko:bitcoin".into(), "xrpl:USD.rA/b?#".into()],
		&mut Vec::new(),
	)
	.await;
	let seen = http.seen();
	assert_eq!(seen.len(), 1);
	assert!(
		seen[0]
			.url
			.ends_with("/coingecko%3Abitcoin,xrpl%3AUSD.rA%2Fb%3F%23")
	);
}

// ---- Price service ----

fn noon() -> DateTime<Utc> {
	Utc.with_ymd_and_hms(2026, 11, 13, 12, 0, 0).unwrap()
}

fn eth(asset: &str) -> (Network, String) {
	(Network::EthereumMainnet, asset.to_owned())
}

async fn cache(db: &Db, asset: &str, unit_price: &str, fetched_at: DateTime<Utc>) {
	NewAssetPrice {
		network: "ethereumMainnet".into(),
		asset_id: asset.into(),
		symbol: None,
		currency_code: "USD".into(),
		unit_price: unit_price.into(),
		source: source::COINGECKO.into(),
		fetched_at,
		expires_at: fetched_at + chrono::Duration::minutes(15),
	}
	.insert(db)
	.await
	.unwrap();
}

/// Answers DefiLlama with `llama` and CoinGecko with `gecko`.
fn both(gecko: String, llama: String) -> FakeHttp {
	FakeHttp::new(move |request| {
		if host(request).contains("llama") {
			Ok(HttpResponse::ok(llama.clone()))
		} else {
			Ok(HttpResponse::ok(gecko.clone()))
		}
	})
}

#[tokio::test]
async fn fresh_cache_hit_makes_no_http_call() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	cache(&db, "native", "123.45", noon()).await;
	let http = FakeHttp::unreachable();
	let result = resolve(
		&db,
		&http,
		&CoinGeckoKeys::default(),
		[eth("native")],
		noon(),
	)
	.await
	.unwrap();
	assert!(http.seen().is_empty());
	let row = result[&eth("native")].as_ref().unwrap();
	assert_eq!(row.unit_price, "123.45");
	assert_eq!(row.source, source::COINGECKO);
}

#[tokio::test]
async fn expired_cache_triggers_call_and_rewrites_cache() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	cache(&db, "native", "1.0", noon() - chrono::Duration::hours(1)).await;
	let http = answering(SIMPLE_NATIVES);
	let result = resolve(
		&db,
		&http,
		&CoinGeckoKeys::default(),
		[eth("native")],
		noon(),
	)
	.await
	.unwrap();
	assert!(!http.seen().is_empty());
	let row = result[&eth("native")].as_ref().unwrap();
	assert_eq!(row.source, source::COINGECKO);
	assert_eq!(row.unit_price, "1940.13");
	assert_eq!(row.expires_at, noon() + chrono::Duration::minutes(15));
	let rows = AssetPrice::query()
		.filter(|t| t.network.eq("ethereumMainnet".to_owned()) & t.asset_id.eq("native".to_owned()))
		.all(&db)
		.await
		.unwrap();
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].expires_at, noon() + chrono::Duration::minutes(15));
	assert_eq!(rows[0].unit_price, "1940.13");
}

#[tokio::test]
async fn coingecko_wins_when_both_answer() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let http = both(SIMPLE_NATIVES.into(), DL_NATIVE_IDS.into());
	let result = resolve(
		&db,
		&http,
		&CoinGeckoKeys::default(),
		[eth("native")],
		noon(),
	)
	.await
	.unwrap();
	assert_eq!(
		result[&eth("native")].as_ref().unwrap().source,
		source::COINGECKO
	);
}

#[tokio::test]
async fn defillama_below_threshold_ignored() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let contract = "0x1111111111111111111111111111111111111111";
	let llama =
		json!({"coins": {format!("ethereum:{contract}"): {"price": 5.0, "confidence": 0.8}}});
	let http = both("{}".into(), llama.to_string());
	let result = resolve(
		&db,
		&http,
		&CoinGeckoKeys::default(),
		[eth(contract)],
		noon(),
	)
	.await
	.unwrap();
	assert!(result[&eth(contract)].is_none());
}

#[tokio::test]
async fn defillama_at_or_above_threshold_used_with_defillama_source() {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let contract = "0x2222222222222222222222222222222222222222";
	let llama =
		json!({"coins": {format!("ethereum:{contract}"): {"price": 7.5, "confidence": 0.95}}});
	let http = both("{}".into(), llama.to_string());
	let result = resolve(
		&db,
		&http,
		&CoinGeckoKeys::default(),
		[eth(contract)],
		noon(),
	)
	.await
	.unwrap();
	let row = result[&eth(contract)].as_ref().unwrap();
	assert_eq!(row.source, source::DEFILLAMA);
	assert_eq!(row.unit_price, "7.5");
}

#[tokio::test]
async fn symbol_never_used_as_key_contract_only_request() {
	check_evm_requests(
		"0x9999999999999999999999999999999999999999",
		"0x3333333333333333333333333333333333333333",
	)
	.await;
}

#[tokio::test]
async fn no_address_appears_in_any_price_request() {
	check_evm_requests("0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "native").await;
}

async fn check_evm_requests(wallet: &str, asset: &str) {
	use std::sync::Arc;

	use super::support::*;
	use crate::wallets::network::ChainFamily;
	let mut book = Book::new().await;
	let mut token = holding_on(
		Network::EthereumMainnet,
		asset,
		18,
		"1000000000000000000",
		None,
	);
	token.symbol = Some("USDC".into());
	let provider = Scripted::fixed(snapshot_on(
		Network::EthereumMainnet,
		Some(vec![token]),
		vec![],
	));
	book.register(ChainFamily::Evm, provider.clone());
	let http = Arc::new(both("{}".into(), r#"{"coins":{}}"#.into()));
	book.wallets.http = http.clone();
	let connected = book
		.wallets
		.connect(
			book.caller(),
			book.entity.id,
			Network::EthereumMainnet,
			wallet,
			None,
			None,
			None,
		)
		.await
		.unwrap();
	assert_eq!(
		provider.requests.lock().unwrap()[0].address.to_lowercase(),
		wallet
	);
	book.wallets
		.revalue(book.caller(), connected.id, None)
		.await
		.unwrap();
	let seen = http.seen();
	assert!(seen.iter().any(|r| host(r).contains("llama")));
	assert!(seen.iter().any(|r| host(r).contains("coingecko")));
	for r in seen {
		let request = format!("{} {:?} {:?}", r.url, r.headers, r.body).to_lowercase();
		assert!(!request.contains(wallet));
		assert!(!request.contains("usdc"));
	}
}

#[tokio::test]
async fn solana_sync_and_revaluation_send_wallet_only_to_helius() {
	use std::sync::Arc;

	use super::support::Book;
	use super::support::MINT;
	use super::support::WALLET_A;
	let mut book = Book::new().await;
	book.wallets.factory = None;
	book.set_setting("HELIUS_API_KEY", " padded ");
	let http = Arc::new(FakeHttp::new(|r| {
		let body = if r.url.contains("/transactions?") {
			"[]".to_owned()
		} else if r.url.contains("/balances?") {
			json!({"nativeBalance":10,"tokens":[{"mint":"abc雪abcdefgh雪","amount":3,"decimals":0}]}).to_string()
		} else if r.url.contains("helius-rpc") {
			json!({"result":{"items":[{"id":MINT,"interface":"V1_NFT"}]}}).to_string()
		} else if host(r).contains("jup.ag") {
			json!({"So11111111111111111111111111111111111111112":{"price":"100"}}).to_string()
		} else if r.url.contains("/activities?") {
			"[]".into()
		} else if r.url.contains("/v2/tokens/") {
			json!({"collection":"a/b?# %"}).to_string()
		} else {
			"{}".into()
		};
		Ok(HttpResponse::ok(body))
	}));
	book.wallets.http = http.clone();
	let wallet = book.connect_as(WALLET_A, None).await.unwrap();
	assert_eq!(wallet.sync_status, "synced");
	book.wallets
		.revalue(book.caller(), wallet.id, None)
		.await
		.unwrap();
	let requests = http.seen();
	for vendor in ["helius", "jup.ag", "magiceden", "coingecko", "llama"] {
		assert!(
			requests.iter().any(|r| host(r).contains(vendor)),
			"missing {vendor}"
		);
	}
	for r in &requests {
		let outbound = format!("{} {:?} {:?}", r.url, r.headers, r.body);
		if host(r).contains("helius") {
			assert!(outbound.contains(WALLET_A));
			assert!(r.url.contains("api-key=padded"));
		} else {
			assert!(!outbound.contains(WALLET_A));
			assert!(!outbound.contains("padded"));
		}
	}
	assert!(
		requests
			.iter()
			.any(|r| r.url.contains("/collections/a%2Fb%3F%23%20%25/stats"))
	);
}
