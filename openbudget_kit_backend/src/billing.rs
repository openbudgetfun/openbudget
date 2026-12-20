//! Paid plans and entitlements across the billing rails.
//!
//! Not built yet: every `billing/*` RPC answers not found, no extra routes are
//! mounted and no background work starts.

use axum::Router;
use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;

use crate::BackendState;
use crate::api::codec::ApiError;

/// Dispatches `POST /billing/{method}`.
///
/// # Errors
///
/// Always, until the module is built.
pub async fn dispatch(
	_state: &BackendState,
	method: &str,
	_headers: &HeaderMap,
	_body: &Bytes,
) -> Result<Response, ApiError> {
	Err(ApiError::not_found(format!("Unknown endpoint: /billing/{method}")))
}

/// Routes outside the RPC surface, such as provider webhooks.
pub fn router<S: Clone + Send + Sync + 'static>(_state: BackendState) -> Router<S> {
	Router::new()
}

/// Starts this module's background work. See [`crate::background::spawn`].
pub fn spawn_background(_state: &BackendState) {}
