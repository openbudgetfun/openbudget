//! Single-connection SQLite checks the final account and wallet facts after sequential writes.

use std::time::Duration;

use axum::body::Bytes;
use chrono::DateTime;
use chrono::Utc;
use openbudget_db::Account;
use openbudget_db::AccountValuation;
use openbudget_db::Id;
use openbudget_db::NewWalletHolding;
use openbudget_db::Wallet;
use serde_json::json;

use super::support::*;
use crate::api::codec::ApiError;
use crate::wallets::network::Network;
use crate::wallets::service::entity_today;

struct Fixture {
	wallet: Id<Wallet>,
	account: Id<Account>,
}

async fn seed(book: &mut Book) -> Fixture {
	let wallet = book
		.seed_wallet(Network::SolanaMainnet, WALLET_A, None)
		.await;
	NewWalletHolding {
		wallet_id: wallet.id,
		network: wallet.network.clone(),
		asset_id: "native".into(),
		position: String::new(),
		symbol: Some("SOL".into()),
		name: Some("Solana".into()),
		token_program: None,
		decimals: 9,
		quantity_raw: "1000000000".into(),
		is_nft: false,
		spam_verdict: "clean".into(),
		price_currency_code: Some("USD".into()),
		unit_price: Some("150".into()),
		value_minor: Some(15000),
		price_source: Some("jupiter".into()),
		price_quality: "live".into(),
		price_confidence: Some("high".into()),
		price_as_of: Some(utc(2026, 1, 1)),
		cost_basis_minor: None,
		realized_pnl_minor: None,
		pnl_as_of: None,
		metadata_json: None,
	}
	.insert(&book.db)
	.await
	.unwrap();
	let mut solana = holding("native", 9, "1000000000", Some("150"));
	solana.symbol = Some("SOL".into());
	solana.name = Some("Solana".into());
	book.script(Scripted::fixed(snapshot(Some(vec![solana]), Vec::new())));
	book.clear_events();
	Fixture {
		wallet: wallet.id,
		account: wallet.account_id,
	}
}

async fn call(book: &Book, method: &str, body: serde_json::Value) -> Result<(), ApiError> {
	Box::pin(crate::api::budget::dispatch(
		&book.state,
		"account",
		method,
		&book.headers(),
		&Bytes::from(body.to_string()),
	))
	.await
	.map(|_| ())
}

async fn settle<A, B>(first: impl Future<Output = A>, second: impl Future<Output = B>) -> (A, B) {
	// Both futures are large; boxing keeps them off the test thread's stack.
	let (first, second) = (Box::pin(first), Box::pin(second));
	Box::pin(tokio::time::timeout(Duration::from_secs(30), async {
		(first.await, second.await)
	}))
	.await
	.expect("sequential writes timed out")
}

/// Runs `body` on a thread with a 32 MiB stack: the account router's
/// future is too deep for the default test stack in a debug build.
fn on_big_stack(body: impl Future<Output = ()> + Send + 'static) {
	std::thread::Builder::new()
		.stack_size(32 * 1024 * 1024)
		.spawn(move || {
			tokio::runtime::Builder::new_current_thread()
				.enable_all()
				.build()
				.unwrap()
				.block_on(body);
		})
		.unwrap()
		.join()
		.unwrap();
}

fn today(book: &Book) -> DateTime<Utc> {
	entity_today(&book.entity, utc(2026, 1, 1)).unwrap()
}

async fn today_valuation(book: &Book, account: Id<Account>) -> Option<AccountValuation> {
	let date = today(book);
	AccountValuation::query()
		.filter(|v| v.account_id.eq(account) & v.valuation_date.eq(date))
		.first(&book.db)
		.await
		.unwrap()
}

/// A completed delete removes the wallet with its account; a completed
/// sync leaves a valuation-backed account whose balance matches its newest
/// valuation.
async fn expect_consistent_wallet_facts(
	book: &Book,
	fixture: &Fixture,
	delete: Result<(), ApiError>,
) {
	for (_, account) in book.events() {
		if let Some(account) = account {
			assert_eq!(
				account, fixture.account,
				"a committed wallet write publishes only its own account"
			);
		}
	}
	let Some(account) = book.account(fixture.account).await else {
		assert!(
			book.wallet(fixture.wallet).await.is_none(),
			"deleting the account cascades its wallet"
		);
		assert!(
			delete.is_ok(),
			"an account only disappears when its delete committed"
		);
		return;
	};
	assert!(delete.is_err());
	let wallet = book.wallet(fixture.wallet).await.unwrap();
	assert_eq!(wallet.account_id, fixture.account);
	let valuation = today_valuation(book, fixture.account).await.unwrap();
	assert_eq!(account.balance_minor, valuation.value_minor);
}

// PG-RACE: Hold the wallet row and verify account-first locking for sync against account deletion.
#[test]
fn sequential_sync_then_delete_keeps_consistent_facts() {
	on_big_stack(async {
		let mut book = Book::new().await;
		let fixture = seed(&mut book).await;
		let (_, delete) = settle(
			book.wallets.sync(book.caller(), fixture.wallet, true),
			call(
				&book,
				"delete",
				json!({"accountId": fixture.account.to_string()}),
			),
		)
		.await;
		expect_consistent_wallet_facts(&book, &fixture, delete).await;
	});
}

// PG-RACE: Hold the wallet row and verify account-first locking for reconnect against account deletion.
#[test]
fn sequential_reconnect_then_delete_keeps_consistent_facts() {
	on_big_stack(async {
		let mut book = Book::new().await;
		let fixture = seed(&mut book).await;
		let (_, delete) = settle(
			book.wallets.connect(
				book.caller(),
				book.entity.id,
				Network::SolanaMainnet,
				WALLET_A,
				Some("Renamed while deleting"),
				Some("Renamed account while deleting"),
				None,
			),
			call(
				&book,
				"delete",
				json!({"accountId": fixture.account.to_string()}),
			),
		)
		.await;
		expect_consistent_wallet_facts(&book, &fixture, delete).await;
	});
}

// PG-RACE: Hold the wallet row and verify account-first locking for manual valuation against sync.
#[test]
fn sequential_sync_then_manual_valuation_keeps_consistent_facts() {
	on_big_stack(async {
		let mut book = Book::new().await;
		let fixture = seed(&mut book).await;
		let (sync, set) = settle(
			book.wallets.sync(book.caller(), fixture.wallet, true),
			call(
				&book,
				"setValuation",
				json!({
					"accountId": fixture.account.to_string(),
					"valuationDate": today(&book).to_rfc3339(),
					"valueMinor": 99900,
					"note": "manual while syncing",
				}),
			),
		)
		.await;
		sync.unwrap();
		set.unwrap();
		let account = book.account(fixture.account).await.unwrap();
		let valuation = today_valuation(&book, fixture.account).await.unwrap();
		assert!(
			[15000, 99900].contains(&valuation.value_minor),
			"the valuation that commits last is the stored one"
		);
		assert!(["wallet", "manual"].contains(&valuation.source.as_str()));
		assert_eq!(account.balance_minor, valuation.value_minor);
	});
}
