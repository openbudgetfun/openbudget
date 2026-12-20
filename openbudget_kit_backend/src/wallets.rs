//! Read-only blockchain wallets.
//!
//! Not built yet: the `wallet/*` RPCs still live in `api::planning`, where
//! preview, connect and sync fail closed, and no background work starts.

use crate::BackendState;

/// Starts this module's background work. See [`crate::background::spawn`].
pub fn spawn_background(_state: &BackendState) {}
