//! Joining a budget someone shared. The invite link carries a single-use
//! token; the person signs in or creates an account if they need to, sees
//! which budget it is, who invited them and what they will be able to do,
//! and joins only when they press Join.
//!
//! A notification of an invitation opens it by its id instead, which the
//! server answers only for the person it was sent to.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use openbudget_api::EntityInvitePreview;

use crate::components::calm;
use crate::components::people::role_detail;
use crate::components::people::role_name;
use crate::components::sketch::HandButton;
use crate::routes::Home;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::index::branded_title;
use crate::routes::index::entry_page;
use crate::routes::index::entry_title;
use crate::services::session;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::BODY;
use crate::theme::OPENBUDGET;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Join {
	/// The invite token the link carries.
	pub invite: Option<String>,
	/// The invite's id, from a notification.
	pub id: Option<String>,
}

/// How the screen names its invite to the server.
#[derive(Clone, Debug, PartialEq)]
enum Named {
	Token(String),
	Id(String),
}

impl Named {
	fn from(route: Join) -> Option<Self> {
		let given = |text: Option<String>| text.filter(|text| !text.is_empty());
		given(route.invite)
			.map(Self::Token)
			.or_else(|| given(route.id).map(Self::Id))
	}
}

/// Said when the invite is unknown, used, revoked or expired.
pub(crate) const STALE: &str = "This invite has expired, was cancelled or was already used. Ask \
                                the person who shared the budget to send a new one.";

/// Said when the invite was sent to another email address.
pub(crate) const OTHER_ACCOUNT: &str = "This invite was sent to a different email address. Sign \
                                        in with that address to join, or ask for a new invite.";

#[derive(Clone, Debug, PartialEq)]
enum Invite {
	Loading,
	Stale,
	OtherAccount,
	Failed,
	Ready(EntityInvitePreview),
}

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};
	let named = match navigation.current() {
		crate::routes::Route::Join(route) => Named::from(route),
		_ => None,
	};
	let Some(named) = named else {
		return stale_page(navigation);
	};
	if !session.is_signed_in() {
		return crate::routes::login::in_place(navigation);
	}

	let generation = session.generation();
	let key = format!("{generation}:join:{named:?}");
	let state = remember_keyed(&key, || Invite::Loading);
	let busy = remember_keyed(&key, || false);
	let _started = {
		let session = session.clone();
		let named = named.clone();
		remember_keyed(&key, move || {
			load(session, named, state);
			true
		})
	};

	let intro = View()
		.class("gap-2 md:gap-4")
		.child(branded_title(None, "Join a budget", "lg:text-5xl"))
		.child(
			Text(
				"Someone shared a budget with you. Nothing is shared from your own budgets, and \
				 you can leave at any time under Settings.",
			)
			.class("text-base md:text-lg"),
		);

	let main = match state.get() {
		Invite::Loading => calm::status("Reading the invite…"),
		Invite::Stale => Alert(STALE).class("text-base"),
		Invite::OtherAccount => Alert(OTHER_ACCOUNT).class("text-base"),
		Invite::Failed => {
			let session = session.clone();
			let named = named.clone();
			calm::error_retry("Could not read the invite.", move || {
				load(session.clone(), named.clone(), state)
			})
		}
		Invite::Ready(preview) => form(navigation, &session, &named, &preview, busy, state),
	};

	entry_page(intro, main, None)
}

fn form(
	navigation: &Navigation,
	session: &Session,
	named: &Named,
	preview: &EntityInvitePreview,
	busy: RwSignal<bool>,
	state: RwSignal<Invite>,
) -> Element {
	let who = preview
		.invited_by
		.clone()
		.unwrap_or_else(|| "Someone".to_owned());
	let heading = format!("{who} invited you to {}", preview.entity_name);
	let is_busy = busy.get();
	let join = {
		let navigation = navigation.clone();
		let session = session.clone();
		let named = named.clone();
		move || {
			accept(
				navigation.clone(),
				session.clone(),
				named.clone(),
				busy,
				state,
			)
		}
	};
	let decline = {
		let navigation = navigation.clone();
		let from_app = matches!(named, Named::Id(_));
		move || {
			// Back to the notifications it was opened from.
			if !(from_app && navigation.back()) {
				navigation.replace(Home);
			}
		}
	};
	if preview.already_member {
		return View()
			.class("gap-4")
			.child(calm::section_heading(&heading))
			.child(
				Text(format!(
					"You already have access to {}. Your role there stays as it is.",
					preview.entity_name
				))
				.class("text-base"),
			)
			.child(
				HandButton::builder()
					.label("Open the budget")
					.theme(OPENBUDGET)
					.variant(ButtonVariant::Primary)
					.class(format!("{BODY} min-h-11 w-full md:w-auto md:px-10"))
					.on_press(join)
					.build()
					.test_id("primary-action"),
			);
	}
	View()
		.class("gap-5")
		.child(
			View()
				.class("gap-1")
				.child(calm::section_heading(&heading))
				.child(
					Text(format!(
						"You will join as {}. {}",
						role_name(preview.role).to_lowercase(),
						role_detail(preview.role)
					))
					.class("text-base"),
				)
				.child(
					Text(
						"Only join a budget from someone you know. The budget's name is the one \
						 they gave it.",
					)
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2),
				),
		)
		.child(
			View()
				.class("gap-2 md:flex-row md:items-center md:gap-4")
				.child(
					HandButton::builder()
						.label(if is_busy { "Joining…" } else { "Join" })
						.theme(OPENBUDGET)
						.variant(ButtonVariant::Primary)
						.disabled(is_busy)
						.class(format!("{BODY} min-h-11 w-full md:w-auto md:px-10"))
						.on_press(join)
						.build()
						.test_id("primary-action"),
				)
				.child(
					HandButton::builder()
						.label("Not now")
						.theme(OPENBUDGET)
						.variant(ButtonVariant::Secondary)
						.disabled(is_busy)
						.class(format!("{BODY} min-h-11 w-full md:w-auto md:px-8"))
						.on_press(decline)
						.build(),
				),
		)
}

fn load(session: Session, named: Named, state: RwSignal<Invite>) {
	state.set(Invite::Loading);
	tasks::spawn(async move {
		let result = session
			.request(|client, auth| {
				let named = named.clone();
				async move {
					match named {
						Named::Token(token) => client.preview_invite(&auth, &token).await,
						Named::Id(id) => client.preview_invite_by_id(&auth, &id).await,
					}
				}
			})
			.await;
		if state.try_get_untracked().is_none() {
			return;
		}
		state.set(match result {
			Ok(preview) => Invite::Ready(preview),
			Err(error) => refusal(&error).unwrap_or(Invite::Failed),
		});
	});
}

fn accept(
	navigation: Navigation,
	session: Session,
	named: Named,
	busy: RwSignal<bool>,
	state: RwSignal<Invite>,
) {
	if busy.get_untracked() {
		return;
	}
	busy.set(true);
	tasks::spawn(async move {
		let result = session
			.request(|client, auth| {
				let named = named.clone();
				async move {
					match named {
						Named::Token(token) => client.accept_invite(&auth, &token).await,
						Named::Id(id) => client.accept_invite_by_id(&auth, &id).await,
					}
				}
			})
			.await;
		if busy.try_get_untracked().is_none() {
			return;
		}
		busy.set(false);
		match result {
			Ok(entity) => match entity.id {
				Some(id) => navigation.replace(Plan::new(id)),
				None => state.set(Invite::Failed),
			},
			Err(error) => state.set(refusal(&error).unwrap_or(Invite::Failed)),
		}
	});
}

/// What the server's refusal means here, or None when it did not answer.
fn refusal(error: &session::SessionError) -> Option<Invite> {
	use openbudget_api::Error;
	use openbudget_api::ServerException;
	match error {
		session::SessionError::Request(Error::Server {
			exception: Some(ServerException::Forbidden),
			..
		}) => Some(Invite::OtherAccount),
		session::SessionError::Request(Error::Server { status, .. })
			if *status < 500 && *status != 401 =>
		{
			Some(Invite::Stale)
		}
		_ => None,
	}
}

/// A join link with no invite in it.
fn stale_page(navigation: &Navigation) -> Element {
	let intro = View()
		.class("gap-2")
		.child(calm::back(navigation, "Home", Home))
		.child(entry_title("Join a budget").class("text-3xl md:text-4xl"));
	entry_page(
		intro,
		Alert(STALE).role(Role::Alert).class("text-base"),
		None,
	)
}
