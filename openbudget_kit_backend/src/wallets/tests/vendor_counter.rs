//! Port of `vendor_request_counter_test.dart` and
//! `wallet_bitcoin_sync_counter_test.dart`: each wallet operation logs one
//! request count per vendor, with no URL, and concurrent operations count
//! only their own requests.

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use tokio::sync::Barrier;

use super::support::*;
use crate::wallets::LogSink;
use crate::wallets::bitcoin::BitcoinProvider;
use crate::wallets::bitcoin::EsploraClient;
use crate::wallets::http::FakeHttp;
use crate::wallets::http::HttpResponse;
use crate::wallets::network::Network;
use crate::wallets::provider::Snapshot;
use crate::wallets::provider::WalletProvider;
use crate::wallets::vendor;

const BITCOIN_ADDRESS: &str = "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa";

fn sink() -> (LogSink, Arc<Mutex<Vec<String>>>) {
	let lines: Arc<Mutex<Vec<String>>> = Arc::default();
	let recorded = lines.clone();
	let sink: LogSink = Arc::new(move |line| recorded.lock().unwrap().push(line.to_owned()));
	(sink, lines)
}

fn sorted(mut lines: Vec<String>) -> Vec<String> {
	lines.sort();
	lines
}

fn request_lines(lines: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
	lines
		.lock()
		.unwrap()
		.iter()
		.filter(|line| line.starts_with("wallet.vendor.requests"))
		.cloned()
		.collect()
}

#[tokio::test]
async fn logs_one_line_per_vendor_with_no_url() {
	let (log, lines) = sink();
	vendor::track(&log, async {
		vendor::record("esplora");
		vendor::record("esplora");
		vendor::record("coingecko");
	})
	.await;
	assert_eq!(
		sorted(request_lines(&lines)),
		vec![
			"wallet.vendor.requests vendor=coingecko count=1",
			"wallet.vendor.requests vendor=esplora count=2",
		]
	);
}

#[tokio::test]
async fn records_nothing_outside_an_operation() {
	assert!(!vendor::is_tracking());
	vendor::record("esplora");
	assert!(!vendor::is_tracking());
}

#[tokio::test]
async fn logs_the_counts_when_the_operation_throws() {
	let (log, lines) = sink();
	let result: Result<(), &str> = vendor::track(&log, async {
		vendor::record("xrpl");
		Err("boom")
	})
	.await;
	assert_eq!(result, Err("boom"));
	assert_eq!(
		request_lines(&lines),
		vec!["wallet.vendor.requests vendor=xrpl count=1"]
	);
}

#[tokio::test]
async fn concurrent_operations_each_count_only_their_own_requests() {
	let (log, lines) = sink();
	let both_started = Arc::new(Barrier::new(2));
	let operation = |name: &'static str, requests: usize| {
		let both_started = both_started.clone();
		let log = log.clone();
		async move {
			vendor::track(&log, async move {
				both_started.wait().await;
				for _ in 0..requests {
					vendor::record(name);
					tokio::task::yield_now().await;
				}
			})
			.await;
		}
	};
	tokio::join!(operation("esplora", 3), operation("xrpl", 1));
	assert_eq!(
		sorted(request_lines(&lines)),
		vec![
			"wallet.vendor.requests vendor=esplora count=3",
			"wallet.vendor.requests vendor=xrpl count=1",
		]
	);
}

#[tokio::test]
async fn a_bitcoin_sync_logs_its_one_esplora_request() {
	let book = Book::new().await;
	let mut book = book;
	let wallet = book
		.seed_wallet(Network::BitcoinMainnet, BITCOIN_ADDRESS, None)
		.await;
	let http = Arc::new(FakeHttp::new(|_| {
		Ok(HttpResponse::ok(
			r#"{"chain_stats":{"funded_txo_sum":100,"spent_txo_sum":40},"mempool_stats":{"funded_txo_sum":0,"spent_txo_sum":0}}"#,
		))
	}));
	let mut client = EsploraClient::new(
		vec!["https://mempool.space/api".into()],
		http,
		book.wallets.clock.clone(),
		Arc::new(|_| Box::pin(async {})),
	);
	client.min_request_interval = Duration::ZERO;
	let provider: Arc<dyn WalletProvider> = Arc::new(BitcoinProvider::new(Arc::new(client)));
	book.wallets.factory = Some(Arc::new(move |_, _| Ok(provider.clone())));
	book.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(
		book.request_lines(),
		vec!["wallet.vendor.requests vendor=esplora count=1"]
	);
}

#[tokio::test]
async fn concurrent_syncs_each_count_only_their_own_requests() {
	let mut book = Book::new().await;
	let bitcoin = book
		.seed_wallet(Network::BitcoinMainnet, BITCOIN_ADDRESS, None)
		.await;
	let solana = book
		.seed_wallet(Network::SolanaMainnet, WALLET_A, None)
		.await;
	// Both readers wait here until both syncs are in flight, so the two
	// counters are live at the same time.
	let both_started = Arc::new(Barrier::new(2));
	book.wallets.factory = Some(Arc::new(move |_, network| {
		let both_started = both_started.clone();
		let (name, requests) = if network == Network::BitcoinMainnet {
			("esplora", 3)
		} else {
			("helius", 1)
		};
		Ok(Scripted::new(move |_| {
			let both_started = both_started.clone();
			async move {
				both_started.wait().await;
				for _ in 0..requests {
					vendor::record(name);
					tokio::task::yield_now().await;
				}
				Ok(Snapshot {
					read_networks: vec![network],
					..Snapshot::default()
				})
			}
		}) as Arc<dyn WalletProvider>)
	}));
	let (first, second) = tokio::join!(
		book.wallets.sync(book.caller(), bitcoin.id, false),
		book.wallets.sync(book.caller(), solana.id, false),
	);
	first.unwrap();
	second.unwrap();
	assert_eq!(
		sorted(book.request_lines()),
		vec![
			"wallet.vendor.requests vendor=esplora count=3",
			"wallet.vendor.requests vendor=helius count=1",
		]
	);
}
