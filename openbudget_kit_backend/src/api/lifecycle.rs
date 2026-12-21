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
//!
//! Self-serve deletion is on only where [`SELF_SERVE_ACCOUNT_DELETION`] is
//! `true`. Elsewhere `settings/deleteAccount` refuses before reading
//! anything, and the app offers `auth/requestAccountDeletion`, which asks
//! support instead. The export is never behind the setting.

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

/// The server setting that turns on self-serve account deletion. Only the
/// value `true` (any case) turns it on; unset or anything else leaves it off.
pub const SELF_SERVE_ACCOUNT_DELETION: &str = "OPENBUDGET_SELF_SERVE_ACCOUNT_DELETION";

/// The scope a sign-in carries when this server lets people delete their own
/// account, so the app knows which way to offer without another request.
/// Matches `openbudget_api::SELF_SERVE_DELETION_SCOPE`.
pub const SELF_SERVE_DELETION_SCOPE: &str = "account.deleteSelf";

/// Whether this server lets people delete their own account.
pub(crate) fn self_serve_deletion(state: &BackendState) -> bool {
	state
		.secret(SELF_SERVE_ACCOUNT_DELETION)
		.is_some_and(|value| value.eq_ignore_ascii_case("true"))
}

/// The scopes every sign-in and refresh on this server carries.
pub(crate) fn session_scopes(state: &BackendState) -> Vec<String> {
	if self_serve_deletion(state) {
		vec![SELF_SERVE_DELETION_SCOPE.to_owned()]
	} else {
		Vec::new()
	}
}

/// `SelfServeDeletionUnavailableException`: this server does not let people
/// delete their own account; a deletion request to support is the way.
pub(crate) fn self_serve_unavailable() -> ApiError {
	ApiError {
		status: axum::http::StatusCode::FORBIDDEN,
		code: "SelfServeDeletionUnavailableException",
		message: "Deleting an account in the app is not available on this server. \
		          Send a deletion request instead."
			.to_owned(),
		reason: None,
		details: None,
	}
}

/// `settings/deleteAccount`: deletes the caller's account and all of their
/// data, then answers `null`.
///
/// # Errors
///
/// `AuthenticationRequiredException` without a session;
/// `SelfServeDeletionUnavailableException`, before anything is read, unless
/// [`SELF_SERVE_ACCOUNT_DELETION`] is on;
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
	if !self_serve_deletion(state) {
		return Err(self_serve_unavailable());
	}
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
