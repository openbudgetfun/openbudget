//! Monzo's own address in the app.
//!
//! Opened as it is, it shows the steps for connecting Monzo, for the budget
//! the person has or the one they choose, so a guide can link to it.
//!
//! Monzo also sends the browser here after a sign-in, with a code and the
//! `state` it was given. The signed-in person hands both to the server,
//! which only takes them from whoever started it. Both leave the address as
//! soon as they are spent, whether or not the server took them.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::budget_picker;
use crate::components::calm;
use crate::components::sketch::SketchPrimary;
use crate::remember_keyed;
use crate::routes::Accounts;
use crate::routes::Navigation;
use crate::routes::index::branded_title;
use crate::routes::index::entry_page;
use crate::services::session;
use crate::services::session::Session;
use crate::services::tasks;

#[derive(Route, Clone, Default, PartialEq)]
pub struct ConnectMonzo {
	pub code: Option<String>,
	pub state: Option<String>,
}

/// Leaves out both, so that printing a route never gives away a sign-in.
impl std::fmt::Debug for ConnectMonzo {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("ConnectMonzo").finish_non_exhaustive()
	}
}

impl ConnectMonzo {
	/// Back from a sign-in that came to nothing, with none of it left. A
	/// `state` alone says that Monzo did not give a code, so this stays what
	/// the page shows when it is opened again.
	fn ended() -> Self {
		Self {
			code: None,
			state: Some("ended".into()),
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Finish {
	Busy,
	/// The server was not reached, so it can be tried again.
	Failed,
}

#[component]
pub fn Page(route: &ConnectMonzo, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};
	let given = |part: &Option<String>| part.clone().filter(|part| !part.is_empty());
	let back = match (given(&route.code), given(&route.state)) {
		(None, None) => None,
		(Some(code), Some(state)) => Some((code, state)),
		_ => {
			return page(
				navigation,
				Alert(En.monzo_return_stale()).class("text-base"),
				true,
			);
		}
	};
	if !session.is_signed_in() {
		return crate::routes::login::in_place(navigation);
	}
	let Some((code, state)) = back else {
		return budget_picker::page(session, navigation, true);
	};
	let key = (session.generation(), &code, &state);
	let shown = remember_keyed(&key, || Finish::Busy);
	let run = {
		let (session, navigation) = (session.clone(), navigation.clone());
		let (code, state) = (code.clone(), state.clone());
		move || finish(&session, &navigation, &code, &state, shown)
	};
	remember_keyed(&key, || {
		run();
		true
	});
	match shown.get() {
		Finish::Busy => page(navigation, calm::status(En.monzo_return_busy()), false),
		Finish::Failed => page(navigation, calm::error_retry(En.monzo_failed(), run), true),
	}
}

fn page(navigation: &Navigation, body: Element, again: bool) -> Element {
	let intro = branded_title(None, En.monzo_return_title(), "lg:text-5xl");
	let nav = navigation.clone();
	let main = View().class("gap-4").child(body).children(again.then(|| {
		SketchPrimary(En.monzo_return_again())
			.on_press(move || nav.replace(ConnectMonzo::default()))
	}));
	entry_page(intro, main, None)
}

fn finish(
	session: &Session,
	navigation: &Navigation,
	code: &str,
	state: &str,
	shown: RwSignal<Finish>,
) {
	shown.set(Finish::Busy);
	let (session, navigation) = (session.clone(), navigation.clone());
	let (code, state) = (code.to_owned(), state.to_owned());
	let generation = session.generation();
	tasks::spawn(async move {
		let result = session
			.request_once(generation, |client, token| async move {
				client.monzo_complete(&token, &state, &code).await
			})
			.await;
		if session.generation() != generation || shown.try_get_untracked().is_none() {
			return;
		}
		match result {
			Ok(connection) => {
				navigation.replace(Accounts::new(connection.entity_id).with_sheet("monzo"));
			}
			// Not taken: used, too old, someone else's, or a wrong secret.
			Err(error) if crate::components::tax::exception(&error).is_some() => {
				navigation.replace(ConnectMonzo::ended());
			}
			Err(_) => shown.set(Finish::Failed),
		}
	});
}
