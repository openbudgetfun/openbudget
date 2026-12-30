//! Monthly plan for one entity.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use leptoskit::native::Invalid;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::WiredBox;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_api::BudgetMonth;
use openbudget_api::Error;
use openbudget_api::ServerException;

use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::envelope_demo::every_unit_has_a_job;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::move_money;
use crate::components::plan_coach;
use crate::components::plan_inspector;
use crate::components::plan_money::Money;
use crate::components::plan_money::{self};
use crate::components::plan_structure::Structure;
use crate::components::plan_table::Filter;
use crate::components::plan_table::Selection;
use crate::components::plan_table::{self};
use crate::components::sketch;
use crate::components::sketch::HandButton;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::BG_PAPER;
use crate::theme::BODY;
use crate::theme::BORDER_CONTROL;
use crate::theme::DISPLAY;
use crate::theme::FIGURES;
use crate::theme::HOVER_BG_MIST_2;
use crate::theme::INK_3;
use crate::theme::MoneyState;
use crate::theme::OPENBUDGET;
use crate::theme::SUN;
use crate::theme::TEXT_INK;
use crate::theme::TEXT_OVERSPENT_PEN;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Plan {
	pub entity_id: String,
	pub m: Option<String>,
	pub cat: Option<String>,
	pub sheet: Option<String>,
	pub f: Option<String>,
}

impl Plan {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			m: None,
			cat: None,
			sheet: None,
			f: None,
		}
	}

	fn for_month(&self, key: i32) -> Self {
		Self {
			m: month_date(key).map(|date| date.format("%Y-%m").to_string()),
			..self.clone()
		}
	}
}

#[derive(Clone, Copy)]
struct PlanState {
	current: RwSignal<Option<i32>>,
	month: RwSignal<String>,
	output: RwSignal<String>,
	busy: RwSignal<bool>,
	snapshot: RwSignal<Option<BudgetMonth>>,
}

impl PlanState {
	fn load(self, session: session::Session, navigation: Navigation, route: Plan, key: i32) {
		self.busy.set(true);
		self.snapshot.set(None);
		self.month.set(key.to_string());
		self.output.set(String::new());

		let generation = session.generation();
		tasks::spawn(async move {
			#[cfg(all(target_arch = "wasm32", feature = "web"))]
			let began = js_sys::Date::now();
			let entity_id = route.entity_id.clone();
			let result = session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move { client.budget_month(&token, &entity_id, key).await }
				})
				.await;
			#[cfg(all(target_arch = "wasm32", feature = "web"))]
			settle(began).await;

			if !matches!(navigation.current(), crate::routes::Route::Plan(active) if active.entity_id == route.entity_id && active.m == route.m)
				|| self
					.month
					.try_get_untracked()
					.as_deref()
					.and_then(|value| value.parse::<i32>().ok())
					!= Some(key)
			{
				return;
			}
			if !session.is_signed_in() {
				crate::navigation::session_ended(&navigation, &session, route);
				return;
			}
			if session.generation() != generation {
				return;
			}

			match result {
				Ok(plan) if plan.entity_id == route.entity_id && plan.month == key => {
					self.snapshot.set(Some(plan));
				}
				_ => self.output.set("Could not load this month.".into()),
			}
			self.busy.set(false);
		});
	}

	/// Reads the month again and puts it in place of the one on screen,
	/// which stays until it arrives. The month in progress is asked for the
	/// way the screen opens, so opening it again finds it kept.
	fn refresh(self, session: session::Session, entity_id: String, key: i32) {
		let generation = session.generation();
		let opening = self.current.get_untracked() == Some(key);
		tasks::spawn(async move {
			let entity = entity_id.clone();
			let result = session
				.request(move |client, token| {
					let entity = entity.clone();
					async move {
						if opening {
							let opened = client.open_plan(&token, &entity, None).await?;
							// The month may have turned since it was drawn.
							if opened.current_month == key {
								return Ok(opened.plan);
							}
						}
						client.budget_month(&token, &entity, key).await
					}
				})
				.await;
			if session.generation() != generation {
				return;
			}
			if let Ok(plan) = result
				&& plan.entity_id == entity_id
				&& plan.month == key
			{
				self.snapshot.try_update(|snapshot| {
					if snapshot
						.as_ref()
						.is_some_and(|month| month.month == key && month.entity_id == entity_id)
					{
						*snapshot = Some(plan);
					}
				});
			}
		});
	}

	/// Opens the screen with one request: the budget, its month in progress
	/// and the plan to draw.
	fn load_current(self, session: session::Session, navigation: Navigation, route: Plan) {
		if self.busy.get_untracked() {
			return;
		}

		self.busy.set(true);
		self.output.set(String::new());

		let generation = session.generation();
		tasks::spawn(async move {
			#[cfg(all(target_arch = "wasm32", feature = "web"))]
			let began = js_sys::Date::now();
			let entity_id = route.entity_id.clone();
			let asked = route.m.as_deref().and_then(parse_month);
			let result = session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move { client.open_plan(&token, &entity_id, asked).await }
				})
				.await;
			#[cfg(all(target_arch = "wasm32", feature = "web"))]
			settle(began).await;

			if navigation.current() != crate::routes::Route::Plan(route.clone())
				|| self.busy.try_get_untracked().is_none()
			{
				return;
			}
			if !session.is_signed_in() {
				crate::navigation::session_ended(&navigation, &session, route);
				return;
			}
			if session.generation() != generation {
				return;
			}

			let opened = match result {
				Ok(opened)
					if opened.plan.entity_id == route.entity_id
						&& opened.plan.month == asked.unwrap_or(opened.current_month)
						&& month_date(opened.current_month).is_some() =>
				{
					opened
				}
				Err(SessionError::Request(Error::Server {
					exception: Some(ServerException::NotFound | ServerException::Forbidden),
					..
				})) => {
					self.busy.set(false);
					self.output.set("This budget is unavailable.".into());
					return;
				}
				_ => {
					self.busy.set(false);
					self.output.set("Could not load this month.".into());
					return;
				}
			};
			let key = opened.plan.month;
			session.remember_entities([opened.entity]);
			self.month.set(key.to_string());
			self.snapshot.set(Some(opened.plan));
			self.current.set(Some(opened.current_month));
			let canonical = route.for_month(key);
			if route != canonical {
				navigation.replace(canonical);
			}
			self.busy.set(false);
		});
	}
}

/// Holds a reply that took a moment until the pencil has been up long enough
/// to read as one, so it never flashes.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
async fn settle(began: f64) {
	let elapsed = js_sys::Date::now() - began;
	if (150.0..450.0).contains(&elapsed) {
		wait_ms((450.0 - elapsed).ceil() as i32).await;
	}
}

pub(crate) fn month_date(key: i32) -> Option<NaiveDate> {
	let year = key / 100;
	if !(1000..=9999).contains(&year) {
		return None;
	}

	NaiveDate::from_ymd_opt(year, (key % 100) as u32, 1)
}

fn parse_month(input: &str) -> Option<i32> {
	let (year, month) = input.trim().split_at_checked(4)?;
	let month = month.strip_prefix('-').unwrap_or(month);

	if month.len() != 2
		|| !year
			.bytes()
			.chain(month.bytes())
			.all(|byte| byte.is_ascii_digit())
	{
		return None;
	}

	let year: i32 = year.parse().ok()?;
	let month: i32 = month.parse().ok()?;
	let key = year * 100 + month;
	month_date(key).map(|_| key)
}

pub(crate) fn adjacent(key: i32, direction: i32) -> Option<i32> {
	let index = (key / 100) * 12 + (key % 100) - 1 + direction;
	let next = (index / 12) * 100 + (index % 12) + 1;
	month_date(next).map(|_| next)
}

fn button(
	label: &str,
	seed: i64,
	disabled: bool,
	class: &str,
	on_press: impl Fn() + Send + Sync + 'static,
) -> Element {
	HandButton::builder()
		.theme(OPENBUDGET)
		.label(label)
		.seed(seed)
		.variant(ButtonVariant::Secondary)
		.disabled(disabled)
		.class(format!("{BODY} {class}"))
		.on_press(on_press)
		.build()
}

fn ready_to_assign(plan: &BudgetMonth) -> Element {
	let amount = budget_amount(plan.summary.ready_to_assign_minor, &plan.currency_code);
	let digits = amount.chars().count();
	let minor = plan.summary.ready_to_assign_minor;
	let finished = (minor == 0).then(|| every_unit_has_a_job(&plan.currency_code));
	let phrase = match (minor.signum(), &finished) {
		(0, Some(line)) => format!("{amount}. {line}"),
		(-1, _) => {
			format!(
				"{}: you have assigned {} more than you have",
				calm::spoken_amount(&amount),
				budget_amount(minor.saturating_neg(), &plan.currency_code)
			)
		}
		_ => format!("{amount} ready to assign"),
	};
	calm::spoken(
		View()
			.role(Role::Group)
			.class("flex-wrap items-start gap-2 min-[600px]:flex-row min-[600px]:items-center")
			.test_id(if digits <= 12 {
				"plan-ready-regular"
			} else {
				"plan-ready-long"
			})
			.child(calm::money_marker_unticked(
				MoneyState::of(minor),
				&amount,
				match digits {
					0..=12 => "text-[2rem]",
					13..=16 => "text-2xl",
					17..=22 => "text-lg",
					_ => "text-sm",
				},
				"size-5",
				23,
			))
			.children(finished.map(|line| {
				View()
					.class("max-w-full flex-row items-center gap-1")
					.test_id("every-unit-has-a-job")
					.child(
						crate::components::ledger_icons::Icon::Check
							.draw("size-5 shrink-0", crate::theme::BALLPOINT),
					)
					.child(Text(line).class(BODY).class("min-w-0 shrink text-sm font-bold"))
			})),
		phrase,
	)
}

fn banner_action(label: impl Into<String>, on_press: impl Fn() + Send + Sync + 'static) -> Element {
	let label = label.into();
	let ink = leptoskit_skribble::skribble_core::components::button(
		ButtonVariant::Primary,
		54,
		OPENBUDGET,
	)
	.outlined(crate::theme::PRIMARY_OUTLINE);
	crate::components::sketch::drawn_control(
		Pressable(label.clone())
			.class("relative min-h-[44px] max-w-full max-[599px]:w-full justify-center items-center px-3 py-1")
			.class(tone_class("text", ink.content_tone())),
		&ink,
		FocusIndicator::WhileFocusVisible,
		("banner", &label),
	)
	.child(
		Text(label)
			.class(BODY)
			.class("text-sm text-center font-bold max-[600px]:text-[0.8125rem]"),
	)
	.on_press(on_press)
}

/// The line under Ready to assign: what the figure means for this month and
/// what to do next.
fn banner_explanation(month: &BudgetMonth, current: Option<i32>, needed: i64) -> String {
	let ready = month.summary.ready_to_assign_minor;
	let currency = &month.currency_code;
	match ready.cmp(&0) {
		std::cmp::Ordering::Less => {
			format!(
				"You assigned {} more than you have. Take it back from categories that can spare it.",
				budget_amount(ready.saturating_neg(), currency)
			)
		}
		std::cmp::Ordering::Equal if needed > 0 => {
			format!(
				"{} of targets still unfunded. Move money to cover them, or wait for payday.",
				budget_amount(needed, currency)
			)
		}
		// A budget nothing has come into yet has no targets to have funded.
		std::cmp::Ordering::Equal
			if plan_table::rows(month)
				.all(|row| row.allocated_minor == 0 && row.goal.is_none()) =>
		{
			"Nothing has come in yet. Record your pay to give it jobs.".into()
		}
		std::cmp::Ordering::Equal => "Every target this month is funded too.".into(),
		std::cmp::Ordering::Greater if current.is_some_and(|now| month.month > now) => {
			"Ready to assign is shared with this month. Assigning ahead sets money aside.".into()
		}
		std::cmp::Ordering::Greater => {
			format!(
				"Ready to assign. {}.",
				crate::components::envelope_demo::give_every_unit_a_job(currency)
			)
		}
	}
}

fn banner(
	month: &BudgetMonth,
	current: Option<i32>,
	money: &Money,
	selection: &Selection,
	can_fill: bool,
) -> Element {
	let ready = month.summary.ready_to_assign_minor;
	let currency = &month.currency_code;
	let needed = plan_table::rows(month)
		.map(|row| row.goal_underfunded_minor.max(0))
		.fold(0_i64, i64::saturating_add);
	let explanation = banner_explanation(month, current, needed);
	let action = if money.blocked() {
		None
	} else if can_fill {
		let fill = selection.clone();
		let opener = FocusRequest::new();
		Some(
			banner_action("Fill what's needed", move || {
				fill.open_sheet_from("fill", None, opener)
			})
			.focus_on(opener),
		)
	} else if ready < 0 && plan_table::rows(month).any(|row| row.available_minor > 0) {
		let money = money.clone();
		let month = month.clone();
		Some(
			sketch::SketchPrimary(format!(
				"Take back {}",
				budget_amount(ready.saturating_neg(), currency)
			))
			.class("w-auto max-[600px]:px-3 max-[600px]:py-1")
			.on_press(move || money.take_back(&month)),
		)
	} else {
		None
	};
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	// Dragging is a pointer's gesture: a phone's thumb gets Fill instead,
	// at the banner's full width.
	let drag_token = (ready > 0
		&& !money.blocked()
		&& crate::navigation::table_width()
		&& plan_table::rows(month).next().is_some())
	.then(crate::components::plan_drag::token);
	#[cfg(not(all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
	let drag_token: Option<Element> = None;
	let stats = [
		("Assigned", month.summary.allocated_minor),
		("Activity", month.summary.activity_minor),
		("Still needed", needed),
	];
	banner_panel(
		month,
		explanation,
		current.is_some_and(|now| month.month < now),
		[drag_token, action].into_iter().flatten(),
		stats,
	)
}

fn banner_panel(
	month: &BudgetMonth,
	explanation: String,
	closed: bool,
	actions: impl IntoIterator<Item = Element>,
	stats: [(&str, i64); 3],
) -> Element {
	// The month's money on a sticker card in the brand's violet: the one
	// card on the page that lifts off it.
	let content = View()
		.class("relative px-3 py-2.5 min-[900px]:px-5 min-[900px]:py-4")
		.child(
			View()
				.class(
					"gap-x-4 gap-y-2 min-[600px]:flex-row min-[600px]:flex-wrap min-[600px]:items-center",
				)
				.child(
					View()
						.class("min-w-0 gap-1 min-[600px]:flex-1")
						.child(View().test_id("plan-ready").child(ready_to_assign(month)))
						.child(
							View()
								.class("relative")
								.child(
									Text(explanation)
										.test_id("plan-ready-explanation")
										.class("text-sm"),
								)
								.child(
									Text("")
										.test_id("plan-drag-countdown")
										.class("absolute inset-0 hidden text-sm")
										.aria_hidden(true),
								),
						)
						.children(closed.then(|| {
							Text(
								"This month is closed. Change where money sits in the current month.",
							)
							.class("text-sm")
						})),
				)
				.child(
					View()
						.test_id("plan-banner-actions")
						.class("w-full min-[600px]:w-auto max-w-full shrink-0 flex-row flex-wrap items-center gap-2")
						.children(actions),
				)
				.child(
					View()
						.class("hidden flex-row gap-4 min-[1600px]:flex")
						.children(stats.map(|(label, value)| {
							View()
								.class("gap-1")
								.child(Text(label).class("text-[0.8125rem]"))
								.child(
									Text(budget_amount(value, &month.currency_code)).class(FIGURES),
								)
						})),
				),
		);
	sketch::sticker(crate::theme::GRAPE, 51, content).class("shrink-0")
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
async fn wait_ms(milliseconds: i32) {
	let Some(window) = web_sys::window() else {
		return;
	};
	let promise = js_sys::Promise::new(&mut |resolve, _| {
		let _ =
			window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, milliseconds);
	});
	let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

fn web_text_input_focused() -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		web_sys::window()
			.and_then(|window| window.document())
			.and_then(|doc| doc.active_element())
			.is_some_and(|element| matches!(element.tag_name().as_str(), "INPUT" | "TEXTAREA"))
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	{
		false
	}
}

/// Why the month's controls wait while a month loads.
const LOADING_MONTH: &str = "Wait for this month to finish loading.";

/// Whether the Plan scrolls as one page under a fixed top bar, the month and
/// its banner, with the table's headings sticking under the bar. Native
/// hosts lay out `sticky` but never pin it, so there the table keeps a list
/// of its own under headings that stay above it.
const PAGE_SCROLLS: bool = !cfg!(all(
	target_arch = "wasm32",
	feature = "native",
	not(feature = "web")
));

/// The Plan column's side gutters.
const GUTTERS: &str = "px-4 min-[600px]:px-5 min-[900px]:px-6";

fn table_layout() -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		web_sys::window()
			.and_then(|window| window.inner_width().ok())
			.and_then(|width| width.as_f64())
			.is_some_and(|width| width >= 900.0)
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	{
		false
	}
}

#[component]
pub fn Page(route: &Plan, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};

	if session.signed_out() {
		let navigation = navigation.clone();

		return View()
			.class("gap-4 p-6")
			.child(Text("Sign in to see your budget."))
			.child(button("Sign in", 20, false, "", move || {
				navigation.replace(Login);
			}));
	}

	let scope = (session.generation(), &route.entity_id);
	let state = PlanState {
		current: remember_keyed(&scope, || None::<i32>),
		month: remember_keyed(&scope, String::new),
		output: remember_keyed(&scope, String::new),
		busy: remember_keyed(&scope, || false),
		snapshot: remember_keyed(&scope, || None::<BudgetMonth>),
	};
	let editing = remember_keyed(&scope, || false);
	let draft = remember_keyed(&scope, String::new);
	let date_error = remember_keyed(&scope, || false);
	let move_drafts = remember_keyed(
		&scope,
		std::collections::BTreeMap::<String, move_money::MoveDraft>::new,
	);
	let filter = Filter::from_query(route.f.as_deref());
	let collapsed = remember_keyed(&scope, BTreeSet::<String>::new);
	let this_month = state.current.get();
	let current_month = route.m.as_deref().and_then(parse_month).or(this_month);
	let selection = Selection {
		navigation: navigation.clone(),
		route: route.clone(),
		focused: remember_keyed(&scope, || None::<String>),
		focus: FocusRequest::new(),
		opener: remember_keyed(&scope, || None::<FocusRequest>),
		docked: crate::navigation::inspector_docks(),
		table_layout: table_layout(),
		// Jot moves money in this month, so it covers there.
		jot: (this_month.is_some() && current_month == this_month).then(|| session.clone()),
	};
	let previous_route = remember_keyed(&scope, || route.clone());
	let previous = previous_route.get_untracked();
	if previous != *route {
		previous_route.set(route.clone());
		if previous.m == route.m
			&& ((previous.sheet.is_some() && route.sheet.is_none())
				|| (previous.cat.is_some() && route.cat.is_none()))
		{
			selection.focus.request();
		}
	}
	let structure = Structure::new(&session, &selection, state.snapshot);
	let depth = crate::components::plan_depth::Depth::new(&session, &selection, state.snapshot);
	let mut detail = None;
	let mut money_controls = None;
	let mut action_sheet = None;

	let initial_session = session.clone();
	let initial_navigation = navigation.clone();
	let initial_route = route.clone();
	let _started = remember_keyed(&scope, move || {
		state.load_current(initial_session, initial_navigation, initial_route);
		true
	});

	if let (Some(_), Some(key)) = (this_month, current_month)
		&& state.month.get_untracked().parse::<i32>() != Ok(key)
	{
		let canonical = route.for_month(key);
		if route != &canonical {
			navigation.replace(canonical.clone());
		}
		state.load(session.clone(), navigation.clone(), canonical, key);
	}
	// Jot added or took back a transaction: the month is read again in
	// place, without the pencil.
	// So is a month the person comes back to from another app or tab.
	let revision = session.jot().revision();
	let seen = remember_keyed(&scope, || revision);
	let back = crate::services::foreground::came_back(&scope);
	if seen.get_untracked() != revision || back {
		seen.set(revision);
		if let Some(key) = current_month
			&& !state.busy.get_untracked()
		{
			state.refresh(session.clone(), route.entity_id.clone(), key);
		}
	}
	let current_date = current_month.and_then(month_date);
	let busy = state.busy.get();
	let load_month = {
		let navigation = navigation.clone();
		let route = route.clone();
		move |key| {
			navigation.navigate(Plan {
				cat: None,
				sheet: None,
				..route.for_month(key)
			})
		}
	};

	let is_editing = editing.get();
	// Focus returns to the month heading when Escape closes the month jump.
	let jump_opener = FocusRequest::new();
	// The month button is the page title; a disabled control cannot take
	// focus, so arrival waits until the month has loaded.
	if !busy && current_month.is_some() {
		calm::on_arrival("Plan", jump_opener);
	}
	let stepper = |direction, icon: Icon, label| {
		let key = current_month.and_then(|key| adjacent(key, direction));
		let load_month = load_month.clone();
		let reason = if busy {
			Some(LOADING_MONTH)
		} else if key.is_none() {
			Some("There is no month further that way.")
		} else {
			None
		};
		Pressable(label)
			.class("size-[44px] shrink-0 items-center justify-center rounded-md")
			.class(HOVER_BG_MIST_2)
			.child(icon.draw("size-4", INK_3).test_id("plan-button-icon"))
			.unavailable(reason)
			.on_press(move || {
				if let Some(key) = key {
					editing.set(false);
					load_month(key);
				}
			})
	};
	let month_label = current_date
		.map(|date| date.format("%B %Y").to_string())
		.unwrap_or_else(|| "Plan".into());
	let month_title = Pressable(if is_editing {
		"Cancel month selection"
	} else {
		"Jump to month"
	})
	.test_id("plan-month-title")
	.unavailable(busy.then_some(LOADING_MONTH))
	.class("min-h-11 min-w-0 shrink justify-center")
	.child(
		Heading(1, month_label)
			.class(DISPLAY)
			.class("text-2xl min-[430px]:text-3xl")
			.class(crate::theme::LARGE_LEADING),
	)
	.on_press(move || {
		if !is_editing {
			draft.set(
				current_date
					.map(|date| date.format("%Y-%m").to_string())
					.unwrap_or_default(),
			);
			date_error.set(false);
		}
		editing.set(!is_editing);
	})
	.aria_expanded(is_editing)
	.focus_on(jump_opener);

	let mut month_tools = View();
	if is_editing {
		let submit_month = load_month.clone();
		let invalid = date_error.get();
		let input = TextInput()
			.class(crate::theme::BODY)
			.class("h-11 w-full border-0 bg-transparent px-2 py-0 text-base leading-6 tabular-nums")
			.aria_label("Month (year and month)")
			.aria_invalid(if invalid {
				Invalid::True
			} else {
				Invalid::False
			})
			.placeholder("YYYY-MM")
			.value(draft.get())
			.unavailable(busy.then_some(LOADING_MONTH))
			.on_change(move |value| {
				draft.set(value.to_owned());
				date_error.set(false);
			});

		month_tools = month_tools.child(
			View()
				.class("flex-row flex-wrap items-center gap-2")
				.child(
					WiredBox::builder()
						.theme(OPENBUDGET)
						.seed(28)
						.class("w-[9.5rem] px-3 py-1")
						.children(Fragment::new().with(input))
						.build(),
				)
				.child(
					calm::action("Load")
						.unavailable(busy.then_some(LOADING_MONTH))
						.on_press(move || {
							let Some(key) = parse_month(&draft.get()) else {
								date_error.set(true);
								return;
							};

							editing.set(false);
							submit_month(key);
						})
						.aria_label("Load month"),
				),
		);

		if invalid {
			month_tools = month_tools
				.child(Text("Enter a year and month, for example 2026-11.").role(Role::Alert));
		}
	}

	let skip = selection.clone();
	// What stays put above the page: the month and its banner.
	let mut top = View()
		.test_id("plan-top")
		.class("shrink-0 gap-2")
		.child(
			Pressable("Skip to content")
				.role(Role::Link)
				.class("absolute size-px overflow-hidden")
				.test_id("plan-skip")
				.child(Text("Skip to content"))
				.on_press(move || skip.focus.request()),
		)
		.child(
			View()
				.role(Role::Group)
				.aria_label("Choose a month")
				.class("flex-row flex-wrap items-center gap-x-2")
				.child(
					View()
						.class("min-w-0 shrink flex-row items-center")
						.child(stepper(-1, Icon::Left, "Previous month"))
						.child(month_title)
						.child(stepper(1, Icon::Right, "Next month")),
				)
				.children(
					this_month
						.filter(|key| Some(*key) != current_month)
						.map(|key| {
							let load_month = load_month.clone();
							Pressable("This month")
								.class("min-h-11 items-center justify-center")
								.child(
									View()
										.class("rounded-[0.6875rem] border px-3 py-1")
										.class(BORDER_CONTROL)
										.child(
											Text("This month")
												.class("text-[0.8125rem] font-semibold"),
										),
								)
								.on_press(move || load_month(key))
						}),
				),
		);
	// What scrolls under it, and what stays at the foot of the column.
	let mut body = View().class("gap-2");
	let mut footer = Vec::new();

	if let Some(month) = state
		.snapshot
		.get()
		.filter(|month| Some(month.month) == current_month)
	{
		let money = Money::for_month(
			&month,
			&session,
			state.snapshot,
			this_month.is_some_and(|now| month.month < now),
		);
		// A move pressed on Jot's note is made here, as the Plan's own.
		if !money.blocked()
			&& let Some(change) =
				session
					.jot()
					.take_request(session.generation(), &month.entity_id, month.month)
		{
			money.apply(change);
		}
		let marks = crate::components::jot::marks(&session, &month);
		let month = money.display(month);
		let can_fill = month.summary.ready_to_assign_minor > 0
			&& !plan_money::fill_plan(&month).is_empty();
		#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
		crate::components::plan_drag::configure(&month, &money);
		action_sheet = match route.sheet.as_deref() {
			Some("shortcuts") => Some(plan_inspector::shortcuts(&selection)),
			Some("jump") => Some(plan_inspector::jump(&month, &selection)),
			Some("fill") => Some(money.fill_sheet(&month, &selection)),
			Some(sheet) => {
				let (kind, id) = sheet
					.split_once(':')
					.map_or((sheet, None), |(kind, id)| (kind, Some(id)));
				match kind {
					"cover" | "move" => {
						id.and_then(|id| plan_money::find_row(&month, id))
							.map(|row| {
								if kind == "cover" {
									move_money::cover(&month, row, &money, &selection)
								} else {
									move_money::move_sheet(
										&month,
										row,
										&money,
										&selection,
										move_drafts,
									)
								}
							})
					}
					_ => {
						depth
							.sheet(&month, &money, kind, id)
							.or_else(|| structure.sheet(&month, kind, id))
					}
				}
			}
			None => None,
		};
		let has_categories = plan_table::rows(&month).next().is_some();
		let has_groups = month.categories.iter().any(|group| !group.is_hidden);
		// On a phone, a move on Jot's note covers the lower half of the Plan,
		// so the header folds away and the table keeps only the categories
		// the move changes, all of them in sight above the sheet.
		let folded = !marks.is_empty() && crate::navigation::phone_width();
		if folded {
			top = top.child(
				Text(En.plan_only_changes())
					.test_id("plan-only-changes")
					.class("text-sm"),
			);
		} else {
			top = top
				.children(is_editing.then_some(month_tools))
				.child(
					banner(&month, this_month, &money, &selection, can_fill)
						.test_id("plan-banner"),
				);
			let letters = crate::components::post::waiting(&session, &month.entity_id);
			body = body
				.child(depth.line(&month))
				.children(crate::components::plan_depth::cards::section(&session, navigation, &month))
				.children(plan_coach::first_payday(&month, &selection))
				.child(View().class("flex-row flex-wrap gap-2").children(letters.map(|letters| {
					crate::components::post::plan_chip(navigation, &month.entity_id, letters)
				}))
				// What no letter holds, such as the rest of a split.
				.children((letters.is_none() && month.summary.uncategorized_minor < 0).then(|| {
					// Something to sort, so it wears the sun wash of things to
					// do and opens the spending that needs a category.
					let figure = budget_amount(
						month.summary.uncategorized_minor.saturating_neg(),
						&month.currency_code,
					);
					navigation
						.link(
							crate::routes::Reflect {
								entity_id: month.entity_id.clone(),
								period: Some("month".into()),
								from: None,
								to: None,
								cat: Some("none".into()),
							},
							format!("{figure} spent without a category. Sort it"),
						)
						.role(Role::Link)
						.test_id("plan-uncategorised")
						.class("self-start max-w-full min-h-9 flex-row flex-wrap items-center gap-x-1.5 rounded-lg border px-2.5 py-1")
						.class(crate::theme::BG_SUN_WASH)
						.class(crate::theme::BORDER_SUN_PEN)
						.child(Icon::Alert.draw("size-4", SUN.pen))
						.child(
							Text(format!("{figure} to sort"))
								.class("text-sm font-semibold")
								.class(TEXT_INK),
						)
						.child(
							Text("→")
								.class("text-sm font-semibold")
								.class(crate::theme::TEXT_SUN_PEN),
						)
				}))
				.children((!money.blocked()).then(|| {
					let overspent: Vec<_> = plan_table::rows(&month)
						.filter(|row| row.available_minor < 0)
						.collect();
					let first = overspent.first()?;
					let id = first.envelope.id.clone()?;
					let name = first.envelope.name.clone();
					let total: i64 = overspent
						.iter()
						.map(|row| row.available_minor)
						.fold(0_i64, i64::saturating_add);
					let count = overspent.len();
					let amount = budget_amount(total, &month.currency_code);
					// The amount is spoken; the chip stays short so both chips
					// share one line on a phone.
					let summary = format!("{count} overspent");
					let spoken = if count == 1 {
						format!("1 category overspent ({amount})")
					} else {
						format!("{count} categories overspent ({amount})")
					};
					let select = selection.clone();
					Some(
						Pressable(format!("{spoken}. Cover {name}"))
							.test_id("plan-phone-overspent")
							.class("min-[900px]:hidden self-start max-w-full min-h-11 flex-row flex-wrap items-center gap-x-1.5 rounded-lg border px-2.5 py-1")
							.class(crate::theme::BG_CORAL_WASH)
							.class(crate::theme::BORDER_OVERSPENT_PEN)
							.child(Icon::Alert.draw("size-4", crate::theme::OVERSPENT_PEN))
							.child(
								Text(summary)
									.class("text-sm font-semibold")
									.class(TEXT_INK),
							)
							.child(
								Text("Cover →")
									.class("text-sm font-semibold")
									.class(TEXT_OVERSPENT_PEN),
							)
							.on_press(move || select.cover(&id, &name)),
					)
				}).flatten()));
		}
		if has_groups || has_categories {
			let add = selection.clone();
			let hidden = selection.clone();
			let add_opener = FocusRequest::new();
			let hidden_opener = FocusRequest::new();
			body = body
				.children((!has_categories).then(|| Text("No categories yet.").class("text-sm")));
			body = body.children((!folded).then(|| {
				View()
					.role(Role::Toolbar)
					.aria_label("Show and manage categories")
					.class("shrink-0 flex-row flex-wrap items-center gap-x-1")
					.children(
						has_categories
							.then(|| plan_table::filters(&month, filter, &selection))
							.into_iter()
							.flatten(),
					)
					.child(
						plan_table::add_chip("Add group")
							.class("ml-auto")
							.focus_on(add_opener)
							.on_press(move || add.open_sheet_from("new-group", None, add_opener)),
					)
					.children(
						month
							.envelopes
							.iter()
							.any(|row| row.envelope.is_hidden)
							.then(|| {
								calm::action("Hidden categories")
									.focus_on(hidden_opener)
									.on_press(move || {
										hidden.open_sheet_from("hidden", None, hidden_opener)
									})
							}),
					)
			}));
			body = body.child(plan_table::table(
				&month,
				filter,
				collapsed,
				&selection,
				&money,
				&marks,
				!PAGE_SCROLLS,
			));
			detail = Some(plan_inspector::inspector(
				&month, &selection, &session, &money,
			));
		} else {
			let add = selection.clone();
			let add_opener = FocusRequest::new();
			body = body
				.child(calm::empty_card(
					crate::components::ledger_icons::Icon::Plan,
					crate::theme::PINK,
					"Add your first group to give your categories a place.",
					Some(
						sketch::SketchPrimary("Add a group")
							.class("self-start w-auto")
							.focus_on(add_opener)
							.on_press(move || add.open_sheet_from("new-group", None, add_opener)),
					),
				));
		}
		footer.extend(structure.notice());
		footer.extend(route.sheet.is_none().then(|| depth.notice()).flatten());
		footer.push(money.toast());
		money_controls = Some((money, can_fill));
	} else {
		let status = state.output.get();
		if busy || status.is_empty() {
			body = body.child(plan_table::pencil());
		} else {
			let navigation = navigation.clone();
			let route = route.clone();
			let session = session.clone();
			body = body.child(calm::error_retry(
				format!("{status} Your plan is safe."),
				move || {
					if let Some(key) = this_month.and(current_month) {
						state.load(session.clone(), navigation.clone(), route.clone(), key);
					} else {
						state.load_current(session.clone(), navigation.clone(), route.clone());
					}
				},
			));
		}
	}

	let content = if PAGE_SCROLLS {
		// The page scrolls under the bar, and the table's headings stick to
		// its top. A short window scrolls the bar away with the page, so it
		// never takes most of the screen. Only which of the two is the
		// scroller changes, not the tree, so a window resized across that
		// height keeps its elements and its focus.
		let short = crate::navigation::short_height();
		let scroller = || ScrollView().test_id("plan-scroll").class("min-h-0 flex-1");
		let (whole, page) = if short {
			(scroller(), View().class("shrink-0"))
		} else {
			(View().class("min-h-0 flex-1"), scroller())
		};
		let whole = whole
			.child(top.class(GUTTERS).class("py-2"))
			.child(page.child(body.class(GUTTERS).class("shrink-0 pb-4")));
		View()
			.class("min-h-0 min-w-0 flex-1")
			.test_id("plan-content")
			.child(whole)
			.child(View().class(GUTTERS).class("shrink-0 gap-2").children(footer))
	} else {
		View()
			.class("min-h-0 min-w-0 flex-1 gap-2 py-2")
			.class(GUTTERS)
			.test_id("plan-content")
			.child(top)
			.child(body.class("min-h-0 flex-1"))
			.children(footer)
	};

	let mut docked = None;
	let mut sheet = None;
	if let Some((header, detail)) = detail {
		let needs_sheet = route.cat.is_some() && action_sheet.is_none() && !selection.docked;
		let (docked_hdr, docked_detail, sheet_pair) = if needs_sheet {
			(header.clone(), detail.clone(), Some((header, detail)))
		} else {
			(header, detail, None)
		};
		docked = Some(
			View()
				.role(Role::Complementary)
				.test_id("plan-inspector")
				.class(crate::components::widths::DOCKED)
				.class("relative w-[360px] shrink-0 min-[1600px]:w-[400px]")
				.child(calm::column_rule(calm::Rule::Light))
				.children(docked_hdr.map(ledger_layout::docked_header))
				.child(plan_inspector::pane(docked_detail).class("grow")),
		);
		if let Some((header, detail)) = sheet_pair {
			let select = selection.clone();
			let mut parts = ledger_layout::Parts::new(plan_inspector::pane(detail));
			if let Some(header) = header {
				parts = parts.header(header);
			}
			sheet = Some(
				plan_inspector::sheet("Category details", parts, move || select.close())
					.class(crate::components::widths::UNDOCKED),
			);
		}
	}
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	{
		let select = selection.clone();
		crate::navigation::on_system_back(move || {
			if select.route.sheet.is_some() {
				select.close_sheet();
				return true;
			}
			if select.route.cat.is_none() {
				return false;
			}
			select.close();
			true
		});
	}
	let content = View()
		.class("min-h-0 min-w-0 flex-1 flex-row")
		.child(content)
		.children(docked)
		.children(sheet)
		.children(action_sheet);
	// The Edit menu's Undo and Redo are the notice's, as ⌘Z and ⇧⌘Z are.
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	if let Some((money, _)) = &money_controls {
		let (undoable, redoable) = money.offers();
		let undo = money.clone();
		let redo = money.clone();
		crate::navigation::on_undo(
			undoable.then(|| std::rc::Rc::new(move || undo.undo()) as std::rc::Rc<dyn Fn()>),
			redoable.then(|| std::rc::Rc::new(move || redo.redo()) as std::rc::Rc<dyn Fn()>),
		);
	}
	// Back puts a figure being typed away before it closes the sheet the
	// figure sits in, as Escape does.
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	if let Some((money, _)) = &money_controls {
		let money = money.clone();
		crate::navigation::on_edit_back(move || money.cancel_edit());
	}
	let newer = live::observe(
		&route.entity_id,
		&scope,
		Area::Plan,
		busy || editing.get()
			|| route.sheet.is_some()
			|| money_controls
				.as_ref()
				.is_some_and(|(money, _)| money.editing()),
	);
	if newer == LiveUpdate::Refresh
		&& let Some(key) = current_month
	{
		state.refresh(session.clone(), route.entity_id.clone(), key);
	}
	let keyboard_money = money_controls.clone();
	let keyboard_selection = selection.clone();
	View()
		.class(crate::theme::BODY)
		.class("relative h-full min-h-0 w-full")
		.class(BG_PAPER)
		.children(newer.notice())
		.on_key(move |key| {
			use leptoskit::native::EventOutcome;
			if web_text_input_focused() {
				return EventOutcome::Unhandled;
			}
			if key.key == "?" && !key.ctrl && !key.meta && !key.alt {
				keyboard_selection.open_sheet("shortcuts", None);
				return EventOutcome::Handled;
			}
			if let Some((money, can_fill)) = &keyboard_money {
				if money.editing() {
					return EventOutcome::Unhandled;
				}
				if !editing.get_untracked() && keyboard_selection.route.sheet.is_none() {
					match key.key.as_str() {
						"f" if *can_fill
							&& !money.blocked()
							&& !(key.ctrl || key.meta || key.alt || key.shift) =>
						{
							keyboard_selection.open_sheet("fill", None);
							return EventOutcome::Handled;
						}
						"z" | "Z" if (key.ctrl || key.meta) && !key.alt => {
							if key.shift {
								money.redo();
							} else {
								money.undo();
							}
							return EventOutcome::Handled;
						}
						"y" if key.ctrl && !key.alt => {
							money.redo();
							return EventOutcome::Handled;
						}
						_ => {}
					}
				}
			}
			if keyboard_selection.route.sheet.is_some()
				|| editing.get_untracked()
				|| key.alt
				|| key.ctrl
				|| key.meta
				|| key.shift
			{
				return EventOutcome::Unhandled;
			}
			let direction = match key.key.as_str() {
				"[" => -1,
				"]" => 1,
				_ => return EventOutcome::Unhandled,
			};
			if let Some(next) = current_month.and_then(|month| adjacent(month, direction)) {
				load_month(next);
			}
			EventOutcome::Handled
		})
		.child(calm::closes_on_escape(content, None, move || {
			// A browser key event can still reach this listener while the
			// previous page is being detached. Its form state has expired.
			if selection.route.sheet.is_some() {
				selection.close_sheet();
				return true;
			}
			if let Some((money, _)) = &money_controls
				&& money.cancel_edit()
			{
				return true;
			}
			if selection.route.cat.is_some() {
				selection.close();
				return true;
			}
			if editing.try_get_untracked() == Some(true) {
				editing.set(false);
				jump_opener.request();
				return true;
			}
			false
		}))
}

#[cfg(test)]
mod tests {
	use std::io::Read;
	use std::io::Write;
	use std::net::TcpListener;
	use std::time::Duration;

	use leptoskit::native::NativeKind;
	use leptoskit::remember::ScreenState;
	use leptoskit_router::Routable;
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;
	use openbudget_api::Client;
	use openbudget_api::Environment;
	use leptoskit::reactive::Owner;

	use super::*;
	use crate::routes::More;

	async fn wait_for(tester: &mut WidgetTester, text: &str) {
		for _ in 0..500 {
			tokio::time::sleep(Duration::from_millis(10)).await;
			tester.pump();

			if !tester.query_all_by_text(text).is_empty() {
				return;
			}
		}

		assert!(
			!tester.query_all_by_text(text).is_empty(),
			"missing {text}: {}",
			tester.describe()
		);
	}

	/// The committed node a test id names.
	fn node(tester: &WidgetTester, test_id: &str) -> Option<leptoskit::yoga::NodeId> {
		let surface = tester.surface();
		let mut pending: Vec<_> = surface.root().into_iter().collect();
		while let Some(id) = pending.pop() {
			if surface.props(id).test_id() == Some(test_id) {
				return Some(id);
			}
			pending.extend(surface.children(id).iter().copied());
		}
		None
	}

	/// Whether the page's scroller moves the element a test id names.
	fn scrolls_with_the_page(tester: &WidgetTester, test_id: &str) -> bool {
		let page = node(tester, "plan-scroll").expect("the page has a scroller");
		let from = node(tester, test_id).unwrap_or_else(|| panic!("missing {test_id}"));
		std::iter::successors(Some(from), |id| tester.surface().parent(*id)).any(|id| id == page)
	}

	fn assert_move_scroll_geometry(tester: &WidgetTester, height: f32) {
		let banner = tester.get(&Finder::test_id("plan-banner")).unwrap().frame;
		assert!(banner.y >= 0.0 && banner.y < height);
		let page = tester.get(&Finder::test_id("plan-scroll")).unwrap();
		assert_eq!(page.kind, NativeKind::ScrollView);
		assert!(page.frame.height > 0.0 && page.frame.y + page.frame.height <= height);
		assert!(scrolls_with_the_page(tester, "plan-list"));
		if height >= 600.0 {
			assert!(
				banner.y + banner.height <= page.frame.y + 0.5,
				"the banner is above the scroller"
			);
			assert!(!scrolls_with_the_page(tester, "plan-banner"));
		} else {
			assert!(
				scrolls_with_the_page(tester, "plan-banner"),
				"a short window scrolls the banner away"
			);
		}
		let sheet = tester.get(&Finder::test_id("plan-sheet")).unwrap().frame;
		assert!(sheet.height > 0.0 && sheet.y + sheet.height <= height + 0.5);
		let more = tester
			.get(&Finder::aria_role(Role::Link, "More"))
			.unwrap()
			.frame;
		let tabs = tester.get(&Finder::test_id("budget-tabs")).unwrap().frame;
		assert!(more.y >= tabs.y && more.y + more.height <= height);
	}

	#[tokio::test(flavor = "current_thread")]
	async fn month_controls_load_exact_balances_and_retry_failures() {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/", listener.local_addr().unwrap());
		let server = std::thread::spawn(move || {
			let mut requests = Vec::new();
			for index in 0..4 {
				let (mut stream, _) = listener.accept().unwrap();
				stream
					.set_read_timeout(Some(Duration::from_secs(5)))
					.unwrap();
				let mut bytes = Vec::new();
				let header_end = loop {
					let mut buffer = [0; 4096];
					let count = stream.read(&mut buffer).unwrap();
					assert!(count > 0);
					bytes.extend_from_slice(&buffer[..count]);
					if let Some(offset) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
						break offset + 4;
					}
				};
				let headers = String::from_utf8_lossy(&bytes[..header_end]);
				let length: usize = headers
					.lines()
					.find_map(|line| {
						let (name, value) = line.split_once(':')?;
						name.eq_ignore_ascii_case("content-length")
							.then(|| value.trim().parse().unwrap())
					})
					.unwrap();
				while bytes.len() < header_end + length {
					let mut buffer = [0; 4096];
					let count = stream.read(&mut buffer).unwrap();
					assert!(count > 0);
					bytes.extend_from_slice(&buffer[..count]);
				}
				requests.push(
					serde_json::from_slice::<serde_json::Value>(
						&bytes[header_end..header_end + length],
					)
					.unwrap(),
				);
				let (status, response) = if index == 2 {
					(
						"500 Internal Server Error",
						serde_json::json!({"error": "unavailable"}),
					)
				} else {
					let (month, name, available) = match index {
						0 => (202612, "Current food", 1234),
						1 => (202611, "Previous food", 5678),
						_ => (202701, "January food", 7521),
					};
					let mut response = serde_json::json!({
							"entityId": "id", "month": month, "currencyCode": "GBP",
							"categories": [{"id":"c","entityId":"id","name":"Daily spending","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"}],
							"summary": {"month":month,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":-9_000_123_456_789_012_345_i64,"availableMinor":0},
							"envelopes": [{
								"envelope": {"id":"food","entityId":"id","categoryId":"c","name":name,"sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"},
								"carryoverMinor":0,"allocatedMinor":14,"activityMinor":-25,"availableMinor":available,"goalUnderfundedMinor":0
							}]
					});
					if index == 3 {
						let envelopes = response["envelopes"].as_array_mut().unwrap();
						let template = envelopes[0].clone();
						for index in 1..30 {
							let mut envelope = template.clone();
							envelope["envelope"]["id"] = format!("e{index}").into();
							envelope["envelope"]["name"] = format!("Envelope {index}").into();
							envelope["envelope"]["sortOrder"] = index.into();
							envelope["availableMinor"] = 0.into();
							envelopes.push(envelope);
						}
					}
					if index == 0 {
						response = opened("Home", response);
					}
					("200 OK", response)
				};
				let response = response.to_string();
				write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
			}
			requests
		});
		tokio::task::LocalSet::new()
			.run_until(async move {
				let session =
					session::Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
				session.sign_in(
					serde_json::from_value(
						serde_json::json!({"authStrategy":"jwt","token":"token","authUserId":"user","scopeNames":[]}),
					)
					.unwrap(),
				);
				let owner = Owner::new();
				let state = owner.with(ScreenState::new);
				let route = crate::routes::Route::Plan(Plan::new("id"));
				let navigation = Navigation::new(route.clone());
				let screen_navigation = navigation.clone();
				let mut tester = WidgetTester::new(
					move || {
						owner.with(|| {
							state.provide();
							session::install(Ok(session.clone()));
							state.build(|| crate::navigation::render(&screen_navigation))
						})
					},
					390.0,
					844.0,
				)
				.unwrap();
				tester.find(&Finder::test_id("plan-pencil")).unwrap();
				// While the month loads, its controls wait and say so.
				crate::components::calm::assert_disabled_controls_say_why(&tester);
				wait_for(&mut tester, "£12.34").await;
				tester
					.find(&Finder::aria_role(Role::Heading, "December 2026"))
					.unwrap();
				tester
					.find(&Finder::aria_role(Role::Button, "Add group"))
					.unwrap();
				tester.find(&Finder::aria_role(Role::Link, "More")).unwrap();
				assert!(
					tester
						.find_all(&Finder::aria_role(Role::Link, "Books"))
						.is_empty()
				);
				assert_eq!(tester.query_all_by_text("Daily spending").len(), 1);
				tester.resize(1024.0, 844.0).unwrap();
				assert_eq!(tester.query_all_by_text("£0.14").len(), 2);
				// Activity carries no minus sign: spending is the plain figure.
				assert_eq!(tester.query_all_by_text("£0.25").len(), 2);
				assert!(tester.query_all_by_text("-£0.25").is_empty());

				tester.resize(320.0, 800.0).unwrap();
				let total = tester
					.get_by_text("-£90,001,234,567,890,123.45")
					.unwrap()
					.frame;
				assert!(total.x >= 0.0 && total.x + total.width <= 320.0);
				for label in ["Previous month", "Next month", "Jump to month"] {
					let target = tester
						.find(&Finder::aria_role(Role::Button, label))
						.unwrap()
						.frame;
					assert!(
						target.width >= 44.0 && target.height >= 44.0,
						"{label}: {target:?}"
					);
				}
				tester
					.tap(&Finder::aria_role(Role::Button, "Previous month"))
					.unwrap();
				wait_for(&mut tester, "£56.78").await;
				tester.get_by_text("November 2026").unwrap();
				assert!(tester.query_all_by_text("£12.34").is_empty());

				tester
					.tap(&Finder::aria_role(Role::Button, "Jump to month"))
					.unwrap();
				let field = Finder::label("Month (year and month)");
				let input = tester.find(&field).unwrap().frame;
				assert!(input.height >= 44.0);
				tester.enter_text(&field, "2026-13").unwrap();
				let go = Finder::aria_role(Role::Button, "Load month");
				tester.tap(&go).unwrap();
				tester
					.find(&Finder::aria_role(
						Role::Alert,
						"Enter a year and month, for example 2026-11.",
					))
					.unwrap();
				assert_eq!(tester.query_all_by_text("£56.78").len(), 2);
				tester.get_by_text("Previous food").unwrap();

				tester
					.tap(&Finder::aria_role(Role::Button, "Cancel month selection"))
					.unwrap();
				assert!(tester.find_all(&field).is_empty());
				assert_eq!(tester.query_all_by_text("£56.78").len(), 2);
				tester.get_by_text("Previous food").unwrap();
				tester
					.tap(&Finder::aria_role(Role::Button, "Jump to month"))
					.unwrap();
				tester.enter_text(&field, "2027-01").unwrap();
				tester.tap(&go).unwrap();
				wait_for(&mut tester, "Could not load this month. Your plan is safe.").await;
				tester.get_by_text("January 2027").unwrap();
				tester
					.tap(&Finder::aria_role(Role::Button, "Retry"))
					.unwrap();
				wait_for(&mut tester, "£75.21").await;

				tester.resize(390.0, 10000.0).unwrap();
				let active = match navigation.current() {
					crate::routes::Route::Plan(active) => active,
					other => panic!("{other:?}"),
				};
				navigation.navigate(Plan {
					sheet: Some("move:food".into()),
					..active.clone()
				});
				tester.pump();
				for height in [844.0, 410.0] {
					crate::navigation::TEST_HEIGHT.set(height);
					tester.resize(390.0, height).unwrap();
					tester.pump();
					assert_move_scroll_geometry(&tester, height);
				}
				crate::navigation::TEST_HEIGHT.set(844.0);

				// The Plan page uses all the space the rail leaves it.
				tester.resize(1024.0, 10000.0).unwrap();
				let column = tester.find(&Finder::test_id("plan-content")).unwrap();
				let main = tester.find(&Finder::test_id("budget-main")).unwrap();
				assert_eq!(column.frame.width, 1024.0 - 84.0);
				assert_eq!(column.frame.x, main.frame.x);
				assert!(navigation.current().href().as_str().contains("m=2027-01"));

				// Even when the title wraps in a narrow column, the two arrow
				// targets flank it without pushing anything out of the gutter.
				tester.resize(195.0, 10000.0).unwrap();
				let [previous, title, next] = ["Previous month", "Jump to month", "Next month"]
					.map(|name| {
						tester
							.find(&Finder::aria_role(Role::Button, name))
							.unwrap()
							.frame
					});
				for frame in [previous, title, next] {
					assert!(
						frame.x >= 16.0 && frame.x + frame.width <= 195.0 - 16.0 + 0.5,
						"month control leaves the column: {frame:?}"
					);
				}
				assert!(previous.x + previous.width <= title.x + 0.5);
				assert!(title.x + title.width <= next.x + 0.5);
				assert!(previous.width >= 44.0 && next.width >= 44.0);
				assert!(previous.height >= 44.0 && next.height >= 44.0);

				tester.resize(390.0, 10000.0).unwrap();
				tester.tap(&Finder::test_id("destination-e29")).unwrap();
				// A phone types the amount on the app keypad, whose figure
				// keeps its height as it fills.
				let empty_editor = tester
					.find(&Finder::aria_role(Role::TextBox, "Move amount £0"))
					.unwrap();
				for key in ["2", "Decimal point", "5", "0"] {
					tester.tap(&Finder::aria_role(Role::Button, key)).unwrap();
				}
				let filled_editor = tester
					.find(&Finder::aria_role(Role::TextBox, "Move amount £2.50"))
					.unwrap();
				assert_eq!(filled_editor.kind, NativeKind::Pressable);
				assert_eq!(
					empty_editor.frame.height, filled_editor.frame.height,
					"Move amount figure heights before and after typing"
				);
				assert!(filled_editor.frame.height >= 44.0);
				tester
					.find(&Finder::aria_role(Role::Button, "Move £2.50"))
					.unwrap();
				// One tap types everything the category holds.
				tester.tap(&Finder::test_id("plan-move-all")).unwrap();
				tester.pump();
				assert!(tester.find(&Finder::aria_role(Role::Button, "Move £2.50")).is_err());
				assert!(tester.find(&Finder::aria_role(Role::TextBox, "Move amount £2.50")).is_err());

				assert!(tester.tap(&Finder::aria_role(Role::Link, "More")).is_err());
				assert!(crate::navigation::handle_system_back());
				tester.pump();
				assert!(tester.find(&Finder::test_id("plan-sheet")).is_err());
				tester.tap(&Finder::aria_role(Role::Link, "More")).unwrap();
				assert_eq!(
					navigation.current(),
					crate::routes::Route::More(More {
						entity_id: "id".into()
					})
				);
			})
			.await;
		let requests = server.join().unwrap();
		assert!(requests[0]["month"].is_null(), "opens the budget's own month");
		assert_eq!(requests[1]["month"], 202611);
		assert_eq!(requests[2]["month"], 202701);
		assert_eq!(requests[3]["month"], 202701);
	}

	/// The reply that opens Plan: the budget, called `name`, with `plan` as
	/// its month in progress.
	fn opened(name: &str, plan: serde_json::Value) -> serde_json::Value {
		serde_json::json!({
			"entity": {
				"id":"id","ownerId":"owner","name":name,"kind":"individual","countryCode":"GB",
				"baseCurrencyCode":"GBP","timeZone":"Europe/London","accountingMode":"envelope",
				"fiscalYearEndMonth":12,"fiscalYearEndDay":31,"includeInNetWorth":true,"sortOrder":0,
				"createdAt":"2026-01-01T00:00:00.000Z","updatedAt":"2026-01-01T00:00:00.000Z"
			},
			"currentMonth": plan["month"],
			"plan": plan,
		})
	}

	fn serve_json(listener: TcpListener, responses: Vec<serde_json::Value>) {
		std::thread::spawn(move || {
			for response in responses {
				let (mut stream, _) = listener.accept().unwrap();
				stream
					.set_read_timeout(Some(Duration::from_secs(5)))
					.unwrap();
				let mut bytes = Vec::new();
				let (header_end, length) = loop {
					let mut buffer = [0; 4096];
					let count = stream.read(&mut buffer).unwrap();
					assert!(count > 0);
					bytes.extend_from_slice(&buffer[..count]);
					if let Some(offset) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
						let headers = String::from_utf8_lossy(&bytes[..offset]).to_lowercase();
						let length = headers
							.lines()
							.find_map(|line| line.strip_prefix("content-length:"))
							.map_or(0, |value| value.trim().parse().unwrap());
						break (offset + 4, length);
					}
				};
				while bytes.len() < header_end + length {
					let mut buffer = [0; 4096];
					let count = stream.read(&mut buffer).unwrap();
					assert!(count > 0);
					bytes.extend_from_slice(&buffer[..count]);
				}
				let response = response.to_string();
				write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
			}
		});
	}

	/// The right edge of every node, in viewport coordinates, must stay on screen.
	fn widest_right_edge(tester: &WidgetTester) -> (f32, String) {
		let surface = tester.surface();
		let mut widest = (0.0_f32, String::new());
		let mut pending = vec![(surface.root().unwrap(), 0.0_f32)];
		while let Some((id, parent_x)) = pending.pop() {
			let frame = surface.frame(id).unwrap();
			let x = parent_x + frame.x;
			if x + frame.width > widest.0 {
				let props = surface.props(id);
				let name = props
					.accessible_name()
					.or(props.text.as_deref())
					.unwrap_or_default();
				widest = (x + frame.width, name.to_owned());
			}
			pending.extend(surface.children(id).iter().map(|&child| (child, x)));
		}
		widest
	}

	/// Answers each request by the endpoint in its path, and anything not
	/// listed with an empty list, so a wide screen's extra reads can come in
	/// any order.
	fn serve_by_path(listener: TcpListener, responses: Vec<(&'static str, serde_json::Value)>) {
		std::thread::spawn(move || {
			for _ in 0..40 {
				let Ok((mut stream, _)) = listener.accept() else {
					return;
				};
				stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
				let mut bytes = Vec::new();
				let (header_end, length) = loop {
					let mut buffer = [0; 4096];
					let count = stream.read(&mut buffer).unwrap();
					assert!(count > 0);
					bytes.extend_from_slice(&buffer[..count]);
					if let Some(offset) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
						let headers = String::from_utf8_lossy(&bytes[..offset]).to_lowercase();
						let length = headers
							.lines()
							.find_map(|line| line.strip_prefix("content-length:"))
							.map_or(0, |value| value.trim().parse().unwrap());
						break (offset + 4, length);
					}
				};
				while bytes.len() < header_end + length {
					let mut buffer = [0; 4096];
					let count = stream.read(&mut buffer).unwrap();
					assert!(count > 0);
					bytes.extend_from_slice(&buffer[..count]);
				}
				let head = String::from_utf8_lossy(&bytes[..header_end]).to_string();
				let path = head.lines().next().unwrap_or_default().to_owned();
				let response = responses
					.iter()
					.find(|(key, _)| path.contains(key))
					.map_or_else(|| serde_json::json!([]), |(_, value)| value.clone())
					.to_string();
				write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
			}
		});
	}

	#[tokio::test(flavor = "current_thread")]
	async fn the_wide_rail_lists_bills_coming_up_against_their_category() {
		use chrono::Datelike;
		crate::components::plan_upcoming::READS_UPCOMING.set(true);
		let today = crate::services::entity_today("Europe/London").unwrap();
		// Due today, so it falls in the month on show whatever the date.
		let due = today;
		let month = today.year() * 100 + today.month() as i32;
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/", listener.local_addr().unwrap());
		serve_by_path(
			listener,
			vec![
				("budget/open", opened("Home", serde_json::json!({
					"entityId": "id", "month": month, "currencyCode": "GBP",
					"categories": [{"id":"c","entityId":"id","name":"Bills","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"}],
					"summary": {"month":month,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":0,"availableMinor":0},
					"envelopes": [{
						"envelope": {"id":"energy","entityId":"id","categoryId":"c","name":"Energy","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"},
						"carryoverMinor":0,"allocatedMinor":4_000,"activityMinor":0,"availableMinor":4_000,"goalUnderfundedMinor":0
					}]
				}))),
				("recurringTransaction/list", serde_json::json!([{
					"id":"r1","entityId":"id","accountId":"a","description":"Octopus Energy","amountMinor":-12_000,
					"frequency":"monthly","nextDate": format!("{}T00:00:00.000Z", due.format("%Y-%m-%d")),
					"envelopeId":"energy","isActive":true
				}])),
			],
		);
		tokio::task::LocalSet::new()
			.run_until(async move {
				let session =
					session::Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
				session.sign_in(
					serde_json::from_value(
						serde_json::json!({"authStrategy":"jwt","token":"token","authUserId":"user","scopeNames":[]}),
					)
					.unwrap(),
				);
				let owner = Owner::new();
				let state = owner.with(ScreenState::new);
				let route = crate::routes::Route::Plan(Plan::new("id"));
				let navigation = Navigation::new(route.clone());
				let mut tester = WidgetTester::new(
					move || {
						owner.with(|| {
							state.provide();
							session::install(Ok(session.clone()));
							state.build(|| crate::navigation::render(&navigation))
						})
					},
					1440.0,
					1200.0,
				)
				.unwrap();
				crate::test_api::resize(&mut tester, 1440.0, 1200.0);
				wait_for(&mut tester, "Coming up").await;
				wait_for(&mut tester, "Octopus Energy").await;
				// £120 due against £40 in Energy: the rail says what is short.
				wait_for(&mut tester, "£80.00 short in Energy").await;
				wait_for(&mut tester, "£120.00").await;
			})
			.await;
		crate::components::plan_upcoming::READS_UPCOMING.set(false);
	}

	#[tokio::test(flavor = "current_thread")]
	async fn spending_without_a_category_is_a_chip_that_opens_it() {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/", listener.local_addr().unwrap());
		serve_json(
			listener,
			vec![
				opened("The Fixture household budget", serde_json::json!({
					"entityId": "id", "month": 202609, "currencyCode": "GBP",
					"categories": [{"id":"c","entityId":"id","name":"Essentials","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"}],
					"summary": {"month":202609,"incomeMinor":0,"uncategorizedMinor":-1_999,"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":209_877,"availableMinor":0},
					"envelopes": [{
						"envelope": {"id":"food","entityId":"id","categoryId":"c","name":"Groceries and household supplies","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"},
						"carryoverMinor":0,"allocatedMinor":0,"activityMinor":-600,"availableMinor":39_400,"goalUnderfundedMinor":0
					}, {
						"envelope": {"id":"rent","entityId":"id","categoryId":"c","name":"Rent for the flat on the high street","sortOrder":1,"isHidden":false,"createdAt":"now","updatedAt":"now"},
						"carryoverMinor":0,"allocatedMinor":125_000,"activityMinor":-125_000,"availableMinor":0,"goalUnderfundedMinor":0
					}]
				})),
			],
		);
		tokio::task::LocalSet::new()
			.run_until(async move {
				let session =
					session::Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
				session.sign_in(
					serde_json::from_value(
						serde_json::json!({"authStrategy":"jwt","token":"token","authUserId":"user","scopeNames":[]}),
					)
					.unwrap(),
				);
				let owner = Owner::new();
				let state = owner.with(ScreenState::new);
				let route = crate::routes::Route::Plan(Plan::new("id"));
				let navigation = Navigation::new(route.clone());
				let mut tester = WidgetTester::new(
					move || {
						owner.with(|| {
							state.provide();
							session::install(Ok(session.clone()));
							state.build(|| crate::navigation::render(&navigation))
						})
					},
					320.0,
					2000.0,
				)
				.unwrap();
				wait_for(&mut tester, "Groceries and household supplies").await;
				for width in [320.0, 430.0, 1280.0] {
					tester.resize(width, 2000.0).unwrap();
					// Spending with no category is a sun chip to sort, inside
					// the screen at every width, with no minus sign.
					let chip = tester.get(&Finder::test_id("plan-uncategorised")).unwrap().frame;
					assert!(chip.x >= 0.0 && chip.x + chip.width <= width + 0.5, "{width}");
					tester.find(&Finder::text("£19.99 to sort")).unwrap();
				}
				tester
					.find(&Finder::label("£19.99 spent without a category. Sort it"))
					.unwrap();
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_filtered_plan_keeps_each_group_total_whole() {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/", listener.local_addr().unwrap());
		serve_json(
			listener,
			vec![
				opened("The Fixture household budget", serde_json::json!({
					"entityId": "id", "month": 202609, "currencyCode": "GBP",
					"categories": [{"id":"c","entityId":"id","name":"Essentials","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"}],
					"summary": {"month":202609,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":209_877,"availableMinor":0},
					"envelopes": [{
						"envelope": {"id":"food","entityId":"id","categoryId":"c","name":"Groceries and household supplies","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"},
						"carryoverMinor":0,"allocatedMinor":0,"activityMinor":-600,"availableMinor":39_400,"goalUnderfundedMinor":0
					}, {
						"envelope": {"id":"rent","entityId":"id","categoryId":"c","name":"Rent for the flat on the high street","sortOrder":1,"isHidden":false,"createdAt":"now","updatedAt":"now"},
						"carryoverMinor":0,"allocatedMinor":125_000,"activityMinor":-130_000,"availableMinor":-5_000,"goalUnderfundedMinor":0
					}]
				})),
			],
		);
		tokio::task::LocalSet::new()
			.run_until(async move {
				let session =
					session::Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
				session.sign_in(
					serde_json::from_value(
						serde_json::json!({"authStrategy":"jwt","token":"token","authUserId":"user","scopeNames":[]}),
					)
					.unwrap(),
				);
				let owner = Owner::new();
				let state = owner.with(ScreenState::new);
				let route = crate::routes::Route::Plan(Plan { f: Some("over".into()), ..Plan::new("id") });
				let navigation = Navigation::new(route.clone());
				let mut tester = WidgetTester::new(
					move || {
						owner.with(|| {
							state.provide();
							session::install(Ok(session.clone()));
							state.build(|| crate::navigation::render(&navigation))
						})
					},
					1280.0,
					2000.0,
				)
				.unwrap();
				wait_for(&mut tester, "Rent for the flat on the high street").await;
				// Only the overspent rent is listed, but the group still adds
				// up its whole month: £394.00 left in food, £50.00 over on rent.
				assert!(tester.find(&Finder::text("Groceries and household supplies")).is_err());
				tester.find(&Finder::text("£344.00")).unwrap();
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_320_point_phone_keeps_plan_on_screen_with_one_line_month_header() {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/", listener.local_addr().unwrap());
		serve_json(
			listener,
			vec![
				opened("The Fixture household budget", serde_json::json!({
					"entityId": "id", "month": 202609, "currencyCode": "GBP",
					"categories": [{"id":"c","entityId":"id","name":"Essentials","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"}],
					"summary": {"month":202609,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":209_877,"availableMinor":0},
					"envelopes": [{
						"envelope": {"id":"food","entityId":"id","categoryId":"c","name":"Groceries and household supplies","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"},
						"carryoverMinor":0,"allocatedMinor":0,"activityMinor":-600,"availableMinor":39_400,"goalUnderfundedMinor":0
					}, {
						"envelope": {"id":"rent","entityId":"id","categoryId":"c","name":"Rent for the flat on the high street","sortOrder":1,"isHidden":false,"createdAt":"now","updatedAt":"now"},
						"carryoverMinor":0,"allocatedMinor":125_000,"activityMinor":-125_000,"availableMinor":0,"goalUnderfundedMinor":0
					}]
				})),
			],
		);
		tokio::task::LocalSet::new()
			.run_until(async move {
				let session =
					session::Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
				session.sign_in(
					serde_json::from_value(
						serde_json::json!({"authStrategy":"jwt","token":"token","authUserId":"user","scopeNames":[]}),
					)
					.unwrap(),
				);
				let owner = Owner::new();
				let state = owner.with(ScreenState::new);
				let route = crate::routes::Route::Plan(Plan::new("id"));
				let navigation = Navigation::new(route.clone());
				let mut tester = WidgetTester::new(
					move || {
						owner.with(|| {
							state.provide();
							session::install(Ok(session.clone()));
							state.build(|| crate::navigation::render(&navigation))
						})
					},
					320.0,
					568.0,
				)
				.unwrap();
				wait_for(&mut tester, "Groceries and household supplies").await;
				for width in [320.0, 360.0, 390.0, 430.0] {
					tester.resize(width, 2000.0).unwrap();

					// The first row's parts: Groceries comes before Rent.
					let frame = |id: &str| tester.find_all(&Finder::test_id(id))[0].frame;
					let row = frame("plan-row-food");
					let heading = frame("plan-phone-row-heading");
					let marker = frame("plan-phone-available");
					assert!(
						marker.y >= row.y && marker.y + marker.height <= row.y + row.height + 0.5,
						"{width}"
					);
					assert!(
						marker.x >= row.x && marker.x + marker.width <= row.x + row.width + 0.5,
						"{width}"
					);
					assert!(
						(marker.y + marker.height / 2.0 - heading.y - heading.height / 2.0).abs()
							<= 0.5,
						"{width}"
					);
				}
				// A paid bill takes one line: "Paid" beside its name, and no
				// bar under it.
				for width in [320.0, 430.0] {
					tester.resize(width, 2000.0).unwrap();
					let row = tester.get(&Finder::test_id("plan-row-rent")).unwrap().frame;
					let paid = tester.get(&Finder::test_id("plan-phone-paid")).unwrap().frame;
					assert!(paid.x + paid.width <= row.x + row.width + 0.5, "{width}");
					assert!(row.height <= 64.0, "a paid row is {} tall at {width}", row.height);
				}
				tester.resize(320.0, 2000.0).unwrap();

				let (right, name) = widest_right_edge(&tester);
				assert!(
					right <= 320.5,
					"{name:?} runs to {right} on a 320-point screen"
				);

				let header: Vec<_> = ["Previous month", "Jump to month", "Next month"]
					.into_iter()
					.map(|label| {
						tester
							.find(&Finder::aria_role(Role::Button, label))
							.unwrap()
							.frame
					})
					.collect();
				let middle = header[1].y + header[1].height / 2.0;
				for frame in &header {
					let offset = frame.y + frame.height / 2.0 - middle;
					assert!(
						offset.abs() < 1.0,
						"the month and its steppers share one line: {header:?}"
					);
				}
				assert!(header[0].width >= 44.0 && header[2].width >= 44.0);
				let title = tester
					.find(&Finder::aria_role(Role::Heading, "September 2026"))
					.unwrap()
					.frame;
				assert!(title.height < 48.0, "the month fits on one line: {title:?}");
				let menu = tester
					.get(&Finder::aria_role(
						Role::Button,
						"More actions for Groceries and household supplies",
					))
					.unwrap()
					.frame;
				assert!(menu.x >= 0.0 && menu.x + menu.width <= 320.5);
			})
			.await;
	}

	/// A household month with long names, dated and undated targets, an
	/// overspent category and no target at all.
	fn household_month() -> serde_json::Value {
		let envelope = |id: &str,
		                group: &str,
		                name: &str,
		                order: i64,
		                allocated: i64,
		                activity: i64,
		                goal: Option<(i64, Option<&str>)>| {
			let available = allocated + activity;
			let underfunded = goal.map_or(0, |(amount, _)| (amount - allocated).max(0));
			serde_json::json!({
				"envelope": {"id":id,"entityId":"id","categoryId":group,"name":name,"sortOrder":order,"isHidden":false,"createdAt":"now","updatedAt":"now"},
				"carryoverMinor":0,"allocatedMinor":allocated,"activityMinor":activity,"availableMinor":available,
				"goalUnderfundedMinor":underfunded,
				"goal": goal.map(|(amount, date)| serde_json::json!({"id":id,"entityId":"id","envelopeId":id,"kind":"targetByDate","amountMinor":amount,"targetDate":date,"createdAt":"now","updatedAt":"now"})),
			})
		};
		serde_json::json!({
			"entityId": "id", "month": 202612, "currencyCode": "GBP",
			"categories": [
				{"id":"bills","entityId":"id","name":"Bills","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"},
				{"id":"everyday","entityId":"id","name":"Everyday","sortOrder":1,"isHidden":false,"createdAt":"now","updatedAt":"now"}
			],
			"summary": {"month":202612,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":125_700,"availableMinor":0},
			"envelopes": [
				envelope("rent", "bills", "🏠 Rent", 0, 90_000, 0, Some((90_000, None))),
				envelope("power", "bills", "Electricity", 1, 3_000, 0, Some((6_500, None))),
				envelope("insurance", "bills", "Annual insurance", 2, 0, 0, Some((100_000, Some("2026-12-24T00:00:00.000Z")))),
				envelope("council", "bills", "Council tax", 3, 15_200, 0, Some((15_200, None))),
				envelope("eating", "everyday", "Eating out", 4, 6_000, -8_650, Some((6_000, None))),
				envelope("rainy", "everyday", "Rainy day fund", 5, 25_000, -1_234_567, None),
			]
		})
	}

	/// The table keeps its category and target columns at their minimums
	/// and nothing in a row wraps, at every desktop and tablet width, with
	/// the inspector docked where the width model docks it.
	#[tokio::test(flavor = "current_thread")]
	async fn plan_table_keeps_its_columns_at_every_tablet_and_desktop_width() {
		use crate::components::widths;
		use crate::components::widths::testing::nodes;

		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/", listener.local_addr().unwrap());
		serve_json(
			listener,
			vec![
				opened("Plan QA household", household_month()),
			],
		);
		tokio::task::LocalSet::new()
			.run_until(async move {
				let session =
					session::Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
				session.sign_in(
					serde_json::from_value(
						serde_json::json!({"authStrategy":"jwt","token":"token","authUserId":"user","scopeNames":[]}),
					)
					.unwrap(),
				);
				let owner = Owner::new();
				let state = owner.with(ScreenState::new);
				let navigation = Navigation::new(crate::routes::Route::Plan(Plan::new("id")));
				let mut tester = WidgetTester::new(
					move || {
						owner.with(|| {
							state.provide();
							session::install(Ok(session.clone()));
							state.build(|| crate::navigation::render(&navigation))
						})
					},
					390.0,
					844.0,
				)
				.unwrap();
				wait_for(&mut tester, "Annual insurance").await;
				for width in [
					1024.0, 1112.0, 1210.0, 1280.0, 1366.0, 1440.0, 1600.0, 1920.0_f32,
				] {
					crate::navigation::TEST_WIDTH.set(width);
					tester.resize(width, 900.0).unwrap();
					tester.pump();
					let layout = widths::Layout::at(width.into(), true);
					let present = |id: &str| !nodes(&tester, id).is_empty();
					assert_eq!(present("plan-inspector"), layout.docked, "{width}");
					assert_eq!(
						present("budget-sidebar"),
						layout.navigation == widths::Navigation::Sidebar,
						"{width}"
					);
					assert_eq!(
						present("budget-rail"),
						layout.navigation == widths::Navigation::Rail,
						"{width}"
					);
					let names = nodes(&tester, "plan-cell-name");
					let targets = nodes(&tester, "plan-cell-target");
					assert_eq!(names.len(), 6, "{width}");
					for (_, cell, _) in &names {
						assert!(cell.size.width >= 192.0, "{width}: category {cell:?}");
					}
					for (_, cell, _) in &targets {
						// Room for a bar and all of the words, which keep to
						// one line below. The money columns take the rest of
						// what was 240 when an amount asks for it.
						assert!(cell.size.width >= 224.0, "{width}: target {cell:?}");
					}
					for (id, row, texts) in nodes(&tester, "plan-row-") {
						assert!(
							row.x + row.size.width <= width + 0.5,
							"{width}: {id} {row:?}"
						);
						for text in texts {
							assert!(!text.wraps(), "{width}: {id} wraps {text:?}");
						}
					}
					assert_rows_are_one_tab_stop(&tester, width);
					// The banner stays put while the table and its headings
					// move in the page's scroller, which has the rest of the
					// column.
					assert!(!scrolls_with_the_page(&tester, "plan-banner"), "{width}");
					assert!(scrolls_with_the_page(&tester, "plan-columns"), "{width}");
					assert!(scrolls_with_the_page(&tester, "plan-row-rainy"), "{width}");
				}
				// Right from a row's name reaches its assigned figure.
				let name = Finder::test_id("plan-category-rent");
				let rent = tester.find(&name).unwrap();
				assert_eq!(rent.props.aria().tab_index, Some(0));
				tester
					.press_key(&name, leptoskit::native::KeyPress::new("ArrowRight"))
					.unwrap();
				let assigned = tester
					.find(&Finder::aria_role(
						Role::Button,
						"Assigned £900.00 to 🏠 Rent. Press to change.",
					))
					.unwrap();
				assert_eq!(assigned.props.aria().tab_index, Some(-1));
				assert!(
					assigned.props.focus_request.is_some(),
					"{:?}",
					assigned.props
				);
			})
			.await;
	}

	/// A budget on its first payday: ten categories in three groups, pay in
	/// and nothing spent, so the coach shows with a step already done.
	fn first_payday_month() -> serde_json::Value {
		let groups = [
			("bills", "Bills", &["Rent", "Energy", "Water", "Council tax"][..]),
			("everyday", "Everyday", &["Groceries", "Transport", "Eating out"][..]),
			("later", "For later", &["Holidays", "Gifts", "Rainy day"][..]),
		];
		let mut envelopes = Vec::new();
		for (group, _, names) in groups {
			for name in names {
				let id = format!("c{}", envelopes.len());
				envelopes.push(serde_json::json!({
					"envelope": {"id":id,"entityId":"id","categoryId":group,"name":name,"sortOrder":envelopes.len(),"isHidden":false,"createdAt":"now","updatedAt":"now"},
					"carryoverMinor":0,"allocatedMinor":0,"activityMinor":0,"availableMinor":0,"goalUnderfundedMinor":0,
				}));
			}
		}
		serde_json::json!({
			"entityId": "id", "month": 202612, "currencyCode": "GBP",
			"categories": groups.map(|(id, name, _)| serde_json::json!({"id":id,"entityId":"id","name":name,"sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"})),
			"summary": {"month":202612,"incomeMinor":240_000,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":240_000,"availableMinor":0},
			"envelopes": envelopes,
		})
	}

	/// The Plan as the app draws it for `month`, once `shown` is on screen.
	async fn open_month(month: serde_json::Value, shown: &str) -> WidgetTester {
		crate::navigation::TEST_WIDTH.set(390.0);
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/", listener.local_addr().unwrap());
		serve_json(listener, vec![opened("Plan QA", month)]);
		let session =
			session::Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
		session.sign_in(
			serde_json::from_value(
				serde_json::json!({"authStrategy":"jwt","token":"token","authUserId":"user","scopeNames":[]}),
			)
			.unwrap(),
		);
		let owner = Owner::new();
		let state = owner.with(ScreenState::new);
		let navigation = Navigation::new(crate::routes::Route::Plan(Plan::new("id")));
		let mut tester = WidgetTester::new(
			move || {
				owner.with(|| {
					state.provide();
					session::install(Ok(session.clone()));
					state.build(|| crate::navigation::render(&navigation))
				})
			},
			390.0,
			844.0,
		)
		.unwrap();
		wait_for(&mut tester, shown).await;
		tester
	}

	/// Larger text wraps or takes another line on the Plan of `month`.
	async fn holds_larger_text(page: &str, month: serde_json::Value, shown: &str) {
		tokio::task::LocalSet::new()
			.run_until(async move {
				let mut tester = open_month(month, shown).await;
				crate::test_api::assert_words_fit(&mut tester, page);
			})
			.await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn the_plan_holds_larger_text() {
		holds_larger_text("Plan", household_month(), "Annual insurance").await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn a_plan_with_every_pound_given_a_job_holds_larger_text() {
		let mut month = household_month();
		month["summary"]["readyToAssignMinor"] = 0.into();
		holds_larger_text("Given a job", month, "Every pound has a job.").await;
	}

	#[tokio::test(flavor = "current_thread")]
	async fn the_plan_of_a_first_payday_holds_larger_text() {
		holds_larger_text("First payday", first_payday_month(), "Your first payday").await;
	}

	/// The left and right edges of everything drawn inside each node named
	/// `test_id`, down the page: `texts` keeps to the words.
	fn drawn_edges(tester: &WidgetTester, test_id: &str, texts: bool) -> Vec<(f32, f32)> {
		let surface = tester.surface();
		let mut found = Vec::<(f32, f32)>::new();
		let mut pending = vec![(surface.root().unwrap(), 0.0_f32, None::<usize>)];
		while let Some((id, parent, inside)) = pending.pop() {
			let layout = surface.layout(id);
			let (Some(frame), false) = (
				surface.frame(id),
				layout.width <= 0.0 || surface.props(id).hidden == Some(true),
			) else {
				continue;
			};
			let left = parent + frame.x;
			let inside = if surface.props(id).test_id() == Some(test_id) {
				found.push((f32::INFINITY, f32::NEG_INFINITY));
				Some(found.len() - 1)
			} else {
				if let Some(edges) = inside.map(|index| &mut found[index])
					&& (!texts || surface.kind(id) == NativeKind::Text)
				{
					*edges = (edges.0.min(left), edges.1.max(left + frame.width));
				}
				inside
			};
			pending.extend(surface.children(id).iter().rev().map(|child| (*child, left, inside)));
		}
		found
	}

	/// The highlight behind an available amount, its ink included, stays
	/// clear of the activity beside it at every table width, whatever the
	/// amount and currency, and the columns line up down the page.
	#[tokio::test(flavor = "current_thread")]
	async fn an_available_highlight_never_reaches_the_activity_beside_it() {
		for (currency, available, activity) in [
			("GBP", 0_i64, 0_i64),
			("GBP", 100_000, 0),
			("GBP", 100_000, -12_345),
			("GBP", 1_234_567_890, -1_234_567_890),
			("GBP", -1_234_567_890, -1_234_567_890),
			("CHF", 1_234_567_890, 1_234_567_890),
			("AED", -1_234_567_890, -1_234_567_890),
		] {
			let mut month = household_month();
			month["currencyCode"] = currency.into();
			let rent = &mut month["envelopes"][0];
			rent["availableMinor"] = available.into();
			rent["activityMinor"] = activity.into();
			rent["allocatedMinor"] = (available - activity).into();
			rent["goalUnderfundedMinor"] = 25_000.into();
			tokio::task::LocalSet::new()
				.run_until(async move {
					let mut tester = open_month(month, "Annual insurance").await;
					for width in [900.0, 1024.0, 1280.0, 1440.0, 1600.0, 1920.0_f32] {
						crate::navigation::TEST_WIDTH.set(width);
						tester.resize(width, 900.0).unwrap();
						tester.pump();
						let case = format!("{currency} {available} at {width}");
						let highlights = drawn_edges(&tester, "plan-cell-available", false);
						let figures = drawn_edges(&tester, "plan-cell-activity", true);
						assert_eq!((highlights.len(), figures.len()), (6, 6), "{case}");
						for (highlight, figure) in highlights.iter().zip(&figures) {
							assert!(
								highlight.0 >= figure.1 + 6.0,
								"{case}: highlight {highlight:?} reaches activity {figure:?}"
							);
							// The tester gives every character 8 units, commas
							// and dots too, where the figure face draws them
							// at little over half a digit. A long amount
							// measures wider here than the column sized for
							// what is drawn, and widens its own cell by up to
							// 2. In a browser the edges are the same.
							assert!((figure.1 - figures[0].1).abs() < 2.5, "{case}: {figures:?}");
							assert!((highlight.1 - highlights[0].1).abs() < 0.5, "{case}: {highlights:?}");
						}
						let table = crate::components::widths::testing::nodes(&tester, "plan-list");
						let right = table[0].1.x + table[0].1.size.width;
						assert!(highlights[0].1 <= right, "{case}: {highlights:?} past {right}");
					}
					// Text a person made larger widens its own cell.
					tester.set_text_scale(1.6);
					tester.pump();
					let highlights = drawn_edges(&tester, "plan-cell-available", false);
					let figures = drawn_edges(&tester, "plan-cell-activity", true);
					for (highlight, figure) in highlights.iter().zip(&figures) {
						assert!(
							highlight.0 >= figure.1 + 6.0,
							"{currency} {available}, larger text: {highlight:?} reaches {figure:?}"
						);
					}
				})
				.await;
		}
	}

	/// The columns hold still while an amount is typed.
	#[tokio::test(flavor = "current_thread")]
	async fn the_columns_hold_still_while_an_amount_is_typed() {
		tokio::task::LocalSet::new()
			.run_until(async move {
				let mut tester = open_month(household_month(), "Annual insurance").await;
				crate::navigation::TEST_WIDTH.set(1440.0);
				tester.resize(1440.0, 900.0).unwrap();
				tester.pump();
				let before = drawn_edges(&tester, "plan-cell-activity", true);
				tester
					.tap(&Finder::aria_role(
						Role::Button,
						"Assigned £900.00 to 🏠 Rent. Press to change.",
					))
					.unwrap();
				let editor = Finder::test_id("plan-assigned-editor");
				for typed in ["", "1", "12345678.90"] {
					tester.enter_text(&editor, typed).unwrap();
					assert_eq!(drawn_edges(&tester, "plan-cell-activity", true), before, "{typed}");
				}
			})
			.await;
	}

	/// The month and its banner stay above one scroller that moves the tips
	/// and the table together, down to the last category. In a short window
	/// everything is in the scroller.
	#[tokio::test(flavor = "current_thread")]
	async fn the_plan_scrolls_as_one_page_under_its_banner() {
		tokio::task::LocalSet::new()
			.run_until(async move {
				let mut tester = open_month(first_payday_month(), "Your first payday").await;

				for (width, height) in [
					(1440.0_f32, 700.0_f32),
					(1440.0, 900.0),
					(1024.0, 768.0),
					(390.0, 844.0),
					(1440.0, 500.0),
					(844.0, 390.0),
				] {
					crate::navigation::TEST_WIDTH.set(width);
					crate::navigation::TEST_HEIGHT.set(height);
					tester.resize(width, height).unwrap();
					tester.pump();
					let size = format!("{width}x{height}");
					// Rows past the fold count too, where they are before
					// anyone scrolls.
					let frame = |id: &str| {
						crate::components::widths::testing::nodes(&tester, id)
							.into_iter()
							.find(|(found, ..)| found == id)
							.unwrap_or_else(|| panic!("{size}: missing {id}"))
							.1
					};
					let bottom = |id: &str| frame(id).y + frame(id).size.height;
					let page = tester.find(&Finder::test_id("plan-scroll")).unwrap();
					assert_eq!(page.kind, NativeKind::ScrollView, "{size}");
					let page = page.frame;

					let moves = |id: &str| scrolls_with_the_page(&tester, id);
					for id in ["plan-depth-line", "plan-first-payday", "plan-columns", "plan-row-c0", "plan-row-c9"] {
						assert!(moves(id), "{size}: {id} scrolls with the page");
					}
					let short = height < 600.0;
					for id in ["plan-month-title", "plan-banner"] {
						assert_eq!(moves(id), short, "{size}: {id}");
					}
					if short {
						assert!((page.y - frame("plan-content").y).abs() < 0.5, "{size}");
					} else {
						assert!((page.y - bottom("plan-top")).abs() < 0.5, "{size}");
						assert!(bottom("plan-banner") <= page.y, "{size}");
					}
					// The scroller has the whole of the rest of the column.
					assert!(
						(page.y + page.height - bottom("plan-content")).abs() < 0.5,
						"{size}: {page:?}"
					);
					assert!(page.height >= height * 0.4, "{size}: {page:?}");

					// Scrolled to its end, the page shows its last category
					// whole.
					let surface = tester.surface();
					let scroller = node(&tester, "plan-scroll").unwrap();
					let content: f32 = surface
						.children(scroller)
						.iter()
						.map(|id| surface.frame(*id).unwrap())
						.map(|frame| frame.y + frame.height)
						.fold(0.0, f32::max);
					let furthest = (content - page.height).max(0.0);
					assert!(height > 768.0 || furthest > 0.0, "{size}: nothing to scroll");
					assert!(bottom("plan-row-c9") - furthest <= page.y + page.height, "{size}");
					assert!(frame("plan-row-c9").size.height >= 37.0, "{size}: rows keep their height");

					// The headings stick for as long as the table is on
					// screen: the table holds every row with them, and
					// nothing between them and the scroller clips.
					let columns = node(&tester, "plan-columns").unwrap();
					let table = surface.parent(columns).unwrap();
					assert_eq!(surface.props(table).aria().role, Some(Role::Table), "{size}");
					let mut above = Some(table);
					while let Some(id) = above.filter(|id| *id != scroller) {
						assert_ne!(surface.kind(id), NativeKind::ScrollView, "{size}");
						assert_ne!(surface.props(id).clip, Some(true), "{size}");
						above = surface.parent(id);
					}
					if width >= 900.0 {
						assert!(frame("plan-columns").size.height <= 40.0, "{size}: the focus margin");
						assert!(bottom("plan-columns") <= frame("plan-row-c0").y, "{size}");
					}
				}
			})
			.await;
	}

	/// Each table row is one tab stop: its other controls are reached with
	/// the arrow keys, so Tab moves from row to row.
	fn assert_rows_are_one_tab_stop(tester: &WidgetTester, width: f32) {
		let surface = tester.surface();
		let shown = |id| {
			let layout = surface.layout(id);
			layout.width > 0.0 && layout.height > 0.0 && surface.props(id).hidden != Some(true)
		};
		let mut pending: Vec<_> = surface.root().into_iter().collect();
		while let Some(id) = pending.pop() {
			if !shown(id) {
				continue;
			}
			if surface.props(id).aria().role != Some(Role::Row) {
				pending.extend(surface.children(id).iter().copied());
				continue;
			}
			let mut stops = Vec::new();
			let mut inside: Vec<_> = surface.children(id).to_vec();
			while let Some(child) = inside.pop() {
				if !shown(child) {
					continue;
				}
				let props = surface.props(child);
				let focusable = matches!(
					surface.kind(child),
					NativeKind::Pressable | NativeKind::TextInput
				) && props.enabled != Some(false);
				if focusable && props.aria().tab_index != Some(-1) {
					stops.push(props.accessibility_label.clone());
				}
				inside.extend(surface.children(child).iter().copied());
			}
			assert!(stops.len() <= 1, "{width}: a row has tab stops {stops:?}");
		}
	}

	/// Every Plan sheet takes the form the width gives it, drawn by the
	/// browser or in the app: below 900 points a bottom sheet, centred and no
	/// wider than 35rem, as tall as its content up to the screen less a strip
	/// at the top; from 900 a full-height right sheet. Its header stays at
	/// the top, its body scrolls, and its primary action is pinned to its
	/// bottom edge. Back closes it first.
	#[tokio::test(flavor = "current_thread")]
	async fn plan_sheets_take_their_form_and_pin_their_action_at_every_width() {
		use crate::components::ledger_layout::IN_APP_SHEETS;
		use crate::components::widths::testing::Placed;
		use crate::components::widths::testing::nodes;

		for in_app in [false, true] {
			IN_APP_SHEETS.set(in_app);
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/", listener.local_addr().unwrap());
			serve_json(
				listener,
				vec![
					opened("Plan QA household", household_month()),
				],
			);
			tokio::task::LocalSet::new()
				.run_until(async move {
					let session =
						session::Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
					session.sign_in(
						serde_json::from_value(
							serde_json::json!({"authStrategy":"jwt","token":"token","authUserId":"user","scopeNames":[]}),
						)
						.unwrap(),
					);
					let owner = Owner::new();
					let state = owner.with(ScreenState::new);
					let navigation = Navigation::new(crate::routes::Route::Plan(Plan::new("id")));
					let render = navigation.clone();
					crate::navigation::TEST_WIDTH.set(390.0);
					let mut tester = WidgetTester::new(
						move || {
							owner.with(|| {
								state.provide();
								session::install(Ok(session.clone()));
								state.build(|| crate::navigation::render(&render))
							})
						},
						390.0,
						844.0,
					)
					.unwrap();
					wait_for(&mut tester, "Annual insurance").await;
					let find = |tester: &WidgetTester, id: &str| -> Option<Placed> {
						nodes(tester, id)
							.into_iter()
							.find(|(found, ..)| found == id)
							.map(|(_, placed, _)| placed)
					};
					for (width, height) in [
						(390.0_f32, 844.0_f32),
						(390.0, 420.0),
						(834.0, 1194.0),
						(1210.0, 834.0),
					] {
						crate::navigation::TEST_WIDTH.set(width);
						tester.resize(width, height).unwrap();
						for (sheet, cat) in [(Some("fill"), None), (None, Some("power"))] {
							navigation.replace(Plan {
								sheet: sheet.map(str::to_owned),
								cat: cat.map(str::to_owned),
								..Plan::new("id")
							});
							tester.pump();
							let case = format!("{in_app} {width}x{height} {sheet:?} {cat:?}");
							let panel = find(&tester, "plan-sheet-panel")
								.unwrap_or_else(|| panic!("{case}: no sheet"));
							let bottom = panel.y + panel.size.height;
							if width < 900.0 {
								let expected = width.min(560.0);
								assert_eq!(panel.size.width, expected, "{case}: {panel:?}");
								assert!(
									(panel.x - (width - expected) / 2.0).abs() < 0.5,
									"{case}: centred {panel:?}"
								);
								assert!((bottom - height).abs() < 0.5, "{case}: {panel:?}");
								assert!(panel.y >= 40.0 - 0.5, "{case}: top strip {panel:?}");
							} else {
								// A fitted sheet is a card in the middle, as tall as
								// its content.
								assert_eq!(panel.size.width, 480.0, "{case}: {panel:?}");
								assert!(
									(panel.x - (width - 480.0) / 2.0).abs() < 0.5,
									"{case}: centred {panel:?}"
								);
								assert!(panel.y > 0.0 && bottom < height, "{case}: {panel:?}");
							}
							if sheet == Some("fill") {
								// The action is pinned to the sheet's bottom edge.
								let footer = find(&tester, "sheet-footer")
									.unwrap_or_else(|| panic!("{case}: no footer"));
								assert!(
									(footer.y + footer.size.height - bottom).abs() < 0.5,
									"{case}: {footer:?} {panel:?}"
								);
								crate::components::calm::assert_disabled_controls_say_why(&tester);
								let action = tester.get(&Finder::aria_role(Role::Button, "Fill 2 categories · £1,035.00"))
									.unwrap_or_else(|error| panic!("{case}: {error:?}"));
								assert!(action.frame.y + action.frame.height <= height + 0.5, "{case}: Fill off screen");
								if width < 900.0 && height > 600.0 {
									// A short preview leaves the page showing above it.
									assert!(panel.size.height < height / 2.0, "{case}: {panel:?}");
								}
							}
							tester.get(&Finder::aria_role(Role::Button, if sheet.is_some() { "Close Fill" } else { "Close category" }))
								.unwrap_or_else(|error| panic!("{case}: {error:?}"));
							if in_app {
								// The sheet covers the shell's header and tab bar.
								let dialog = find(&tester, "plan-sheet").unwrap();
								assert_eq!((dialog.y, dialog.size.height, dialog.size.width), (0.0, height, width), "{case}");
							}
							assert!(crate::navigation::handle_system_back(), "{case}");
							tester.pump();
							assert!(find(&tester, "plan-sheet-panel").is_none(), "{case}: still open");
						}
					}
				})
				.await;
		}
		IN_APP_SHEETS.set(false);
		crate::navigation::TEST_WIDTH.set(390.0);
	}

	fn month_with_ready(ready: i64) -> BudgetMonth {
		serde_json::from_value(serde_json::json!({
				"entityId": "entity", "month": 202612, "currencyCode": "GBP", "categories": [],
				"summary": {"month":202612,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,
					"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,
					"assignedInFutureMinor":0,"readyToAssignMinor":ready,"availableMinor":0},
				"envelopes": []
		}))
		.unwrap()
	}

	#[test]
	fn phone_banner_actions_always_follow_the_full_width_headline() {
		let plan = month_with_ready(125_700);
		let mut tester = WidgetTester::new(
			move || {
				banner_panel(
					&plan,
					"Ready to assign. Give every pound a job.".into(),
					false,
					[
						banner_action("Drag onto a category", || {}),
						banner_action("Fill what's needed", || {}),
					],
					[("Assigned", 0), ("Activity", 0), ("Still needed", 0)],
				)
			},
			390.0,
			844.0,
		)
		.unwrap();
		for width in [320.0, 360.0, 390.0, 430.0] {
			tester.resize(width, 844.0).unwrap();
			let amount = tester.get_by_text("£1,257.00").unwrap().frame;
			let sentence = tester
				.get_by_text("Ready to assign. Give every pound a job.")
				.unwrap()
				.frame;
			assert!(amount.y + amount.height <= sentence.y + 0.5, "{width}");
			for label in ["Drag onto a category", "Fill what's needed"] {
				let action = tester
					.get(&Finder::aria_role(Role::Button, label))
					.unwrap()
					.frame;
				assert!(
					action.y >= sentence.y + sentence.height - 0.5,
					"{width} {label}"
				);
				assert!(
					action.y >= amount.y + amount.height - 0.5,
					"{width} {label}"
				);
				assert!(action.x >= 0.0 && action.x + action.width <= width + 0.5);
			}
		}
	}

	#[test]
	fn an_empty_budget_is_not_told_its_targets_are_funded() {
		assert_eq!(
			super::banner_explanation(&month_with_ready(0), Some(202612), 0),
			"Nothing has come in yet. Record your pay to give it jobs."
		);
		assert_eq!(
			super::banner_explanation(&month_with_ready(5_000), Some(202612), 0),
			"Ready to assign. Give every pound a job."
		);
	}

	#[test]
	fn ready_to_assign_sits_on_the_marker_of_its_state() {
		for (ready, figure, state, finished, phrase) in [
			(
				209_877,
				"£2,098.77",
				"money-funded",
				false,
				"£2,098.77 ready to assign",
			),
			(
				-4_000,
				"-£40.00",
				"money-overspent",
				false,
				"minus £40.00: you have assigned £40.00 more than you have",
			),
			(
				0,
				"£0.00",
				"money-nothing-left",
				true,
				"£0.00. Every pound has a job.",
			),
		] {
			let plan = month_with_ready(ready);
			let tester = WidgetTester::new(move || ready_to_assign(&plan), 390.0, 844.0).unwrap();
			let marker = tester.find(&Finder::test_id(state)).unwrap().frame;
			let amount = tester.get_by_text(figure).unwrap().frame;
			assert!(
				amount.y >= marker.y && amount.y + amount.height <= marker.y + marker.height + 0.5,
				"{figure} on {state}"
			);
			tester.get(&Finder::aria_role(Role::Group, phrase)).unwrap();
			assert_eq!(
				tester
					.query_by_text("Every pound has a job.")
					.unwrap()
					.is_some(),
				finished,
				"{figure}"
			);
		}
	}

	#[test]
	fn month_selection_accepts_compact_input_and_crosses_year_boundaries() {
		assert_eq!(parse_month(" 202612 "), Some(202612));
		assert_eq!(parse_month("2026-12"), Some(202612));
		assert_eq!(parse_month("2026-1"), None);
		assert_eq!(parse_month("2026-00"), None);
		assert_eq!(parse_month("0999-12"), None);
		assert_eq!(adjacent(202612, 1), Some(202701));
		assert_eq!(adjacent(202701, -1), Some(202612));
		assert_eq!(adjacent(100001, -1), None);
		assert_eq!(adjacent(999912, 1), None);
	}
}
