//! Choosing a budget, and starting a new one.
//!
//! Budget names and destinations are ready as soon as the list loads.
//! Optional figures can arrive later or fail independently. Switching from
//! inside a budget keeps the screen: Accounts opens Accounts in the budget
//! chosen, where that budget has it.
mod badges;
mod delete;
#[cfg(test)]
mod tests;
pub(crate) mod worth;
use crate::remember_keyed;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::Entity;
use openbudget_api::EntityKind;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::budget_navigation::books_available;
use crate::components::budget_navigation::sign_out;
use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::nest::lockup;
use crate::components::sketch::HandButton;
use crate::navigation;
use crate::routes::Accounts;
use crate::routes::Assistant;
use crate::routes::Books;
use crate::routes::Create;
use crate::routes::Login;
use crate::routes::More;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::Recurring;
use crate::routes::Reflect;
use crate::routes::Route;
use crate::routes::Tax;
use crate::routes::YourAi;
use crate::services::session;
use crate::services::setup::Step;
use crate::services::tasks;
use crate::theme::*;

#[derive(Clone)]
enum BudgetsState {
	Loading,
	Failed,
	Ready(Vec<Entity>),
}

/// The steps for connecting Monzo, which `/banks/monzo` asks for.
const MONZO: &str = "monzo";
/// Those for connecting banks with a setup token, which `/banks/token`
/// asks for.
const BANK_TOKEN: &str = "bank-token";

/// The budget a route comes from, and the screen it wants of the next one.
fn wanted(route: Route) -> (Option<String>, Option<String>) {
	match route {
		Route::Budgets(route) => (route.from, route.to),
		Route::ConnectMonzo(_) => (None, Some(MONZO.to_owned())),
		Route::ConnectToken => (None, Some(BANK_TOKEN.to_owned())),
		_ => (None, None),
	}
}

/// The screens a switch can keep, by the name the switcher passes.
pub(crate) fn section_route(section: Option<&str>, budget: &Entity) -> Route {
	let entity_id = budget.id.clone().unwrap_or_default();
	match section {
		Some("accounts") => Accounts::new(entity_id).into(),
		Some("reflect") => Reflect::new(entity_id).into(),
		Some("recurring") => Recurring::new(entity_id).into(),
		Some("guide") => Assistant { entity_id }.into(),
		Some("your-ai") => YourAi::new(entity_id).into(),
		Some("taxes") => Tax { entity_id }.into(),
		Some("books") if books_available(budget) => Books::new(entity_id).into(),
		Some("more") => More { entity_id }.into(),
		Some(MONZO) => Accounts::new(entity_id).with_sheet(MONZO).into(),
		Some(BANK_TOKEN) => Accounts::new(entity_id).with_sheet(BANK_TOKEN).into(),
		_ => Plan::new(entity_id).into(),
	}
}

/// The name of the screen a route shows, for the switcher to pass on.
pub(crate) fn section_of(route: &Route) -> Option<&'static str> {
	Some(match route {
		Route::Plan(_) => "plan",
		Route::Accounts(_) | Route::Import(_) | Route::Transfer(_) | Route::Spending(_) => {
			"accounts"
		}
		Route::Reflect(_) => "reflect",
		Route::Recurring(_) | Route::RecurringCalendar(_) => "recurring",
		Route::Assistant(_) => "guide",
		Route::YourAi(_) => "your-ai",
		Route::Tax(_) | Route::TaxProfile(_) => "taxes",
		Route::Books(_)
		| Route::Journals(_)
		| Route::JournalDetail(_)
		| Route::JournalEdit(_)
		| Route::JournalNew(_)
		| Route::JournalManual(_)
		| Route::JournalBank(_)
		| Route::JournalReceipt(_)
		| Route::Receipts(_) => "books",
		Route::More(_)
		| Route::InboxReceipts(_)
		| Route::CutSpending(_)
		| Route::Dashboards(_)
		| Route::Widget(_)
		| Route::Gallery(_)
		| Route::FinesAndFees(_)
		| Route::Payees(_)
		| Route::Plans(_)
		| Route::Rules(_)
		| Route::Post(_)
		| Route::AppImport(_)
		| Route::AccountSettings(_)
		| Route::Notifications(_)
		| Route::DeleteAccount(_) => "more",
		_ => return None,
	})
}

/// Each budget's last six months, oldest first, for its card on a desk.
type Figures = std::collections::HashMap<String, Vec<openbudget_api::BudgetSummary>>;

#[cfg(test)]
thread_local! {
	/// Tests on a phone-sized window opt in to the figures read, so the
	/// strict fakes of every other phone test stay as they are.
	pub(crate) static PHONE_FIGURES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the cards read their months: always in the app, and in tests on
/// a desk or where a phone test asks for them.
fn reads_figures() -> bool {
	#[cfg(test)]
	{
		navigation::table_width() || PHONE_FIGURES.with(std::cell::Cell::get)
	}
	#[cfg(not(test))]
	{
		true
	}
}

/// Reads the months each budget's card draws.
fn load_figures(session: session::Session, budgets: Vec<Entity>, figures: RwSignal<Figures>) {
	use chrono::Datelike;
	for budget in budgets {
		let Some(id) = budget.id.clone() else {
			continue;
		};
		let Some(today) = crate::services::entity_today(&budget.time_zone) else {
			continue;
		};
		let key = |date: chrono::NaiveDate| date.year() * 100 + date.month() as i32;
		let first = today
			.with_day(1)
			.and_then(|day| day.checked_sub_months(chrono::Months::new(5)))
			.unwrap_or(today);
		let (first, last) = (key(first), key(today));
		let session = session.clone();
		tasks::spawn(async move {
			let entity = id.clone();
			let result = session
				.request(move |client, token| {
					let entity = entity.clone();
					async move {
						client
							.report_month_summaries(&token, &entity, first, last)
							.await
					}
				})
				.await;
			if let Ok(mut months) = result {
				months.sort_unstable_by_key(|month| month.month);
				let _ = figures.try_update(|figures| {
					figures.insert(id, months);
				});
			}
		});
	}
}

fn load(
	session: session::Session,
	navigation: Navigation,
	state: RwSignal<BudgetsState>,
	open_single: bool,
) {
	let expected = navigation.current();
	let generation = session.generation();
	state.set(BudgetsState::Loading);

	tasks::spawn(async move {
		let result = session
			.request(|client, token| async move { client.list_entities(&token, None).await })
			.await;

		if navigation.current() != expected || state.try_get_untracked().is_none() {
			return;
		}

		if !session.is_signed_in() {
			crate::navigation::session_ended(&navigation, &session, Login);
			return;
		}

		if session.generation() != generation {
			return;
		}

		let Ok(mut budgets) = result else {
			state.set(BudgetsState::Failed);
			return;
		};

		budgets.retain(|budget| budget.archived_at.is_none() && budget.id.is_some());
		session.remember_entities(budgets.iter().cloned());

		if open_single {
			// An unfinished setup carries on, and someone with no budget at
			// all is set up rather than shown an empty list.
			let setup = session.setup();
			setup.resume(&session);
			let unfinished = setup.draft_untracked().and_then(|draft| {
				if draft.progress.started {
					Some(Step::Categories)
				} else {
					draft.budget_fixed().then_some(Step::Money)
				}
			});
			if let Some(step) = unfinished {
				navigation.replace(Create::at(step));
				return;
			}
			if budgets.is_empty() {
				// An invitation may be all there is so far: the list, with
				// the bell, says so.
				if !crate::services::unread::waits(&session).await {
					navigation.replace(Create::new());
					return;
				}
				if session.generation() != generation {
					return;
				}
			}
			let mut personal = budgets
				.iter()
				.filter(|budget| budget.kind == EntityKind::Individual);

			if let (Some(budget), None) = (personal.next(), personal.next()) {
				let (_, section) = wanted(expected);
				navigation.replace(section_route(section.as_deref(), budget));
				return;
			}
		}

		state.set(BudgetsState::Ready(budgets));
	});
}

pub(crate) fn page(
	session: session::Session,
	navigation: &Navigation,
	open_single: bool,
) -> Element {
	let generation = session.generation();
	let state = remember_keyed(&generation, || BudgetsState::Loading);
	let figures = remember_keyed(&generation, Figures::new);
	let asked = remember_keyed(&generation, || false);
	let initial = session.clone();
	let nav = navigation.clone();
	let _started = remember_keyed(&generation, move || {
		load(initial, nav, state, open_single);
		true
	});
	let (current, section) = wanted(navigation.current());

	let new_budget = {
		let navigation = navigation.clone();
		// The page's one action, filled and lifted like every other.
		crate::components::sketch::lifted(
			HandButton::builder()
				.label("New budget")
				.theme(OPENBUDGET)
				.variant(leptoskit_skribble::ButtonVariant::Primary)
				.class(format!("{BODY} min-h-11 md:px-8"))
				.on_press(move || navigation.navigate(Create::new()))
				.build()
				.test_id("primary-action"),
			"",
		)
	};
	let header = View()
		.class("w-full flex-row flex-wrap items-end justify-between gap-x-6 gap-y-3")
		.child(
			View()
				.class("min-w-0 gap-2")
				.child(lockup().class("mb-2 md:mb-3"))
				.child(
					Heading(1, "Your budgets")
						.class(DISPLAY)
						.class("text-[1.75rem] md:text-4xl")
						.class(LARGE_LEADING)
						.focus_on(calm::on_arrival(
							"Your budgets",
							leptoskit::native::FocusRequest::new(),
						)),
				)
				.child(
					Text(if section.as_deref() == Some(MONZO) {
						En.monzo_choose_budget()
					} else if section.as_deref() == Some(BANK_TOKEN) {
						En.bank_token_choose_budget()
					} else if section.is_some() {
						"Choose a budget. You stay on the same screen."
					} else {
						"Choose a budget, or start a new one."
					})
					.class("text-base")
					.class(crate::theme::TEXT_INK_2),
				),
		)
		// The page's two controls sit together at the right edge.
		.child(
			View()
				.class("w-full flex-row flex-wrap items-center justify-between gap-x-3 gap-y-2 md:w-auto md:gap-6 md:justify-end")
				.child(crate::services::display::toggle())
				.child(inbox_link(&session, navigation))
				.child(new_budget.class("md:w-auto")),
		);

	let body = match state.get() {
		BudgetsState::Loading => ledger_layout::sketch(
			"picker",
			"Loading budgets",
			"Sketching your budgets while they arrive…",
			ledger_layout::sketch_rows(3),
		),
		BudgetsState::Failed => {
			let retry = session.clone();
			let nav = navigation.clone();
			calm::error_retry("Could not load your budgets.", move || {
				load(retry.clone(), nav.clone(), state, open_single)
			})
		}
		BudgetsState::Ready(budgets) => {
			let mut worth_at = Vec::new();
			let mut summary_at = Vec::new();
			for budget in &budgets {
				let Some(id) = budget.id.as_deref() else {
					continue;
				};
				let removed = id.to_owned();
				live::watch(&session, navigation, id, move || {
					state.update(|list| {
						if let BudgetsState::Ready(list) = list {
							list.retain(|b| b.id.as_ref() != Some(&removed));
						}
					});
					figures.update(|months| {
						months.remove(&removed);
					});
				});
				worth_at.push((id.to_owned(), live::stamp(id, Area::Accounts)));
				summary_at.extend([Area::Plan, Area::Recurring, Area::Proposals].map(|area| live::stamp(id, area)));
				if live::observe(id, &generation, Area::Reports, false) == LiveUpdate::Refresh
					&& reads_figures()
				{
					load_figures(session.clone(), vec![budget.clone()], figures);
				}
				if live::observe(id, &generation, Area::Header, false) == LiveUpdate::Refresh {
					let session = session.clone();
					let id = id.to_owned();
					tasks::spawn(async move {
						let result = session
							.request(|client, token| {
								let id = id.clone();
								async move { client.entity(&token, &id).await }
							})
							.await;
						if let Ok(entity) = result
							&& session.generation() == generation
						{
							session.remember_entities([entity.clone()]);
							let _ = state.try_update(|list| {
								if let BudgetsState::Ready(list) = list {
									if let Some(row) =
										list.iter_mut().find(|row| row.id == entity.id)
									{
										*row = entity;
									}
									list.retain(|row| row.archived_at.is_none());
								}
							});
						}
					});
				}
			}
			if reads_figures() && !asked.get_untracked() {
				asked.set(true);
				load_figures(session.clone(), budgets.clone(), figures);
			}
			let figures = figures.get();
			let totals = (navigation::table_width())
				.then(|| totals(&budgets, &figures))
				.flatten();
			let no_budgets = budgets.is_empty();
			// One currency across every budget needs no code beside it.
			let one_currency = budgets
				.first()
				.map(|first| first.base_currency_code.clone())
				.filter(|code| budgets.iter().all(|budget| &budget.base_currency_code == code));
			let (personal, business): (Vec<_>, Vec<_>) = budgets
				.into_iter()
				.partition(|budget| budget.kind == EntityKind::Individual);
			let both = !personal.is_empty() && !business.is_empty();
			let section_list = |title: &str, budgets: Vec<Entity>| {
				(!budgets.is_empty()).then(|| {
					list(
						&session,
						navigation,
						title,
						budgets,
						current.as_deref(),
						section.as_deref(),
						&figures,
						&summary_at,
					)
				})
			};
			let empty = (personal.is_empty() && business.is_empty())
				.then(|| calm::empty("No budgets yet. Start one and give your money a job.", None));
			let sections = View()
				.class("w-full gap-8")
				.class(if both {
					"min-[1210px]:grid min-[1210px]:grid-cols-2 min-[1210px]:gap-x-12"
				} else {
					""
				})
				.children(section_list("Personal", personal))
				.children(section_list("Business", business))
				.children(empty);
			View()
				.class("w-full gap-8")
				.children(
					(!no_budgets && reads_worth()).then(|| {
						worth::combined(&session, worth_at, one_currency.clone())
					}),
				)
				.children(totals)
				.child(sections)
		}
	};

	let mut column = View()
		.class(BODY)
		.class("w-full max-w-[44rem] gap-8 self-center py-8 md:py-14")
		.class(GUTTER)
		.class("md:px-12");
	if matches!(state.get_untracked(), BudgetsState::Ready(ref budgets) if has_both(budgets)) {
		column = column.class("min-[1210px]:max-w-[80rem]");
	}
	// The rarely used ways out sit together under one rule at the foot of
	// the page, one row on a wide screen, instead of a column of links.
	let manage = View()
		.class("w-full flex-row flex-wrap items-start gap-x-6 gap-y-2")
		.child(calm::rule(calm::Rule::Light).class("w-full"))
		.child(archived(&session, navigation))
		.child(delete::panel(&session, navigation, state))
		.child(delete::account(&session, navigation, state))
		.child(sign_out(navigation, session.clone()).class("self-start"));
	let column = column.child(header).child(body);
	#[cfg(any(test, phone_rollout))]
	let column = column.children(crate::admission::readiness::section(&session, navigation));
	ScrollView()
		.class("h-screen w-full shrink-0")
		.class(paper_ground())
		.child(column.child(manage))
}

/// The way to the person's notifications, with how many are new.
fn inbox_link(session: &session::Session, navigation: &Navigation) -> Element {
	crate::services::unread::keep_up(session);
	let (name, bell) = crate::components::notifications::bell(session);
	navigation
		.link(crate::routes::Inbox::default(), name)
		.role(Role::Link)
		.class("size-11 shrink-0 items-center justify-center rounded-lg")
		.class(crate::theme::HOVER_BG_MIST)
		.child(bell)
}

fn has_both(budgets: &[Entity]) -> bool {
	budgets
		.iter()
		.any(|budget| budget.kind == EntityKind::Individual)
		&& budgets
			.iter()
			.any(|budget| budget.kind != EntityKind::Individual)
}

/// A section of budgets as ruled rows.
fn list(
	session: &session::Session,
	navigation: &Navigation,
	title: &str,
	budgets: Vec<Entity>,
	current: Option<&str>,
	section: Option<&str>,
	figures: &Figures,
	summary_at: &[[i64; 5]],
) -> Element {
	let wide = navigation::table_width();
	// The section already says "Personal", so a kind column earns its place
	// only where kinds differ.
	let kinds_differ = budgets
		.iter()
		.any(|budget| budget.kind != EntityKind::Individual);
	let rows = budgets.into_iter().map(|budget| {
		let here = budget.id.as_deref() == current && current.is_some();
		let route = section_route(section, &budget);
		let kind = kind_name(budget.kind);
		let currency = openbudget_money::currency_for_code(&budget.base_currency_code).map_or_else(
			|| budget.base_currency_code.clone(),
			|currency| format!("{} ({})", currency.display_name, currency.code),
		);
		let zone = budget.time_zone.replace('_', " ");
		// Named by the budget alone, so it can be spoken or found by name;
		// what it is follows as its description.
		let spoken = if here {
			format!("{}, open now", budget.name)
		} else {
			budget.name.clone()
		};
		let described = format!("{kind}, counted in {currency}, {zone}");
		let name = View()
			.children(badges::counts(session, &budget, summary_at))
			.class("min-w-[11rem] flex-1 gap-0.5")
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-2")
					.child(Text(budget.name.clone()).class("min-w-0 text-lg font-semibold"))
					.children(here.then(|| {
						Text("Open now")
							.class("rounded-[0.625rem] px-2 text-[0.8125rem] leading-5")
							.class(crate::theme::BG_SELECT)
							.class(crate::theme::TEXT_BALLPOINT)
					})),
			)
			// What the budget is goes under its name: the whole currency name
			// where there is room, its code on a phone.
			.child(
				Text(if wide && kinds_differ {
					format!("{kind} · {currency} · {zone}")
				} else if wide {
					format!("{currency} · {zone}")
				} else if kinds_differ {
					format!("{kind} · {}", budget.base_currency_code)
				} else {
					format!("{} · {zone}", budget.base_currency_code)
				})
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
			)
			.children(
				reads_worth()
					.then(|| worth::badge(session, &budget))
					.flatten(),
			);
		let hue = crate::theme::hue_for(&budget.name);
		// On a desk the card also says how the month stands: money still to
		// assign, what went out, and six months of spending as a line.
		let glance = figures
			.get(budget.id.as_deref().unwrap_or_default())
			.and_then(|months| months.last().map(|now| (now, months)))
			.map(|(now, months)| {
				let code = budget.base_currency_code.as_str();
				let ready = now.ready_to_assign_minor;
				let spent = now.activity_minor.saturating_neg().max(0);
				let trend: Vec<i64> = months
					.iter()
					.map(|month| month.activity_minor.saturating_neg().max(0))
					.collect();
				let figure = |label: &str, value: String, ink: leptoskit_skribble::Tone| {
					View()
						.class(if wide {
							"items-end gap-0.5"
						} else {
							"items-start gap-0.5"
						})
						.child(
							Text(label.to_owned())
								.class("text-[0.8125rem] font-bold tracking-wider")
								.class(crate::theme::TEXT_INK_2),
						)
						.child(
							Text(value)
								.class(FIGURES)
								.class("text-lg")
								.class(tone_class("text", ink)),
						)
				};
				let month =
					chrono::NaiveDate::from_ymd_opt(now.month / 100, (now.month % 100) as u32, 1)
						.map(|day| day.format("%b").to_string().to_uppercase())
						.map_or_else(|| "SPENT".to_owned(), |name| format!("SPENT IN {name}"));
				View()
					.aria_hidden(true)
					.class("flex-row items-center gap-5")
					// The month under way is dashed, so a month only just
					// started never reads as a sudden fall.
					.children(wide.then(|| {
						crate::components::charts::sparkline_open(&trend, hue, "Spending by month")
					}))
					.child(figure(
						"TO ASSIGN",
						crate::components::balances::budget_amount(ready, code),
						if ready < 0 { OVERSPENT_PEN } else { INK },
					))
					.children(wide.then(|| {
						figure(
							"CAME IN",
							crate::components::balances::budget_amount(
								now.earned_minor().max(0),
								code,
							),
							MINT.pen,
						)
					}))
					.child(figure(
						&month,
						crate::components::balances::budget_amount(spent, code),
						INK,
					))
			});
		let row = navigation
			.link(route, spoken)
			.role(Role::Link)
			.aria_description(described)
			.test_id("budget-row")
			.class("relative min-h-16 flex-row items-center gap-4 rounded-lg px-4 py-3")
			.child(monogram_tile(&budget.name))
			.child(name);
		let seed = 41 + budget.name.len() as i64;
		// The figures take their own line under the name, so a half-width
		// column never cuts them off.
		let row = row
			.class("flex-wrap")
			.child(Icon::Right.draw("size-4", hue.pen))
			.children(glance.map(|glance| {
				glance.class(if wide {
					"w-full pl-[3.75rem] justify-between"
				} else {
					"w-full pl-[3.75rem] justify-start"
				})
			}));
		let card = crate::components::sketch::sticker(hue, seed, row);
		if !wide {
			return card;
		}
		// On a desk, a budget also offers its other screens, one tap away.
		let mut places = vec![
			("accounts", "Accounts", Icon::Accounts),
			("reflect", "Reflect", Icon::Reflect),
			("recurring", "Recurring", Icon::Recurring),
		];
		if books_available(&budget) {
			places.push(("books", "Books", Icon::Books));
		}
		places.push(("taxes", "Taxes", Icon::Taxes));
		let shortcuts = View()
			.class("flex-row flex-wrap gap-x-1 gap-y-1 px-2")
			.children(places.into_iter().map(|(section, label, icon)| {
				navigation
					.link(
						section_route(Some(section), &budget),
						format!("{label} for {}", budget.name),
					)
					.role(Role::Link)
					.class("min-h-9 flex-row items-center gap-1.5 rounded-lg px-2")
					.class(crate::theme::HOVER_BG_MIST_2)
					.child(icon.draw("size-4", hue.pen))
					.child(Text(label).class("text-sm font-semibold"))
			}));
		View().class("gap-1").child(card).child(shortcuts)
	});
	View()
		.class("w-full gap-1")
		.child(calm::section_heading(title))
		.child(
			View()
				.role(Role::List)
				.aria_label(format!("{title} budgets"))
				.class("w-full gap-3")
				.children(rows.map(|row| View().role(Role::ListItem).child(row))),
		)
}

/// Every budget's month added up, as a strip of stickers above the lists:
/// only where there is more than one budget, all in one currency, and every
/// card's figures have arrived, so the totals never mix money or miss one.
fn totals(budgets: &[Entity], figures: &Figures) -> Option<Element> {
	// Household and business money are never added together: the strip adds
	// up the personal budgets, or the business ones when there are no two
	// personal budgets to add.
	let business = |budget: &&Entity| !matches!(budget.kind, EntityKind::Individual);
	let personal: Vec<&Entity> = budgets.iter().filter(|budget| !business(budget)).collect();
	let (budgets, side) = if personal.len() >= 2 {
		(personal, "personal")
	} else {
		(budgets.iter().filter(business).collect(), "business")
	};
	if budgets.len() < 2 {
		return None;
	}
	let code = budgets.first()?.base_currency_code.clone();
	if budgets
		.iter()
		.any(|budget| budget.base_currency_code != code)
	{
		return None;
	}
	let mut ready = 0_i64;
	let mut income = 0_i64;
	let mut spent = 0_i64;
	let mut month = None;
	for budget in &budgets {
		let now = figures.get(budget.id.as_deref()?)?.last()?;
		ready = ready.saturating_add(now.ready_to_assign_minor);
		income = income.saturating_add(now.earned_minor().max(0));
		spent = spent.saturating_add(now.activity_minor.saturating_neg().max(0));
		month = Some(now.month);
	}
	let month = month
		.and_then(|month| chrono::NaiveDate::from_ymd_opt(month / 100, (month % 100) as u32, 1))
		.map_or_else(
			|| "this month".to_owned(),
			|day| day.format("%B").to_string(),
		);
	let count = budgets.len();
	let tile = |label: String, minor: i64, hue: Hue, seed: i64| {
		let figure = crate::components::balances::budget_amount(minor, &code);
		View()
			.class("min-w-0 flex-1")
			.child(crate::components::sketch::tall_sticker(
				hue,
				seed,
				View()
					.class("gap-1 px-4 py-3")
					.aria_label(format!("{label}: {figure}"))
					.child(
						Text(label)
							.aria_hidden(true)
							.class("text-sm font-bold")
							.class(crate::theme::TEXT_INK_2),
					)
					.child(
						Text(figure)
							.aria_hidden(true)
							.class(FIGURES)
							.class("text-2xl"),
					),
			))
	};
	Some(
		View()
			.test_id("budgets-totals")
			.class("w-full flex-row items-stretch gap-4")
			.child(tile(
				format!("To assign across {count} {side} budgets"),
				ready,
				GRAPE,
				7,
			))
			.child(tile(format!("Came in during {month}"), income, MINT, 11))
			.child(tile(format!("Spent in {month}"), spent, SUN, 13)),
	)
}

/// A budget's initials on a tile in its own hue, the same in every list.
fn monogram_tile(name: &str) -> Element {
	let hue = crate::theme::hue_for(name);
	let (badge, words) = hue.badge();
	let initials: String = name
		.split_whitespace()
		.filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
		.take(2)
		.flat_map(char::to_uppercase)
		.collect();
	View()
		.aria_hidden(true)
		.class("size-11 shrink-0 items-center justify-center rounded-xl border-2")
		.class(tone_class("bg", badge))
		.class(tone_class("border", hue.pen))
		.child(
			Text(initials)
				.class("text-base font-bold")
				.class(tone_class("text", words)),
		)
}

pub(crate) fn kind_name(kind: EntityKind) -> &'static str {
	match kind {
		EntityKind::Individual => "Personal",
		EntityKind::SoleTrader => "Sole trader",
		EntityKind::Company => "Company",
	}
}

#[cfg(test)]
thread_local! {
	pub(crate) static READS_WORTH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn reads_worth() -> bool {
	#[cfg(test)]
	{
		READS_WORTH.with(std::cell::Cell::get)
	}
	#[cfg(not(test))]
	{
		true
	}
}

/// The ordinary list omits archived budgets. Fetch them only on demand,
/// and take the owner to the same settings action used to undo an archive.
fn archived(session: &session::Session, navigation: &Navigation) -> Element {
	use openbudget_messages::En;
	use openbudget_messages::Messages;

	let open = remember_keyed(&("archived", session.generation()), || false);
	let mut panel = View().class("gap-2").child(
		calm::action(En.prefs_archived())
			.class("self-start")
			.aria_expanded(open.get())
			.on_press(move || open.update(|visible| *visible = !*visible)),
	);
	if open.get() {
		let (state, retry) = worth::read("archived", session, async |client, token| {
			client.list_entities(&token, Some(true)).await
		});
		panel = panel.child(match state {
			worth::Read::Loading => calm::status(En.prefs_archived()),
			worth::Read::Failed => {
				calm::error_retry(En.prefs_archive_error(), move || retry.update(|n| *n += 1))
			}
			worth::Read::Ready(items) => {
				let rows: Vec<_> = items
					.into_iter()
					.filter(|e| e.archived_at.is_some())
					.filter_map(|e| {
						Some(crate::components::budget_navigation::navigation_row(
							navigation,
							e.name,
							More { entity_id: e.id? },
						))
					})
					.collect();
				if rows.is_empty() {
					Text(En.prefs_no_archived())
				} else {
					View().children(rows)
				}
			}
		});
	}
	panel
}
