//! Request human review without altering the account or any budget.
use leptoskit::prelude::*;
use openbudget_api::Error;

use crate::components::calm;
use crate::remember_keyed;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;

#[derive(Clone, Copy, PartialEq)]
enum Stage {
	Idle,
	Confirm,
	Sending,
	Sent,
	Failed(&'static str),
}

/// The request as a drawn danger button, for the pages about the account.
pub(crate) fn request(session: &Session) -> Element {
	request_drawn(session, true)
}

/// The request as a quiet coral link, for a page whose subject is something
/// else, such as the list of budgets.
pub(crate) fn request_quiet(session: &Session) -> Element {
	request_drawn(session, false)
}

fn request_drawn(session: &Session, button: bool) -> Element {
	let generation = session.generation();
	let stage = remember_keyed(&("account-deletion", generation), || Stage::Idle);
	let open = || {
		let label = "Request account deletion";
		if button { calm::danger_button(label) } else { calm::danger_action(label) }
			.on_press(move || stage.set(Stage::Confirm))
	};
	match stage.get() {
		Stage::Idle => open(),
		Stage::Confirm => {
			let session = session.clone();
			let cancel = calm::action("Cancel deletion request")
				.class("self-start")
				.on_press(move || stage.set(Stage::Idle));
			let send = calm::danger_button("Send deletion request")
				.on_press(move || {
					if stage.get_untracked() != Stage::Confirm {
						return;
					}
					stage.set(Stage::Sending);
					let session = session.clone();
					tasks::spawn(async move {
						let next = submit(&session, generation).await;
						let _ = stage.try_update(|state| *state = next);
					});
				});
			let prompt = "Request permanent deletion of your OpenBudget account and associated data? Support will verify your identity by email and review shared budgets first. Nothing is deleted now.";
			View()
				.class("gap-2")
				.child(Text(prompt).class("text-base"))
				.child(cancel)
				.child(send)
		}
		Stage::Sending => calm::status("Sending deletion request…"),
		Stage::Sent => {
			Status(
				"Request sent to support. Watch your email for verification. Your account is still active.",
			)
		}
		Stage::Failed(reason) => View().class("gap-2").child(Alert(reason)).child(open()),
	}
}

async fn submit(session: &Session, generation: u64) -> Stage {
	let result = session
		.request_once(generation, |client, token| {
			async move { client.request_account_deletion(&token).await }
		})
		.await;
	match result {
		Ok(()) => Stage::Sent,
		Err(SessionError::Request(Error::Server { status: 429, .. })) => {
			Stage::Failed("Please wait a minute before requesting deletion again.")
		}
		Err(SessionError::Request(Error::Server { status: 500, .. })) => {
			Stage::Failed(
				"Support mail is unavailable. Please try later or email support@kickjump.co.",
			)
		}
		Err(_) => {
			Stage::Failed(
				"We couldn’t confirm delivery. Check your connection and sign-in, or email support@kickjump.co.",
			)
		}
	}
}
