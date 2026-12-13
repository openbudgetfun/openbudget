//! Email verification and account registration, in three steps: the email,
//! the code sent to it, and a password.
//!
//! Each error sits beside its field and says what to do next. Nothing typed
//! is cleared by an error, and going back to change the email keeps it.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_serverpod_client::ServerException;

use crate::components::entry_form::EmailCodeConfig;
use crate::components::entry_form::EmailCodeFlow;
use crate::components::entry_form::EmailCodeKind;
use crate::components::entry_form::EmailCodeStep;
use crate::components::entry_form::Part;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Register;

/// What a refusal at each step means, and what to do about it.
fn refused(step: EmailCodeStep, _: Option<ServerException>) -> (Part, String) {
	match step {
		EmailCodeStep::Email => {
			(
				Part::Email,
				"Could not start with that email. If it already has an account, sign in instead."
					.into(),
			)
		}
		EmailCodeStep::Code => {
			(
				Part::Code,
				"That code did not work. Check the newest email, or send a new code.".into(),
			)
		}
		_ => {
			(
				Part::Password,
				"That password was not accepted. Try a longer one, or send a new code if it \
				 keeps failing."
					.into(),
			)
		}
	}
}

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	EmailCodeFlow::render(
		navigation,
		EmailCodeConfig {
			kind: EmailCodeKind::Register,
			title: "Create an account",
			step_names: ["Your email", "The code", "A password"],
			step_hints: [
				En.register_step_email(),
				En.register_step_code(),
				En.register_step_password(),
				"",
			],
			missing_password: "Choose a password.",
			password_label: "Password",
			finish_label: "Create account",
			finish_busy_label: "Creating your account…",
			footer_login_label: "Already have an account? Sign in",
			show_browser_persistence: true,
			code_sent_text: |email| {
				format!("We sent a code to {email}. It can take a minute to arrive.")
			},
			resend_notice: |email| format!("A new code is on its way to {email}."),
			refused,
		},
	)
}
