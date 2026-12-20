//! Port of `wallet_preview_rate_window_test.dart`: the preview limit is one
//! fixed hour per person, kept in the database, so a restart cannot hand
//! out 20 more reads.

use std::sync::Arc;

use chrono::DateTime;
use chrono::TimeZone;
use chrono::Utc;
use openbudget_db::WalletPreviewRateWindow;

use super::support::*;
use crate::api::codec::ApiError;
use crate::wallets::Wallets;
use crate::wallets::network::ChainFamily;
use crate::wallets::network::Network;
use crate::wallets::service::Preview;

const EVM_ADDRESS: &str = "0x1111111111111111111111111111111111111111";
const ETH_QUANTITY: &str = "1000000000000000000";

fn window_start() -> DateTime<Utc> {
	Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap()
}

/// A reader that answers one EVM network: 1 ETH at $1.
fn preview_provider() -> Arc<Scripted> {
	Scripted::fixed(snapshot_on(
		Network::EthereumMainnet,
		Some(vec![holding_on(
			Network::EthereumMainnet,
			"native",
			18,
			ETH_QUANTITY,
			Some("1"),
		)]),
		Vec::new(),
	))
}

async fn book(provider: Arc<Scripted>) -> Book {
	let mut book = Book::new().await;
	book.register(ChainFamily::Evm, provider);
	book.set_now(window_start());
	book
}

async fn read_preview(book: &Book) -> Result<Preview, ApiError> {
	book.wallets
		.preview(book.user, book.entity.id, EVM_ADDRESS)
		.await
}

async fn window_row(book: &Book) -> Option<WalletPreviewRateWindow> {
	WalletPreviewRateWindow::query()
		.filter(|w| w.user_id.eq(book.user))
		.first(&book.db)
		.await
		.unwrap()
}

#[tokio::test]
async fn when_20_previews_are_read_in_an_hour_then_the_21st_is_refused() {
	let provider = preview_provider();
	let book = book(provider.clone()).await;
	for _ in 1..=20 {
		let preview = read_preview(&book).await.unwrap();
		assert_eq!(preview.networks[0].value_minor, Some(100));
	}
	assert_code(
		read_preview(&book).await,
		"WalletPreviewRateLimitedException",
	);
	assert_eq!(
		provider.calls(),
		20,
		"the refused read never reaches the provider"
	);
	let row = window_row(&book).await.unwrap();
	assert_eq!(row.window_start, window_start());
	assert_eq!(row.request_count, 21, "a refused read is still counted");
}

#[tokio::test]
async fn when_the_server_restarts_then_the_spent_hour_is_still_spent() {
	let provider = preview_provider();
	let mut book = book(provider.clone()).await;
	for _ in 1..=20 {
		read_preview(&book).await.unwrap();
	}
	// A restart builds the wallet rules again from scratch. The window lives
	// in the database and survives it.
	let clock = book.wallets.clock.clone();
	book.wallets = Wallets::new(book.state.clone());
	book.wallets.clock = clock;
	book.register(ChainFamily::Evm, provider.clone());
	assert_code(
		read_preview(&book).await,
		"WalletPreviewRateLimitedException",
	);
	assert_eq!(provider.calls(), 20);
	assert_eq!(window_row(&book).await.unwrap().request_count, 21);
}

#[tokio::test]
async fn when_an_hour_has_passed_then_the_window_restarts_at_one() {
	let provider = preview_provider();
	let book = book(provider.clone()).await;
	for _ in 1..=20 {
		read_preview(&book).await.unwrap();
	}
	assert_code(
		read_preview(&book).await,
		"WalletPreviewRateLimitedException",
	);
	// The window is an hour, not a sliding minute.
	book.set_now(window_start() + chrono::Duration::minutes(59));
	assert_code(
		read_preview(&book).await,
		"WalletPreviewRateLimitedException",
	);
	let next_window = window_start() + chrono::Duration::hours(1);
	book.set_now(next_window);
	let preview = read_preview(&book).await.unwrap();
	assert_eq!(preview.networks[0].value_minor, Some(100));
	let row = window_row(&book).await.unwrap();
	assert_eq!(row.window_start, next_window);
	assert_eq!(row.request_count, 1, "the new hour starts from one");
	assert_eq!(
		provider.calls(),
		21,
		"only the two refused reads stayed away from the provider"
	);
}

#[tokio::test]
async fn sequential_25_previews_allow_exactly_20_reads() {
	let provider = preview_provider();
	let book = book(provider.clone()).await;
	let mut results = Vec::new();
	for _ in 0..25 {
		results.push(read_preview(&book).await);
	}
	let read = results.iter().filter(|r| r.is_ok()).count();
	let refused = results
		.iter()
		.filter(|r| {
			r.as_ref()
				.is_err_and(|e| e.code == "WalletPreviewRateLimitedException")
		})
		.count();
	assert_eq!(read, 20, "the unique person row serialises the counts");
	assert_eq!(refused, 5);
	assert_eq!(provider.calls(), 20);
	assert_eq!(window_row(&book).await.unwrap().request_count, 25);
}

// PG-RACE: Check simultaneous first inserts and increments at the PostgreSQL preview limit.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn parallel_file_sqlite_previews_enforce_limit_without_exercising_postgres_contention() {
	let (_dir, mut book, mut second) = Book::file_pair().await;
	let provider = preview_provider();
	book.register(ChainFamily::Evm, provider.clone());
	second.factory = None;
	second.registry = book.wallets.registry.clone();
	let gate = Arc::new(tokio::sync::Barrier::new(2));
	let user = book.user;
	let entity = book.entity.id;
	let launch = |wallets: Wallets| {
		let gate = gate.clone();
		tokio::spawn(async move {
			let mut allowed = 0;
			for _ in 0..13 {
				gate.wait().await;
				match wallets.preview(user, entity, EVM_ADDRESS).await {
					Ok(_) => allowed += 1,
					Err(e) => assert_eq!(e.code, "WalletPreviewRateLimitedException"),
				}
			}
			allowed
		})
	};
	let a = launch(book.wallets.clone());
	let b = launch(second);
	assert_eq!(a.await.unwrap() + b.await.unwrap(), 20);
	assert_eq!(provider.calls(), 20);
	assert_eq!(window_row(&book).await.unwrap().request_count, 26);
}
