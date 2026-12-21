//! Leaving OpenBudget: deleting one's account and taking one's data along.
//!
//! - `settings/deleteAccount` removes the signed-in person and everything
//!   they own in one database transaction (see [`deletion`]). It refuses
//!   while a subscription still renews, and it disconnects every linked bank
//!   at the provider once the deletion has committed.
//! - `settings/createExportLink` answers a short-lived signed link to
//!   `GET /account/export/{token}`, which streams every budget the person owns
//!   as one versioned JSON document (see [`export`]). Nothing is stored.
//!
//! Only counts and outcomes are logged; never names, amounts, addresses or
//! tokens.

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
/// `ValidationException` with [`deletion::RENEWING_SUBSCRIPTION`] while a
/// subscription renews; a general error when the database fails, in which
/// case nothing was deleted.
pub async fn handle_delete_account(
	state: &BackendState,
	headers: &HeaderMap,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user = state.authenticate(headers).await?;
	deletion::delete_account(state, user, headers).await?;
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
