//! Household parity: entity lifecycle and export, members, accounts, envelopes,
//! budget templates, recurring items and user settings.
//!
//! Reached from [`super::dispatch`] for any `(endpoint, method)` it does not
//! answer itself. The caller is already authenticated as `user_id`; every
//! handler here still checks entity access before it reads or writes.

use axum::response::Response;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Id;
use serde_json::Value;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::state::BackendState;

/// Answers one RPC, or `None` when the method is not handled here.
pub(super) async fn dispatch(
	_state: &BackendState,
	_user_id: Id<AuthAccount>,
	_endpoint: &str,
	_method: &str,
	_fmt: WireFormat,
	_args: &Value,
) -> Result<Option<Response>, ApiError> {
	Ok(None)
}
