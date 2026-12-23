//! "What if I bought this": a home or a car worked out against the budget's
//! own money, with the month it leaves, the checks lenders look at, and
//! charts of the years ahead. The figures are illustrations, never a pick of
//! a lender, deal or agreement: the screen says so and points to free help.

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::FillStyle;
use openbudget_api::{
	CarFinanceType, CarOptionInput, CarPlanRequest, CarPlanView, HomeBuyerType, HomePlanRequest,
	HomePlanView, LifePreference, LifePreferenceTopic, MortgageRepayment, PlanCheckView,
	PurchaseReasonInput, PurchaseWhatIfView,
};

use crate::components::calm::{self, Rule};
use crate::components::calm_forms;
use crate::components::charts::{Band, BarChart, Bars, LineChart, Marker, Series, Stroke};
use crate::components::entry_form;
use crate::components::ledger_icons::Icon;
use crate::components::planning::{
	self, Run, ScreenBase, hint, months_words as years_and_months, optional_money, optional_rate,
	parse_whole_i32 as whole, percent_text, required_money,
};
use crate::routes::{Navigation, Route as AppRoute};
use crate::services::{session, tasks};
use crate::theme::{CORAL, GRAPE, MINT, PINK, SKY, SUN};

#[derive(Route, Clone, Debug, PartialEq, Default)]
pub struct WhatIf {
	pub entity_id: String,
	/// `home`, `car`, `project` or `purchase`. A home when absent.
	pub kind: Option<String>,
}

/// The words every result carries: these are illustrations, not advice.
pub(crate) const GUIDANCE: &str = "Guidance, not advice. These are illustrations from your own figures and typical rates, not an offer or a pick of any lender, deal or agreement.";

const MAX_CAR_OPTIONS: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
	#[default]
	Home,
	Car,
	Project,
	Purchase,
}

#[derive(Clone, Debug, PartialEq)]
struct HomeForm {
	price: String,
	deposit: String,
	years: String,
	rate: String,
	fixed_years: String,
	repayment: MortgageRepayment,
	buyer: HomeBuyerType,
	/// `GB-ENG-NI`, `scotland`, `wales`, or nothing outside the UK.
	tax_region: Option<&'static str>,
	market: Option<&'static str>,
	rent: String,
	take_home: String,
	gross: String,
}

impl Default for HomeForm {
	fn default() -> Self {
		Self {
			price: String::new(),
			deposit: String::new(),
			years: "25".into(),
			rate: String::new(),
			fixed_years: "2".into(),
			repayment: MortgageRepayment::Repayment,
			buyer: HomeBuyerType::FirstTime,
			tax_region: None,
			market: None,
			rent: String::new(),
			take_home: String::new(),
			gross: String::new(),
		}
	}
}

#[derive(Clone, Debug, PartialEq)]
struct CarRow {
	label: String,
	kind: CarFinanceType,
	price: String,
	deposit: String,
	apr: String,
	months: String,
	final_payment: String,
	rental: String,
}

impl CarRow {
	fn new(number: usize, kind: CarFinanceType) -> Self {
		Self {
			label: format!("Option {number}"),
			kind,
			price: String::new(),
			deposit: String::new(),
			apr: String::new(),
			months: "48".into(),
			final_payment: String::new(),
			rental: String::new(),
		}
	}
}

#[derive(Clone, Debug, PartialEq)]
struct CarForm {
	rows: Vec<CarRow>,
	used: bool,
	years: String,
	insurance: String,
	fuel: String,
	alternative: String,
	reasons: Vec<LifePreferenceTopic>,
}

impl Default for CarForm {
	fn default() -> Self {
		Self {
			rows: vec![CarRow::new(1, CarFinanceType::HirePurchase)],
			used: false,
			years: "4".into(),
			insurance: String::new(),
			fuel: String::new(),
			alternative: String::new(),
			reasons: Vec::new(),
		}
	}
}

#[derive(Clone, Debug, PartialEq)]
struct PreferenceDraft {
	topic: LifePreferenceTopic,
	statement: String,
	importance: i32,
}

impl Default for PreferenceDraft {
	fn default() -> Self {
		Self { topic: LifePreferenceTopic::Home, statement: String::new(), importance: 3 }
	}
}

#[derive(Clone, Default)]
struct FormState {
	tab: Tab,
	home: HomeForm,
	car: CarForm,
	problem: Option<String>,
	/// The home figures are the example a wide screen opens with, not
	/// anything typed yet.
	example: bool,
}

#[cfg(test)]
thread_local! {
	/// Tests that expect the example to be worked out on opening opt in, so
	/// others keep their requests.
	pub(crate) static READS_EXAMPLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn reads_example() -> bool {
	#[cfg(test)]
	{
		READS_EXAMPLE.with(std::cell::Cell::get)
	}
	#[cfg(not(test))]
	{
		true
	}
}

#[derive(Clone, Default)]
struct PlanState {
	run: Run,
	home_plan: Option<HomePlanView>,
	home_rev: u64,
	/// What was in the form when the home plan was asked for.
	home_asked: Option<HomeForm>,
	car_plan: Option<CarPlanView>,
	car_rev: u64,
	car_asked: Option<CarForm>,
}

#[derive(Clone, Default)]
struct PreferencesState {
	preferences: Vec<LifePreference>,
	loaded: bool,
	failed: bool,
	draft: PreferenceDraft,
	saving: bool,
	problem: Option<String>,
}

#[derive(Clone)]
struct Screen {
	base: ScreenBase,
	form: RwSignal<FormState>,
	plans: RwSignal<PlanState>,
	prefs: RwSignal<PreferencesState>,
}

impl Screen {
	fn active(&self) -> bool {
		let matches = matches!(
			self.base.navigation.current(),
			AppRoute::WhatIf(route) if route.entity_id == self.base.entity_id
		);
		self.base.is_current(matches) && self.form.try_with_untracked(|_| ()).is_some()
	}

	fn load_preferences(&self) {
		if !self.active() {
			return;
		}
		self.prefs.update(|prefs| prefs.failed = false);
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.base
				.call(|c, t, e| async move { c.list_preferences(&t, &e).await })
				.await;
			if !screen.active() {
				return;
			}
			screen.prefs.update(|prefs| match result {
				Ok(rows) => {
					prefs.preferences = rows;
					prefs.loaded = true;
				}
				Err(_) => prefs.failed = true,
			});
		});
	}

	fn plan(&self) {
		if !self.active() || self.plans.with_untracked(|p| p.run == Run::Pending) {
			return;
		}
		let decimals = self.base.decimals();
		let Some(request) = self.form.with_untracked(|f| {
			Some(match f.tab {
				Tab::Project | Tab::Purchase => return None,
				Tab::Home => home_request(&f.home, decimals)
					.map(|request| Request::Home(request, f.home.clone())),
				Tab::Car => {
					car_request(&f.car, decimals).map(|request| Request::Car(request, f.car.clone()))
				}
			})
		}) else {
			return;
		};
		let request = match request {
			Ok(request) => request,
			Err(problem) => {
				self.form.update(|f| f.problem = Some(problem));
				return;
			}
		};
		self.form.update(|f| f.problem = None);
		self.plans.update(|p| p.run = Run::Pending);
		let screen = self.clone();
		tasks::spawn(async move {
			let outcome = match request {
				Request::Home(request, asked) => screen
					.base
					.call(|c, t, e| {
						let request = request.clone();
						async move { c.plan_home(&t, &e, &request).await }
					})
					.await
					.map(|plan| Planned::Home(plan, asked)),
				Request::Car(request, asked) => screen
					.base
					.call(|c, t, e| {
						let request = request.clone();
						async move { c.plan_car(&t, &e, &request).await }
					})
					.await
					.map(|plan| Planned::Car(plan, asked)),
			};
			if !screen.active() {
				return;
			}
			screen.plans.update(|p| match outcome {
				Ok(Planned::Home(plan, asked)) => {
					p.home_asked = Some(asked);
					p.home_rev = p.home_rev.wrapping_add(1);
					p.home_plan = Some(plan);
					p.run = Run::Idle;
				}
				Ok(Planned::Car(plan, asked)) => {
					p.car_asked = Some(asked);
					p.car_rev = p.car_rev.wrapping_add(1);
					p.car_plan = Some(plan);
					p.run = Run::Idle;
				}
				Err(_) => p.run = Run::Failed,
			});
		});
	}

	fn save_preference(&self) {
		if !self.active() {
			return;
		}
		let (draft, saving) = self
			.prefs
			.with_untracked(|prefs| (prefs.draft.clone(), prefs.saving));
		if saving {
			return;
		}
		let statement = draft.statement.trim().to_owned();
		if statement.is_empty() {
			self.prefs.update(|p| p.problem = Some("Write what matters to you first.".into()));
			return;
		}
		if statement.chars().count() > 280 {
			self.prefs.update(|p| p.problem = Some("Keep it to 280 characters.".into()));
			return;
		}
		self.prefs.update(|p| {
			p.saving = true;
			p.problem = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.base
				.call(|c, t, e| {
					let statement = statement.clone();
					async move {
						c.save_preference(&t, &e, draft.topic, &statement, draft.importance, None)
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.prefs.update(|p| {
				p.saving = false;
				match result {
					Ok(saved) => {
						p.preferences.insert(0, saved);
						p.draft = PreferenceDraft { topic: p.draft.topic, ..PreferenceDraft::default() };
					}
					Err(_) => p.problem = Some("That wasn’t kept. Try again.".into()),
				}
			});
		});
	}

	fn forget(&self, id: String) {
		if !self.active() {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.base
				.call(|c, t, e| {
					let id = id.clone();
					async move { c.delete_preference(&t, &e, &id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.prefs.update(|p| match result {
				Ok(()) => p.preferences.retain(|row| row.id.as_deref() != Some(id.as_str())),
				Err(_) => p.problem = Some("That wasn’t forgotten. Try again.".into()),
			});
		});
	}
}

/// A plan to ask for, and the form it was read from.
enum Request {
	Home(HomePlanRequest, HomeForm),
	Car(CarPlanRequest, CarForm),
}

enum Planned {
	Home(HomePlanView, HomeForm),
	Car(CarPlanView, CarForm),
}

fn home_request(form: &HomeForm, decimals: u8) -> Result<HomePlanRequest, String> {
	let price = required_money(&form.price, decimals, "Price")?;
	if price <= 0 {
		return Err("Enter the price.".into());
	}
	let deposit = required_money(&form.deposit, decimals, "Deposit")?;
	if deposit >= price {
		return Err("The deposit must be less than the price.".into());
	}
	let years = whole(&form.years, 1..=40, "The term must be 1 to 40 years.")?;
	let fixed = whole(&form.fixed_years, 0..=years, "The fixed period must fit inside the term.")?;
	Ok(HomePlanRequest {
		price_minor: price,
		deposit_minor: deposit,
		term_months: years * 12,
		initial_rate_bps: optional_rate(&form.rate, "Rate")?,
		initial_months: fixed * 12,
		reversion_rate_bps: None,
		repayment: form.repayment,
		buyer_type: form.buyer,
		tax_region: form
			.tax_region
			.filter(|region| region.starts_with("GB-"))
			.map(str::to_owned),
		market_region: form.market.map(str::to_owned),
		monthly_rent_minor: optional_money(&form.rent, decimals, "Rent")?,
		monthly_take_home_minor: optional_money(&form.take_home, decimals, "Take-home pay")?,
		gross_annual_income_minor: optional_money(&form.gross, decimals, "Yearly income")?,
		..HomePlanRequest::default()
	})
}

fn car_request(form: &CarForm, decimals: u8) -> Result<CarPlanRequest, String> {
	let years = whole(&form.years, 1..=10, "Plan for 1 to 10 years.")?;
	let mut options = Vec::with_capacity(form.rows.len());
	for row in &form.rows {
		let name = if row.label.trim().is_empty() {
			row.kind.label().to_owned()
		} else {
			row.label.trim().to_owned()
		};
		let price = required_money(&row.price, decimals, &format!("{name} price"))?;
		if price <= 0 {
			return Err(format!("Enter the {name} price."));
		}
		let financed = !matches!(row.kind, CarFinanceType::Cash);
		let months = if financed {
			Some(whole(&row.months, 6..=96, &format!("{name}: the term must be 6 to 96 months."))?)
		} else {
			None
		};
		options.push(CarOptionInput {
			label: name.clone(),
			kind: row.kind,
			price_minor: price,
			deposit_minor: optional_money(&row.deposit, decimals, &format!("{name} deposit"))?,
			apr_bps: if financed && row.kind != CarFinanceType::Lease {
				optional_rate(&row.apr, &format!("{name} APR"))?
			} else {
				None
			},
			term_months: months,
			final_payment_minor: if row.kind == CarFinanceType::Pcp {
				optional_money(&row.final_payment, decimals, &format!("{name} final payment"))?
			} else {
				None
			},
			monthly_rental_minor: if row.kind == CarFinanceType::Lease {
				Some(required_money(&row.rental, decimals, &format!("{name} monthly rental"))?)
			} else {
				None
			},
			hand_back: None,
		});
	}
	Ok(CarPlanRequest {
		options,
		used: form.used,
		horizon_months: years * 12,
		insurance_minor: optional_money(&form.insurance, decimals, "Insurance")?,
		fuel_minor: optional_money(&form.fuel, decimals, "Fuel and charging")?,
		reasons: (!form.reasons.is_empty()).then(|| {
			form.reasons
				.iter()
				.map(|topic| PurchaseReasonInput {
					topic: *topic,
					label: topic.label().to_owned(),
					monthly_value_minor: None,
					importance: None,
				})
				.collect()
		}),
		alternative_monthly_cost_minor: optional_money(
			&form.alternative,
			decimals,
			"Getting around without a car",
		)?,
		what_if_option: None,
	})
}

#[component]
pub fn Page(route: &WhatIf, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return planning::unavailable();
	};
	let generation = session.generation();
	let entity = session.budget_entity(&route.entity_id);
	let currency = entity
		.as_ref()
		.map(|e| e.base_currency_code.clone())
		.unwrap_or_else(|| "GBP".into());
	let uk = entity.as_ref().is_none_or(|e| e.country_code == "GB");
	let key = (&route.entity_id, generation);
	let initial_tab = match route.kind.as_deref() {
		Some("project") => Tab::Project,
		Some("purchase") => Tab::Purchase,
		Some("car") => Tab::Car,
		_ => Tab::Home,
	};
	// The screen opens on an example home already worked out, so it shows
	// a real answer from the first look.
	let example = initial_tab == Tab::Home && reads_example();
	let screen = Screen {
		base: ScreenBase::new(&route.entity_id, navigation, &session, currency),
		form: remember_keyed(&key, move || FormState {
			tab: initial_tab,
			home: HomeForm {
				tax_region: uk.then_some("GB-ENG-NI"),
				price: if example { "350,000".into() } else { String::new() },
				deposit: if example { "35,000".into() } else { String::new() },
				..HomeForm::default()
			},
			example,
			..FormState::default()
		}),
		plans: remember_keyed(&key, PlanState::default),
		prefs: remember_keyed(&key, PreferencesState::default),
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load_preferences());
	if example {
		let worked = screen.clone();
		remember_keyed(&(&key, "example"), move || worked.plan());
	}

	let purchases = crate::projects::purchases::Editor::new(&session, &route.entity_id);
	let projects = crate::projects::Editor::new(&session, &route.entity_id);
	let (tab, tabs, form_view, problem) = screen.form.with(|form| {
		let tab = form.tab;
		let sig = screen.form;
		let options = [
			(Tab::Home, "A home", Icon::House, crate::theme::SKY),
			(Tab::Car, "A car", Icon::Car, crate::theme::SUN),
			(Tab::Project, "Projects", Icon::Hammer, crate::theme::TEAL),
			(Tab::Purchase, "Purchases", Icon::Bag, crate::theme::PINK),
		]
		.map(|(value, label, icon, hue)| {
			calm_forms::choice_tile(label, icon, hue, tab == value)
				.aria_label(format!("Plan for {label}"))
				.on_press(move || {
					sig.update(|f| {
						f.tab = value;
						f.problem = None;
					})
				})
		});
		let form_view = match tab {
			Tab::Home => home_form(&screen, &form.home, uk),
			Tab::Car => car_form(&screen, &form.car),
			Tab::Project => projects.render(),
			Tab::Purchase => purchases.render(),
		};
		(
			tab,
			planning::labelled_tiles("What are you planning?", options.into_iter().collect()),
			form_view,
			form.problem.clone().map(entry_form::error_text),
		)
	});

	if tab == Tab::Purchase {
		return planning::scroll_page(
			"max-w-[52rem]",
			Some(planning::back_to_more(navigation, &route.entity_id)),
			"Planned purchases",
			None,
			"Compare offers and payment dates against the same starting cash. Your drafts are private.",
			vec![tabs, form_view],
		);
	}
	if tab == Tab::Project {
		return planning::scroll_page(
			"max-w-[52rem]",
			Some(planning::back_to_more(navigation, &route.entity_id)),
			"Project forecast",
			None,
			"Check your cash on each payment date, including the days before payday.",
			vec![tabs, form_view],
		);
	}
	let width_band = planning::chart_width_band();
	// An answer stays while the form changes, and says that it is an earlier
	// one until it is worked out again.
	let earlier = screen.form.with(|form| {
		screen.plans.with(|plans| match tab {
			Tab::Home => plans.home_asked.as_ref().is_some_and(|asked| *asked != form.home),
			Tab::Car => plans.car_asked.as_ref().is_some_and(|asked| *asked != form.car),
			Tab::Project | Tab::Purchase => false,
		})
	});
	let earlier_note = earlier.then(|| {
		Text("You have changed the form since this was worked out. “Show what it would do” brings it up to date.")
			.test_id("what-if-earlier")
			.role(Role::Status)
			.class("text-sm font-semibold")
			.class(crate::theme::TEXT_INK_2)
	});
	// On a narrow screen the answer sits below the questions, so its one
	// figure is also given above them. It stays there while the form changes:
	// a phone puts its keyboard away when something above a text box goes.
	let summary = (width_band != 2 && tab == Tab::Home)
		.then(|| {
			screen.plans.with(|plans| {
				plans
					.home_plan
					.as_ref()
					.map(|plan| match plan.reversion_payment_minor.filter(|_| plan.fixed_months > 0) {
						Some(after) => format!(
							"{} a month, then {}",
							screen.base.money(plan.initial_payment_minor),
							screen.base.money(after)
						),
						None => format!("{} a month", screen.base.money(plan.initial_payment_minor)),
					})
			})
		})
		.flatten()
		.map(|payment| {
			crate::components::sketch::sticker(
				crate::theme::GRAPE,
				223,
				View()
					.test_id("what-if-summary")
					.class("w-full flex-row flex-wrap items-center justify-between gap-x-3 gap-y-1 px-4 py-3")
					.child(
						// As short as "You'd pay", so the row keeps its height.
						Text(if earlier { "Earlier" } else { "You'd pay" })
							.class("text-base font-semibold"),
					)
					.child(
						Text(payment)
							.class(crate::theme::FIGURES)
							.class("max-w-full text-xl font-bold"),
					),
			)
		});
	let (run_btn, failed, results) = screen.plans.with(|plans| {
		let run_btn = {
			let screen = screen.clone();
			planning::primary(
				"Show what it would do",
				"Working it out…",
				plans.run == Run::Pending,
				move || screen.plan(),
			)
		};
		let failed = {
			let screen = screen.clone();
			planning::run_failed(
				plans.run,
				"Couldn’t work this out. Check the figures and try again.",
				move || screen.plan(),
			)
		};
		let results = match tab {
			Tab::Project | Tab::Purchase => None,
			Tab::Home => plans.home_plan.as_ref().map(|plan| {
				crate::services::display::memo(
					(0u8, plans.home_rev, width_band, &screen.base.currency),
					|| home_results(&screen.base, plan),
				)
			}),
			Tab::Car => plans.car_plan.as_ref().map(|plan| {
				crate::services::display::memo(
					(1u8, plans.car_rev, width_band, &screen.base.currency),
					|| car_results(&screen.base, plan),
				)
			}),
		};
		(run_btn, failed, results)
	});

	let prefs_view = screen.prefs.with(|prefs| preferences(&screen, prefs));
	let wide = width_band == 2;
	let sections = if wide {
		// Wide screens keep the answer beside the questions, so changing a
		// figure and reading its effect happen side by side.
		let form_side = [Some(tabs), Some(form_view), problem, Some(run_btn), failed, Some(prefs_view)]
			.into_iter()
			.flatten();
		let example_note = screen.form.with(|form| form.example).then(|| {
			let unit = 10_i64.pow(u32::from(screen.base.decimals()));
			Text(format!(
				"Worked out for an example {} home with a {} deposit, against your own cash. Change the figures to see yours.",
				screen.base.money(350_000 * unit),
				screen.base.money(35_000 * unit),
			))
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2)
		});
		let answer = match results {
			Some(results) => View()
				.class("w-full gap-3")
				.children(example_note)
				.children(earlier_note)
				.child(results),
			None => answer_waiting(),
		};
		vec![
			View()
				.class("w-full flex-row items-start gap-8")
				.child(View().class("min-w-0 flex-1 basis-0 gap-6").children(form_side))
				.child(
					View()
						.test_id("what-if-answer")
						.class("min-w-0 flex-1 basis-0 gap-6")
						.child(answer),
				),
		]
	} else {
		[
			Some(tabs),
			summary,
			Some(form_view),
			problem,
			Some(run_btn),
			failed,
			earlier_note,
			results,
			Some(prefs_view),
		]
		.into_iter()
		.flatten()
		.collect()
	};

	planning::scroll_page(
		if wide { "max-w-[80rem]" } else { "max-w-[48rem]" },
		Some(planning::back_to_more(navigation, &route.entity_id)),
		"What if I bought…",
		None,
		"Compare a home or car purchase, or plan a project by payment date. Monthly totals can hide a gap before payday.",
		sections,
	)
}

/// What the answer side of a wide What-if shows before the first answer:
/// where it will appear and what it will hold.
#[inline(never)]
fn answer_waiting() -> Element {
	use crate::components::ledger_icons::Icon;
	use crate::theme::{GRAPE, MINT, SKY, SUN};
	use leptoskit_skribble::ink::tone_class;
	let point = |icon: Icon, hue: crate::theme::Hue, words: &'static str| {
		View()
			.class("w-full flex-row items-center gap-3")
			.child(
				View()
					.aria_hidden(true)
					.class("size-8 shrink-0 items-center justify-center rounded-lg")
					.class(tone_class("bg", crate::theme::PAPER))
					.child(icon.draw("size-5", hue.pen)),
			)
			.child(Text(words).class("min-w-0 flex-1 text-base"))
	};
	// A faint month-by-month chart marks where the answer's chart lands.
	let bars = ["h-[70%]", "h-[64%]", "h-[52%]", "h-[58%]", "h-[40%]", "h-[46%]", "h-[30%]", "h-[38%]", "h-[26%]", "h-[34%]", "h-[22%]", "h-[30%]"]
		.into_iter()
		.map(|height| {
			View()
				.class("flex-1 rounded-t-md")
				.class(height)
				.class(tone_class("bg", SKY.pen))
				.class("opacity-25")
		});
	crate::components::sketch::sticker(
		SKY,
		41,
		View()
			.class("gap-4 p-5")
			.child(
				Heading(2, "Your answer shows here")
					.class(crate::theme::DISPLAY)
					.class("text-xl"),
			)
			.child(
				View()
					.aria_hidden(true)
					.class("h-32 w-full flex-row items-end gap-1.5 rounded-lg px-3 pt-3")
					.class(tone_class("bg", crate::theme::PAPER))
					.children(bars),
			)
			.child(point(Icon::Reflect, GRAPE, "Cash left each month, with and without it"))
			.child(point(Icon::Recurring, SUN, "Payment dates that land before payday"))
			.child(point(Icon::PiggyBank, MINT, "What it costs in total, and what you would own"))
			.child(
				Text("Fill in the figures, then press Show what it would do.")
					.class("text-base")
					.class(crate::theme::TEXT_INK_2),
			),
	)
}

#[inline(never)]
fn form_field(
	state: RwSignal<FormState>,
	label: &str,
	value: &str,
	keyboard: Keyboard,
	seed: i64,
	set: fn(&mut FormState, String),
) -> Element {
	planning::input(label, value, keyboard, seed, move |text| {
		state.update(|f| {
			set(f, text);
			f.problem = None;
			f.example = false;
		});
	})
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn money_field(
	state: RwSignal<FormState>,
	label: &str,
	value: &str,
	currency: &str,
	example: &str,
	keyboard: Keyboard,
	seed: i64,
	set: fn(&mut FormState, String),
) -> Element {
	planning::money_input(label, value, currency, example, keyboard, seed, move |text| {
		state.update(|f| {
			set(f, text);
			f.problem = None;
			f.example = false;
		});
	})
}

#[inline(never)]
fn car_row_field(
	state: RwSignal<FormState>,
	index: usize,
	label: &str,
	value: &str,
	keyboard: Keyboard,
	seed: i64,
	set: fn(&mut CarRow, String),
) -> Element {
	planning::input(label, value, keyboard, seed, move |text| {
		state.update(|f| {
			if let Some(row) = f.car.rows.get_mut(index) {
				set(row, text);
			}
			f.problem = None;
		});
	})
}

fn home_form(screen: &Screen, form: &HomeForm, uk: bool) -> Element {
	let sig = screen.form;
	let amount = screen.base.amount_keyboard();
	let f = |label: &str, val: &str, kb: Keyboard, seed: i64, set: fn(&mut FormState, String)| {
		form_field(sig, label, val, kb, seed, set)
	};
	let currency = screen.base.currency.clone();
	let m = |label: &str, val: &str, example: &str, seed: i64, set: fn(&mut FormState, String)| {
		money_field(sig, label, val, &currency, example, amount, seed, set)
	};
	let repayment = [
		(
			MortgageRepayment::Repayment,
			"Repayment",
			"Each payment pays off some of the loan, so you own the home at the end.",
		),
		(
			MortgageRepayment::InterestOnly,
			"Interest only",
			"Payments cover the interest only. The whole loan is still owed at the end.",
		),
	]
	.map(|(value, label, detail)| {
		calm_forms::choice_detail(label, detail, form.repayment == value)
			.on_press(move || sig.update(|f| f.home.repayment = value))
	});
	let buyer = [
		(HomeBuyerType::FirstTime, "First-time buyer"),
		(HomeBuyerType::Mover, "Moving home"),
		(HomeBuyerType::Additional, "Another property"),
	]
	.map(|(value, label)| {
		calm_forms::choice(label, form.buyer == value)
			.on_press(move || sig.update(|f| f.home.buyer = value))
	});
	let mut view = View()
		.class("w-full gap-4")
		.child(planning::pair(
			m("Price", &form.price, "350,000", 11, |f, v| f.home.price = v),
			m("Deposit", &form.deposit, "35,000", 12, |f, v| f.home.deposit = v),
		))
		.child(planning::pair(
			f("Mortgage term in years", &form.years, Keyboard::Number, 13, |f, v| f.home.years = v),
			f("Fixed for years", &form.fixed_years, Keyboard::Number, 14, |f, v| {
				f.home.fixed_years = v
			}),
		))
		.child(planning::with_hint(
			planning::input_hinted(
				"Interest rate %",
				&form.rate,
				Keyboard::Decimal,
				"Typical rate",
				15,
				move |text| {
					sig.update(|f| {
						f.home.rate = text;
						f.problem = None;
						f.example = false;
					})
				},
			),
			Some("Leave it blank to use a typical rate for your deposit. A typical rate is not an offer."),
		))
		.child(planning::labelled_radios("How it’s paid back", repayment))
		.child(planning::labelled_choices("Buyer type", buyer));
	if uk {
		let regions = [
			(Some("GB-ENG-NI"), "England or Northern Ireland"),
			(Some("scotland"), "Scotland"),
			(Some("wales"), "Wales"),
		]
		.map(|(value, label)| {
			calm_forms::choice(label, form.tax_region == value)
				.on_press(move || sig.update(|f| f.home.tax_region = value))
		});
		let markets = [
			(None, "Don’t look up prices"),
			(Some("united-kingdom"), "United Kingdom"),
			(Some("england"), "England"),
			(Some("london"), "London"),
			(Some("scotland"), "Scotland"),
			(Some("wales"), "Wales"),
			(Some("northern-ireland"), "Northern Ireland"),
		]
		.map(|(value, label)| {
			calm_forms::choice(label, form.market == value)
				.aria_label(format!("House prices: {label}"))
				.on_press(move || sig.update(|f| f.home.market = value))
		});
		let non_eng_ni = form
			.tax_region
			.filter(|region| !region.starts_with("GB-"))
			.map(|_| "Stamp duty is worked out for England and Northern Ireland only. Scotland’s and Wales’s taxes are left out.");
		view = view
			.child(planning::with_hint(planning::labelled_radios("Where is it?", regions), non_eng_ni))
			.child(planning::with_hint(
				planning::labelled_wrap_radios("House prices to compare with", markets),
				Some("From the UK House Price Index, published by HM Land Registry."),
			));
	}
	view.child(calm::section_heading("Optional: if your accounts don’t show it"))
		.child(m("Rent you’d stop paying each month", &form.rent, "", 16, |f, v| f.home.rent = v))
		.child(planning::pair(
			m("Take-home pay each month", &form.take_home, "", 17, |f, v| f.home.take_home = v),
			m("Yearly income before tax", &form.gross, "", 18, |f, v| f.home.gross = v),
		))
}

fn car_form(screen: &Screen, form: &CarForm) -> Element {
	let sig = screen.form;
	let amount = screen.base.amount_keyboard();
	let f = |label: &str, val: &str, kb: Keyboard, seed: i64, set: fn(&mut FormState, String)| {
		form_field(sig, label, val, kb, seed, set)
	};
	let condition = [(false, "New"), (true, "Used")].map(|(value, label)| {
		calm_forms::choice(label, form.used == value)
			.aria_label(format!("Car: {label}"))
			.on_press(move || sig.update(|f| f.car.used = value))
	});
	let rows = form
		.rows
		.iter()
		.enumerate()
		.map(|(index, row)| car_row(screen, index, row, form.rows.len()));
	let add = (form.rows.len() < MAX_CAR_OPTIONS).then(|| {
		calm::action("Add another way to pay").on_press(move || {
			sig.update(|f| {
				let number = f.car.rows.len() + 1;
				f.car.rows.push(CarRow::new(number, CarFinanceType::Pcp));
			})
		})
	});
	let reasons = View()
		.class("gap-1")
		.children(LifePreferenceTopic::ALL.into_iter().map(|topic| {
			let checked = form.reasons.contains(&topic);
			View()
				.class("flex-row items-center gap-2")
				.child(calm_forms::check(topic.label(), checked, move |on| {
					sig.update(|f| {
						f.car.reasons.retain(|kept| *kept != topic);
						if on {
							f.car.reasons.push(topic);
						}
					})
				}))
				.child(Text(topic.label()).aria_hidden(true))
		}));
	View()
		.class("w-full gap-4")
		.child(planning::labelled_choices("The car", condition))
		.children(rows)
		.children(add)
		.child(f("Years to compare over", &form.years, Keyboard::Number, 31, |f, v| f.car.years = v))
		.child(f("Insurance each month", &form.insurance, amount, 32, |f, v| f.car.insurance = v))
		.child(f("Fuel or charging each month", &form.fuel, amount, 33, |f, v| f.car.fuel = v))
		.child(planning::with_hint(
			f("Getting around without a car, each month", &form.alternative, amount, 34, |f, v| {
				f.car.alternative = v
			}),
			Some("Fares, taxis or hire you’d pay instead. It shows what the car costs on top."),
		))
		.child(planning::labelled("Why you want it", reasons))
		.child(hint("How much each reason matters comes from what you’ve told OpenBudget below."))
}

fn car_row(screen: &Screen, index: usize, row: &CarRow, count: usize) -> Element {
	let sig = screen.form;
	let amount = screen.base.amount_keyboard();
	let f = |label: &str, val: &str, kb: Keyboard, seed: i64, set: fn(&mut CarRow, String)| {
		car_row_field(sig, index, label, val, kb, seed, set)
	};
	let kinds = CarFinanceType::ALL.map(|kind| {
		calm_forms::choice(kind.label(), row.kind == kind)
			.aria_label(format!("{}: {}", row.label, kind.label()))
			.on_press(move || {
				sig.update(|f| {
					if let Some(entry) = f.car.rows.get_mut(index) {
						entry.kind = kind;
					}
				})
			})
	});
	let seed = 40 + index as i64 * 8;
	let financed = row.kind != CarFinanceType::Cash;
	let remove = (count > 1).then(|| {
		planning::action_labelled("Remove", format!("Remove {}", row.label), move || {
			sig.update(|f| {
				if f.car.rows.len() > 1 && index < f.car.rows.len() {
					f.car.rows.remove(index);
				}
			})
		})
	});
	View()
		.class("relative w-full gap-3 pt-3")
		.child(calm::row_rule(Rule::Light))
		.child(
			View()
				.class("flex-row items-center justify-between gap-3")
				.child(calm::section_heading(&row.label))
				.children(remove),
		)
		.child(f("Name", &row.label, Keyboard::Text, seed, |r, v| r.label = v))
		.child(planning::labelled_wrap_radios("Paid for by", kinds))
		.child(f("Car price", &row.price, amount, seed + 1, |r, v| r.price = v))
		.children(financed.then(|| f("Deposit", &row.deposit, amount, seed + 2, |r, v| r.deposit = v)))
		.children(
			(financed && row.kind != CarFinanceType::Lease)
				.then(|| f("APR %", &row.apr, Keyboard::Decimal, seed + 3, |r, v| r.apr = v)),
		)
		.children(financed.then(|| f("Months", &row.months, Keyboard::Number, seed + 4, |r, v| {
			r.months = v
		})))
		.children((row.kind == CarFinanceType::Pcp).then(|| {
			planning::with_hint(
				f("Final payment to keep it", &row.final_payment, amount, seed + 5, |r, v| {
					r.final_payment = v
				}),
				Some("Blank uses a typical guaranteed future value."),
			)
		}))
		.children((row.kind == CarFinanceType::Lease).then(|| {
			f("Monthly rental", &row.rental, amount, seed + 6, |r, v| r.rental = v)
		}))
}

fn check_sentence(base: &ScreenBase, check: &PlanCheckView) -> (String, String) {
	let money = |minor: Option<i64>| minor.map(|m| base.money(m)).unwrap_or_default();
	let gap = check.gap_minor.map(|gap| base.money(gap));
	let title = match check.id.as_str() {
		"cash-for-upfront" => "Cash for the deposit and costs",
		"buffer-after-purchase" => "Three months of essentials left after",
		"deposit-band" => "Deposit big enough for a mortgage",
		"loan-to-income" => "Loan compared with income",
		"payment-share" => "Payment compared with take-home pay",
		"surplus-after" => "Money left each month after",
		"stressed-surplus" => "Money left if rates rose 3 points",
		other => other,
	};
	let detail = match (check.id.as_str(), check.status.as_str()) {
		(_, "unknown") => "Not enough figures to tell.".to_owned(),
		("cash-for-upfront", _) => {
			format!("You have {}; it needs {}.", money(check.actual), money(Some(check.target)))
		}
		("buffer-after-purchase", _) => format!(
			"{} would be left; three months of essentials is {}.",
			money(check.actual),
			money(Some(check.target))
		),
		("deposit-band", "met") => {
			format!("The loan is {} of the price.", percent_text(check.actual.unwrap_or(0)))
		}
		("deposit-band", _) => format!(
			"The loan is {} of the price; most lenders stop at {}.{}",
			percent_text(check.actual.unwrap_or(0)),
			percent_text(check.target),
			gap.as_ref()
				.map(|gap| format!(" About {gap} more deposit reaches it."))
				.unwrap_or_default(),
		),
		("loan-to-income", _) => format!(
			"{:.2} times your yearly income. Lenders limit loans above {:.1} times.",
			check.actual.unwrap_or(0) as f64 / 100.0,
			check.target as f64 / 100.0
		),
		("payment-share", _) => format!(
			"{} of take-home pay; above {} is often stretched.",
			percent_text(check.actual.unwrap_or(0)),
			percent_text(check.target)
		),
		(_, _) => match gap {
			Some(gap) => format!("{gap} short each month."),
			None => format!("{} spare each month.", money(check.actual)),
		},
	};
	(title.to_owned(), detail)
}

fn checks(base: &ScreenBase, checks: &[PlanCheckView]) -> Element {
	let rows: Vec<_> = checks
		.iter()
		.map(|check| {
			let (title, detail) = check_sentence(base, check);
			let (mark, tone) = match check.status.as_str() {
				"met" => ("Met", planning::TEXT_FUNDED_PEN),
				"notMet" => ("Not yet", planning::TEXT_OVERSPENT_PEN),
				_ => ("Unknown", planning::TEXT_INK_2),
			};
			calm::spoken(
				View()
					.role(Role::ListItem)
					.class("relative gap-0.5 py-2")
					.child(calm::row_rule(Rule::Light))
					.child(
						View()
							.class("flex-row justify-between gap-3")
							.child(Text(title.clone()).class("min-w-0 flex-1 text-base"))
							.child(Text(mark).class("shrink-0 text-base font-semibold").class(tone)),
					)
					.child(hint(&detail)),
				format!("{title}: {mark}. {detail}"),
			)
		})
		.collect();
	planning::titled_list(
		None,
		"What lenders and your budget would look at",
		"Checks",
		None,
		rows,
		None,
	)
}

/// Every third month, labelled at each whole year.
fn sampled(what_if: &PurchaseWhatIfView) -> (Vec<String>, Vec<i64>, Vec<i64>) {
	let months: Vec<_> = what_if.months.iter().filter(|m| m.month % 3 == 0).collect();
	let labels = months
		.iter()
		.map(|month| match month.month {
			0 => "Now".to_owned(),
			at if at % 12 == 0 => format!("{}y", at / 12),
			_ => String::new(),
		})
		.collect();
	(
		labels,
		months.iter().map(|m| m.baseline_net_worth_minor).collect(),
		months.iter().map(|m| m.scenario_net_worth_minor).collect(),
	)
}

fn month_effect(base: &ScreenBase, what_if: &PurchaseWhatIfView, label: &str) -> Element {
	let (labels, without, with) = sampled(what_if);
	let years = what_if.months.last().map_or(0, |month| month.month / 12);
	let words = format!(
		"What you own minus what you owe, over {years} years: {} without {label}, {} with it.",
		base.money(without.last().copied().unwrap_or(0)),
		base.money(with.last().copied().unwrap_or(0)),
	);
	let mut chart = LineChart::new("what-if-net-worth", words, base.currency.clone(), labels)
		.series(Series::new("Without it", without, GRAPE))
		.series(Series::new(format!("With {label}"), with, PINK))
		.now(0);
	if let Some(month) = what_if.first_month_cash_below_zero {
		chart = chart.marker(Marker::new(f64::from(month) / 3.0, "Cash runs out", CORAL));
	}
	let mut sentences = vec![format!(
		"Each month you have {} spare now, and would have {} after.",
		base.money(what_if.surplus_now_minor),
		base.money(what_if.surplus_after_minor)
	)];
	if what_if.shortfall_minor > 0 {
		sentences.push(if what_if.cuts_cover_shortfall {
			format!(
				"That leaves {} a month to find. Cutting the spending below would cover it.",
				base.money(what_if.shortfall_minor)
			)
		} else if what_if.income_needed_minor > 0 {
			format!(
				"That leaves {} a month to find. Even after the cuts below, it needs about {} more take-home pay a month.",
				base.money(what_if.shortfall_minor),
				base.money(what_if.income_needed_minor)
			)
		} else {
			format!("That leaves {} a month to find.", base.money(what_if.shortfall_minor))
		});
	}
	if let Some(month) = what_if.first_month_cash_below_zero {
		sentences.push(if month == 0 {
			"The cash to pay at the start is more than the cash you have.".into()
		} else {
			format!("At this pace your cash would run out in month {month}.")
		});
	}
	let cuts = (!what_if.cuts.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(calm::section_heading("What could give"))
			.child(hint("Flexible spending, largest first. Your choice what, if anything, changes."))
			.children(what_if.cuts.iter().map(|cut| {
				calm::data_row(
					&cut.name,
					Some(hint(&format!("now {} a month", base.money(cut.monthly_minor)))),
					&format!("−{}", base.money(cut.cut_minor)),
				)
			}))
	});
	View()
		.class("gap-3")
		.child(calm::section_heading("Your month and the years ahead"))
		.children(planning::body_lines(sentences))
		.child(chart.render())
		.children(cuts)
		.children(what_if.baseline_notes.iter().map(|note| hint(note)))
}

fn home_results(base: &ScreenBase, plan: &HomePlanView) -> Element {
	let rate = format!(
		"{}{}",
		percent_text(i64::from(plan.initial_rate_bps)),
		if plan.rate_is_typical { ", a typical rate for this deposit" } else { "" }
	);
	let owning = match plan.months_to_own {
		Some(months) => format!("You’d own it outright after {}.", years_and_months(months)),
		None => format!(
			"The loan isn’t paid down: {} would still be owed at the end of the term, to repay by selling or another way.",
			base.money(plan.balance_at_end_minor)
		),
	};
	let mut figures = vec![
		("Loan", base.money(plan.loan_minor)),
		("Loan to value", percent_text(i64::from(plan.ltv_bps))),
		("Interest rate", rate),
	];
	if let Some(after) = plan.reversion_payment_minor {
		figures.push(("After the fixed period", format!("{} a month", base.money(after))));
	}
	figures.push(("Interest only would be", format!("{} a month", base.money(plan.interest_only_payment_minor))));
	figures.push(("If rates rose 3 points", format!("{} a month", base.money(plan.stressed_payment_minor))));
	figures.push(("Interest over the term", base.money(plan.total_interest_minor)));
	// The cash needed on the day is the deposit, the stamp duty and the
	// other costs, each on its own row so the three add up to it.
	figures.push(("Deposit", base.money(plan.upfront_cash_minor - plan.buying_costs_minor)));
	let tax = plan.property_tax_minor.unwrap_or(0);
	if let Some(tax) = plan.property_tax_minor {
		figures.push(("Stamp duty", base.money(tax)));
	}
	let other_costs = plan.buying_costs_minor - tax;
	if other_costs != 0 {
		figures.push(("Fees and moving costs", base.money(other_costs)));
	}
	figures.push(("Cash needed on the day", base.money(plan.upfront_cash_minor)));
	figures.push(("Owning it each month", base.money(plan.monthly_owning_minor)));
	let ready = plan.months_until_cash_ready.filter(|m| *m > 0).map(|months| {
		Text(format!(
			"At what you save now, you’d have the cash for this in about {}.",
			years_and_months(months)
		))
		.class("text-base")
	});
	let trend = plan.market_trend.as_ref().map(|trend| {
		let change = i64::from(trend.annual_change_bps);
		let direction = if change >= 0 { "rose" } else { "fell" };
		View()
			.class("gap-1")
			.child(calm::section_heading("House prices"))
			.child(
				Text(format!(
					"Prices in {} {} {} in the year to {}. The average home was {}{}.",
					trend.region_name,
					direction,
					percent_text(change.abs()),
					trend.month,
					base.money(trend.average_price_minor),
					trend
						.first_time_buyer_average_minor
						.map(|price| format!(", or {} for first-time buyers", base.money(price)))
						.unwrap_or_default()
				))
				.class("text-base"),
			)
			.child(planning::external_link("UK House Price Index".into(), trend.source_url.clone()))
	});
	// A fixed rate ends: the headline says for how long, and what follows.
	let fixed = plan.fixed_months > 0 && plan.reversion_payment_minor.is_some();
	let first_label = if fixed {
		format!("Monthly payment for the first {}", years_and_months(plan.fixed_months as i32))
	} else {
		"Monthly payment".to_owned()
	};
	let then_line = plan.reversion_payment_minor.filter(|_| fixed).map(|after| {
		Text(format!("Then {} a month after the fixed rate ends.", base.money(after)))
			.class("text-base font-semibold")
			.test_id("what-if-then")
	});
	View()
		.class("gap-6")
		.test_id("home-results")
		.child(calm::headline(&first_label, &base.money(plan.initial_payment_minor)))
		.children(then_line)
		.child(Text(owning).class("text-base"))
		.children(payment_chart(base, plan))
		.child(planning::figure_rows(None, figures))
		.child(checks(base, &plan.checks))
		.children(ready)
		.child(month_effect(base, &plan.what_if, "the home"))
		.children(equity_chart(base, plan))
		.children(trend)
		.children(rent_chart(base, plan))
		.child(planning::footer(&plan.assumptions, &plan.sources, &plan.signposts, None, GUIDANCE))
}

/// Where each year's payments go: capital that pays the loan down, and
/// interest, with the years at the fixed rate flagged.
fn payment_chart(base: &ScreenBase, plan: &HomePlanView) -> Option<Element> {
	let years = &plan.payment_years;
	let last = years.last()?;
	let interest: i64 = years.iter().map(|y| y.interest_minor).sum();
	let capital: i64 = years.iter().map(|y| y.capital_minor).sum();
	let fixed_years = plan.fixed_months.div_ceil(12).min(years.len());
	let mut words = format!(
		"Over {} years the payments repay {} of loan and {} of interest.",
		last.year,
		base.money(capital),
		base.money(interest),
	);
	if fixed_years > 0 && plan.reversion_payment_minor.is_some() {
		words.push_str(&format!(
			" The rate is fixed for the first {}.",
			planning::months_words(plan.fixed_months as i32)
		));
	}
	let labels = years
		.iter()
		.map(|y| planning::year_label(y.year, 5, false))
		.collect();
	let mut chart = BarChart::new("what-if-payments", words, base.currency.clone(), labels)
		.bars(Bars::new(
			"Pays down the loan",
			years.iter().map(|y| y.capital_minor).collect(),
			MINT,
			FillStyle::Solid,
		))
		.bars(Bars::new(
			"Interest",
			years.iter().map(|y| y.interest_minor).collect(),
			CORAL,
			FillStyle::Hachure,
		))
		.stacked()
		.height(200.0);
	if fixed_years > 0 && plan.reversion_payment_minor.is_some() {
		chart = chart.flag((0..fixed_years).collect(), "At the fixed rate");
	}
	Some(planning::chart_section("Where the payments go", chart.render()))
}

fn equity_chart(base: &ScreenBase, plan: &HomePlanView) -> Option<Element> {
	let case = |id: &str| plan.growth_cases.iter().find(|case| case.id == id);
	let expected = case("expected").or_else(|| plan.growth_cases.first())?;
	let low = case("low").unwrap_or(expected);
	let high = case("high").unwrap_or(expected);
	let labels: Vec<String> = expected
		.years
		.iter()
		.map(|p| planning::year_label(p.year, 5, false))
		.collect();
	let last = expected.years.last()?;
	let mut words = format!(
		"Prices growing {} a year: after {} years the home is worth {}, {} is owed, and your share is {}.",
		percent_text(i64::from(expected.annual_growth_bps)),
		last.year,
		base.money(last.value_minor),
		base.money(last.balance_minor),
		base.money(last.equity_minor),
	);
	if let Some(year) = low.first_negative_equity_year {
		words.push_str(&format!(
			" If prices grew {} a year, you’d owe more than it’s worth in year {year}.",
			percent_text(i64::from(low.annual_growth_bps))
		));
	}
	let mut chart = LineChart::new("what-if-equity", words, base.currency.clone(), labels)
		.band(Band {
			label: format!(
				"Your share if prices grew {} to {}",
				percent_text(i64::from(low.annual_growth_bps)),
				percent_text(i64::from(high.annual_growth_bps))
			),
			low: low.years.iter().map(|p| p.equity_minor).collect(),
			high: high.years.iter().map(|p| p.equity_minor).collect(),
			hue: SKY,
		})
		.series(
			Series::new("Your share", expected.years.iter().map(|p| p.equity_minor).collect(), MINT)
				.stroke(Stroke::Area),
		)
		.series(
			Series::new("Owed", expected.years.iter().map(|p| p.balance_minor).collect(), CORAL)
				.stroke(Stroke::Dashed),
		);
	if let Some(year) = low.first_negative_equity_year {
		chart = chart.marker(Marker::new(f64::from(year), "Owe more than it’s worth", CORAL));
	}
	Some(planning::chart_section("Is it growing?", chart.render()))
}

fn rent_chart(base: &ScreenBase, plan: &HomePlanView) -> Option<Element> {
	let last = plan.rent_vs_buy.last()?;
	let labels: Vec<String> = plan
		.rent_vs_buy
		.iter()
		.map(|p| planning::year_label(p.year, 5, false))
		.collect();
	let break_even = plan
		.growth_cases
		.iter()
		.find(|case| case.id == "expected")
		.and_then(|case| case.rent_buy_break_even_year);
	let words = format!(
		"After {} years, buying leaves you with {} and renting while investing the difference leaves {}.{}",
		last.year,
		base.money(last.buy_wealth_minor),
		base.money(last.rent_wealth_minor),
		match break_even {
			Some(year) => format!(" Buying comes out ahead from year {year}."),
			None => " Buying doesn’t come out ahead in this time.".to_owned(),
		}
	);
	let mut chart = LineChart::new("what-if-rent-buy", words, base.currency.clone(), labels)
		.series(Series::new("Buying", plan.rent_vs_buy.iter().map(|p| p.buy_wealth_minor).collect(), MINT))
		.series(Series::new("Renting", plan.rent_vs_buy.iter().map(|p| p.rent_wealth_minor).collect(), SUN));
	if let Some(year) = break_even {
		// The first point is year one.
		chart = chart.marker(Marker::new(f64::from(year - 1), "Buying ahead", MINT));
	}
	Some(planning::chart_section("Renting or buying", chart.render()))
}

fn car_results(base: &ScreenBase, plan: &CarPlanView) -> Element {
	let years = plan.horizon_months / 12;
	let cheapest = plan.options.iter().min_by_key(|o| o.net_monthly_cost_minor);
	let names: Vec<String> = plan.options.iter().map(|o| o.label.clone()).collect();
	let costs = Bars::new(
		"Each month, after what it’s worth at the end",
		plan.options.iter().map(|o| o.net_monthly_cost_minor).collect(),
		SKY,
		FillStyle::Hachure,
	);
	let words = format!(
		"What each way costs a month over {years} years, after what the car is worth at the end: {}.",
		plan.options
			.iter()
			.map(|o| format!("{} {}", o.label, base.money(o.net_monthly_cost_minor)))
			.collect::<Vec<_>>()
			.join(", ")
	);
	let options = plan.options.iter().map(|option| {
		let mut rows = vec![
			("Each month", base.money(option.monthly_payment_minor)),
			("Upfront", base.money(option.upfront_minor)),
		];
		if option.final_payment_minor > 0 {
			rows.push(("Final payment", base.money(option.final_payment_minor)));
		}
		rows.push(("Interest", base.money(option.interest_minor)));
		rows.push(("Running costs", base.money(option.running_minor)));
		rows.push((
			if option.owns { "Worth at the end, yours" } else { "Handed back at the end" },
			base.money(option.value_at_end_minor),
		));
		rows.push(("Cost over the whole time", base.money(option.net_cost_minor)));
		if let Some(extra) = option.extra_over_alternative_minor {
			rows.push(("More than going without, a month", base.money(extra)));
		}
		let heading = format!("{} · {}", option.label, option.kind.label());
		planning::figure_rows(Some(&heading), rows)
	});
	let reasons = (!plan.reasons.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(calm::section_heading("Why it might be worth it to you"))
			.children(plan.reasons.iter().map(|reason| {
				calm::data_row(
					&reason.label,
					reason.from_preference.then(|| hint("from what you’ve told OpenBudget")),
					&format!("{} of 5", reason.importance),
				)
			}))
			.child(hint("A car that gets you to work, carries a family or gives you energy for the rest of life can be worth more than its cost. Only you can weigh that; the figures show the price of it."))
	});
	View()
		.class("gap-6")
		.test_id("car-results")
		.children(cheapest.map(|option| {
			calm::headline(
				&format!("Lowest monthly cost: {}", option.label),
				&base.money(option.net_monthly_cost_minor),
			)
		}))
		.child(
			BarChart::new("what-if-car-costs", words, base.currency.clone(), names)
				.bars(costs)
				.render(),
		)
		.children(options)
		.children(reasons)
		.child(month_effect(base, &plan.what_if, &plan.what_if_label))
		.child(planning::footer(&plan.assumptions, &plan.sources, &plan.signposts, None, GUIDANCE))
}

fn preferences(screen: &Screen, prefs: &PreferencesState) -> Element {
	let sig = screen.prefs;
	let list = prefs.preferences.iter().map(|row| {
		let actions = row
			.id
			.clone()
			.map(|id| {
				let screen = screen.clone();
				planning::forget_action(&row.statement, move || screen.forget(id.clone()))
			})
			.into_iter()
			.collect();
		let detail = format!("{} · {} of 5", row.topic.label(), row.importance);
		planning::saved_item_row(&row.statement, &detail, false, false, actions)
	});
	let topics = LifePreferenceTopic::ALL.map(|topic| {
		calm_forms::choice(topic.label(), prefs.draft.topic == topic)
			.aria_label(format!("About: {}", topic.label()))
			.on_press(move || sig.update(|p| p.draft.topic = topic))
	});
	let importance = (1..=5).map(|value| {
		calm_forms::choice(&value.to_string(), prefs.draft.importance == value)
			.aria_label(format!("Matters: {value} of 5"))
			.on_press(move || sig.update(|p| p.draft.importance = value))
	});
	let statement = planning::input_with_error(
		"Something that matters",
		&prefs.draft.statement,
		Keyboard::Text,
		prefs.problem.clone(),
		71,
		move |text| {
			sig.update(|p| {
				p.draft.statement = text;
				p.problem = None;
			});
		},
	);
	let save = {
		let screen = screen.clone();
		calm::action(if prefs.saving { "Keeping…" } else { "Keep this" })
			.enabled(!prefs.saving)
			.on_press(move || screen.save_preference())
	};
	let loading = planning::load_notice(
		prefs.loaded,
		prefs.failed,
		"Reading what matters to you…",
		"Couldn’t read what you’ve told OpenBudget.",
		{
			let screen = screen.clone();
			move || screen.load_preferences()
		},
	)
	.or_else(|| {
		prefs.preferences.is_empty().then(|| {
			hint("Nothing yet. Tell OpenBudget what matters, and plans and the Money Guide weigh it.")
		})
	});
	View()
		.class("gap-3 pt-4")
		.test_id("what-matters")
		.child(calm::section_heading("What matters to you"))
		.child(hint("OpenBudget weighs these when it shows what a purchase is worth to you. The Money Guide can suggest one, and nothing is kept until you say so."))
		.children(loading)
		.children((!prefs.preferences.is_empty()).then(|| {
			View().role(Role::List).aria_label("What matters to you").children(list)
		}))
		.child(statement)
		.child(planning::labelled_wrap_radios("About", topics))
		.child(planning::labelled_wrap_radios("How much it matters", importance))
		.child(save.class("self-start"))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_home_request_reads_amounts_in_minor_units_and_years_as_months() {
		let form = HomeForm {
			price: "250,000".into(),
			deposit: "25000".into(),
			rate: "4.5".into(),
			tax_region: Some("GB-ENG-NI"),
			market: Some("england"),
			..HomeForm::default()
		};
		let request = home_request(&form, 2).unwrap();
		assert_eq!(request.price_minor, 25_000_000);
		assert_eq!(request.deposit_minor, 2_500_000);
		assert_eq!(request.term_months, 300);
		assert_eq!(request.initial_months, 24);
		assert_eq!(request.initial_rate_bps, Some(450));
		assert_eq!(request.tax_region.as_deref(), Some("GB-ENG-NI"));
		assert_eq!(request.market_region.as_deref(), Some("england"));
		assert_eq!(request.monthly_rent_minor, None);
	}

	#[test]
	fn a_home_request_explains_what_is_wrong() {
		let mut form = HomeForm::default();
		assert_eq!(home_request(&form, 2).unwrap_err(), "Enter the price.");
		form.price = "100000".into();
		form.deposit = "100000".into();
		assert_eq!(home_request(&form, 2).unwrap_err(), "The deposit must be less than the price.");
		form.deposit = "5000".into();
		form.fixed_years = "30".into();
		assert_eq!(
			home_request(&form, 2).unwrap_err(),
			"The fixed period must fit inside the term."
		);
		form.fixed_years = "5".into();
		form.rate = "lots".into();
		assert_eq!(home_request(&form, 2).unwrap_err(), "Rate needs a percentage, such as 4.5.");
		// Scotland and Wales have their own taxes, which are not worked out.
		form.rate.clear();
		form.tax_region = Some("scotland");
		assert_eq!(home_request(&form, 2).unwrap().tax_region, None);
	}

	#[test]
	fn a_car_request_sends_only_the_fields_each_way_uses() {
		let mut form = CarForm::default();
		form.rows[0].price = "20000".into();
		form.rows[0].apr = "7.9".into();
		form.rows.push(CarRow {
			price: "20000".into(),
			rental: "250".into(),
			apr: "3".into(),
			..CarRow::new(2, CarFinanceType::Lease)
		});
		form.reasons = vec![LifePreferenceTopic::Family];
		let request = car_request(&form, 2).unwrap();
		assert_eq!(request.horizon_months, 48);
		assert_eq!(request.options[0].apr_bps, Some(790));
		assert_eq!(request.options[0].monthly_rental_minor, None);
		assert_eq!(request.options[1].apr_bps, None);
		assert_eq!(request.options[1].monthly_rental_minor, Some(25_000));
		let reasons = request.reasons.unwrap();
		assert_eq!(reasons[0].label, "Family");
		assert_eq!(reasons[0].importance, None);

		form.rows[1].rental.clear();
		assert_eq!(car_request(&form, 2).unwrap_err(), "Enter the option 2 monthly rental.");
	}

	#[test]
	fn figures_read_as_people_say_them() {
		assert_eq!(percent_text(450), "4.5%");
		assert_eq!(percent_text(9_500), "95%");
		assert_eq!(years_and_months(300), "25 years");
		assert_eq!(years_and_months(262), "21 years 10 months");
		assert_eq!(years_and_months(7), "7 months");
	}
}
