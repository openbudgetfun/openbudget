use super::builder::*;
use super::*;

const TODAY: &str = "2026-06-15";
async fn wallet(b: &Book, e: &Entity, network: &str, n: i64) -> Wallet {
	let account = b.account(e, "crypto", "USD", n).await;
	NewWallet {
		entity_id: e.id,
		account_id: account.id,
		network: network.into(),
		address: Uuid::new_v4().to_string(),
		scan_networks: None,
		descriptor_ciphertext: None,
		descriptor_nonce: None,
		label: None,
		last_signature: None,
		sync_status: "pending".into(),
		last_synced_at: None,
		last_sync_error: None,
	}
	.insert(b.db())
	.await
	.unwrap()
}
fn holding(w: &Wallet, network: &str, id: &str, n: i64) -> NewWalletHolding {
	NewWalletHolding {
		wallet_id: w.id,
		network: network.into(),
		asset_id: id.into(),
		position: "available".into(),
		symbol: None,
		name: None,
		token_program: None,
		decimals: 6,
		quantity_raw: "1000000".into(),
		is_nft: false,
		spam_verdict: "clean".into(),
		price_currency_code: Some("USD".into()),
		unit_price: None,
		value_minor: Some(n),
		price_source: None,
		price_quality: "live".into(),
		price_confidence: None,
		price_as_of: None,
		cost_basis_minor: None,
		realized_pnl_minor: None,
		pnl_as_of: None,
		metadata_json: None,
	}
}
async fn seed_pair() -> Book {
	let b = Book::new().await;
	b.rates(TODAY, &[("GBP", "0.8"), ("EUR", "0.9")]).await;
	let sol = wallet(&b, &b.e, SOL, 0).await;
	let eth = wallet(&b, &b.e, ETH, 0).await;
	for h in [
		holding(&sol, SOL, "native", 15000),
		holding(&sol, SOL, S_USDC, 10000),
		holding(&eth, ETH, "native", 20000),
		holding(&eth, BASE, "native", 1000),
		NewWalletHolding {
			price_currency_code: Some("EUR".into()),
			..holding(&eth, ETH, E_USDC, 9000)
		},
		holding(&eth, BASE, B_USDC, 3000),
	] {
		h.insert(b.db()).await.unwrap();
	}
	b
}
async fn read(b: &Book, asset: bool, c: Option<&str>) -> Value {
	let v = b
		.read(
			"cryptoBreakdown",
			json!({"grouping":if asset{"byAsset"}else{"byChain"},"currencyCode":c}),
		)
		.await;
	check(&v);
	serde_json::from_value::<openbudget_api::CryptoBreakdownView>(v.clone()).unwrap();
	v
}
#[tokio::test]
async fn two_wallets_two_currencies_by_chain() {
	let b = seed_pair().await;
	let v = read(&b, false, Some("GBP")).await;
	assert_eq!(v["currencyCode"], "GBP");
	assert_eq!(v["asOf"], TODAY);
	assert_eq!(v["totalMinor"], 47200);
	assert_eq!(v["walletCount"], 2);
	assert_eq!(v["isComplete"], true);
	assert_eq!(v["missingCurrencyCodes"], json!([]));
	assert_eq!(v["hasStaleRates"], false);
	assert_eq!(values(&v["rows"], "key"), json!([ETH, SOL, BASE]));
	assert_eq!(
		values(&v["rows"], "valueMinor"),
		json!([24000, 20000, 3200])
	);
}
#[tokio::test]
async fn valued_wallet_matches_net_worth() {
	let b = Book::new().await;
	b.rates(TODAY, &[("GBP", "0.8")]).await;
	let w = wallet(&b, &b.e, SOL, 0).await;
	for h in [
		holding(&w, SOL, "native", 12347),
		holding(&w, SOL, S_USDC, 7001),
	] {
		h.insert(b.db()).await.unwrap();
	}
	let a = Account::query()
		.filter(|a| a.id.eq(w.account_id))
		.one(b.db())
		.await
		.unwrap();
	b.value(&a, TODAY, 19348).await;
	let v = read(&b, true, Some("GBP")).await;
	let net = b
		.read(
			"netWorth",
			json!({"entityIds":[b.e.id.to_string()],"currencyCode":"GBP"}),
		)
		.await;
	assert_eq!(single(&net["accounts"])["convertedMinor"], 15478);
	assert_eq!(v["totalMinor"], 15478);
}
#[tokio::test]
async fn settings_currency() {
	let b = seed_pair().await;
	b.settings("USD").await;
	let v = read(&b, false, None).await;
	assert_eq!(v["currencyCode"], "USD");
	assert_eq!(v["totalMinor"], 59000);
}
#[tokio::test]
async fn usdc_merges_three_networks() {
	let b = seed_pair().await;
	let v = read(&b, true, Some("GBP")).await;
	assert_eq!(v["totalMinor"], 47200);
	let rows = &v["rows"];
	assert_eq!(
		values(rows, "key"),
		json!(["asset:USDC", "asset:ETH", "asset:SOL"])
	);
	assert_eq!(
		rows.as_array()
			.unwrap()
			.iter()
			.filter(|r| r["symbol"] == "USDC")
			.count(),
		1
	);
	assert_eq!(rows[0]["symbol"], "USDC");
	assert_eq!(rows[0]["holdingCount"], 3);
	assert_eq!(rows[0]["valueMinor"], 18400);
	assert_eq!(rows[0]["networks"], json!([SOL, ETH, BASE]));
}
#[tokio::test]
async fn grouping_preserves_total() {
	let b = seed_pair().await;
	assert_eq!(
		read(&b, true, Some("GBP")).await["totalMinor"],
		read(&b, false, Some("GBP")).await["totalMinor"]
	);
}
#[tokio::test]
async fn unlisted_stays_separate() {
	let b = Book::new().await;
	b.rates(TODAY, &[("GBP", "0.8")]).await;
	let w = wallet(&b, &b.e, ETH, 0).await;
	for n in [BASE, ARB] {
		NewWalletHolding {
			symbol: Some("GEM".into()),
			..holding(&w, n, "0xabc", 5000)
		}
		.insert(b.db())
		.await
		.unwrap();
	}
	let v = read(&b, true, Some("GBP")).await;
	assert_eq!(
		values(&v["rows"], "key"),
		json!(["arbitrumOne:0xabc", "baseMainnet:0xabc"])
	);
	assert_eq!(v["rows"][0]["symbol"], "GEM");
	assert_eq!(v["rows"][0]["assetId"], "0xabc");
}
#[tokio::test]
async fn eleven_assets_top_eight() {
	let b = Book::new().await;
	let w = wallet(&b, &b.e, ETH, 0).await;
	for i in 1..=11 {
		NewWalletHolding {
			symbol: Some(format!("T{i}")),
			..holding(&w, BASE, &format!("0x{i:03}"), i * 1000)
		}
		.insert(b.db())
		.await
		.unwrap();
	}
	let v = read(&b, true, Some("USD")).await;
	assert_eq!(v["rows"].as_array().unwrap().len(), 9);
	assert_eq!(v["rows"][8]["isOther"], true);
	assert_eq!(v["rows"][8]["valueMinor"], 6000);
	assert_eq!(v["totalMinor"], 66000);
}
#[tokio::test]
async fn counted_only_clean_allowed_and_priced() {
	let b = Book::new().await;
	let w = wallet(&b, &b.e, ETH, 0).await;
	for h in [
		holding(&w, ETH, "native", 10000),
		NewWalletHolding {
			spam_verdict: "suspected".into(),
			symbol: Some("CLAIM".into()),
			..holding(&w, ETH, "scam", 999999)
		},
		NewWalletHolding {
			spam_verdict: "hiddenByUser".into(),
			..holding(&w, ETH, "2", 555555)
		},
		NewWalletHolding {
			spam_verdict: "allowedByUser".into(),
			symbol: Some("OKAY".into()),
			..holding(&w, ETH, "3", 2500)
		},
		NewWalletHolding {
			value_minor: None,
			price_currency_code: None,
			price_quality: "unpriced".into(),
			..holding(&w, ETH, "4", 0)
		},
		NewWalletHolding {
			price_quality: "unpriced".into(),
			..holding(&w, ETH, "5", 777777)
		},
		NewWalletHolding {
			price_quality: "cached".into(),
			symbol: Some("OLD".into()),
			..holding(&w, ETH, "6", 1500)
		},
	] {
		h.insert(b.db()).await.unwrap();
	}
	let v = read(&b, true, Some("USD")).await;
	assert_eq!(v["totalMinor"], 14000);
	assert_eq!(values(&v["rows"], "symbol"), json!(["ETH", "OKAY", "OLD"]));
}
#[tokio::test]
async fn another_entity_separate() {
	let b = seed_pair().await;
	let other = entity(b.db(), b.user, 1).await;
	let w = wallet(&b, &other, SOL, 0).await;
	holding(&w, SOL, "native", 999999)
		.insert(b.db())
		.await
		.unwrap();
	let v = read(&b, false, Some("GBP")).await;
	let ov = b
		.read(
			"cryptoBreakdown",
			json!({"entityId":other.id.to_string(),"grouping":"byChain","currencyCode":"GBP"}),
		)
		.await;
	assert_eq!(v["walletCount"], 2);
	assert_eq!(v["totalMinor"], 47200);
	assert_eq!(ov["walletCount"], 1);
	assert_eq!(ov["totalMinor"], 799999);
}
#[tokio::test]
async fn no_wallets_complete() {
	let b = Book::new().await;
	let v = read(&b, false, Some("GBP")).await;
	assert_eq!(v["walletCount"], 0);
	assert_eq!(v["rows"], json!([]));
	assert_eq!(v["totalMinor"], 0);
	assert_eq!(v["isComplete"], true);
}
#[tokio::test]
async fn wallets_but_nothing_counted() {
	let b = Book::new().await;
	let w = wallet(&b, &b.e, SOL, 0).await;
	NewWalletHolding {
		spam_verdict: "suspected".into(),
		..holding(&w, SOL, "scam", 1000)
	}
	.insert(b.db())
	.await
	.unwrap();
	let v = read(&b, false, Some("GBP")).await;
	assert_eq!(v["walletCount"], 1);
	assert_eq!(v["rows"], json!([]));
	assert_eq!(v["totalMinor"], 0);
}
#[tokio::test]
async fn missing_rate_omitted_and_backfilled() {
	let b = Book::new().await;
	b.rates(TODAY, &[("GBP", "0.8")]).await;
	let w = wallet(&b, &b.e, ETH, 0).await;
	holding(&w, ETH, "native", 10000)
		.insert(b.db())
		.await
		.unwrap();
	NewWalletHolding {
		price_currency_code: Some("JPY".into()),
		..holding(&w, BASE, "native", 5000)
	}
	.insert(b.db())
	.await
	.unwrap();
	let v = read(&b, false, Some("GBP")).await;
	assert_eq!(v["isComplete"], false);
	assert_eq!(v["missingCurrencyCodes"], json!(["JPY"]));
	assert_eq!(values(&v["rows"], "key"), json!([ETH]));
	assert_eq!(v["totalMinor"], 8000);
	assert_eq!(fx::pending(&b.state), [day(TODAY)]);
}
#[tokio::test]
async fn old_rates_flagged() {
	let b = Book::new().await;
	b.rates("2026-06-11", &[("GBP", "0.8")]).await;
	let w = wallet(&b, &b.e, SOL, 0).await;
	holding(&w, SOL, "native", 10000)
		.insert(b.db())
		.await
		.unwrap();
	let v = read(&b, false, Some("GBP")).await;
	assert_eq!(v["hasStaleRates"], true);
	assert_eq!(v["totalMinor"], 8000);
}
#[tokio::test]
async fn identity_no_rate() {
	let b = Book::new().await;
	let w = wallet(&b, &b.e, SOL, 0).await;
	holding(&w, SOL, "native", 12345)
		.insert(b.db())
		.await
		.unwrap();
	let v = read(&b, false, Some("USD")).await;
	assert_eq!(v["isComplete"], true);
	assert_eq!(v["totalMinor"], 12345);
}
#[tokio::test]
async fn foreign_and_missing() {
	let b = Book::new().await;
	for (id, code) in [
		(b.foreign().await.id.to_string(), "ForbiddenException"),
		(Uuid::new_v4().to_string(), "NotFoundException"),
	] {
		assert_eq!(
			b.rpc(
				"cryptoBreakdown",
				json!({"entityId":id,"grouping":"byChain"})
			)
			.await
			.unwrap_err()
			.code,
			code
		)
	}
}
#[tokio::test]
async fn foreign_wallet_never_visible() {
	let b = Book::new().await;
	let w = wallet(&b, &b.foreign().await, SOL, 0).await;
	holding(&w, SOL, "native", 100000)
		.insert(b.db())
		.await
		.unwrap();
	let v = read(&b, false, Some("GBP")).await;
	assert_eq!(v["walletCount"], 0);
	assert_eq!(v["totalMinor"], 0);
}
#[tokio::test]
async fn owned_endpoint() {
	let b = seed_pair().await;
	let v = read(&b, true, Some("GBP")).await;
	assert_eq!(v["grouping"], "byAsset");
	assert_eq!(v["totalMinor"], 47200);
}
#[tokio::test]
async fn no_login() {
	anonymous("report", "cryptoBreakdown").await
}
