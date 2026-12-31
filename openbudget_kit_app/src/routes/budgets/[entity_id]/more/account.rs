//! Account settings: who is signed in, exporting every budget the account
//! owns, and the way to delete the account.
//!
//! The password is changed through the emailed-code flow the sign-in pages
//! use. The export is built by the server for each request from a
//! short-lived link: the web build downloads it, and a native build opens
//! it in the browser to save.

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
use crate::components::sketch::sticker;
use crate::navigation;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::ResetPassword;
use crate::routes::Route as AppRoute;
use crate::services::session;
use crate::services::tasks;
use crate::theme::GUTTER;
use leptoskit_skribble::ink::tone_class;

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

	// The sidebar can open this page from anywhere in the budget. On the
	// web the router knows its history depth but does not expose the route.
	let from_budget = match navigation.previous() {
		Some(AppRoute::More(_) | AppRoute::DeleteAccount(_) | AppRoute::AccountSettings(_)) => {
			false
		}
		Some(from) => navigation::entity_id(&from).as_ref() == Some(&route.entity_id),
		None => navigation.can_go_back() && !navigation::phone_width(),
	};
	let more = More {
		entity_id: route.entity_id.clone(),
	};
	let back = if from_budget {
		let navigation = navigation.clone();
		calm::back_action("Budget").on_press(move || {
			if !navigation.back() {
				navigation.replace(more.clone());
			}
		})
	} else {
		calm::back(navigation, "More", more)
	};
	let header = View()
		.class("w-full gap-1.5")
		.child(back.class("self-start"))
		.child(calm::title(En.account_life_settings_title()));

	// Each part is its own drawn card; a wide screen puts them in two
	// columns, the data card beside password and deletion.
	let wide = navigation::full_sidebar_width();
	let password = card(crate::theme::SKY, 71, password(navigation));
	let security = card(
		crate::theme::MINT,
		74,
		crate::components::account_security::panel(&session),
	);
	let data = card(
		crate::theme::MINT,
		72,
		export_section(&session, route, navigation, export),
	);
	let delete = delete_section(&session, route, navigation);
	let parts = if wide {
		View()
			.class("w-full flex-row items-start gap-6")
			.child(
				View()
					.class("min-w-0 flex-1 basis-0 gap-6")
					.child(password)
					.child(security)
					.child(delete),
			)
			.child(View().class("min-w-0 flex-1 basis-0").child(data))
	} else {
		View().class("w-full gap-6").child(password).child(security).child(data).child(delete)
	};
	View().class("h-full w-full").child(
		ScrollView().class("h-full w-full shrink-0").child(
			calm::column(if wide { "max-w-[64rem]" } else { "max-w-[44rem]" })
				.class("gap-8 pb-6")
				.child(header)
				.child(identity(&session, &route.entity_id))
				.child(parts),
		),
	)
}

/// A part of the page on its own drawn card in `hue`.
fn card(hue: crate::theme::Hue, seed: i64, content: Element) -> Element {
	crate::components::sketch::long_sticker(hue, seed, View().class("w-full p-5").child(content))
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

#[cfg(test)]
thread_local! {
	/// Whether tests answer the member read that names who is signed in
	/// after a reload, when the session no longer holds the typed email.
	pub(crate) static READS_MEMBERS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn reads_members() -> bool {
	#[cfg(test)]
	{
		READS_MEMBERS.with(std::cell::Cell::get)
	}
	#[cfg(not(test))]
	{
		true
	}
}

/// The signed-in email: the one typed at sign-in, or after a reload the
/// server's name for "you" among this budget's members.
fn signed_in_email(session: &session::Session, entity_id: &str) -> Option<String> {
	if let Some(email) = session.email().filter(|email| !email.is_empty()) {
		return Some(email);
	}
	let known = remember_keyed(
		&(session.generation(), entity_id, "account-email"),
		|| None::<String>,
	);
	let _asked = remember_keyed(&(session.generation(), entity_id, "account-email-read"), || {
		if reads_members() {
			let session = session.clone();
			let entity_id = entity_id.to_owned();
			tasks::spawn(async move {
				let members = session
					.request(move |client, token| {
						let entity_id = entity_id.clone();
						async move { client.entity_members(&token, &entity_id).await }
					})
					.await;
				if let Ok(members) = members
					&& let Some(label) = members
						.into_iter()
						.find(|member| member.is_you)
						.and_then(|member| member.label)
				{
					let _ = known.try_set(Some(label));
				}
			});
		}
		true
	});
	known.get()
}

/// Who is signed in, on a grape sticker with the email's first letter as a
/// monogram.
fn identity(session: &session::Session, entity_id: &str) -> Element {
	let email = signed_in_email(session, entity_id).unwrap_or_default();
	let initial = email
		.chars()
		.next()
		.map(|c| c.to_uppercase().to_string())
		.unwrap_or_else(|| "·".to_owned());
	let (heading, label) = if email.is_empty() {
		(
			En.account_life_signed_in(),
			En.account_life_signed_in().to_owned(),
		)
	} else {
		let heading = En.account_life_signed_in_as();
		(heading, format!("{heading}: {email}"))
	};
	let (fill, ink) = crate::theme::SUN.badge();
	let face = View()
		.role(Role::Group)
		.aria_label(label)
		.class("w-full flex-row items-center gap-4 px-4 py-4")
		.child(
			View()
				.aria_hidden(true)
				.class("h-14 w-14 shrink-0 items-center justify-center rounded-xl")
				.class(tone_class("bg", fill))
				.child(
					Text(initial)
						.class(crate::theme::FIGURES)
						.class("text-2xl")
						.class(tone_class("text", ink)),
				),
		)
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				.child(
					Text(heading)
						.class("text-sm font-semibold")
						.class(crate::theme::TEXT_INK_2),
				)
				.children((!email.is_empty()).then(|| Text(email).class("w-full text-lg font-bold"))),
		);
	sticker(crate::theme::GRAPE, 41, face)
}

fn password(navigation: &Navigation) -> Element {
	let navigation = navigation.clone();
	section(En.account_life_password_title())
		.child(note(En.account_life_password_body()))
		.child(
			SketchButton(En.account_life_change_password())
				.class("self-start min-[600px]:w-auto")
				.on_press(move || navigation.navigate(ResetPassword)),
		)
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
		return card(
			crate::theme::CORAL,
			73,
			section(En.account_life_delete_title())
				.child(note(En.account_life_delete_support_note()))
				.child(crate::components::account_deletion::request(session)),
		);
	}
	let open = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		move || navigation.navigate(DeleteAccount::new(entity_id.clone()))
	};
	let face = View()
		.role(Role::Group)
		.aria_label(En.account_life_delete_title().to_owned())
		.class("w-full gap-2 px-4 py-4")
		.child(
			Text(En.account_life_delete_title())
				.class("text-lg font-bold")
				.class(crate::theme::TEXT_OVERSPENT_PEN),
		)
		.child(note(En.account_life_delete_body()))
		.child(note(En.account_life_delete_next()))
		.child(
			SketchButton(En.account_life_delete_title())
				.class("self-start min-[600px]:w-auto")
				.on_press(open),
		);
	sticker(crate::theme::CORAL, 43, face)
}
