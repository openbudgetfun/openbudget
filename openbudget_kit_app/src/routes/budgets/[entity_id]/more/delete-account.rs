//! Deleting the account: what goes, one confirmation, and the server's
//! answer in plain words.
//!
//! The server refuses while an OpenBudget Plus subscription renews, and
//! the page says so. On success this device forgets the sign-in and opens
//! the sign-in page; the server has already ended every session.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_api::AccountDeletionRefusal;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::account::AccountSettings;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::navigation;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::GUTTER;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct DeleteAccount {
	pub entity_id: String,
}

impl DeleteAccount {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
		}
	}
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Stage {
	#[default]
	Reading,
	Confirming,
	Deleting,
	Refused(&'static str),
}

#[component]
pub fn Page(route: &DeleteAccount, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let stage = remember_keyed(&(&route.entity_id, generation, "delete-account"), Stage::default);

	let back = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		calm::back_action(En.account_life_settings_title()).on_press(move || {
			navigation::return_to(&navigation, AccountSettings::new(entity_id.clone()))
		})
	};
	let point = |text: &str| {
		View()
			.role(Role::ListItem)
			.class("flex-row gap-2")
			.child(Text("•").aria_hidden(true).class("text-base"))
			.child(Text(text.to_owned()).class("min-w-0 flex-1 text-base"))
	};
	let deleted = View()
		.class("w-full gap-2")
		.child(calm::section_heading(En.account_life_what_is_deleted_title()))
		.child(
			View()
				.role(Role::List)
				.aria_label(En.account_life_what_is_deleted_title())
				.class("w-full gap-2")
				.child(point(En.account_life_what_is_deleted_plans()))
				.child(point(En.account_life_what_is_deleted_shared()))
				.child(point(En.account_life_what_is_deleted_links()))
				.child(point(En.account_life_what_is_deleted_profile())),
		);

	let current = stage.get();
	let delete = {
		let session = session.clone();
		let navigation = navigation.clone();
		move || {
			if stage.get_untracked() == Stage::Deleting {
				return;
			}
			stage.set(Stage::Deleting);
			let session = session.clone();
			let navigation = navigation.clone();
			tasks::spawn(async move {
				let result = session
					.request(|client, token| async move { client.delete_my_account(&token).await })
					.await;
				if session.generation() != generation {
					return;
				}
				match result {
					Ok(()) => session.forget_deleted_account(navigation).await,
					Err(error) => {
						let message = match error {
							SessionError::Request(error)
								if AccountDeletionRefusal::of(&error)
									== AccountDeletionRefusal::SubscriptionRenews =>
							{
								En.account_life_subscription_active()
							}
							_ => En.account_life_delete_failed(),
						};
						stage.try_set(Stage::Refused(message));
					}
				}
			});
		}
	};
	let action = match current {
		Stage::Confirming | Stage::Deleting => {
			let keep = stage;
			let waiting = (current == Stage::Deleting).then_some(En.account_life_deleting());
			View()
				.role(Role::Group)
				.aria_label(En.account_life_confirm_title())
				.class("w-full gap-3 rounded-lg p-3")
				.class(crate::theme::BG_MIST)
				.child(Text(En.account_life_confirm_title()).class("text-lg font-semibold"))
				.child(Text(En.account_life_confirm_body()).class("text-base"))
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-3")
						.child(
							SketchPrimary(En.account_life_confirm_button())
								.class("min-[600px]:w-auto")
								.unavailable(waiting)
								.on_press(delete),
						)
						.child(
							calm::action(En.account_life_cancel())
								.unavailable(waiting)
								.on_press(move || keep.set(Stage::Reading)),
						),
				)
				.children(waiting.map(calm::status))
		}
		Stage::Reading | Stage::Refused(_) => {
			SketchButton(En.account_life_delete_button())
				.class("self-start min-[600px]:w-auto")
				.on_press(move || stage.set(Stage::Confirming))
		}
	};
	let refused = match current {
		Stage::Refused(message) => Some(Alert(message).class("text-base")),
		_ => None,
	};

	View().class("h-full w-full").child(
		ScrollView().class("h-full w-full shrink-0").child(
			calm::column("max-w-[44rem]")
				.class("gap-6 pb-6")
				.child(
					View()
						.class("w-full gap-1.5")
						.child(back.class("self-start"))
						.child(calm::title(En.account_life_delete_title())),
				)
				.child(
					Text(En.account_life_delete_notice())
						.class("text-lg font-semibold")
						.class(crate::theme::TEXT_OVERSPENT_PEN),
				)
				.child(deleted)
				.child(Text(En.account_life_export_first()).class("text-base"))
				.child(
					Text(En.account_life_subscription_hint())
						.class("text-base")
						.class(crate::theme::TEXT_INK_2),
				)
				.children(refused)
				.child(action),
		),
	)
}
