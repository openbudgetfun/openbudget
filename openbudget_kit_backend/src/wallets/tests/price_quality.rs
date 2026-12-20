//! Port of `wallet_price_quality_test.dart`: what a revaluation records
//! about where a price came from and how far it can be trusted.

use std::sync::Arc;

use chrono::DateTime;
use chrono::TimeZone;
use chrono::Utc;
use openbudget_db::NewAssetPrice;
use openbudget_db::Wallet;
use openbudget_db::WalletHolding;

use super::support::*;
use crate::wallets::http::FakeHttp;
use crate::wallets::http::HttpResponse;
use crate::wallets::network::ChainFamily;
use crate::wallets::network::Network;
use crate::wallets::provider::ProviderHolding;
use crate::wallets::provider::Snapshot;
use crate::wallets::provider::quality;

const EVM_ADDRESS: &str = "0x1111111111111111111111111111111111111111";
const TOKEN: &str = "0x2222222222222222222222222222222222222222";
const ETH_QUANTITY: &str = "1000000000000000000";

fn now() -> DateTime<Utc> {
	Utc.with_ymd_and_hms(2026, 1, 10, 12, 0, 0).unwrap()
}

fn unpriced(
	asset_id: &str,
	decimals: i64,
	quantity: &str,
	symbol: Option<&str>,
) -> ProviderHolding {
	let mut holding = holding_on(Network::EthereumMainnet, asset_id, decimals, quantity, None);
	holding.symbol = symbol.map(str::to_owned);
	holding
}

async fn connect(book: &mut Book, holdings: Option<Vec<ProviderHolding>>) -> Wallet {
	book.set_now(now());
	let snapshot = Snapshot {
		read_networks: vec![Network::EthereumMainnet],
		holdings: holdings.unwrap_or_else(|| vec![unpriced("native", 18, ETH_QUANTITY, None)]),
		..Snapshot::default()
	};
	book.register(ChainFamily::Evm, Scripted::fixed(snapshot));
	book.wallets
		.connect(
			book.caller(),
			book.entity.id,
			Network::EthereumMainnet,
			EVM_ADDRESS,
			Some("Vault"),
			Some("Crypto account"),
			None,
		)
		.await
		.unwrap()
}

async fn holdings(book: &Book, wallet: &Wallet) -> Vec<WalletHolding> {
	WalletHolding::query()
		.filter(|h| h.wallet_id.eq(wallet.id))
		.all(&book.db)
		.await
		.unwrap()
}

#[tokio::test]
async fn when_the_session_carries_a_coingecko_pro_key_then_revalue_sends_it_to_the_pro_host() {
	let mut book = Book::new().await;
	let wallet = connect(&mut book, None).await;
	book.set_setting("COINGECKO_PRO_API_KEY", "pro-secret");
	let http = FakeHttp::new(|_| Ok(HttpResponse::ok(r#"{"ethereum":{"usd":2000}}"#)));
	book.wallets.http = Arc::new(http.clone());
	book.wallets
		.revalue(book.caller(), wallet.id, None)
		.await
		.unwrap();
	let requests = http.seen();
	assert_eq!(requests.len(), 1);
	assert!(
		requests[0]
			.url
			.starts_with("https://pro-api.coingecko.com/")
	);
	assert_eq!(
		requests[0].header_value("x-cg-pro-api-key"),
		Some("pro-secret")
	);
	assert_eq!(holdings(&book, &wallet).await[0].value_minor, Some(200_000));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_price_comes_from_the_stored_cache_then_revalue_records_it_as_cached_with_low_confidence()
 {
	let mut book = Book::new().await;
	let wallet = connect(&mut book, None).await;
	NewAssetPrice {
		network: "ethereumMainnet".into(),
		asset_id: "native".into(),
		symbol: None,
		currency_code: "USD".into(),
		unit_price: "250.5".into(),
		source: "coingecko".into(),
		fetched_at: now() - chrono::Duration::minutes(5),
		expires_at: now() + chrono::Duration::minutes(10),
	}
	.insert(&book.db)
	.await
	.unwrap();
	// The book's HTTP panics on any request: a cached price calls nothing.
	book.wallets
		.revalue(book.caller(), wallet.id, None)
		.await
		.unwrap();
	let row = &holdings(&book, &wallet).await[0];
	assert_eq!(row.unit_price.as_deref(), Some("250.5"));
	assert_eq!(row.value_minor, Some(25050));
	assert_eq!(row.price_quality, quality::CACHED);
	assert_eq!(row.price_confidence.as_deref(), Some("low"));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_a_source_quotes_the_asset_then_revalue_records_it_as_live_with_high_confidence() {
	let mut book = Book::new().await;
	let wallet = connect(&mut book, None).await;
	book.wallets.http = Arc::new(FakeHttp::new(|_| {
		Ok(HttpResponse::ok(r#"{"ethereum":{"usd":1940.13}}"#))
	}));
	book.wallets
		.revalue(book.caller(), wallet.id, None)
		.await
		.unwrap();
	let row = &holdings(&book, &wallet).await[0];
	assert_eq!(row.unit_price.as_deref(), Some("1940.13"));
	assert_eq!(row.value_minor, Some(194_013));
	assert_eq!(row.price_quality, quality::LIVE);
	assert_eq!(row.price_confidence.as_deref(), Some("high"));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_no_source_quotes_an_eight_day_old_holding_then_revalue_clears_it_and_leaves_it_out_of_the_valuation()
 {
	let mut book = Book::new().await;
	let wallet = connect(
		&mut book,
		Some(vec![
			unpriced("native", 18, ETH_QUANTITY, None),
			unpriced(TOKEN, 6, "1000000000", Some("OLD")),
		]),
	)
	.await;
	let mut stale = holdings(&book, &wallet)
		.await
		.into_iter()
		.find(|h| h.asset_id == TOKEN)
		.unwrap();
	stale.unit_price = Some("100".into());
	stale.value_minor = Some(10_000_000);
	stale.price_source = Some("coingecko".into());
	stale.price_quality = quality::LIVE.into();
	stale.price_confidence = Some("high".into());
	stale.price_as_of = Some(now() - chrono::Duration::days(8));
	stale.save(&book.db).await.unwrap();
	book.wallets.http = Arc::new(FakeHttp::new(|request| {
		if request.url.contains("token_price") {
			return Ok(HttpResponse::ok(""));
		}
		if request.url.contains("llama") {
			return Ok(HttpResponse::ok(r#"{"coins":{}}"#));
		}
		Ok(HttpResponse::ok(r#"{"ethereum":{"usd":2000}}"#))
	}));
	book.wallets
		.revalue(book.caller(), wallet.id, None)
		.await
		.unwrap();
	let rows = holdings(&book, &wallet).await;
	let stale = rows.iter().find(|h| h.asset_id == TOKEN).unwrap();
	assert_eq!(stale.value_minor, None);
	assert_eq!(stale.unit_price, None);
	assert_eq!(stale.price_as_of, None);
	assert_eq!(stale.price_quality, quality::UNPRICED);
	let native = rows.iter().find(|h| h.asset_id == "native").unwrap();
	assert_eq!(native.value_minor, Some(200_000));
	let revaluation = book
		.valuations(wallet.account_id)
		.await
		.into_iter()
		.find(|v| v.valuation_date == utc(2026, 1, 10))
		.unwrap();
	assert_eq!(revaluation.value_minor, 200_000);
	book.expect_balances_consistent().await;
}
