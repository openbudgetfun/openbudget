//! Port of `wallet_endpoint_test.dart`: connect, reads, sync, throttle,
//! transactions, disconnect and change events.

use std::sync::Arc;
use std::sync::Mutex;

use openbudget_db::Account;
use openbudget_db::Id;
use openbudget_db::Wallet;
use openbudget_db::WalletTransaction;

use super::support::*;
use crate::wallets::Caller;
use crate::wallets::network::Network;
use crate::wallets::provider::ProviderError;
use crate::wallets::provider::quality;

fn uuid_id<T>(raw: &str) -> Id<T> {
	Id::from_uuid(uuid::Uuid::parse_str(raw).unwrap())
}

// Given WalletEndpoint connect

#[tokio::test]
async fn when_connecting_atomically_then_creates_a_fixed_crypto_account() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, vec![])))
		.await;
	assert_eq!(wallet.entity_id, book.entity.id);
	assert_eq!(wallet.network, "solanaMainnet");
	assert_eq!(wallet.address, WALLET_A);
	assert_eq!(wallet.sync_status, "synced");
	assert_eq!(wallet.last_sync_error, None);
	let account = book.account(wallet.account_id).await.unwrap();
	assert_eq!(account.kind, "crypto");
	assert_eq!(account.currency_code, "USD");
	assert_eq!(account.balance_source, "valuations");
	assert!(!account.on_budget);
	assert_eq!(account.name, "Crypto account");
	assert_eq!(account.balance_minor, 15000);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_connecting_twice_then_reuses_the_same_wallet_and_account() {
	let mut book = Book::new().await;
	let first = book
		.connect_with(Scripted::fixed(snapshot(None, vec![])))
		.await;
	let second = book.connect_as(WALLET_A, Some("Renamed")).await.unwrap();
	assert_eq!(second.id, first.id);
	assert_eq!(second.account_id, first.account_id);
	assert_eq!(second.label.as_deref(), Some("Renamed"));
	let accounts = Account::query()
		.filter(|a| a.entity_id.eq(book.entity.id))
		.all(&book.db)
		.await
		.unwrap();
	assert_eq!(accounts.len(), 1);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn sequential_connect_is_idempotent_for_wallet_and_account() {
	let mut book = Book::new().await;
	book.script(Scripted::fixed(snapshot(None, vec![])));
	let connect = || {
		book.wallets.connect(
			book.caller(),
			book.entity.id,
			Network::SolanaMainnet,
			WALLET_A,
			None,
			None,
			None,
		)
	};
	let (first, second) = (connect().await, connect().await);
	assert_eq!(first.unwrap().id, second.unwrap().id);
	let wallets = Wallet::query()
		.filter(|w| w.entity_id.eq(book.entity.id) & w.address.eq(WALLET_A.to_owned()))
		.all(&book.db)
		.await
		.unwrap();
	assert_eq!(wallets.len(), 1);
	let accounts = Account::query()
		.filter(|a| a.entity_id.eq(book.entity.id))
		.all(&book.db)
		.await
		.unwrap();
	assert_eq!(accounts.len(), 1);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_address_is_not_32_base58_bytes_then_rejects_it() {
	let book = Book::new().await;
	let padded = "1".repeat(33);
	for address in ["", "not-a-wallet", "0OIl", padded.as_str()] {
		assert_code(book.connect_as(address, None).await, "ValidationException");
	}
	let wallets = Wallet::query()
		.filter(|w| w.entity_id.eq(book.entity.id))
		.all(&book.db)
		.await
		.unwrap();
	assert!(wallets.is_empty());
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_another_owner_connects_then_rejects_the_foreign_entity() {
	let book = Book::new().await;
	let foreign = book.other().await;
	let result = book
		.wallets
		.connect(
			book.caller(),
			foreign.entity.id,
			Network::SolanaMainnet,
			WALLET_A,
			None,
			None,
			None,
		)
		.await;
	assert_code(result, "ForbiddenException");
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_entity_is_archived_then_rejects_the_write() {
	let book = Book::new().await;
	let archived = book.add_entity("Archived", Some(utc(2026, 1, 1))).await;
	let result = book
		.wallets
		.connect(
			book.caller(),
			archived.id,
			Network::SolanaMainnet,
			WALLET_A,
			None,
			None,
			None,
		)
		.await;
	assert_code(result, "ValidationException");
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_initial_sync_fails_then_keeps_the_wallet_usable() {
	let mut book = Book::new().await;
	let wallet = book.connect_with(Scripted::failing("rpc down")).await;
	assert_eq!(wallet.sync_status, "failed");
	assert!(wallet.last_sync_error.unwrap().contains("rpc down"));
	assert_eq!(wallet.last_signature, None);
	let account = book.account(wallet.account_id).await.unwrap();
	assert_eq!(account.kind, "crypto");
	assert_eq!(account.balance_minor, 0);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_a_later_sync_succeeds_then_clears_the_failed_status() {
	let mut book = Book::new().await;
	let wallet = book.connect_with(Scripted::failing("rpc down")).await;
	assert_eq!(wallet.sync_status, "failed");
	book.script(Scripted::fixed(snapshot(None, vec![])));
	let synced = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(synced.wallet_id, wallet.id.to_string());
	let reread = book.wallet(wallet.id).await.unwrap();
	assert_eq!(reread.sync_status, "synced");
	assert_eq!(reread.last_sync_error, None);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_network_is_devnet_then_stores_that_network_only() {
	let book = Book::new().await;
	let wallet = book
		.wallets
		.connect(
			book.caller(),
			book.entity.id,
			Network::SolanaDevnet,
			WALLET_A,
			None,
			None,
			None,
		)
		.await
		.unwrap();
	assert_eq!(wallet.network, "solanaDevnet");
	assert_eq!(wallet.address, WALLET_A);
	book.expect_balances_consistent().await;
}

// Given WalletEndpoint reads

#[tokio::test]
async fn when_another_owner_reads_then_rejects_every_path() {
	let book = Book::new().await;
	let mut foreign = book.other().await;
	foreign.script(Scripted::fixed(snapshot(
		None,
		vec![incoming("sig-foreign", None)],
	)));
	let foreign_wallet = foreign
		.wallets
		.connect(
			foreign.caller(),
			foreign.entity.id,
			Network::SolanaMainnet,
			WALLET_B,
			None,
			None,
			None,
		)
		.await
		.unwrap();
	let transaction = foreign
		.wallets
		.list_transactions(foreign.caller(), foreign_wallet.id, None, None)
		.await
		.unwrap()
		.remove(0);
	let me = book.caller();
	let w = &book.wallets;
	let id = foreign_wallet.id;
	assert_code(w.list(me, foreign.entity.id).await, "ForbiddenException");
	assert_code(
		w.get_for_account(me, foreign_wallet.account_id).await,
		"ForbiddenException",
	);
	assert_code(w.sync(me, id, false).await, "ForbiddenException");
	assert_code(w.list_holdings(me, id).await, "ForbiddenException");
	assert_code(
		w.list_transactions(me, id, None, None).await,
		"ForbiddenException",
	);
	assert_code(
		w.list_tax_year_summaries(me, id).await,
		"ForbiddenException",
	);
	assert_code(
		w.update_transaction_metadata(me, transaction.id, None, None, Some("mine now".into()))
			.await,
		"ForbiddenException",
	);
	assert_code(w.list_network_states(me, id).await, "ForbiddenException");
	assert_code(
		w.set_scan_networks(me, id, None).await,
		"ForbiddenException",
	);
	assert_code(w.disconnect(me, id, false).await, "ForbiddenException");
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_ids_are_missing_then_every_path_is_not_found() {
	let book = Book::new().await;
	let missing_wallet: Id<Wallet> = uuid_id("30000000-0000-4000-a000-000000000001");
	let missing_account: Id<Account> = uuid_id("30000000-0000-4000-a000-000000000002");
	let me = book.caller();
	let w = &book.wallets;
	assert_code(
		w.get_for_account(me, missing_account).await,
		"NotFoundException",
	);
	assert_code(w.sync(me, missing_wallet, false).await, "NotFoundException");
	assert_code(
		w.list_holdings(me, missing_wallet).await,
		"NotFoundException",
	);
	assert_code(
		w.list_transactions(me, missing_wallet, None, None).await,
		"NotFoundException",
	);
	assert_code(
		w.list_tax_year_summaries(me, missing_wallet).await,
		"NotFoundException",
	);
	assert_code(
		w.disconnect(me, missing_wallet, false).await,
		"NotFoundException",
	);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_listing_one_entity_then_returns_its_wallets_only() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, vec![])))
		.await;
	let other = book.add_entity("Other", None).await;
	let other_wallet = book
		.wallets
		.connect(
			book.caller(),
			other.id,
			Network::SolanaMainnet,
			WALLET_B,
			None,
			None,
			None,
		)
		.await
		.unwrap();
	let primary = book
		.wallets
		.list(book.caller(), book.entity.id)
		.await
		.unwrap();
	let secondary = book.wallets.list(book.caller(), other.id).await.unwrap();
	assert_eq!(
		primary.iter().map(|w| w.id).collect::<Vec<_>>(),
		[wallet.id]
	);
	assert_eq!(
		secondary.iter().map(|w| w.id).collect::<Vec<_>>(),
		[other_wallet.id]
	);
	let found = book
		.wallets
		.get_for_account(book.caller(), wallet.account_id)
		.await
		.unwrap()
		.unwrap();
	assert_eq!(found.id, wallet.id);
	book.expect_balances_consistent().await;
}

// Given WalletEndpoint sync

#[tokio::test]
async fn when_syncing_then_values_holdings_exactly_and_writes_today_once() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			Some(vec![
				holding("native", 9, "1500000000", Some("150")),
				holding(MINT, 6, "2000000", Some("2.5")),
			]),
			vec![],
		)))
		.await;
	let holdings = book
		.wallets
		.list_holdings(book.caller(), wallet.id)
		.await
		.unwrap();
	assert_eq!(
		holdings
			.iter()
			.map(|h| h.asset_id.as_str())
			.collect::<Vec<_>>(),
		["native", MINT]
	);
	assert_eq!(holdings[0].quantity_raw, "1500000000");
	assert_eq!(holdings[0].unit_price.as_deref(), Some("150"));
	assert_eq!(holdings[0].value_minor, Some(22500));
	assert_eq!(holdings[1].value_minor, Some(500));
	assert_eq!(holdings[0].price_quality, quality::LIVE);
	let valuation = book.today_valuation(wallet.account_id).await.unwrap();
	assert_eq!(valuation.source, "wallet");
	assert_eq!(valuation.value_minor, 23000);
	assert_eq!(
		book.account(wallet.account_id).await.unwrap().balance_minor,
		23000
	);
	assert_eq!(book.valuations(wallet.account_id).await.len(), 1);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_quantity_exceeds_2_pow_53_then_persists_and_values_it_exactly() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			Some(vec![holding("native", 9, "9007199254740993", Some("1"))]),
			vec![],
		)))
		.await;
	let holdings = book
		.wallets
		.list_holdings(book.caller(), wallet.id)
		.await
		.unwrap();
	assert_eq!(holdings[0].quantity_raw, "9007199254740993");
	assert_eq!(holdings[0].value_minor, Some(900_719_925));
	assert_eq!(
		book.account(wallet.account_id).await.unwrap().balance_minor,
		900_719_925
	);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_a_usd_value_needs_rounding_then_rounds_half_up_once() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			Some(vec![holding(MINT, 3, "1005", Some("1"))]),
			vec![],
		)))
		.await;
	let holdings = book
		.wallets
		.list_holdings(book.caller(), wallet.id)
		.await
		.unwrap();
	assert_eq!(holdings[0].value_minor, Some(101));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_a_holding_is_an_nft_then_keeps_token_program_and_metadata() {
	let mut nft = holding(WALLET_B, 0, "1", Some("5"));
	nft.is_nft = true;
	nft.token_program = Some("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA".into());
	nft.symbol = Some("EAR".into());
	nft.name = Some("Earring".into());
	nft.metadata_json = Some(r#"{"interface":"V1_NFT"}"#.into());
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			Some(vec![holding("native", 9, "1000000000", Some("150")), nft]),
			vec![],
		)))
		.await;
	let result = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(result.holding_count, 2);
	assert_eq!(result.priced_holding_count, 2);
	assert_eq!(result.nft_holding_count, 1);
	assert_eq!(result.priced_nft_holding_count, 1);
	assert_eq!(result.unpriced_holding_count, 0);
	assert_eq!(result.valuation_coverage_ratio, Some(1.0));
	assert_eq!(result.total_value_minor, Some(15500));
	let holdings = book
		.wallets
		.list_holdings(book.caller(), wallet.id)
		.await
		.unwrap();
	let nft = holdings.iter().find(|h| h.is_nft).unwrap();
	assert!(
		nft.token_program
			.as_deref()
			.unwrap()
			.starts_with("Tokenkeg")
	);
	assert!(nft.metadata_json.as_deref().unwrap().contains("V1_NFT"));
	assert_eq!(nft.symbol.as_deref(), Some("EAR"));
	assert_eq!(nft.name.as_deref(), Some("Earring"));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_provider_has_no_price_then_marks_unpriced_and_warns() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			Some(vec![holding(MINT, 9, "1000000", None)]),
			vec![],
		)))
		.await;
	let result = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(result.priced_holding_count, 0);
	assert_eq!(result.unpriced_holding_count, 1);
	assert_eq!(result.valuation_coverage_ratio, Some(0.0));
	assert_eq!(result.total_value_minor, Some(0));
	assert!(
		result
			.warnings
			.contains(&format!("Missing price for asset {MINT}"))
	);
	let holdings = book
		.wallets
		.list_holdings(book.caller(), wallet.id)
		.await
		.unwrap();
	assert_eq!(holdings[0].price_quality, quality::UNPRICED);
	assert_eq!(holdings[0].value_minor, None);
	assert_eq!(
		book.account(wallet.account_id).await.unwrap().balance_minor,
		0
	);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_a_fresh_quote_disappears_then_reuses_it_as_clearly_cached() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			Some(vec![holding("native", 9, "1000000000", Some("2"))]),
			vec![],
		)))
		.await;
	book.script(Scripted::fixed(snapshot(
		Some(vec![holding("native", 9, "1000000000", None)]),
		vec![],
	)));
	let result = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(result.priced_holding_count, 0);
	assert_eq!(result.cached_holding_count, 1);
	assert_eq!(result.unpriced_holding_count, 0);
	assert_eq!(result.valuation_coverage_ratio, Some(1.0));
	assert_eq!(result.total_value_minor, Some(200));
	assert!(result.warnings.join(" ").contains("Using cached price"));
	let holdings = book
		.wallets
		.list_holdings(book.caller(), wallet.id)
		.await
		.unwrap();
	assert_eq!(holdings[0].price_quality, quality::CACHED);
	assert_eq!(holdings[0].price_confidence.as_deref(), Some("low"));
	assert_eq!(holdings[0].unit_price.as_deref(), Some("2"));
	assert_eq!(holdings[0].value_minor, Some(200));
	assert_eq!(
		book.account(wallet.account_id).await.unwrap().balance_minor,
		200
	);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_a_quote_is_malformed_then_ignores_it_without_losing_the_sync() {
	let mut malformed = holding(MINT, 9, "1000000", None);
	malformed.prices = vec![
		price(Some(exact("2")), None, "GBP"),
		price(None, None, "USD"),
	];
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(Some(vec![malformed]), vec![])))
		.await;
	let result = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(result.unpriced_holding_count, 1);
	assert!(result.warnings.join(" ").contains("Ignoring GBP price"));
	assert!(result.warnings.join(" ").contains("invalid provider price"));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_provider_fails_entirely_then_keeps_the_last_facts() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			Some(vec![holding("native", 9, "2000000000", Some("100"))]),
			vec![],
		)))
		.await;
	let before = book
		.wallets
		.list_holdings(book.caller(), wallet.id)
		.await
		.unwrap();
	let valuation_before = book.today_valuation(wallet.account_id).await.unwrap();
	book.clear_events();
	book.script(Scripted::failing("chain offline"));
	assert_code(
		book.wallets.sync(book.caller(), wallet.id, false).await,
		"WalletProviderException",
	);
	let after = book
		.wallets
		.list_holdings(book.caller(), wallet.id)
		.await
		.unwrap();
	assert_eq!(after[0].value_minor, before[0].value_minor);
	assert_eq!(after[0].quantity_raw, before[0].quantity_raw);
	assert_eq!(
		book.today_valuation(wallet.account_id)
			.await
			.unwrap()
			.value_minor,
		valuation_before.value_minor
	);
	assert_eq!(
		book.account(wallet.account_id).await.unwrap().balance_minor,
		20000
	);
	let failed = book.wallet(wallet.id).await.unwrap();
	assert_eq!(failed.sync_status, "failed");
	assert!(failed.last_sync_error.unwrap().contains("chain offline"));
	assert!(book.events().is_empty());
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_provider_is_late_then_does_not_overwrite_newer_facts() {
	let first_started = Arc::new(tokio::sync::Notify::new());
	let release_first = Arc::new(tokio::sync::Notify::new());
	let calls = Arc::new(Mutex::new(0));
	let provider = {
		let (first_started, release_first, calls) =
			(first_started.clone(), release_first.clone(), calls.clone());
		Scripted::new(move |_| {
			let (first_started, release_first, calls) =
				(first_started.clone(), release_first.clone(), calls.clone());
			async move {
				let call = {
					let mut calls = calls.lock().unwrap();
					*calls += 1;
					*calls
				};
				if call == 1 {
					first_started.notify_one();
					release_first.notified().await;
					return Ok(snapshot(
						Some(vec![holding("native", 9, "1000000000", Some("1"))]),
						vec![],
					));
				}
				Ok(snapshot(
					Some(vec![holding("native", 9, "1000000000", Some("2"))]),
					vec![],
				))
			}
		})
	};
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, vec![])))
		.await;
	book.script(provider);
	let first = book.wallets.sync(book.caller(), wallet.id, false);
	let second = async {
		first_started.notified().await;
		book.set_now(utc(2026, 1, 1) + chrono::Duration::minutes(1));
		let second = book
			.wallets
			.sync(book.caller(), wallet.id, false)
			.await
			.unwrap();
		assert_eq!(second.total_value_minor, Some(200));
		release_first.notify_one();
	};
	let (late, ()) = tokio::join!(first, second);
	let late = late.unwrap();
	let holdings = book
		.wallets
		.list_holdings(book.caller(), wallet.id)
		.await
		.unwrap();
	assert_eq!(holdings[0].value_minor, Some(200));
	assert_eq!(holdings[0].unit_price.as_deref(), Some("2"));
	assert_eq!(late.total_value_minor, Some(200));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_entity_is_archived_then_rejects_the_sync_before_fetching() {
	let mut book = Book::new().await;
	let provider = Scripted::fixed(snapshot(None, vec![]));
	let wallet = book.connect_with(provider.clone()).await;
	let mut entity = book.entity.clone();
	entity.archived_at = Some(utc(2026, 1, 1));
	entity.save(&book.db).await.unwrap();
	let calls = provider.calls();
	assert_code(
		book.wallets.sync(book.caller(), wallet.id, false).await,
		"ValidationException",
	);
	assert_eq!(provider.calls(), calls);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_commit_is_unsafe_then_rolls_back_the_whole_sync() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			Some(vec![holding("native", 9, "1000000000", Some("1"))]),
			vec![],
		)))
		.await;
	book.clear_events();
	book.script(Scripted::fixed(snapshot(
		Some(vec![holding(
			"native",
			9,
			"1000000000",
			Some("1000000000000000000"),
		)]),
		vec![],
	)));
	assert_code(
		book.wallets.sync(book.caller(), wallet.id, false).await,
		"ValidationException",
	);
	let holdings = book
		.wallets
		.list_holdings(book.caller(), wallet.id)
		.await
		.unwrap();
	assert_eq!(holdings[0].value_minor, Some(100));
	assert_eq!(
		book.account(wallet.account_id).await.unwrap().balance_minor,
		100
	);
	assert!(book.events().is_empty());
	book.expect_balances_consistent().await;
}

// Given WalletEndpoint sync throttle

#[tokio::test]
async fn when_syncing_twice_within_5_minutes_then_makes_one_provider_call() {
	let mut book = Book::new().await;
	book.wallets.throttle = chrono::Duration::minutes(5);
	let provider = Scripted::fixed(snapshot(None, vec![]));
	let wallet = book.connect_with(provider.clone()).await;
	book.set_now(utc(2026, 1, 1) + chrono::Duration::minutes(6));
	book.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	let read_calls = provider.calls();
	book.set_now(utc(2026, 1, 1) + chrono::Duration::minutes(7));
	let throttled = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(provider.calls(), read_calls);
	assert_eq!(
		throttled.warnings,
		["Sync throttled; returned the last result."]
	);
	book.expect_balances_consistent().await;
}

// Given WalletEndpoint transactions

#[tokio::test]
async fn when_syncing_twice_then_upserts_by_signature_without_duplicates() {
	let provider = Scripted::new(|request| async move {
		Ok(match request.until_signature.as_deref() {
			None => snapshot(
				None,
				vec![
					incoming("sig-b", Some(utc(2026, 2, 2))),
					incoming("sig-a", Some(utc(2026, 2, 1))),
				],
			),
			Some("sig-b") => snapshot(None, vec![incoming("sig-c", Some(utc(2026, 2, 3)))]),
			Some(_) => snapshot(None, vec![]),
		})
	});
	let mut book = Book::new().await;
	let wallet = book.connect_with(provider.clone()).await;
	assert_eq!(
		book.wallet(wallet.id)
			.await
			.unwrap()
			.last_signature
			.as_deref(),
		Some("sig-b")
	);
	let second = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(second.inserted_transactions, 1);
	assert_eq!(provider.untils(), [None, Some("sig-b".to_owned())]);
	let rows = book
		.wallets
		.list_transactions(book.caller(), wallet.id, None, None)
		.await
		.unwrap();
	assert_eq!(
		rows.iter()
			.map(|r| r.signature.as_str())
			.collect::<Vec<_>>(),
		["sig-c", "sig-b", "sig-a"]
	);
	let third = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(third.inserted_transactions, 0);
	assert_eq!(third.updated_transactions, 0);
	let stored = WalletTransaction::query()
		.filter(|t| t.wallet_id.eq(wallet.id))
		.all(&book.db)
		.await
		.unwrap();
	assert_eq!(stored.len(), 3);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_a_later_page_fails_then_keeps_the_cursor_and_facts() {
	let provider = Scripted::new(|request| async move {
		if request.until_signature.is_none() {
			let mut first = snapshot(None, vec![incoming("sig-a", None)]);
			first.newest_signature = Some("sig-a".into());
			return Ok(first);
		}
		Err(ProviderError::new("page two failed"))
	});
	let mut book = Book::new().await;
	let wallet = book.connect_with(provider).await;
	assert_code(
		book.wallets.sync(book.caller(), wallet.id, false).await,
		"WalletProviderException",
	);
	assert_eq!(
		book.wallet(wallet.id)
			.await
			.unwrap()
			.last_signature
			.as_deref(),
		Some("sig-a")
	);
	let rows = book
		.wallets
		.list_transactions(book.caller(), wallet.id, None, None)
		.await
		.unwrap();
	assert_eq!(rows.len(), 1);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_re_syncing_then_preserves_user_metadata() {
	let signature = "sig-metadata";
	let mut first = incoming(signature, None);
	first.description = "first".into();
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, vec![first])))
		.await;
	let transaction = book
		.wallets
		.list_transactions(book.caller(), wallet.id, None, None)
		.await
		.unwrap()
		.remove(0);
	let updated = book
		.wallets
		.update_transaction_metadata(
			book.caller(),
			transaction.id,
			Some("  Income ".into()),
			Some(vec![" a ".into(), "a".into(), "b".into()]),
			Some(" note ".into()),
		)
		.await
		.unwrap();
	assert_eq!(updated.category.as_deref(), Some("Income"));
	assert_eq!(updated.tags.as_ref().unwrap().0, ["a", "b"]);
	assert_eq!(updated.memo.as_deref(), Some("note"));
	let mut second = incoming(signature, None);
	second.description = "second".into();
	book.script(Scripted::fixed(snapshot(None, vec![second])));
	book.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	let reread = book
		.wallets
		.list_transactions(book.caller(), wallet.id, None, None)
		.await
		.unwrap()
		.remove(0);
	assert_eq!(reread.description, "second");
	assert_eq!(reread.category.as_deref(), Some("Income"));
	assert_eq!(reread.tags.as_ref().unwrap().0, ["a", "b"]);
	assert_eq!(reread.memo.as_deref(), Some("note"));
	let cleared = book
		.wallets
		.update_transaction_metadata(
			book.caller(),
			transaction.id,
			Some(String::new()),
			Some(vec![]),
			Some(String::new()),
		)
		.await
		.unwrap();
	assert_eq!(cleared.category, None);
	assert!(cleared.tags.unwrap().0.is_empty());
	assert_eq!(cleared.memo, None);
	assert_code(
		book.wallets
			.update_transaction_metadata(
				book.caller(),
				transaction.id,
				None,
				Some(vec!["x".repeat(51)]),
				None,
			)
			.await,
		"ValidationException",
	);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_listing_then_bounds_limits_and_pages_deterministically() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			None,
			vec![
				incoming("sig-null", None),
				incoming("sig-4", Some(utc(2026, 2, 4))),
				incoming("sig-3", Some(utc(2026, 2, 3))),
				incoming("sig-2", Some(utc(2026, 2, 2))),
				incoming("sig-1", Some(utc(2026, 2, 1))),
			],
		)))
		.await;
	let signatures =
		|rows: Vec<WalletTransaction>| rows.into_iter().map(|r| r.signature).collect::<Vec<_>>();
	let page = book
		.wallets
		.list_transactions(book.caller(), wallet.id, None, Some(2))
		.await
		.unwrap();
	assert_eq!(signatures(page), ["sig-4", "sig-3"]);
	let next = book
		.wallets
		.list_transactions(book.caller(), wallet.id, Some(utc(2026, 2, 3)), Some(2))
		.await
		.unwrap();
	assert_eq!(signatures(next), ["sig-2", "sig-1"]);
	let all = book
		.wallets
		.list_transactions(book.caller(), wallet.id, None, None)
		.await
		.unwrap();
	assert_eq!(all.last().unwrap().signature, "sig-null");
	for limit in [0, 201] {
		assert_code(
			book.wallets
				.list_transactions(book.caller(), wallet.id, None, Some(limit))
				.await,
			"ValidationException",
		);
	}
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_tax_years_span_a_fiscal_year_then_groups_exactly() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(
			Some(vec![holding(MINT, 6, "0", Some("10"))]),
			vec![
				transaction(
					"buy",
					Some(utc(2025, 5, 1)),
					"2000000",
					WALLET_B,
					WALLET_A,
					"Transfer",
				),
				transaction(
					"sell-2025",
					Some(utc(2025, 6, 1)),
					"1000000",
					WALLET_A,
					WALLET_B,
					"Transfer",
				),
				transaction(
					"sell-2026",
					Some(utc(2026, 6, 1)),
					"1000000",
					WALLET_A,
					WALLET_B,
					"Transfer",
				),
				incoming("unknown", None),
			],
		)))
		.await;
	let summaries = book
		.wallets
		.list_tax_year_summaries(book.caller(), wallet.id)
		.await
		.unwrap();
	assert_eq!(
		summaries.iter().map(|s| s.tax_year).collect::<Vec<_>>(),
		[2026, 2025]
	);
	assert_eq!(
		summaries
			.iter()
			.map(|s| s.pnl_currency_code.as_str())
			.collect::<Vec<_>>(),
		["USD", "USD"]
	);
	for summary in summaries {
		assert_eq!(summary.transaction_count, 1);
		assert_eq!(summary.proceeds_minor, 1000);
		assert_eq!(summary.cost_basis_minor, 1000);
		assert_eq!(summary.realized_pnl_minor, 0);
	}
	book.expect_balances_consistent().await;
}

// Given WalletEndpoint disconnect

#[tokio::test]
async fn when_delete_account_is_false_then_keeps_the_account_and_history() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, vec![])))
		.await;
	let valuation = book.today_valuation(wallet.account_id).await.unwrap();
	book.wallets
		.disconnect(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert!(book.wallet(wallet.id).await.is_none());
	assert_eq!(
		book.account(wallet.account_id).await.unwrap().balance_minor,
		15000
	);
	assert_eq!(
		book.today_valuation(wallet.account_id)
			.await
			.unwrap()
			.value_minor,
		valuation.value_minor
	);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_delete_account_is_true_then_removes_the_wallet_and_account() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, vec![])))
		.await;
	book.wallets
		.disconnect(book.caller(), wallet.id, true)
		.await
		.unwrap();
	assert!(book.wallet(wallet.id).await.is_none());
	assert!(book.account(wallet.account_id).await.is_none());
	assert!(book.today_valuation(wallet.account_id).await.is_none());
	book.expect_balances_consistent().await;
}

// Given wallet events

#[tokio::test]
async fn when_a_sync_commits_then_publishes_only_after_the_commit() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, vec![])))
		.await;
	book.clear_events();
	book.script(Scripted::fixed(snapshot(
		Some(vec![holding("native", 9, "1000000000", Some("200"))]),
		vec![],
	)));
	book.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	let events = book.events();
	assert_eq!(
		events.iter().map(|e| e.0).collect::<Vec<_>>(),
		["accounts", "transactions"]
	);
	assert!(events.iter().all(|e| e.1 == Some(wallet.account_id)));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_connect_creates_the_account_then_publishes_an_account_event() {
	let mut book = Book::new().await;
	book.connect_with(Scripted::fixed(snapshot(None, vec![])))
		.await;
	let events = book.events();
	assert_eq!(events[0].0, "accounts");
	assert!(events[0].1.is_some());
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_system_refresh_syncs_then_it_needs_no_signed_in_person() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, vec![])))
		.await;
	let result = book
		.wallets
		.sync(Caller::System, wallet.id, true)
		.await
		.unwrap();
	assert_eq!(result.holding_count, 1);
	book.expect_balances_consistent().await;
}

// PG-RACE: Verify two PostgreSQL connects to an absent wallet return the same account and wallet.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn parallel_file_sqlite_connects_share_one_account_without_exercising_postgres_row_locks() {
	let (_dir, book, second) = Book::file_pair().await;
	let gate = Arc::new(tokio::sync::Barrier::new(2));
	let caller = book.caller();
	let entity = book.entity.id;
	let launch = |wallets: crate::wallets::Wallets| {
		let gate = gate.clone();
		tokio::spawn(async move {
			gate.wait().await;
			wallets
				.connect(
					caller,
					entity,
					Network::SolanaMainnet,
					WALLET_A,
					None,
					None,
					None,
				)
				.await
				.unwrap()
		})
	};
	let a = launch(book.wallets.clone());
	let b = launch(second);
	assert_eq!(a.await.unwrap().id, b.await.unwrap().id);
	assert_eq!(Wallet::query().all(&book.db).await.unwrap().len(), 1);
	assert_eq!(Account::query().all(&book.db).await.unwrap().len(), 1);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn viewer_may_read_network_states_holdings_and_transactions_but_cannot_sync() {
	let mut book = Book::new().await;
	let wallet = book
		.connect_with(Scripted::fixed(snapshot(None, vec![incoming("sig", None)])))
		.await;
	let viewer = book.other().await;
	openbudget_db::NewEntityMember {
		entity_id: book.entity.id,
		user_id: viewer.user,
		role: "viewer".into(),
		invited_by_id: Some(book.user),
	}
	.insert(&book.db)
	.await
	.unwrap();
	let caller = viewer.caller();
	book.wallets
		.list_network_states(caller, wallet.id)
		.await
		.unwrap();
	book.wallets.list_holdings(caller, wallet.id).await.unwrap();
	assert_eq!(
		book.wallets
			.list_transactions(caller, wallet.id, None, None)
			.await
			.unwrap()
			.len(),
		1
	);
	assert_code(
		book.wallets.sync(caller, wallet.id, true).await,
		"ForbiddenException",
	);
	book.expect_balances_consistent().await;
}
