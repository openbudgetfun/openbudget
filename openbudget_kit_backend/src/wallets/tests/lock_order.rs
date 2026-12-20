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

pub(super) async fn call(
	book: &Book,
	method: &str,
	body: serde_json::Value,
) -> Result<(), ApiError> {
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
	let rows = AccountValuation::query()
		.filter(|v| v.account_id.eq(account) & v.valuation_date.eq(date))
		.all(&book.db)
		.await
		.unwrap();
	assert!(rows.len() <= 1);
	rows.into_iter().next()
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

#[test]
fn sequential_sync_then_delete_keeps_consistent_facts() {
	on_big_stack(async {
		let mut book = Book::new().await;
		let fixture = seed(&mut book).await;
		let (sync, delete) = settle(
			book.wallets.sync(book.caller(), fixture.wallet, true),
			call(
				&book,
				"delete",
				json!({"accountId": fixture.account.to_string()}),
			),
		)
		.await;
		sync.unwrap();
		expect_consistent_wallet_facts(&book, &fixture, delete).await;
	});
}

#[test]
fn sequential_reconnect_then_delete_keeps_consistent_facts() {
	on_big_stack(async {
		let mut book = Book::new().await;
		let fixture = seed(&mut book).await;
		let (connected, delete) = settle(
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
		let connected = connected.unwrap();
		assert_eq!(
			(connected.id, connected.account_id),
			(fixture.wallet, fixture.account)
		);
		assert!(!book.events().is_empty());
		expect_consistent_wallet_facts(&book, &fixture, delete).await;
	});
}

#[test]
fn sequential_manual_valuation_then_sync_keeps_consistent_facts() {
	on_big_stack(async {
		let mut book = Book::new().await;
		let fixture = seed(&mut book).await;
		let (set, sync) = settle(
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
			book.wallets.sync(book.caller(), fixture.wallet, true),
		)
		.await;
		sync.unwrap();
		set.unwrap();
		let account = book.account(fixture.account).await.unwrap();
		let valuation = today_valuation(&book, fixture.account).await.unwrap();
		assert_eq!(valuation.value_minor, 15000);
		assert_eq!(valuation.source, "wallet");
		assert_eq!(account.balance_minor, valuation.value_minor);
	});
}

pub(super) fn expected_after_manual(result: Result<(), ApiError>) -> (i64, &'static str) {
	match result {
		Ok(()) => (99900, "manual"),
		Err(error) => {
			// The insert-only handler can reject an existing daily key.
			assert_eq!(
				error.message,
				"a `account_valuation` row with the same unique value already exists"
			);
			(15000, "wallet")
		}
	}
}

#[test]
fn sequential_sync_then_manual_valuation_matches_the_last_committed_writer() {
	on_big_stack(async {
		let mut book = Book::new().await;
		let fixture = seed(&mut book).await;
		book.wallets
			.sync(book.caller(), fixture.wallet, true)
			.await
			.unwrap();
		let prior = today_valuation(&book, fixture.account).await.unwrap();
		let result = call(
			&book,
			"setValuation",
			json!({
				"accountId": fixture.account.to_string(),
				"valuationDate": today(&book).to_rfc3339(),
				"valueMinor": 99900,
			}),
		)
		.await;
		let expected = expected_after_manual(result);
		let valuation = today_valuation(&book, fixture.account).await.unwrap();
		assert_eq!(valuation.id, prior.id);
		assert_eq!((valuation.value_minor, valuation.source.as_str()), expected);
		book.expect_balances_consistent().await;
	});
}

#[test]
fn sync_and_revaluation_keep_the_later_stored_balance() {
	on_big_stack(async {
		let mut book = Book::new().await;
		let fixture = seed(&mut book).await;
		call(
			&book,
			"setValuation",
			json!({
				"accountId": fixture.account.to_string(),
				"valuationDate": "2026-01-02",
				"valueMinor": 99900,
			}),
		)
		.await
		.unwrap();
		book.wallets
			.sync(book.caller(), fixture.wallet, true)
			.await
			.unwrap();
		let prior = today_valuation(&book, fixture.account).await.unwrap();
		assert_eq!(prior.value_minor, 15000);
		book.expect_balances_consistent().await;
		book.wallets
			.revalue(book.caller(), fixture.wallet, Some(&Default::default()))
			.await
			.unwrap();
		let updated = today_valuation(&book, fixture.account).await.unwrap();
		assert_eq!(updated.id, prior.id);
		assert_eq!(
			book.account(fixture.account).await.unwrap().balance_minor,
			99900
		);
		book.expect_balances_consistent().await;
	});
}

#[test]
fn sequential_delete_then_reconnect_creates_and_publishes_only_the_replacement() {
	on_big_stack(async {
		let mut book = Book::new().await;
		let fixture = seed(&mut book).await;
		call(
			&book,
			"delete",
			json!({"accountId":fixture.account.to_string()}),
		)
		.await
		.unwrap();
		assert!(book.wallet(fixture.wallet).await.is_none());
		assert!(book.account(fixture.account).await.is_none());
		book.clear_events();
		let replacement = book
			.connect_as(WALLET_A, Some("Reconnected"))
			.await
			.unwrap();
		assert_ne!(replacement.id, fixture.wallet);
		assert_ne!(replacement.account_id, fixture.account);
		assert_eq!(replacement.sync_status, "synced");
		let accounts = Account::query().all(&book.db).await.unwrap();
		let wallets = Wallet::query().all(&book.db).await.unwrap();
		assert_eq!(accounts.len(), 1);
		assert_eq!(wallets.len(), 1);
		assert_eq!(wallets[0].id, replacement.id);
		assert_eq!(accounts[0].id, replacement.account_id);
		assert_eq!(accounts[0].balance_minor, 15000);
		let events = book.events();
		assert!(!events.is_empty());
		assert!(
			events
				.iter()
				.all(|(_, id)| *id == Some(replacement.account_id))
		);
		book.expect_balances_consistent().await;
	});
}
