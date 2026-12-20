//! Ported from `test/unit/wallets/xrpl/xrpl_amount_test.dart`,
//! `xrpl_client_test.dart` and `xrpl_wallet_provider_test.dart`.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use num_bigint::BigInt;
use serde_json::Value;
use serde_json::json;

use crate::wallets::decimal::ten_pow;
use crate::wallets::http::FakeHttp;
use crate::wallets::http::HttpError;
use crate::wallets::http::HttpRequest;
use crate::wallets::http::HttpResponse;
use crate::wallets::network::Network;
use crate::wallets::provider::ReadRequest;
use crate::wallets::provider::WalletProvider;
use crate::wallets::xrpl::*;

const ADDRESS: &str = "rN7n7otQDd6FczFgLdSqtcsAUxDkw6fzRH";
const ACCOUNT_INFO: &str = include_str!("fixtures/xrpl/account_info.json");
const SERVER_STATE: &str = include_str!("fixtures/xrpl/server_state.json");
const LINES_PAGE1: &str = include_str!("fixtures/xrpl/account_lines_page1.json");
const LINES_PAGE2: &str = include_str!("fixtures/xrpl/account_lines_page2.json");
const ACT_NOT_FOUND: &str = include_str!("fixtures/xrpl/actNotFound.json");

fn request() -> ReadRequest {
	ReadRequest::new(Network::XrplMainnet, vec![Network::XrplMainnet], ADDRESS)
}

fn method_of(request: &HttpRequest) -> (String, Value) {
	let body: Value = serde_json::from_str(request.body.as_deref().unwrap()).unwrap();
	(
		body["method"].as_str().unwrap().to_owned(),
		body["params"][0].clone(),
	)
}

fn provider(
	handler: impl Fn(&HttpRequest) -> Result<HttpResponse, HttpError> + Send + Sync + 'static,
) -> XrplProvider {
	let http = Arc::new(FakeHttp::new(handler));
	XrplProvider::new(XrplClient::new(vec!["https://xrpl.example".into()], http))
}

fn small_reserves() -> String {
	json!({"result":{"state":{"validated_ledger":{"reserve_base":1000000,"reserve_inc":200000}}}})
		.to_string()
}

fn funded_account(flags: i64) -> String {
	json!({"result":{"account_data":{"Balance":"10000000","OwnerCount":0,"Flags":flags}}})
		.to_string()
}

#[test]
fn amount_when_parsing_a_plain_value_then_it_scales_to_15_decimals() {
	assert_eq!(parse_amount("10", 15), Some(BigInt::from(10) * ten_pow(15)));
}

#[test]
fn amount_when_parsing_a_negative_exponent_then_it_scales_correctly() {
	assert_eq!(parse_amount("1.5e-7", 15), Some(BigInt::from(150_000_000)));
}

#[test]
fn amount_when_parsing_a_positive_exponent_then_it_scales_correctly() {
	let expected: BigInt = "9999999999999999".parse::<BigInt>().unwrap() * ten_pow(95);
	assert_eq!(parse_amount("9999999999999999e80", 15), Some(expected));
}

#[test]
fn amount_when_parsing_dust_then_it_returns_zero() {
	assert_eq!(parse_amount("1e-20", 15), Some(BigInt::from(0)));
}

#[test]
fn amount_when_parsing_garbage_then_it_returns_null() {
	assert_eq!(parse_amount("not-a-number", 15), None);
}

#[tokio::test]
async fn client_when_the_first_server_errors_then_it_fails_over() {
	let http = Arc::new(FakeHttp::new(|request| {
		if request.url.contains("first.example") {
			return Err(HttpError::Network);
		}
		Ok(HttpResponse::ok(
			json!({"result":{"status":"success"}}).to_string(),
		))
	}));
	let client = XrplClient::new(
		vec![
			"https://first.example".into(),
			"https://second.example".into(),
		],
		http,
	);
	let result = client
		.call("account_info", json!({"account":"rX"}))
		.await
		.unwrap();
	assert_eq!(result["status"], "success");
}

#[tokio::test]
async fn client_when_all_servers_fail_then_it_throws_wallet_provider_exception() {
	let http = Arc::new(FakeHttp::new(|_| Err(HttpError::Network)));
	let client = XrplClient::new(vec!["https://only.example".into()], http);
	let error = client
		.call("account_info", json!({"account":"rX"}))
		.await
		.unwrap_err();
	assert_eq!(
		error.0,
		"The XRP Ledger could not be reached. Try again later."
	);
}

#[tokio::test]
async fn when_account_is_unfunded_then_it_reads_as_empty() {
	let snapshot = provider(|_| Ok(HttpResponse::ok(ACT_NOT_FOUND)))
		.fetch_snapshot(&request())
		.await
		.unwrap();
	assert_eq!(snapshot.read_networks, vec![Network::XrplMainnet]);
	assert!(snapshot.holdings.is_empty());
	assert!(snapshot.failed_networks.is_empty());
}

#[tokio::test]
async fn when_account_is_funded_then_xrp_holding_carries_reserve_metadata() {
	let snapshot = provider(|request| {
		Ok(HttpResponse::ok(match method_of(request).0.as_str() {
			"account_info" => ACCOUNT_INFO.to_owned(),
			"server_state" => SERVER_STATE.to_owned(),
			_ => json!({"result":{"lines":[]}}).to_string(),
		}))
	})
	.fetch_snapshot(&request())
	.await
	.unwrap();
	let holding = &snapshot.holdings[0];
	assert_eq!(holding.asset_id, "native");
	assert_eq!(holding.decimals, 6);
	let info: Value = serde_json::from_str(ACCOUNT_INFO).unwrap();
	let account = &info["result"]["account_data"];
	assert_eq!(
		holding.quantity_raw,
		account["Balance"]
			.as_str()
			.unwrap()
			.parse::<BigInt>()
			.unwrap()
	);
	let state: Value = serde_json::from_str(SERVER_STATE).unwrap();
	let validated = &state["result"]["state"]["validated_ledger"];
	let base = validated["reserve_base"].as_i64().unwrap();
	let inc = validated["reserve_inc"].as_i64().unwrap();
	let owners = account["OwnerCount"].as_i64().unwrap();
	let metadata: Value = serde_json::from_str(holding.metadata_json.as_deref().unwrap()).unwrap();
	assert_eq!(metadata["reserveDrops"], (base + inc * owners).to_string());
}

#[tokio::test]
async fn when_a_trust_line_has_a_negative_balance_it_is_skipped_with_warning() {
	let snapshot = provider(|request| {
		Ok(HttpResponse::ok(match method_of(request).0.as_str() {
			"account_info" => funded_account(0),
			"server_state" => small_reserves(),
			_ => {
				json!({"result":{"lines":[
					{"currency":"USD","balance":"-5","account":"rIssuer123"},
					{"currency":"USD","balance":"10","account":"rIssuer456"}
				]}})
				.to_string()
			}
		}))
	})
	.fetch_snapshot(&request())
	.await
	.unwrap();
	assert_eq!(snapshot.holdings.len(), 2);
	assert!(snapshot.warnings.iter().any(|w| w.contains("negative")));
	assert!(
		snapshot
			.holdings
			.iter()
			.any(|h| h.asset_id == "USD.rIssuer456")
	);
}

#[tokio::test]
async fn when_a_trust_line_uses_exponent_notation_it_is_parsed_exactly() {
	let snapshot = provider(|request| {
		Ok(HttpResponse::ok(match method_of(request).0.as_str() {
			"account_info" => funded_account(0),
			"server_state" => small_reserves(),
			_ => {
				json!({"result":{"lines":[
					{"currency":"USD","balance":"1.5e-7","account":"rIssuer1"},
					{"currency":"EUR","balance":"9999999999999999e80","account":"rIssuer2"}
				]}})
				.to_string()
			}
		}))
	})
	.fetch_snapshot(&request())
	.await
	.unwrap();
	let usd = snapshot
		.holdings
		.iter()
		.find(|h| h.symbol.as_deref() == Some("USD"))
		.unwrap();
	assert_eq!(usd.quantity_raw, BigInt::from(150_000_000));
	let eur = snapshot
		.holdings
		.iter()
		.find(|h| h.symbol.as_deref() == Some("EUR"))
		.unwrap();
	assert_eq!(
		eur.quantity_raw,
		"9999999999999999".parse::<BigInt>().unwrap() * ten_pow(95)
	);
}

#[tokio::test]
async fn when_account_lines_is_paged_then_all_pages_are_read() {
	let calls = Arc::new(AtomicUsize::new(0));
	let counted = calls.clone();
	provider(move |request| {
		let (method, params) = method_of(request);
		Ok(HttpResponse::ok(match method.as_str() {
			"account_info" => ACCOUNT_INFO.to_owned(),
			"server_state" => SERVER_STATE.to_owned(),
			_ => {
				counted.fetch_add(1, Ordering::SeqCst);
				match params.get("marker").and_then(Value::as_str) {
					None => LINES_PAGE1.to_owned(),
					Some(marker) if marker.starts_with("0E08") => LINES_PAGE2.to_owned(),
					Some(_) => json!({"result":{"lines":[]}}).to_string(),
				}
			}
		}))
	})
	.fetch_snapshot(&request())
	.await
	.unwrap();
	assert!(calls.load(Ordering::SeqCst) >= 2);
}

#[test]
fn when_a_40_hex_currency_code_is_used_it_round_trips() {
	let hex = "0000000000000000000000004D454D4500000000";
	assert_eq!(
		encode_currency(&decode_currency(hex)),
		hex.to_ascii_uppercase()
	);
}

#[tokio::test]
async fn when_require_dest_is_set_then_a_warning_is_surfaced() {
	let snapshot = provider(|request| {
		Ok(HttpResponse::ok(match method_of(request).0.as_str() {
			"server_state" => small_reserves(),
			"account_info" => funded_account(0x0002_0000),
			"account_lines" => json!({"result":{"lines":[]}}).to_string(),
			method => panic!("unexpected XRPL method {method}"),
		}))
	})
	.fetch_snapshot(&request())
	.await
	.unwrap();
	assert!(snapshot.warnings.iter().any(|w| w.contains("RequireDest")));
}

#[test]
fn has_secret_is_always_true() {
	let registry = crate::wallets::provider::Registry::default_registry();
	let registration = registry
		.registration_for(crate::wallets::network::ChainFamily::Xrpl)
		.unwrap();
	assert!((registration.has_secret)(&|_| None));
}

#[tokio::test]
async fn invalid_balances_reserves_and_extreme_exponents_fail_the_read() {
	for (balance, owners, reserves, lines) in [
		("bad", 0, small_reserves(), "[]"),
		("1", i64::MAX, small_reserves(), "[]"),
		(
			"1",
			1,
			r#"{"result":{"validated_ledger":{"reserve_base_xrp":"1.00000雪","reserve_inc":1}}}"#
				.into(),
			"[]",
		),
		(
			"1",
			1,
			small_reserves(),
			r#"[{"currency":"USD","account":"rIssuer","balance":"-bad"}]"#,
		),
		(
			"1",
			1,
			small_reserves(),
			r#"[{"currency":"USD","account":"rIssuer","balance":"1e9223372036854775807"}]"#,
		),
	] {
		let reader = provider(move |r| {
			Ok(HttpResponse::ok(match method_of(r).0.as_str() {
				"account_info" => {
					json!({"result":{"account_data":{"Balance":balance,"OwnerCount":owners}}})
						.to_string()
				}
				"server_state" | "server_info" => reserves.clone(),
				_ => format!(r#"{{"result":{{"lines":{lines}}}}}"#),
			}))
		});
		assert!(reader.fetch_snapshot(&request()).await.is_err());
	}
}

#[tokio::test]
async fn endless_trust_line_markers_stop_at_fifty_pages() {
	let calls = Arc::new(AtomicUsize::default());
	let seen = calls.clone();
	let reader = provider(move |r| {
		Ok(HttpResponse::ok(match method_of(r).0.as_str() {
			"account_info" => funded_account(0),
			"server_state" => small_reserves(),
			_ => {
				seen.fetch_add(1, Ordering::SeqCst);
				r#"{"result":{"lines":[],"marker":"more"}}"#.into()
			}
		}))
	});
	assert!(
		reader
			.fetch_snapshot(&request())
			.await
			.unwrap_err()
			.0
			.contains("too many")
	);
	assert_eq!(calls.load(Ordering::SeqCst), 50);
}
