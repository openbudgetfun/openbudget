//! Choosing a budget, and starting a new one.
//!
//! The picker is one list request: each row says what the budget is from
//! the list alone (its kind, the currency it counts in and its time zone),
//! so opening the picker never costs a request per budget. Switching from
//! inside a budget keeps the screen: Accounts opens Accounts in the budget
//! chosen, where that budget has it.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::WiredDivider;
use leptoskit_skribble::ink::tone_class;
use openbudget_serverpod_client::Entity;
use openbudget_serverpod_client::EntityKind;

use crate::components::budget_navigation::books_available;
use crate::components::budget_navigation::sign_out;
use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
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
use crate::routes::index::brand_mark;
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

/// The screens a switch can keep, by the name the switcher passes.
pub(crate) fn section_route(section: Option<&str>, budget: &Entity) -> Route {
	let entity_id = budget.id.clone().unwrap_or_default();
	match section {
		Some("accounts") => Accounts::new(entity_id).into(),
		Some("reflect") => Reflect::new(entity_id).into(),
		Some("recurring") => Recurring::new(entity_id).into(),
		Some("guide") => Assistant { entity_id }.into(),
		Some("taxes") => Tax { entity_id }.into(),
		Some("books") if books_available(budget) => Books::new(entity_id).into(),
		Some("more") => More { entity_id }.into(),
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
		Route::More(_) | Route::InboxReceipts(_) | Route::FinesAndFees(_) | Route::AppImport(_) => "more",
		_ => return None,
	})
}

/// Each budget's last six months, oldest first, for its card on a desk.
type Figures = std::collections::HashMap<String, Vec<openbudget_serverpod_client::BudgetSummary>>;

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
		let Some(id) = budget.id.clone() else { continue };
		let Some(today) = crate::services::entity_today(&budget.time_zone) else { continue };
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
					async move { client.report_month_summaries(&token, &entity, first, last).await }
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
			let unfinished = session
				.setup
				.draft_untracked()
				.is_some_and(|draft| draft.progress.started);
			if unfinished {
				navigation.replace(Create::at(Step::Categories));
				return;
			}
			if budgets.is_empty() {
				navigation.replace(Create::new());
				return;
			}
			let mut personal = budgets
				.iter()
				.filter(|budget| budget.kind == EntityKind::Individual);

			if let (Some(budget), None) = (personal.next(), personal.next()) {
				navigation.replace(Plan::new(
					budget.id.clone().expect("listed budgets have IDs"),
				));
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
	let (current, section) = match navigation.current() {
		Route::Budgets(route) => (route.from, route.to),
		_ => (None, None),
	};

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
				.child(
					View()
						.class("flex-row items-center gap-3")
						.child(brand_mark("size-8 md:size-10"))
						.child(
							Heading(1, "Your budgets")
								.class(DISPLAY)
								.class("text-[1.75rem] md:text-4xl")
								.class(LARGE_LEADING)
								.focus_on(calm::on_arrival(
									"Your budgets",
									leptoskit::native::FocusRequest::new(),
								)),
						),
				)
				.child(
					Text(if section.is_some() {
						"Choose a budget. You stay on the same screen."
					} else {
						"Choose a budget, or start a new one."
					})
					.class("text-base")
					.class(tone_class("text", INK_2)),
				),
		)
		.child(new_budget.class("w-full md:w-auto"));

	let body = match state.get() {
		BudgetsState::Loading => {
			ledger_layout::sketch(
				"picker",
				"Loading budgets",
				"Sketching your budgets while they arrive…",
				ledger_layout::sketch_rows(3),
			)
		}
		BudgetsState::Failed => {
			let retry = session.clone();
			let nav = navigation.clone();
			calm::error_retry("Could not load your budgets.", move || {
				load(retry.clone(), nav.clone(), state, open_single)
			})
		}
		BudgetsState::Ready(budgets) => {
			if reads_figures() && !asked.get_untracked() {
				asked.set(true);
				load_figures(session.clone(), budgets.clone(), figures);
			}
			let figures = figures.get();
			let totals = (navigation::table_width())
				.then(|| totals(&budgets, &figures))
				.flatten();
			let (personal, business): (Vec<_>, Vec<_>) = budgets
				.into_iter()
				.partition(|budget| budget.kind == EntityKind::Individual);
			let both = !personal.is_empty() && !business.is_empty();
			let section_list = |title: &str, budgets: Vec<Entity>| {
				(!budgets.is_empty()).then(|| {
					list(
						navigation,
						title,
						budgets,
						current.as_deref(),
						section.as_deref(),
						&figures,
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
			View().class("w-full gap-8").children(totals).child(sections)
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
	ScrollView()
		.class("h-screen w-full shrink-0")
		.class(paper_ground())
		.child(
			column
				.child(header)
				.child(body)
				.child(sign_out(navigation, session).class("self-start")),
		)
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
	navigation: &Navigation,
	title: &str,
	budgets: Vec<Entity>,
	current: Option<&str>,
	section: Option<&str>,
	figures: &Figures,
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
		let mut described = format!("{kind}, counted in {currency}, {zone}");
		let name = View()
			.class("min-w-0 flex-1 gap-0.5")
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-2 gap-y-1")
					.child(Text(budget.name.clone()).class("max-w-full text-lg font-semibold"))
					.children(here.then(|| {
						Text("Open now")
							.class(
								"shrink-0 rounded-[0.625rem] px-2 text-[0.8125rem] font-semibold leading-5",
							)
							.class(tone_class("bg", BRAND))
							.class(tone_class("text", OPENBUDGET.on_accent()))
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
				.class(tone_class("text", INK_2)),
			);
		let hue = crate::theme::hue_for(&budget.name);
		// Keep each label and amount together. Let the pairs wrap across
		// the whole sticker, even in a half-width desktop column.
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
				let mut figure = |label: &str, value: String, ink: leptoskit_skribble::Tone| {
					described.push_str(&format!(". {label}: {value}"));
					View()
						.class("max-w-full shrink-0 gap-0.5")
						.class(if wide { "items-end" } else { "items-start" })
						.child(
							Text(label.to_uppercase())
								.class("text-[0.8125rem] font-bold tracking-wider")
								.class(tone_class("text", INK_2)),
						)
						.child(
							Text(value)
								.class(FIGURES)
								.class("max-w-full text-lg")
								.class(tone_class("text", ink)),
						)
				};
				let month = chrono::NaiveDate::from_ymd_opt(now.month / 100, (now.month % 100) as u32, 1)
					.map_or_else(
						|| "Spent".to_owned(),
						|day| format!("Spent in {}", day.format("%b")),
					);
				View()
					.aria_hidden(true)
					.class("w-full flex-row flex-wrap items-center justify-between gap-x-4 gap-y-2")
					// The month under way is dashed, so a month only just
					// started never reads as a sudden fall.
					.children(wide.then(|| {
						crate::components::charts::sparkline_open(&trend, hue, "Spending by month")
					}))
					.child(figure(
						"To assign",
						crate::components::balances::budget_amount(ready, code),
						if ready < 0 { OVERSPENT_PEN } else { INK },
					))
					.children(wide.then(|| {
						figure(
							"Came in",
							crate::components::balances::budget_amount(now.income_minor.max(0), code),
							MINT.pen,
						)
					}))
					.child(figure(
						&month,
						crate::components::balances::budget_amount(spent, code),
						INK,
					))
			});
		let seed = 41 + budget.name.len() as i64;
		let row = navigation
			.link(route, spoken)
			.role(Role::Link)
			.aria_description(described)
			.test_id("budget-row")
			.class("relative min-h-16 flex-col gap-2 rounded-lg px-4 py-3")
			.child(
				View()
					.class("w-full flex-row items-center gap-3")
					.child(monogram_tile(&budget.name))
					.child(name)
					.child(Icon::Right.draw("size-4", hue.pen)),
			)
			.children(glance.is_some().then(|| {
				WiredDivider::builder()
					.theme(OPENBUDGET)
					.seed(seed)
					.class("h-2")
					.build()
					.aria_hidden(true)
			}))
			.children(glance);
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
					.link(section_route(Some(section), &budget), format!("{label} for {}", budget.name))
					.role(Role::Link)
					.class("min-h-9 flex-row items-center gap-1.5 rounded-lg px-2")
					.class(tone_class("hover:bg", crate::theme::MIST_2))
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
		(personal, "Personal")
	} else {
		(budgets.iter().filter(business).collect(), "Business")
	};
	if budgets.len() < 2 {
		return None;
	}
	let code = budgets.first()?.base_currency_code.clone();
	if budgets.iter().any(|budget| budget.base_currency_code != code) {
		return None;
	}
	let mut ready = 0_i64;
	let mut income = 0_i64;
	let mut spent = 0_i64;
	let mut month = None;
	for budget in &budgets {
		let now = figures.get(budget.id.as_deref()?)?.last()?;
		ready = ready.saturating_add(now.ready_to_assign_minor);
		income = income.saturating_add(now.income_minor.max(0));
		spent = spent.saturating_add(now.activity_minor.saturating_neg().max(0));
		month = Some(now.month);
	}
	let month = month
		.and_then(|month| chrono::NaiveDate::from_ymd_opt(month / 100, (month % 100) as u32, 1))
		.map_or_else(|| "this month".to_owned(), |day| day.format("in %B").to_string());
	let assign = format!("To assign across {} {} budgets", budgets.len(), side.to_ascii_lowercase());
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
							.class(tone_class("text", INK_2)),
					)
					.child(Text(figure).aria_hidden(true).class(FIGURES).class("text-2xl")),
			))
	};
	Some(
		View()
			.test_id("budgets-totals")
			.class("w-full flex-row items-stretch gap-4")
			.child(tile(assign, ready, GRAPE, 7))
			.child(tile(format!("{side} income {month}"), income, MINT, 11))
			.child(tile(format!("{side} spending {month}"), spent, SUN, 13)),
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
mod tests {
	use leptoskit_testing::Finder;
	use leptoskit_testing::WidgetTester;
	use serde_json::json;

	use super::*;
	use crate::components::widths::testing::nodes;

	fn card(width: f32, name: &str, ready: i64, spent: i64) -> WidgetTester {
		let budget: Entity = serde_json::from_value(json!({
			"id": "home", "name": name, "ownerId": "user", "kind": "individual",
			"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
			"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
			"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
			"updatedAt": "2026-01-01"
		}))
		.unwrap();
		let figures: Figures = serde_json::from_value(json!({"home": [{
			"month": 202609, "incomeMinor": 12_345_678_901_i64, "uncategorizedMinor": 0,
			"fxDifferenceMinor": 0, "allocatedMinor": 0, "activityMinor": -spent,
			"overspentLastMonthMinor": 0, "assignedInFutureMinor": 0,
			"readyToAssignMinor": ready, "availableMinor": 0
		}]}))
		.unwrap();
		let nav = Navigation::new(Route::Home);
		let previous = navigation::TEST_WIDTH.replace(width);
		let tester = WidgetTester::new(
			move || {
				// At the two-column breakpoint each list gets (1210 - 96 - 48) / 2.
				let column = if width == 320.0 { GUTTER } else { "w-[533px]" };
				let rows = list(&nav, "Personal", vec![budget.clone()], Some("home"), None, &figures);
				View().child(View().class(column).child(rows))
			},
			width,
			844.0,
		);
		navigation::TEST_WIDTH.set(previous);
		tester.unwrap()
	}

	#[test]
	fn ordinary_phone_figures_share_a_line_below_the_monogram_and_name() {
		let tester = card(320.0, "Home", 4_000, 12_500);
		let frame = |text: &str| tester.find(&Finder::text(text)).unwrap().frame;
		let (initial, name) = (frame("H"), frame("Home"));
		assert!(initial.x + initial.width <= name.x && name.y < initial.y + initial.height);
		let (ready, spent) = (frame("£40.00"), frame("£125.00"));
		assert!(ready.y > initial.y + initial.height);
		assert!((ready.y - spent.y).abs() < 1.0 && ready.x + ready.width < spent.x);
	}

	#[test]
	fn long_figures_wrap_as_pairs_and_are_spoken_by_the_open_budget_link() {
		let name = "Home and the family holiday fund";
		for width in [320.0, 1210.0] {
			let tester = card(width, name, -98_765_432_100, 76_543_210_987);
			let link = tester
				.find(&Finder::aria_role(Role::Link, format!("{name}, open now")))
				.unwrap();
			let description = link.props.aria().description.as_deref().unwrap();
			assert!(description.contains("To assign: -£987,654,321.00"));
			assert!(description.contains("Spent in Sep: £765,432,109.87"));
			assert_eq!(description.contains("Came in: £123,456,789.01"), width == 1210.0);
			let frame = |text: &str| tester.find(&Finder::text(text)).unwrap().frame;
			let (_, _, texts) = nodes(&tester, "budget-row").pop().unwrap();
			let mut labels = vec!["Open now", "TO ASSIGN", "-£987,654,321.00", "SPENT IN SEP", "£765,432,109.87"];
			if width == 1210.0 {
				labels.extend(["CAME IN", "£123,456,789.01"]);
			} else {
				assert!(frame("Open now").y >= frame(name).y + frame(name).height);
			}
			for text in labels {
				let node = texts.iter().find(|node| node.text == text).unwrap();
				assert!(!node.wraps(), "{width}: {node:?}");
				let item = frame(text);
				assert!(item.x >= link.frame.x && item.x + item.width <= link.frame.x + link.frame.width,
					"{width}: {text} {item:?} outside {:?}", link.frame);
			}
			let ready = frame("-£987,654,321.00");
			let spent = frame("SPENT IN SEP");
			assert!(spent.y >= ready.y + ready.height, "{width}: {ready:?} {spent:?}");
		}
	}
}
