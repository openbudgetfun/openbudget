//! Sign in with Apple server-to-server notifications.
//!
//! Apple posts a signed notice when someone stops using Sign in with Apple
//! for OpenBudget (`consent-revoked`) or deletes their Apple account
//! (`account-delete`). Every session of the OpenBudget account linked to
//! that Apple ID is then ended, and a deleted Apple account is unlinked,
//! so it can never sign in again. The notice is accepted only when Apple's
//! current key signed it, for this app, from Apple's issuer.
//!
//! The answer depends only on whether the notice is genuine, never on
//! whether an account is linked to the Apple ID it names.

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

use async_trait::async_trait;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::Response;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use leptoskit_auth::RequestInfo;
use ring::signature::RSA_PKCS1_2048_8192_SHA256;
use ring::signature::RsaPublicKeyComponents;
use serde_json::Value;

use openbudget_db::AppleNotice;
use openbudget_db::NewAppleNotice;

use super::state::BackendState;

/// The issuer of Apple's notices.
pub const APPLE_ISSUER: &str = "https://appleid.apple.com";
/// Where Apple publishes the keys it signs with.
pub const APPLE_KEYS_URL: &str = "https://appleid.apple.com/auth/keys";
/// The Services ID web sign-in uses; the notice must name it or the app.
pub const SERVICES_ID_SETTING: &str = "APPLE_SERVICES_ID";
/// The largest notice read.
pub const MAX_BODY_BYTES: usize = 16 * 1024;
const KEYS_KEPT_FOR: Duration = Duration::from_secs(60 * 60);
const ALLOWED_CLOCK_SKEW_SECONDS: i64 = 5 * 60;
/// How old a notice may be: older ones are refused, and applied ones are
/// remembered this long, so each is applied at most once.
pub const MAX_NOTICE_AGE_SECONDS: i64 = 24 * 60 * 60;

/// Apple's published signing keys (a JWKS document). Tests replace it.
#[async_trait]
pub trait AppleKeys: Send + Sync + 'static {
	/// The key set, fetched again when `refresh` is set.
	async fn keys(&self, refresh: bool) -> Option<Value>;
}

/// Fetches Apple's keys over HTTPS and keeps them for an hour. An unknown
/// key id fetches them again, at most once a minute.
#[derive(Default)]
pub struct FetchAppleKeys {
	kept: Mutex<Option<(Instant, Value)>>,
}

#[async_trait]
impl AppleKeys for FetchAppleKeys {
	async fn keys(&self, refresh: bool) -> Option<Value> {
		let fresh_for = if refresh {
			Duration::from_secs(60)
		} else {
			KEYS_KEPT_FOR
		};
		if let Some((at, keys)) = self.kept.lock().ok()?.as_ref()
			&& at.elapsed() < fresh_for
		{
			return Some(keys.clone());
		}
		let client = reqwest::Client::builder()
			.redirect(reqwest::redirect::Policy::none())
			.timeout(Duration::from_secs(5))
			.build()
			.ok()?;
		let response = client.get(APPLE_KEYS_URL).send().await.ok()?;
		if !response.status().is_success() {
			return None;
		}
		let bytes = response.bytes().await.ok()?;
		if bytes.len() > 64 * 1024 {
			return None;
		}
		let keys: Value = serde_json::from_slice(&bytes).ok()?;
		*self.kept.lock().ok()? = Some((Instant::now(), keys.clone()));
		Some(keys)
	}
}

/// What a genuine notice says.
#[derive(Debug, PartialEq, Eq)]
pub struct Notice {
	pub kind: String,
	pub subject: String,
	/// When Apple issued it, in seconds since the epoch.
	pub issued: i64,
}

/// The notice `payload` carries, when Apple signed it for one of
/// `audiences` no more than [`MAX_NOTICE_AGE_SECONDS`] before `now`;
/// otherwise `None`.
pub async fn verify(
	keys: &dyn AppleKeys,
	payload: &str,
	audiences: &[String],
	now: i64,
) -> Option<Notice> {
	let payload = payload.trim();
	let (signed, _) = payload.rsplit_once('.')?;
	let mut parts = payload.split('.');
	let (Some(header), Some(claims), Some(signature), None) =
		(parts.next(), parts.next(), parts.next(), parts.next())
	else {
		return None;
	};
	let header: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(header).ok()?).ok()?;
	if header.get("alg").and_then(Value::as_str) != Some("RS256") {
		return None;
	}
	let kid = header.get("kid").and_then(Value::as_str)?;
	let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
	let mut key = find_key(&keys.keys(false).await?, kid);
	if key.is_none() {
		key = find_key(&keys.keys(true).await?, kid);
	}
	let (n, e) = key?;
	RsaPublicKeyComponents { n: &n, e: &e }
		.verify(&RSA_PKCS1_2048_8192_SHA256, signed.as_bytes(), &signature)
		.ok()?;

	let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).ok()?).ok()?;
	if claims.get("iss").and_then(Value::as_str) != Some(APPLE_ISSUER) {
		return None;
	}
	let audience_ok = match claims.get("aud") {
		Some(Value::String(aud)) => audiences.iter().any(|a| a == aud),
		Some(Value::Array(list)) => list
			.iter()
			.filter_map(Value::as_str)
			.any(|aud| audiences.iter().any(|a| a == aud)),
		_ => false,
	};
	if !audience_ok {
		return None;
	}
	let issued = claims.get("iat").and_then(Value::as_i64)?;
	if issued > now + ALLOWED_CLOCK_SKEW_SECONDS || issued < now - MAX_NOTICE_AGE_SECONDS {
		return None;
	}
	let events = match claims.get("events")? {
		Value::String(text) => serde_json::from_str::<Value>(text).ok()?,
		other => other.clone(),
	};
	Some(Notice {
		kind: events.get("type").and_then(Value::as_str)?.to_owned(),
		subject: events.get("sub").and_then(Value::as_str)?.to_owned(),
		issued,
	})
}

fn find_key(keys: &Value, kid: &str) -> Option<(Vec<u8>, Vec<u8>)> {
	let key = keys
		.get("keys")?
		.as_array()?
		.iter()
		.find(|key| {
			key.get("kid").and_then(Value::as_str) == Some(kid)
				&& key.get("kty").and_then(Value::as_str) == Some("RSA")
		})?;
	let n = URL_SAFE_NO_PAD
		.decode(key.get("n").and_then(Value::as_str)?)
		.ok()?;
	let e = URL_SAFE_NO_PAD
		.decode(key.get("e").and_then(Value::as_str)?)
		.ok()?;
	Some((n, e))
}

/// The `payload` field of a form or JSON body.
fn payload_of(body: &[u8]) -> Option<String> {
	let text = std::str::from_utf8(body).ok()?.trim();
	if text.starts_with('{') {
		return serde_json::from_str::<Value>(text)
			.ok()?
			.get("payload")?
			.as_str()
			.map(str::to_owned);
	}
	url::form_urlencoded::parse(text.as_bytes())
		.find(|(key, _)| key == "payload")
		.map(|(_, value)| value.into_owned())
}

/// Applies a genuine notice: a withdrawn consent or a deleted Apple account
/// ends every session of the linked OpenBudget account, and a deleted Apple
/// account is also unlinked. Sessions end before the link goes, so a notice
/// that fails part-way and is sent again still finds the account.
async fn apply(state: &BackendState, notice: &Notice) -> Result<(), ()> {
	let deleted = match notice.kind.as_str() {
		"consent-revoked" => false,
		"account-delete" => true,
		_ => return Ok(()),
	};
	let system = state.db.system("openbudget-auth");
	let subject = notice.subject.clone();
	let linked = leptoskit_auth::Identity::query()
		.filter(|identity| identity.provider.eq("apple".to_owned()) & identity.subject.eq(subject))
		.all(&system)
		.await
		.map_err(|_| ())?;
	for identity in linked {
		state
			.auth
			.sign_out_everywhere(identity.account_id, &RequestInfo::default())
			.await
			.map_err(|_| ())?;
		state.invalidate_user_sessions(identity.account_id);
		if deleted {
			Box::pin(crate::api::agent_oauth::end_outside_access(
				state,
				identity.account_id,
				&RequestInfo::default(),
			))
			.await
				.map_err(|_| ())?;
			let id = identity.id;
			leptoskit_auth::Identity::query()
				.filter(|row| row.id.eq(id))
				.delete(&system)
				.await
				.map_err(|_| ())?;
		}
	}
	Ok(())
}

/// `POST /hooks/apple-notification`. Not found unless Apple sign-in is
/// configured; 400 for anything Apple did not sign for this app; 200 for
/// every genuine notice.
pub async fn handle(State(state): State<BackendState>, body: Bytes) -> Response {
	let Some(services_id) = state.secret(SERVICES_ID_SETTING) else {
		return StatusCode::NOT_FOUND.into_response();
	};
	if body.len() > MAX_BODY_BYTES {
		return StatusCode::PAYLOAD_TOO_LARGE.into_response();
	}
	let audiences = vec![services_id, state.provider_package.to_owned()];
	let Some(payload) = payload_of(&body) else {
		return StatusCode::BAD_REQUEST.into_response();
	};
	let keys: Arc<dyn AppleKeys> = state.apple_keys.clone();
	let now = crate::api::guide::clock::now(&state);
	let Some(notice) = verify(keys.as_ref(), &payload, &audiences, now.timestamp()).await else {
		return StatusCode::BAD_REQUEST.into_response();
	};
	let payload_hash = BackendState::sha256_hex(payload.trim().as_bytes());
	match first_delivery(&state, &payload_hash, &notice, now).await {
		Ok(true) => {}
		Ok(false) => return StatusCode::OK.into_response(),
		Err(()) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
	}
	match apply(&state, &notice).await {
		Ok(()) => StatusCode::OK.into_response(),
		Err(()) => {
			// Not applied: let Apple's retry apply it.
			let _ = AppleNotice::query()
				.filter(|n| n.payload_hash.eq(payload_hash))
				.delete(&state.db)
				.await;
			StatusCode::SERVICE_UNAVAILABLE.into_response()
		}
	}
}

/// Records the notice as handled, removing records past their window, and
/// says whether this is its first delivery.
async fn first_delivery(
	state: &BackendState,
	payload_hash: &str,
	notice: &Notice,
	now: chrono::DateTime<chrono::Utc>,
) -> Result<bool, ()> {
	AppleNotice::query()
		.filter(|n| n.expires_at.lte(now))
		.delete(&state.db)
		.await
		.map_err(|_| ())?;
	let expires_at = chrono::DateTime::from_timestamp(notice.issued + MAX_NOTICE_AGE_SECONDS, 0).ok_or(())?;
	let seen = AppleNotice::query()
		.filter(|n| n.payload_hash.eq(payload_hash.to_owned()))
		.count(&state.db)
		.await
		.map_err(|_| ())?;
	if seen > 0 {
		return Ok(false);
	}
	// A concurrent delivery that recorded it first fails this insert.
	Ok(NewAppleNotice {
		payload_hash: payload_hash.to_owned(),
		expires_at,
	}
	.insert(&state.db)
	.await
	.is_ok())
}

#[cfg(test)]
mod tests;
