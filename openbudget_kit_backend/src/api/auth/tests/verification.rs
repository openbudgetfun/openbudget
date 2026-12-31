use leptoskit_auth::Session;
use openbudget_db::Connection;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;

use super::*;
use crate::api::state::as_cached_read;

const ADDRESS: &str = "peach@example.test";
const PASSWORD: &str = "OldPassword123!";

// Only age the in-memory fixture. LeptosKit keeps writes to its session and
// challenge tables private, so use the SQLite clock fields directly.
async fn age_session(state: &BackendState, me: &SignedIn) {
	let past = leptoskit_db::now() - chrono::Duration::minutes(11);
	state
		.db
		.execute(Statement::new(
			"UPDATE auth_sessions SET authenticated_at = ?1, \
		 mfa_at = CASE WHEN mfa_at IS NOT NULL THEN ?1 END WHERE id = ?2",
			vec![Sql::Timestamp(past), Sql::Uuid(me.session.uuid())],
		))
		.await
		.unwrap();
}

// Local authenticator for a fabricated account. Use ring's HMAC with the
// RFC 6238 time counter and truncate the result to six decimal digits.
pub(in crate::api) fn otp(secret: &str, offset: i64) -> String {
	let key = data_encoding::BASE32_NOPAD
		.decode(secret.as_bytes())
		.unwrap();
	let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &key);
	let counter = chrono::Utc::now().timestamp() / 30 + offset;
	let tag = ring::hmac::sign(&key, &counter.to_be_bytes());
	let tag = tag.as_ref();
	let start = usize::from(tag[19] & 15);
	let value = u32::from_be_bytes(tag[start..start + 4].try_into().unwrap()) & 0x7fff_ffff;
	format!("{:06}", value % 1_000_000)
}

async fn call(state: &BackendState, token: Option<&str>, body: Value, status: StatusCode) -> Value {
	let path = if token.is_some() {
		"/auth/verification"
	} else {
		"/auth/challenge"
	};
	let mut request =
		Request::post(path).header(header::CONTENT_TYPE, leptoskit_wire::CONTENT_TYPE);
	if let Some(token) = token {
		request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
	}
	let request = request
		.body(Body::from(
			crate::api::codec::encode_lkw_bytes(&body).unwrap(),
		))
		.unwrap();
	let response = crate::api::router::<()>(state.clone())
		.oneshot(request)
		.await
		.unwrap();
	assert_eq!(response.status(), status);
	assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
	let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
	if status.is_success() {
		leptoskit_wire::to_json_value(&bytes).unwrap()
	} else {
		serde_json::from_slice(&bytes).unwrap()
	}
}

async fn login(state: &BackendState, password: &str) -> Value {
	let (status, bytes) = rpc(state, "login", json!({"email":ADDRESS,"password":password})).await;
	assert_eq!(status, StatusCode::OK);
	serde_json::from_slice(&bytes).unwrap()
}

async fn pending(state: &BackendState) -> String {
	let db = state.db.system("openbudget-auth");
	let count = Session::query().count(&db).await.unwrap();
	let reply = login(state, PASSWORD).await;
	assert!(reply.get("token").is_none() && reply.get("refreshToken").is_none());
	assert_eq!(Session::query().count(&db).await.unwrap(), count);
	assert_eq!(
		reply["second_factor"]["factors"],
		json!(["totp", "recovery_code"])
	);
	let token = reply["second_factor"]["token"].as_str().unwrap();
	assert!(state.resolve_user_token(token).await.is_err());
	token.to_owned()
}

async fn complete(state: &BackendState, token: &str, code: &str, expected: StatusCode) -> Value {
	call(
		state,
		None,
		json!({"action":"complete", "token":token, "proof":{"kind":"code","code":code}}),
		expected,
	)
	.await
}

pub(super) async fn enroll(state: &BackendState) -> (String, Value) {
	let info = request_info_from_headers(&HeaderMap::new());
	let first = register_email_password(state, ADDRESS, PASSWORD, &info)
		.await
		.unwrap();
	assert!(
		as_cached_read(state.resolve_user_token(&first.token))
			.await
			.is_ok()
	);
	let setup = call(
		state,
		Some(&first.token),
		json!({"action":"beginTotp"}),
		StatusCode::OK,
	)
	.await;
	let secret = setup["secret"].as_str().unwrap();
	assert!(login(state, PASSWORD).await.get("token").is_some());
	let code = otp(secret, 0);
	let reply = call(
		state,
		Some(&first.token),
		json!({"action":"confirmTotp","code":code}),
		StatusCode::OK,
	)
	.await;
	assert_eq!(reply["codes"]["codes"].as_array().unwrap().len(), 10);
	assert!(
		as_cached_read(state.resolve_user_token(&first.token))
			.await
			.is_err()
	);
	assert!(
		state
			.auth
			.refresh(&SessionToken::new(first.refresh_token.unwrap()), &info)
			.await
			.is_err()
	);
	(secret.to_owned(), reply)
}

#[test]
fn auth_factor_notices_reach_the_configured_sender_once_without_credentials() {
	crate::api::access_tests::big_stack(|| {
		async {
			let outbox = Arc::new(Outbox::default());
			let state = state_with_sender(outbox.clone()).await;
			let (secret, enrolled) = enroll(&state).await;
			let challenge = pending(&state).await;
			let recovery = enrolled["codes"]["codes"][0].as_str().unwrap();
			let recovered = complete(&state, &challenge, recovery, StatusCode::OK).await;
			call(
				&state,
				Some(recovered["token"].as_str().unwrap()),
				json!({"action":"disableTotp"}),
				StatusCode::OK,
			)
			.await;
			let sent = outbox.messages();
			let expected = [
				"OpenBudget: Two-step verification is on",
				"OpenBudget: A recovery code was used",
				"OpenBudget: Two-step verification is off",
			];
			assert_eq!(sent.len(), expected.len());
			for (mail, subject) in sent.iter().zip(expected) {
				assert!(mail.subject == subject);
				assert!(mail.to == ADDRESS && mail.reply_to.is_none());
				assert!(!mail.text.is_empty() && !mail.html.is_empty());
				for body in [&mail.text, &mail.html] {
					assert!(!body.contains(&secret) && !body.contains(&challenge));
					for code in enrolled["codes"]["codes"].as_array().unwrap() {
						assert!(!body.contains(code.as_str().unwrap()));
					}
				}
			}
			assert!(
				state
					.mailbox
					.messages()
					.iter()
					.all(|mail| !expected.contains(&mail.subject.as_str()))
			);
		}
	});
}

#[test]
fn auth_second_step_expires_rejects_replay_and_recovery_evicts_other_sessions() {
	crate::api::access_tests::big_stack(|| {
		async {
			let state = state_without_mail().await;
			let (secret, enrolled) = enroll(&state).await;
			let old = enrolled["login"]["token"].as_str().unwrap();
			assert!(as_cached_read(state.resolve_user_token(old)).await.is_ok());
			let challenge = pending(&state).await;
			state
				.db
				.execute(Statement::new(
					"UPDATE auth_challenges SET expires_at = ?1",
					vec![Sql::Timestamp(
						leptoskit_db::now() - chrono::Duration::minutes(1),
					)],
				))
				.await
				.unwrap();
			complete(&state, &challenge, &otp(&secret, 1), StatusCode::GONE).await;
			let challenge = pending(&state).await;
			complete(&state, &challenge, "invalid", StatusCode::BAD_REQUEST).await;
			complete(
				&state,
				&challenge,
				&otp(&secret, -5),
				StatusCode::BAD_REQUEST,
			)
			.await;
			let code = otp(&secret, 1);
			let login = complete(&state, &challenge, &code, StatusCode::OK).await;
			assert!(login["refreshToken"].is_string());
			complete(&state, &challenge, &code, StatusCode::GONE).await;
			let challenge = pending(&state).await;
			complete(&state, &challenge, &code, StatusCode::BAD_REQUEST).await;
			let recovery = enrolled["codes"]["codes"][0].as_str().unwrap();
			let recovered = complete(&state, &challenge, recovery, StatusCode::OK).await;
			assert!(as_cached_read(state.resolve_user_token(old)).await.is_err());
			let challenge = pending(&state).await;
			complete(&state, &challenge, recovery, StatusCode::BAD_REQUEST).await;
			let token = recovered["token"].as_str().unwrap();
			let status = call(
				&state,
				Some(token),
				json!({"action":"status"}),
				StatusCode::OK,
			)
			.await;
			assert_eq!(status["status"]["recovery_codes"], 9);
			assert!(status.get("codes").is_none());
			call(
				&state,
				Some(token),
				json!({"action":"disableTotp"}),
				StatusCode::OK,
			)
			.await;
			assert!(self::login(&state, PASSWORD).await["token"].is_string());
			assert!(
				state
					.mailbox
					.messages()
					.iter()
					.any(|mail| mail.subject == "OpenBudget: Two-step verification is off")
			);
		}
	});
}

#[test]
fn auth_stale_session_needs_step_up_before_changes_and_rotates_on_success() {
	crate::api::access_tests::big_stack(|| {
		async {
			let state = state_without_mail().await;
			let (secret, enrolled) = enroll(&state).await;
			let token = enrolled["login"]["token"].as_str().unwrap();
			let me = state
				.auth
				.resolve(&SessionToken::new(token))
				.await
				.unwrap()
				.unwrap();
			age_session(&state, &me).await;
			for action in ["disableTotp", "registerOptions", "replaceCodes"] {
				call(
					&state,
					Some(token),
					json!({"action":action}),
					StatusCode::FORBIDDEN,
				)
				.await;
			}
			let up = call(
				&state,
				Some(token),
				json!({"action":"stepUp","proof":{"kind":"code","code":otp(&secret, 1)}}),
				StatusCode::OK,
			)
			.await;
			assert!(state.resolve_user_token(token).await.is_err());
			let token = up["login"]["token"].as_str().unwrap();
			call(
				&state,
				Some(token),
				json!({"action":"replaceCodes"}),
				StatusCode::OK,
			)
			.await;
			let challenge = pending(&state).await;
			complete(
				&state,
				&challenge,
				enrolled["codes"]["codes"][0].as_str().unwrap(),
				StatusCode::BAD_REQUEST,
			)
			.await;
		}
	});
}

#[test]
fn auth_email_proof_alone_cannot_reset_an_enrolled_password() {
	crate::api::access_tests::big_stack(|| {
		async {
			let outbox = Arc::new(Outbox::default());
			let state = state_with_sender(outbox.clone()).await;
			let (_, enrolled) = enroll(&state).await;
			let old = enrolled["login"]["token"].as_str().unwrap();
			let (id, code) = start_and_code(&state, &outbox, "startPasswordReset", ADDRESS).await;
			let delivered = outbox.messages();
			let shared = state.mailbox.messages();
			let (_, bytes) = rpc(
				&state,
				"verifyPasswordResetCode",
				json!({"passwordResetRequestId":id,"verificationCode":code}),
			)
			.await;
			let finish: String = serde_json::from_slice(&bytes).unwrap();
			let password = "FreshPassphrase-456!";
			let (status, bytes) = rpc(
				&state,
				"finishPasswordReset",
				json!({"finishPasswordResetToken":finish,"newPassword":password}),
			)
			.await;
			assert_eq!(status, StatusCode::OK);
			let pending: Value = serde_json::from_slice(&bytes).unwrap();
			// The SDK issues and consumes its own code inside this request.
			// Neither the sender nor the shared development mailbox may see it.
			assert!(outbox.messages() == delivered);
			assert!(state.mailbox.messages() == shared);
			assert!(pending.get("token").is_none());
			let challenge = pending["second_factor"]["token"].as_str().unwrap();
			complete(&state, challenge, "bad", StatusCode::BAD_REQUEST).await;
			assert!(state.resolve_user_token(old).await.is_ok());
			assert!(
				!rpc(
					&state,
					"login",
					json!({"email":ADDRESS,"password":password})
				)
				.await
				.0
				.is_success()
			);
			complete(
				&state,
				challenge,
				enrolled["codes"]["codes"][0].as_str().unwrap(),
				StatusCode::OK,
			)
			.await;
			assert!(as_cached_read(state.resolve_user_token(old)).await.is_err());
			let sent = outbox.messages();
			assert_eq!(sent.len(), delivered.len() + 1);
			assert!(sent.last().unwrap().subject == "OpenBudget: A recovery code was used");
			assert!(login(&state, password).await["second_factor"].is_object());
			assert!(
				!rpc(
					&state,
					"login",
					json!({"email":ADDRESS,"password":PASSWORD})
				)
				.await
				.0
				.is_success()
			);
		}
	});
}

#[test]
fn auth_first_enrollment_needs_recent_sign_in_and_confirmation() {
	crate::api::access_tests::big_stack(|| {
		async {
			let state = state_without_mail().await;
			let info = request_info_from_headers(&HeaderMap::new());
			let first = register_email_password(&state, ADDRESS, PASSWORD, &info)
				.await
				.unwrap();
			let me = state
				.auth
				.resolve(&SessionToken::new(first.token.clone()))
				.await
				.unwrap()
				.unwrap();
			let token = first.token.as_str();
			call(
				&state,
				Some(token),
				json!({"action":"beginTotp"}),
				StatusCode::OK,
			)
			.await;
			call(
				&state,
				Some(token),
				json!({"action":"confirmTotp","code":"bad"}),
				StatusCode::BAD_REQUEST,
			)
			.await;
			assert!(!state.auth.mfa_status(me.account).await.unwrap().enrolled());
			age_session(&state, &me).await;
			for action in ["beginTotp", "registerOptions"] {
				call(
					&state,
					Some(token),
					json!({"action":action}),
					StatusCode::FORBIDDEN,
				)
				.await;
			}
			assert!(login(&state, PASSWORD).await["token"].is_string());
			for path in [
				"/auth/second-factor",
				"/auth/totp/confirm",
				"/auth/passkey/register",
				"/auth/passkeys/remove",
			] {
				let request = Request::post(path)
					.header(header::AUTHORIZATION, format!("Bearer {token}"))
					.header(header::CONTENT_TYPE, "application/json")
					.body(Body::from("{}"))
					.unwrap();
				let reply = crate::api::router::<()>(state.clone())
					.oneshot(request)
					.await
					.unwrap();
				assert_eq!(reply.status(), StatusCode::NOT_FOUND);
			}
		}
	});
}
