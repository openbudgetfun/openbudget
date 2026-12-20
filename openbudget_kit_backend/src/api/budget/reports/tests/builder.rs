use crypto::Holding;

use super::*;

pub(super) const SOL: &str = "solanaMainnet";
pub(super) const ETH: &str = "ethereumMainnet";
pub(super) const BASE: &str = "baseMainnet";
pub(super) const ARB: &str = "arbitrumOne";
pub(super) const S_USDC: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
pub(super) const E_USDC: &str = "0xa0b86991c6218b36c1d19d4a2e9eb0ce3606eb48";
pub(super) const B_USDC: &str = "0x833589fcd6edb6e08f4c7c32d4f71b54bda02913";
fn h(n: &str, id: &str, value: i64) -> Holding {
	Holding {
		wallet: "a".into(),
		network: n.into(),
		asset: id.into(),
		symbol: Some("PEPE".into()),
		name: Some("PEPE".into()),
		code: "USD",
		value,
	}
}
fn build(h: &[Holding], asset: bool) -> Value {
	let v = crypto::build(h, asset, |_, n| Ok(Some(n))).unwrap();
	check(&v);
	v
}
pub(super) fn check(v: &Value) {
	let sum = |k: &str| {
		v["rows"]
			.as_array()
			.unwrap()
			.iter()
			.map(|r| r[k].as_i64().unwrap())
			.sum::<i64>()
	};
	assert_eq!(sum("valueMinor"), v["totalMinor"]);
	assert_eq!(
		sum("shareBasisPoints"),
		if v["totalMinor"] == 0 { 0 } else { 10000 }
	);
}
#[test]
fn chain_largest_first_exact_shares() {
	let v = build(
		&[
			h(SOL, "native", 1000),
			h(SOL, "mint", 1000),
			h(BASE, "native", 500),
			h(ETH, "native", 500),
		],
		false,
	);
	let r = &v["rows"];
	assert_eq!(values(r, "key"), json!([SOL, BASE, ETH]));
	assert_eq!(values(r, "valueMinor"), json!([2000, 500, 500]));
	assert_eq!(r[0]["holdingCount"], 2);
	assert_eq!(r[0]["networks"], json!([SOL]));
	assert_eq!(r[0]["symbol"], Value::Null);
	assert_eq!(v["totalMinor"], 3000);
	assert_eq!(values(r, "shareBasisPoints"), json!([6667, 1667, 1666]));
}
#[test]
fn empty() {
	let v = build(&[], false);
	assert_eq!(v["rows"], json!([]));
	assert_eq!(v["totalMinor"], 0);
	assert_eq!(v["missingCurrencyCodes"], json!([]))
}
#[test]
fn zero_absent() {
	assert_eq!(build(&[h(SOL, "native", 0)], false)["rows"], json!([]))
}
#[test]
fn usdc_three_networks() {
	let v = build(
		&[
			h(SOL, S_USDC, 100),
			h(ETH, E_USDC, 700),
			h(BASE, B_USDC, 200),
			h(BASE, "native", 50),
		],
		true,
	);
	let r = &v["rows"][0];
	assert_eq!(r["key"], "asset:USDC");
	assert_eq!(r["symbol"], "USDC");
	assert_eq!(r["name"], "USD Coin");
	assert!(r["assetId"].is_null());
	assert_eq!(r["valueMinor"], 1000);
	assert_eq!(r["holdingCount"], 3);
	assert_eq!(r["networks"], json!([ETH, BASE, SOL]));
	assert_eq!(v["rows"].as_array().unwrap().len(), 2);
}
#[test]
fn native_eth_distinct_from_weth() {
	let v = build(
		&[
			h(ETH, "native", 300),
			h(BASE, "native", 200),
			h(ARB, "native", 100),
			h(ETH, "0xc02aaa39b223fe8d0a0e5c4f27ead9083c756cc2", 50),
		],
		true,
	);
	assert_eq!(
		values(&v["rows"], "key"),
		json!(["asset:ETH", "asset:WETH"])
	);
	let r = &v["rows"][0];
	assert_eq!(r["valueMinor"], 600);
	assert!(r["name"].is_null());
	assert_eq!(r["networks"], json!([ETH, BASE, ARB]));
}
#[test]
fn unknown_token_id_or_ticker_never_merges() {
	let v = build(
		&[
			h(BASE, "0xaaa", 300),
			h(ARB, "0xaaa", 200),
			h(BASE, "0xbbb", 100),
		],
		true,
	);
	assert_eq!(
		values(&v["rows"], "key"),
		json!([
			"baseMainnet:0xaaa",
			"arbitrumOne:0xaaa",
			"baseMainnet:0xbbb"
		])
	);
	let r = &v["rows"][0];
	assert_eq!(r["assetId"], "0xaaa");
	assert_eq!(r["symbol"], "PEPE");
	assert_eq!(r["networks"], json!([BASE]));
}
#[test]
fn staked_and_available() {
	let v = build(&[h(SOL, "native", 700), h(SOL, "native", 300)], true);
	assert_eq!(values(&v["rows"], "key"), json!(["asset:SOL"]));
	assert_eq!(v["rows"][0]["valueMinor"], 1000);
	assert_eq!(v["rows"][0]["holdingCount"], 2);
}
fn tokens(n: i64) -> Vec<Holding> {
	(1..=n)
		.map(|i| {
			Holding {
				symbol: Some(format!("T{i}")),
				..h(BASE, &format!("0x{i:03}"), i * 100)
			}
		})
		.collect()
}
#[test]
fn exactly_eight_no_other() {
	let v = build(&tokens(8), true);
	assert_eq!(v["rows"].as_array().unwrap().len(), 8);
	assert!(
		v["rows"]
			.as_array()
			.unwrap()
			.iter()
			.all(|r| r["isOther"] == false)
	);
}
#[test]
fn eleven_top_eight_and_other() {
	let v = build(&tokens(11), true);
	assert_eq!(
		values(&v["rows"], "symbol"),
		json!(["T11", "T10", "T9", "T8", "T7", "T6", "T5", "T4", null])
	);
	let r = &v["rows"][8];
	assert_eq!(r["isOther"], true);
	assert_eq!(r["key"], "other");
	assert_eq!(r["valueMinor"], 600);
	assert_eq!(r["holdingCount"], 3);
	assert!(r["assetId"].is_null());
	assert_eq!(r["networks"], json!([BASE]));
	assert_eq!(v["totalMinor"], 6600);
}
#[test]
fn stable_equal_values() {
	let v = build(&[h(BASE, "0xb", 100), h(BASE, "0xa", 100)], true);
	assert_eq!(values(&v["rows"], "assetId"), json!(["0xa", "0xb"]));
}
#[test]
fn two_currencies_once_per_wallet() {
	let a = [
		h(SOL, "native", 1000),
		h(BASE, "native", 500),
		Holding {
			wallet: "b".into(),
			code: "EUR",
			..h(ETH, "0xaaa", 400)
		},
	];
	for asset in [true, false] {
		let mut calls = vec![];
		let v = crypto::build(&a, asset, |code, n| {
			calls.push((code, n));
			Ok(Some(n * if code == "USD" { 2 } else { 3 }))
		})
		.unwrap();
		assert_eq!(calls, [("USD", 1500), ("EUR", 400)]);
		assert_eq!(v["totalMinor"], 4200);
		if !asset {
			assert_eq!(values(&v["rows"], "valueMinor"), json!([2000, 1200, 1000]))
		}
	}
}
#[test]
fn rounding_conserves_wallet_total() {
	let v = crypto::build(
		&[
			h(SOL, "native", 4),
			h(BASE, "native", 3),
			h(ETH, "native", 3),
		],
		false,
		|_, n| Ok(Some((n + 1) / 3)),
	)
	.unwrap();
	check(&v);
	assert_eq!(v["totalMinor"], 3);
}
#[test]
fn missing_currency_excluded() {
	let v = crypto::build(
		&[
			h(SOL, "native", 1000),
			Holding {
				wallet: "b".into(),
				code: "EUR",
				..h(BASE, "native", 9999)
			},
		],
		false,
		|c, n| Ok((c == "USD").then_some(n * 2)),
	)
	.unwrap();
	assert_eq!(values(&v["rows"], "key"), json!([SOL]));
	assert_eq!(v["rows"][0]["shareBasisPoints"], 10000);
	assert_eq!(v["totalMinor"], 2000);
	assert_eq!(v["missingCurrencyCodes"], json!(["EUR"]));
}
#[test]
fn safe_limit() {
	assert_eq!(
		crypto::build(
			&[h(SOL, "native", MAX_SAFE_MINOR), h(SOL, "mint", 1)],
			false,
			|_, n| Ok(Some(n))
		)
		.unwrap_err()
		.code,
		"ValidationException"
	)
}
