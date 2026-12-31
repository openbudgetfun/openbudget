//! Bridge a consumed OpenBudget inbox proof to the SDK's deferred reset.
//! The SDK accepts only its own email code. Issue and redeem that code in
//! this request's private mailbox. Never read the shared mailbox, send a
//! second email or manufacture a stepped-up identity.
use axum::response::Response;
use leptoskit_auth::Auth;
use leptoskit_auth::AuthError;
use leptoskit_auth::DefaultEmailRenderer;
use leptoskit_auth::EmailRenderer;
use leptoskit_auth::Mailbox;
use leptoskit_auth::RenderedMail;
use leptoskit_auth::RequestInfo;
use leptoskit_auth::SecurityNoticeEmail;
use leptoskit_auth::SignInCodeEmail;
use leptoskit_auth::SignInStep;

use super::ApiError;
use super::BackendState;
use super::POLICY_VIOLATION;
use super::WireFormat;
use super::email_codes;
use super::password_options;
use super::password_problem;
use super::verification;

struct InboxProof;

impl EmailRenderer for InboxProof {
	fn sign_in_code(&self, info: &SignInCodeEmail<'_>) -> RenderedMail {
		RenderedMail {
			subject: String::new(),
			text: info.code.to_owned(),
			html: None,
		}
	}

	fn security_notice(&self, info: &SecurityNoticeEmail<'_>) -> RenderedMail {
		DefaultEmailRenderer.security_notice(info)
	}
}

pub(super) async fn defer(
	state: &BackendState,
	proof: email_codes::Proof,
	password: &str,
	info: &RequestInfo,
	fmt: WireFormat,
) -> Result<Response, ApiError> {
	let mailbox = Mailbox::new();
	let auth = Auth::builder(&state.db, state.auth.keys().clone())
		.app_name("OpenBudget")
		.passwords(password_options())
		.email_renderer(InboxProof)
		.mailer(mailbox.clone())
		.build()?;
	auth.send_email_code(&proof.email, info).await?;
	let mail = mailbox
		.latest_to(&proof.email)
		.ok_or_else(|| ApiError::internal("Could not continue password reset."))?;
	match auth
		.reset_password(&proof.email, &mail.text, password, info)
		.await
	{
		Ok(SignInStep::SecondFactor(step)) => Ok(verification::pending(fmt, step)),
		// The last factor was removed while the request was in flight.
		Ok(SignInStep::SignedIn(login)) => {
			let account = login.session.account_id;
			auth.sign_out(&login.token, info).await?;
			state.invalidate_user_sessions(account);
			Box::pin(crate::api::agent_oauth::end_outside_access(
				state, account, info,
			))
			.await?;
			Ok(super::encode_response(fmt, &serde_json::json!({"ok":true})))
		}
		Err(AuthError::WeakPassword(problem)) => {
			proof.give_back(state).await?;
			Err(ApiError::password_reset(
				POLICY_VIOLATION,
				password_problem(problem),
			))
		}
		Err(error) => Err(error.into()),
	}
}
