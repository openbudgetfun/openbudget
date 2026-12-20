//! Ported from `test/unit/wallets/solana_wallet_provider_test.dart`,
//! `solana_transaction_interpreter_test.dart`, `jupiter_price_client_test.dart`
//! and `magic_eden_nft_price_client_test.dart`.
//!
//! The old key resolution read `passwords.heliusApiKey` before the
//! `HELIUS_API_KEY` environment variable. Native settings have one source
//! (`state.secret`, which trims and drops blanks), so the precedence cases
//! become checks of that single lookup.

use std::sync::Arc;

use serde_json::Value;
use serde_json::json;

use crate::wallets::http::FakeHttp;
use crate::wallets::interpreter::*;
use crate::wallets::jupiter;
use crate::wallets::magic_eden;
use crate::wallets::network::Network;
use crate::wallets::provider::ProviderEnv;
use crate::wallets::solana::SolanaProvider;

fn lookup(value: Option<&'static str>) -> impl Fn(&str) -> Option<String> {
	move |name| {
		(name == "HELIUS_API_KEY")
			.then_some(value)
			.flatten()
			.map(str::to_owned)
	}
}

fn env(value: Option<&'static str>) -> ProviderEnv {
	ProviderEnv {
		settings: Arc::new(lookup(value)),
		http: Arc::new(FakeHttp::unreachable()),
		clock: Arc::new(chrono::Utc::now),
	}
}

#[test]
fn key_when_the_password_is_set_then_it_wins_over_the_environment() {
	// One settings source: the configured value is the one used.
	assert!(SolanaProvider::from_env(&env(Some("from-passwords")), Network::SolanaMainnet).is_ok());
}

#[test]
fn key_when_only_the_environment_fallback_is_set_then_it_is_used() {
	assert!(SolanaProvider::has_secret(&lookup(Some(
		"from-environment"
	))));
}

#[test]
fn key_when_neither_source_is_set_then_there_is_no_key() {
	assert!(!SolanaProvider::has_secret(&lookup(None)));
	let error = SolanaProvider::from_env(&env(None), Network::SolanaMainnet)
		.err()
		.unwrap();
	assert_eq!(error.0, "Missing Helius API key. Set HELIUS_API_KEY.");
}

#[test]
fn key_when_a_value_is_blank_or_whitespace_then_it_does_not_count() {
	assert!(!SolanaProvider::has_secret(&lookup(Some("   "))));
	assert!(!SolanaProvider::has_secret(&lookup(Some(""))));
}

#[tokio::test]
async fn key_when_a_trimmed_password_is_set_then_it_is_accepted() {
	let book = super::support::Book::new().await;
	book.set_setting("HELIUS_API_KEY", " padded ");
	assert_eq!(
		book.state.secret("HELIUS_API_KEY").as_deref(),
		Some("padded")
	);
	assert!(SolanaProvider::has_secret(&lookup(Some(" padded "))));
	book.set_setting("HELIUS_API_KEY", "  ");
	assert_eq!(book.state.secret("HELIUS_API_KEY"), None);
}

#[test]
fn key_when_has_secret_is_asked_then_it_mirrors_the_key_resolution() {
	assert!(!SolanaProvider::has_secret(&lookup(None)));
	assert!(SolanaProvider::has_secret(&lookup(Some("test-key"))));
}

const WALLET: &str = "Wallet1111111111111111111111111111111111";

fn tx(description: Option<&str>, kind: &str, source: &str) -> EnhancedTransaction {
	EnhancedTransaction {
		description: description.map(str::to_owned),
		tx_type: kind.into(),
		source: source.into(),
		signature: "Sig11111111111111111111111111111111111111111111111111".into(),
		slot: 1,
		timestamp: Some(1_700_000_000),
		raw: Value::Null,
		..EnhancedTransaction::default()
	}
}

fn transfer(from: &str, to: &str, amount: i64, mint: &str) -> TokenTransfer {
	TokenTransfer {
		from_user_account: from.into(),
		to_user_account: to.into(),
		from_token_account: "FromToken111111111111111111111111111111".into(),
		to_token_account: "ToToken11111111111111111111111111111111".into(),
		token_amount: amount.into(),
		mint: Some(mint.into()),
		token_standard: Some("Fungible".into()),
		raw: Value::Null,
	}
}

fn swap(source: &str) -> EnhancedTransaction {
	let mut swap = tx(None, "TRANSFER", source);
	swap.token_transfers = vec![
		transfer(
			WALLET,
			"Pool111111111111111111111111111111111111",
			1_000_000,
			"MintA",
		),
		transfer(
			"Pool111111111111111111111111111111111111",
			WALLET,
			950_000,
			"MintB",
		),
	];
	swap
}

#[test]
fn interpreter_uses_provider_description_with_high_confidence() {
	let interpreted = interpret(
		&tx(Some("Swapped SOL for USDC"), "TRANSFER", "system_program"),
		WALLET,
	);
	assert_eq!(interpreted.description, "Swapped SOL for USDC");
	assert_eq!(interpreted.confidence, "high");
}

#[test]
fn interpreter_identifies_jupiter_swaps_with_high_confidence() {
	let mut jupiter_swap = swap("jupiter");
	jupiter_swap.instructions = vec![Some("JUP4Fb2cqiRUcaTHdrPC8h2gNsA2ETXiPDD33WcGuJB".into())];
	let interpreted = interpret(&jupiter_swap, WALLET);
	assert!(interpreted.description.contains("Token swap on Jupiter"));
	assert_eq!(interpreted.confidence, "high");
}

#[test]
fn interpreter_identifies_pump_fun_trades_with_high_confidence() {
	let mut pump = tx(None, "TRANSFER", "pumpfun");
	pump.token_transfers = vec![transfer(WALLET, "Counterparty", 250_000, "PumpMint")];
	let interpreted = interpret(&pump, WALLET);
	assert!(interpreted.description.contains("Trade on Pump.fun"));
	assert_eq!(interpreted.confidence, "high");
}

#[test]
fn interpreter_identifies_raydium_swaps_with_high_confidence() {
	let interpreted = interpret(&swap("raydium"), WALLET);
	assert!(interpreted.description.contains("Token swap on Raydium"));
	assert_eq!(interpreted.confidence, "high");
}

#[test]
fn interpreter_identifies_orca_swaps_with_high_confidence() {
	let interpreted = interpret(&swap("orca"), WALLET);
	assert!(interpreted.description.contains("Token swap on Orca"));
	assert_eq!(interpreted.confidence, "high");
}

#[test]
fn interpreter_identifies_nft_purchase_flow_with_high_confidence() {
	let mut purchase = tx(None, "TRANSFER", "magiceden");
	purchase.native_transfers = vec![NativeTransfer {
		from_user_account: WALLET.into(),
		to_user_account: "Marketplace".into(),
		amount: 1_500_000_000,
	}];
	purchase.token_transfers = vec![TokenTransfer {
		token_standard: Some("NonFungible".into()),
		..transfer("Marketplace", WALLET, 1, "NftMint")
	}];
	let interpreted = interpret(&purchase, WALLET);
	assert!(
		interpreted
			.description
			.contains("NFT purchase on Magic Eden")
	);
	assert!(interpreted.description.contains("SOL out 1.5 SOL"));
	assert_eq!(interpreted.confidence, "high");
}

#[test]
fn interpreter_classifies_directional_sol_transfer_with_medium_confidence() {
	let mut sent = tx(None, "TRANSFER", "system_program");
	sent.native_transfers = vec![NativeTransfer {
		from_user_account: WALLET.into(),
		to_user_account: "Friend".into(),
		amount: 5_000_000,
	}];
	let interpreted = interpret(&sent, WALLET);
	assert!(interpreted.description.starts_with("SOL transfer sent"));
	assert!(interpreted.description.contains("SOL out 0.005 SOL"));
	assert_eq!(interpreted.confidence, "medium");
}

#[test]
fn interpreter_falls_back_to_generic_description_with_low_confidence() {
	let interpreted = interpret(&tx(None, "UNKNOWN_ACTION", "custom_source"), WALLET);
	assert!(
		interpreted
			.description
			.contains("Unknown Action via custom_source")
	);
	assert_eq!(interpreted.confidence, "low");
}

fn object(value: Value) -> serde_json::Map<String, Value> {
	value.as_object().unwrap().clone()
}

#[test]
fn jupiter_parses_v3_response_with_data_wrapper_and_price_field() {
	let parsed = jupiter::parse_usd_price_response(&object(json!({
		"timeTaken": 12.3,
		"data": {
			"So11111111111111111111111111111111111111112": {"price": "154.23"},
			"EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v": {"price": 1},
		},
	})));
	assert_eq!(parsed.len(), 2);
	assert_eq!(
		parsed["So11111111111111111111111111111111111111112"],
		154.23
	);
	assert_eq!(parsed["EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"], 1.0);
}

#[test]
fn jupiter_parses_legacy_payload_with_root_map_and_usd_price_field() {
	let parsed = jupiter::parse_usd_price_response(&object(json!({
		"So11111111111111111111111111111111111111112": {"usdPrice": 155.5},
		"jtojtomepa8beP8AuQc6eXt5FriJwfFMwQx2v2f9mCL": {"usdPrice": "2.47"},
	})));
	assert_eq!(parsed.len(), 2);
	assert_eq!(parsed["So11111111111111111111111111111111111111112"], 155.5);
	assert_eq!(parsed["jtojtomepa8beP8AuQc6eXt5FriJwfFMwQx2v2f9mCL"], 2.47);
}

#[test]
fn jupiter_ignores_entries_without_usable_positive_prices() {
	let parsed = jupiter::parse_usd_price_response(&object(json!({
		"data": {
			"So11111111111111111111111111111111111111112": {"price": 0},
			"EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v": {"price": -1},
			"invalid": {"foo": "bar"},
			"token": "not-a-number",
		},
	})));
	assert!(parsed.is_empty());
}

#[test]
fn magic_eden_parses_listing_price_and_collection_symbol_from_token_payload() {
	assert_eq!(
		magic_eden::parse_listing_price_sol(&object(json!({"price": "17.35"}))),
		Some(17.35)
	);
	assert_eq!(
		magic_eden::parse_collection_symbol(&object(json!({"collection": " mad_lads "})))
			.as_deref(),
		Some("mad_lads")
	);
}

#[test]
fn magic_eden_ignores_invalid_listing_prices() {
	for price in [json!(0), json!(-1), json!("nope")] {
		assert_eq!(
			magic_eden::parse_listing_price_sol(&object(json!({ "price": price }))),
			None
		);
	}
}

#[test]
fn magic_eden_extracts_recent_sale_price_from_activities() {
	let activities = [
		json!({"type":"bid","price":22}),
		json!({"type":"buyNow","price":19.5}),
	];
	assert_eq!(
		magic_eden::parse_recent_sale_price_sol(&activities),
		Some(19.5)
	);
}

#[test]
fn magic_eden_returns_null_when_activities_contain_no_sale_events() {
	let activities = [
		json!({"type":"bid","price":22}),
		json!({"type":"list","price":23}),
	];
	assert_eq!(magic_eden::parse_recent_sale_price_sol(&activities), None);
}

#[test]
fn magic_eden_converts_collection_floor_lamports_into_sol() {
	let floor = magic_eden::parse_collection_floor_price_sol(&object(
		json!({"floorPrice": 17_351_000_000u64}),
	))
	.unwrap();
	assert!((floor - 17.351).abs() < 0.000_000_1);
}

#[tokio::test]
async fn original_numeric_lexemes_are_exact_and_malformed_transfers_fail() {
	use crate::wallets::http::HttpResponse;
	use crate::wallets::solana::HeliusClient;
	use crate::wallets::solana::HeliusHosts;
	use crate::wallets::solana::parse_transaction;
	let client = |body: &'static str| {
		HeliusClient::new(
			Arc::new(FakeHttp::new(move |_| Ok(HttpResponse::ok(body)))),
			"test".into(),
			HeliusHosts::for_network(Network::SolanaMainnet),
		)
	};
	let c = client(
		r#"{"nativeBalance":1,"tokens":[{"mint":"abc雪abcdef雪x","amount":18446744073709551617,"decimals":0}]}"#,
	);
	assert_eq!(
		c.balances(WALLET).await.unwrap().tokens[0]
			.amount
			.to_string(),
		"18446744073709551617"
	);
	assert!(
		client(r#"{"nativeBalance":1.1}"#)
			.balances(WALLET)
			.await
			.is_err()
	);
	let c = client(
		r#"[{"signature":"s","tokenTransfers":[{"mint":"mint","tokenAmount":18446744073709551617.92}]}]"#,
	);
	let tx = c.history(WALLET, None, None, 1).await.unwrap();
	assert_eq!(
		parse_transaction(&tx[0], WALLET).unwrap().movements[0]
			.amount_raw
			.to_string(),
		"18446744073709551617"
	);
	for body in [
		r#"[{"signature":"s","nativeTransfers":[{"amount":"oops"}]}]"#,
		r#"[{"signature":"s","tokenTransfers":[{"mint":"mint","tokenAmount":null}]}]"#,
	] {
		assert!(client(body).history(WALLET, None, None, 1).await.is_err());
	}
}
