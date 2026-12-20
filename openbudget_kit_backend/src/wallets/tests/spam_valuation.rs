//! Port of `wallet_spam_valuation_test.dart`: spam verdicts, the person's
//! own verdicts, and price staleness decide what counts toward the value.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use chrono::DateTime;
use chrono::Utc;
use openbudget_db::Id;
use openbudget_db::Wallet;
use openbudget_db::WalletHolding;

use super::support::*;
use crate::wallets::provider::ProviderHolding;
use crate::wallets::provider::Snapshot;
use crate::wallets::provider::quality;
use crate::wallets::spam;

fn token(asset_id: &str, symbol: &str, unit_price: Option<&str>) -> ProviderHolding {
	let mut holding = holding(asset_id, 6, "1000000", unit_price);
	holding.symbol = Some(symbol.into());
	holding
}

fn token_priced_at(as_of: DateTime<Utc>) -> ProviderHolding {
	let mut holding = token("TokenX", "FOO", None);
	let mut quote = price(Some(exact("100")), None, "USD");
	quote.as_of = as_of;
	holding.prices = vec![quote];
	holding
}

async fn connect(book: &mut Book, holdings: Vec<ProviderHolding>) -> Wallet {
	book.connect_with(Scripted::fixed(snapshot(Some(holdings), vec![])))
		.await
}

async fn holdings(book: &Book, wallet: &Wallet) -> Vec<WalletHolding> {
	WalletHolding::query()
		.filter(|h| h.wallet_id.eq(wallet.id))
		.all(&book.db)
		.await
		.unwrap()
}

/// The first read answers `first`, every later read `second`.
fn counting(first: Snapshot, second: Snapshot) -> Arc<Scripted> {
	let calls = Arc::new(AtomicUsize::new(0));
	Scripted::new(move |_| {
		let call = calls.fetch_add(1, Ordering::SeqCst);
		let snapshot = if call == 0 {
			first.clone()
		} else {
			second.clone()
		};
		async move { Ok(snapshot) }
	})
}

// allowedByUser survives resync and counts

#[tokio::test]
async fn verdict_persists_and_valuation_counts() {
	let mut book = Book::new().await;
	let wallet = connect(&mut book, vec![token("TokenX", "FOO", Some("100"))]).await;
	let holding = holdings(&book, &wallet).await.remove(0);
	book.wallets
		.set_holding_verdict(book.caller(), holding.id, Some(spam::ALLOWED_BY_USER))
		.await
		.unwrap();
	// Resync with the same provider output.
	let result = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(
		holdings(&book, &wallet).await[0].spam_verdict,
		spam::ALLOWED_BY_USER
	);
	assert_eq!(result.total_value_minor, Some(10000));
	book.expect_balances_consistent().await;
}

// hiddenByUser survives resync and does not count

#[tokio::test]
async fn verdict_persists_and_valuation_excludes() {
	let mut book = Book::new().await;
	let wallet = connect(&mut book, vec![token("TokenX", "FOO", Some("100"))]).await;
	let holding = holdings(&book, &wallet).await.remove(0);
	book.wallets
		.set_holding_verdict(book.caller(), holding.id, Some(spam::HIDDEN_BY_USER))
		.await
		.unwrap();
	let result = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(
		holdings(&book, &wallet).await[0].spam_verdict,
		spam::HIDDEN_BY_USER
	);
	assert_eq!(result.total_value_minor, Some(0));
	book.expect_balances_consistent().await;
}

// Solana valuation excludes suspected token

#[tokio::test]
async fn fake_usdc_with_non_canonical_mint_is_suspected_and_uncounted() {
	let mut book = Book::new().await;
	let wallet = connect(
		&mut book,
		vec![
			holding("native", 9, "1000000000", Some("150")),
			token("FakeMint123", "USDC", Some("100")),
		],
	)
	.await;
	let rows = holdings(&book, &wallet).await;
	let fake = rows.iter().find(|h| h.asset_id == "FakeMint123").unwrap();
	assert_eq!(fake.spam_verdict, spam::SUSPECTED);
	let result = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	// Only the native coin counts.
	assert_eq!(result.total_value_minor, Some(15000));
	book.expect_balances_consistent().await;
}

// price staleness

#[tokio::test]
async fn eight_days_old_leaves_holding_unpriced_and_uncounted() {
	let mut book = Book::new().await;
	let provider = counting(
		snapshot(Some(vec![token_priced_at(utc(2025, 12, 24))]), vec![]),
		snapshot(Some(vec![token("TokenX", "FOO", None)]), vec![]),
	);
	let wallet = book.connect_with(provider).await;
	let result = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	let rows = holdings(&book, &wallet).await;
	assert_eq!(rows[0].price_quality, quality::UNPRICED);
	assert_eq!(rows[0].value_minor, None);
	assert_eq!(result.total_value_minor, Some(0));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn six_days_old_is_cached_low_confidence_counted() {
	let mut book = Book::new().await;
	let provider = counting(
		snapshot(Some(vec![token_priced_at(utc(2025, 12, 26))]), vec![]),
		snapshot(Some(vec![token("TokenX", "FOO", None)]), vec![]),
	);
	let wallet = book.connect_with(provider).await;
	let result = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	let rows = holdings(&book, &wallet).await;
	assert_eq!(rows[0].price_quality, quality::CACHED);
	assert_eq!(rows[0].price_confidence.as_deref(), Some("low"));
	assert!(rows[0].value_minor.is_some());
	assert_eq!(result.total_value_minor, Some(10000));
	book.expect_balances_consistent().await;
}

// setHoldingVerdict

#[tokio::test]
async fn owner_can_set_and_clear_a_verdict() {
	let mut book = Book::new().await;
	let wallet = connect(&mut book, vec![token("TokenX", "FOO", Some("100"))]).await;
	let holding = holdings(&book, &wallet).await.remove(0);
	let hidden = book
		.wallets
		.set_holding_verdict(book.caller(), holding.id, Some(spam::HIDDEN_BY_USER))
		.await
		.unwrap();
	assert_eq!(hidden.spam_verdict, spam::HIDDEN_BY_USER);
	let cleared = book
		.wallets
		.set_holding_verdict(book.caller(), holding.id, None)
		.await
		.unwrap();
	assert_eq!(cleared.spam_verdict, spam::CLEAN);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn another_user_gets_forbidden_missing_id_not_found() {
	let mut book = Book::new().await;
	let wallet = connect(&mut book, vec![token("TokenX", "FOO", Some("100"))]).await;
	let holding = holdings(&book, &wallet).await.remove(0);
	let foreign = book.other().await;
	assert_code(
		foreign
			.wallets
			.set_holding_verdict(foreign.caller(), holding.id, Some(spam::ALLOWED_BY_USER))
			.await,
		"ForbiddenException",
	);
	let missing: Id<WalletHolding> =
		Id::from_uuid(uuid::Uuid::parse_str("30000000-0000-4000-a000-000000000001").unwrap());
	assert_code(
		book.wallets
			.set_holding_verdict(book.caller(), missing, Some(spam::ALLOWED_BY_USER))
			.await,
		"NotFoundException",
	);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn clearing_hands_control_back_to_classifier_on_next_sync() {
	let mut book = Book::new().await;
	let wallet = connect(&mut book, vec![token("FakeMint123", "USDC", Some("100"))]).await;
	let holding = holdings(&book, &wallet).await.remove(0);
	assert_eq!(holding.spam_verdict, spam::SUSPECTED);
	book.wallets
		.set_holding_verdict(book.caller(), holding.id, Some(spam::ALLOWED_BY_USER))
		.await
		.unwrap();
	let cleared = book
		.wallets
		.set_holding_verdict(book.caller(), holding.id, None)
		.await
		.unwrap();
	// Reclassified by the classifier: suspected.
	assert_eq!(cleared.spam_verdict, spam::SUSPECTED);
	let result = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(
		holdings(&book, &wallet).await[0].spam_verdict,
		spam::SUSPECTED
	);
	// Not counted.
	assert_eq!(result.total_value_minor, Some(0));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn an_unknown_verdict_is_refused() {
	let mut book = Book::new().await;
	let wallet = connect(&mut book, vec![token("TokenX", "FOO", Some("100"))]).await;
	let holding = holdings(&book, &wallet).await.remove(0);
	assert_code(
		book.wallets
			.set_holding_verdict(book.caller(), holding.id, Some("trusted"))
			.await,
		"ValidationException",
	);
	book.expect_balances_consistent().await;
}
