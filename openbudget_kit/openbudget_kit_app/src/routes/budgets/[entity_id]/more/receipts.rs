//! The private originals kept for a personal budget.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_serverpod_client::receipt::INBOX_PAGE_SIZE;
use openbudget_serverpod_client::receipt::InboxReceipt;

use super::index::More;
use crate::components::calendar::date_label;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::ledger_icons::Icon;
use crate::navigation;
use crate::receipt_entry::open_download;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::entity_date_at;
use crate::services::session;
use crate::services::tasks;
use crate::theme::GUTTER;
use crate::theme::INK_2;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct InboxReceipts {
	pub entity_id: String,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Load {
	#[default]
	Idle,
	Pending,
	Failed,
}

#[derive(Clone, Default)]
struct State {
	rows: Vec<InboxReceipt>,
	loaded: bool,
	before: Option<String>,
	load: Load,
	opening: Option<String>,
	open_failed: bool,
}

#[derive(Clone)]
struct Screen {
	route: InboxReceipts,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	state: RwSignal<State>,
}

impl Screen {
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.navigation.current() == AppRoute::InboxReceipts(self.route.clone())
			&& self.state.try_with_untracked(|_| ()).is_some()
	}

	fn load(&self) {
		if !self.active() {
			return;
		}
		let Some(before) = self
			.state
			.try_update(|state| {
				if state.load == Load::Pending || (state.loaded && state.before.is_none()) {
					return None;
				}
				state.load = Load::Pending;
				Some(state.before.clone())
			})
			.flatten()
		else {
			return;
		};
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let (entity_id, before) = (screen.route.entity_id.clone(), before.clone());
					async move {
						client
							.list_inbox_receipts(&token, &entity_id, before.as_deref())
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				let Ok(rows) = result else {
					state.load = Load::Failed;
					return;
				};
				state.before = rows
					.last()
					.filter(|last| {
						rows.len() == INBOX_PAGE_SIZE && before.as_deref() != Some(&last.id)
					})
					.map(|last| last.id.clone());
				state.rows.extend(rows);
				state.loaded = true;
				state.load = Load::Idle;
			});
		});
	}

	fn open(&self, receipt_id: String) {
		if !self.active() {
			return;
		}
		let started = self
			.state
			.try_update(|state| {
				if state.opening.is_some() {
					return false;
				}
				state.opening = Some(receipt_id.clone());
				state.open_failed = false;
				true
			})
			.unwrap_or(false);
		if !started {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let url = screen
				.session
				.request(|client, token| {
					let (entity_id, receipt_id) =
						(screen.route.entity_id.clone(), receipt_id.clone());
					async move {
						client
							.inbox_receipt_download_url(&token, &entity_id, &receipt_id)
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			let opened = match url {
				Ok(url) => open_download(&url).await.is_ok(),
				Err(_) => false,
			};
			if screen.active() {
				screen.state.update(|state| {
					state.opening = None;
					state.open_failed = !opened;
				});
			}
		});
	}
}

#[component]
pub fn Page(route: &InboxReceipts, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (
		&route.entity_id,
		generation,
		session.jot.receipts_revision(),
	);
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		session: session.clone(),
		generation,
		state: remember_keyed(&key, State::default),
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load());
	let state = screen.state.get();
	let back = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		calm::back_action(En.receipt_inbox_more_label()).on_press(move || {
			navigation::return_to(
				&navigation,
				More {
					entity_id: entity_id.clone(),
				},
			)
		})
	};
	let zone = session
		.budget_entity(&route.entity_id)
		.map(|entity| entity.time_zone);
	let list = View()
		.role(Role::List)
		.aria_label(En.receipt_inbox_title())
		.children(state.rows.iter().map(|receipt| {
			row(
				&screen,
				receipt,
				zone.as_deref().unwrap_or("UTC"),
				state.opening.is_some(),
			)
		}));
	let paging = match state.load {
		Load::Pending => Some(calm::status(En.receipt_inbox_loading())),
		Load::Failed => {
			let screen = screen.clone();
			Some(calm::error_retry(
				En.receipt_inbox_load_failed(),
				move || screen.load(),
			))
		}
		Load::Idle if state.before.is_some() => {
			let screen = screen.clone();
			Some(calm::action(En.receipt_inbox_more()).on_press(move || screen.load()))
		}
		Load::Idle if state.loaded && state.rows.is_empty() => {
			Some(calm::empty(En.receipt_inbox_empty(), None))
		}
		Load::Idle => None,
	};
	ScrollView().class("h-full w-full shrink-0").child(
		calm::column("max-w-[44rem]")
			.class(GUTTER)
			.class("gap-4")
			.child(back.class("self-start"))
			.child(calm::title(En.receipt_inbox_title()))
			.children(
				state
					.opening
					.is_some()
					.then(|| calm::status(En.receipt_inbox_opening())),
			)
			.children(
				state
					.open_failed
					.then(|| Alert(En.receipt_inbox_open_failed())),
			)
			.children((!state.rows.is_empty()).then_some(list))
			.children(paging),
	)
}

fn row(screen: &Screen, receipt: &InboxReceipt, zone: &str, opening: bool) -> Element {
	let screen = screen.clone();
	let id = receipt.id.clone();
	let date = chrono::DateTime::parse_from_rfc3339(&receipt.kept_at)
		.ok()
		.and_then(|time| entity_date_at(time.timestamp_millis(), zone))
		.map(date_label);
	View()
		.role(Role::ListItem)
		.class("relative flex-row flex-wrap items-center gap-x-3 py-2")
		.child(calm::row_rule(Rule::Light))
		.child(
			Icon::Paperclip
				.draw("size-5 shrink-0", INK_2)
				.aria_hidden(true),
		)
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				.child(Text(receipt.file_name.clone()).class("text-base"))
				.children(
					date.map(|date| Text(date).class("text-sm").class(tone_class("text", INK_2))),
				),
		)
		.child(
			calm::action(En.receipt_inbox_open())
				.aria_label(En.receipt_inbox_open_named(&receipt.file_name))
				.enabled(!opening)
				.on_press(move || screen.open(id.clone())),
		)
}
