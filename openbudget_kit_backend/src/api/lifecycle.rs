//! Leaving OpenBudget: deleting one's account and taking one's data along.
//!
//! - `settings/deleteAccount` removes the signed-in person and everything
//!   they own in one database transaction (see [`deletion`]). It asks for a
//!   recent sign-in, refuses while a subscription still renews or a checkout
//!   may still complete, and once the deletion has committed it disconnects
//!   every linked bank and emails the person's confirmed address.
//! - `settings/createExportLink` answers a short-lived signed link to
//!   `GET /account/export/{token}`, which streams every budget the person owns
//!   as one versioned JSON document (see [`export`]). Nothing is stored.
//!
//! Only counts and outcomes are logged; never names, amounts, addresses or
//! tokens.

pub(crate) mod budget;
pub(crate) mod deletion;
pub(crate) mod export;
#[cfg(test)]
mod tests;

use axum::http::HeaderMap;
use axum::response::Response;

pub use self::deletion::AccountErasure;
pub use self::export::download;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;

/// `settings/deleteAccount`: deletes the caller's account and all of their
/// data, then answers `null`.
///
/// # Errors
///
/// `AuthenticationRequiredException` without a session;
/// `ReauthenticationRequiredException` when the session's sign-in is more
/// than ten minutes old (or its second factor, on an account with one);
/// `ForbiddenException` for a session an operator opened;
/// `ValidationException` with [`deletion::RENEWING_SUBSCRIPTION`] while a
/// subscription renews; `PaymentInProgressException` while a checkout may
/// still complete; a general error when the database fails, in which case
/// nothing was deleted.
pub async fn handle_delete_account(
	state: &BackendState,
	headers: &HeaderMap,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	// Resolved afresh, never from the session cache: the check needs when
	// the session last signed in.
	let raw = BackendState::bearer_token(headers).ok_or_else(ApiError::auth_required)?;
	let me = state
		.auth
		.resolve(&leptoskit_auth::SessionToken::new(raw))
		.await
		.map_err(|_| ApiError::auth_required())?
		.ok_or_else(ApiError::auth_required)?;
	deletion::delete_account(state, &me, headers).await?;
	Ok(encode_response(fmt, &()))
}

/// `settings/createExportLink`: a link, valid for ten minutes, that
/// downloads the caller's whole account as JSON.
///
/// # Errors
///
/// `AuthenticationRequiredException` without a session.
pub async fn handle_create_export_link(
	state: &BackendState,
	headers: &HeaderMap,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user = state.authenticate(headers).await?;
	let link = export::create_link(state, user, chrono::Utc::now());
	Ok(encode_response(fmt, &link))
}
