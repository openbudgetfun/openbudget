//! Native LeptosKit authentication API backed 100% by `leptoskit_auth`
//! (Argon2id password hashing, 256-bit opaque session tokens, rotating refresh
//! tokens, and emailed verification/reset codes).

use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use leptoskit_auth::Aal;
use leptoskit_auth::AuthError;
use leptoskit_auth::PasswordProblem;
use leptoskit_auth::RequestInfo;
use leptoskit_auth::SessionToken;
use leptoskit_auth::SignInStep;
use leptoskit_auth::SignedIn;
use leptoskit_auth::Transport;
use openbudget_db::Id;
use openbudget_mail::Message;
use openbudget_mail::letters;
use openbudget_mail::letters::CodeFor;
use serde::Deserialize;
use uuid::Uuid;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::mail::Mail;
use crate::mail::valid_recipient;

pub(crate) mod email_codes;
mod reset;
pub(super) mod verification;

use email_codes::Checked;
pub use openbudget_api::AuthSuccess as AuthSuccessWire;

pub(super) fn password_options() -> leptoskit_auth::PasswordOptions {
	leptoskit_auth::PasswordOptions {
		min_length: 8,
		breach_check: false,
		confirm_new_devices: false,
	}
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

/// `scope_names` carries [`super::lifecycle::SELF_SERVE_DELETION_SCOPE`]
/// when this server lets people delete their own account.
pub(super) fn sign_in_to_wire(state: &BackendState, sign_in: leptoskit_auth::SignIn) -> AuthSuccessWire {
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
		scope_names: super::lifecycle::session_scopes(state),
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
			other => other.into(),
		})?;

	Ok(match step {
		SignInStep::SignedIn(login) => encode_response(fmt, &sign_in_to_wire(&state, *login)),
		SignInStep::SecondFactor(step) => verification::pending(fmt, step),
	})
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartEmailArgs {
	email: String,
}

#[derive(Clone, Copy)]
enum AuthCodeKind {
	Registration,
	PasswordReset,
}

impl AuthCodeKind {
	fn pending_kind(self) -> &'static str {
		match self {
			Self::Registration => "register",
			Self::PasswordReset => "reset",
		}
	}

	/// The email that carries `code`.
	fn message(self, code: &str) -> Message {
		let purpose = match self {
			Self::Registration => CodeFor::SignUp,
			Self::PasswordReset => CodeFor::PasswordReset,
		};
		letters::one_time_code(purpose, code, email_codes::TTL_MINUTES)
	}
}

fn normalize_recipient(raw: &str) -> Result<String, ApiError> {
	let email = raw.trim().to_lowercase();
	if !valid_recipient(&email) {
		return Err(ApiError::validation("Enter a valid email address."));
	}
	Ok(email)
}

fn delivery_unavailable() -> ApiError {
	ApiError::internal("Email delivery is unavailable. Try again later.")
}

fn send_throttled(kind: AuthCodeKind) -> ApiError {
	let message = "Too many verification emails requested. Try again shortly.";
	match kind {
		AuthCodeKind::Registration => ApiError::validation(message),
		AuthCodeKind::PasswordReset => ApiError::password_reset("tooManyAttempts", message),
	}
}

fn too_many_attempts(kind: AuthCodeKind) -> ApiError {
	let message = "Too many attempts. Send a new code.";
	match kind {
		AuthCodeKind::Registration => ApiError::validation(message),
		AuthCodeKind::PasswordReset => ApiError::password_reset("tooManyAttempts", message),
	}
}

/// The answer once an address has no wrong guesses left for a while: the
/// same whether or not it has an account.
fn guesses_spent(kind: AuthCodeKind) -> ApiError {
	let message = "Too many incorrect codes for this address. Try again tomorrow.";
	match kind {
		AuthCodeKind::Registration => ApiError::validation(message),
		AuthCodeKind::PasswordReset => ApiError::password_reset("tooManyAttempts", message),
	}
}

async fn send_auth_code(
	state: &BackendState,
	email: &str,
	kind: AuthCodeKind,
	code: &str,
) -> Result<(), ApiError> {
	let Some(mailer) = state.auth_mailer.as_ref() else {
		return Err(delivery_unavailable());
	};
	let mail = Mail::new(email.to_owned(), kind.message(code));
	mailer.send(mail).await.map_err(|_| delivery_unavailable())
}

/// Whether `email` already belongs to an account.
///
/// An address whose registration stopped at a refused password has an
/// account with no way to sign in, and may register again.
async fn has_account(state: &BackendState, email: &str) -> Result<bool, ApiError> {
	let Ok(address) = leptoskit_db::Email::parse(email) else {
		return Ok(false);
	};
	let db = state.db.system("openbudget-auth");
	let Some(found) = leptoskit_auth::EmailAddress::query()
		.filter(|row| row.address.eq(address))
		.first(&db)
		.await?
	else {
		return Ok(false);
	};
	let account = found.account_id;
	let password = leptoskit_auth::Password::query()
		.filter(|row| row.account_id.eq(account))
		.count(&db)
		.await?;
	Ok(password > 0
		|| !state.auth.identities(account).await?.is_empty()
		|| state.auth.mfa_status(account).await?.enrolled())
}

/// The reason a refused password carries, so the app keeps its password
/// step open.
const POLICY_VIOLATION: &str = "policyViolation";

/// Whether `error` refused the password itself, so the proof of the address
/// still stands for another try.
fn password_refused(error: &ApiError) -> bool {
	error.reason == Some(POLICY_VIOLATION)
}

/// Why a new password was refused, as a sentence.
fn password_problem(problem: PasswordProblem) -> String {
	match problem {
		PasswordProblem::TooShort { min } => format!("Use at least {min} characters."),
		PasswordProblem::TooLong { max } => format!("Use at most {max} characters."),
		PasswordProblem::Common => "That password is too common. Choose another.".into(),
		PasswordProblem::Personal => {
			"That password is too close to your email address or this app's name. Choose another."
				.into()
		}
		PasswordProblem::Breached => {
			"That password has appeared in a data breach. Choose another.".into()
		}
		_ => "Choose another password.".into(),
	}
}

/// Tells the owner of an address that already has an account how to get
/// back in. It carries no code: registering never changes an existing
/// account's password.
async fn send_existing_account_notice(state: &BackendState, email: &str) -> Result<(), ApiError> {
	let Some(mailer) = state.auth_mailer.as_ref() else {
		return Err(delivery_unavailable());
	};
	let mail = Mail::new(email.to_owned(), letters::account_exists());
	mailer.send(mail).await.map_err(|_| delivery_unavailable())
}

pub async fn handle_start_registration(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let args: StartEmailArgs = decode_body(&headers, &body)?;
	let email = normalize_recipient(&args.email)?;
	if state.auth_mailer.is_none() {
		return Err(delivery_unavailable());
	}
	if !state.auth_send_throttle.try_acquire(&email) {
		return Err(send_throttled(AuthCodeKind::Registration));
	}
	if Box::pin(email_codes::guesses_spent(&state, AuthCodeKind::Registration.pending_kind(), &email)).await? {
		return Err(guesses_spent(AuthCodeKind::Registration));
	}
	let code = email_codes::six_digit_code();
	if has_account(&state, &email).await? {
		// The request looks the same to the caller, but the code is never
		// sent, so it can only run out of guesses.
		send_existing_account_notice(&state, &email).await?;
	} else {
		send_auth_code(&state, &email, AuthCodeKind::Registration, &code).await?;
	}
	let request_id =
		Box::pin(email_codes::store(&state, AuthCodeKind::Registration.pending_kind(), &email, &code)).await?;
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
	let checked = Box::pin(email_codes::check(
		&state,
		req_id,
		AuthCodeKind::Registration.pending_kind(),
		args.verification_code.trim(),
	))
	.await?;
	let token = match checked {
		Checked::Matched(token) => token,
		Checked::Expired => return Err(ApiError::validation("Verification code expired.")),
		Checked::Unknown | Checked::Used => {
			return Err(ApiError::validation("Verification code expired or invalid."));
		}
		Checked::Wrong => return Err(ApiError::validation("Incorrect verification code.")),
		Checked::Exhausted => return Err(too_many_attempts(AuthCodeKind::Registration)),
		Checked::Limited => return Err(guesses_spent(AuthCodeKind::Registration)),
	};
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
	// Registering creates an account; it never sets the password of one
	// that exists. That takes a signed-in change or a reset.
	if has_account(state, email).await? {
		return Err(ApiError::validation(
			"This email already has an account. Sign in, or reset your password.",
		));
	}
	let account_id =
		leptoskit_auth::ensure_verified_email_account(&state.db.system("openbudget-auth"), &parsed_email)
			.await?;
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
		.map_err(|error| match error {
			AuthError::WeakPassword(problem) => ApiError {
				reason: Some(POLICY_VIOLATION),
				..ApiError::validation(password_problem(problem))
			},
			other => other.into(),
		})?;
	let step = state
		.auth
		.sign_in_with_password(email, password, info)
		.await?;
	let SignInStep::SignedIn(sign_in) = step else {
		return Err(ApiError::auth_required());
	};
	Ok(sign_in_to_wire(state, *sign_in))
}

pub async fn handle_finish_registration(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let args: FinishRegArgs = decode_body(&headers, &body)?;
	let proof = Box::pin(email_codes::finish(
		&state,
		AuthCodeKind::Registration.pending_kind(),
		args.registration_token.trim(),
	))
	.await?
	.ok_or_else(|| ApiError::validation("Registration token expired or invalid."))?;
	let info = request_info_from_headers(&headers);
	let registered = register_email_password(&state, &proof.email, &args.password, &info).await;
	if registered.as_ref().is_err_and(password_refused) {
		Box::pin(proof.give_back(&state)).await?;
	}
	Ok(encode_response(fmt, &registered?))
}

pub async fn handle_start_password_reset(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let args: StartEmailArgs = decode_body(&headers, &body)?;
	let email = normalize_recipient(&args.email)?;
	if state.auth_mailer.is_none() {
		return Err(delivery_unavailable());
	}
	if !state.auth_send_throttle.try_acquire(&email) {
		return Err(send_throttled(AuthCodeKind::PasswordReset));
	}
	if Box::pin(email_codes::guesses_spent(&state, AuthCodeKind::PasswordReset.pending_kind(), &email)).await? {
		return Err(guesses_spent(AuthCodeKind::PasswordReset));
	}
	let code = email_codes::six_digit_code();
	send_auth_code(&state, &email, AuthCodeKind::PasswordReset, &code).await?;
	let request_id =
		Box::pin(email_codes::store(&state, AuthCodeKind::PasswordReset.pending_kind(), &email, &code)).await?;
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
	let checked = Box::pin(email_codes::check(
		&state,
		req_id,
		AuthCodeKind::PasswordReset.pending_kind(),
		args.verification_code.trim(),
	))
	.await?;
	let token = match checked {
		Checked::Matched(token) => token,
		Checked::Unknown | Checked::Expired | Checked::Used => {
			return Err(ApiError::password_reset("expired", "Reset code expired."));
		}
		Checked::Wrong => return Err(ApiError::password_reset("invalid", "Incorrect reset code.")),
		Checked::Exhausted => return Err(too_many_attempts(AuthCodeKind::PasswordReset)),
		Checked::Limited => return Err(guesses_spent(AuthCodeKind::PasswordReset)),
	};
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
	let proof = Box::pin(email_codes::finish(
		&state,
		AuthCodeKind::PasswordReset.pending_kind(),
		args.finish_password_reset_token.trim(),
	))
	.await?
	.ok_or_else(|| ApiError::password_reset("expired", "Reset token expired."))?;
	let info = request_info_from_headers(&headers);
	let parsed_email = leptoskit_db::Email::parse(&proof.email)
		.map_err(|_| ApiError::password_reset("invalid", "Invalid email."))?;
	let account_id =
		leptoskit_auth::ensure_verified_email_account(&state.db.system("openbudget-auth"), &parsed_email)
			.await?;
	if state.auth.mfa_status(account_id).await?.enrolled() {
		return Box::pin(reset::defer(&state, proof, &args.new_password, &info, fmt)).await;
	}
	let synthetic = SignedIn {
		account: account_id,
		session: Id::from_uuid(Uuid::nil()),
		aal: Aal::One,
		authenticated_at: leptoskit_db::now(),
		mfa_at: None,
	};
	match state
		.auth
		.set_password(&synthetic, &args.new_password, &info)
		.await
	{
		Ok(()) => {}
		Err(AuthError::WeakPassword(problem)) => {
			Box::pin(proof.give_back(&state)).await?;
			return Err(ApiError::password_reset(
				POLICY_VIOLATION,
				password_problem(problem),
			));
		}
		Err(other) => return Err(other.into()),
	}
	state.auth.sign_out_everywhere(account_id, &info).await?;
	state.invalidate_user_sessions(account_id);
	Box::pin(crate::api::agent_oauth::end_outside_access(&state, account_id, &info)).await?;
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
	let started = leptoskit_db::now();
	let refreshed = match state.auth.refresh(&token, &info).await {
		Ok(refreshed) => refreshed,
		Err(AuthError::SignedOut) => {
			state.invalidate_reused_refresh(&token, started).await?;
			return Err(ApiError::refresh_token_expired());
		}
		Err(other) => return Err(other.into()),
	};
	state.invalidate_user_sessions(refreshed.session.account_id);
	Ok(encode_response(fmt, &sign_in_to_wire(&state, refreshed)))
}

/// Initiates manual review only. Support looks up the primary contact for
/// this account and verifies ownership before handling any shared data.
pub(super) async fn request_account_deletion(
	state: &BackendState,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	#[derive(Deserialize)]
	#[serde(deny_unknown_fields)]
	struct Request {
		confirm: bool,
	}

	let account = state.authenticate(headers).await?;
	let request: Request = decode_body(headers, body)?;
	if !request.confirm {
		return Err(ApiError::validation(
			"Confirm the account deletion request.",
		));
	}
	let mailer = state
		.auth_mailer
		.as_ref()
		.ok_or_else(delivery_unavailable)?;
	if !state.deletion_throttle.try_acquire(&account.to_string()) {
		return Err(ApiError {
			status: axum::http::StatusCode::TOO_MANY_REQUESTS,
			..ApiError::validation("Wait a minute before sending another request.")
		});
	}
	let text = format!(
		"OpenBudget account {account} requested deletion of the account and associated data. Verify ownership through the registered address and review shared budgets before taking action."
	);
	mailer
		.send(Mail {
			to: "support@kickjump.co".into(),
			reply_to: None,
			subject: "OpenBudget account deletion request".into(),
			html: format!("<p>{text}</p>"),
			text,
		})
		.await
		.map_err(|_| delivery_unavailable())?;
	Ok(encode_response(
		WireFormat::negotiate(headers),
		&serde_json::json!({"submitted": true}),
	))
}

pub async fn handle_sign_out(
	State(state): State<BackendState>,
	headers: HeaderMap,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let info = request_info_from_headers(&headers);
	if let Some(raw) = BackendState::bearer_token(&headers) {
		let token = SessionToken::new(raw);
		state.auth.sign_out(&token, &info).await?;
		// Block cache fills that raced the revocation transaction.
		state.invalidate_session_token(raw);
	}
	Ok(encode_response(fmt, &serde_json::json!({ "ok": true })))
}

#[cfg(test)]
pub(super) mod tests {
	mod refresh;
	pub(in crate::api) mod verification;
	use std::sync::Arc;
	use std::sync::Mutex;

	use axum::body::Body;
	use axum::body::to_bytes;
	use axum::http::Request;
	use axum::http::StatusCode;
	use axum::http::header;
	use serde_json::Value;
	use serde_json::json;
	use tokio::sync::Semaphore;
	use tower::ServiceExt;

	use super::*;
	use crate::mail::Sender;
	use openbudget_db::AuthEmailCode;
	use crate::InvoiceMail;
	use crate::mail::Outbox;
	use crate::mail::SendError;
	use crate::mail::SendFuture;
	use openbudget_db::Connection as _;

	const TEST_SECRET: &str = "a-test-secret-of-some-length";

	async fn state_with_sender(sender: Arc<dyn Sender>) -> BackendState {
		let db = openbudget_db::open_in_memory().await.unwrap();
		let mail = InvoiceMail::new(TEST_SECRET, sender).unwrap();
		BackendState::new(
			db,
			"https://app.openbudget.test",
			b"test-signing-key-for-auth-mail",
			Some(mail),
		)
		.unwrap()
	}

	async fn state_without_mail() -> BackendState {
		let db = openbudget_db::open_in_memory().await.unwrap();
		BackendState::new(
			db,
			"https://app.openbudget.test",
			b"test-signing-key-for-auth-mail",
			None,
		)
		.unwrap()
	}

	async fn rpc(state: &BackendState, method: &str, body: Value) -> (StatusCode, Vec<u8>) {
		let app = crate::api::router::<()>(state.clone());
		let request = Request::post(format!("/emailIdp/{method}"))
			.header(header::CONTENT_TYPE, "application/json")
			.header(header::ACCEPT, "application/json")
			.body(Body::from(body.to_string()))
			.unwrap();
		let response = app.oneshot(request).await.unwrap();
		let status = response.status();
		let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		(status, body.to_vec())
	}

	async fn deletion_rpc(state: &BackendState, token: &str, args: Value) -> (StatusCode, Value) {
		let response = crate::api::router::<()>(state.clone())
			.oneshot(
				Request::post("/auth/requestAccountDeletion")
					.header(header::AUTHORIZATION, format!("Bearer {token}"))
					.header(header::CONTENT_TYPE, "application/json")
					.header(header::ACCEPT, "application/json")
					.body(Body::from(args.to_string()))
					.unwrap(),
			)
			.await
			.unwrap();
		let status = response.status();
		let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		(status, serde_json::from_slice(&bytes).unwrap())
	}

	async fn deletion_user(state: &BackendState) -> AuthSuccessWire {
		register_email_password(
			state,
			"owner@example.com",
			"CorrectHorseBatteryStaple1!",
			&request_info_from_headers(&HeaderMap::new()),
		)
		.await
		.unwrap()
	}

	#[tokio::test]
	async fn account_deletion_request_requires_confirmation_and_only_uses_session_identity() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;
		let user = deletion_user(&state).await;
		let confirm = json!({"confirm":true});
		assert_eq!(
			deletion_rpc(&state, "invalid", confirm.clone()).await.0,
			StatusCode::UNAUTHORIZED
		);
		for args in [
			json!({}),
			json!({"confirm":false}),
			json!({"confirm":true, "to":"other@example.com", "account":"foreign"}),
		] {
			assert_eq!(
				deletion_rpc(&state, &user.token, args).await.0,
				StatusCode::BAD_REQUEST
			);
		}
		assert!(outbox.messages().is_empty());
		assert_eq!(
			deletion_rpc(&state, &user.token, confirm.clone()).await,
			(StatusCode::OK, json!({"submitted":true}))
		);
		assert_eq!(
			deletion_rpc(&state, &user.token, confirm).await.0,
			StatusCode::TOO_MANY_REQUESTS
		);
		let messages = outbox.messages();
		assert_eq!(messages.len(), 1);
		let mail = &messages[0];
		assert_eq!(mail.to, "support@kickjump.co");
		assert_eq!(mail.reply_to, None);
		assert!(mail.text.contains(&user.auth_user_id));
		assert!(!mail.text.contains(&user.token));
		assert_eq!(
			state
				.resolve_user_token(&user.token)
				.await
				.unwrap()
				.to_string(),
			user.auth_user_id
		);
	}

	#[tokio::test]
	async fn account_deletion_request_never_claims_success_without_mail() {
		for state in [
			state_without_mail().await,
			state_with_sender(Arc::new(FailingSender::default())).await,
		] {
			let user = deletion_user(&state).await;
			let (status, error) = deletion_rpc(&state, &user.token, json!({"confirm":true})).await;
			assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
			assert!(!error.to_string().contains(&user.auth_user_id));
			assert!(error.get("submitted").is_none());
		}
	}

	async fn pending_count(state: &BackendState) -> usize {
		usize::try_from(AuthEmailCode::query().count(&state.db).await.unwrap()).unwrap()
	}

	async fn pending_row(state: &BackendState, request_id: &str) -> Option<AuthEmailCode> {
		let id: Id<AuthEmailCode> = Id::from_uuid(Uuid::parse_str(request_id).unwrap());
		AuthEmailCode::query()
			.filter(|row| row.id.eq(id))
			.first(&state.db)
			.await
			.unwrap()
	}

	async fn set_expired(state: &BackendState, request_id: &str) {
		let id: Id<AuthEmailCode> = Id::from_uuid(Uuid::parse_str(request_id).unwrap());
		AuthEmailCode::update()
			.filter(|row| row.id.eq(id))
			.set(|row| row.expires_at, chrono::Utc::now() - chrono::Duration::seconds(1))
			.run(&state.db)
			.await
			.unwrap();
	}

	fn stored_hash(state: &BackendState, request_id: &str, kind: &str, code: &str) -> String {
		email_codes::code_hash(
			&state.signing_key[..],
			Uuid::parse_str(request_id).unwrap(),
			kind,
			code,
		)
	}

	fn code_from_mail(mail: &Mail) -> String {
		let code = mail
			.text
			.split_once("code is ")
			.expect("code in message")
			.1
			.chars()
			.take(6)
			.collect::<String>();
		assert_eq!(code.len(), 6);
		assert!(code.bytes().all(|b| b.is_ascii_digit()));
		code
	}

	fn wrong_code(code: &str) -> &'static str {
		if code == "000000" { "000001" } else { "000000" }
	}

	async fn start_and_code(
		state: &BackendState,
		outbox: &Outbox,
		method: &str,
		email: &str,
	) -> (String, String) {
		let before = outbox.messages().len();
		let (status, body) = rpc(state, method, json!({"email": email})).await;
		assert_eq!(status, StatusCode::OK);
		let request_id: String = serde_json::from_slice(&body).unwrap();
		let sent = outbox.messages();
		assert_eq!(sent.len(), before + 1);
		let code = code_from_mail(&sent[before]);
		(request_id, code)
	}

	#[derive(Default)]
	struct FailingSender {
		attempted: Mutex<Vec<Mail>>,
	}

	impl FailingSender {
		fn attempted(&self) -> Vec<Mail> {
			self.attempted.lock().expect("attempted lock").clone()
		}
	}

	impl Sender for FailingSender {
		fn send(&self, mail: Mail) -> SendFuture<'_> {
			let detail = format!("provider rejected {} with {}", mail.to, mail.text);
			self.attempted.lock().expect("attempted lock").push(mail);
			Box::pin(async move { Err(SendError::new(detail)) })
		}
	}

	struct GateSender {
		sent: Mutex<Vec<Mail>>,
		started: Arc<Semaphore>,
		release: Arc<Semaphore>,
	}

	impl GateSender {
		fn new(release_permits: usize) -> Self {
			Self {
				sent: Mutex::new(Vec::new()),
				started: Arc::new(Semaphore::new(0)),
				release: Arc::new(Semaphore::new(release_permits)),
			}
		}

		fn count(&self) -> usize {
			self.sent.lock().expect("gate sent lock").len()
		}

		async fn wait_started(&self) {
			self.started
				.acquire()
				.await
				.expect("gate started semaphore")
				.forget();
		}

		fn release(&self, permits: usize) {
			self.release.add_permits(permits);
		}
	}

	impl Sender for GateSender {
		fn send(&self, mail: Mail) -> SendFuture<'_> {
			self.sent.lock().expect("gate sent lock").push(mail);
			self.started.add_permits(1);
			let release = Arc::clone(&self.release);
			Box::pin(async move {
				tokio::task::yield_now().await;
				release
					.acquire()
					.await
					.expect("gate release semaphore")
					.forget();
				Ok(())
			})
		}
	}

	#[tokio::test]
	async fn registration_sends_code_through_injected_outbox() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;

		let (status, body) = rpc(
			&state,
			"startRegistration",
			json!({"email": " New.User@Example.COM "}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let response_text = String::from_utf8(body).unwrap();
		let request_id: String = serde_json::from_str(&response_text).unwrap();
		let parsed_request_id = Uuid::parse_str(&request_id).unwrap();
		assert!(!response_text.contains("new.user@example.com"));

		let sent = outbox.messages();
		assert_eq!(sent.len(), 1);
		let mail = &sent[0];
		assert_eq!(mail.to, "new.user@example.com");
		assert_eq!(mail.reply_to, None);
		let code = code_from_mail(mail);
		assert!(!mail.subject.contains(code.as_str()));
		assert!(mail.text.contains(code.as_str()));
		assert!(mail.html.contains(code.as_str()));
		assert!(!response_text.contains(code.as_str()));

		{
			assert_eq!(pending_count(&state).await, 1);
			let pending = pending_row(&state, &request_id).await.expect("pending registration");
			assert_eq!(pending.id.uuid(), parsed_request_id);
			assert_eq!(pending.kind, "register");
			assert_eq!(pending.email_hash, email_codes::address_hash(&state.signing_key[..], "new.user@example.com"));
			assert!(!pending.email_sealed.contains("new.user"));
			assert_eq!(pending.code_hash, stored_hash(&state, &request_id, "register", &code));
			assert!(!pending.code_hash.contains(code.as_str()));
			let debug = format!("{pending:?}");
			assert!(!debug.contains("new.user@example.com"));
			assert!(!debug.contains(code.as_str()));
			assert!(!debug.contains(pending.code_hash.as_str()));
		}

		let (status, body) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({
				"accountRequestId": request_id,
				"verificationCode": code,
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let registration_token: String = serde_json::from_slice(&body).unwrap();

		let (status, body) = rpc(
			&state,
			"finishRegistration",
			json!({
				"registrationToken": registration_token,
				"password": "CorrectHorseBatteryStaple1!",
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let registered: AuthSuccessWire = serde_json::from_slice(&body).unwrap();
		assert_eq!(registered.auth_strategy, "leptoskit");
		assert!(!registered.token.is_empty());
		assert_eq!(pending_count(&state).await, 0);

		let (status, body) = rpc(
			&state,
			"login",
			json!({
				"email": "new.user@example.com",
				"password": "CorrectHorseBatteryStaple1!",
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let signed_in: AuthSuccessWire = serde_json::from_slice(&body).unwrap();
		assert_eq!(signed_in.auth_strategy, "leptoskit");
		assert_eq!(signed_in.auth_user_id, registered.auth_user_id);
	}

	#[tokio::test]
	async fn password_reset_keeps_the_same_account_for_first_and_replacement_passwords() {
		use openbudget_api::{Client, Environment, Error, PasswordResetReason, ServerException};

		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;
		let verified = leptoskit_auth::ensure_verified_email_account(
			&state.db.system("openbudget-auth"),
			&leptoskit_db::Email::parse("first@example.test").unwrap(),
		)
		.await
		.unwrap();
		let registered = register_email_password(
			&state,
			"replace@example.test",
			"OldPassword123!",
			&request_info_from_headers(&HeaderMap::new()),
		)
		.await
		.unwrap();

		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let origin = format!("http://{}", listener.local_addr().unwrap());
		let app = crate::api::router::<()>(state.clone());
		let server = tokio::spawn(async move {
			axum::serve(listener, app).await.unwrap();
		});
		let client = Client::new(Environment::Dev, Some(&origin)).unwrap();
		for (email, account) in [
			("first@example.test", verified.to_string()),
			("replace@example.test", registered.auth_user_id),
		] {
			let request = client.start_password_reset(email).await.unwrap();
			let code = code_from_mail(outbox.messages().last().unwrap());
			let token = client
				.verify_password_reset_code(&request, &code)
				.await
				.unwrap();
			assert!(matches!(
				client.finish_password_reset(&token, "abc").await,
				Err(Error::Server {
					status: 400,
					exception: Some(ServerException::PasswordReset(
						PasswordResetReason::PolicyViolation
					)),
				})
			));
			let password = "NewPassword456!";
			client
				.finish_password_reset(&token, password)
				.await
				.unwrap();
			let login = client.sign_in(email, password).await.unwrap();
			assert_eq!(login.auth_user_id, account);
			let user = state.resolve_user_token(&login.token).await.unwrap();
			assert_eq!(user.to_string(), account);
			assert!(matches!(
				client.finish_password_reset(&token, password).await,
				Err(Error::Server {
					status: 400,
					exception: Some(ServerException::PasswordReset(PasswordResetReason::Expired)),
				})
			));
		}
		server.abort();
	}

	#[tokio::test]
	async fn password_reset_sends_code_through_injected_outbox() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;
		let info = request_info_from_headers(&HeaderMap::new());
		register_email_password(&state, "reset.user@example.com", "OldPassword123!", &info)
			.await
			.unwrap();

		let (status, body) = rpc(
			&state,
			"startPasswordReset",
			json!({"email": " Reset.User@Example.COM "}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let response_text = String::from_utf8(body).unwrap();
		let request_id: String = serde_json::from_str(&response_text).unwrap();
		let parsed_request_id = Uuid::parse_str(&request_id).unwrap();
		assert!(!response_text.contains("reset.user@example.com"));

		let sent = outbox.messages();
		assert_eq!(sent.len(), 1);
		let mail = &sent[0];
		assert_eq!(mail.to, "reset.user@example.com");
		assert_eq!(mail.reply_to, None);
		let code = code_from_mail(mail);
		assert!(!mail.subject.contains(code.as_str()));
		assert!(mail.text.contains(code.as_str()));
		assert!(mail.html.contains(code.as_str()));
		assert!(!response_text.contains(code.as_str()));

		{
			assert_eq!(pending_count(&state).await, 1);
			let pending = pending_row(&state, &request_id).await.expect("pending reset");
			assert_eq!(pending.id.uuid(), parsed_request_id);
			assert_eq!(pending.kind, "reset");
			assert_eq!(pending.email_hash, email_codes::address_hash(&state.signing_key[..], "reset.user@example.com"));
			assert!(!pending.email_sealed.contains("reset.user"));
			assert_eq!(pending.code_hash, stored_hash(&state, &request_id, "reset", &code));
			assert!(!pending.code_hash.contains(code.as_str()));
		}

		let (status, body) = rpc(
			&state,
			"verifyPasswordResetCode",
			json!({
				"passwordResetRequestId": request_id,
				"verificationCode": code,
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let finish_token: String = serde_json::from_slice(&body).unwrap();

		let (status, body) = rpc(
			&state,
			"finishPasswordReset",
			json!({
				"finishPasswordResetToken": finish_token,
				"newPassword": "NewPassword456!",
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let ok: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(ok, json!({"ok": true}));
		assert_eq!(pending_count(&state).await, 0);

		let (status, _) = rpc(
			&state,
			"login",
			json!({
				"email": "reset.user@example.com",
				"password": "OldPassword123!",
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);

		let (status, body) = rpc(
			&state,
			"login",
			json!({
				"email": "reset.user@example.com",
				"password": "NewPassword456!",
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let signed_in: AuthSuccessWire = serde_json::from_slice(&body).unwrap();
		assert_eq!(signed_in.auth_strategy, "leptoskit");
	}

	#[tokio::test]
	async fn delivery_failures_fail_closed_without_pending_codes() {
		let sender = Arc::new(FailingSender::default());
		let state = state_with_sender(sender.clone()).await;
		let cases = [
			("startRegistration", "registration.person@example.com"),
			("startPasswordReset", "reset.person@example.com"),
		];
		let mut responses = Vec::new();

		for (method, email) in cases {
			let (status, body) = rpc(&state, method, json!({"email": email})).await;
			assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
			let text = String::from_utf8(body).unwrap();
			assert!(text.contains("Email delivery is unavailable. Try again later."));
			assert!(!text.contains(email));
			assert!(!text.contains("provider rejected"));
			assert_eq!(pending_count(&state).await, 0);
			responses.push(text);
		}

		let attempted = sender.attempted();
		assert_eq!(attempted.len(), 2);
		for ((response, mail), (_, email)) in responses.iter().zip(&attempted).zip(cases) {
			let code = code_from_mail(mail);
			assert!(!response.contains(code.as_str()));
			let debug = format!("{mail:?}");
			assert!(!debug.contains(email));
			assert!(!debug.contains(code.as_str()));
		}
	}

	#[tokio::test]
	async fn missing_delivery_fails_closed_without_pending_codes() {
		let state = state_without_mail().await;
		let email = "private.person@example.com";

		for method in ["startRegistration", "startPasswordReset"] {
			let (status, body) = rpc(&state, method, json!({"email": email})).await;
			assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
			let text = String::from_utf8(body).unwrap();
			assert!(text.contains("Email delivery is unavailable. Try again later."));
			assert!(!text.contains(email));
			assert_eq!(pending_count(&state).await, 0);
		}
	}

	#[tokio::test]
	async fn invalid_recipients_are_rejected_before_sending_or_storing() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;

		for method in ["startRegistration", "startPasswordReset"] {
			for email in [
				"",
				"not-an-email",
				"a@b",
				"user@example.com\r\nBcc: other@example.com",
				"a b@example.com",
				"user@-example.com",
				"user@example..com",
				".user@example.com",
			] {
				let (status, body) = rpc(&state, method, json!({"email": email})).await;
				assert_eq!(
					status,
					StatusCode::BAD_REQUEST,
					"{method} accepted {email:?}"
				);
				let text = String::from_utf8(body).unwrap();
				assert!(text.contains("Enter a valid email address."));
				if !email.is_empty() {
					assert!(!text.contains(email));
				}
				assert!(outbox.messages().is_empty());
				assert_eq!(pending_count(&state).await, 0);
			}
		}
	}

	#[tokio::test]
	async fn registration_and_reset_share_recipient_throttle() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;

		let (status, _) = rpc(
			&state,
			"startRegistration",
			json!({"email": " Shared.User@Example.COM "}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let (status, body) = rpc(
			&state,
			"startPasswordReset",
			json!({"email": "shared.user@example.com"}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let error: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(error["reason"].as_str(), Some("tooManyAttempts"));
		assert_eq!(outbox.messages().len(), 1);
		assert_eq!(pending_count(&state).await, 1);

		let (status, _) = rpc(
			&state,
			"startPasswordReset",
			json!({"email": "other@example.com"}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let (status, body) = rpc(
			&state,
			"startRegistration",
			json!({"email": "OTHER@example.com"}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let error: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(
			error["message"].as_str(),
			Some("Too many verification emails requested. Try again shortly.")
		);
		assert_eq!(outbox.messages().len(), 2);
		assert_eq!(pending_count(&state).await, 2);
	}

	#[tokio::test]
	async fn global_send_throttle_allows_sixty_per_minute_shared_across_flows() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;

		for i in 0..60 {
			let method = if i % 2 == 0 {
				"startRegistration"
			} else {
				"startPasswordReset"
			};
			let email = format!("global{i}@example.com");
			let (status, _) = rpc(&state, method, json!({"email": email})).await;
			assert_eq!(status, StatusCode::OK);
		}
		let (status, body) = rpc(
			&state,
			"startPasswordReset",
			json!({"email": "over-limit@example.com"}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let error: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(error["reason"].as_str(), Some("tooManyAttempts"));
		assert_eq!(outbox.messages().len(), 60);
		assert_eq!(pending_count(&state).await, 60);
	}

	#[tokio::test]
	async fn concurrent_sends_are_throttled_atomically_without_await_locks() {
		let sender = Arc::new(GateSender::new(0));
		let state = state_with_sender(sender.clone()).await;

		let first_state = state.clone();
		let first = tokio::spawn(async move {
			rpc(
				&first_state,
				"startRegistration",
				json!({"email": "First@Example.com"}),
			)
			.await
		});
		sender.wait_started().await;
		assert_eq!(sender.count(), 1);

		let (blocked_status, blocked_body) = rpc(
			&state,
			"startPasswordReset",
			json!({"email": "first@example.com"}),
		)
		.await;
		assert_eq!(blocked_status, StatusCode::BAD_REQUEST);
		let blocked: Value = serde_json::from_slice(&blocked_body).unwrap();
		assert_eq!(blocked["reason"].as_str(), Some("tooManyAttempts"));
		assert_eq!(sender.count(), 1);

		let second_state = state.clone();
		let second = tokio::spawn(async move {
			rpc(
				&second_state,
				"startPasswordReset",
				json!({"email": "second@example.com"}),
			)
			.await
		});
		sender.wait_started().await;
		assert_eq!(sender.count(), 2);

		sender.release(2);
		let (first_status, _) = first.await.expect("first request task");
		let (second_status, _) = second.await.expect("second request task");
		assert_eq!(first_status, StatusCode::OK);
		assert_eq!(second_status, StatusCode::OK);
		assert_eq!(pending_count(&state).await, 2);
	}

	#[tokio::test]
	async fn concurrent_recipient_requests_issue_only_one_send() {
		let sender = Arc::new(GateSender::new(16));
		let state = state_with_sender(sender.clone()).await;
		let mut tasks = tokio::task::JoinSet::new();
		for i in 0..16 {
			let state = state.clone();
			tasks.spawn(async move {
				let (method, email) = if i % 2 == 0 {
					("startRegistration", " Race@Example.COM ")
				} else {
					("startPasswordReset", "race@example.com")
				};
				rpc(&state, method, json!({"email": email})).await.0
			});
		}
		let mut ok = 0;
		let mut bad_request = 0;
		while let Some(result) = tasks.join_next().await {
			let status = result.expect("concurrent request task");
			if status == StatusCode::OK {
				ok += 1;
			} else if status == StatusCode::BAD_REQUEST {
				bad_request += 1;
			} else {
				panic!("unexpected status: {status}");
			}
		}
		assert_eq!(ok, 1);
		assert_eq!(bad_request, 15);
		assert_eq!(sender.count(), 1);
		assert_eq!(pending_count(&state).await, 1);
	}

	#[tokio::test]
	async fn expired_codes_fail_and_expired_entries_are_pruned() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;

		let (reg_id, reg_code) = start_and_code(
			&state,
			&outbox,
			"startRegistration",
			"expired.reg@example.com",
		)
		.await;
		set_expired(&state, &reg_id).await;
		let (status, body) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({
				"accountRequestId": reg_id.clone(),
				"verificationCode": reg_code,
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let error: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(
			error["message"].as_str(),
			Some("Verification code expired.")
		);
		assert_eq!(pending_count(&state).await, 0);

		let (reset_id, reset_code) = start_and_code(
			&state,
			&outbox,
			"startPasswordReset",
			"expired.reset@example.com",
		)
		.await;
		set_expired(&state, &reset_id).await;
		let (status, body) = rpc(
			&state,
			"verifyPasswordResetCode",
			json!({
				"passwordResetRequestId": reset_id,
				"verificationCode": reset_code,
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let error: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(error["reason"].as_str(), Some("expired"));
		assert_eq!(pending_count(&state).await, 0);

		let (stale_id, _) =
			start_and_code(&state, &outbox, "startPasswordReset", "stale@example.com").await;
		set_expired(&state, &stale_id).await;
		let (fresh_id, _) =
			start_and_code(&state, &outbox, "startRegistration", "fresh@example.com").await;
		assert_eq!(pending_count(&state).await, 1);
		assert!(pending_row(&state, &fresh_id).await.is_some());
		assert!(pending_row(&state, &stale_id).await.is_none());
	}

	#[tokio::test]
	async fn wrong_guesses_are_limited_to_five_per_request() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;

		let (reg_id, reg_code) = start_and_code(
			&state,
			&outbox,
			"startRegistration",
			"attempts.reg@example.com",
		)
		.await;
		for _ in 0..4 {
			let (status, body) = rpc(
				&state,
				"verifyRegistrationCode",
				json!({
					"accountRequestId": reg_id.clone(),
					"verificationCode": wrong_code(&reg_code),
				}),
			)
			.await;
			assert_eq!(status, StatusCode::BAD_REQUEST);
			let error: Value = serde_json::from_slice(&body).unwrap();
			assert_eq!(
				error["message"].as_str(),
				Some("Incorrect verification code.")
			);
			assert_eq!(pending_count(&state).await, 1);
		}
		let (status, body) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({
				"accountRequestId": reg_id.clone(),
				"verificationCode": wrong_code(&reg_code),
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let error: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(
			error["message"].as_str(),
			Some("Too many attempts. Send a new code.")
		);
		assert_eq!(pending_count(&state).await, 0);
		let (status, _) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({
				"accountRequestId": reg_id,
				"verificationCode": reg_code,
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);

		let (reset_id, reset_code) = start_and_code(
			&state,
			&outbox,
			"startPasswordReset",
			"attempts.reset@example.com",
		)
		.await;
		for _ in 0..4 {
			let (status, body) = rpc(
				&state,
				"verifyPasswordResetCode",
				json!({
					"passwordResetRequestId": reset_id.clone(),
					"verificationCode": wrong_code(&reset_code),
				}),
			)
			.await;
			assert_eq!(status, StatusCode::BAD_REQUEST);
			let error: Value = serde_json::from_slice(&body).unwrap();
			assert_eq!(error["code"].as_str(), Some("PasswordResetException"));
			assert_eq!(error["reason"].as_str(), Some("invalid"));
			assert_eq!(pending_count(&state).await, 1);
		}
		let (status, body) = rpc(
			&state,
			"verifyPasswordResetCode",
			json!({
				"passwordResetRequestId": reset_id.clone(),
				"verificationCode": wrong_code(&reset_code),
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let error: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(error["code"].as_str(), Some("PasswordResetException"));
		assert_eq!(error["reason"].as_str(), Some("tooManyAttempts"));
		assert_eq!(pending_count(&state).await, 0);

		let (ok_id, ok_code) = start_and_code(
			&state,
			&outbox,
			"startRegistration",
			"attempts.ok@example.com",
		)
		.await;
		for _ in 0..4 {
			let (status, _) = rpc(
				&state,
				"verifyRegistrationCode",
				json!({
					"accountRequestId": ok_id.clone(),
					"verificationCode": wrong_code(&ok_code),
				}),
			)
			.await;
			assert_eq!(status, StatusCode::BAD_REQUEST);
		}
		let (status, body) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({
				"accountRequestId": ok_id,
				"verificationCode": ok_code,
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let token: String = serde_json::from_slice(&body).unwrap();
		assert!(!token.is_empty());
	}

	#[tokio::test]
	async fn successful_verification_is_single_use_and_keeps_finish_token() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;

		let (reg_id, reg_code) = start_and_code(
			&state,
			&outbox,
			"startRegistration",
			"replay.reg@example.com",
		)
		.await;
		let (status, body) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({
				"accountRequestId": reg_id.clone(),
				"verificationCode": reg_code.clone(),
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let reg_token: String = serde_json::from_slice(&body).unwrap();
		let (status, body) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({
				"accountRequestId": reg_id,
				"verificationCode": reg_code,
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let error: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(
			error["message"].as_str(),
			Some("Verification code expired or invalid.")
		);
		{
			let entry = pending_row(&state, &reg_id).await.expect("pending request");
			assert_eq!(
				entry.finish_hash.as_deref(),
				Some(BackendState::sha256_hex(reg_token.as_bytes()).as_str())
			);
			assert!(entry.code_hash.is_empty());
		}
		let (status, _) = rpc(
			&state,
			"finishRegistration",
			json!({
				"registrationToken": reg_token,
				"password": "CorrectHorseBatteryStaple1!",
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		assert_eq!(pending_count(&state).await, 0);

		let info = request_info_from_headers(&HeaderMap::new());
		register_email_password(&state, "replay.reset@example.com", "OldPassword123!", &info)
			.await
			.unwrap();
		let (reset_id, reset_code) = start_and_code(
			&state,
			&outbox,
			"startPasswordReset",
			"replay.reset@example.com",
		)
		.await;
		let (status, body) = rpc(
			&state,
			"verifyPasswordResetCode",
			json!({
				"passwordResetRequestId": reset_id.clone(),
				"verificationCode": reset_code.clone(),
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let reset_token: String = serde_json::from_slice(&body).unwrap();
		let (status, body) = rpc(
			&state,
			"verifyPasswordResetCode",
			json!({
				"passwordResetRequestId": reset_id,
				"verificationCode": reset_code,
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let error: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(error["code"].as_str(), Some("PasswordResetException"));
		assert_eq!(error["reason"].as_str(), Some("expired"));
		{
			let entry = pending_row(&state, &reset_id).await.expect("pending request");
			assert_eq!(
				entry.finish_hash.as_deref(),
				Some(BackendState::sha256_hex(reset_token.as_bytes()).as_str())
			);
			assert!(entry.code_hash.is_empty());
		}
		let (status, body) = rpc(
			&state,
			"finishPasswordReset",
			json!({
				"finishPasswordResetToken": reset_token,
				"newPassword": "NewPassword456!",
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let ok: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(ok, json!({"ok": true}));
		assert_eq!(pending_count(&state).await, 0);
	}

	#[tokio::test]
	async fn wrong_verification_kind_does_not_remove_other_flow_state() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;
		let info = request_info_from_headers(&HeaderMap::new());
		register_email_password(&state, "kind.reset@example.com", "OldPassword123!", &info)
			.await
			.unwrap();

		let (reset_id, reset_code) = start_and_code(
			&state,
			&outbox,
			"startPasswordReset",
			"kind.reset@example.com",
		)
		.await;
		let (status, _) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({
				"accountRequestId": reset_id.clone(),
				"verificationCode": reset_code.clone(),
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		{
			let entry = pending_row(&state, &reset_id).await.expect("pending request");
			assert_eq!(entry.kind, "reset");
			assert_eq!(entry.code_hash, stored_hash(&state, &reset_id, "reset", &reset_code));
			assert!(entry.finish_hash.is_none());
			assert_eq!(entry.attempts, 0);
		}
		let (status, body) = rpc(
			&state,
			"verifyPasswordResetCode",
			json!({
				"passwordResetRequestId": reset_id.clone(),
				"verificationCode": reset_code.clone(),
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let reset_token: String = serde_json::from_slice(&body).unwrap();
		let (status, _) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({
				"accountRequestId": reset_id.clone(),
				"verificationCode": reset_code,
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		{
			let entry = pending_row(&state, &reset_id).await.expect("pending request");
			assert_eq!(
				entry.finish_hash.as_deref(),
				Some(BackendState::sha256_hex(reset_token.as_bytes()).as_str())
			);
			assert!(entry.code_hash.is_empty());
		}
		let (status, _) = rpc(
			&state,
			"finishPasswordReset",
			json!({
				"finishPasswordResetToken": reset_token,
				"newPassword": "NewPassword456!",
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		assert_eq!(pending_count(&state).await, 0);

		let (reg_id, reg_code) = start_and_code(
			&state,
			&outbox,
			"startRegistration",
			"kind.reg@example.com",
		)
		.await;
		let (status, _) = rpc(
			&state,
			"verifyPasswordResetCode",
			json!({
				"passwordResetRequestId": reg_id.clone(),
				"verificationCode": reg_code.clone(),
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		{
			let entry = pending_row(&state, &reg_id).await.expect("pending request");
			assert_eq!(entry.kind, "register");
			assert_eq!(entry.code_hash, stored_hash(&state, &reg_id, "register", &reg_code));
			assert!(entry.finish_hash.is_none());
			assert_eq!(entry.attempts, 0);
		}
		let (status, body) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({
				"accountRequestId": reg_id.clone(),
				"verificationCode": reg_code.clone(),
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let reg_token: String = serde_json::from_slice(&body).unwrap();
		let (status, _) = rpc(
			&state,
			"verifyPasswordResetCode",
			json!({
				"passwordResetRequestId": reg_id,
				"verificationCode": reg_code,
			}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		{
			let entry = pending_row(&state, &reg_id).await.expect("pending request");
			assert_eq!(
				entry.finish_hash.as_deref(),
				Some(BackendState::sha256_hex(reg_token.as_bytes()).as_str())
			);
			assert!(entry.code_hash.is_empty());
		}
		let (status, _) = rpc(
			&state,
			"finishRegistration",
			json!({
				"registrationToken": reg_token,
				"password": "CorrectHorseBatteryStaple1!",
			}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		assert_eq!(pending_count(&state).await, 0);
	}

	#[tokio::test]
	async fn registering_an_existing_email_never_changes_its_password() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;
		let info = request_info_from_headers(&HeaderMap::new());
		let owner = register_email_password(&state, "taken@example.com", "OriginalPassword1!", &info)
			.await
			.unwrap();

		let (status, body) = rpc(
			&state,
			"startRegistration",
			json!({"email": " Taken@Example.com "}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let request_id: String = serde_json::from_slice(&body).unwrap();
		assert!(Uuid::parse_str(&request_id).is_ok());
		let sent = outbox.messages();
		assert_eq!(sent.len(), 1);
		assert_eq!(sent[0].to, "taken@example.com");
		assert!(sent[0].text.contains("already has one"));
		assert!(!sent[0].text.contains("code is"));
		assert!(!sent[0].text.bytes().any(|b| b.is_ascii_digit()));
		// The layout has figures of its own, but none is as long as a code.
		assert!(
			!sent[0]
				.html
				.split(|c: char| !c.is_ascii_digit())
				.any(|run| run.len() == 6)
		);
		assert_eq!(pending_count(&state).await, 1);

		// The request answers like any other, and only runs out of guesses.
		for guess in ["000000", "123456", "999999", "424242"] {
			let (status, body) = rpc(
				&state,
				"verifyRegistrationCode",
				json!({"accountRequestId": request_id, "verificationCode": guess}),
			)
			.await;
			assert_eq!(status, StatusCode::BAD_REQUEST);
			let error: Value = serde_json::from_slice(&body).unwrap();
			assert_eq!(error["message"].as_str(), Some("Incorrect verification code."));
		}
		let (status, body) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({"accountRequestId": request_id, "verificationCode": "111111"}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let error: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(
			error["message"].as_str(),
			Some("Too many attempts. Send a new code.")
		);
		assert_eq!(pending_count(&state).await, 0);

		// Finishing a registration for a taken address is refused too.
		let refused =
			register_email_password(&state, "taken@example.com", "AttackerPassword2!", &info).await;
		assert!(refused.is_err());

		let (status, _) = rpc(
			&state,
			"login",
			json!({"email": "taken@example.com", "password": "AttackerPassword2!"}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let (status, body) = rpc(
			&state,
			"login",
			json!({"email": "taken@example.com", "password": "OriginalPassword1!"}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let signed_in: AuthSuccessWire = serde_json::from_slice(&body).unwrap();
		assert_eq!(signed_in.auth_user_id, owner.auth_user_id);
		let owner_id = Id::from_uuid(Uuid::parse_str(&owner.auth_user_id).unwrap());
		assert_eq!(state.resolve_user_token(&owner.token).await.unwrap(), owner_id);
	}

	#[tokio::test]
	async fn a_refused_password_keeps_the_proof_for_another_try() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;
		let error = |body: &[u8]| serde_json::from_slice::<Value>(body).unwrap();

		let (id, code) = start_and_code(&state, &outbox, "startRegistration", "retry@example.com").await;
		let (status, body) = rpc(
			&state,
			"verifyRegistrationCode",
			json!({"accountRequestId": id, "verificationCode": code}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let token: String = serde_json::from_slice(&body).unwrap();
		for (password, why) in [
			("short", "Use at least 8 characters."),
			("11111111", "That password is too common. Choose another."),
			("Retry2026", "That password is too close to your email address or this app's name. Choose another."),
		] {
			let (status, body) = rpc(
				&state,
				"finishRegistration",
				json!({"registrationToken": token, "password": password}),
			)
			.await;
			assert_eq!(status, StatusCode::BAD_REQUEST);
			assert_eq!(error(&body)["message"], why);
			assert_eq!(error(&body)["reason"], "policyViolation");
		}
		let finish = json!({"registrationToken": token, "password": "a fine long passphrase"});
		let (status, _) = rpc(&state, "finishRegistration", finish.clone()).await;
		assert_eq!(status, StatusCode::OK);
		// The token still works once.
		let (status, body) = rpc(&state, "finishRegistration", finish).await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		assert_eq!(error(&body)["message"], "Registration token expired or invalid.");

		tokio::time::pause();
		tokio::time::advance(std::time::Duration::from_secs(120)).await;
		tokio::time::resume();
		let (id, code) = start_and_code(&state, &outbox, "startPasswordReset", "retry@example.com").await;
		let (_, body) = rpc(
			&state,
			"verifyPasswordResetCode",
			json!({"passwordResetRequestId": id, "verificationCode": code}),
		)
		.await;
		let token: String = serde_json::from_slice(&body).unwrap();
		let (status, body) = rpc(
			&state,
			"finishPasswordReset",
			json!({"finishPasswordResetToken": token, "newPassword": "abc"}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		assert_eq!(error(&body)["reason"], "policyViolation");
		assert_eq!(error(&body)["message"], "Use at least 8 characters.");
		let (status, _) = rpc(
			&state,
			"finishPasswordReset",
			json!({"finishPasswordResetToken": token, "newPassword": "another long passphrase"}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let (status, _) = rpc(
			&state,
			"login",
			json!({"email": "retry@example.com", "password": "another long passphrase"}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
	}

	#[tokio::test]
	async fn a_registration_left_at_the_password_can_start_again() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;
		let info = request_info_from_headers(&HeaderMap::new());
		let refused = register_email_password(&state, "later@example.com", "short", &info).await;
		assert_eq!(refused.err().and_then(|error| error.reason), Some(POLICY_VIOLATION));
		// The address has no way to sign in yet, so it gets a real code.
		let (_, code) = start_and_code(&state, &outbox, "startRegistration", "later@example.com").await;
		assert_eq!(code.len(), 6);
	}

	/// The app forgets its saved sign-in when told to sign in again, so a
	/// database that cannot answer must never say that.
	#[tokio::test]
	async fn a_failing_database_never_ends_a_sign_in() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;
		let info = request_info_from_headers(&HeaderMap::new());
		let user = register_email_password(&state, "outage@example.com", "a fine long passphrase", &info)
			.await
			.unwrap();
		let mut headers = HeaderMap::new();
		headers.insert(header::AUTHORIZATION, format!("Bearer {}", user.token).parse().unwrap());
		assert!(crate::api::sessions::signed_in(&state, &headers).await.is_ok());

		state
			.db
			.execute(leptoskit_db::Statement {
				sql: "ALTER TABLE \"auth_sessions\" RENAME TO \"auth_sessions_away\"".into(),
				args: vec![],
			})
			.await
			.unwrap();
		let unavailable = StatusCode::INTERNAL_SERVER_ERROR;
		assert_eq!(state.resolve_user_token(&user.token).await.unwrap_err().status, unavailable);
		let read = crate::api::sessions::signed_in(&state, &headers).await;
		assert_eq!(read.unwrap_err().status, unavailable);
		let request = Request::post("/jwtRefresh/refreshAccessToken")
			.header(header::CONTENT_TYPE, "application/json")
			.body(Body::from(json!({"refreshToken": user.refresh_token}).to_string()))
			.unwrap();
		let response = crate::api::router::<()>(state.clone()).oneshot(request).await.unwrap();
		assert_eq!(response.status(), unavailable);
		let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		assert!(!String::from_utf8_lossy(&body).contains("auth_sessions"));
	}

	#[tokio::test]
	async fn a_password_reset_ends_every_session_of_the_account() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;
		let info = request_info_from_headers(&HeaderMap::new());
		let first = register_email_password(&state, "sessions@example.com", "OldPassword123!", &info)
			.await
			.unwrap();
		let (status, body) = rpc(
			&state,
			"login",
			json!({"email": "sessions@example.com", "password": "OldPassword123!"}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let second: AuthSuccessWire = serde_json::from_slice(&body).unwrap();
		assert!(state.resolve_user_token(&first.token).await.is_ok());
		assert!(state.resolve_user_token(&second.token).await.is_ok());

		let (request_id, code) =
			start_and_code(&state, &outbox, "startPasswordReset", "sessions@example.com").await;
		let (status, body) = rpc(
			&state,
			"verifyPasswordResetCode",
			json!({"passwordResetRequestId": request_id, "verificationCode": code}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let token: String = serde_json::from_slice(&body).unwrap();
		let (status, _) = rpc(
			&state,
			"finishPasswordReset",
			json!({"finishPasswordResetToken": token, "newPassword": "NewPassword456!"}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);

		assert!(state.resolve_user_token(&first.token).await.is_err());
		assert!(state.resolve_user_token(&second.token).await.is_err());
	}

	#[tokio::test]
	async fn codes_are_kept_in_the_database_and_shared_between_servers() {
		let outbox = Arc::new(Outbox::default());
		let db = openbudget_db::open_in_memory().await.unwrap();
		let server = |db: openbudget_db::Db, sender: Arc<dyn Sender>| {
			let mail = InvoiceMail::new(TEST_SECRET, sender).unwrap();
			BackendState::new(
				db,
				"https://app.openbudget.test",
				b"test-signing-key-for-auth-mail",
				Some(mail),
			)
			.unwrap()
		};
		let first = server(db.clone(), outbox.clone());
		let (request_id, code) =
			start_and_code(&first, &outbox, "startRegistration", "shared@example.com").await;
		drop(first);

		// A second server, or the first after a restart, sees the same code.
		let second = server(db, outbox.clone());
		let (status, body) = rpc(
			&second,
			"verifyRegistrationCode",
			json!({"accountRequestId": request_id, "verificationCode": code}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let token: String = serde_json::from_slice(&body).unwrap();
		let (status, _) = rpc(
			&second,
			"finishRegistration",
			json!({"registrationToken": token, "password": "CorrectHorseBatteryStaple1!"}),
		)
		.await;
		assert_eq!(status, StatusCode::OK);
		let (status, _) = rpc(
			&second,
			"finishRegistration",
			json!({"registrationToken": token, "password": "CorrectHorseBatteryStaple1!"}),
		)
		.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		assert_eq!(pending_count(&second).await, 0);
	}

	#[tokio::test]
	async fn a_code_from_another_server_key_never_matches() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;
		let (request_id, code) =
			start_and_code(&state, &outbox, "startRegistration", "keyed@example.com").await;
		let row = pending_row(&state, &request_id).await.unwrap();
		let other = email_codes::code_hash(
			b"another-server-key",
			Uuid::parse_str(&request_id).unwrap(),
			"register",
			&code,
		);
		assert_ne!(row.code_hash, other);
		let wrong_kind = stored_hash(&state, &request_id, "reset", &code);
		assert_ne!(row.code_hash, wrong_kind);
	}

	#[tokio::test]
	async fn a_new_code_cancels_the_older_codes_of_its_address_and_kind() {
		let state = state_without_mail().await;
		let first = email_codes::store(&state, "register", "again@example.com", "111111").await.unwrap();
		let reset = email_codes::store(&state, "reset", "again@example.com", "222222").await.unwrap();
		let other = email_codes::store(&state, "register", "other@example.com", "333333").await.unwrap();
		let second = email_codes::store(&state, "register", "again@example.com", "444444").await.unwrap();
		assert_eq!(pending_count(&state).await, 3);
		assert_eq!(
			email_codes::check(&state, first, "register", "111111").await.unwrap(),
			Checked::Unknown
		);
		assert!(matches!(
			email_codes::check(&state, reset, "reset", "222222").await.unwrap(),
			Checked::Matched(_)
		));
		assert!(matches!(
			email_codes::check(&state, other, "register", "333333").await.unwrap(),
			Checked::Matched(_)
		));
		assert!(matches!(
			email_codes::check(&state, second, "register", "444444").await.unwrap(),
			Checked::Matched(_)
		));
	}

	#[tokio::test]
	async fn wrong_guesses_share_one_budget_per_address_across_new_codes() {
		let outbox = Arc::new(Outbox::default());
		let state = state_with_sender(outbox.clone()).await;
		let email = "guessed@example.com";
		let mut wrong = 0;
		let mut last = None;
		while wrong < email_codes::GUESS_BUDGET {
			let code = email_codes::six_digit_code();
			let id = email_codes::store(&state, "reset", email, &code).await.unwrap();
			for _ in 0..email_codes::MAX_ATTEMPTS {
				if wrong == email_codes::GUESS_BUDGET {
					break;
				}
				let guess = if code == "000000" { "000001" } else { "000000" };
				let checked = email_codes::check(&state, id, "reset", guess).await.unwrap();
				assert!(matches!(checked, Checked::Wrong | Checked::Exhausted), "{checked:?}");
				wrong += 1;
			}
			last = Some((id, code));
		}
		// The right code of a live request is no longer compared.
		let (id, code) = last.unwrap();
		if pending_row(&state, &id.to_string()).await.is_some() {
			assert_eq!(email_codes::check(&state, id, "reset", &code).await.unwrap(), Checked::Limited);
		}
		let fresh = email_codes::store(&state, "reset", email, "555555").await.unwrap();
		assert_eq!(email_codes::check(&state, fresh, "reset", "555555").await.unwrap(), Checked::Limited);
		assert_eq!(pending_row(&state, &fresh.to_string()).await.unwrap().attempts, 0);

		// No new code is sent for the address; the answer is the same as for
		// an address with no account, and other addresses and kinds are
		// unaffected.
		let sent = outbox.messages().len();
		let (status, body) = rpc(&state, "startPasswordReset", json!({ "email": email })).await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		let error: Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(error["reason"].as_str(), Some("tooManyAttempts"));
		assert_eq!(outbox.messages().len(), sent);
		let id = email_codes::store(&state, "register", email, "666666").await.unwrap();
		assert!(matches!(email_codes::check(&state, id, "register", "666666").await.unwrap(), Checked::Matched(_)));
		let id = email_codes::store(&state, "reset", "fine@example.com", "777777").await.unwrap();
		assert!(matches!(email_codes::check(&state, id, "reset", "777777").await.unwrap(), Checked::Matched(_)));

		// The window ends a day after its first wrong guess.
		let hash = email_codes::address_hash(&state.signing_key[..], email);
		openbudget_db::AuthEmailGuess::update()
			.filter(|g| g.email_hash.eq(hash.clone()))
			.set(|g| g.window_ends_at, chrono::Utc::now() - chrono::Duration::seconds(1))
			.run(&state.db)
			.await
			.unwrap();
		let id = email_codes::store(&state, "reset", email, "888888").await.unwrap();
		assert_eq!(email_codes::check(&state, id, "reset", "000000").await.unwrap(), Checked::Wrong);
		assert!(matches!(email_codes::check(&state, id, "reset", "888888").await.unwrap(), Checked::Matched(_)));
	}

	#[tokio::test]
	async fn the_address_is_stored_only_hashed_and_sealed() {
		let state = state_without_mail().await;
		let id = email_codes::store(&state, "reset", "sealed@example.com", "123456").await.unwrap();
		let row = pending_row(&state, &id.to_string()).await.unwrap();
		assert!(!row.email_hash.contains("sealed"));
		assert!(!row.email_sealed.contains("sealed"));
		let Checked::Matched(token) = email_codes::check(&state, id, "reset", "123456").await.unwrap() else {
			panic!("the code matches");
		};
		assert_eq!(
			email_codes::finish(&state, "reset", &token).await.unwrap().map(|proof| proof.email).as_deref(),
			Some("sealed@example.com")
		);
	}

	#[tokio::test]
	async fn library_deletion_route_stays_off_and_a_refused_deletion_preserves_shared_budget() {
		use leptoskit_auth::Account;
		use openbudget_db::Entity;
		use openbudget_db::EntityMember;
		use openbudget_db::Id;
		use openbudget_db::NewEntity;
		use openbudget_db::NewEntityMember;

		let state = state_without_mail().await;
		let info = request_info_from_headers(&HeaderMap::new());
		let owner = register_email_password(
			&state,
			"deletion.owner@example.com",
			"CorrectHorseBatteryStaple1!",
			&info,
		)
		.await
		.unwrap();
		let member = register_email_password(
			&state,
			"deletion.member@example.com",
			"CorrectHorseBatteryStaple2!",
			&info,
		)
		.await
		.unwrap();
		let owner_id = Id::from_uuid(Uuid::parse_str(&owner.auth_user_id).unwrap());
		let member_id = Id::from_uuid(Uuid::parse_str(&member.auth_user_id).unwrap());

		let entity = NewEntity {
			owner_id,
			name: "Shared Household".into(),
			kind: "individual".into(),
			country_code: "GB".into(),
			base_currency_code: "GBP".into(),
			time_zone: "Europe/London".into(),
			accounting_mode: "envelope".into(),
			fiscal_year_end_month: 4,
			fiscal_year_end_day: 5,
			include_in_net_worth: true,
			linked_personal_entity_id: None,
			sort_order: 0,
			archived_at: None,
			tax_country_known: true,
		}
		.insert(&state.db)
		.await
		.unwrap();
		let membership = NewEntityMember {
			entity_id: entity.id,
			user_id: member_id,
			role: "editor".into(),
			invited_by_id: Some(owner_id),
		}
		.insert(&state.db)
		.await
		.unwrap();

		let app = crate::api::router::<()>(state.clone()).layer(state.auth.layer());
		let response = app
			.oneshot(
				Request::post("/auth/account/delete")
					.header(header::AUTHORIZATION, format!("Bearer {}", owner.token))
					.header(header::ACCEPT, "application/json")
					.body(Body::empty())
					.unwrap(),
			)
			.await
			.unwrap();
		// Not served: `settings/deleteAccount` is the one way in.
		assert_eq!(response.status(), StatusCode::NOT_FOUND);

		// Every deletion runs OpenBudget's erasure, which refuses while a
		// subscription renews; a refused deletion changes nothing.
		let now = chrono::Utc::now();
		crate::billing::record(
			&state.db,
			&crate::billing::SubscriptionUpdate {
				user_id: owner_id,
				source: crate::billing::EntitlementSource::Stripe,
				external_id: "sub_deletion_owner".into(),
				status: crate::billing::EntitlementStatus::Active,
				current_period_start: now - chrono::Duration::days(1),
				current_period_end: now + chrono::Duration::days(29),
				plan_id: None,
			},
		)
		.await
		.unwrap();
		let direct_refusal = state.auth.delete_account(owner_id, &info).await;
		assert!(matches!(direct_refusal, Err(AuthError::DeleteRefused(_))));

		let system = state.db.system("openbudget-account-deletion-test");
		assert_eq!(Account::query().count(&system).await.unwrap(), 2);
		assert!(
			Account::query()
				.filter(|account| account.id.eq(owner_id))
				.first(&system)
				.await
				.unwrap()
				.is_some()
		);
		assert_eq!(
			state.resolve_user_token(&owner.token).await.unwrap(),
			owner_id
		);
		let kept_entity = Entity::query()
			.filter(|row| row.id.eq(entity.id))
			.first(&system)
			.await
			.unwrap()
			.expect("shared budget must survive");
		assert_eq!(kept_entity.owner_id, owner_id);
		let kept_member = EntityMember::query()
			.filter(|row| row.id.eq(membership.id))
			.first(&system)
			.await
			.unwrap()
			.expect("shared membership must survive");
		assert_eq!(kept_member.entity_id, entity.id);
		assert_eq!(kept_member.user_id, member_id);
		assert_eq!(kept_member.role, "editor");
	}
}
