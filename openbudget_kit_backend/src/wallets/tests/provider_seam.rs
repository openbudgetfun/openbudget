//! Port of `wallet_provider_seam_test.dart`: the sync fetches the chain
//! before its transaction opens, so a slow reader never holds a row lock.
//!
//! The earlier server probed `pg_locks` from a second connection. The test
//! database is one SQLite connection, so the probe here opens its own
//! transaction from inside the reader: it can only finish when no other
//! transaction holds the database.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;

use openbudget_db::Db;
use openbudget_db::DbError;
use openbudget_db::Id;
use openbudget_db::Wallet;

use super::support::*;
use crate::wallets::network::Network;
use crate::wallets::provider::ProviderError;

async fn seed(book: &Book) -> Id<Wallet> {
	book.seed_wallet(Network::SolanaMainnet, WALLET_A, None)
		.await
		.id
}

/// A reader that records whether a transaction was open when it ran.
fn probe(db: Db, wallet: Id<Wallet>, saw_open: Arc<AtomicBool>) -> Arc<Scripted> {
	Scripted::new(move |_| {
		let db = db.clone();
		let saw_open = saw_open.clone();
		async move {
			let probe = db.transaction(async |tx| {
				Wallet::query().filter(|w| w.id.eq(wallet)).one(tx).await?;
				Ok::<_, DbError>(())
			});
			match tokio::time::timeout(Duration::from_secs(2), probe).await {
				Ok(Ok(())) => {}
				_ => saw_open.store(true, Ordering::SeqCst),
			}
			Ok(snapshot(None, Vec::new()))
		}
	})
}

#[tokio::test]
async fn when_the_provider_is_called_then_no_database_transaction_is_open() {
	let mut book = Book::new().await;
	let wallet = seed(&book).await;
	let saw_open = Arc::new(AtomicBool::new(false));
	let provider = probe(book.db.clone(), wallet, saw_open.clone());
	book.script(provider.clone());
	book.wallets
		.sync(book.caller(), wallet, false)
		.await
		.unwrap();
	assert_eq!(provider.calls(), 1);
	assert!(
		!saw_open.load(Ordering::SeqCst),
		"every provider call happens before the sync transaction opens, so \
		 the wallet row is not locked while the provider runs"
	);
}

#[tokio::test]
async fn when_the_sync_runs_then_the_provider_receives_the_wallet_read_request() {
	let mut book = Book::new().await;
	let wallet = seed(&book).await;
	let provider = Scripted::fixed(snapshot(None, Vec::new()));
	book.script(provider.clone());
	book.wallets
		.sync(book.caller(), wallet, false)
		.await
		.unwrap();
	let requests = provider.requests.lock().unwrap().clone();
	assert_eq!(requests.len(), 1);
	let request = &requests[0];
	assert_eq!(request.home_network, Network::SolanaMainnet);
	assert_eq!(request.networks, vec![Network::SolanaMainnet]);
	assert_eq!(request.address, WALLET_A);
	assert_eq!(request.descriptor, None);
	assert_eq!(request.until_signature, None);
	assert!(request.history_cursors.is_empty());
}

#[tokio::test]
async fn when_the_provider_fails_then_the_stored_error_stays_the_provider_message_alone() {
	let mut book = Book::new().await;
	let wallet = seed(&book).await;
	let message = "Solana could not be reached (HTTP 503).";
	book.script(Scripted::new(move |_| {
		async move { Err(ProviderError::new(message)) }
	}));
	assert_code(
		book.wallets.sync(book.caller(), wallet, false).await,
		"WalletProviderException",
	);
	let stored = book.wallet(wallet).await.unwrap();
	assert_eq!(stored.sync_status, "failed");
	let error = stored.last_sync_error.unwrap();
	assert_eq!(error, message);
	assert!(!error.to_lowercase().contains("http://"));
	assert!(!error.to_lowercase().contains("https://"));
	assert!(!error.contains(WALLET_A));
}
