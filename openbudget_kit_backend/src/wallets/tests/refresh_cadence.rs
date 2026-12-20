//! Port of `wallet_refresh_cadence_test.dart`: the hourly refresh reads a
//! free-plan wallet once a day and a paid-plan wallet every 6 hours,
//! revalues the rest from one price sweep, and honours its per-run cap.
//!
//! The paid plan comes from billing's active entitlement for the entity's
//! owner; [`Wallets::has_paid_plan`] is an override the older tests use.

use std::sync::Arc;

use chrono::DateTime;
use chrono::Utc;
use openbudget_db::AccountValuation;
use openbudget_db::Id;
use openbudget_db::NewAssetPrice;
use openbudget_db::Wallet;
use openbudget_db::WalletHolding;

use super::support::*;
use crate::wallets::Caller;
use crate::wallets::Wallets;
use crate::wallets::http::FakeHttp;
use crate::wallets::http::HttpResponse;
use crate::wallets::network::Network;
use crate::wallets::provider::Snapshot;
use crate::wallets::refresh;

fn base() -> DateTime<Utc> {
	utc(2026, 1, 1)
}

/// One SOL at $100, quoted now, on every read.
fn sol_reader(book: &Book) -> Arc<Scripted> {
	let now = book.now.clone();
	Scripted::new(move |request| {
		let as_of = *now.lock().unwrap();
		let mut holding = holding("SOL", 9, "1000000000", Some("100"));
		holding.prices[0].as_of = as_of;
		let snapshot = Snapshot {
			read_networks: request.networks.clone(),
			holdings: vec![holding],
			..Snapshot::default()
		};
		async move { Ok(snapshot) }
	})
}

/// A book on the default 5-minute throttle whose price sources quote
/// nothing, so a revaluation can only use what is stored.
async fn book() -> Book {
	let mut book = Book::new().await;
	book.wallets.throttle = chrono::Duration::minutes(5);
	book.wallets.http = Arc::new(FakeHttp::new(|_| Ok(HttpResponse::ok(r#"{"coins":{}}"#))));
	let reader = sol_reader(&book);
	book.script(reader);
	book
}

async fn seed_wallet(
	book: &Book,
	last_synced_at: Option<DateTime<Utc>>,
	address: &str,
) -> Id<Wallet> {
	book.seed_wallet(Network::SolanaMainnet, address, last_synced_at)
		.await
		.id
}

async fn run_hourly(book: &Book, wallets: &Wallets) -> (usize, usize) {
	let (mut reads, mut revaluations) = (0, 0);
	for hour in 0..25 {
		book.set_now(base() + chrono::Duration::hours(hour));
		let report = refresh::run(wallets).await;
		reads += report.reads;
		revaluations += report.revaluations;
	}
	(reads, revaluations)
}

#[tokio::test]
async fn free_wallet_is_read_once_in_24_hours_and_revalued_every_hour() {
	let mut book = book().await;
	seed_wallet(&book, None, WALLET_A).await;
	let provider = sol_reader(&book);
	book.script(provider.clone());
	let (reads, revaluations) = run_hourly(&book, &book.wallets).await;
	assert_eq!(provider.calls(), 2);
	assert_eq!(reads, 2);
	assert_eq!(revaluations, 23);
}

#[tokio::test]
async fn plus_wallet_is_read_every_6_hours() {
	let mut book = book().await;
	seed_wallet(&book, None, WALLET_A).await;
	book.wallets.has_paid_plan = Arc::new(|_| true);
	let provider = sol_reader(&book);
	book.script(provider.clone());
	let (reads, revaluations) = run_hourly(&book, &book.wallets).await;
	assert_eq!(provider.calls(), 5);
	assert_eq!(reads, 5);
	assert_eq!(revaluations, 20);
}

#[tokio::test]
async fn an_owner_with_an_active_plan_is_read_every_6_hours() {
	let mut book = book().await;
	seed_wallet(&book, None, WALLET_A).await;
	crate::billing::record(
		&book.db,
		&crate::billing::SubscriptionUpdate {
			user_id: book.user,
			source: crate::billing::EntitlementSource::Stripe,
			external_id: "sub_cadence".into(),
			status: crate::billing::EntitlementStatus::Active,
			current_period_start: base() - chrono::Duration::days(1),
			current_period_end: base() + chrono::Duration::days(30),
			plan_id: None,
		},
	)
	.await
	.unwrap();
	let provider = sol_reader(&book);
	book.script(provider.clone());
	let (reads, revaluations) = run_hourly(&book, &book.wallets).await;
	assert_eq!(provider.calls(), 5);
	assert_eq!(reads, 5);
	assert_eq!(revaluations, 20);
}

#[tokio::test]
async fn a_plan_that_has_ended_reads_at_the_free_cadence() {
	let mut book = book().await;
	seed_wallet(&book, None, WALLET_A).await;
	crate::billing::record(
		&book.db,
		&crate::billing::SubscriptionUpdate {
			user_id: book.user,
			source: crate::billing::EntitlementSource::Stripe,
			external_id: "sub_ended".into(),
			status: crate::billing::EntitlementStatus::Active,
			current_period_start: base() - chrono::Duration::days(40),
			current_period_end: base() - chrono::Duration::days(10),
			plan_id: None,
		},
	)
	.await
	.unwrap();
	let provider = sol_reader(&book);
	book.script(provider.clone());
	let (reads, _) = run_hourly(&book, &book.wallets).await;
	assert_eq!(reads, 2);
}

#[tokio::test]
async fn a_revaluation_makes_no_provider_call() {
	let mut book = book().await;
	let wallet = seed_wallet(&book, None, WALLET_A).await;
	let provider = sol_reader(&book);
	book.script(provider.clone());
	book.wallets
		.sync(book.caller(), wallet, true)
		.await
		.unwrap();
	let before = provider.calls();
	book.set_now(base() + chrono::Duration::hours(1));
	book.wallets
		.revalue(book.caller(), wallet, None)
		.await
		.unwrap();
	assert_eq!(provider.calls(), before);
}

#[tokio::test]
async fn sequential_job_and_manual_sync_leave_one_consistent_valuation() {
	let book = book().await;
	let wallet = seed_wallet(&book, None, WALLET_A).await;
	refresh::run(&book.wallets).await;
	book.wallets
		.sync(book.caller(), wallet, false)
		.await
		.unwrap();
	let account = book.wallet(wallet).await.unwrap().account_id;
	let valuations = AccountValuation::query()
		.filter(|v| v.account_id.eq(account))
		.all(&book.db)
		.await
		.unwrap();
	assert_eq!(valuations.len(), 1);
	assert_eq!(valuations[0].value_minor, 10000);
}

#[tokio::test]
async fn a_second_manual_sync_inside_5_minutes_makes_no_provider_call() {
	let mut book = book().await;
	let wallet = seed_wallet(&book, None, WALLET_A).await;
	let provider = sol_reader(&book);
	book.script(provider.clone());
	book.wallets
		.sync(book.caller(), wallet, false)
		.await
		.unwrap();
	let first_calls = provider.calls();
	book.set_now(base() + chrono::Duration::minutes(1));
	book.wallets
		.sync(book.caller(), wallet, false)
		.await
		.unwrap();
	assert_eq!(provider.calls(), first_calls);
	book.set_now(base() + chrono::Duration::seconds(5 * 60 + 1));
	book.wallets
		.sync(book.caller(), wallet, false)
		.await
		.unwrap();
	assert_eq!(provider.calls(), first_calls + 1);
}

#[tokio::test]
async fn a_revaluation_re_prices_holdings_from_the_swept_price() {
	let mut book = book().await;
	let wallet = seed_wallet(&book, None, WALLET_A).await;
	let provider = sol_reader(&book);
	book.script(provider.clone());
	// The first run reads the wallet: 1 SOL at $100 is 10,000 cents.
	refresh::run(&book.wallets).await;
	assert_eq!(provider.calls(), 1);
	// An hour later the price cache holds $150. The wallet is not due a
	// read, so the run revalues it from the swept price.
	let later = base() + chrono::Duration::hours(1);
	book.set_now(later);
	for row in openbudget_db::AssetPrice::query()
		.all(&book.db)
		.await
		.unwrap()
	{
		row.destroy(&book.db).await.unwrap();
	}
	NewAssetPrice {
		network: "solanaMainnet".into(),
		asset_id: "SOL".into(),
		symbol: None,
		currency_code: "USD".into(),
		unit_price: "150".into(),
		source: "jupiter".into(),
		fetched_at: later,
		expires_at: later + chrono::Duration::hours(1),
	}
	.insert(&book.db)
	.await
	.unwrap();
	let report = refresh::run(&book.wallets).await;
	assert_eq!(report.reads, 0);
	assert_eq!(report.revaluations, 1);
	assert_eq!(provider.calls(), 1);
	let holdings = WalletHolding::query()
		.filter(|h| h.wallet_id.eq(wallet))
		.all(&book.db)
		.await
		.unwrap();
	assert_eq!(holdings[0].value_minor, Some(15000));
	assert_eq!(holdings[0].unit_price.as_deref(), Some("150"));
}

#[tokio::test]
async fn the_per_run_cap_is_honoured_oldest_first() {
	let mut book = book().await;
	book.wallets.read_cap = 2;
	let new = seed_wallet(
		&book,
		Some(base() - chrono::Duration::hours(25)),
		&format!("{WALLET_A}1"),
	)
	.await;
	seed_wallet(
		&book,
		Some(base() - chrono::Duration::hours(36)),
		&format!("{WALLET_A}2"),
	)
	.await;
	let old = seed_wallet(
		&book,
		Some(base() - chrono::Duration::hours(48)),
		&format!("{WALLET_A}3"),
	)
	.await;
	let provider = sol_reader(&book);
	book.script(provider);
	book.set_now(base());
	let report = refresh::run(&book.wallets).await;
	assert_eq!(report.reads, 2);
	// The oldest two were read (lastSyncedAt moved to now); the newest was
	// revalued.
	assert_eq!(book.wallet(old).await.unwrap().last_synced_at, Some(base()));
	assert_eq!(
		book.wallet(new).await.unwrap().last_synced_at,
		Some(base() - chrono::Duration::hours(25))
	);
}

#[tokio::test]
async fn an_archived_entity_is_skipped_and_the_system_refresh_needs_no_person() {
	let book = book().await;
	let archived = book.add_entity("Archived", Some(base())).await;
	let wallet = seed_wallet(&book, None, WALLET_A).await;
	let mut row = book.wallet(wallet).await.unwrap();
	row.entity_id = archived.id;
	row.save(&book.db).await.unwrap();
	let report = refresh::run(&book.wallets).await;
	assert_eq!(report.skipped, 1);
	assert_eq!(report.reads + report.revaluations, 0);
	assert_code(
		book.wallets.sync(Caller::System, wallet, true).await,
		"ValidationException",
	);
}

#[tokio::test]
async fn a_panicking_reader_records_a_fixed_error_and_the_next_wallet_refreshes() {
	let mut book = book().await;
	let a = seed_wallet(&book, Some(base() - chrono::Duration::days(2)), WALLET_A).await;
	let b = seed_wallet(&book, None, WALLET_B).await;
	book.script(Scripted::new(|request| {
		async move {
			if request.address == WALLET_A {
				panic!("synthetic reader failure");
			}
			Ok(snapshot(None, vec![]))
		}
	}));
	let report = refresh::run(&book.wallets).await;
	assert_eq!((report.skipped, report.reads), (1, 1));
	assert_eq!(
		book.wallet(a).await.unwrap().last_sync_error.as_deref(),
		Some(crate::wallets::service::GENERIC_FAILURE)
	);
	assert_eq!(book.wallet(b).await.unwrap().sync_status, "synced");
}

#[tokio::test]
async fn a_failed_price_sweep_preserves_even_expired_holding_prices() {
	let mut book = book().await;
	let wallet = book.connect_with(sol_reader(&book)).await;
	book.set_now(base() + chrono::Duration::days(8));
	book.wallets.read_cap = 0;
	book.wallets.http = Arc::new(FakeHttp::new(|_| Ok(HttpResponse::status(503, ""))));
	let unavailable = refresh::run(&book.wallets).await;
	assert_eq!(unavailable.processed, 0);
	assert_eq!(
		book.account(wallet.account_id).await.unwrap().balance_minor,
		10000
	);
	book.db.run_script("DROP TABLE asset_price").await.unwrap();
	let report = refresh::run(&book.wallets).await;
	assert_eq!(report.processed, 0);
	assert_eq!(
		WalletHolding::query()
			.filter(|h| h.wallet_id.eq(wallet.id))
			.one(&book.db)
			.await
			.unwrap()
			.value_minor,
		Some(10000)
	);
}
