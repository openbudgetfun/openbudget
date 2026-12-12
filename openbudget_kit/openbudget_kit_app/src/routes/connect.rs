//! Connecting an outside AI app, such as Claude, ChatGPT or Gemini, to this
//! account. The app sends the browser here with a request handle; the person
//! signs in if they need to, sees which app is asking and where it goes back
//! to, picks how much it may do, and is sent back to the app.
//!
//! Nothing is connected until "Connect" is pressed, and the level shown first
//! is the one the app asked for, capped at suggestions: full control is
//! always a deliberate choice.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::ink::tone_class;
use openbudget_serverpod_client::AgentAccessLevel;
use openbudget_serverpod_client::AgentOAuthConsent;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::HandButton;
use crate::routes::Home;
use crate::routes::Navigation;
use crate::routes::index::brand_mark;
use crate::routes::index::entry_page;
use crate::routes::index::entry_title;
use crate::services::session;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::BODY;
use crate::theme::INK_2;
use crate::theme::LARGE_LEADING;
use crate::theme::OPENBUDGET;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Connect {
	/// The request handle the app's sign-in link carries.
	pub request: Option<String>,
}

/// Said when the link is unknown, used or more than 15 minutes old.
pub(crate) const STALE: &str = "This connection link has expired or was already used. Go back to \
                                the app you were connecting and start again.";

#[derive(Clone, Debug, PartialEq)]
enum Consent {
	Loading,
	Stale,
	Failed,
	Ready(AgentOAuthConsent),
	/// The decision is made and the browser is on its way back.
	Leaving {
		connected: bool,
		name: String,
	},
}

/// What each level lets the app do, in the order offered.
pub(crate) const LEVELS: [(AgentAccessLevel, &str, &str); 3] = [
	(
		AgentAccessLevel::Read,
		"Read only",
		"It can read your budgets, envelopes, accounts and transactions. It cannot change anything.",
	),
	(
		AgentAccessLevel::Propose,
		"Suggest changes",
		"It can also suggest changes. Nothing changes until you apply them in OpenBudget.",
	),
	(
		AgentAccessLevel::Write,
		"Full control",
		"It can also add, edit and delete transactions, envelopes and accounts for you.",
	),
];

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};
	let handle = match navigation.current() {
		crate::routes::Route::Connect(Connect {
			request: Some(handle),
		}) if !handle.is_empty() => handle,
		_ => return stale_page(navigation),
	};
	if !session.is_signed_in() {
		return crate::routes::login::in_place(navigation);
	}

	let generation = session.generation();
	let key = format!("{generation}:{handle}");
	let state = remember_keyed(&key, || Consent::Loading);
	let level = remember_keyed(&key, || None::<AgentAccessLevel>);
	let busy = remember_keyed(&key, || false);
	let _started = {
		let session = session.clone();
		let handle = handle.clone();
		remember_keyed(&key, move || {
			load(session, handle, state);
			true
		})
	};

	let intro = View()
		.class("gap-2 md:gap-4")
		.child(
			View()
				.class("flex-row items-center gap-3")
				.child(brand_mark("size-9 md:size-12 lg:size-14"))
				.child(
					entry_title("Connect an AI app")
						.class("min-w-0 flex-1 text-3xl md:text-4xl lg:text-5xl")
						.class(LARGE_LEADING),
				),
		)
		.child(
			Text(
				"Use OpenBudget from the AI app you already pay for. You choose what it may do, \
				 and you can disconnect it at any time under More.",
			)
			.class("text-base md:text-lg"),
		);

	let main = match state.get() {
		Consent::Loading => calm::status("Reading the connection request…"),
		Consent::Stale => Alert(STALE).class("text-base"),
		Consent::Failed => {
			let session = session.clone();
			let handle = handle.clone();
			calm::error_retry("Could not read the connection request.", move || {
				load(session.clone(), handle.clone(), state)
			})
		}
		Consent::Leaving { connected, name } => Status(if connected {
			format!("Connected. Taking you back to {name}…")
		} else {
			format!("Not connected. Taking you back to {name}…")
		})
		.class("text-base"),
		Consent::Ready(consent) => {
			let chosen = level.get().unwrap_or(consent.suggested_level);
			form(
				&session,
				&handle,
				&consent,
				chosen,
				level,
				busy.get(),
				busy,
				state,
			)
		}
	};

	entry_page(intro, main, None)
}

/// The app, where it goes back to, the three levels and the two answers.
#[allow(clippy::too_many_arguments)]
fn form(
	session: &Session,
	handle: &str,
	consent: &AgentOAuthConsent,
	chosen: AgentAccessLevel,
	level: RwSignal<Option<AgentAccessLevel>>,
	is_busy: bool,
	busy: RwSignal<bool>,
	state: RwSignal<Consent>,
) -> Element {
	let destination = if consent.loopback_only {
		"It returns to a program on this computer, such as Claude Code or Gemini CLI.".to_owned()
	} else {
		format!("It returns to {}.", consent.redirect_host)
	};
	let options = LEVELS.iter().map(|(value, label, detail)| {
		let value = *value;
		calm_forms::choice_detail(label, detail, value == chosen)
			.on_press(move || level.set(Some(value)))
	});
	let decide = |approve: bool| {
		let session = session.clone();
		let handle = handle.to_owned();
		let name = consent.client_name.clone();
		move || {
			decide(
				session.clone(),
				handle.clone(),
				name.clone(),
				approve,
				chosen,
				busy,
				state,
			)
		}
	};

	View()
		.class("gap-5")
		.child(
			View()
				.class("gap-1")
				.child(calm::section_heading(&format!(
					"{} wants to connect",
					consent.client_name
				)))
				.child(Text(destination).class("text-base"))
				.child(
					Text(
						"Only connect an app you started connecting yourself just now. The name \
						 above is the one the app gave itself.",
					)
					.class("text-sm")
					.class(tone_class("text", INK_2)),
				),
		)
		.child(calm_forms::radio_group("What it may do", "gap-1", options))
		.child(
			View()
				.class("gap-2 lg:flex-row lg:flex-wrap lg:items-center lg:gap-4")
				.child(
					HandButton::builder()
						.label(if is_busy { "Connecting…" } else { "Connect" })
						.theme(OPENBUDGET)
						.variant(ButtonVariant::Primary)
						.disabled(is_busy)
						.class(format!("{BODY} min-h-11 w-full lg:w-auto lg:px-10"))
						.on_press(decide(true))
						.build()
						.test_id("primary-action"),
				)
				.child(
					HandButton::builder()
						.label("Don't connect")
						.theme(OPENBUDGET)
						.variant(ButtonVariant::Secondary)
						.disabled(is_busy)
						.class(format!("{BODY} min-h-11 w-full lg:w-auto lg:px-8"))
						.on_press(decide(false))
						.build(),
				),
		)
		.child(
			Text(
				"Answers from AI apps are guidance, not regulated financial advice. Check \
				 anything important before you act on it.",
			)
			.class("text-sm")
			.class(tone_class("text", INK_2)),
		)
}

fn load(session: Session, handle: String, state: RwSignal<Consent>) {
	state.set(Consent::Loading);
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let handle = handle.clone();
				async move { client.agent_oauth_request(&token, &handle).await }
			})
			.await;
		if state.try_get_untracked().is_none() {
			return;
		}
		state.set(match result {
			Ok(consent) => Consent::Ready(consent),
			Err(error) if refused(&error) => Consent::Stale,
			Err(_) => Consent::Failed,
		});
	});
}

fn decide(
	session: Session,
	handle: String,
	name: String,
	approve: bool,
	level: AgentAccessLevel,
	busy: RwSignal<bool>,
	state: RwSignal<Consent>,
) {
	if busy.get_untracked() {
		return;
	}
	busy.set(true);
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let handle = handle.clone();
				async move {
					if approve {
						client.agent_oauth_approve(&token, &handle, level).await
					} else {
						client.agent_oauth_deny(&token, &handle).await
					}
				}
			})
			.await;
		if busy.try_get_untracked().is_none() {
			return;
		}
		busy.set(false);
		match result {
			Ok(decision) => {
				state.set(Consent::Leaving {
					connected: approve,
					name,
				});
				let _ = crate::receipt_entry::open_link(&decision.redirect_url).await;
			}
			Err(error) if refused(&error) => state.set(Consent::Stale),
			Err(_) => state.set(Consent::Failed),
		}
	});
}

/// Whether the server turned the request down, rather than not answering.
fn refused(error: &session::SessionError) -> bool {
	matches!(
		error,
		session::SessionError::Request(openbudget_serverpod_client::Error::Server { status, .. })
			if *status < 500 && *status != 401
	)
}

/// A connect link with no request in it.
fn stale_page(navigation: &Navigation) -> Element {
	let intro = View()
		.class("gap-2")
		.child(calm::back(navigation, "Home", Home))
		.child(entry_title("Connect an AI app").class("text-3xl md:text-4xl"));
	entry_page(
		intro,
		Alert(STALE).role(Role::Alert).class("text-base"),
		None,
	)
}
