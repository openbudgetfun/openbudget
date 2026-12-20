//! Ported from `test/unit/wallets/wallet_spam_classifier_test.dart`.

use crate::wallets::network::Network;
use crate::wallets::spam::*;

#[test]
fn folds_look_alikes() {
	assert_eq!(fold_look_alikes("U\u{0405}DT"), "USDT");
}

#[test]
fn fake_usdt_is_suspected() {
	let verdict = classify(&SpamInput {
		network: Some(Network::EthereumMainnet),
		asset_id: "0x0000000000000000000000000000000000000001",
		symbol: Some("USDT"),
		name: Some("Tether USD"),
		price_source: Some("defillama"),
		value_minor: Some(5_000_000),
		wallet_total_value_minor: Some(100_000),
		..SpamInput::default()
	});
	assert_eq!(verdict, SUSPECTED);
}

#[test]
fn visit_claim_site_com_is_suspected() {
	let verdict = classify(&SpamInput {
		network: Some(Network::EthereumMainnet),
		asset_id: "0x0000000000000000000000000000000000000002",
		symbol: Some("VISIT"),
		name: Some("visit claim-site.com"),
		..SpamInput::default()
	});
	assert_eq!(verdict, SUSPECTED);
}

#[test]
fn unlisted_50k_outlier_is_suspected() {
	let verdict = classify(&SpamInput {
		network: Some(Network::EthereumMainnet),
		asset_id: "0x0000000000000000000000000000000000000003",
		symbol: Some("FOO"),
		name: Some("Foo Token"),
		price_source: Some("defillama"),
		value_minor: Some(5_000_000),
		wallet_total_value_minor: Some(100_000),
		..SpamInput::default()
	});
	assert_eq!(verdict, SUSPECTED);
}

#[test]
fn real_usdc_is_clean() {
	let verdict = classify(&SpamInput {
		network: Some(Network::EthereumMainnet),
		asset_id: "0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48",
		symbol: Some("USDC"),
		name: Some("USD Coin"),
		price_source: Some("coingecko"),
		value_minor: Some(100_000),
		wallet_total_value_minor: Some(100_000),
		..SpamInput::default()
	});
	assert_eq!(verdict, CLEAN);
}

#[test]
fn native_coin_is_clean() {
	let verdict = classify(&SpamInput {
		network: Some(Network::EthereumMainnet),
		asset_id: "native",
		symbol: Some("ETH"),
		name: Some("Ethereum"),
		..SpamInput::default()
	});
	assert_eq!(verdict, CLEAN);
}
