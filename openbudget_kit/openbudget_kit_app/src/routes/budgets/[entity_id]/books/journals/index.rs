//! Read-only journal list.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::ledger::Journal;

use crate::components::calm;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::routes::Books;
use crate::routes::JournalDetail;
use crate::routes::JournalNew;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::books::JOURNAL_PAGE_SIZE;
use crate::services::books::cursor;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Journals {
	pub entity_id: String,
}

impl Journals {
	/// Every book entry of `entity_id`.
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
		}
	}
}

#[component]
pub fn JournalStatus(message: String) -> Element {
	Text(message)
}

#[component]
pub fn JournalList(items: Vec<Journal>, navigation: Navigation, entity_id: String) -> Element {
	let mut view = View();
	if items.is_empty() {
		view = view.child(Text("No book entries yet."));
	}
	for journal in items {
		if let Some(id) = journal.id {
			let nav = navigation.clone();
			let entity = entity_id.clone();
			let date = crate::components::calm_forms::display_date(&journal.date);
			let title = journal
				.narration
				.as_deref()
				.map(str::trim)
				.filter(|note| !note.is_empty())
				.unwrap_or("No note")
				.to_owned();
			view = view.child(
				Pressable(title.clone())
					.class("min-h-11 flex-row items-center justify-between py-2")
					.child(crate::components::calm::row_rule(
						crate::components::calm::Rule::Light,
					))
					.child(
						View()
							.class("gap-1")
							.child(Text(title).class("text-base"))
							.child(
								Text(format!(
									"{date} · {}",
									crate::components::calm_ledger::display_kind(&journal.status)
								))
								.class("text-sm"),
							),
					)
					.child(Text("›").aria_hidden(true).class("text-xl"))
					.on_press(move || {
						nav.navigate(JournalDetail {
							entity_id: entity.clone(),
							journal_id: id.clone(),
						})
					}),
			);
		}
	}
	view
}

fn load(
	session: session::Session,
	navigation: Navigation,
	entity_id: String,
	append: bool,
	items: RwSignal<Vec<Journal>>,
	status: RwSignal<String>,
	busy: RwSignal<bool>,
	more: RwSignal<bool>,
) {
	if busy.get_untracked() {
		return;
	}
	let next = if append {
		items.get().last().and_then(cursor)
	} else {
		None
	};
	if append && next.is_none() {
		status.set("Could not load more book entries.".into());
		return;
	}
	busy.set(true);
	status.set("Loading book entries…".into());
	let generation = session.generation();
	tasks::spawn(async move {
		let expected = entity_id.clone();
		let result = session
			.request(move |client, token| {
				let entity_id = entity_id.clone();
				let next = next.clone();
				async move { client.journals(&token, &entity_id, next.as_deref()).await }
			})
			.await;
		if busy.try_get_untracked().is_none()
			|| navigation.current()
				!= crate::routes::Route::Journals(Journals {
					entity_id: expected.clone(),
				}) {
			return;
		}
		if session.generation() != generation {
			if !session.is_signed_in() {
				crate::navigation::session_ended(&navigation, &session, Login);
			}
			return;
		}
		busy.set(false);
		match result {
			Ok(page)
				if page
					.iter()
					.all(|j| j.entity_id == expected && j.id.is_some()) =>
			{
				more.set(page.len() == JOURNAL_PAGE_SIZE);
				let mut all = if append { items.get() } else { Vec::new() };
				all.extend(page);
				items.set(all);
				status.set(String::new());
			}
			_ => status.set("Could not load book entries.".into()),
		}
	});
}

#[component]
pub fn Page(route: &Journals, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text("The server URL is invalid.");
	};
	if session.signed_out() {
		let nav = navigation.clone();
		return View()
			.child(Text("Sign in to see book entries."))
			.child(SketchButton("Sign in").on_press(move || nav.replace(Login)));
	}
	let key = (&route.entity_id, session.generation());
	let items = remember_keyed(&key, Vec::<Journal>::new);
	let status = remember_keyed(&key, String::new);
	let busy = remember_keyed(&key, || false);
	let more = remember_keyed(&key, || false);
	let init_session = session.clone();
	let init_nav = navigation.clone();
	let init_entity = route.entity_id.clone();
	let _started = remember_keyed(&key, move || {
		load(
			init_session,
			init_nav,
			init_entity,
			false,
			items,
			status,
			busy,
			more,
		);
		true
	});
	let reload = navigation.clone();
	let reload_entity = route.entity_id.clone();
	let reload_session = session.clone();
	let next = navigation.clone();
	let next_entity = route.entity_id.clone();
	let new = JournalNew {
		entity_id: route.entity_id.clone(),
	};
	let create = navigation.clone();
	let mut view = View()
		.class("gap-4")
		.child(SketchPrimary("Add entry").on_press(move || create.navigate(new.clone())));
	if busy.get() && !status.get().is_empty() {
		view = view.child(calm::status(status.get()));
	}
	if !busy.get() && status.get().is_empty() {
		view = view.child(JournalList(
			items.get(),
			navigation.clone(),
			route.entity_id.clone(),
		));
	}
	if !busy.get() && !status.get().is_empty() {
		view = view.child(calm::error_retry(status.get(), move || {
			load(
				reload_session.clone(),
				reload.clone(),
				reload_entity.clone(),
				false,
				items,
				status,
				busy,
				more,
			)
		}));
	}
	if more.get() {
		view = view.child(calm::action("Load more").on_press(move || {
			load(
				session.clone(),
				next.clone(),
				next_entity.clone(),
				true,
				items,
				status,
				busy,
				more,
			)
		}));
	}
	calm::page(
		Some(calm::back(
			navigation,
			"Books",
			Books::new(route.entity_id.clone()),
		)),
		None,
		"Book entries",
		view,
	)
}
