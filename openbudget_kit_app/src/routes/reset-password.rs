//! A forgotten password, reset in three steps: the email, the code sent to
//! it, and a new password. Then it signs in with the new password.
//!
//! The first step never says whether an account uses the email, so the
//! screen cannot be used to find out who has one.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_api::PasswordResetReason;
use openbudget_api::ServerException;

use crate::components::entry_form::EmailCodeConfig;
use crate::components::entry_form::EmailCodeFlow;
use crate::components::entry_form::EmailCodeKind;
use crate::components::entry_form::EmailCodeStep;
use crate::components::entry_form::Part;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct ResetPassword;

/// What a refusal means at each step, and what to do next.
fn refused(step: EmailCodeStep, exception: Option<ServerException>) -> (Part, String) {
	let reason = match exception {
		Some(ServerException::PasswordReset(reason)) => Some(reason),
		_ => None,
	};
	match (step, reason) {
		(EmailCodeStep::Email, _) => {
			(
				Part::Email,
				"Could not start a reset for that email. Check it, or create an account.".into(),
			)
		}
		(EmailCodeStep::Password, Some(PasswordResetReason::Expired)) => (
			Part::Form,
			"That code has expired or has already been used.".into(),
		),
		(EmailCodeStep::Password, Some(PasswordResetReason::TooManyAttempts)) => {
			(Part::Form, "Too many tries with that code.".into())
		}
		(_, Some(PasswordResetReason::Expired)) => {
			(
				Part::Code,
				"That code has expired. Send a new code and use the newest email.".into(),
			)
		}
		(_, Some(PasswordResetReason::TooManyAttempts)) => {
			(
				Part::Code,
				"Too many tries with that code. Send a new code, then enter it.".into(),
			)
		}
		(EmailCodeStep::Password, Some(PasswordResetReason::PolicyViolation)) => {
			(
				Part::Password,
				"That password was not accepted. Choose a longer one you do not use anywhere \
				 else."
					.into(),
			)
		}
		(EmailCodeStep::Password, _) => {
			(
				Part::Password,
				"That password was not accepted. Try a longer one, or send a new code if it \
				 keeps failing."
					.into(),
			)
		}
		_ => {
			(
				Part::Code,
				"That code did not work. Check the newest email, or send a new code.".into(),
			)
		}
	}
}

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	EmailCodeFlow::render(
		navigation,
		EmailCodeConfig {
			kind: EmailCodeKind::ResetPassword,
			title: "Reset password",
			step_names: ["Your email", "The code", "A new password"],
			step_hints: [
				"Enter the email you sign in with, and we will send a code to it",
				"Enter the code from the email",
				"Choose a new password",
				"Your password is changed",
			],
			missing_password: "Choose a new password.",
			password_label: "New password",
			finish_label: "Change password",
			finish_busy_label: "Changing your password…",
			footer_login_label: "Remembered it? Sign in",
			show_browser_persistence: false,
			code_sent_text: |email| {
				format!(
					"If an account uses {email}, a code is on its way. It can take a minute to \
					 arrive."
				)
			},
			resend_notice: |email| {
				format!("If an account uses {email}, a new code is on its way.")
			},
			refused,
		},
	)
}
