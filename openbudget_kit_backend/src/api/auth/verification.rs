//! Adapt LeptosKit's challenges and rotating bearer credentials to the same
//! first-party wire protocol as password and provider sign-in.
use std::net::SocketAddr;

use axum::body::Bytes;
use axum::extract::ConnectInfo;
use axum::extract::Extension;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::response::Response;
use leptoskit_auth::AuthError;
use leptoskit_auth::Event;
use leptoskit_auth::EventKind;
use leptoskit_auth::PasskeyOptions;
use leptoskit_auth::STEP_UP_WINDOW;
use leptoskit_auth::SecondFactor;
use leptoskit_auth::SecondFactorChallenge;
use leptoskit_auth::SecondFactorResponse;
use leptoskit_auth::SessionToken;
use openbudget_api::verification::Challenge;
use openbudget_api::verification::Change;
use openbudget_api::verification::Changed;
use openbudget_api::verification::Proof;
use openbudget_api::verification::Security;

use super::request_info_from_headers;
use super::sign_in_to_wire;
use crate::api::agent_oauth;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::sessions;
use crate::api::state::BackendState;

pub(in crate::api) fn pending(fmt: WireFormat, challenge: SecondFactorChallenge) -> Response {
	let remaining = challenge.expires_at - leptoskit_db::now();
	encode_response(
		fmt,
		&SecondFactorResponse {
			second_factor: SecondFactor {
				token: Some(challenge.token.expose().to_owned()),
				factors: challenge.factors,
				expires_in: remaining.num_seconds().max(0) as u64,
			},
		},
	)
}

fn refused(error: AuthError) -> ApiError {
	match error {
		AuthError::StepUpRequired | AuthError::Reauthenticate => {
			ApiError::forbidden("Confirm your identity again.")
		}
		AuthError::SignInExpired => {
			ApiError {
				status: StatusCode::GONE,
				..ApiError::validation("Start sign-in again.")
			}
		}
		AuthError::InvalidCode
		| AuthError::UnknownPasskey
		| AuthError::PasskeyFailed
		| AuthError::NotEnrolled
		| AuthError::AlreadyEnrolled
		| AuthError::NotFound
		| AuthError::LastSignInMethod => ApiError::validation("Could not verify this request."),
		other => other.into(),
	}
}

pub(in crate::api) async fn challenge(
	State(state): State<BackendState>,
	peer: Option<Extension<ConnectInfo<SocketAddr>>>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let state = &state;
	let mut info = request_info_from_headers(&headers);
	info.ip = peer.map(|Extension(ConnectInfo(addr))| addr.ip());
	let fmt = WireFormat::negotiate(&headers);
	let auth = &state.auth;
	let action: Challenge = decode_body(&headers, &body)
		.map_err(|_| ApiError::validation("Invalid verification request."))?;
	let login = match action {
		Challenge::SignInOptions => {
			let start = auth.begin_passkey_sign_in(&info).await.map_err(refused)?;
			return Ok(encode_response(
				fmt,
				&PasskeyOptions {
					options: start.options,
					token: Some(start.token.expose().to_owned()),
				},
			));
		}
		Challenge::SecondOptions { token } => {
			let options = auth
				.begin_passkey_second_factor(&SessionToken::new(token), &info)
				.await
				.map_err(refused)?;
			return Ok(encode_response(
				fmt,
				&PasskeyOptions {
					options,
					token: None,
				},
			));
		}
		Challenge::SignIn { token, credential } => {
			auth.finish_passkey_sign_in(&SessionToken::new(token), &credential, &info)
				.await
				.map_err(refused)?
		}
		Challenge::Complete { token, proof } => {
			let token = SessionToken::new(token);
			let login = match proof {
				Proof::Code { code } => auth.complete_sign_in(&token, &code, &info).await,
				Proof::Passkey { credential } => {
					auth.complete_sign_in_with_passkey(&token, &credential, &info)
						.await
				}
			}
			.map_err(refused)?;
			// Recovery ends the other sessions. A deferred reset also ends
			// delegated access. Trust the event written in the SDK transaction,
			// never a flag supplied by the client.
			let account = login.session.account_id;
			state.invalidate_user_sessions(account);
			if Event::query()
				.filter(|e| {
					e.account_id.eq(Some(account))
						& e.kind.eq(EventKind::PasswordReset)
						& e.created_at.gte(login.session.authenticated_at)
				})
				.count(&state.db.system("openbudget-auth"))
				.await? > 0
			{
				Box::pin(agent_oauth::end_outside_access(state, account, &info)).await?;
			}
			login
		}
	};
	Ok(encode_response(fmt, &sign_in_to_wire(state, login)))
}

pub(in crate::api) async fn manage(
	State(state): State<BackendState>,
	peer: Option<Extension<ConnectInfo<SocketAddr>>>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let state = &state;
	let me = sessions::signed_in(state, &headers).await?;
	let mut info = request_info_from_headers(&headers);
	info.ip = peer.map(|Extension(ConnectInfo(addr))| addr.ip());
	let auth = &state.auth;
	let action: Change = decode_body(&headers, &body)
		.map_err(|_| ApiError::validation("Invalid verification request."))?;
	let rotated = |login, codes| {
		state.invalidate_user_sessions(me.account);
		Changed::Rotated {
			login: sign_in_to_wire(state, login),
			codes,
		}
	};
	let result = match action {
		Change::Status => {
			let status = auth.mfa_status(me.account).await?;
			Changed::Status(Security {
				fresh: me.stepped_up_within(STEP_UP_WINDOW)
					|| (!status.enrolled() && me.authenticated_within(STEP_UP_WINDOW)),
				status,
				passkeys: auth.passkeys(me.account).await?,
			})
		}
		Change::BeginTotp => Changed::Setup(auth.begin_totp(&me).await.map_err(refused)?),
		Change::ConfirmTotp { code } => {
			let added = auth
				.confirm_totp(&me, &code, &info)
				.await
				.map_err(refused)?;
			rotated(added.sign_in, added.recovery_codes)
		}
		Change::RegisterOptions => {
			Changed::RegisterOptions(
				auth.begin_passkey_registration(&me)
					.await
					.map_err(refused)?,
			)
		}
		Change::Register { credential } => {
			let added = auth
				.finish_passkey_registration(&me, &credential, None, &info)
				.await
				.map_err(refused)?;
			rotated(added.sign_in, added.recovery_codes)
		}
		Change::StepUpOptions => {
			Changed::StepUpOptions(
				auth.begin_passkey_step_up(&me, &info)
					.await
					.map_err(refused)?,
			)
		}
		Change::StepUp { proof } => {
			let login = match proof {
				Proof::Code { code } => auth.step_up(&me, &code, &info).await,
				Proof::Passkey { credential } => {
					auth.step_up_with_passkey(&me, &credential, &info).await
				}
			}
			.map_err(refused)?;
			rotated(login, None)
		}
		Change::ReplaceCodes => {
			Changed::Codes(
				auth.regenerate_recovery_codes(&me, &info)
					.await
					.map_err(refused)?,
			)
		}
		Change::DisableTotp => {
			auth.disable_totp(&me, &info).await.map_err(refused)?;
			state.invalidate_user_sessions(me.account);
			Changed::Removed
		}
		Change::Remove { id } => {
			let id = id
				.parse()
				.map_err(|_| ApiError::validation("Invalid passkey."))?;
			auth.remove_passkey(&me, id, &info).await.map_err(refused)?;
			state.invalidate_user_sessions(me.account);
			Changed::Removed
		}
	};
	Ok(encode_response(WireFormat::negotiate(&headers), &result))
}
