//! Payees: who money goes to and comes from. Search them, add one, rename,
//! merge two into one, delete one, and give a payee a default category.
//!
//! A payee's default category is its transaction rule: the server keeps one
//! rule per payee, and it fills in the category when the payee is chosen,
//! never over a category picked by hand. Choosing "No default category"
//! deletes the rule.
//!
//! Deleting a payee leaves its transactions without a payee. Undo adds a
//! payee with the same name back, as the earlier app did; the transactions
//! keep no payee, and the notice says so.

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_api::TransactionRule;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::index::More;
use super::rules::Categories;
use super::rules::month_key;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::navigation;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::GUTTER;
use leptoskit_skribble::ink::tone_class;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Payees {
	pub entity_id: String,
}

impl Payees {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
		}
	}
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Load {
	#[default]
	Pending,
	Ready,
	Failed,
}

#[derive(Clone, PartialEq)]
enum Sheet {
	Add {
		name: String,
	},
	Rename {
		id: String,
		name: String,
		text: String,
	},
	Merge {
		id: String,
		name: String,
		target: Option<String>,
	},
	Delete {
		id: String,
		name: String,
	},
	Default {
		id: String,
		name: String,
	},
	/// What can be done to one payee, opened from its row's ⋯.
	Actions {
		id: String,
		name: String,
	},
}

#[derive(Clone, Default)]
struct Notice {
	message: String,
	/// The name a deleted payee had, which Undo adds back.
	restore: Option<String>,
}

#[cfg(test)]
thread_local! {
	/// Tests opt in to the payees' year read: the fakes of other tests
	/// answer each request in turn.
	pub(crate) static READS_STATS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the screen asks which category each payee's history points to.
/// Tests opt in with the Rules screen's switch, as both ask the same.
fn reads_suggestions() -> bool {
	#[cfg(test)]
	return super::rules::READS_SUGGESTIONS.get();
	#[cfg(not(test))]
	true
}

/// Whether the screen asks for each payee's year.
fn reads_stats() -> bool {
	#[cfg(test)]
	return READS_STATS.get();
	#[cfg(not(test))]
	true
}

#[derive(Clone, Default)]
struct State {
	/// Each payee's ID and name, by name.
	payees: Vec<(String, String)>,
	/// Each payee's last year, by payee ID.
	stats: std::collections::HashMap<String, openbudget_api::PayeeStats>,
	/// The budget's own currency, which the year's figures are in.
	currency: Option<String>,
	rules: Vec<TransactionRule>,
	/// The category each payee's spending went to, where the year's history
	/// points to one and no default is set, by payee ID.
	suggestions: std::collections::HashMap<String, String>,
	categories: Categories,
	load: Load,
	query: String,
	sheet: Option<Sheet>,
	busy: bool,
	notice: Option<Notice>,
}

impl State {
	fn rule(&self, payee: &str) -> Option<&TransactionRule> {
		self.rules.iter().find(|rule| rule.payee_id == payee)
	}
}

/// What one press sends.
#[derive(Clone)]
enum Change {
	Create(String),
	Rename(String, String),
	Merge(String, String),
	Delete(String, String),
	Default(String, Option<String>),
	Restore(String),
}

#[derive(Clone)]
struct Screen {
	route: Payees,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	state: RwSignal<State>,
}

impl Screen {
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.navigation.current() == AppRoute::Payees(self.route.clone())
			&& self.state.try_with_untracked(|_| ()).is_some()
	}

	fn load(&self) {
		if !self.active() {
			return;
		}
		self.state.update(|state| state.load = Load::Pending);
		let screen = self.clone();
		let month = month_key(&self.session, &self.route.entity_id);
		tasks::spawn(async move {
			let entity = screen.route.entity_id.clone();
			let session = &screen.session;
			let stats = async {
				if !reads_stats() {
					return None;
				}
				session
					.request(|client, token| {
						let entity = entity.clone();
						async move { client.payee_stats(&token, &entity).await }
					})
					.await
					.ok()
			};
			let suggestions = async {
				if !reads_suggestions() {
					return None;
				}
				session
					.request(|client, token| {
						let entity = entity.clone();
						async move { client.suggest_transaction_rules(&token, &entity).await }
					})
					.await
					.ok()
			};
			let (payees, rules, month, stats, suggestions) = futures::join!(
				session.request(|client, token| {
					let entity = entity.clone();
					async move { client.list_payees(&token, &entity).await }
				}),
				session.request(|client, token| {
					let entity = entity.clone();
					async move { client.list_transaction_rules(&token, &entity).await }
				}),
				async {
					match month {
						Some(key) => {
							session
								.request(|client, token| {
									let entity = entity.clone();
									async move { client.budget_month(&token, &entity, key).await }
								})
								.await
								.ok()
						}
						None => None,
					}
				},
				stats,
				suggestions,
			);
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				match payees {
					Ok(payees) => {
						state.payees = payees
							.into_iter()
							.filter_map(|payee| Some((payee.id?, payee.name)))
							.collect();
						state.load = Load::Ready;
					}
					Err(_) => state.load = Load::Failed,
				}
				// Default categories are extra: the payees show without them.
				if let Ok(rules) = rules {
					state.rules = rules;
				}
				if let Some(month) = month {
					state.categories = Categories::from_month(&month);
					state.currency = Some(month.currency_code.clone());
				}
				if let Some(suggestions) = suggestions {
					state.suggestions = suggestions
						.into_iter()
						.map(|suggestion| (suggestion.payee_id, suggestion.envelope_id))
						.collect();
				}
				if let Some(stats) = stats {
					state.stats = stats
						.into_iter()
						.map(|stat| (stat.payee_id.clone(), stat))
						.collect();
				}
			});
		});
	}

	fn open(&self, sheet: Option<Sheet>) {
		self.state.update(|state| state.sheet = sheet);
	}

	fn send(&self, change: Change) {
		if !self.active() || self.state.with_untracked(|state| state.busy) {
			return;
		}
		self.state.update(|state| {
			state.busy = true;
			state.notice = None;
		});
		let screen = self.clone();
		let entity = self.route.entity_id.clone();
		let rule = match &change {
			Change::Default(payee, None) => {
				self.state
					.with_untracked(|state| state.rule(payee).map(|rule| rule.id.clone()))
			}
			_ => None,
		};
		tasks::spawn(async move {
			let session = &screen.session;
			let result: Result<Notice, (SessionError, &'static str)> = match change.clone() {
				Change::Create(name) => {
					session
						.request(|client, token| {
							let (entity, name) = (entity.clone(), name.clone());
							async move { client.create_payee(&token, &entity, &name).await }
						})
						.await
						.map(|_| notice(En.payees_created()))
						.map_err(|error| (error, En.payees_create_failed()))
				}
				Change::Restore(name) => {
					session
						.request(|client, token| {
							let (entity, name) = (entity.clone(), name.clone());
							async move { client.create_payee(&token, &entity, &name).await }
						})
						.await
						.map(|_| notice(En.payees_restored()))
						.map_err(|error| (error, En.payees_restore_failed()))
				}
				Change::Rename(id, name) => {
					session
						.request(|client, token| {
							let (id, name) = (id.clone(), name.clone());
							async move { client.update_payee(&token, &id, Some(&name)).await }
						})
						.await
						.map(|_| notice(En.payees_renamed()))
						.map_err(|error| (error, En.payees_rename_failed()))
				}
				Change::Merge(source, target) => {
					session
						.request(|client, token| {
							let (source, target) = (source.clone(), target.clone());
							async move { client.merge_payees(&token, &source, &target).await }
						})
						.await
						.map(|moved| {
							Notice {
								message: En.payees_merged(moved as i64),
								restore: None,
							}
						})
						.map_err(|error| (error, En.payees_merge_failed()))
				}
				Change::Delete(id, name) => {
					session
						.request(|client, token| {
							let id = id.clone();
							async move { client.delete_payee(&token, &id).await }
						})
						.await
						.map(|_| {
							Notice {
								message: En.payees_deleted().to_owned(),
								restore: Some(name.clone()),
							}
						})
						.map_err(|error| (error, En.payees_delete_failed()))
				}
				Change::Default(payee, Some(category)) => {
					session
						.request(|client, token| {
							let (entity, payee, category) =
								(entity.clone(), payee.clone(), category.clone());
							async move {
								client
									.upsert_transaction_rule(
										&token, &entity, &payee, &category, true,
									)
									.await
							}
						})
						.await
						.map(|_| notice(En.payees_default_saved()))
						.map_err(|error| (error, En.payees_default_failed()))
				}
				Change::Default(_, None) => {
					match rule {
						Some(rule) => {
							session
								.request(|client, token| {
									let rule = rule.clone();
									async move { client.delete_transaction_rule(&token, &rule).await }
								})
								.await
								.map(|_| notice(En.payees_default_saved()))
								.map_err(|error| (error, En.payees_default_failed()))
						}
						None => Ok(notice(En.payees_default_saved())),
					}
				}
			};
			if !screen.active() {
				return;
			}
			let ok = result.is_ok();
			screen.state.update(|state| {
				state.busy = false;
				match result {
					Ok(done) => {
						state.notice = Some(done);
						state.sheet = None;
					}
					Err((_, failed)) => state.notice = Some(notice(failed)),
				}
			});
			if ok {
				screen.load();
			}
		});
	}
}

fn notice(message: &str) -> Notice {
	Notice {
		message: message.to_owned(),
		restore: None,
	}
}

#[component]
pub fn Page(route: &Payees, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (&route.entity_id, generation, "payees");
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
		calm::back_action("More").on_press(move || {
			navigation::return_to(
				&navigation,
				More {
					entity_id: entity_id.clone(),
				},
			)
		})
	};
	let add = {
		let screen = screen.clone();
		SketchPrimary(En.payees_add())
			.class("w-full min-[600px]:w-auto shrink-0")
			.unavailable(state.busy.then_some(En.payees_wait()))
			.on_press(move || {
				screen.open(Some(Sheet::Add {
					name: String::new(),
				}))
			})
	};
	let header = View()
		.class("w-full gap-1.5")
		.child(back.class("self-start"))
		.child(
			View()
				.class("w-full flex-row flex-wrap items-start justify-between gap-x-6 gap-y-4")
				.child(
					View()
						.class("min-w-0 flex-1 gap-1")
						.child(calm::title_in(En.payees_title(), crate::theme::TEAL))
						.child(
							Text(En.payees_intro())
								.class("max-w-2xl text-sm min-[900px]:text-base")
								.class(crate::theme::LARGE_LEADING)
								.class(crate::theme::TEXT_INK_2),
						),
				)
				.child(add),
		);
	let body = match state.load {
		Load::Pending if state.payees.is_empty() => calm::status(En.payees_loading()),
		Load::Failed => {
			let screen = screen.clone();
			calm::error_retry(En.payees_load_failed(), move || screen.load())
		}
		_ if state.payees.is_empty() => {
			calm::empty_card(Icon::Accounts, crate::theme::TEAL, En.payees_empty(), None)
				.test_id("payee-list-empty")
		}
		_ => list(&screen, &state),
	};
	let notice = state.notice.clone().map(|notice| {
		let close = screen.state;
		let undo = notice.restore.clone().map(|name| {
			let screen = screen.clone();
			calm::action(En.payees_restore())
				.unavailable(state.busy.then_some(En.payees_wait()))
				.on_press(move || screen.send(Change::Restore(name.clone())))
		});
		ledger_layout::notice(notice.message, None, undo, move || {
			close.update(|state| state.notice = None)
		})
	});
	let sheet = state
		.sheet
		.clone()
		.map(|sheet| sheet_for(&screen, &state, sheet));
	View()
		.class("h-full w-full")
		.child(
			ScrollView().class("h-full w-full shrink-0").child(
				calm::column(if navigation::full_sidebar_width() {
					"max-w-[76rem]"
				} else {
					"max-w-[56rem]"
				})
					.class("gap-4 pb-6")
					.child(header)
					.children(notice)
					.child(body),
			),
		)
		.children(sheet)
}

/// The payees whose name holds the search, ignoring case.
fn matching<'a>(payees: &'a [(String, String)], query: &str) -> Vec<&'a (String, String)> {
	let needle = query.trim().to_lowercase();
	payees
		.iter()
		.filter(|(_, name)| name.to_lowercase().contains(&needle))
		.collect()
}

fn list(screen: &Screen, state: &State) -> Element {
	let shown = matching(&state.payees, &state.query);
	let search = {
		let state = screen.state;
		View()
			.class("w-full flex-row items-center gap-2 rounded-lg border px-3")
			.class(crate::theme::BORDER_CONTROL)
			.class(crate::theme::BG_PAPER)
			.child(Icon::Search.draw("size-5 shrink-0", crate::theme::INK_3))
			.child(
				TextInput()
					.keyboard(Keyboard::Text)
					.aria_label(En.payees_search())
					.placeholder(En.payees_search())
					.class("min-h-11 min-w-0 flex-1")
					.value(screen.state.with(|state| state.query.clone()))
					.on_change(move |text| {
						let text = text.to_owned();
						state.update(|state| state.query = text);
					}),
			)
	};
	let count = if state.query.trim().is_empty() {
		Text(if state.payees.len() == 1 {
			"1 payee".to_owned()
		} else {
			format!("{} payees", state.payees.len())
		})
	} else {
		Text(En.payees_search_count(shown.len() as i64))
	}
	.class("text-sm")
	.class(crate::theme::TEXT_INK_2);
	let wide = navigation::full_sidebar_width();
	let rows = if shown.is_empty() {
		calm::empty(En.payees_no_match(), None)
	} else {
		View()
			.role(Role::List)
			.aria_label(En.payees_title())
			.class("w-full")
			.children(wide.then(header_row))
			.children(shown.into_iter().map(|payee| row(screen, state, payee, wide)))
	};
	View()
		.class("w-full gap-3")
		.child(search)
		.child(count)
		.child(rows)
}

const NAME: &str = "min-w-0 flex-[3] basis-0";
const DEFAULT: &str = "min-w-0 flex-[2] basis-0";
const YEAR: &str = "w-[11rem] shrink-0 items-end";
const LAST: &str = "w-[6.5rem] shrink-0 items-end";

/// The column names over a wide list of payees.
fn header_row() -> Element {
	let heading = |label: &str, class: &str| {
		View().role(Role::ColumnHeader).class(class).child(
			Text(label.to_owned())
				.class("text-[0.8125rem] font-semibold")
				.class(crate::theme::TEXT_INK_2),
		)
	};
	View()
		.aria_hidden(true)
		.class("relative w-full flex-row items-center gap-3 pb-2")
		.child(calm::row_rule(Rule::Light))
		.child(heading("Payee", NAME).class("pl-[3.25rem]"))
		.child(heading("Default category", DEFAULT))
		.child(heading("Last 12 months", YEAR))
		.child(heading("Last used", LAST))
		.child(View().class("w-11 shrink-0"))
}

/// A payee's year in words: what went out, what came in, and how often.
fn year_words(state: &State, id: &str) -> Option<(String, String)> {
	let stat = state.stats.get(id)?;
	let currency = state.currency.as_deref()?;
	let money = |minor| openbudget_money::format_minor_for_code(minor, currency);
	let figure = match (stat.out_minor, stat.in_minor) {
		(0, inflow) => format!("{} in", money(inflow)),
		(out, 0) => format!("{} out", money(out)),
		(out, inflow) => format!("{} out · {} in", money(out), money(inflow)),
	};
	let times = if stat.count == 1 {
		"1 payment".to_owned()
	} else {
		format!("{} payments", stat.count)
	};
	Some((figure, times))
}

fn last_used(state: &State, id: &str) -> Option<String> {
	let stat = state.stats.get(id)?;
	let date = chrono::NaiveDate::parse_from_str(&stat.last_date, "%Y-%m-%d").ok()?;
	Some(crate::components::calendar::date_label(date))
}

/// A payee's first letter on a small tile in its own hue.
fn avatar(name: &str) -> Element {
	let (fill, ink) = crate::theme::hue_for(name).badge();
	let initial = name
		.trim()
		.chars()
		.next()
		.map(|c| c.to_uppercase().to_string())
		.unwrap_or_default();
	View()
		.aria_hidden(true)
		.class("size-10 shrink-0 items-center justify-center rounded-lg")
		.class(tone_class("bg", fill))
		.child(
			Text(initial)
				.class("text-base font-bold")
				.class(tone_class("text", ink)),
		)
}

fn row(screen: &Screen, state: &State, payee: &(String, String), wide: bool) -> Element {
	let (id, name) = payee.clone();
	let default = match state.rule(&id) {
		Some(rule) => {
			let category = state
				.categories
				.name(&rule.envelope_id)
				.unwrap_or(En.rules_unknown_category());
			let (fill, ink) = crate::theme::hue_for(category).badge();
			let words = if rule.enabled {
				En.payees_default(category)
			} else {
				format!("{} · {}", En.payees_default(category), En.rules_disabled())
			};
			Text(words)
				.class("self-start rounded-md px-2 py-0.5 text-[0.8125rem] font-semibold")
				.class(tone_class("bg", fill))
				.class(tone_class("text", ink))
		}
		// The year's history points to one category: one press makes it
		// the default.
		None if suggested(state, &id).is_some() => {
			let (envelope, category) = suggested(state, &id).unwrap_or_default();
			let hue = crate::theme::hue_for(&category);
			let screen = screen.clone();
			let id = id.clone();
			Pressable(En.payees_use_suggested(&category, &name))
				.test_id("payee-suggested")
				.class("min-h-9 self-start flex-row items-center gap-1.5 rounded-md border px-2 py-0.5")
				.class(tone_class("border", hue.pen))
				.class(tone_class("bg", crate::theme::PAPER))
				.class(crate::theme::HOVER_BG_MIST)
				.unavailable(state.busy.then_some(En.payees_wait()))
				.child(Icon::Add.draw("size-3.5 shrink-0", hue.pen))
				.child(
					Text(En.payees_suggested(category.rsplit(" / ").next().unwrap_or(&category)))
						.class("text-[0.8125rem] font-semibold")
						.class(tone_class("text", hue.pen)),
				)
				.on_press(move || screen.send(Change::Default(id.clone(), Some(envelope.clone()))))
		}
		// On a wide list the empty cell is the way to fill it.
		None if wide => {
			let screen = screen.clone();
			let (id, name) = (id.clone(), name.clone());
			// Quiet, so a suggested category is what stands out in the column.
			Pressable(En.payees_default_for(&name))
				.class("min-h-9 self-start flex-row items-center rounded-md px-1")
				.class(crate::theme::HOVER_BG_MIST)
				.child(
					Text(En.payees_set_category())
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				)
				.unavailable(state.busy.then_some(En.payees_wait()))
				.on_press(move || {
					screen.open(Some(Sheet::Default {
						id: id.clone(),
						name: name.clone(),
					}))
				})
		}
		None => Text(En.payees_no_default())
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
	};
	let year = year_words(state, &id);
	let open = {
		let screen = screen.clone();
		let (id, name) = (id.clone(), name.clone());
		move || {
			screen.open(Some(Sheet::Actions {
				id: id.clone(),
				name: name.clone(),
			}))
		}
	};
	let more = ledger_layout::icon_button(&En.payees_actions_for(&name), Icon::More)
		.unavailable(state.busy.then_some(En.payees_wait()))
		.on_press(open);
	if wide {
		let muted = |text: String| {
			Text(text)
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2)
		};
		let (figure, times) = year.unwrap_or_else(|| ("Nothing this year".to_owned(), String::new()));
		return View()
			.role(Role::ListItem)
			.test_id(format!("payee-{id}"))
			.class("relative min-h-14 w-full flex-row items-center gap-3 py-1.5")
			.child(calm::row_rule(Rule::Light))
			.child(
				View()
					.class(NAME)
					.class("flex-row items-center gap-3")
					.child(avatar(&name))
					.child(Text(name.clone()).class("min-w-0 shrink text-base font-bold")),
			)
			.child(View().class(DEFAULT).child(default))
			.child(
				View()
					.class(YEAR)
					.child(Text(figure).class(crate::theme::FIGURES).class("text-sm font-semibold"))
					.children((!times.is_empty()).then(|| muted(times))),
			)
			.child(
				View()
					.class(LAST)
					.child(muted(last_used(state, &id).unwrap_or_else(|| "–".to_owned()))),
			)
			.child(more);
	}
	// On a phone, a payee without a default shows its year instead.
	let second = match (state.rule(&id).is_some() || suggested(state, &id).is_some(), year) {
		(false, Some((figure, times))) => Text(format!("{figure} · {times}"))
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		_ => default,
	};
	View()
		.role(Role::ListItem)
		.test_id(format!("payee-{id}"))
		.class("relative w-full flex-row items-center gap-3 py-2.5")
		.child(calm::row_rule(Rule::Light))
		.child(avatar(&name))
		.child(
			View()
				.class("min-w-0 flex-1 gap-1")
				.child(Text(name.clone()).class("w-full text-base font-bold"))
				.child(second),
		)
		.child(more)
}

/// The suggested category for `id`, with its name, while it has no default
/// and the category still exists.
fn suggested(state: &State, id: &str) -> Option<(String, String)> {
	if state.rule(id).is_some() {
		return None;
	}
	let envelope = state.suggestions.get(id)?;
	let name = state.categories.name(envelope)?;
	Some((envelope.clone(), name.to_owned()))
}

/// The things one payee can have done to it, one per line.
fn actions(screen: &Screen, state: &State, id: &str, name: &str) -> Element {
	let wait = state.busy.then_some(En.payees_wait());
	let act = |label: &str, aria: String, sheet: Sheet, danger: bool| {
		let screen = screen.clone();
		Pressable(aria)
			.class("min-h-12 w-full flex-row items-center rounded-lg px-3")
			.class(crate::theme::HOVER_BG_MIST)
			.unavailable(wait)
			.child(
				Text(label.to_owned())
					.class("text-base font-semibold")
					.class(if danger {
						crate::theme::TEXT_OVERSPENT_PEN
					} else {
						crate::theme::TEXT_BALLPOINT
					}),
			)
			.on_press(move || screen.open(Some(sheet.clone())))
	};
	let (id, name) = (id.to_owned(), name.to_owned());
	View()
		.class("w-full gap-1")
		.child(act(
			En.rules_category(),
			En.payees_default_for(&name),
			Sheet::Default {
				id: id.clone(),
				name: name.clone(),
			},
			false,
		))
		.child(act(
			En.payees_rename(),
			En.payees_rename_named(&name),
			Sheet::Rename {
				id: id.clone(),
				name: name.clone(),
				text: name.clone(),
			},
			false,
		))
		.child(act(
			En.payees_merge(),
			En.payees_merge_named(&name),
			Sheet::Merge {
				id: id.clone(),
				name: name.clone(),
				target: None,
			},
			false,
		))
		.child(act(
			En.payees_delete(),
			En.payees_delete_named(&name),
			Sheet::Delete {
				id: id.clone(),
				name: name.clone(),
			},
			true,
		))
}

fn buttons(screen: &Screen, primary: Element, reason: Option<String>, cancel: &str) -> Element {
	let close = screen.clone();
	View()
		.class("flex-row flex-wrap items-center gap-3")
		.child(calm::primary_with_reason(primary, reason))
		.child(calm::action(cancel.to_owned()).on_press(move || close.open(None)))
}

/// The add and rename form: one name field, Save and Cancel. `renaming`
/// is the payee's ID and current name.
fn name_sheet(
	screen: &Screen,
	wait: Option<String>,
	renaming: Option<(String, String)>,
	name: String,
) -> (String, ledger_layout::Form, Element) {
	let field = {
		let state = screen.state;
		TextInput()
			.keyboard(Keyboard::Text)
			.value(name.clone())
			.on_change(move |value| {
				let value = value.to_owned();
				state.update(|state| {
					match &mut state.sheet {
						Some(Sheet::Add { name }) => *name = value,
						Some(Sheet::Rename { text, .. }) => *text = value,
						_ => {}
					}
				})
			})
	};
	let typed = name.trim().to_owned();
	let submit = {
		let screen = screen.clone();
		let renaming = renaming.clone();
		let typed = typed.clone();
		move || {
			if typed.is_empty() {
				return;
			}
			screen.send(match &renaming {
				Some((id, _)) => Change::Rename(id.clone(), typed.clone()),
				None => Change::Create(typed.clone()),
			})
		}
	};
	let reason = wait.or_else(|| typed.is_empty().then(|| En.payees_name_needed().to_owned()));
	let save = SketchPrimary(En.payees_save()).on_press(submit.clone());
	let title = match &renaming {
		Some((_, old)) => En.payees_rename_named(old),
		None => En.payees_add_title().to_owned(),
	};
	let body = View()
		.class("gap-4")
		.child(View().class("flex-row").child(calm::sheet_title(&title)))
		.child(labeled_editor(
			En.payees_name(),
			calm_forms::submits(field, submit),
			19,
		))
		.child(buttons(screen, save, reason, En.payees_cancel()));
	(title, ledger_layout::Form::Fit, body)
}

fn sheet_for(screen: &Screen, state: &State, sheet: Sheet) -> Element {
	let close = screen.clone();
	let wait = state.busy.then(|| En.payees_wait().to_owned());
	let (title, form, body) = match sheet {
		Sheet::Add { name } => name_sheet(screen, wait.clone(), None, name),
		Sheet::Rename { id, name, text } => {
			name_sheet(screen, wait.clone(), Some((id, name)), text)
		}
		Sheet::Merge { id, name, target } => {
			let others: Vec<_> = state
				.payees
				.iter()
				.filter(|(other, _)| *other != id)
				.cloned()
				.collect();
			let choices = others.iter().map(|(other, label)| {
				let state = screen.state;
				let other = other.clone();
				calm_forms::choice(label, target.as_deref() == Some(other.as_str())).on_press(
					move || {
						let other = other.clone();
						state.update(|state| {
							if let Some(Sheet::Merge { target, .. }) = &mut state.sheet {
								*target = Some(other);
							}
						})
					},
				)
			});
			let confirm = {
				let screen = screen.clone();
				let (id, target) = (id.clone(), target.clone());
				SketchPrimary(En.payees_merge_confirm()).on_press(move || {
					if let Some(target) = target.clone() {
						screen.send(Change::Merge(id.clone(), target));
					}
				})
			};
			let reason = wait
				.clone()
				.or_else(|| target.is_none().then(|| En.rules_choose_both().to_owned()));
			let title = En.payees_merge_into(&name);
			let body = View()
				.class("gap-4")
				.child(View().class("flex-row").child(calm::sheet_title(&title)))
				.child(
					Text(En.payees_merge_hint(&name))
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				)
				.children(
					others
						.is_empty()
						.then(|| calm::empty(En.payees_merge_none(), None)),
				)
				.children((!others.is_empty()).then(|| {
					calm_forms::radio_group(En.payees_merge_into(&name), "gap-1", choices)
				}))
				.child(buttons(screen, confirm, reason, En.payees_cancel()));
			(title, ledger_layout::Form::Full, body)
		}
		Sheet::Delete { id, name } => {
			let confirm = {
				let screen = screen.clone();
				let (id, name) = (id.clone(), name.clone());
				SketchPrimary(En.payees_delete_yes())
					.on_press(move || screen.send(Change::Delete(id.clone(), name.clone())))
			};
			let title = En.payees_delete_named(&name);
			let body = View()
				.class("gap-4")
				.child(Text(En.payees_delete_confirm(&name)).class("text-base"))
				.child(buttons(screen, confirm, wait.clone(), En.payees_keep()));
			(title, ledger_layout::Form::Dialog, body)
		}
		Sheet::Actions { id, name } => {
			let body = View()
				.class("gap-3")
				.child(
					View()
						.class("flex-row items-center gap-3")
						.child(avatar(&name))
						.child(calm::sheet_title(&name)),
				)
				.child(actions(screen, state, &id, &name))
				.child(calm::action(En.payees_cancel()).on_press({
					let close = close.clone();
					move || close.open(None)
				}));
			(name.clone(), ledger_layout::Form::Dialog, body)
		}
		Sheet::Default { id, name } => {
			let current = state.rule(&id).map(|rule| rule.envelope_id.clone());
			let pick = |category: Option<String>| {
				let screen = screen.clone();
				let id = id.clone();
				move || screen.send(Change::Default(id.clone(), category.clone()))
			};
			let choices = std::iter::once(
				calm_forms::choice(En.payees_default_none(), current.is_none())
					.on_press(pick(None)),
			)
			.chain(state.categories.choices.iter().map(|(category, label)| {
				calm_forms::choice(label, current.as_deref() == Some(category.as_str()))
					.on_press(pick(Some(category.clone())))
			}));
			let title = En.payees_default_for(&name);
			let body = View()
				.class("gap-4")
				.child(View().class("flex-row").child(calm::sheet_title(&title)))
				.child(
					Text(En.payees_default_hint())
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				)
				.child(calm_forms::radio_group(title.clone(), "gap-1", choices))
				.children(state.busy.then(|| calm::status(En.payees_saving())))
				.child(calm::action(En.payees_cancel()).on_press({
					let close = close.clone();
					move || close.open(None)
				}));
			(title, ledger_layout::Form::Full, body)
		}
	};
	ledger_layout::sheet(
		&title,
		"payees-sheet",
		form,
		ledger_layout::pane(body),
		move || close.open(None),
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn payee(id: &str, name: &str) -> (String, String) {
		(id.to_owned(), name.to_owned())
	}

	#[test]
	fn search_matches_any_part_of_the_name_ignoring_case() {
		let payees = [
			payee("1", "Whole Foods"),
			payee("2", "Amazon"),
			payee("3", "Netflix"),
		];
		let names = |query: &str| {
			matching(&payees, query)
				.into_iter()
				.map(|(_, name)| name.as_str())
				.collect::<Vec<_>>()
		};
		assert_eq!(names(""), ["Whole Foods", "Amazon", "Netflix"]);
		assert_eq!(names("FOOD"), ["Whole Foods"]);
		assert_eq!(names(" net "), ["Netflix"]);
		assert!(names("tesco").is_empty());
	}
}
