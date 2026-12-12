//! "What if I bought this": a home or a car worked out against the budget's
//! own money, with the month it leaves, the checks lenders look at, and
//! charts of the years ahead. The figures are illustrations, never a pick of
//! a lender, deal or agreement: the screen says so and points to free help.

use leptoskit::native::FocusRequest;
use leptoskit::native::Keyboard;
use leptoskit::native::Reveal;
use leptoskit::native::Role;
use leptoskit::native::ScrollAlign;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::ink::tone_class;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::parse_minor_units;
use openbudget_serverpod_client::CarFinanceType;
use openbudget_serverpod_client::CarOptionInput;
use openbudget_serverpod_client::CarPlanRequest;
use openbudget_serverpod_client::CarPlanView;
use openbudget_serverpod_client::HomeBuyerType;
use openbudget_serverpod_client::HomePlanRequest;
use openbudget_serverpod_client::HomePlanView;
use openbudget_serverpod_client::LifePreference;
use openbudget_serverpod_client::LifePreferenceTopic;
use openbudget_serverpod_client::MortgageRepayment;
use openbudget_serverpod_client::PlanCheckView;
use openbudget_serverpod_client::PlanSourceView;
use openbudget_serverpod_client::PurchaseReasonInput;
use openbudget_serverpod_client::PurchaseWhatIfView;

use super::index::More;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm_forms;
use crate::components::charts::Band;
use crate::components::charts::BarChart;
use crate::components::charts::Bars;
use crate::components::charts::LineChart;
use crate::components::charts::Marker;
use crate::components::charts::Series;
use crate::components::charts::Stroke;
use crate::components::entry_form;
use crate::components::sketch::sketch_editor;
use crate::receipt_entry::open_link;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

#[derive(Route, Clone, Debug, PartialEq, Default)]
pub struct WhatIf {
	pub entity_id: String,
	/// `home` or `car`. A home when absent.
	pub kind: Option<String>,
}

/// The words every result carries: these are illustrations, not advice.
pub(crate) const GUIDANCE: &str = "Guidance, not advice. These are illustrations from your own figures and typical rates, not an offer or a pick of any lender, deal or agreement.";

const MAX_CAR_OPTIONS: usize = 5;
const SHOW_PLAN: &str = "Show what it would do";

// Give native layouts an explicit width once the column fits beside the rail.
pub(super) const SCENARIO_WIDTH: &str = "max-w-[48rem] min-[900px]:w-[768px]";

/// Money and percentages can share a keyboard, but only money has a currency.
pub(super) enum ScenarioField {
	Money,
	Percent,
	Number,
	Text,
}

impl ScenarioField {
	pub(super) fn render(self, label: &str, field: Element, currency: &str, seed: i64) -> Element {
		let keyboard = match self {
			Self::Money => calm_forms::amount_keyboard(currency),
			Self::Percent => Keyboard::Decimal,
			Self::Number => Keyboard::Number,
			Self::Text => Keyboard::Text,
		};
		let field = field.keyboard(keyboard);
		if !matches!(self, Self::Money) {
			return entry_form::field(label, field, None, seed);
		}

		// Keep the unit visible for prefilled amounts and out of the editable value.
		View()
			.class("gap-1")
			.child(
				View()
					.class("flex-row items-center gap-2")
					.child(Text(label).class("min-w-0 flex-1 text-base font-semibold"))
					.child(
						Text(currency)
							.aria_hidden(true)
							.class("shrink-0 text-sm font-semibold")
							.class(tone_class("text", INK_2)),
					),
			)
			.child(sketch_editor(
				field.aria_label(label).aria_description(currency),
				seed,
			))
	}
}

/// The same focus and reveal pair as calm::arrives, requested on explicit
/// success so a second calculation can land on a heading already on screen.
#[derive(Clone, Copy)]
pub(super) struct ScenarioResults {
	focus: FocusRequest,
	reveal: Reveal,
}

impl ScenarioResults {
	#[track_caller]
	pub(super) fn new() -> Self {
		Self {
			focus: FocusRequest::new(),
			reveal: Reveal::new(),
		}
	}

	pub(super) fn show(self) {
		self.focus.request();
		self.reveal.request();
	}

	pub(super) fn heading(self, title: &str, current: bool, action: &str) -> Element {
		if current {
			calm::section_heading(title)
				.focus_on(self.focus)
				.reveal_on(self.reveal, ScrollAlign::Start)
		} else {
			View()
				.class("gap-1")
				.child(calm::section_heading("Previous results"))
				.child(
					Status(format!("Choose “{action}” to include your changes."))
						.class("text-base"),
				)
		}
	}
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Tab {
	#[default]
	Home,
	Car,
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

#[derive(Clone, Debug, Default, PartialEq)]
enum Run {
	#[default]
	Idle,
	Pending,
	Failed,
}

#[derive(Clone, Debug, PartialEq)]
struct PreferenceDraft {
	topic: LifePreferenceTopic,
	statement: String,
	importance: i32,
}

impl Default for PreferenceDraft {
	fn default() -> Self {
		Self {
			topic: LifePreferenceTopic::Home,
			statement: String::new(),
			importance: 3,
		}
	}
}

#[derive(Clone, Default)]
struct State {
	tab: Tab,
	home: HomeForm,
	car: CarForm,
	problem: Option<String>,
	run: Run,
	home_plan: Option<(HomeForm, HomePlanView)>,
	car_plan: Option<(CarForm, CarPlanView)>,
	preferences: Vec<LifePreference>,
	preferences_loaded: bool,
	preferences_failed: bool,
	draft: PreferenceDraft,
	saving: bool,
	preference_problem: Option<String>,
}

#[derive(Clone)]
struct Screen {
	route: WhatIf,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	state: RwSignal<State>,
	results: ScenarioResults,
	currency: String,
}

impl Screen {
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& matches!(
				self.navigation.current(),
				AppRoute::WhatIf(route) if route.entity_id == self.route.entity_id
			) && self.state.try_with_untracked(|_| ()).is_some()
	}

	fn decimals(&self) -> u8 {
		currency_decimals_for_code(&self.currency)
	}

	fn load_preferences(&self) {
		if !self.active() {
			return;
		}
		self.state.update(|state| state.preferences_failed = false);
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let entity_id = screen.route.entity_id.clone();
					async move { client.list_preferences(&token, &entity_id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| match result {
				Ok(rows) => {
					state.preferences = rows;
					state.preferences_loaded = true;
				}
				Err(_) => state.preferences_failed = true,
			});
		});
	}

	fn plan(&self) {
		if !self.active() {
			return;
		}
		let (tab, home, car, draft, pending) = self.state.with_untracked(|state| {
			(
				state.tab,
				state.home.clone(),
				state.car.clone(),
				state.draft.clone(),
				state.run == Run::Pending,
			)
		});
		if pending {
			return;
		}
		let decimals = self.decimals();
		let request = match tab {
			Tab::Home => home_request(&home, decimals).map(Request::Home),
			Tab::Car => car_request(&car, decimals).map(Request::Car),
		};
		let request = match request {
			Ok(request) => request,
			Err(problem) => {
				self.state.update(|state| state.problem = Some(problem));
				return;
			}
		};
		self.state.update(|state| {
			state.problem = None;
			state.run = Run::Pending;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let outcome = match request {
				Request::Home(request) => screen
					.session
					.request(|client, token| {
						let (entity_id, request) = (entity_id.clone(), request.clone());
						async move { client.plan_home(&token, &entity_id, &request).await }
					})
					.await
					.map(Planned::Home),
				Request::Car(request) => screen
					.session
					.request(|client, token| {
						let (entity_id, request) = (entity_id.clone(), request.clone());
						async move { client.plan_car(&token, &entity_id, &request).await }
					})
					.await
					.map(Planned::Car),
			};
			if !screen.active() {
				return;
			}
			screen.state.update(|state| match outcome {
				Ok(Planned::Home(plan)) => {
					if state.tab == tab && state.home == home && state.draft == draft {
						screen.results.show();
					}
					state.home_plan = Some((home, plan));
					state.run = Run::Idle;
				}
				Ok(Planned::Car(plan)) => {
					if state.tab == tab && state.car == car && state.draft == draft {
						screen.results.show();
					}
					state.car_plan = Some((car, plan));
					state.run = Run::Idle;
				}
				Err(_) => state.run = Run::Failed,
			});
		});
	}

	fn save_preference(&self) {
		if !self.active() {
			return;
		}
		let (draft, saving) = self
			.state
			.with_untracked(|state| (state.draft.clone(), state.saving));
		if saving {
			return;
		}
		let statement = draft.statement.trim().to_owned();
		if statement.is_empty() {
			self.state.update(|state| {
				state.preference_problem = Some("Write what matters to you first.".into());
			});
			return;
		}
		if statement.chars().count() > 280 {
			self.state.update(|state| {
				state.preference_problem = Some("Keep it to 280 characters.".into());
			});
			return;
		}
		self.state.update(|state| {
			state.saving = true;
			state.preference_problem = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let entity_id = screen.route.entity_id.clone();
					let statement = statement.clone();
					async move {
						client
							.save_preference(
								&token,
								&entity_id,
								draft.topic,
								&statement,
								draft.importance,
								None,
							)
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				state.saving = false;
				match result {
					Ok(saved) => {
						state.preferences.insert(0, saved);
						state.draft = PreferenceDraft {
							topic: state.draft.topic,
							..PreferenceDraft::default()
						};
					}
					Err(_) => {
						state.preference_problem = Some("That wasn’t kept. Try again.".into());
					}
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
				.session
				.request(|client, token| {
					let (entity_id, id) = (screen.route.entity_id.clone(), id.clone());
					async move { client.delete_preference(&token, &entity_id, &id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| match result {
				Ok(()) => state
					.preferences
					.retain(|row| row.id.as_deref() != Some(id.as_str())),
				Err(_) => {
					state.preference_problem = Some("That wasn’t forgotten. Try again.".into());
				}
			});
		});
	}

	fn open(&self, url: String) {
		tasks::spawn(async move {
			let _ = open_link(&url).await;
		});
	}

	fn money(&self, minor: i64) -> String {
		format_minor_for_code(minor, &self.currency)
	}
}

enum Request {
	Home(HomePlanRequest),
	Car(CarPlanRequest),
}

enum Planned {
	Home(HomePlanView),
	Car(CarPlanView),
}

/// An amount typed in the budget's currency, or nothing when left blank.
fn optional_money(text: &str, decimals: u8, label: &str) -> Result<Option<i64>, String> {
	if text.trim().is_empty() {
		return Ok(None);
	}
	parse_minor_units(text, decimals)
		.map(Some)
		.ok_or_else(|| format!("{label} needs an amount, such as 250000."))
}

fn required_money(text: &str, decimals: u8, label: &str) -> Result<i64, String> {
	optional_money(text, decimals, label)?
		.ok_or_else(|| format!("Enter the {}.", label.to_lowercase()))
}

/// A percentage such as `4.5`, in basis points.
fn optional_rate(text: &str, label: &str) -> Result<Option<i32>, String> {
	if text.trim().is_empty() {
		return Ok(None);
	}
	parse_minor_units(text.trim_end_matches('%'), 2)
		.filter(|bps| *bps <= 5_000)
		.map(|bps| Some(bps as i32))
		.ok_or_else(|| format!("{label} needs a percentage, such as 4.5."))
}

fn whole(text: &str, range: std::ops::RangeInclusive<i32>, problem: &str) -> Result<i32, String> {
	text.trim()
		.parse::<i32>()
		.ok()
		.filter(|value| range.contains(value))
		.ok_or_else(|| problem.to_owned())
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
	let fixed = whole(
		&form.fixed_years,
		0..=years,
		"The fixed period must fit inside the term.",
	)?;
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
	let mut options = Vec::new();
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
			Some(whole(
				&row.months,
				6..=96,
				&format!("{name}: the term must be 6 to 96 months."),
			)?)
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
				optional_money(
					&row.final_payment,
					decimals,
					&format!("{name} final payment"),
				)?
			} else {
				None
			},
			monthly_rental_minor: if row.kind == CarFinanceType::Lease {
				Some(required_money(
					&row.rental,
					decimals,
					&format!("{name} monthly rental"),
				)?)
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
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let entity = session.budget_entity(&route.entity_id);
	let currency = entity
		.as_ref()
		.map(|entity| entity.base_currency_code.clone())
		.unwrap_or_else(|| "GBP".into());
	let uk = entity
		.as_ref()
		.is_none_or(|entity| entity.country_code == "GB");
	let key = (&route.entity_id, generation);
	let tab = if route.kind.as_deref() == Some("car") {
		Tab::Car
	} else {
		Tab::Home
	};
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		session: session.clone(),
		generation,
		results: ScenarioResults::new(),
		state: remember_keyed(&key, move || State {
			tab,
			home: HomeForm {
				tax_region: uk.then_some("GB-ENG-NI"),
				..HomeForm::default()
			},
			..State::default()
		}),
		currency,
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load_preferences());
	let state = screen.state.get();
	let back = calm::back(
		navigation,
		"More",
		More {
			entity_id: route.entity_id.clone(),
		},
	);
	let tabs = {
		let options = [(Tab::Home, "A home"), (Tab::Car, "A car")].map(|(value, label)| {
			let state = screen.state;
			calm_forms::choice(label, state.with_untracked(|s| s.tab) == value)
				.aria_label(format!("Plan for {label}"))
				.on_press(move || {
					state.update(|state| {
						state.tab = value;
						state.problem = None;
					})
				})
		});
		labelled(
			"What are you thinking of buying?",
			calm_forms::choice_group("What are you thinking of buying?", options),
		)
	};
	let form = match state.tab {
		Tab::Home => home_form(&screen, &state.home, uk),
		Tab::Car => car_form(&screen, &state.car),
	};
	let run = {
		let screen = screen.clone();
		entry_form::primary(
			SHOW_PLAN,
			"Working it out…",
			state.run == Run::Pending,
			move || screen.plan(),
		)
	};
	let problem = state.problem.clone().map(entry_form::error_text);
	let failed = (state.run == Run::Failed).then(|| {
		let screen = screen.clone();
		calm::error_retry(
			"Couldn’t work this out. Check the figures and try again.",
			move || screen.plan(),
		)
	});
	let results = match state.tab {
		Tab::Home => state
			.home_plan
			.as_ref()
			.map(|(form, plan)| home_results(&screen, plan, form == &state.home)),
		Tab::Car => state
			.car_plan
			.as_ref()
			.map(|(form, plan)| car_results(&screen, plan, form == &state.car)),
	};
	ScrollView().class("h-full w-full shrink-0").child(
		calm::column(SCENARIO_WIDTH)
			.class("gap-6 pb-12")
			.child(calm::page_head(Some(back), calm::title("What if I bought…")))
			.child(
				Text("See what a home or a car would do to your month and the years ahead, worked out from your own accounts and spending.")
					.class("text-base")
					.class(tone_class("text", INK_2)),
			)
			.child(tabs)
			.child(form)
			.children(problem)
			.child(run)
			.children(failed)
			.children(results)
			.child(preferences(&screen, &state)),
	)
}

fn labelled(label: &str, body: Element) -> Element {
	View()
		.class("w-full gap-1")
		.child(Text(label.to_owned()).class("w-full text-base font-semibold"))
		.child(body)
}

fn hint(text: &str) -> Element {
	Text(text.to_owned())
		.class("text-sm")
		.class(tone_class("text", INK_2))
}

/// A text field whose every change lands in the screen's state.
fn input(
	screen: &Screen,
	label: &str,
	value: &str,
	kind: ScenarioField,
	seed: i64,
	set: impl Fn(&mut State, String) + Send + Sync + 'static,
) -> Element {
	let state = screen.state;
	let field = TextInput().value(value.to_owned()).on_change(move |text| {
		let text = text.to_owned();
		state.update(|state| {
			set(state, text);
			state.problem = None;
		});
	});
	kind.render(label, field, &screen.currency, seed)
}

fn home_form(screen: &Screen, form: &HomeForm, uk: bool) -> Element {
	let state = screen.state;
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
			.on_press(move || state.update(|state| state.home.repayment = value))
	});
	let buyer = [
		(HomeBuyerType::FirstTime, "My first home"),
		(HomeBuyerType::Mover, "Moving home"),
		(HomeBuyerType::Additional, "Another property"),
	]
	.map(|(value, label)| {
		calm_forms::choice(label, form.buyer == value)
			.on_press(move || state.update(|state| state.home.buyer = value))
	});
	let mut view = View()
		.class("w-full gap-4")
		.child(input(
			screen,
			"Price",
			&form.price,
			ScenarioField::Money,
			11,
			|s, v| s.home.price = v,
		))
		.child(input(
			screen,
			"Deposit",
			&form.deposit,
			ScenarioField::Money,
			12,
			|s, v| s.home.deposit = v,
		))
		.child(
			View()
				.class("gap-4 min-[600px]:flex-row")
				.child(View().class("min-w-0 min-[600px]:flex-1").child(input(
					screen,
					"Mortgage term in years",
					&form.years,
					ScenarioField::Number,
					13,
					|s, v| s.home.years = v,
				)))
				.child(View().class("min-w-0 min-[600px]:flex-1").child(input(
					screen,
					"Fixed for years",
					&form.fixed_years,
					ScenarioField::Number,
					14,
					|s, v| s.home.fixed_years = v,
				))),
		)
		.child(
			View()
				.class("gap-1")
				.child(input(
					screen,
					"Interest rate %",
					&form.rate,
					ScenarioField::Percent,
					15,
					|s, v| s.home.rate = v,
				))
				.child(hint(
					"Leave it blank to use a typical rate for your deposit. A typical rate is not an offer.",
				)),
		)
		.child(labelled(
			"How it’s paid back",
			calm_forms::radio_group("How it’s paid back", "gap-2", repayment),
		))
		.child(labelled(
			"Who’s buying",
			calm_forms::choice_group("Who’s buying", buyer),
		));
	if uk {
		let regions = [
			(Some("GB-ENG-NI"), "England or Northern Ireland"),
			(Some("scotland"), "Scotland"),
			(Some("wales"), "Wales"),
		]
		.map(|(value, label)| {
			calm_forms::choice(label, form.tax_region == value)
				.on_press(move || state.update(|state| state.home.tax_region = value))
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
				.on_press(move || state.update(|state| state.home.market = value))
		});
		view = view
			.child(
				View()
					.class("gap-1")
					.child(labelled(
						"Where is it?",
						calm_forms::radio_group("Where is it?", "gap-2", regions),
					))
					.children(
						form.tax_region
							.filter(|region| !region.starts_with("GB-"))
							.map(|_| hint("Stamp duty is worked out for England and Northern Ireland only. Scotland’s and Wales’s taxes are left out.")),
					),
			)
			.child(
				View()
					.class("gap-1")
					.child(labelled(
						"House prices to compare with",
						calm_forms::radio_group(
							"House prices to compare with",
							"flex-row flex-wrap gap-x-4 gap-y-2",
							markets,
						),
					))
					.child(hint("From the UK House Price Index, published by HM Land Registry.")),
			);
	}
	view.child(calm::section_heading(
		"Optional: if your accounts don’t show it",
	))
	.child(input(
		screen,
		"Rent you’d stop paying each month",
		&form.rent,
		ScenarioField::Money,
		16,
		|s, v| s.home.rent = v,
	))
	.child(input(
		screen,
		"Take-home pay each month",
		&form.take_home,
		ScenarioField::Money,
		17,
		|s, v| s.home.take_home = v,
	))
	.child(input(
		screen,
		"Yearly income before tax",
		&form.gross,
		ScenarioField::Money,
		18,
		|s, v| s.home.gross = v,
	))
}

fn car_form(screen: &Screen, form: &CarForm) -> Element {
	let state = screen.state;
	let condition = [(false, "New"), (true, "Used")].map(|(value, label)| {
		calm_forms::choice(label, form.used == value)
			.aria_label(format!("Car: {label}"))
			.on_press(move || state.update(|state| state.car.used = value))
	});
	let rows = form
		.rows
		.iter()
		.enumerate()
		.map(|(index, row)| car_row(screen, index, row, form.rows.len()));
	let add = (form.rows.len() < MAX_CAR_OPTIONS).then(|| {
		calm::action("Add another way to pay").on_press(move || {
			state.update(|state| {
				let number = state.car.rows.len() + 1;
				state
					.car
					.rows
					.push(CarRow::new(number, CarFinanceType::Pcp));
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
					state.update(|state| {
						state.car.reasons.retain(|kept| *kept != topic);
						if on {
							state.car.reasons.push(topic);
						}
					})
				}))
				.child(Text(topic.label()).aria_hidden(true))
		}));
	View()
		.class("w-full gap-4")
		.child(labelled(
			"The car",
			calm_forms::choice_group("The car", condition),
		))
		.children(rows)
		.children(add)
		.child(input(
			screen,
			"Years to compare over",
			&form.years,
			ScenarioField::Number,
			31,
			|s, v| s.car.years = v,
		))
		.child(input(
			screen,
			"Insurance each month",
			&form.insurance,
			ScenarioField::Money,
			32,
			|s, v| s.car.insurance = v,
		))
		.child(input(
			screen,
			"Fuel or charging each month",
			&form.fuel,
			ScenarioField::Money,
			33,
			|s, v| s.car.fuel = v,
		))
		.child(
			View()
				.class("gap-1")
				.child(input(
					screen,
					"Getting around without a car, each month",
					&form.alternative,
					ScenarioField::Money,
					34,
					|s, v| s.car.alternative = v,
				))
				.child(hint(
					"Fares, taxis or hire you’d pay instead. It shows what the car costs on top.",
				)),
		)
		.child(labelled("Why you want it", reasons))
		.child(hint(
			"How much each reason matters comes from what you’ve told OpenBudget below.",
		))
}

fn car_row(screen: &Screen, index: usize, row: &CarRow, count: usize) -> Element {
	let state = screen.state;
	let kinds = CarFinanceType::ALL.map(|kind| {
		calm_forms::choice(kind.label(), row.kind == kind)
			.aria_label(format!("{}: {}", row.label, kind.label()))
			.on_press(move || state.update(|state| state.car.rows[index].kind = kind))
	});
	let seed = 40 + index as i64 * 8;
	let financed = row.kind != CarFinanceType::Cash;
	let remove = (count > 1).then(|| {
		calm::action("Remove")
			.aria_label(format!("Remove {}", row.label))
			.on_press(move || {
				state.update(|state| {
					if state.car.rows.len() > 1 {
						state.car.rows.remove(index);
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
		.child(input(
			screen,
			"Name",
			&row.label,
			ScenarioField::Text,
			seed,
			move |s, v| s.car.rows[index].label = v,
		))
		.child(labelled(
			"Paid for by",
			calm_forms::radio_group("Paid for by", "flex-row flex-wrap gap-x-4 gap-y-2", kinds),
		))
		.child(input(
			screen,
			"Car price",
			&row.price,
			ScenarioField::Money,
			seed + 1,
			move |s, v| s.car.rows[index].price = v,
		))
		.children(financed.then(|| {
			input(
				screen,
				"Deposit",
				&row.deposit,
				ScenarioField::Money,
				seed + 2,
				move |s, v| s.car.rows[index].deposit = v,
			)
		}))
		.children((financed && row.kind != CarFinanceType::Lease).then(|| {
			input(
				screen,
				"APR %",
				&row.apr,
				ScenarioField::Percent,
				seed + 3,
				move |s, v| s.car.rows[index].apr = v,
			)
		}))
		.children(financed.then(|| {
			input(
				screen,
				"Months",
				&row.months,
				ScenarioField::Number,
				seed + 4,
				move |s, v| s.car.rows[index].months = v,
			)
		}))
		.children((row.kind == CarFinanceType::Pcp).then(|| {
			View()
				.class("gap-1")
				.child(input(
					screen,
					"Final payment to keep it",
					&row.final_payment,
					ScenarioField::Money,
					seed + 5,
					move |s, v| s.car.rows[index].final_payment = v,
				))
				.child(hint("Blank uses a typical guaranteed future value."))
		}))
		.children((row.kind == CarFinanceType::Lease).then(|| {
			input(
				screen,
				"Monthly rental",
				&row.rental,
				ScenarioField::Money,
				seed + 6,
				move |s, v| s.car.rows[index].rental = v,
			)
		}))
}

fn percent(bps: i64) -> String {
	let text = format!("{:.1}", bps as f64 / 100.0);
	format!("{}%", text.trim_end_matches(".0"))
}

fn years_and_months(months: i32) -> String {
	let (years, rest) = (months / 12, months % 12);
	match (years, rest) {
		(0, rest) => format!("{rest} months"),
		(years, 0) => format!("{years} years"),
		(years, rest) => format!("{years} years {rest} months"),
	}
}

fn check_sentence(screen: &Screen, check: &PlanCheckView) -> (String, String) {
	let money = |minor: Option<i64>| minor.map(|minor| screen.money(minor)).unwrap_or_default();
	let gap = check.gap_minor.map(|gap| screen.money(gap));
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
		("cash-for-upfront", _) => format!(
			"You have {}; it needs {}.",
			money(check.actual),
			money(Some(check.target))
		),
		("buffer-after-purchase", _) => format!(
			"{} would be left; three months of essentials is {}.",
			money(check.actual),
			money(Some(check.target))
		),
		("deposit-band", "met") => format!(
			"The loan is {} of the price.",
			percent(check.actual.unwrap_or(0))
		),
		("deposit-band", _) => format!(
			"The loan is {} of the price; most lenders stop at {}.{}",
			percent(check.actual.unwrap_or(0)),
			percent(check.target),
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
			percent(check.actual.unwrap_or(0)),
			percent(check.target)
		),
		(_, _) => match gap {
			Some(gap) => format!("{gap} short each month."),
			None => format!("{} spare each month.", money(check.actual)),
		},
	};
	(title.to_owned(), detail)
}

fn checks(screen: &Screen, checks: &[PlanCheckView]) -> Element {
	View()
		.class("gap-1")
		.child(calm::section_heading(
			"What lenders and your budget would look at",
		))
		.child(
			View()
				.role(Role::List)
				.aria_label("Checks")
				.children(checks.iter().map(|check| {
					let (title, detail) = check_sentence(screen, check);
					let (mark, tone) = match check.status.as_str() {
						"met" => ("Met", FUNDED_PEN),
						"notMet" => ("Not yet", OVERSPENT_PEN),
						_ => ("Unknown", INK_2),
					};
					calm::spoken(
						View()
							.role(Role::ListItem)
							.class("relative gap-0.5 py-2")
							.child(calm::row_rule(Rule::Light))
							.child(
								View()
									.class("flex-row justify-between gap-3")
									.child(Text(title.clone()).class("min-w-0 text-base"))
									.child(
										Text(mark)
											.class("shrink-0 text-base font-semibold")
											.class(tone_class("text", tone)),
									),
							)
							.child(hint(&detail)),
						format!("{title}: {mark}. {detail}"),
					)
				})),
		)
}

/// Every third month, labelled at each whole year.
fn sampled(what_if: &PurchaseWhatIfView) -> (Vec<String>, Vec<i64>, Vec<i64>) {
	let months: Vec<_> = what_if
		.months
		.iter()
		.filter(|month| month.month % 3 == 0)
		.collect();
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
		months
			.iter()
			.map(|month| month.baseline_net_worth_minor)
			.collect(),
		months
			.iter()
			.map(|month| month.scenario_net_worth_minor)
			.collect(),
	)
}

fn month_effect(screen: &Screen, what_if: &PurchaseWhatIfView, label: &str) -> Element {
	let (labels, without, with) = sampled(what_if);
	let end = |points: &[i64]| points.last().copied().unwrap_or(0);
	let years = what_if
		.months
		.last()
		.map(|month| month.month / 12)
		.unwrap_or(0);
	let words = format!(
		"What you own minus what you owe, over {years} years: {} without {label}, {} with it.",
		screen.money(end(&without)),
		screen.money(end(&with)),
	);
	let mut chart = LineChart::new("what-if-net-worth", words, screen.currency.clone(), labels)
		.series(Series::new("Without it", without, GRAPE))
		.series(Series::new(format!("With {label}"), with, PINK))
		.now(0);
	if let Some(month) = what_if.first_month_cash_below_zero {
		chart = chart.marker(Marker::new(f64::from(month) / 3.0, "Cash runs out", CORAL));
	}
	let chart = chart.render();
	let mut sentences = vec![format!(
		"Each month you have {} spare now, and would have {} after.",
		screen.money(what_if.surplus_now_minor),
		screen.money(what_if.surplus_after_minor)
	)];
	if what_if.shortfall_minor > 0 {
		sentences.push(if what_if.cuts_cover_shortfall {
			format!(
				"That leaves {} a month to find. Cutting the spending below would cover it.",
				screen.money(what_if.shortfall_minor)
			)
		} else if what_if.income_needed_minor > 0 {
			format!(
				"That leaves {} a month to find. Even after the cuts below, it needs about {} more take-home pay a month.",
				screen.money(what_if.shortfall_minor),
				screen.money(what_if.income_needed_minor)
			)
		} else {
			format!("That leaves {} a month to find.", screen.money(what_if.shortfall_minor))
		});
	}
	if let Some(month) = what_if.first_month_cash_below_zero {
		sentences.push(format!(
			"At this pace your cash would run out in month {month}."
		));
	}
	let cuts = (!what_if.cuts.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(calm::section_heading("What could give"))
			.child(hint(
				"Flexible spending, largest first. Your choice what, if anything, changes.",
			))
			.children(what_if.cuts.iter().map(|cut| {
				calm::data_row(
					&cut.name,
					Some(hint(&format!(
						"now {} a month",
						screen.money(cut.monthly_minor)
					))),
					&format!("−{}", screen.money(cut.cut_minor)),
				)
			}))
	});
	View()
		.class("gap-3")
		.child(calm::section_heading("Your month and the years ahead"))
		.children(
			sentences
				.into_iter()
				.map(|line| Text(line).class("text-base")),
		)
		.child(chart)
		.children(cuts)
		.children(what_if.baseline_notes.iter().map(|note| hint(note)))
}

fn links(screen: &Screen, heading: &str, rows: &[PlanSourceView]) -> Option<Element> {
	(!rows.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(calm::section_heading(heading))
			.children(rows.iter().map(|row| {
				let (screen, url) = (screen.clone(), row.url.clone());
				calm::forward_action(row.title.clone())
					.role(Role::Link)
					.class("self-start")
					.on_press(move || screen.open(url.clone()))
			}))
	})
}

fn footer(
	screen: &Screen,
	assumptions: &[String],
	sources: &[PlanSourceView],
	signposts: &[PlanSourceView],
) -> Element {
	View()
		.class("gap-4")
		.children(links(screen, "Free, impartial help", signposts))
		.child(
			View()
				.class("gap-1")
				.child(calm::section_heading("How this was worked out"))
				.children(assumptions.iter().map(|line| hint(line))),
		)
		.children(links(screen, "Sources", sources))
		.child(hint(GUIDANCE))
}

fn home_results(screen: &Screen, plan: &HomePlanView, current: bool) -> Element {
	let money = |minor: i64| screen.money(minor);
	let rate = format!(
		"{}{}",
		percent(i64::from(plan.initial_rate_bps)),
		if plan.rate_is_typical {
			", a typical rate for this deposit"
		} else {
			""
		}
	);
	let owning = match plan.months_to_own {
		Some(months) => format!("You’d own it outright after {}.", years_and_months(months)),
		None => format!(
			"The loan isn’t paid down: {} would still be owed at the end of the term, to repay by selling or another way.",
			money(plan.balance_at_end_minor)
		),
	};
	let mut figures = vec![
		("Loan", money(plan.loan_minor)),
		("Loan to value", percent(i64::from(plan.ltv_bps))),
		("Interest rate", rate),
	];
	if let Some(after) = plan.reversion_payment_minor {
		figures.push((
			"After the fixed period",
			format!("{} a month", money(after)),
		));
	}
	figures.push((
		"Interest only would be",
		format!("{} a month", money(plan.interest_only_payment_minor)),
	));
	figures.push((
		"If rates rose 3 points",
		format!("{} a month", money(plan.stressed_payment_minor)),
	));
	figures.push(("Interest over the term", money(plan.total_interest_minor)));
	if let Some(tax) = plan.property_tax_minor {
		figures.push(("Stamp duty", money(tax)));
	}
	figures.push(("Fees and moving costs", money(plan.buying_costs_minor)));
	figures.push(("Cash needed on the day", money(plan.upfront_cash_minor)));
	figures.push(("Owning it each month", money(plan.monthly_owning_minor)));
	let ready = plan
		.months_until_cash_ready
		.filter(|months| *months > 0)
		.map(|months| {
			Text(format!(
				"At what you save now, you’d have the cash for this in about {}.",
				years_and_months(months)
			))
			.class("text-base")
		});
	let trend = plan.market_trend.as_ref().map(|trend| {
		let change = i64::from(trend.annual_change_bps);
		let direction = if change >= 0 { "rose" } else { "fell" };
		let (screen, url) = (screen.clone(), trend.source_url.clone());
		View()
			.class("gap-1")
			.child(calm::section_heading("House prices"))
			.child(
				Text(format!(
					"Prices in {} {} {} in the year to {}. The average home was {}{}.",
					trend.region_name,
					direction,
					percent(change.abs()),
					trend.month,
					money(trend.average_price_minor),
					trend
						.first_time_buyer_average_minor
						.map(|price| format!(", or {} for first-time buyers", money(price)))
						.unwrap_or_default()
				))
				.class("text-base"),
			)
			.child(
				calm::forward_action("UK House Price Index")
					.role(Role::Link)
					.class("self-start")
					.on_press(move || screen.open(url.clone())),
			)
	});
	let growth = equity_chart(screen, plan);
	let rent = rent_chart(screen, plan);
	View()
		.class("gap-6")
		.test_id("home-results")
		.child(screen.results.heading("Home results", current, SHOW_PLAN))
		.child(calm::headline(
			"Monthly payment",
			&money(plan.initial_payment_minor),
		))
		.child(Text(owning).class("text-base"))
		.child(
			View().class("gap-0").children(
				figures
					.into_iter()
					.map(|(label, value)| calm::data_row(label, None, &value)),
			),
		)
		.child(checks(screen, &plan.checks))
		.children(ready)
		.child(month_effect(screen, &plan.what_if, "the home"))
		.children(growth)
		.children(trend)
		.children(rent)
		.child(footer(
			screen,
			&plan.assumptions,
			&plan.sources,
			&plan.signposts,
		))
}

fn equity_chart(screen: &Screen, plan: &HomePlanView) -> Option<Element> {
	let case = |id: &str| plan.growth_cases.iter().find(|case| case.id == id);
	let expected = case("expected").or_else(|| plan.growth_cases.first())?;
	let low = case("low").unwrap_or(expected);
	let high = case("high").unwrap_or(expected);
	let labels: Vec<String> = expected
		.years
		.iter()
		.map(|point| {
			if point.year % 5 == 0 {
				format!("{}y", point.year)
			} else {
				String::new()
			}
		})
		.collect();
	let last = expected.years.last()?;
	let mut words = format!(
		"Prices growing {} a year: after {} years the home is worth {}, {} is owed, and your share is {}.",
		percent(i64::from(expected.annual_growth_bps)),
		last.year,
		screen.money(last.value_minor),
		screen.money(last.balance_minor),
		screen.money(last.equity_minor),
	);
	if let Some(year) = low.first_negative_equity_year {
		words.push_str(&format!(
			" If prices grew {} a year, you’d owe more than it’s worth in year {year}.",
			percent(i64::from(low.annual_growth_bps))
		));
	}
	let mut chart = LineChart::new("what-if-equity", words, screen.currency.clone(), labels)
		.band(Band {
			label: format!(
				"Your share if prices grew {} to {}",
				percent(i64::from(low.annual_growth_bps)),
				percent(i64::from(high.annual_growth_bps))
			),
			low: low.years.iter().map(|point| point.equity_minor).collect(),
			high: high.years.iter().map(|point| point.equity_minor).collect(),
			hue: SKY,
		})
		.series(
			Series::new(
				"Your share",
				expected
					.years
					.iter()
					.map(|point| point.equity_minor)
					.collect(),
				MINT,
			)
			.stroke(Stroke::Area),
		)
		.series(
			Series::new(
				"Owed",
				expected
					.years
					.iter()
					.map(|point| point.balance_minor)
					.collect(),
				CORAL,
			)
			.stroke(Stroke::Dashed),
		);
	if let Some(year) = low.first_negative_equity_year {
		chart = chart.marker(Marker::new(
			f64::from(year),
			"Owe more than it’s worth",
			CORAL,
		));
	}
	let chart = chart.render();
	Some(
		View()
			.class("gap-2")
			.child(calm::section_heading("Is it growing?"))
			.child(chart),
	)
}

fn rent_chart(screen: &Screen, plan: &HomePlanView) -> Option<Element> {
	let last = plan.rent_vs_buy.last()?;
	let labels: Vec<String> = plan
		.rent_vs_buy
		.iter()
		.map(|point| {
			if point.year % 5 == 0 {
				format!("{}y", point.year)
			} else {
				String::new()
			}
		})
		.collect();
	let break_even = plan
		.growth_cases
		.iter()
		.find(|case| case.id == "expected")
		.and_then(|case| case.rent_buy_break_even_year);
	let words = format!(
		"After {} years, buying leaves you with {} and renting while investing the difference leaves {}.{}",
		last.year,
		screen.money(last.buy_wealth_minor),
		screen.money(last.rent_wealth_minor),
		match break_even {
			Some(year) => format!(" Buying comes out ahead from year {year}."),
			None => " Buying doesn’t come out ahead in this time.".to_owned(),
		}
	);
	Some(
		View()
			.class("gap-2")
			.child(calm::section_heading("Renting or buying"))
			.child({
				let mut chart =
					LineChart::new("what-if-rent-buy", words, screen.currency.clone(), labels)
						.series(Series::new(
							"Buying",
							plan.rent_vs_buy
								.iter()
								.map(|point| point.buy_wealth_minor)
								.collect(),
							MINT,
						))
						.series(Series::new(
							"Renting",
							plan.rent_vs_buy
								.iter()
								.map(|point| point.rent_wealth_minor)
								.collect(),
							SUN,
						));
				if let Some(year) = break_even {
					// The first point is year one.
					chart = chart.marker(Marker::new(f64::from(year - 1), "Buying ahead", MINT));
				}
				chart.render()
			}),
	)
}

fn car_results(screen: &Screen, plan: &CarPlanView, current: bool) -> Element {
	let money = |minor: i64| screen.money(minor);
	let years = plan.horizon_months / 12;
	let cheapest = plan
		.options
		.iter()
		.min_by_key(|option| option.net_monthly_cost_minor);
	let names: Vec<String> = plan
		.options
		.iter()
		.map(|option| option.label.clone())
		.collect();
	let costs = Bars::new(
		"Each month, after what it’s worth at the end",
		plan.options
			.iter()
			.map(|option| option.net_monthly_cost_minor)
			.collect(),
		SKY,
		FillStyle::Hachure,
	);
	let words = format!(
		"What each way costs a month over {years} years, after what the car is worth at the end: {}.",
		plan.options
			.iter()
			.map(|option| format!("{} {}", option.label, money(option.net_monthly_cost_minor)))
			.collect::<Vec<_>>()
			.join(", ")
	);
	let options = plan.options.iter().map(|option| {
		let mut rows = vec![
			("Each month", money(option.monthly_payment_minor)),
			("Upfront", money(option.upfront_minor)),
		];
		if option.final_payment_minor > 0 {
			rows.push(("Final payment", money(option.final_payment_minor)));
		}
		rows.push(("Interest", money(option.interest_minor)));
		rows.push(("Running costs", money(option.running_minor)));
		rows.push((
			if option.owns {
				"Worth at the end, yours"
			} else {
				"Handed back at the end"
			},
			money(option.value_at_end_minor),
		));
		rows.push(("Cost over the whole time", money(option.net_cost_minor)));
		if let Some(extra) = option.extra_over_alternative_minor {
			rows.push(("More than going without, a month", money(extra)));
		}
		View()
			.class("gap-0")
			.child(calm::section_heading(&format!(
				"{} · {}",
				option.label,
				option.kind.label()
			)))
			.children(
				rows.into_iter()
					.map(|(label, value)| calm::data_row(label, None, &value)),
			)
	});
	let reasons = (!plan.reasons.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(calm::section_heading("Why it might be worth it to you"))
			.children(plan.reasons.iter().map(|reason| {
				calm::data_row(
					&reason.label,
					reason
						.from_preference
						.then(|| hint("from what you’ve told OpenBudget")),
					&format!("{} of 5", reason.importance),
				)
			}))
			.child(hint("A car that gets you to work, carries a family or gives you energy for the rest of life can be worth more than its cost. Only you can weigh that; the figures show the price of it."))
	});
	View()
		.class("gap-6")
		.test_id("car-results")
		.child(screen.results.heading("Car results", current, SHOW_PLAN))
		.children(cheapest.map(|option| {
			calm::headline(
				&format!("Lowest monthly cost: {}", option.label),
				&money(option.net_monthly_cost_minor),
			)
		}))
		.child(
			BarChart::new("what-if-car-costs", words, screen.currency.clone(), names)
				.bars(costs)
				.render(),
		)
		.children(options)
		.children(reasons)
		.child(month_effect(screen, &plan.what_if, &plan.what_if_label))
		.child(footer(
			screen,
			&plan.assumptions,
			&plan.sources,
			&plan.signposts,
		))
}

fn preferences(screen: &Screen, state: &State) -> Element {
	let signal = screen.state;
	let list = state.preferences.iter().map(|row| {
		let forget = row.id.clone().map(|id| {
			let screen = screen.clone();
			calm::action("Forget")
				.aria_label(format!("Forget {}", row.statement))
				.on_press(move || screen.forget(id.clone()))
		});
		View()
			.role(Role::ListItem)
			.class("relative flex-row items-center gap-3 py-2")
			.child(calm::row_rule(Rule::Light))
			.child(
				View()
					.class("min-w-0 flex-1 gap-0.5")
					.child(Text(row.statement.clone()).class("text-base"))
					.child(hint(&format!(
						"{} · {} of 5",
						row.topic.label(),
						row.importance
					))),
			)
			.children(forget)
	});
	let topics = LifePreferenceTopic::ALL.map(|topic| {
		calm_forms::choice(topic.label(), state.draft.topic == topic)
			.aria_label(format!("About: {}", topic.label()))
			.on_press(move || signal.update(|state| state.draft.topic = topic))
	});
	let importance = (1..=5).map(|value| {
		calm_forms::choice(&value.to_string(), state.draft.importance == value)
			.aria_label(format!("Matters: {value} of 5"))
			.on_press(move || signal.update(|state| state.draft.importance = value))
	});
	let statement = TextInput()
		.keyboard(Keyboard::Text)
		.value(state.draft.statement.clone())
		.on_change(move |text| {
			let text = text.to_owned();
			signal.update(|state| {
				state.draft.statement = text;
				state.preference_problem = None;
			});
		});
	let save = {
		let screen = screen.clone();
		calm::action(if state.saving {
			"Keeping…"
		} else {
			"Keep this"
		})
		.enabled(!state.saving)
		.on_press(move || screen.save_preference())
	};
	let loading = if state.preferences_failed {
		let screen = screen.clone();
		Some(calm::error_retry(
			"Couldn’t read what you’ve told OpenBudget.",
			move || screen.load_preferences(),
		))
	} else if !state.preferences_loaded {
		Some(calm::status("Reading what matters to you…"))
	} else if state.preferences.is_empty() {
		Some(hint(
			"Nothing yet. Tell OpenBudget what matters, and plans and the Money Guide weigh it.",
		))
	} else {
		None
	};
	View()
		.class("gap-3 pt-4")
		.test_id("what-matters")
		.child(calm::section_heading("What matters to you"))
		.child(hint("OpenBudget weighs these when it shows what a purchase is worth to you. The Money Guide can suggest one, and nothing is kept until you say so."))
		.children(loading)
		.children((!state.preferences.is_empty()).then(|| {
			View().role(Role::List).aria_label("What matters to you").children(list)
		}))
		.child(entry_form::field(
			"Something that matters",
			statement,
			state.preference_problem.clone(),
			71,
		))
		.child(labelled(
			"About",
			calm_forms::radio_group("About", "flex-row flex-wrap gap-x-4 gap-y-2", topics),
		))
		.child(labelled(
			"How much it matters",
			calm_forms::radio_group("How much it matters", "flex-row flex-wrap gap-x-4 gap-y-2", importance),
		))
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
		assert_eq!(
			home_request(&form, 2).unwrap_err(),
			"The deposit must be less than the price."
		);
		form.deposit = "5000".into();
		form.fixed_years = "30".into();
		assert_eq!(
			home_request(&form, 2).unwrap_err(),
			"The fixed period must fit inside the term."
		);
		form.fixed_years = "5".into();
		form.rate = "lots".into();
		assert_eq!(
			home_request(&form, 2).unwrap_err(),
			"Rate needs a percentage, such as 4.5."
		);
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
		assert_eq!(
			car_request(&form, 2).unwrap_err(),
			"Enter the option 2 monthly rental."
		);
	}

	#[test]
	fn figures_read_as_people_say_them() {
		assert_eq!(percent(450), "4.5%");
		assert_eq!(percent(9_500), "95%");
		assert_eq!(years_and_months(300), "25 years");
		assert_eq!(years_and_months(262), "21 years 10 months");
		assert_eq!(years_and_months(7), "7 months");
	}
}
