//! Settings: this budget, how the app looks, its keyboard shortcuts and the
//! account. The sidebar's foot opens it in a wide window; on a phone the
//! More tab does, and it starts with the screens the tab bar has no room
//! for.
//!
//! Renaming, changing the currency, country, time zone or fiscal year end and
//! archiving are sent once each and can be undone. The server keeps the base
//! currency fixed once the budget has a transaction, keeps the country while
//! something saved depends on it, and a budget's kind is set when it is made. Deleting asks for the budget's name, typed, first.

use leptoskit::appearance::Appearance;
use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_api::Client;
use openbudget_api::CountryProblem;
use openbudget_api::Entity;
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::UpdateEntity;

use crate::components::account_register::REGISTER_SHORTCUTS;
use crate::components::ai_connections;
use crate::components::people;
use crate::components::plans;
use crate::components::private_mode;
use crate::components::budget_navigation::books_available;
use crate::components::budget_navigation::navigation_row;
use crate::components::budget_navigation::sign_out;
use crate::components::budget_picker::kind_name;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm::{self};
use crate::components::calm_forms;
use crate::components::country_finder;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::chip;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::{self};
use crate::components::plan_inspector::PLAN_SHORTCUTS;
use crate::components::sketch::SketchButton;
use crate::components::sketch::labeled_editor;
use crate::navigation;
use crate::routes::AppImport;
use crate::routes::Assistant;
use crate::routes::Books;
use crate::routes::Budgets;
use crate::routes::CutSpending;
use crate::routes::Dashboards;
use crate::routes::FinesAndFees;
use crate::routes::Goals;
use crate::routes::Imagine;
use crate::routes::InboxReceipts;
use crate::routes::Invoices;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Payees;
use crate::routes::Recurring;
use crate::routes::Route as AppRoute;
use crate::routes::Rules;
use crate::routes::Tax;
use crate::routes::WhatIf;
use crate::services::appearance;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::session::{self};
use crate::services::setup::COMMON_CURRENCIES;
use crate::services::setup::location::country_name;
use crate::services::tasks;
use crate::theme::*;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct More {
	pub entity_id: String,
}

/// The keys that work on every budget screen.
const EVERYWHERE: [(&str, &str); 3] = [
	("Add a transaction", "N"),
	("Jot: add, go or ask", "Command+K, Ctrl+K or /"),
	("Close a sheet", "Esc"),
];

#[derive(Clone)]
enum Stage {
	Loading,
	Unavailable,
	Ready(Entity),
	/// A change is on its way; the page stays as it was read.
	Saving(Entity),
}

/// A change to the budget, and so also the change that undoes one.
#[derive(Clone, Debug, PartialEq)]
enum Change {
	Name(String),
	Currency(String),
	/// An ISO alpha-2 code.
	Country(String),
	TimeZone(String),
	/// Month and day.
	YearEnd(i32, i32),
	Archived(bool),
}

/// The part of the page an error belongs beside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
	Name,
	Currency,
	Country,
	Zone,
	Year,
	Archive,
	Delete,
}

#[derive(Clone)]
struct Toast {
	message: String,
	undo: Option<Change>,
}

#[derive(Clone)]
struct Screen {
	navigation: Navigation,
	route: More,
	session: Session,
	generation: u64,
	stage: RwSignal<Stage>,
	/// The name as typed, before it is saved.
	name: RwSignal<Option<String>>,
	error: RwSignal<Option<(Part, String)>>,
	toast: RwSignal<Option<Toast>>,
	confirming: RwSignal<bool>,
	/// Whether the currency choices are open; until then the currency reads
	/// as a fact, since it rarely changes after the first transaction.
	changing_currency: RwSignal<bool>,
	/// Whether the search for another country is open.
	changing_country: RwSignal<bool>,
	/// Whether the time zone choices are open.
	changing_zone: RwSignal<bool>,
	/// The fiscal year end as typed (`MM-DD`), before it is saved.
	year: RwSignal<Option<String>>,
	/// The name typed to confirm deletion, while the question is open.
	deleting: RwSignal<Option<String>>,
	shortcuts: RwSignal<bool>,
}

impl Screen {
	/// Whether this screen is still the one on show, for the same budget and
	/// the same signed-in account.
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.stage.try_get_untracked().is_some()
			&& self.navigation.current() == AppRoute::from(self.route.clone())
	}

	fn load(&self) {
		if !matches!(self.stage.get_untracked(), Stage::Saving(_)) {
			self.stage.set(Stage::Loading);
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let id = screen.route.entity_id.clone();
			let result = screen
				.session
				.request(move |client, token| {
					let id = id.clone();
					async move { client.entity(&token, &id).await }
				})
				.await;
			if screen.stage.try_get_untracked().is_none()
				|| screen.navigation.current() != AppRoute::from(screen.route.clone())
			{
				return;
			}
			if !screen.session.is_signed_in() {
				crate::navigation::session_ended(&screen.navigation, &screen.session, Login);
				return;
			}
			if screen.session.generation() != screen.generation {
				return;
			}
			match result {
				Ok(entity) => {
					screen.session.remember_entities([entity.clone()]);
					screen.stage.set(Stage::Ready(entity));
				}
				Err(_) => screen.stage.set(Stage::Unavailable),
			}
		});
	}

	fn save_year(&self) {
		let Some(text) = self.year.get_untracked() else {
			return;
		};
		match parse_year_end(&text) {
			Some((month, day)) => self.apply(Change::YearEnd(month, day), false),
			None => {
				self.error
					.set(Some((Part::Year, En.prefs_invalid().to_owned())))
			}
		}
	}

	/// Deletes the budget once the typed name matches, then leaves for the
	/// list of budgets. The server checks the name again.
	fn delete(&self, name: String) {
		let Stage::Ready(before) = self.stage.get_untracked() else {
			return;
		};
		if self.deleting.get_untracked().as_deref() != Some(name.as_str()) || before.name != name {
			return;
		}
		self.stage.set(Stage::Saving(before.clone()));
		self.error.set(None);
		self.toast.set(None);
		let screen = self.clone();
		tasks::spawn(async move {
			let id = screen.route.entity_id.clone();
			let result = screen
				.session
				.request_once(screen.generation, move |client, token| {
					async move { client.delete_entity(&token, &id, &name).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			let message = match result {
				Ok(()) => {
					screen.deleting.set(None);
					screen.navigation.replace(Budgets::new());
					return;
				}
				Err(error) => {
					use crate::components::budget_delete;
					match budget_delete::refusal(&error) {
						// Already gone: nothing of it is left to show here.
						openbudget_api::BudgetDeletionRefusal::Gone => {
							screen.deleting.set(None);
							screen.navigation.replace(Budgets::new());
							return;
						}
						refusal => budget_delete::refusal_text(refusal),
					}
				}
			};
			screen.stage.set(Stage::Ready(before));
			screen.error.set(Some((Part::Delete, message.to_owned())));
		});
	}

	/// Sends a change once; an undo carries no undo of its own.
	fn apply(&self, change: Change, undoing: bool) {
		let Stage::Ready(before) = self.stage.get_untracked() else {
			return;
		};
		if let Change::Name(name) = &change
			&& name.trim().is_empty()
		{
			self.error.set(Some((
				Part::Name,
				"Give it a name, such as Household.".into(),
			)));
			return;
		}
		self.stage.set(Stage::Saving(before.clone()));
		self.error.set(None);
		self.toast.set(None);
		let screen = self.clone();
		let id = self.route.entity_id.clone();
		let sent = change.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request_once(screen.generation, move |client, token| {
					send(client, token, id, sent)
				})
				.await;
			if !screen.active() {
				return;
			}
			let part = match change {
				Change::Name(_) => Part::Name,
				Change::Currency(_) => Part::Currency,
				Change::Country(_) => Part::Country,
				Change::TimeZone(_) => Part::Zone,
				Change::YearEnd(..) => Part::Year,
				Change::Archived(_) => Part::Archive,
			};
			let entity = match result {
				Ok(entity) if entity.id.as_deref() == Some(&screen.route.entity_id) => entity,
				Err(SessionError::Request(Error::Server {
					status: 400,
					exception: Some(ServerException::Validation),
				})) if part == Part::Currency => {
					screen.stage.set(Stage::Ready(before.clone()));
					screen.error.set(Some((
						Part::Currency,
						format!(
							"The currency is fixed once the budget has a transaction, so it stays {}.",
							before.base_currency_code
						),
					)));
					return;
				}
				Err(SessionError::Request(Error::Server {
					exception: Some(ServerException::Country(problem)),
					..
				})) => {
					screen.stage.set(Stage::Ready(before.clone()));
					screen.error.set(Some((
						Part::Country,
						country_problem(problem, &country_name(&before.country_code)),
					)));
					return;
				}
				Err(SessionError::Request(Error::Server {
					exception: Some(ServerException::Validation),
					..
				})) if part == Part::Year => {
					screen.stage.set(Stage::Ready(before.clone()));
					screen.error.set(Some((Part::Year, En.prefs_invalid().to_owned())));
					return;
				}
				Err(SessionError::Request(Error::Server {
					exception: Some(ServerException::Forbidden),
					..
				})) => {
					screen.stage.set(Stage::Ready(before.clone()));
					screen.error.set(Some((part, En.budget_change_owner().to_owned())));
					return;
				}
				_ => {
					// Whether it happened is unknown: say so, and show the
					// budget as it is saved now.
					screen.error.set(Some((
						part,
						"Could not confirm that change. This shows the budget as it is saved now."
							.into(),
					)));
					screen.stage.set(Stage::Loading);
					screen.load();
					return;
				}
			};
			screen.session.remember_entities([entity.clone()]);
			screen.name.set(None);
			screen.year.set(None);
			screen.changing_country.set(false);
			screen.changing_zone.set(false);
			screen.confirming.set(false);
			let (message, undo) = said(&before, &entity, &change);
			screen.toast.set(Some(Toast {
				message,
				undo: (!undoing).then_some(undo),
			}));
			screen.stage.set(Stage::Ready(entity));
		});
	}
}

async fn send(client: Client, token: String, id: String, change: Change) -> Result<Entity, Error> {
	let changes = match &change {
		// Archiving has its own methods; `entity/update` does not archive.
		Change::Archived(true) => return client.archive_entity(&token, &id).await,
		Change::Archived(false) => return client.unarchive_entity(&token, &id).await,
		Change::Name(name) => {
			UpdateEntity {
				name: Some(name.trim()),
				..Default::default()
			}
		}
		Change::Currency(code) => {
			UpdateEntity {
				base_currency_code: Some(code),
				..Default::default()
			}
		}
		Change::Country(code) => {
			UpdateEntity {
				country_code: Some(code),
				..Default::default()
			}
		}
		Change::TimeZone(zone) => {
			UpdateEntity {
				time_zone: Some(zone),
				..Default::default()
			}
		}
		Change::YearEnd(month, day) => {
			UpdateEntity {
				fiscal_year_end_month: Some(*month),
				fiscal_year_end_day: Some(*day),
				..Default::default()
			}
		}
	};
	client.update_entity(&token, &id, &changes).await
}

/// `MM-DD` as a month and day, checked against a leap year so 29 February
/// can end a fiscal year, as the server allows.
fn parse_year_end(text: &str) -> Option<(i32, i32)> {
	let (month, day) = text.trim().split_once('-')?;
	let (month, day) = (month.trim().parse::<u32>().ok()?, day.trim().parse::<u32>().ok()?);
	chrono::NaiveDate::from_ymd_opt(2000, month, day)?;
	Some((month as i32, day as i32))
}

fn year_end_label(month: i32, day: i32) -> String {
	chrono::NaiveDate::from_ymd_opt(2000, month as u32, day as u32)
		.map_or_else(|| format!("{month:02}-{day:02}"), |end| end.format("%-d %B").to_string())
}

/// What a change did, in words, and the change that undoes it.
fn said(before: &Entity, after: &Entity, change: &Change) -> (String, Change) {
	match change {
		Change::Name(_) => {
			(
				format!("Renamed {} to {}.", before.name, after.name),
				Change::Name(before.name.clone()),
			)
		}
		Change::Currency(_) => {
			(
				format!(
					"{} now counts in {}.",
					after.name,
					currency_name(&after.base_currency_code)
				),
				Change::Currency(before.base_currency_code.clone()),
			)
		}
		Change::Country(_) => {
			(
				En.budget_country_changed(&after.name, &country_name(&after.country_code)),
				Change::Country(before.country_code.clone()),
			)
		}
		Change::TimeZone(_) => {
			(
				En.budget_zone_changed(&after.name, &after.time_zone.replace('_', " ")),
				Change::TimeZone(before.time_zone.clone()),
			)
		}
		Change::YearEnd(..) => {
			(
				En.budget_year_changed(
					&after.name,
					&year_end_label(after.fiscal_year_end_month, after.fiscal_year_end_day),
				),
				Change::YearEnd(before.fiscal_year_end_month, before.fiscal_year_end_day),
			)
		}
		Change::Archived(true) => {
			(
				format!(
					"Archived {}. It is no longer in your list of budgets.",
					after.name
				),
				Change::Archived(false),
			)
		}
		Change::Archived(false) => {
			(
				format!("Brought back {}.", after.name),
				Change::Archived(true),
			)
		}
	}
}

fn currency_name(code: &str) -> String {
	openbudget_money::currency_for_code(code).map_or_else(
		|| code.to_owned(),
		|currency| format!("{} ({code})", currency.display_name),
	)
}

/// A fact about the budget that cannot change here, read as one phrase.
fn fact(label: &str, value: String) -> Element {
	View()
		.class("relative min-h-11 flex-row flex-wrap items-center justify-between gap-x-3 py-2")
		.aria_label(format!("{label}: {value}"))
		.child(calm::row_rule(Rule::Light))
		.child(
			Text(label.to_owned())
				.aria_hidden(true)
				.class("text-base")
				.class(crate::theme::TEXT_INK_2),
		)
		.child(
			Text(value)
				.aria_hidden(true)
				.class("min-w-0 shrink text-end text-base"),
		)
}

fn error(screen: &Screen, part: Part) -> Option<Element> {
	screen
		.error
		.get()
		.filter(|(at, _)| *at == part)
		.map(|(_, message)| {
			Alert(message)
				.class("text-sm")
				.class(crate::theme::TEXT_OVERSPENT_PEN)
		})
}

/// Destinations from Settings/More: a crisp Skribble shortcut grid on wide
/// windows, and clean ruled rows on phones where More holds the overflow tabs.
fn destinations(navigation: &Navigation, entity_id: &str, books: bool, receipts: bool) -> Element {
	let id = || entity_id.to_owned();
	let wide = navigation::table_width();
	let tile = |label: &str, desc: &str, route: AppRoute, icon: Icon, hue: Hue| {
		navigation
			.link(route, label.to_owned())
			.role(Role::Link)
			.test_id("budget-nav-link")
			.class("min-h-[4.5rem] flex-row items-center gap-3.5 rounded-lg px-4 py-3")
			.child(calm::row_rule(Rule::Light))
			.class(crate::theme::BG_PAPER)
			.class(crate::theme::HOVER_BG_MIST)
			.child(
				View()
					.aria_hidden(true)
					.class("size-10 shrink-0 items-center justify-center rounded-lg")
					.class(tone_class("bg", hue.wash))
					.child(icon.draw("size-5", hue.pen)),
			)
			.child(
				View()
					.class("min-w-0 flex-1 gap-0.5")
					.child(Text(label.to_owned()).class("text-base font-bold"))
					.child(
						Text(desc.to_owned())
							.class("text-[0.8125rem]")
							.class(crate::theme::TEXT_INK_2),
					),
			)
			.child(Icon::Right.draw("size-4 shrink-0", INK_3))
	};
	if wide {
		return View()
			.class("w-full gap-3")
			.child(calm::section_heading("Go to"))
			.child(
				View()
					.role(Role::Navigation)
					.aria_label("More screens")
					.class("w-full grid grid-cols-2 gap-3 min-[1024px]:grid-cols-3 min-[1360px]:grid-cols-4")
					.child(tile(
						"Goals",
						"Targets and savings",
						Goals::new(id()).into(),
						Icon::Check,
						LIME,
					))
					.child(tile(
						En.dashboards_title(),
						En.dashboards_tile(),
						Dashboards::new(id()).into(),
						Icon::Dashboard,
						MAGENTA,
					))
					.child(tile(
						"Imagine",
						"Test big life changes",
						Imagine::new(id()).into(),
						Icon::ArrowRight,
						GRAPE,
					))
					.child(tile(
						"What if I bought…",
						"Test a purchase plan",
						WhatIf {
							entity_id: id(),
							kind: None,
						}
						.into(),
						Icon::Help,
						ORANGE,
					))
					.child(tile(
						"Project forecast",
						"Plan dated payments",
						WhatIf { entity_id: id(), kind: Some("project".into()) }.into(),
						Icon::Recurring,
						SKY,
					))
					.children(books.then(|| {
						tile(
							En.invoices_title(),
							"Bills and what is owed",
							Invoices {
								entity_id: id(),
								invoice: None,
								view: None,
							}
							.into(),
							Icon::Invoice,
							INDIGO,
						)
					}))
					.child(tile(
						En.spending_cuts_title(),
						En.spending_cuts_tile_description(),
						CutSpending::new(id()).into(),
						Icon::Reflect,
						MINT,
					))
					.child(tile(
						En.notices_title(),
						"Deadlines and fines",
						FinesAndFees { entity_id: id() }.into(),
						Icon::Alert,
						CORAL,
					))
					.child(tile(
						En.payees_title(),
						En.payees_tile_description(),
						Payees::new(id()).into(),
						Icon::Accounts,
						TEAL,
					))
					.child(tile(
						En.rules_title(),
						En.rules_tile_description(),
						Rules::new(id()).into(),
						Icon::Check,
						INDIGO,
					))
					.children(receipts.then(|| {
						tile(
							En.receipt_inbox_title(),
							"Receipts and scans",
							InboxReceipts { entity_id: id() }.into(),
							Icon::Paperclip,
							MINT,
						)
					})),
			);
	}
	View()
		.class("w-full gap-1")
		.child(calm::section_heading("Go to"))
		.child(
			View()
				.role(Role::Navigation)
				.aria_label("More screens")
				.child(navigation_row(navigation, "Goals", Goals::new(id())))
				.child(navigation_row(
					navigation,
					En.dashboards_title(),
					Dashboards::new(id()),
				))
				.child(navigation_row(navigation, "Imagine", Imagine::new(id())))
				.child(navigation_row(
					navigation,
					"What if I bought…",
					WhatIf {
						entity_id: id(),
						kind: None,
					},
				))
				.child(navigation_row(
					navigation,
					"Project forecast",
					WhatIf { entity_id: id(), kind: Some("project".into()) },
				))
				.children(books.then(|| {
					navigation_row(
						navigation,
						En.invoices_title(),
						Invoices {
							entity_id: id(),
							invoice: None,
							view: None,
						},
					)
				}))
				.child(navigation_row(
					navigation,
					En.spending_cuts_title(),
					CutSpending::new(id()),
				))
				.child(navigation_row(
					navigation,
					En.notices_title(),
					FinesAndFees { entity_id: id() },
				))
				.children(receipts.then(|| {
					navigation_row(
						navigation,
						En.receipt_inbox_title(),
						InboxReceipts { entity_id: id() },
					)
				}))
				.child(
					View()
						.class("min-[600px]:hidden")
						.child(navigation_row(
							navigation,
							"Recurring",
							Recurring::new(id()),
						))
						.child(navigation_row(
							navigation,
							"Money Guide",
							Assistant { entity_id: id() },
						))
						.child(navigation_row(navigation, "Taxes", Tax { entity_id: id() }))
						.children(
							books.then(|| navigation_row(navigation, "Books", Books::new(id()))),
						)
						// The list marks this budget, and choosing another comes back here.
						.child(navigation_row(
							navigation,
							"Switch budget",
							Budgets {
								from: Some(id()),
								to: Some("more".to_owned()),
							},
						)),
				)
				// After the phone's own rows, so Taxes and Books stay above
				// the fold there.
				.child(navigation_row(navigation, En.payees_title(), Payees::new(id())))
				.child(navigation_row(navigation, En.rules_title(), Rules::new(id()))),
		)
}

fn enable_books(screen: &Screen, entity: &Entity, busy: bool) -> Option<Element> {
	if entity.kind == openbudget_api::EntityKind::Individual
		|| entity.accounting_mode != "envelope"
		|| entity.archived_at.is_some()
		|| !screen.session.is_account(&entity.owner_id)
		|| entity.id.as_ref() != Some(&screen.route.entity_id)
	{
		return None;
	}
	let key = (&screen.route.entity_id, screen.generation, "enable-books");
	let confirm = remember_keyed(&key, || false);
	let problem = remember_keyed(&("problem", key), || None::<&'static str>);
	if !confirm.get() {
		return Some(
			SketchButton(En.books_start())
				.enabled(!busy)
				.on_press(move || confirm.set(true)),
		);
	}
	let screen = screen.clone();
	let before = entity.clone();
	Some(
		View()
			.class("gap-3")
			.child(calm::section_heading(En.books_start()))
			.child(Text(entity.name.clone()))
			.child(Text(En.books_one_way()))
			.children(problem.get().map(|text| Alert(text)))
			.child(
				SketchButton(if busy {
					En.books_saving_change()
				} else {
					En.books_enable_now()
				})
				.enabled(!busy)
				.on_press(move || {
					if !screen.active() || !matches!(screen.stage.get_untracked(), Stage::Ready(_))
					{
						return;
					}
					problem.set(None);
					screen.stage.set(Stage::Saving(before.clone()));
					let screen = screen.clone();
					let before = before.clone();
					tasks::spawn(async move {
						let id = screen.route.entity_id.clone();
						let result = screen
							.session
							.request_once(screen.generation, |client, token| async move {
								client.enable_ledger(&token, &id).await
							})
							.await;
						if !screen.active() {
							return;
						}
						match result {
							Ok(entity) if entity.id == before.id && books_available(&entity) => {
								screen.session.remember_entities([entity.clone()]);
								screen.stage.set(Stage::Ready(entity));
								confirm.set(false);
								screen
									.navigation
									.navigate(Books::new(&screen.route.entity_id));
							}
							other => {
								problem.set(Some(
									other
										.err()
										.as_ref()
										.and_then(crate::services::books::refusal)
										.unwrap_or(En.books_change_failed()),
								));
								screen.stage.set(Stage::Ready(before));
							}
						}
					});
				}),
			)
			.child(
				SketchButton(En.books_cancel_action())
					.enabled(!busy)
					.on_press(move || {
						confirm.set(false);
						problem.set(None)
					}),
			),
	)
}

fn budget(screen: &Screen, entity: &Entity, busy: Option<&'static str>) -> Element {
	let typed = screen.name.get();
	let draft = typed.clone().unwrap_or_else(|| entity.name.clone());
	let changed = typed.is_some_and(|name| name.trim() != entity.name);
	let name = {
		let screen = screen.clone();
		let submit = screen.clone();
		let field = TextInput()
			.keyboard(Keyboard::Text)
			.value(draft.clone())
			.on_change(move |text| {
				let text = text.to_owned();
				screen.error.set(None);
				screen.name.set(Some(text));
			});
		labeled_editor(
			"Name",
			calm_forms::submits(field, move || {
				if let Some(name) = submit.name.get_untracked() {
					submit.apply(Change::Name(name), false);
				}
			}),
			6,
		)
	};
	let save = changed.then(|| {
		let screen = screen.clone();
		let draft = draft.clone();
		SketchButton("Save name")
			.class("self-start min-[600px]:w-auto")
			.unavailable(busy)
			.on_press(move || screen.apply(Change::Name(draft.clone()), false))
	});

	let mut codes: Vec<&str> = COMMON_CURRENCIES.to_vec();
	if let Some(currency) = openbudget_money::currency_for_code(&entity.base_currency_code)
		&& !codes.contains(&currency.code)
	{
		codes.push(currency.code);
	}
	let currencies = View()
		.role(Role::Group)
		.aria_label("Counts in")
		.class("flex-row flex-wrap gap-2")
		.children(codes.into_iter().filter_map(|code| {
			let currency = openbudget_money::currency_for_code(code)?;
			let chosen = entity.base_currency_code == code;
			let screen = screen.clone();
			Some(
				chip(
					code,
					format!("{} ({code})", currency.display_name),
					chosen,
					None,
				)
				.unavailable(busy)
				.on_press(move || {
					if !chosen {
						screen.apply(Change::Currency(code.to_owned()), false);
					}
				}),
			)
		}));

	// The currency reads as a fact until someone asks to change it.
	let currency_part = if screen.changing_currency.get() {
		currencies
	} else {
		let open = screen.clone();
		let name = openbudget_money::currency_for_code(&entity.base_currency_code)
			.map_or_else(
				|| entity.base_currency_code.clone(),
				|currency| format!("{} ({})", currency.display_name, currency.code),
			);
		View()
			.class("flex-row flex-wrap items-center gap-x-4 gap-y-2")
			.child(Text(name).class("text-lg font-semibold"))
			.child(
				calm::action("Change currency")
					.unavailable(busy)
					.on_press(move || open.changing_currency.set(true)),
			)
	};
	let archive = if entity.archived_at.is_some() {
		let screen = screen.clone();
		View()
			.class("gap-2")
			.child(
				Text("Archived. It is not in your list of budgets; nothing in it was deleted.")
					.class("text-base"),
			)
			.child(
				SketchButton("Bring it back")
					.class("self-start min-[600px]:w-auto")
					.unavailable(busy)
					.on_press(move || screen.apply(Change::Archived(false), false)),
			)
	} else if screen.confirming.get() {
		let archive = screen.clone();
		let keep = screen.clone();
		View()
			.role(Role::Group)
			.aria_label("Archive this budget")
			.class("gap-3 rounded-lg p-3")
			.class(crate::theme::BG_MIST)
			.child(
				Text(format!(
					"Archive {}? It leaves your list of budgets. Nothing in it is deleted, and you can undo it.",
					entity.name
				))
				.class("text-base"),
			)
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-3")
					.child(
						SketchButton("Archive budget")
							.class("min-[600px]:w-auto")
							.unavailable(busy)
							.on_press(move || archive.apply(Change::Archived(true), false)),
					)
					.child(calm::action("Keep it").on_press(move || keep.confirming.set(false))),
			)
	} else {
		let screen = screen.clone();
		Pressable("Archive this budget")
			.class(BODY)
			.class("self-start min-h-11 min-w-11 justify-center rounded-lg px-2")
			.class(tone_class("hover:bg", CORAL.wash))
			.unavailable(busy)
			.child(
				Text("Archive this budget")
					.class("text-base font-semibold")
					.class(crate::theme::TEXT_OVERSPENT_PEN),
			)
			.on_press(move || screen.confirming.set(true))
	};

	View()
		.class("w-full gap-4")
		.child(calm::section_heading("This budget"))
		.child(
			View()
				.class("gap-2")
				.child(name)
				.children(error(screen, Part::Name))
				.children(save),
		)
		.child(
			View()
				.class("gap-2")
				.child(Text("Counts in").class("text-base font-semibold"))
				.child(currency_part)
				.child(
					Text("Change it before the first transaction; after that it stays.")
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				)
				.children(error(screen, Part::Currency)),
		)
		.child(
			View()
				.child(fact("Kind", kind_name(entity.kind).to_owned()))
				.child(country_part(screen, entity, busy))
				.child(zone_part(screen, entity, busy))
				.child(year_part(screen, entity, busy)),
		)
		.child(navigation_row(
			&screen.navigation,
			En.data_import_title(),
			AppImport {
				entity_id: screen.route.entity_id.clone(),
			},
		))
		.child(
			View()
				.class("gap-2")
				.child(archive)
				.children(error(screen, Part::Archive)),
		)
		.children(delete_part(screen, entity, busy))
}

/// Whether the signed-in person owns this budget: only the owner may change
/// its settings or delete it, so others see the facts alone.
fn owns(screen: &Screen, entity: &Entity) -> bool {
	screen.session.is_account(&entity.owner_id)
}

/// The country as a fact, and for the owner a search for another one.
fn country_part(screen: &Screen, entity: &Entity, busy: Option<&'static str>) -> Element {
	let mut part = View()
		.class("gap-2")
		.child(fact(En.budget_country(), country_name(&entity.country_code)));
	if !owns(screen, entity) {
		return part;
	}
	let open = screen.changing_country.get();
	let toggle = screen.clone();
	part = part.child(
		calm::action(En.budget_country_change())
			.class("self-start")
			.aria_expanded(open)
			.unavailable(busy)
			.on_press(move || {
				toggle.error.set(None);
				toggle.changing_country.set(!open);
			}),
	);
	if open {
		let choose = screen.clone();
		part = part.child(country_finder::finder(
			"settings",
			std::slice::from_ref(&entity.country_code),
			busy,
			move |code| choose.apply(Change::Country(code.to_owned()), false),
		));
	}
	part.child(
		Text(En.budget_country_hint())
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
	)
	.children(error(screen, Part::Country))
}

/// Why the budget keeps its country, and what someone can do about it.
fn country_problem(problem: CountryProblem, country: &str) -> String {
	match problem {
		CountryProblem::NotServed => En.budget_country_not_served().to_owned(),
		CountryProblem::TaxProfile => En.budget_country_tax_details(country),
		CountryProblem::Books => En.budget_country_books(country),
		CountryProblem::LinkedBudget => En.budget_country_linked(country),
		CountryProblem::TaxCategories => En.budget_country_categories(country),
	}
}

/// The time zone as a fact, and for the owner its country's zones to choose
/// from, as at setup.
fn zone_part(screen: &Screen, entity: &Entity, busy: Option<&'static str>) -> Element {
	let shown = entity.time_zone.replace('_', " ");
	let mut part = View()
		.class("gap-2")
		.child(fact("Time zone", shown));
	if !owns(screen, entity) {
		return part;
	}
	if screen.changing_zone.get() {
		let zones = crate::services::setup::location::zones_for(&entity.country_code, &entity.time_zone);
		part = part.child(calm_forms::choice_group(
			En.budget_zone_choose(),
			zones.into_iter().map(|zone| {
				let chosen = zone == entity.time_zone;
				let screen = screen.clone();
				let label = zone.replace('_', " ");
				calm_forms::choice_disabled(&label, chosen, busy.is_some()).on_press(move || {
					if chosen {
						screen.changing_zone.set(false);
					} else {
						screen.apply(Change::TimeZone(zone.clone()), false);
					}
				})
			}),
		));
	} else {
		let open = screen.clone();
		part = part.child(
			calm::action(En.budget_zone_change())
				.class("self-start")
				.unavailable(busy)
				.on_press(move || open.changing_zone.set(true)),
		);
	}
	part.child(
		Text(En.budget_zone_hint())
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
	)
	.children(error(screen, Part::Zone))
}

/// The fiscal year end. A personal budget follows its country's tax year;
/// the owner of any other budget can type a new end as `MM-DD`.
fn year_part(screen: &Screen, entity: &Entity, busy: Option<&'static str>) -> Element {
	let (month, day) = (entity.fiscal_year_end_month, entity.fiscal_year_end_day);
	let starts = chrono::NaiveDate::from_ymd_opt(2000, month as u32, day as u32)
		.and_then(|end| end.succ_opt())
		.map(|start| fact(En.prefs_start(), start.format("%d %B").to_string()));
	let saved = format!("{month:02}-{day:02}");
	let mut part = View().class("gap-2");
	if entity.kind == openbudget_api::EntityKind::Individual || !owns(screen, entity) {
		part = part.child(fact(En.prefs_year(), saved)).children(starts);
		if entity.kind == openbudget_api::EntityKind::Individual {
			part = part.child(
				Text(En.budget_year_personal())
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2),
			);
		}
		return part;
	}
	let typed = screen.year.get();
	let draft = typed.clone().unwrap_or_else(|| saved.clone());
	let changed = typed.is_some_and(|text| text.trim() != saved);
	let field = {
		let screen = screen.clone();
		let submit = screen.clone();
		let input = TextInput()
			.keyboard(Keyboard::Text)
			.value(draft.clone())
			.placeholder(En.prefs_month_day())
			.on_change(move |text| {
				screen.error.set(None);
				screen.year.set(Some(text.to_owned()));
			});
		labeled_editor(
			En.prefs_year(),
			calm_forms::submits(input, move || submit.save_year()),
			47,
		)
	};
	let save = changed.then(|| {
		let screen = screen.clone();
		SketchButton(En.budget_year_save())
			.class("self-start min-[600px]:w-auto")
			.unavailable(busy)
			.on_press(move || screen.save_year())
	});
	part.child(field)
		.children(starts)
		.child(
			Text(En.budget_year_hint())
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.children(error(screen, Part::Year))
		.children(save)
}

/// Deleting asks first: what goes, that it cannot be undone, and the
/// budget's name typed exactly before the button can be pressed.
fn delete_part(screen: &Screen, entity: &Entity, busy: Option<&'static str>) -> Option<Element> {
	if !owns(screen, entity) {
		return None;
	}
	let Some(typed) = screen.deleting.get() else {
		let open = screen.clone();
		return Some(
			Pressable(En.budget_delete_open())
				.class(BODY)
				.class("self-start min-h-11 min-w-11 justify-center rounded-lg px-2")
				.class(tone_class("hover:bg", CORAL.wash))
				.unavailable(busy)
				.child(
					Text(En.budget_delete_open())
						.class("text-base font-semibold")
						.class(crate::theme::TEXT_OVERSPENT_PEN),
				)
				.on_press(move || {
					open.error.set(None);
					open.deleting.set(Some(String::new()));
				}),
		);
	};
	let (typing, deleting, keep) = (screen.clone(), screen.clone(), screen.clone());
	let name = entity.name.clone();
	Some(crate::components::budget_delete::form(
		&entity.name,
		&typed,
		busy.is_some(),
		error(screen, Part::Delete),
		move |text| {
			typing.error.set(None);
			typing.deleting.set(Some(text));
		},
		move || deleting.delete(name.clone()),
		move || {
			keep.deleting.set(None);
			keep.error.set(None);
		},
	))
}

fn appearance_choice() -> Element {
	let chosen = leptoskit::appearance::get();
	View()
		.class("w-full gap-3")
		.child(calm::section_heading("Appearance"))
		.child(
			View()
				.role(Role::Group)
				.aria_label("Appearance")
				.class("flex-row flex-wrap gap-2")
				.children(
					[
						(Appearance::System, "Match device"),
						(Appearance::Light, "Light"),
						(Appearance::Dark, "Dark"),
					]
					.map(|(choice, label)| {
						chip(label, label.to_owned(), chosen == choice, None)
							.on_press(move || appearance::choose(choice))
					}),
				),
		)
		.child(
			Text(match chosen {
				Appearance::System => "Light or dark, as this device is set.",
				Appearance::Light => "Always light, whatever this device is set to.",
				Appearance::Dark => "Always dark, whatever this device is set to.",
			})
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		)
}

fn shortcut_rows(title: &str, rows: &[(&str, &str)]) -> Element {
	View()
		.role(Role::List)
		.aria_label(title)
		.class("gap-0")
		.child(Heading(3, title).class("text-base font-bold"))
		.children(rows.iter().map(|(action, keys)| {
			View()
				.role(Role::ListItem)
				.aria_label(format!("{action}: {keys}"))
				.class("relative min-h-9 flex-row items-center gap-3")
				.child(calm::row_rule(Rule::Light))
				.child(
					Text(*action)
						.aria_hidden(true)
						.class("min-w-0 flex-1 text-sm"),
				)
				.child(
					Text(*keys)
						.aria_hidden(true)
						.class("text-end text-sm font-semibold"),
				)
		}))
}

fn shortcuts_sheet(screen: &Screen) -> Element {
	let close = screen.shortcuts;
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(
			Heading(2, "Keyboard shortcuts")
				.class(DISPLAY)
				.class("text-xl"),
		)
		.child(
			icon_button("Close keyboard shortcuts", Icon::Close).on_press(move || close.set(false)),
		);
	let body = View()
		.class("gap-6")
		.child(shortcut_rows("Everywhere", &EVERYWHERE))
		.child(shortcut_rows("Plan", &PLAN_SHORTCUTS))
		.child(shortcut_rows("Accounts", &REGISTER_SHORTCUTS));
	let close = screen.shortcuts;
	ledger_layout::sheet(
		"Keyboard shortcuts",
		"settings-shortcuts",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
		move || close.set(false),
	)
}

/// Who is signed in, and signing out. From 600 points the sidebar's foot
/// already has Sign out on every screen, so only a phone repeats it here.
fn account(navigation: &Navigation, session: &Session, entity_id: &str) -> Element {
	let email = session.email();
	View()
		.class("w-full gap-3")
		.child(calm::section_heading("Your account"))
		.children(email.map(|email| fact("Signed in as", email)))
		.child(delete_account(navigation, session, entity_id))
		.child(account_actions(navigation, session, entity_id))
}

/// Where the server lets people delete their own account, the way to its
/// page; elsewhere the request to support.
fn delete_account(navigation: &Navigation, session: &Session, entity_id: &str) -> Element {
	if !session.self_serve_deletion() {
		return crate::components::account_deletion::request_quiet(session);
	}
	let navigation = navigation.clone();
	let route = crate::routes::DeleteAccount::new(entity_id);
	calm::action(openbudget_messages::Messages::account_life_delete_entry(&openbudget_messages::En))
		.class("self-start")
		.on_press(move || navigation.navigate(route.clone()))
}

/// Account settings, and on a phone Sign out beside it on one line.
fn account_actions(navigation: &Navigation, session: &Session, entity_id: &str) -> Element {
	let label =
		openbudget_messages::Messages::account_life_settings_title(&openbudget_messages::En);
	View()
		.class("flex-row flex-wrap items-center gap-x-3")
		.child(
			navigation
				.link(crate::routes::AccountSettings::new(entity_id), label)
				.role(Role::Link)
				.class(BODY)
				.class("min-h-11 min-w-11 justify-center rounded-lg px-2")
				.class(crate::theme::HOVER_BG_MIST)
				.child(
					Text(label)
						.class("text-base font-semibold")
						.class(crate::theme::TEXT_BALLPOINT),
				),
		)
		.child(sign_out(navigation, session.clone()).class("min-[600px]:hidden"))
}

#[component]
pub fn Page(route: &More, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};
	// An expired session keeps the screen; the sign-in sheet is over it.
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (route.entity_id.clone(), generation);
	let screen = Screen {
		navigation: navigation.clone(),
		route: route.clone(),
		session: session.clone(),
		generation,
		stage: remember_keyed(&key, || Stage::Loading),
		name: remember_keyed(&(key.clone(), "name"), || None),
		error: remember_keyed(&(key.clone(), "error"), || None),
		toast: remember_keyed(&(key.clone(), "toast"), || None),
		confirming: remember_keyed(&(key.clone(), "confirming"), || false),
		changing_currency: remember_keyed(&(key.clone(), "changing-currency"), || false),
		changing_country: remember_keyed(&(key.clone(), "changing-country"), || false),
		changing_zone: remember_keyed(&(key.clone(), "changing-zone"), || false),
		year: remember_keyed(&(key.clone(), "year"), || None),
		deleting: remember_keyed(&(key.clone(), "deleting"), || None),
		shortcuts: remember_keyed(&(key.clone(), "shortcuts"), || false),
	};
	{
		let initial = screen.clone();
		remember_keyed(&key, move || initial.load());
	}

	let stage = screen.stage.get();
	let (entity, busy) = match &stage {
		Stage::Ready(entity) => (Some(entity.clone()), None),
		Stage::Saving(entity) => (Some(entity.clone()), Some("Saving the last change…")),
		_ => (None, None),
	};
	let books = entity.as_ref().is_some_and(books_available);
	// Every budget keeps documents, a business one too.
	let receipts = entity.is_some();

	let toast = screen.toast.get().map(|toast| {
		let undo = toast.undo.clone().map(|undo| {
			let screen = screen.clone();
			calm::action("Undo")
				.unavailable(busy)
				.on_press(move || screen.apply(undo.clone(), true))
		});
		let dismiss = screen.toast;
		ledger_layout::notice(toast.message, None, undo, move || dismiss.set(None))
	});

	let this_budget = match (&stage, &entity) {
		(_, Some(entity)) => budget(&screen, entity, busy),
		(Stage::Unavailable, _) => {
			let screen = screen.clone();
			calm::error_retry(
				"Could not load this budget's settings. Check your connection and try again.",
				move || screen.load(),
			)
		}
		_ => {
			ledger_layout::sketch(
				"settings",
				"Loading this budget's settings",
				"Sketching your settings while they arrive…",
				ledger_layout::sketch_rows(4),
			)
		}
	};
	let keyboard = navigation::table_width().then(|| {
		let open = screen.shortcuts;
		View()
			.class("w-full gap-1")
			.child(calm::section_heading("Keyboard"))
			.child(
				Pressable("Keyboard shortcuts")
					.class("relative min-h-11 flex-row items-center justify-between gap-2 py-2")
					.class(crate::theme::HOVER_BG_MIST)
					.child(calm::row_rule(Rule::Light))
					.child(Text("Keyboard shortcuts").class("min-w-0 flex-1 text-base"))
					.child(Icon::Right.draw("size-4", INK_2))
					.on_press(move || open.set(true)),
			)
	});

	let notes_open = remember_keyed(&(key.clone(), "release-notes"), || false);
	let ai_apps = remember_keyed(&(key.clone(), "ai-apps"), || false);
	let people_open = remember_keyed(&(key.clone(), "people"), || false);
	let private_open = remember_keyed(&(key.clone(), "private-mode"), || false);

	let content = View()
		.class("w-full gap-8")
		.children(
			entity
				.as_ref()
				.and_then(|e| enable_books(&screen, e, busy.is_some())),
		)
		.child(destinations(navigation, &route.entity_id, books, receipts))
		.child(
			View()
				.class(
					"w-full gap-8 min-[1024px]:flex-row min-[1024px]:items-start min-[1024px]:gap-12",
				)
				.child(
					View()
						.class("min-w-0 gap-8 min-[1024px]:flex-1")
						.child(this_budget)
						.child(people::section(people_open)),
				)
				.child(
					View()
						.class("min-w-0 gap-8 min-[1024px]:w-[22rem] min-[1024px]:shrink-0")
						.child(appearance_choice())
						.children(keyboard)
						.child(ai_connections::section(ai_apps))
						.child(account(navigation, &session, &route.entity_id))
						.child(private_mode::section(private_open))
						.child(plans::section(navigation, &route.entity_id))
						.child(crate::components::budget_picker::worth::settings(&session, &route.entity_id))
						.child(crate::services::display::options(notes_open)),
				),
		);

	let page = ScrollView().class("h-full w-full shrink-0").child(
		calm::column("max-w-[60rem]")
			.class("gap-6")
			.class(GUTTER)
			// One name on every screen: the phone's tab, the sidebar and
			// every way back call this page More.
			.child(calm::title_in("More", crate::theme::GRAPE))
			.children(toast)
			.child(content),
	);
	View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full")
		.class(crate::theme::BG_PAPER)
		.child(page)
		.children(notes_open.get().then(|| crate::services::display::sheet(notes_open)))
		.children(screen.shortcuts.get().then(|| shortcuts_sheet(&screen)))
		.children(
			ai_apps
				.get()
				.then(|| ai_connections::sheet(&session, ai_apps)),
		)
		.children(
			private_open
				.get()
				.then(|| private_mode::sheet(&session, navigation, &route.entity_id, private_open)),
		)
		.children(
			people_open
				.get()
				.then(|| people::sheet(&session, navigation, &route.entity_id, people_open)),
		)
}
