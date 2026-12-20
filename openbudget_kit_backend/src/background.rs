//! Work the server does on its own clock rather than for a request: exchange
//! rate refreshes, wallet refreshes, subscription collection and bank feed
//! upkeep.
//!
//! Only the application server calls [`spawn`]. Embedded backends and tests
//! never start timers, so they stay deterministic.

use crate::BackendState;

/// Starts every module's background work on the current Tokio runtime. A
/// module whose provider settings are missing starts nothing.
pub fn spawn(state: &BackendState) {
	crate::api::budget::reports::spawn_background(state);
	crate::billing::spawn_background(state);
	crate::plaid::spawn_background(state);
	crate::wallets::spawn_background(state);
}
