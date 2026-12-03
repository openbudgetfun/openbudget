//! Server-side adapter for the web shell. Serverpod remains the product API.

use leptoskit::server::axum;

/// Routes owned by the web shell; product endpoints belong to Serverpod.
pub fn router<S>() -> axum::Router<S>
where
	S: Clone + Send + Sync + 'static,
{
	axum::Router::new()
}
