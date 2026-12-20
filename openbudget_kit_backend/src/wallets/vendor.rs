//! Counts the outbound vendor requests of one wallet operation, so the logs
//! show how close Bitcoin traffic is to the Esplora scale threshold. A port
//! of `wallet_vendor_request_counter.dart`.
//!
//! The counter is task-scoped: [`track`] runs an operation with a fresh
//! counter, and every client records through [`record`]. Concurrent
//! operations each count only their own requests, and a client outside any
//! operation records nothing.

use std::future::Future;
use std::sync::Arc;
use std::sync::Mutex;

use super::LogSink;

type Counts = Arc<Mutex<Vec<(String, u32)>>>;

tokio::task_local! {
	static COUNTER: Counts;
}

/// Whether the current task runs inside [`track`].
pub fn is_tracking() -> bool {
	COUNTER.try_with(|_| ()).is_ok()
}

/// Records one request to `vendor`, when an operation is being tracked.
pub fn record(vendor: &str) {
	let _ = COUNTER.try_with(|counts| {
		let mut counts = counts.lock().expect("vendor counter lock");
		match counts.iter_mut().find(|(name, _)| name == vendor) {
			Some((_, count)) => *count += 1,
			None => counts.push((vendor.to_owned(), 1)),
		}
	});
}

/// Runs `body` with a new counter, then logs one
/// `wallet.vendor.requests vendor=<v> count=<n>` line per vendor, whether
/// the body succeeds or fails. The line carries no URL, address or key.
pub async fn track<T>(log: &LogSink, body: impl Future<Output = T>) -> T {
	let counts: Counts = Arc::default();
	let result = COUNTER.scope(counts.clone(), body).await;
	for (vendor, count) in counts.lock().expect("vendor counter lock").iter() {
		log(&format!(
			"wallet.vendor.requests vendor={vendor} count={count}"
		));
	}
	result
}
