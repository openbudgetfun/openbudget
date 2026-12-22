//! Access tokens, for tools that cannot open the connect screen: a script, a
//! home server or a command line client. A token's secret is shown once, when
//! it is made; the list of connected apps shows and revokes it afterwards.

use leptoskit::prelude::*;
use openbudget_api::AgentAccessLevel;
use openbudget_api::ServerException;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm::{self};
use crate::components::calm_forms;
use crate::components::entry_form;
use crate::components::people::copy_button;
use crate::components::sketch::SketchPrimary;
use crate::components::tax::exception;
use crate::remember_keyed;
use crate::routes::connect::LEVELS;
use crate::services::session::Session;
use crate::services::tasks;

/// The longest name the server keeps.
const MAX_NAME: usize = 60;

#[derive(Clone, Debug, PartialEq)]
enum Step {
	Closed,
	Asking,
	Sending,
	/// The new token's secret, held only until the person is done with it.
	Made(String),
}

/// A way to make a token, and the token once made. `made` runs after the
/// server has it, to read the list again.
pub(crate) fn section(session: &Session, made: impl Fn() + Clone + Send + Sync + 'static) -> Element {
	let key = session.generation();
	let step = remember_keyed(&(key, "access-token"), || Step::Closed);
	let name = remember_keyed(&(key, "access-token-name"), String::new);
	let level = remember_keyed(&(key, "access-token-level"), || AgentAccessLevel::Read);
	let problem = remember_keyed(&(key, "access-token-problem"), || None::<&'static str>);
	let view = View()
		.class("gap-3")
		.child(calm::section_heading(En.access_token_title()))
		.child(
			Text(En.access_token_about())
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		);
	let sending = match step.get() {
		Step::Closed => {
			return view.child(
				calm::action(En.access_token_open())
					.class("self-start")
					.on_press(move || step.set(Step::Asking)),
			);
		}
		Step::Made(secret) => {
			return view
				.child(Status(En.access_token_made()).class("text-sm"))
				.child(
					View()
						.class("flex-row items-center gap-2")
						.child(
							Text(secret.clone())
								.class("min-w-0 flex-1 text-sm")
								.test_id("access-token-secret"),
						)
						.children(copy_button(En.access_token_copy(), &secret)),
				)
				.child(
					calm::action(En.access_token_done())
						.class("self-start")
						.on_press(move || step.set(Step::Closed)),
				);
		}
		Step::Asking => false,
		Step::Sending => true,
	};
	let typed = name.get();
	let missing = if typed.trim().is_empty() {
		Some(En.access_token_name_missing().to_owned())
	} else if typed.trim().chars().count() > MAX_NAME {
		Some(En.access_token_name_long().to_owned())
	} else {
		None
	};
	let create = {
		let session = session.clone();
		move || {
			let wanted = name.get_untracked().trim().to_owned();
			let length = wanted.chars().count();
			if step.get_untracked() != Step::Asking || !(1..=MAX_NAME).contains(&length) {
				return;
			}
			step.set(Step::Sending);
			problem.set(None);
			let (session, made) = (session.clone(), made.clone());
			let level = level.get_untracked();
			tasks::spawn(async move {
				// Sent once: a second try after a lost reply would leave a
				// token nobody has seen.
				let result = session
					.request_once(session.generation(), |client, token| async move {
						client.agent_token_create(&token, &wanted, level).await
					})
					.await;
				if step.try_get_untracked().is_none() {
					return;
				}
				match result {
					Ok(created) => {
						name.set(String::new());
						step.set(Step::Made(created.token));
						made();
					}
					Err(error) => {
						step.set(Step::Asking);
						problem.set(Some(
							if exception(&error) == Some(ServerException::Validation) {
								En.access_token_limit()
							} else {
								En.access_token_failed()
							},
						));
					}
				}
			});
		}
	};
	let input = TextInput()
		.autocomplete("off")
		.placeholder(En.access_token_name_hint())
		.value(typed)
		.on_change(move |value| name.set(value.to_owned()));
	let chosen = level.get();
	let options = LEVELS.into_iter().map(|(option, label, detail)| {
		calm_forms::choice_detail(label, detail, option == chosen).on_press(move || level.set(option))
	});
	view.child(entry_form::field(
		En.access_token_name(),
		calm_forms::submits(input, create.clone()),
		None,
		11,
	))
	.child(calm_forms::radio_group(En.access_token_level(), "gap-1", options))
	.children(problem.get().map(|message| {
		Alert(message)
			.class("text-sm")
			.class(crate::theme::TEXT_OVERSPENT_PEN)
	}))
	.child(calm::primary_with_reason(
		SketchPrimary(if sending {
			En.access_token_creating()
		} else {
			En.access_token_create()
		})
		.on_press(create),
		if sending {
			Some(En.access_token_creating().to_owned())
		} else {
			missing
		},
	))
	.child(
		calm::action(En.access_token_cancel())
			.class("self-start")
			.on_press(move || {
				if step.get_untracked() == Step::Asking {
					problem.set(None);
					step.set(Step::Closed);
				}
			}),
	)
}
