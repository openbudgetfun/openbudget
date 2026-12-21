//! Account settings: who is signed in, exporting every budget the account
//! owns, and the way to delete the account.
//!
//! Profile, login method and two-step changes are shown as unavailable, as
//! the earlier app showed them. The export is built by the server for each
//! request from a short-lived link: the web build downloads it, and a
//! native build opens it in the browser to save.

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::delete_account::DeleteAccount;
use super::index::More;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::sketch::SketchButton;
use crate::components::sketch::labeled_editor;
use crate::navigation;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::session;
use crate::services::tasks;
use crate::theme::GUTTER;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct AccountSettings {
	pub entity_id: String,
}

impl AccountSettings {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
		}
	}
}

/// Where the export stands.
#[derive(Clone, Copy, Default, PartialEq)]
enum Export {
	#[default]
	Idle,
	Preparing,
	/// Handed over; the message says where it went.
	Handed(&'static str),
	Failed(&'static str),
}

/// Whether this build opens the export in a browser rather than downloading
/// it in place.
const OPENS_IN_BROWSER: bool = !cfg!(all(target_arch = "wasm32", feature = "web"));

#[component]
pub fn Page(route: &AccountSettings, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let export = remember_keyed(&(&route.entity_id, generation, "account-export"), Export::default);

	let back = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		calm::back_action("More").on_press(move || {
			navigation::return_to(
				&navigation,
				More {
					entity_id: entity_id.clone(),
				},
			)
		})
	};
	let header = View()
		.class("w-full gap-1.5")
		.child(back.class("self-start"))
		.child(calm::title(En.account_life_settings_title()))
		.child(
			Text(En.account_life_read_only_notice())
				.class("max-w-2xl text-base")
				.class(crate::theme::TEXT_INK_2),
		);

	View().class("h-full w-full").child(
		ScrollView().class("h-full w-full shrink-0").child(
			calm::column("max-w-[44rem]")
				.class("gap-8 pb-6")
				.child(header)
				.child(profile(&session))
				.child(login_methods())
				.child(two_step())
				.child(export_section(&session, route, navigation, export))
				.child(delete_section(&session, route, navigation)),
		),
	)
}

fn section(title: &str) -> Element {
	View()
		.role(Role::Group)
		.aria_label(title.to_owned())
		.class("w-full gap-3")
		.child(calm::section_heading(title))
}

fn note(text: &str) -> Element {
	Text(text.to_owned())
		.class("text-base")
		.class(crate::theme::TEXT_INK_2)
}

fn profile(session: &session::Session) -> Element {
	let unavailable = Some(En.account_life_unavailable());
	let first_name = TextInput()
		.keyboard(Keyboard::Text)
		.value(String::new())
		.placeholder(En.account_life_unavailable())
		.unavailable(unavailable);
	section(En.account_life_profile_title())
		.children(session.email().map(|email| {
			View()
				.class("gap-0.5")
				.aria_label(format!("{}: {email}", En.account_life_signed_in_as()))
				.child(Text(En.account_life_signed_in_as()).class("text-sm font-semibold"))
				.child(Text(email).class("text-base"))
		}))
		.child(labeled_editor(En.account_life_first_name(), first_name, 23))
		.child(
			SketchButton(En.account_life_save_unavailable())
				.class("self-start min-[600px]:w-auto")
				.unavailable(unavailable),
		)
}

fn login_methods() -> Element {
	section(En.account_life_login_methods_title())
		.child(Text(En.account_life_email_password()).class("text-base font-semibold"))
		.child(
			SketchButton(En.account_life_change_email_password())
				.class("self-start min-[600px]:w-auto")
				.unavailable(Some(En.account_life_unavailable())),
		)
		.child(note(En.account_life_providers_unavailable()))
}

fn two_step() -> Element {
	section(En.account_life_two_step_title())
		.child(note(En.account_life_two_step_body()))
		.child(
			SketchButton(En.account_life_set_up())
				.class("self-start min-[600px]:w-auto")
				.unavailable(Some(En.account_life_currently_unavailable())),
		)
		.child(note(En.account_life_currently_unavailable()))
}

fn export_section(
	session: &session::Session,
	route: &AccountSettings,
	navigation: &Navigation,
	export: RwSignal<Export>,
) -> Element {
	let state = export.get();
	let start = {
		let session = session.clone();
		let navigation = navigation.clone();
		let here: AppRoute = route.clone().into();
		let generation = session.generation();
		move || {
			if export.get_untracked() == Export::Preparing {
				return;
			}
			export.set(Export::Preparing);
			let session = session.clone();
			let navigation = navigation.clone();
			let here = here.clone();
			tasks::spawn(async move {
				let link = session
					.request(|client, token| async move { client.create_account_export_link(&token).await })
					.await;
				let outcome = match link {
					Err(_) => Export::Failed(En.account_life_export_failed()),
					Ok(url) => {
						match crate::receipt_entry::open_link(&url).await {
							Ok(()) if OPENS_IN_BROWSER => Export::Handed(En.account_life_export_opened()),
							Ok(()) => Export::Handed(En.account_life_export_downloading()),
							Err(()) => Export::Failed(En.account_life_export_cannot_save()),
						}
					}
				};
				if session.generation() == generation && navigation.current() == here {
					export.try_set(outcome);
				}
			});
		}
	};
	let busy = (state == Export::Preparing).then_some(En.account_life_export_preparing());
	let message = match state {
		Export::Idle => None,
		Export::Preparing => Some(calm::status(En.account_life_export_preparing())),
		Export::Handed(message) => Some(Status(message).class("text-base")),
		Export::Failed(message) => Some(Alert(message).class("text-base")),
	};
	section(En.account_life_export_title())
		.child(note(En.account_life_export_body()))
		.child(note(En.account_life_export_files()))
		.child(
			SketchButton(En.account_life_export_button())
				.class("self-start min-[600px]:w-auto")
				.unavailable(busy)
				.on_press(start),
		)
		.children(message)
}

/// Where the server lets people delete their own account, the way to its
/// page; elsewhere the request to support.
fn delete_section(session: &session::Session, route: &AccountSettings, navigation: &Navigation) -> Element {
	if !session.self_serve_deletion() {
		return section(En.account_life_delete_title())
			.child(crate::components::account_deletion::request(session));
	}
	let open = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		move || navigation.navigate(DeleteAccount::new(entity_id.clone()))
	};
	section(En.account_life_delete_title())
		.child(note(En.account_life_delete_body()))
		.child(note(En.account_life_delete_next()))
		.child(
			Pressable(En.account_life_delete_title())
				.class("self-start min-h-11 min-w-11 justify-center rounded-lg px-2")
				.class(crate::theme::HOVER_BG_MIST)
				.child(
					Text(En.account_life_delete_title())
						.class("text-base font-semibold")
						.class(crate::theme::TEXT_OVERSPENT_PEN),
				)
				.on_press(open),
		)
}
