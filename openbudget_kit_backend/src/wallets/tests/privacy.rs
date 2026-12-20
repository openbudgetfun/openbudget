//! Port of `privacy_test.dart`: every failure path of every vendor client
//! leaves its warnings and errors free of the address, the API key, any
//! extended key, the word "descriptor" and any URL; and each request
//! carries only what the vendor needs.

use std::sync::Arc;
use std::sync::Mutex;

use chrono::DateTime;
use chrono::Utc;
use serde_json::json;

use super::support::utc;
use crate::wallets::bitcoin::BitcoinProvider;
use crate::wallets::bitcoin::EsploraClient;
use crate::wallets::http::FakeHttp;
use crate::wallets::http::HttpError;
use crate::wallets::http::HttpRequest;
use crate::wallets::http::HttpResponse;
use crate::wallets::jupiter;
use crate::wallets::magic_eden;
use crate::wallets::network::Network;
use crate::wallets::prices;
use crate::wallets::provider::ReadRequest;
use crate::wallets::provider::WalletProvider;
use crate::wallets::solana::HeliusClient;
use crate::wallets::solana::HeliusHosts;
use crate::wallets::solana::SolanaProvider;
use crate::wallets::xrpl::XrplClient;
use crate::wallets::xrpl::XrplProvider;

const TEST_ADDRESS: &str = "9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin";
const API_KEY: &str = "super-secret-api-key";
const XPUB: &str = "xpub661MyMwAqRbcFtXgS5sYJABqqG9YLmC4Q1Rdap9gSE8NqtwybGhePY2gZ29ESFjqJoCu1Rupje8YtGqsefD265TMg7usUDFdp6W1EGMcet8";

/// An extended public key: a `[xyz]pub` prefix and 20 or more base58
/// characters.
fn has_extended_key(output: &str) -> bool {
	let bytes = output.as_bytes();
	(0..bytes.len().saturating_sub(3)).any(|i| {
		matches!(bytes[i], b'x' | b'y' | b'z')
			&& &bytes[i + 1..i + 4] == b"pub"
			&& bytes[i + 4..]
				.iter()
				.take_while(|c| {
					c.is_ascii_alphanumeric() && !matches!(c, b'0' | b'O' | b'I' | b'l')
				})
				.count()
				>= 20
	})
}

fn contains_forbidden(output: &str) -> bool {
	let lower = output.to_lowercase();
	lower.contains(&TEST_ADDRESS.to_lowercase())
		|| lower.contains(API_KEY)
		|| has_extended_key(output)
		|| lower.contains("descriptor")
		|| lower.contains("http://")
		|| lower.contains("https://")
}

fn assert_clean(captured: &[String]) {
	for entry in captured {
		assert!(
			!contains_forbidden(entry),
			"Captured output leaked forbidden data: {entry}"
		);
	}
}

/// Answers each scripted failure in turn: 400, 429, 500, a malformed body
/// and a timeout.
fn failure_modes() -> Vec<FakeHttp> {
	let mut modes: Vec<FakeHttp> = [400u16, 429, 500]
		.into_iter()
		.map(|status| {
			FakeHttp::new(move |_| Ok(HttpResponse::status(status, r#"{"error":"nope"}"#)))
		})
		.collect();
	modes.push(FakeHttp::new(|_| Ok(HttpResponse::ok("{not json"))));
	modes.push(FakeHttp::new(|_| Err(HttpError::Timeout)));
	modes
}

fn solana_request(address: &str) -> ReadRequest {
	ReadRequest::new(
		Network::SolanaMainnet,
		vec![Network::SolanaMainnet],
		address,
	)
}

/// An Esplora client on a clock that only moves when it waits.
fn esplora(http: FakeHttp) -> EsploraClient {
	let now: Arc<Mutex<DateTime<Utc>>> = Arc::new(Mutex::new(utc(2026, 1, 1)));
	let clock_now = now.clone();
	EsploraClient::new(
		vec!["https://mempool.space/api".into()],
		Arc::new(http),
		Arc::new(move || *clock_now.lock().unwrap()),
		Arc::new(move |duration| {
			let mut now = now.lock().unwrap();
			*now += chrono::Duration::from_std(duration).unwrap();
			Box::pin(async {})
		}),
	)
}

fn serialized(request: &HttpRequest) -> String {
	format!("{} {:?}", request.url, request.headers).to_lowercase()
}

// privacy: provider failure paths

#[tokio::test]
async fn jupiter_price_client_failure_paths_are_clean() {
	let mut captured = Vec::new();
	for http in failure_modes() {
		jupiter::fetch_usd_prices(&http, [TEST_ADDRESS.to_owned()], &mut captured).await;
	}
	assert!(!captured.is_empty());
	assert_clean(&captured);
}

#[tokio::test]
async fn magic_eden_price_client_failure_paths_are_clean() {
	let mut captured = Vec::new();
	for http in failure_modes() {
		magic_eden::fetch_usd_quotes(
			&http,
			[TEST_ADDRESS.to_owned()],
			Some(100.0),
			25,
			&mut captured,
		)
		.await;
	}
	assert_clean(&captured);
}

#[tokio::test]
async fn solana_provider_failure_paths_are_clean() {
	let mut captured = Vec::new();
	for http in failure_modes() {
		let http = Arc::new(http);
		let provider = SolanaProvider::new(
			HeliusClient::new(
				http.clone(),
				API_KEY.into(),
				HeliusHosts::for_network(Network::SolanaMainnet),
			),
			http,
			Arc::new(|| utc(2026, 1, 1)),
		);
		match provider.fetch_snapshot(&solana_request(TEST_ADDRESS)).await {
			Ok(snapshot) => captured.extend(snapshot.warnings),
			Err(error) => captured.push(error.to_string()),
		}
	}
	assert_eq!(captured.len(), 5);
	assert_clean(&captured);
}

// privacy: HTTP request shape

#[tokio::test]
async fn jupiter_request_carries_only_the_address_and_no_extra_headers() {
	let http = FakeHttp::new(|_| Ok(HttpResponse::ok("{}")));
	jupiter::fetch_usd_prices(&http, [TEST_ADDRESS.to_owned()], &mut Vec::new()).await;
	let requests = http.seen();
	assert!(!requests.is_empty());
	for request in requests {
		let text = serialized(&request);
		assert!(text.contains(&TEST_ADDRESS.to_lowercase()));
		for word in ["userid", "user_id", "entity", "email"] {
			assert!(!text.contains(word), "{text}");
		}
		assert_eq!(request.header_value("x-user-id"), None);
		assert_eq!(request.header_value("authorization"), None);
	}
}

#[tokio::test]
async fn magic_eden_request_carries_only_the_address_and_a_generic_user_agent() {
	let http = FakeHttp::new(|_| Ok(HttpResponse::ok("{}")));
	magic_eden::fetch_usd_quotes(
		&http,
		[TEST_ADDRESS.to_owned()],
		Some(100.0),
		25,
		&mut Vec::new(),
	)
	.await;
	let requests = http.seen();
	assert!(!requests.is_empty());
	for request in requests {
		let text = serialized(&request);
		assert!(text.contains(&TEST_ADDRESS.to_lowercase()));
		for word in ["userid", "user_id", "entity", "email"] {
			assert!(!text.contains(word), "{text}");
		}
	}
}

#[tokio::test]
async fn helius_request_carries_the_address_and_key_but_no_user_data() {
	let http = Arc::new(FakeHttp::new(|_| Ok(HttpResponse::ok("{}"))));
	let helius = HeliusClient::new(
		http.clone(),
		API_KEY.into(),
		HeliusHosts::for_network(Network::SolanaMainnet),
	);
	// Parsing may fail; the request was still captured.
	let _ = helius.balances(TEST_ADDRESS).await;
	let requests = http.seen();
	assert!(!requests.is_empty());
	for request in requests {
		let text = format!("{} {:?}", request.url, request.headers);
		assert!(text.contains(TEST_ADDRESS));
		for word in ["user", "entity", "email"] {
			assert!(!text.contains(word), "{text}");
		}
	}
}

// privacy: bitcoin/esplora failure paths

#[tokio::test]
async fn esplora_client_failure_paths_are_clean() {
	let mut captured = Vec::new();
	for http in failure_modes() {
		if let Err(error) = esplora(http).fetch_address(TEST_ADDRESS).await {
			captured.push(error.to_string());
		}
	}
	// An extended key must never appear in captured output.
	let client = esplora(FakeHttp::new(|_| Ok(HttpResponse::status(500, "err"))));
	if let Err(error) = client.fetch_address(XPUB).await {
		captured.push(error.to_string());
	}
	assert!(!captured.is_empty());
	assert_clean(&captured);
}

#[tokio::test]
async fn bitcoin_provider_refuses_xpub_without_leaking() {
	let client = esplora(FakeHttp::new(|_| Ok(HttpResponse::ok("{}"))));
	let provider = BitcoinProvider::new(Arc::new(client));
	let request = ReadRequest::new(Network::BitcoinMainnet, vec![Network::BitcoinMainnet], XPUB);
	let mut captured = Vec::new();
	match provider.fetch_snapshot(&request).await {
		Ok(snapshot) => captured.extend(snapshot.warnings),
		Err(error) => captured.push(error.to_string()),
	}
	assert_clean(&captured);
}

// privacy: xrpl failure paths

#[tokio::test]
async fn xrpl_client_failure_paths_are_clean() {
	let mut captured = Vec::new();
	let mut modes: Vec<FakeHttp> = [400u16, 429, 500]
		.into_iter()
		.map(|status| {
			FakeHttp::new(move |_| {
				Ok(HttpResponse::status(
					status,
					r#"{"result":{"error":"nope"}}"#,
				))
			})
		})
		.collect();
	modes.push(FakeHttp::new(|_| Ok(HttpResponse::ok("{not json"))));
	modes.push(FakeHttp::new(|_| Err(HttpError::Timeout)));
	for http in modes {
		let client = XrplClient::new(vec!["https://xrplcluster.com".into()], Arc::new(http));
		if let Err(error) = client
			.call("account_info", json!({"account": TEST_ADDRESS}))
			.await
		{
			captured.push(error.to_string());
		}
	}
	assert!(!captured.is_empty());
	assert_clean(&captured);
}

#[tokio::test]
async fn xrpl_provider_failure_paths_are_clean() {
	let http = FakeHttp::new(|_| Ok(HttpResponse::status(500, r#"{"result":{"error":"nope"}}"#)));
	let provider = XrplProvider::new(XrplClient::new(
		vec!["https://xrplcluster.com".into()],
		Arc::new(http),
	));
	let request = ReadRequest::new(
		Network::XrplMainnet,
		vec![Network::XrplMainnet],
		TEST_ADDRESS,
	);
	let mut captured = Vec::new();
	match provider.fetch_snapshot(&request).await {
		Ok(snapshot) => {
			captured.extend(snapshot.warnings);
			captured.extend(snapshot.failed_networks.into_values());
		}
		Err(error) => captured.push(error.to_string()),
	}
	assert!(!captured.is_empty());
	assert_clean(&captured);
}

// privacy: coingecko failure paths

#[tokio::test]
async fn coingecko_client_failure_paths_are_clean() {
	let keys = prices::CoinGeckoKeys::from_settings(&|name| {
		(name == prices::PRO_SETTING).then(|| API_KEY.to_owned())
	});
	let mut captured = Vec::new();
	for http in failure_modes() {
		prices::fetch_simple_prices(&http, &keys, ["bitcoin".to_owned()], &mut captured).await;
	}
	assert!(!captured.is_empty());
	assert_clean(&captured);
}

// privacy: defillama failure paths

#[tokio::test]
async fn defillama_client_failure_paths_are_clean() {
	let mut captured = Vec::new();
	for http in failure_modes() {
		prices::fetch_defillama(&http, ["coingecko:bitcoin".to_owned()], &mut captured).await;
	}
	assert!(!captured.is_empty());
	assert_clean(&captured);
}

// privacy: HTTP request shape (extra vendors)

#[tokio::test]
async fn esplora_request_carries_only_the_address() {
	let http = FakeHttp::new(|_| {
		Ok(HttpResponse::ok(
			r#"{"chain_stats":{"funded_txo_sum":0,"spent_txo_sum":0},"mempool_stats":{"funded_txo_sum":0,"spent_txo_sum":0}}"#,
		))
	});
	esplora(http.clone())
		.fetch_address(TEST_ADDRESS)
		.await
		.unwrap();
	let requests = http.seen();
	assert!(!requests.is_empty());
	for request in requests {
		assert!(request.url.contains(TEST_ADDRESS));
		assert!(
			request.headers.is_empty() || request.headers.iter().all(|(k, _)| k != "authorization")
		);
	}
}
