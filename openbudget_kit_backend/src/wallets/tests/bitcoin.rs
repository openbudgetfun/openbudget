//! Ported from `test/unit/wallets/bitcoin/esplora_client_test.dart` and
//! `bitcoin_wallet_provider_test.dart`.

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use chrono::DateTime;
use chrono::TimeZone;
use chrono::Utc;
use num_bigint::BigInt;
use serde_json::json;

use crate::wallets::bitcoin::*;
use crate::wallets::http::FakeHttp;
use crate::wallets::http::HttpError;
use crate::wallets::http::HttpRequest;
use crate::wallets::http::HttpResponse;
use crate::wallets::network::Network;
use crate::wallets::provider::ReadRequest;
use crate::wallets::provider::WalletProvider;

const GENESIS: &str = include_str!("fixtures/esplora/mempool_space_address_genesis.json");
const BITPAY: &str = include_str!("fixtures/esplora/blockstream_address_bitpay.json");

type Respond = dyn Fn(&HttpRequest, usize) -> Result<HttpResponse, HttpError> + Send + Sync;

/// A client on a fake clock that only moves when the injected delay moves
/// it, so a pacing bug that loops would hang instead of passing.
struct Harness {
	client: EsploraClient,
	http: FakeHttp,
	waits: Arc<Mutex<Vec<Duration>>>,
	now: Arc<Mutex<DateTime<Utc>>>,
}

fn harness(base_urls: Option<Vec<&str>>, respond: Box<Respond>) -> Harness {
	let count = Arc::new(Mutex::new(0usize));
	let http = FakeHttp::new(move |request| {
		let mut seen = count.lock().unwrap();
		*seen += 1;
		respond(request, *seen)
	});
	let now = Arc::new(Mutex::new(
		Utc.with_ymd_and_hms(2026, 11, 13, 12, 0, 0).unwrap(),
	));
	let waits = Arc::new(Mutex::new(Vec::new()));
	let clock_now = now.clone();
	let delay_now = now.clone();
	let delay_waits = waits.clone();
	let urls = base_urls
		.unwrap_or(DEFAULT_BASE_URLS.to_vec())
		.into_iter()
		.map(str::to_owned)
		.collect();
	let client = EsploraClient::new(
		urls,
		Arc::new(http.clone()),
		Arc::new(move || *clock_now.lock().unwrap()),
		Arc::new(move |duration| {
			delay_waits.lock().unwrap().push(duration);
			let mut now = delay_now.lock().unwrap();
			*now += chrono::Duration::from_std(duration).unwrap();
			Box::pin(async {})
		}),
	);
	Harness {
		client,
		http,
		waits,
		now,
	}
}

fn body(funded: i64) -> HttpResponse {
	HttpResponse::ok(
		json!({"chain_stats":{"funded_txo_sum":funded,"spent_txo_sum":0},"mempool_stats":{"funded_txo_sum":0,"spent_txo_sum":0}})
			.to_string(),
	)
}

fn too_many(retry_after: Option<&str>) -> HttpResponse {
	let mut response = HttpResponse::status(429, "rate limited");
	if let Some(value) = retry_after {
		response.headers.push(("retry-after".into(), value.into()));
	}
	response
}

fn host(request: &HttpRequest) -> String {
	url::Url::parse(&request.url)
		.unwrap()
		.host_str()
		.unwrap()
		.to_owned()
}

fn hosts(harness: &Harness) -> Vec<String> {
	harness.http.seen().iter().map(host).collect()
}

#[test]
fn when_built_without_arguments_then_mempool_space_comes_first_and_blockstream_second() {
	let h = harness(None, Box::new(|_, _| Ok(HttpResponse::status(200, ""))));
	assert_eq!(
		h.client.base_urls(),
		["https://mempool.space/api", "https://blockstream.info/api"]
	);
}

#[test]
#[should_panic(expected = "must not be empty")]
fn when_built_with_an_empty_host_list_then_that_is_an_error() {
	let _ = harness(Some(vec![]), Box::new(|_, _| unreachable!()));
}

#[tokio::test]
async fn when_an_address_is_fetched_then_it_is_one_encoded_path_segment() {
	let h = harness(None, Box::new(|_, _| Ok(body(100))));
	h.client
		.fetch_address("1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa")
		.await
		.unwrap();
	let seen = h.http.seen();
	let url = url::Url::parse(&seen[0].url).unwrap();
	assert_eq!(url.host_str(), Some("mempool.space"));
	assert_eq!(
		url.path(),
		"/api/address/1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa"
	);
	assert_eq!(seen.len(), 1);
}

#[test]
fn genesis_fixture_when_parsed_then_funded_minus_spent_holds_in_both_stat_groups() {
	let summary = parse_address_body(GENESIS).unwrap();
	assert_eq!(summary.confirmed_sats(), BigInt::from(5_771_135_349u64));
	assert_eq!(summary.mempool_sats(), BigInt::from(546));
	assert_eq!(summary.total_sats(), BigInt::from(5_771_135_895u64));
	assert_eq!(
		summary.total_sats(),
		&summary.chain_stats.funded_sats - &summary.chain_stats.spent_sats
			+ &summary.mempool_stats.funded_sats
			- &summary.mempool_stats.spent_sats
	);
}

#[test]
fn bitpay_fixture_when_parsed_then_spent_outputs_reduce_the_balance() {
	let summary = parse_address_body(BITPAY).unwrap();
	assert_eq!(summary.confirmed_sats(), BigInt::from(58942));
	assert_eq!(summary.mempool_sats(), BigInt::from(0));
	assert_eq!(summary.total_sats(), BigInt::from(58942));
}

#[tokio::test]
async fn malformed_payload_when_the_body_is_wrong_then_the_failure_is_plain_words() {
	for (name, payload) in [
		("not JSON at all", "zzz"),
		("a JSON list", "[]"),
		("missing stat groups", r#"{"address":"x"}"#),
		(
			"a string sum",
			r#"{"chain_stats":{"funded_txo_sum":"many"},"mempool_stats":{"funded_txo_sum":0,"spent_txo_sum":0}}"#,
		),
		(
			"a negative sum",
			r#"{"chain_stats":{"funded_txo_sum":-5,"spent_txo_sum":0},"mempool_stats":{"funded_txo_sum":0,"spent_txo_sum":0}}"#,
		),
	] {
		let payload = payload.to_owned();
		let h = harness(
			None,
			Box::new(move |_, _| Ok(HttpResponse::ok(payload.clone()))),
		);
		let error = h
			.client
			.fetch_address("1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa")
			.await
			.unwrap_err();
		assert_eq!(
			error.0, "The Bitcoin service sent data OpenBudget could not read. Try again later.",
			"{name}"
		);
	}
}

#[tokio::test]
async fn retry_after_then_the_same_host_is_retried_after_that_wait_and_no_other_host_is_called() {
	let h = harness(
		None,
		Box::new(|_, seen| {
			Ok(if seen == 1 {
				too_many(Some("3"))
			} else {
				body(1)
			})
		}),
	);
	let summary = h.client.fetch_address("bc1qtest0000").await.unwrap();
	assert_eq!(summary.total_sats(), BigInt::from(1));
	assert_eq!(hosts(&h), ["mempool.space", "mempool.space"]);
	assert_eq!(*h.waits.lock().unwrap(), [Duration::from_secs(3)]);
}

#[tokio::test]
async fn no_retry_after_then_the_second_host_answers() {
	let h = harness(
		None,
		Box::new(|request, _| {
			Ok(if host(request) == "mempool.space" {
				too_many(None)
			} else {
				body(2)
			})
		}),
	);
	let summary = h.client.fetch_address("bc1qtest0000").await.unwrap();
	assert_eq!(summary.total_sats(), BigInt::from(2));
	assert_eq!(hosts(&h), ["mempool.space", "blockstream.info"]);
	assert!(h.waits.lock().unwrap().is_empty());
}

#[tokio::test]
async fn when_the_same_host_retry_is_refused_again_then_the_client_fails_over_after_honouring_the_header_once()
 {
	let h = harness(
		None,
		Box::new(|_, seen| {
			Ok(if seen <= 2 {
				too_many(Some("1"))
			} else {
				body(3)
			})
		}),
	);
	let summary = h.client.fetch_address("bc1qtest0000").await.unwrap();
	assert_eq!(summary.total_sats(), BigInt::from(3));
	assert_eq!(
		hosts(&h),
		["mempool.space", "mempool.space", "blockstream.info"]
	);
	assert_eq!(*h.waits.lock().unwrap(), [Duration::from_secs(1)]);
}

#[tokio::test]
async fn when_every_host_is_rate_limited_then_the_failure_says_so_in_plain_words() {
	let h = harness(None, Box::new(|_, _| Ok(too_many(None))));
	let error = h.client.fetch_address("bc1qtest0000").await.unwrap_err();
	assert_eq!(
		error.0,
		"The Bitcoin service is rate limiting requests right now. Try again in a minute."
	);
}

#[tokio::test]
async fn when_retry_after_is_longer_than_the_cap_then_the_client_does_not_wait_and_fails_over_instead()
 {
	let h = harness(
		None,
		Box::new(|request, _| {
			Ok(if host(request) == "mempool.space" {
				too_many(Some("3600"))
			} else {
				body(4)
			})
		}),
	);
	let summary = h.client.fetch_address("bc1qtest0000").await.unwrap();
	assert_eq!(summary.total_sats(), BigInt::from(4));
	assert!(h.waits.lock().unwrap().is_empty());
	assert_eq!(hosts(&h), ["mempool.space", "blockstream.info"]);
}

#[tokio::test]
async fn when_both_hosts_return_503_then_the_failure_names_the_status_and_nothing_else() {
	let h = harness(
		None,
		Box::new(|_, _| Ok(HttpResponse::status(503, "error"))),
	);
	let error = h.client.fetch_address("bc1qtest0000").await.unwrap_err();
	assert_eq!(
		error.0,
		"The Bitcoin service could not be read (HTTP 503). Try again later."
	);
}

#[tokio::test]
async fn when_the_first_host_is_unreachable_then_the_second_host_answers() {
	let h = harness(
		None,
		Box::new(|request, _| {
			if host(request) == "mempool.space" {
				Err(HttpError::Network)
			} else {
				Ok(body(5))
			}
		}),
	);
	let summary = h.client.fetch_address("bc1qtest0000").await.unwrap();
	assert_eq!(summary.total_sats(), BigInt::from(5));
	assert_eq!(hosts(&h), ["mempool.space", "blockstream.info"]);
}

#[tokio::test]
async fn when_every_host_is_unreachable_then_the_failure_is_plain_words_and_carries_no_url_and_no_address()
 {
	let h = harness(None, Box::new(|_, _| Err(HttpError::Network)));
	let error = h
		.client
		.fetch_address("bc1qsomelongaddress000000000000000")
		.await
		.unwrap_err();
	assert_eq!(
		error.0,
		"The Bitcoin service could not be reached. Try again later."
	);
	assert!(!error.0.contains("http"));
	assert!(!error.0.contains("bc1q"));
	assert!(!error.0.contains("SocketException"));
}

#[tokio::test]
async fn when_one_host_receives_a_burst_of_50_calls_then_the_first_is_immediate_and_every_later_call_waits_200_ms()
 {
	let h = harness(None, Box::new(|_, _| Ok(body(1))));
	for _ in 0..50 {
		h.client.fetch_address("bc1qtest0000").await.unwrap();
	}
	assert_eq!(h.http.seen().len(), 50);
	let waits = h.waits.lock().unwrap();
	assert_eq!(waits.len(), 49);
	assert!(waits.iter().all(|wait| *wait == Duration::from_millis(200)));
}

#[tokio::test]
async fn when_the_burst_elapses_on_the_fake_clock_then_the_requests_sit_exactly_one_interval_apart()
{
	let h = harness(
		Some(vec!["https://mempool.space/api"]),
		Box::new(|_, _| Ok(body(1))),
	);
	let mut times = Vec::new();
	for _ in 0..50 {
		h.client.fetch_address("bc1qtest0000").await.unwrap();
		times.push(*h.now.lock().unwrap());
	}
	for pair in times.windows(2) {
		assert_eq!(pair[1] - pair[0], chrono::Duration::milliseconds(200));
	}
}

const GENESIS_ADDRESS: &str = "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa";

fn provider_with(payload: String) -> BitcoinProvider {
	let h = harness(
		Some(vec!["https://mempool.space/api"]),
		Box::new(move |_, _| Ok(HttpResponse::ok(payload.clone()))),
	);
	let mut client = h.client;
	client.min_request_interval = Duration::ZERO;
	BitcoinProvider::new(Arc::new(client))
}

fn request_for(address: &str) -> ReadRequest {
	ReadRequest::new(
		Network::BitcoinMainnet,
		vec![Network::BitcoinMainnet],
		address,
	)
}

#[tokio::test]
async fn provider_genesis_when_fetched_then_funded_minus_spent_becomes_quantity_raw() {
	let snapshot = provider_with(GENESIS.into())
		.fetch_snapshot(&request_for(GENESIS_ADDRESS))
		.await
		.unwrap();
	assert_eq!(snapshot.read_networks, vec![Network::BitcoinMainnet]);
	assert!(snapshot.failed_networks.is_empty());
	assert!(snapshot.transactions.is_empty());
	assert!(snapshot.warnings.is_empty());
	assert_eq!(snapshot.holdings.len(), 1);
	let holding = &snapshot.holdings[0];
	assert_eq!(holding.network, Network::BitcoinMainnet);
	assert_eq!(holding.asset_id, "native");
	assert_eq!(holding.symbol.as_deref(), Some("BTC"));
	assert_eq!(holding.name.as_deref(), Some("Bitcoin"));
	assert_eq!(holding.decimals, 8);
	assert!(!holding.is_nft);
	assert!(holding.prices.is_empty());
	assert_eq!(holding.quantity_raw, BigInt::from(5_771_135_895u64));
	assert_eq!(holding.quantity_raw, BigInt::from(5_771_135_349u64 + 546));
}

#[tokio::test]
async fn provider_bitpay_when_fetched_then_spent_outputs_reduce_quantity_raw() {
	let snapshot = provider_with(BITPAY.into())
		.fetch_snapshot(&request_for("3E8ociqZa9mZUSwGdSmAEMAoAxBK3FNDcd"))
		.await
		.unwrap();
	assert_eq!(snapshot.holdings.len(), 1);
	assert_eq!(snapshot.holdings[0].quantity_raw, BigInt::from(58942));
}

#[tokio::test]
async fn provider_when_both_stat_groups_are_zero_then_the_holding_is_zero() {
	let payload = json!({
		"address": GENESIS_ADDRESS,
		"chain_stats": {"funded_txo_count":0,"funded_txo_sum":0,"spent_txo_count":0,"spent_txo_sum":0},
		"mempool_stats": {"funded_txo_count":0,"funded_txo_sum":0,"spent_txo_count":0,"spent_txo_sum":0},
	});
	let snapshot = provider_with(payload.to_string())
		.fetch_snapshot(&request_for(GENESIS_ADDRESS))
		.await
		.unwrap();
	assert_eq!(snapshot.holdings.len(), 1);
	assert_eq!(snapshot.holdings[0].quantity_raw, BigInt::from(0));
}

#[tokio::test]
async fn provider_when_the_address_is_an_extended_key_then_the_refusal_is_plain_words_and_carries_no_key_material()
 {
	let xpub = "xpub661MyMwAqRbcFtXgS5sYJABqqG9YLmC4Q1Rdap9gSE8NqtwybGhePY2gZ29ESFjqJoCu1Rupje8YtGqsefD265TMg7usUDFdp6W1EGMcet8";
	for address in ["hd:0123456789abcdef0123456789abcdef01234567", xpub] {
		let error = provider_with(GENESIS.into())
			.fetch_snapshot(&request_for(address))
			.await
			.unwrap_err();
		assert_eq!(
			error.0,
			"Extended Bitcoin keys such as xpub or zpub are not supported yet. Add single addresses for now."
		);
		assert!(!error.0.contains(address));
		assert!(!error.0.contains("hd:"));
	}
}

#[tokio::test]
async fn provider_when_every_host_fails_then_the_plain_words_error_surfaces() {
	let h = harness(
		Some(vec!["https://mempool.space/api"]),
		Box::new(|_, _| Err(HttpError::Network)),
	);
	let error = BitcoinProvider::new(Arc::new(h.client))
		.fetch_snapshot(&request_for(GENESIS_ADDRESS))
		.await
		.unwrap_err();
	assert!(error.0.contains("could not be reached"));
	assert!(!error.0.contains(GENESIS_ADDRESS));
}

#[test]
fn provider_when_bitcoin_is_registered_then_it_needs_no_secret() {
	let registry = crate::wallets::provider::Registry::default_registry();
	assert!(registry.is_supported(&|_| None, crate::wallets::network::ChainFamily::Bitcoin));
}
