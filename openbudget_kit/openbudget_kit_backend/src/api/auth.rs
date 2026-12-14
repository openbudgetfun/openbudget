//! Native LeptosKit authentication API backed 100% by `leptoskit_auth`
//! (Argon2id password hashing, 256-bit opaque session tokens, rotating refresh
//! tokens, and emailed verification/reset codes).

use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Aal;
use leptoskit_auth::AuthError;
use leptoskit_auth::RequestInfo;
use leptoskit_auth::SessionToken;
use leptoskit_auth::SignInStep;
use leptoskit_auth::SignedIn;
use leptoskit_auth::Transport;
use openbudget_db::Id;
use serde::Deserialize;
use serde::Serialize;
use uuid::Uuid;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::api::state::PendingCode;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthSuccessWire {
	pub auth_strategy: String,
	pub token: String,
	pub token_expires_at: Option<String>,
	pub refresh_token: Option<String>,
	pub auth_user_id: String,
	pub scope_names: Vec<String>,
}

pub fn request_info_from_headers(headers: &HeaderMap) -> RequestInfo {
	let user_agent = headers
		.get(axum::http::header::USER_AGENT)
		.and_then(|v| v.to_str().ok())
		.map(str::to_owned);
	RequestInfo {
		ip: None,
		user_agent,
		transport: Transport::Bearer,
		device_key: Some(SessionToken::new("openbudget-client")),
		..RequestInfo::default()
	}
}

fn sign_in_to_wire(sign_in: leptoskit_auth::SignIn) -> AuthSuccessWire {
	AuthSuccessWire {
		auth_strategy: "leptoskit".to_owned(),
		token: sign_in.token.expose().to_owned(),
		token_expires_at: sign_in
			.session
			.access_expires_at
			.map(|t| t.to_rfc3339())
			.or_else(|| Some(sign_in.session.expires_at.to_rfc3339())),
		refresh_token: sign_in.refresh.map(|r| r.expose().to_owned()),
		auth_user_id: sign_in.session.account_id.to_string(),
		scope_names: Vec::new(),
	}
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginArgs {
	email: String,
	password: String,
}

pub async fn handle_login(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let args: LoginArgs = decode_body(&headers, &body)?;
	let info = request_info_from_headers(&headers);
	let step = state
		.auth
		.sign_in_with_password(&args.email, &args.password, &info)
		.await
		.map_err(|err| match err {
			AuthError::InvalidPassword | AuthError::InvalidEmail => {
				ApiError::validation("Invalid email or password.")
			}
			AuthError::RateLimited { .. } => {
				ApiError::forbidden("Too many sign-in attempts. Try again shortly.")
			}
			other => ApiError::validation(other.to_string()),
		})?;

	let SignInStep::SignedIn(sign_in) = step else {
		return Err(ApiError::auth_required());
	};
	Ok(encode_response(fmt, &sign_in_to_wire(*sign_in)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartEmailArgs {
	email: String,
}

fn generate_six_digit_code() -> String {
	let bytes = Uuid::new_v4();
	let num = u32::from_le_bytes([
		bytes.as_bytes()[0],
		bytes.as_bytes()[1],
		bytes.as_bytes()[2],
		bytes.as_bytes()[3],
	]) % 1_000_000;
	format!("{num:06}")
}

pub async fn handle_start_registration(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let args: StartEmailArgs = decode_body(&headers, &body)?;
	let email = args.email.trim().to_lowercase();
	if !email.contains('@') || email.len() < 5 {
		return Err(ApiError::validation("Enter a valid email address."));
	}
	let request_id = Uuid::new_v4();
	let code = generate_six_digit_code();
	{
		let mut guard = state.pending_codes.write().expect("pending codes lock");
		guard.insert(
			request_id,
			PendingCode {
				kind: "register",
				email: email.clone(),
				code: code.clone(),
				verified_token: None,
				expires_at: Utc::now() + Duration::minutes(15),
			},
		);
	}
	eprintln!("[openbudget-auth] registration verification code for {email}: {code}");
	Ok(encode_response(fmt, &request_id.to_string()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VerifyRegArgs {
	account_request_id: String,
	verification_code: String,
}

pub async fn handle_verify_registration_code(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let args: VerifyRegArgs = decode_body(&headers, &body)?;
	let req_id = Uuid::parse_str(args.account_request_id.trim())
		.map_err(|_| ApiError::validation("Invalid registration request."))?;
	let mut guard = state.pending_codes.write().expect("pending codes lock");
	let Some(entry) = guard.get_mut(&req_id) else {
		return Err(ApiError::validation("Verification code expired or invalid."));
	};
	if entry.kind != "register" || Utc::now() > entry.expires_at {
		guard.remove(&req_id);
		return Err(ApiError::validation("Verification code expired."));
	}
	if entry.code != args.verification_code.trim() {
		return Err(ApiError::validation("Incorrect verification code."));
	}
	let token = Uuid::new_v4().to_string();
	entry.verified_token = Some(token.clone());
	Ok(encode_response(fmt, &token))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FinishRegArgs {
	registration_token: String,
	password: String,
}

/// Registers an email+password account directly (also used in tests & onboarding).
pub async fn register_email_password(
	state: &BackendState,
	email: &str,
	password: &str,
	info: &RequestInfo,
) -> Result<AuthSuccessWire, ApiError> {
	let parsed_email = leptoskit_db::Email::parse(email)
		.map_err(|_| ApiError::validation("Invalid email address."))?;
	let account_id =
		leptoskit_auth::ensure_verified_email_account(&state.db.system("openbudget-auth"), &parsed_email)
			.await
			.map_err(|e| ApiError::validation(e.to_string()))?;
	let synthetic_session = SignedIn {
		account: account_id,
		session: Id::from_uuid(Uuid::nil()),
		aal: Aal::One,
		authenticated_at: leptoskit_db::now(),
		mfa_at: None,
	};
	state
		.auth
		.set_password(&synthetic_session, password, info)
		.await
		.map_err(|e| ApiError::validation(e.to_string()))?;
	let step = state
		.auth
		.sign_in_with_password(email, password, info)
		.await
		.map_err(|e| ApiError::validation(e.to_string()))?;
	let SignInStep::SignedIn(sign_in) = step else {
		return Err(ApiError::auth_required());
	};
	Ok(sign_in_to_wire(*sign_in))
}

pub async fn handle_finish_registration(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let args: FinishRegArgs = decode_body(&headers, &body)?;
	let email = {
		let mut guard = state.pending_codes.write().expect("pending codes lock");
		let found = guard.iter().find_map(|(&id, entry)| {
			if entry.kind == "register"
				&& entry.verified_token.as_deref() == Some(args.registration_token.trim())
				&& Utc::now() <= entry.expires_at
			{
				Some((id, entry.email.clone()))
			} else {
				None
			}
		});
		let Some((id, email)) = found else {
			return Err(ApiError::validation("Registration token expired or invalid."));
		};
		guard.remove(&id);
		email
	};
	let info = request_info_from_headers(&headers);
	let auth = register_email_password(&state, &email, &args.password, &info).await?;
	Ok(encode_response(fmt, &auth))
}

pub async fn handle_start_password_reset(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let args: StartEmailArgs = decode_body(&headers, &body)?;
	let email = args.email.trim().to_lowercase();
	let request_id = Uuid::new_v4();
	let code = generate_six_digit_code();
	{
		let mut guard = state.pending_codes.write().expect("pending codes lock");
		guard.insert(
			request_id,
			PendingCode {
				kind: "reset",
				email: email.clone(),
				code: code.clone(),
				verified_token: None,
				expires_at: Utc::now() + Duration::minutes(15),
			},
		);
	}
	eprintln!("[openbudget-auth] password reset code for {email}: {code}");
	Ok(encode_response(fmt, &request_id.to_string()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VerifyResetArgs {
	password_reset_request_id: String,
	verification_code: String,
}

pub async fn handle_verify_password_reset_code(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let args: VerifyResetArgs = decode_body(&headers, &body)?;
	let req_id = Uuid::parse_str(args.password_reset_request_id.trim())
		.map_err(|_| ApiError::password_reset("invalid", "Invalid reset request."))?;
	let mut guard = state.pending_codes.write().expect("pending codes lock");
	let Some(entry) = guard.get_mut(&req_id) else {
		return Err(ApiError::password_reset("expired", "Reset code expired."));
	};
	if entry.kind != "reset" || Utc::now() > entry.expires_at {
		guard.remove(&req_id);
		return Err(ApiError::password_reset("expired", "Reset code expired."));
	}
	if entry.code != args.verification_code.trim() {
		return Err(ApiError::password_reset("invalid", "Incorrect reset code."));
	}
	let token = Uuid::new_v4().to_string();
	entry.verified_token = Some(token.clone());
	Ok(encode_response(fmt, &token))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FinishResetArgs {
	finish_password_reset_token: String,
	new_password: String,
}

pub async fn handle_finish_password_reset(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let args: FinishResetArgs = decode_body(&headers, &body)?;
	let email = {
		let mut guard = state.pending_codes.write().expect("pending codes lock");
		let found = guard.iter().find_map(|(&id, entry)| {
			if entry.kind == "reset"
				&& entry.verified_token.as_deref() == Some(args.finish_password_reset_token.trim())
				&& Utc::now() <= entry.expires_at
			{
				Some((id, entry.email.clone()))
			} else {
				None
			}
		});
		let Some((id, email)) = found else {
			return Err(ApiError::password_reset("expired", "Reset token expired."));
		};
		guard.remove(&id);
		email
	};
	let info = request_info_from_headers(&headers);
	let parsed_email = leptoskit_db::Email::parse(&email)
		.map_err(|_| ApiError::password_reset("invalid", "Invalid email."))?;
	let account_id =
		leptoskit_auth::ensure_verified_email_account(&state.db.system("openbudget-auth"), &parsed_email)
			.await
			.map_err(|e| ApiError::password_reset("policyViolation", e.to_string()))?;
	let synthetic = SignedIn {
		account: account_id,
		session: Id::from_uuid(Uuid::nil()),
		aal: Aal::One,
		authenticated_at: leptoskit_db::now(),
		mfa_at: None,
	};
	state
		.auth
		.set_password(&synthetic, &args.new_password, &info)
		.await
		.map_err(|e| ApiError::password_reset("policyViolation", e.to_string()))?;
	let _ = state.auth.sign_out_everywhere(account_id, &info).await;
	state.invalidate_user_sessions(account_id);
	Ok(encode_response(fmt, &serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefreshArgs {
	refresh_token: String,
}

pub async fn handle_refresh(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let args: RefreshArgs = decode_body(&headers, &body)?;
	let info = request_info_from_headers(&headers);
	let token = SessionToken::new(args.refresh_token);
	let refreshed = state
		.auth
		.refresh(&token, &info)
		.await
		.map_err(|_| ApiError::refresh_token_expired())?;
	Ok(encode_response(fmt, &sign_in_to_wire(refreshed)))
}

pub async fn handle_sign_out(
	State(state): State<BackendState>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let info = request_info_from_headers(&headers);
	if let Some(raw) = BackendState::bearer_token(&headers) {
		state.invalidate_session_token(raw);
		let token = SessionToken::new(raw);
		let _ = state.auth.sign_out(&token, &info).await;
	}
	Ok(encode_response(fmt, &serde_json::json!({ "ok": true })))
}
