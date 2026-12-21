//! The signed-in person's own sign-in methods and devices: whether they have
//! an email, Google or Apple sign-in, their live sessions, ending one, and
//! signing out everywhere.
//!
//! Every answer is about the caller's own account, so none of them tells
//! anyone whether some other address is registered.

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use leptoskit_auth::SessionToken;
use leptoskit_auth::SignedIn;
use openbudget_db::Id;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::auth::request_info_from_headers;
use super::codec::ApiError;
use super::codec::WireFormat;
use super::codec::decode_body;
use super::codec::encode_response;
use super::state::BackendState;

/// The caller's session, read from the database rather than the cache, so
/// these account-wide actions always act on a live session.
pub(super) async fn signed_in(state: &BackendState, headers: &HeaderMap) -> Result<SignedIn, ApiError> {
	let raw = BackendState::bearer_token(headers).ok_or_else(ApiError::auth_required)?;
	state
		.auth
		.resolve(&SessionToken::new(raw))
		.await
		.map_err(|_| ApiError::auth_required())?
		.ok_or_else(ApiError::auth_required)
}

/// Whether the signed-in person can sign in with `provider`: `email` (a
/// password), `google` or `apple`.
pub(super) async fn has_account(
	state: &BackendState,
	provider: &str,
	headers: &HeaderMap,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let me = signed_in(state, headers).await?;
	let account = me.account;
	let has = if provider == "email" {
		leptoskit_auth::Password::query()
			.filter(|p| p.account_id.eq(account))
			.count(&state.db.system("openbudget-auth"))
			.await?
			> 0
	} else {
		state
			.auth
			.identities(account)
			.await
			.map_err(|_| ApiError::internal("Could not read sign-in methods."))?
			.iter()
			.any(|identity| identity.provider == provider)
	};
	Ok(encode_response(fmt, &json!(has)))
}

/// `auth/listSessions` (the `GET /auth/sessions` route belongs to
/// `leptoskit_auth`), `auth/revokeSession`, `auth/signOutOthers` and
/// `auth/signOutEverywhere`.
pub(super) async fn dispatch(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let info = request_info_from_headers(headers);
	let me = signed_in(state, headers).await?;
	let failed = |_| ApiError::internal("Could not update your sessions.");
	match method {
		"listSessions" => {
			let devices = state.auth.devices(&me).await.map_err(failed)?;
			let out: Vec<Value> = devices
				.iter()
				.map(|device| camel(serde_json::to_value(device).unwrap_or(Value::Null)))
				.collect();
			Ok(encode_response(fmt, &out))
		}
		"revokeSession" => {
			let args: Value = decode_body(headers, body)?;
			let raw = args
				.get("sessionId")
				.and_then(Value::as_str)
				.unwrap_or_default();
			let session = uuid::Uuid::parse_str(raw.trim())
				.map(Id::from_uuid)
				.map_err(|_| ApiError::validation("sessionId must be a UUID."))?;
			let ended = state.auth.revoke(&me, session, &info).await.map_err(failed)?;
			if !ended {
				return Err(ApiError::not_found("Session not found."));
			}
			state.invalidate_user_sessions(me.account);
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		"signOutOthers" => {
			let ended = state.auth.revoke_others(&me, &info).await.map_err(failed)?;
			state.invalidate_user_sessions(me.account);
			Ok(encode_response(fmt, &json!({"ended": ended})))
		}
		"signOutEverywhere" => {
			let ended = state
				.auth
				.sign_out_everywhere(me.account, &info)
				.await
				.map_err(failed)?;
			state.invalidate_user_sessions(me.account);
			Box::pin(crate::api::agent_oauth::end_outside_access(&state, me.account, &info)).await?;
			Ok(encode_response(fmt, &json!({"ended": ended})))
		}
		_ => Err(ApiError::not_found("Unknown session action.")),
	}
}

/// `value` with every object key in camelCase.
fn camel(value: Value) -> Value {
	match value {
		Value::Object(map) => Value::Object(
			map.into_iter()
				.map(|(key, value)| (to_camel(&key), camel(value)))
				.collect::<Map<_, _>>(),
		),
		Value::Array(items) => Value::Array(items.into_iter().map(camel).collect()),
		other => other,
	}
}

fn to_camel(key: &str) -> String {
	let mut out = String::with_capacity(key.len());
	let mut upper = false;
	for c in key.chars() {
		if c == '_' {
			upper = true;
		} else if upper {
			out.extend(c.to_uppercase());
			upper = false;
		} else {
			out.push(c);
		}
	}
	out
}
