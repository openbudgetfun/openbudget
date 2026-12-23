//! Transaction rules: one per payee, naming the category its spending goes
//! to. When the payee is chosen while entering a transaction, or a bank file
//! is imported, the rule fills in the category; a category picked by hand
//! always stays as picked.
//!
//! The list reads payees and the month's categories only to name each rule,
//! so either failing leaves the rules on screen under "Unknown payee" or
//! "Unknown category" rather than blanking the screen.

use chrono::Datelike;
use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::BudgetMonth;
use openbudget_api::RuleSuggestion;
use openbudget_api::TransactionRule;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::index::More;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::navigation;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::entity_today;
use crate::services::session;
use crate::services::tasks;
use crate::theme::GUTTER;

#[cfg(test)]
thread_local! {
	/// Tests opt in to the suggestions read: the fakes of other tests
	/// answer each request in turn.
	pub(crate) static READS_SUGGESTIONS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the screen asks for rules the history points to.
fn reads_suggestions() -> bool {
	#[cfg(test)]
	return READS_SUGGESTIONS.get();
	#[cfg(not(test))]
	true
}

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Rules {
	pub entity_id: String,
}

impl Rules {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
		}
	}
}

/// The categories a rule or a payee's default can point at, as
/// "Group / Category" so two categories with one name stay apart: the
/// visible ones to choose from, and every one to name an existing rule.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Categories {
	pub(crate) choices: Vec<(String, String)>,
	pub(crate) names: Vec<(String, String)>,
}

impl Categories {
	pub(crate) fn from_month(month: &BudgetMonth) -> Self {
		let mut categories = Self::default();
		for row in &month.envelopes {
			let Some(id) = row.envelope.id.clone() else {
				continue;
			};
			let group = month
				.categories
				.iter()
				.find(|group| group.id.as_deref() == Some(row.envelope.category_id.as_str()));
			let label = match group {
				Some(group) => format!("{} / {}", group.name, row.envelope.name),
				None => row.envelope.name.clone(),
			};
			if !row.envelope.is_hidden && group.is_none_or(|group| !group.is_hidden) {
				categories.choices.push((id.clone(), label.clone()));
			}
			categories.names.push((id, label));
		}
		categories
	}

	pub(crate) fn name(&self, id: &str) -> Option<&str> {
		self.names
			.iter()
			.find(|(key, _)| key == id)
			.map(|(_, name)| name.as_str())
	}
}

/// This month's key, `YYYYMM`, in the budget's own time zone.
pub(crate) fn month_key(session: &session::Session, entity_id: &str) -> Option<i32> {
	let today = session
		.budget_entity(entity_id)
		.and_then(|entity| entity_today(&entity.time_zone))
		.or_else(|| entity_today("UTC"))?;
	Some(today.year() * 100 + today.month() as i32)
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Load {
	#[default]
	Pending,
	Ready,
	Failed,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Show {
	#[default]
	All,
	Enabled,
	Disabled,
}

#[derive(Clone, PartialEq)]
enum Sheet {
	Add {
		payee: Option<String>,
		category: Option<String>,
		search: String,
	},
	Delete {
		rule: String,
		payee: String,
	},
}

#[derive(Clone, Default)]
struct State {
	rules: Vec<TransactionRule>,
	/// Rules the year's history points to, read beside the rules.
	suggestions: Vec<RuleSuggestion>,
	/// Each payee's ID and name.
	payees: Vec<(String, String)>,
	categories: Categories,
	load: Load,
	show: Show,
	sheet: Option<Sheet>,
	busy: bool,
	notice: Option<String>,
}

#[derive(Clone)]
struct Screen {
	route: Rules,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	state: RwSignal<State>,
}

impl Screen {
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.navigation.current() == AppRoute::Rules(self.route.clone())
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
			let (rules, payees, month, suggestions) = futures::join!(
				session.request(|client, token| {
					let entity = entity.clone();
					async move { client.list_transaction_rules(&token, &entity).await }
				}),
				session.request(|client, token| {
					let entity = entity.clone();
					async move { client.list_payees(&token, &entity).await }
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
				async {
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
				},
			);
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				match rules {
					Ok(rules) => {
						state.rules = rules;
						state.load = Load::Ready;
					}
					Err(_) => state.load = Load::Failed,
				}
				// Names only: the rules show without them.
				if let Ok(payees) = payees {
					state.payees = payees
						.into_iter()
						.filter_map(|payee| Some((payee.id?, payee.name)))
						.collect();
				}
				if let Some(month) = month {
					state.categories = Categories::from_month(&month);
				}
				if let Some(suggestions) = suggestions {
					state.suggestions = suggestions;
				}
			});
		});
	}

	fn payee_name(&self, state: &State, id: &str) -> String {
		state.payees.iter().find(|(key, _)| key == id).map_or_else(
			|| En.rules_unknown_payee().to_owned(),
			|(_, name)| name.clone(),
		)
	}

	/// Sends one change, then reads the rules again. `done` is announced on
	/// success and `failed` otherwise.
	fn write<F, Fut>(&self, done: &'static str, failed: &'static str, send: F)
	where
		F: Fn(openbudget_api::Client, String) -> Fut + Clone + Send + Sync + 'static,
		Fut: std::future::Future<Output = Result<TransactionRule, openbudget_api::Error>>,
	{
		if !self.active() || self.state.with_untracked(|state| state.busy) {
			return;
		}
		self.state.update(|state| {
			state.busy = true;
			state.notice = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen.session.request(send).await;
			if !screen.active() {
				return;
			}
			let ok = result.is_ok();
			screen.state.update(|state| {
				state.busy = false;
				state.notice = Some(if ok { done } else { failed }.to_owned());
				if ok {
					state.sheet = None;
				}
			});
			if ok {
				screen.load();
			}
		});
	}

	fn create(&self, payee: String, category: String) {
		let entity = self.route.entity_id.clone();
		self.write(
			En.rules_created(),
			En.rules_create_failed(),
			move |client, token| {
				let (entity, payee, category) = (entity.clone(), payee.clone(), category.clone());
				async move {
					client
						.create_transaction_rule(&token, &entity, &payee, &category)
						.await
				}
			},
		);
	}

	/// Adds every suggestion in one go, stopping at the first refusal.
	fn create_all(&self, pairs: Vec<(String, String)>) {
		let entity = self.route.entity_id.clone();
		self.write(
			En.rules_created_all(),
			En.rules_create_failed(),
			move |client, token| {
				let (entity, pairs) = (entity.clone(), pairs.clone());
				async move {
					let mut made = None;
					for (payee, category) in &pairs {
						made = Some(
							client
								.create_transaction_rule(&token, &entity, payee, category)
								.await?,
						);
					}
					made.ok_or(openbudget_api::Error::InvalidPayload)
				}
			},
		);
	}

	fn toggle(&self, rule: String, enabled: bool) {
		self.write("", En.rules_toggle_failed(), move |client, token| {
			let rule = rule.clone();
			async move {
				client
					.update_transaction_rule(&token, &rule, None, Some(enabled))
					.await
			}
		});
	}

	fn delete(&self, rule: String) {
		self.write(
			En.rules_deleted(),
			En.rules_delete_failed(),
			move |client, token| {
				let rule = rule.clone();
				async move { client.delete_transaction_rule(&token, &rule).await }
			},
		);
	}

	fn open(&self, sheet: Option<Sheet>) {
		self.state.update(|state| state.sheet = sheet);
	}
}

#[component]
pub fn Page(route: &Rules, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (&route.entity_id, generation, "rules");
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
	// While suggestions stand in for the first rules, adding them all is
	// the main step, so adding one by hand steps back to an outline.
	let suggesting = state.rules.is_empty() && !state.suggestions.is_empty();
	let add = {
		let screen = screen.clone();
		if suggesting {
			crate::components::sketch::SketchButton(En.rules_add())
		} else {
			SketchPrimary(En.rules_add())
		}
			.class("w-full min-[600px]:w-auto shrink-0")
			.unavailable(state.busy.then_some(En.rules_wait()))
			.on_press(move || {
				screen.open(Some(Sheet::Add {
					payee: None,
					category: None,
					search: String::new(),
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
						.child(calm::title_in(En.rules_title(), crate::theme::INDIGO))
						.child(
							Text(En.rules_intro())
								.class("max-w-2xl text-sm min-[900px]:text-base")
								.class(crate::theme::LARGE_LEADING)
								.class(crate::theme::TEXT_INK_2),
						),
				)
				.child(add),
		);
	let body = match state.load {
		Load::Pending if state.rules.is_empty() => calm::status(En.rules_loading()),
		Load::Failed => {
			let screen = screen.clone();
			calm::error_retry(En.rules_load_failed(), move || screen.load())
		}
		// With suggestions, they are the empty state: a short line says
		// there are no rules yet and the cards offer the first ones.
		_ if state.rules.is_empty() => match suggested(&screen, &state) {
			// Under them, where the rules will be listed, a line says
			// there are none yet, so the page shows both halves of its job.
			Some(cards) => View()
				.class("w-full gap-4")
				.test_id("rule-list-empty")
				.child(cards)
				.child(
					View()
						.class("w-full gap-2 pt-2")
						.child(calm::section_heading(En.rules_yours_title()))
						.child(calm::empty_card(
							Icon::Pen,
							crate::theme::INDIGO,
							En.rules_empty(),
							None,
						)),
				),
			None => calm::empty_card(Icon::Pen, crate::theme::INDIGO, En.rules_empty(), None)
				.test_id("rule-list-empty"),
		},
		_ => View()
			.class("w-full gap-4")
			.children(suggested(&screen, &state))
			.child(list(&screen, &state)),
	};
	let notice = state
		.notice
		.clone()
		.filter(|notice| !notice.is_empty())
		.map(|notice| {
			let close = screen.state;
			ledger_layout::notice(notice, None, None, move || {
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

/// Suggestions whose payee and category can both be named: one sticker per
/// rule, each added with a tap, and all of them at once.
fn suggested(screen: &Screen, state: &State) -> Option<Element> {
	let known = state
		.suggestions
		.iter()
		.filter(|s| !state.rules.iter().any(|r| r.payee_id == s.payee_id))
		.filter_map(|s| {
			let payee = state.payees.iter().find(|(id, _)| *id == s.payee_id)?.1.clone();
			let category = state.categories.name(&s.envelope_id)?.to_owned();
			Some((s.clone(), payee, category))
		})
		.collect::<Vec<_>>();
	if known.is_empty() {
		return None;
	}
	let wait = state.busy.then_some(En.payees_wait());
	let cards = known.iter().enumerate().map(|(index, (s, payee, category))| {
		let add = {
			let screen = screen.clone();
			let (p, c) = (s.payee_id.clone(), s.envelope_id.clone());
			calm::action(En.rules_add_one())
				.aria_label(En.rules_add_for(payee))
				.unavailable(wait)
				.on_press(move || screen.create(p.clone(), c.clone()))
		};
		// Each card wears its category's colour, so a page of them reads
		// as where the money goes; the category name sits on paper.
		let hue = crate::theme::hue_for(category);
		let face = View()
			.class("w-full gap-2 px-4 py-3")
			.child(
				View()
					.class("w-full flex-row flex-wrap items-center gap-2")
					.child(Text(payee.clone()).class("text-base font-bold"))
					.child(Icon::ArrowRight.draw("size-4 shrink-0", crate::theme::INK_3))
					.child(
						Text(category.clone())
							.class("rounded-md border px-2 py-0.5 text-[0.8125rem] font-semibold")
							.class(crate::theme::BG_PAPER)
							.class(tone_class("border", hue.pen))
							.class(tone_class("text", hue.pen)),
					),
			)
			.child(
				Text(En.rules_suggestion_count(s.count as i64))
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2),
			)
			.child(add.class("self-start"));
		// In the wide grid a row of cards shares one height; in the phone's
		// single column each card keeps its own.
		if navigation::full_sidebar_width() {
			crate::components::sketch::tall_sticker(hue, 61 + index as i64, face)
		} else {
			crate::components::sketch::sticker(hue, 61 + index as i64, face)
		}
	});
	let pairs = known
		.iter()
		.map(|(s, _, _)| (s.payee_id.clone(), s.envelope_id.clone()))
		.collect::<Vec<_>>();
	// With no rules yet, adding the suggestions is the page's main step.
	let lead = state.rules.is_empty();
	let all = {
		let screen = screen.clone();
		let label = En.rules_add_all(known.len() as i64);
		if lead {
			crate::components::sketch::SketchPrimary(label)
		} else {
			crate::components::sketch::SketchButton(label)
		}
			.class("w-full shrink-0 min-[600px]:w-auto")
			.unavailable(wait)
			.on_press(move || screen.create_all(pairs.clone()))
	};
	Some(
		View()
			.role(Role::Group)
			.aria_label(En.rules_suggested_title())
			.class("w-full gap-3")
			.child(
				View()
					.class("w-full flex-row flex-wrap items-end justify-between gap-x-6 gap-y-3")
					.child(
						View()
							.class("min-w-0 flex-1 gap-1")
							.child(calm::section_heading(En.rules_suggested_title()))
							.child(
								Text(En.rules_suggested_hint())
									.class("text-sm")
									.class(crate::theme::TEXT_INK_2),
							),
					)
					.children((known.len() > 1).then_some(all)),
			)
			.child(
				View()
					.class("w-full gap-3 min-[900px]:grid min-[900px]:grid-cols-2 min-[1100px]:grid-cols-3")
					.children(cards),
			),
	)
}

fn list(screen: &Screen, state: &State) -> Element {
	let enabled = state.rules.iter().filter(|rule| rule.enabled).count();
	let disabled = state.rules.len() - enabled;
	let shown: Vec<_> = state
		.rules
		.iter()
		.filter(|rule| {
			match state.show {
				Show::All => true,
				Show::Enabled => rule.enabled,
				Show::Disabled => !rule.enabled,
			}
		})
		.collect();
	let metric = |label: &str, value: usize| {
		View()
			.class("min-w-0 flex-1 gap-0.5 rounded-lg border px-3 py-2")
			.class(crate::theme::BORDER_RULE)
			.class(crate::theme::BG_MIST)
			.child(Text(label.to_owned()).class("text-[0.8125rem] font-semibold"))
			.child(
				Text(value.to_string())
					.class(crate::theme::FIGURES)
					.class("text-xl"),
			)
	};
	let summary = View()
		.test_id("rules-summary")
		.class("w-full gap-2")
		.child(
			Text(En.rules_summary(state.rules.len() as i64))
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.child(
			View()
				.class("w-full flex-row gap-3")
				.child(metric(En.rules_enabled(), enabled))
				.child(metric(En.rules_disabled(), disabled)),
		);
	let chips = View()
		.role(Role::Group)
		.aria_label(En.rules_filters())
		.class("flex-row flex-wrap gap-2")
		.children(
			[
				(Show::All, En.rules_all()),
				(Show::Enabled, En.rules_enabled()),
				(Show::Disabled, En.rules_disabled()),
			]
			.map(|(show, label)| {
				let state = screen.state;
				ledger_layout::chip(
					label,
					label.to_owned(),
					state.with(|s| s.show) == show,
					None,
				)
				.on_press(move || state.update(|state| state.show = show))
			}),
		);
	let rows = if shown.is_empty() {
		calm::empty(En.rules_no_match(), None)
	} else {
		View()
			.role(Role::List)
			.aria_label(En.rules_title())
			.class("w-full")
			.children(shown.into_iter().map(|rule| row(screen, state, rule)))
	};
	View()
		.class("w-full gap-4")
		.child(summary)
		.child(chips)
		.child(rows)
}

fn row(screen: &Screen, state: &State, rule: &TransactionRule) -> Element {
	let payee = screen.payee_name(state, &rule.payee_id);
	let category = state
		.categories
		.name(&rule.envelope_id)
		.unwrap_or(En.rules_unknown_category())
		.to_owned();
	let toggle = {
		let screen = screen.clone();
		let id = rule.id.clone();
		calm_forms::check(En.rules_toggle_named(&payee), rule.enabled, move |on| {
			screen.toggle(id.clone(), on)
		})
		.unavailable(state.busy.then_some(En.rules_wait()))
	};
	let delete = {
		let screen = screen.clone();
		let (id, name) = (rule.id.clone(), payee.clone());
		calm::action(En.payees_delete())
			.aria_label(En.rules_delete_named(&payee))
			.class(crate::theme::TEXT_OVERSPENT_PEN)
			.unavailable(state.busy.then_some(En.rules_wait()))
			.on_press(move || {
				screen.open(Some(Sheet::Delete {
					rule: id.clone(),
					payee: name.clone(),
				}))
			})
	};
	View()
		.role(Role::ListItem)
		.test_id(format!("rule-{}", rule.id))
		.class("relative w-full flex-row flex-wrap items-center gap-x-4 gap-y-1 py-2")
		.child(calm::row_rule(Rule::Light))
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				.child(Text(payee.clone()).class("text-base font-bold"))
				.child(
					Text(category)
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				)
				.child(
					Text(if rule.enabled {
						En.rules_enabled()
					} else {
						En.rules_disabled()
					})
					.class("text-[0.8125rem] font-semibold")
					.class(if rule.enabled {
						crate::theme::TEXT_FUNDED_PEN
					} else {
						crate::theme::TEXT_INK_3
					}),
				),
		)
		.child(
			View()
				.class("flex-row items-center gap-2")
				.child(toggle)
				.child(delete),
		)
}

fn sheet_for(screen: &Screen, state: &State, sheet: Sheet) -> Element {
	let close = screen.clone();
	match sheet {
		Sheet::Add {
			payee,
			category,
			search,
		} => {
			let set = |edit: fn(&mut Option<String>, &mut Option<String>, String),
			           value: String| {
				let state = screen.state;
				move || {
					let value = value.clone();
					state.update(|state| {
						if let Some(Sheet::Add {
							payee, category, ..
						}) = &mut state.sheet
						{
							edit(payee, category, value);
						}
					})
				}
			};
			let needle = search.trim().to_lowercase();
			let payees = state
				.payees
				.iter()
				.cloned()
				.filter(|(_, name)| name.to_lowercase().contains(&needle))
				.map(|(id, name)| {
					calm_forms::choice(&name, payee.as_deref() == Some(id.as_str()))
						.on_press(set(|payee, _, id| *payee = Some(id), id))
				});
			let categories = state.categories.choices.iter().map(|(id, name)| {
				calm_forms::choice(name, category.as_deref() == Some(id.as_str()))
					.on_press(set(|_, category, id| *category = Some(id), id.clone()))
			});
			let search_field = {
				let state = screen.state;
				TextInput()
					.keyboard(Keyboard::Text)
					.value(search.clone())
					.on_change(move |text| {
						let text = text.to_owned();
						state.update(|state| {
							if let Some(Sheet::Add { search, .. }) = &mut state.sheet {
								*search = text;
							}
						})
					})
			};
			let reason = if state.busy {
				Some(En.rules_wait().to_owned())
			} else if payee.is_none() || category.is_none() {
				Some(En.rules_choose_both().to_owned())
			} else {
				None
			};
			let save = {
				let screen = screen.clone();
				let chosen = payee.clone().zip(category.clone());
				SketchPrimary(En.rules_save()).on_press(move || {
					if let Some((payee, category)) = chosen.clone() {
						screen.create(payee, category);
					}
				})
			};
			let body = View()
				.class("gap-4")
				.child(
					View()
						.class("flex-row")
						.child(calm::sheet_title(En.rules_add_title())),
				)
				.children(
					state
						.payees
						.is_empty()
						.then(|| calm::empty(En.rules_no_payees(), None)),
				)
				.children((!state.payees.is_empty()).then(|| {
					View()
						.class("gap-2")
						.child(crate::components::sketch::labeled_editor(
							En.payees_search(),
							search_field,
							11,
						))
						.child(Text(En.rules_payee()).class("text-base font-semibold"))
						.child(calm_forms::radio_group(En.rules_payee(), "gap-1", payees))
				}))
				.child(
					View()
						.class("gap-2")
						.child(Text(En.rules_category()).class("text-base font-semibold"))
						.child(calm_forms::radio_group(
							En.rules_category(),
							"gap-1",
							categories,
						)),
				)
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-3")
						.child(calm::primary_with_reason(save, reason))
						.child(calm::action(En.rules_cancel()).on_press({
							let close = close.clone();
							move || close.open(None)
						})),
				);
			ledger_layout::sheet(
				En.rules_add_title(),
				"rules-add-sheet",
				ledger_layout::Form::Full,
				ledger_layout::pane(body),
				move || close.open(None),
			)
		}
		Sheet::Delete { rule, payee } => {
			let confirm = {
				let screen = screen.clone();
				SketchPrimary(En.rules_delete_yes())
					.unavailable(state.busy.then_some(En.rules_wait()))
					.on_press(move || screen.delete(rule.clone()))
			};
			let body = View()
				.class("gap-4")
				.child(Text(En.rules_delete_confirm(&payee)).class("text-base"))
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-3")
						.child(confirm)
						.child(calm::action(En.rules_keep()).on_press({
							let close = close.clone();
							move || close.open(None)
						})),
				);
			ledger_layout::sheet(
				En.rules_delete_yes(),
				"rules-delete-sheet",
				ledger_layout::Form::Dialog,
				ledger_layout::pane(body),
				move || close.open(None),
			)
		}
	}
}
