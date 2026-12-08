//! Imagine: try on a different future ("What if I earned a million?",
//! "What if I built my own house?") and see the tax, the whole month and
//! the years ahead it would mean, next to today.
//!
//! Every figure is the server's arithmetic. Tax is an estimate with its
//! assumptions, and pay and cost figures are references with their
//! sources. Nothing here is advice; the screen says so.

use std::collections::BTreeMap;

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::parse_minor_units;
use openbudget_serverpod_client::BigCostOutcomeView;
use openbudget_serverpod_client::GoalPlanRequest;
use openbudget_serverpod_client::ImagineChangeKind;
use openbudget_serverpod_client::ImagineIdeaView;
use openbudget_serverpod_client::ImagineInputView;
use openbudget_serverpod_client::ImagineRequest;
use openbudget_serverpod_client::ImagineSourceView;
use openbudget_serverpod_client::ImagineStartView;
use openbudget_serverpod_client::ImaginedChangeInput;
use openbudget_serverpod_client::ImaginedFutureView;
use openbudget_serverpod_client::ImaginedScenario;
use openbudget_serverpod_client::LifeGoalKind;
use openbudget_serverpod_client::TakeHomeView;

use super::index::More;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::charts::LineChart;
use crate::components::charts::Series;
use crate::components::charts::Stroke;
use crate::components::entry_form;
use crate::components::sketch::SketchButton;
use crate::receipt_entry::open_link;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

#[derive(Route, Clone, Debug, PartialEq, Default)]
pub struct Imagine {
	pub entity_id: String,
	/// An idea to open at, by id: `million`, `buildHouse`.
	pub idea: Option<String>,
}

impl Imagine {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			idea: None,
		}
	}
}

/// The words every imagined future carries: an estimate, not advice.
pub(crate) const GUIDANCE: &str = "An estimate to imagine with, not advice. Tax uses this year's published rules for one earner, and pay and cost figures are published references. None of it is a recommendation of a job, product or investment.";

/// The id of "Build your own": no idea, only the changes added by hand.
const OWN: &str = "own";

#[derive(Clone, Debug, Default, PartialEq)]
enum Run {
	#[default]
	Idle,
	Pending,
	Failed,
}

/// The kinds of change that can be added by hand, in the order offered.
const ADDABLE: [(ImagineChangeKind, &str, &str); 5] = [
	(
		ImagineChangeKind::Salary,
		"Different pay",
		"A new pay a year, before tax",
	),
	(
		ImagineChangeKind::ExtraIncome,
		"Something on the side",
		"Extra a month, before tax",
	),
	(
		ImagineChangeKind::NewCost,
		"A new monthly cost",
		"Such as a bigger home or a car",
	),
	(
		ImagineChangeKind::Lifestyle,
		"Spend more or less on wants",
		"A percentage of eating out, holidays and the like",
	),
	(
		ImagineChangeKind::BigCost,
		"A big dream to pay for",
		"Something to afford once, within some years",
	),
];

#[derive(Clone, Debug, Default, PartialEq)]
struct Draft {
	kind: Option<ImagineChangeKind>,
	label: String,
	figure: String,
	years: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Form {
	/// Typed answers by input id; a choice holds its index.
	answers: BTreeMap<String, String>,
	/// Today's pay a year before tax, when the person gives it.
	gross: String,
	years: String,
	/// Changes added by hand, on top of the idea's.
	extra: Vec<ImaginedChangeInput>,
	draft: Draft,
}

#[derive(Clone, Default)]
struct State {
	start: Option<ImagineStartView>,
	start_failed: bool,
	kept: Vec<ImaginedScenario>,
	kept_loaded: bool,
	/// An idea id, or [`OWN`].
	picked: Option<String>,
	form: Form,
	problem: Option<String>,
	run: Run,
	future: Option<ImaginedFutureView>,
	/// The request [`State::future`] was made from.
	asked: Option<ImagineRequest>,
	/// The kept future that is open, so keeping again changes it.
	kept_id: Option<String>,
	saving: bool,
	note: Option<String>,
}

#[derive(Clone)]
struct Screen {
	route: Imagine,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	state: RwSignal<State>,
	currency: String,
}

impl Screen {
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& matches!(
				self.navigation.current(),
				AppRoute::Imagine(route) if route.entity_id == self.route.entity_id
			) && self.state.try_with_untracked(|_| ()).is_some()
	}

	fn decimals(&self) -> u8 {
		currency_decimals_for_code(&self.currency)
	}

	fn money(&self, minor: i64) -> String {
		format_minor_for_code(minor, &self.currency)
	}

	fn load(&self) {
		if !self.active() {
			return;
		}
		self.state.update(|state| state.start_failed = false);
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let start = screen
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					async move { client.imagine_start(&token, &entity_id).await }
				})
				.await;
			let kept = screen
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					async move { client.list_imagined(&token, &entity_id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				match start {
					Ok(start) => {
						if state.picked.is_none()
							&& let Some(idea) = screen
								.route
								.idea
								.as_deref()
								.and_then(|id| start.ideas.iter().find(|idea| idea.id == id))
						{
							pick(state, Some(idea));
						}
						state.start = Some(start);
					}
					Err(_) => state.start_failed = true,
				}
				if let Ok(kept) = kept {
					state.kept = kept;
					state.kept_loaded = true;
				}
			});
		});
	}

	fn imagine(&self) {
		if !self.active() {
			return;
		}
		let (request, pending) = self.state.with_untracked(|state| {
			let idea = state.start.as_ref().and_then(|start| {
				start
					.ideas
					.iter()
					.find(|idea| Some(&idea.id) == state.picked.as_ref())
			});
			(
				state
					.picked
					.as_ref()
					.map(|_| imagine_request(idea, &state.form, self.decimals())),
				state.run == Run::Pending,
			)
		});
		if pending {
			return;
		}
		let request = match request {
			Some(Ok(request)) => request,
			Some(Err(problem)) => {
				self.state.update(|state| state.problem = Some(problem));
				return;
			}
			None => return,
		};
		self.run(request);
	}

	fn run(&self, request: ImagineRequest) {
		self.state.update(|state| {
			state.problem = None;
			state.note = None;
			state.run = Run::Pending;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let (entity_id, request) = (screen.route.entity_id.clone(), request.clone());
					async move { client.imagine_future(&token, &entity_id, &request).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			let shown = result.is_ok();
			screen.state.update(|state| match result {
				Ok(future) => {
					state.future = Some(future);
					state.asked = Some(request);
					state.run = Run::Idle;
				}
				Err(_) => state.run = Run::Failed,
			});
			if shown {
				reveal("imagined-future");
			}
		});
	}

	fn keep(&self) {
		if !self.active() {
			return;
		}
		let (request, id, saving) = self
			.state
			.with_untracked(|state| (state.asked.clone(), state.kept_id.clone(), state.saving));
		let Some(request) = request.filter(|_| !saving) else {
			return;
		};
		self.state.update(|state| state.saving = true);
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let (entity_id, request, id) =
						(screen.route.entity_id.clone(), request.clone(), id.clone());
					async move {
						client
							.save_imagined(&token, &entity_id, &request, id.as_deref())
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
					Ok(kept) => {
						state.note = Some(format!(
							"Kept “{}”. It’s at the top of this page to come back to.",
							kept.title
						));
						state.kept_id = kept.id.clone();
						state.kept.retain(|row| row.id != kept.id);
						state.kept.insert(0, kept);
					}
					Err(_) => state.note = Some("This future wasn’t kept. Try again.".into()),
				}
			});
		});
	}

	/// Opens a kept future and works it out again with today's money.
	fn open_kept(&self, scenario: &ImaginedScenario) {
		let Some(request) = scenario.request() else {
			self.state.update(|state| {
				state.note = Some(
					"That future can’t be read any more. Forget it and imagine it again.".into(),
				)
			});
			return;
		};
		self.state.update(|state| {
			let idea = request.idea_id.as_ref().and_then(|id| {
				state
					.start
					.as_ref()
					.and_then(|start| start.ideas.iter().find(|idea| &idea.id == id))
					.cloned()
			});
			pick(state, idea.as_ref());
			for (id, value) in &request.answers {
				let text = idea
					.as_ref()
					.and_then(|idea| idea.inputs.iter().find(|input| &input.id == id))
					.map(|input| answer_text(input, *value, self.decimals()))
					.unwrap_or_else(|| value.to_string());
				state.form.answers.insert(id.clone(), text);
			}
			state.form.extra = request.changes.clone();
			state.form.gross = request
				.current_gross_annual_minor
				.map(|minor| plain_amount(minor, self.decimals()))
				.unwrap_or_default();
			state.form.years = request.years.map(|y| y.to_string()).unwrap_or_default();
			state.kept_id = scenario.id.clone();
		});
		self.run(request);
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
					async move { client.delete_imagined(&token, &entity_id, &id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| match result {
				Ok(()) => {
					state
						.kept
						.retain(|row| row.id.as_deref() != Some(id.as_str()));
					if state.kept_id.as_deref() == Some(id.as_str()) {
						state.kept_id = None;
					}
					state.note = Some("Forgotten.".into());
				}
				Err(_) => state.note = Some("That future wasn’t forgotten. Try again.".into()),
			});
		});
	}

	/// Turns a big cost into a goal with its own envelope.
	fn make_goal(&self, outcome: &BigCostOutcomeView) {
		let mut request = GoalPlanRequest::new(LifeGoalKind::Custom);
		request.title = Some(sentence_case(&outcome.label).chars().take(80).collect());
		request.target_minor = Some(outcome.amount_minor);
		request.months = Some(outcome.target_months.clamp(1, 600));
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let (entity_id, request) = (screen.route.entity_id.clone(), request.clone());
					async move { client.save_goal(&token, &entity_id, &request, None).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				state.note = Some(match result {
					Ok(saved) => format!(
						"“{}” is now a goal with its own envelope under Goals on your plan.",
						saved.goal.title
					),
					Err(_) => "The goal wasn’t set. Try again.".into(),
				})
			});
		});
	}

	fn open(&self, url: String) {
		tasks::spawn(async move {
			let _ = open_link(&url).await;
		});
	}
}

/// Opens an idea's form with its defaults filled in, or "Build your own".
fn pick(state: &mut State, idea: Option<&ImagineIdeaView>) {
	state.picked = Some(idea.map_or_else(|| OWN.to_owned(), |idea| idea.id.clone()));
	state.future = None;
	state.asked = None;
	state.kept_id = None;
	state.problem = None;
	state.run = Run::Idle;
	let extra = std::mem::take(&mut state.form.extra);
	state.form = Form {
		answers: idea
			.map(|idea| {
				idea.inputs
					.iter()
					.map(|input| (input.id.clone(), default_text(input)))
					.collect()
			})
			.unwrap_or_default(),
		extra: if idea.is_none() { extra } else { Vec::new() },
		..Form::default()
	};
}

fn default_text(input: &ImagineInputView) -> String {
	match input.kind.as_str() {
		"money" if input.default_value == 0 => String::new(),
		"money" => (input.default_value / 100).to_string(),
		_ => answer_text(input, input.default_value, 2),
	}
}

fn answer_text(input: &ImagineInputView, value: i64, decimals: u8) -> String {
	match input.kind.as_str() {
		"percent" => percent(value).trim_end_matches('%').to_owned(),
		"money" => plain_amount(value, decimals),
		_ => value.to_string(),
	}
}

/// An amount as typed: `2500` or `2500.50`, no symbol or separators.
fn plain_amount(minor: i64, decimals: u8) -> String {
	let scale = 10_i64.pow(u32::from(decimals));
	if decimals == 0 || minor % scale == 0 {
		(minor / scale).to_string()
	} else {
		format!(
			"{}.{:0width$}",
			minor / scale,
			(minor % scale).abs(),
			width = usize::from(decimals)
		)
	}
}

/// Basis points read from "10", "10.5%" or "-20".
fn parse_percent(text: &str) -> Option<i64> {
	let text = text.trim().trim_end_matches('%').trim();
	let (negative, digits) = match text.strip_prefix('-') {
		Some(rest) => (true, rest),
		None => (false, text),
	};
	let value = parse_minor_units(digits, 2)?;
	Some(if negative { -value } else { value })
}

/// The request a filled form makes, or what is missing.
fn imagine_request(
	idea: Option<&ImagineIdeaView>,
	form: &Form,
	decimals: u8,
) -> Result<ImagineRequest, String> {
	let mut request = ImagineRequest::default();
	if let Some(idea) = idea {
		request.idea_id = Some(idea.id.clone());
		for input in &idea.inputs {
			let text = form
				.answers
				.get(&input.id)
				.map(|text| text.trim())
				.unwrap_or_default();
			if text.is_empty() {
				if input.kind == "money" {
					return Err(format!("{} needs an amount, such as 25000.", input.label));
				}
				continue;
			}
			let value = match input.kind.as_str() {
				"money" => parse_minor_units(text, decimals).filter(|v| *v >= 0),
				"percent" => parse_percent(text),
				_ => text.parse::<i64>().ok().filter(|v| *v >= 0),
			}
			.ok_or_else(|| match input.kind.as_str() {
				"money" => format!("{} needs an amount, such as 25000.", input.label),
				"percent" => format!("{} needs a percentage, such as 10.", input.label),
				_ => format!("{} needs a whole number, such as 12.", input.label),
			})?;
			request.answers.insert(input.id.clone(), value);
		}
	}
	request.changes = form.extra.clone();
	if request.idea_id.is_none() && request.changes.is_empty() {
		return Err("Add at least one change to imagine.".into());
	}
	if !form.gross.trim().is_empty() {
		request.current_gross_annual_minor = Some(
			parse_minor_units(form.gross.trim(), decimals)
				.filter(|v| *v >= 0)
				.ok_or_else(|| "Today’s pay needs an amount, such as 42000.".to_owned())?,
		);
	}
	if !form.years.trim().is_empty() {
		request.years = Some(
			form.years
				.trim()
				.parse::<i32>()
				.ok()
				.filter(|years| (1..=50).contains(years))
				.ok_or_else(|| "Look ahead 1 to 50 years.".to_owned())?,
		);
	}
	Ok(request)
}

/// The change a filled draft makes, or what is missing.
fn draft_change(draft: &Draft, decimals: u8) -> Result<ImaginedChangeInput, String> {
	let kind = draft.kind.ok_or("Pick what changes.")?;
	let label = draft.label.trim();
	let (_, name, _) = ADDABLE
		.iter()
		.find(|(addable, _, _)| *addable == kind)
		.copied()
		.unwrap_or((kind, "A change", ""));
	let label = if label.is_empty() { name } else { label };
	if label.chars().count() > 80 {
		return Err("Keep the name to 80 characters.".into());
	}
	let mut change = ImaginedChangeInput::new(kind, label);
	if kind == ImagineChangeKind::Lifestyle {
		change.bps = parse_percent(&draft.figure)
			.filter(|bps| *bps >= -10_000)
			.ok_or("Say how much more or less, such as 20 or -20.")?;
	} else {
		change.amount_minor = parse_minor_units(draft.figure.trim(), decimals)
			.filter(|v| *v > 0)
			.ok_or("Give it an amount, such as 500.")?;
	}
	if kind == ImagineChangeKind::BigCost {
		let years = if draft.years.trim().is_empty() {
			10
		} else {
			draft
				.years
				.trim()
				.parse::<i32>()
				.ok()
				.filter(|years| (1..=100).contains(years))
				.ok_or("Say within how many years, 1 to 100.")?
		};
		change.months = Some(years * 12);
	}
	Ok(change)
}

fn percent(bps: i64) -> String {
	let text = format!("{:.1}", bps as f64 / 100.0);
	format!("{}%", text.trim_end_matches(".0"))
}

fn months_words(months: i32) -> String {
	let unit = |count: i32, one: &str| {
		if count == 1 {
			format!("1 {one}")
		} else {
			format!("{count} {one}s")
		}
	};
	match (months / 12, months % 12) {
		(0, rest) => unit(rest, "month"),
		(years, 0) => unit(years, "year"),
		(years, rest) if years >= 5 => unit(years + i32::from(rest >= 6), "year"),
		(years, rest) => format!("{} {}", unit(years, "year"), unit(rest, "month")),
	}
}

fn sentence_case(text: &str) -> String {
	let mut chars = text.chars();
	match chars.next() {
		Some(first) => first.to_uppercase().chain(chars).collect(),
		None => String::new(),
	}
}

/// A change as one short line: "Something on the side: £500.00 a month".
fn change_words(screen: &Screen, change: &ImaginedChangeInput) -> String {
	let figure = match change.kind {
		ImagineChangeKind::Salary => format!("{} a year", screen.money(change.amount_minor)),
		ImagineChangeKind::ExtraIncome | ImagineChangeKind::NewCost => {
			format!("{} a month", screen.money(change.amount_minor))
		}
		ImagineChangeKind::Raise | ImagineChangeKind::Lifestyle => {
			let sign = if change.bps > 0 { "+" } else { "" };
			format!("{sign}{}", percent(change.bps))
		}
		ImagineChangeKind::Pause => months_words(change.months.unwrap_or(0)),
		ImagineChangeKind::BigCost => format!(
			"{} within {}",
			screen.money(change.amount_minor),
			months_words(change.months.unwrap_or(120))
		),
	};
	format!("{}: {figure}", sentence_case(&change.label))
}

#[component]
pub fn Page(route: &Imagine, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let currency = session
		.budget_entity(&route.entity_id)
		.map(|entity| entity.base_currency_code.clone())
		.unwrap_or_else(|| "GBP".into());
	let key = (&route.entity_id, generation);
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		session: session.clone(),
		generation,
		state: remember_keyed(&key, State::default),
		currency,
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load());
	let state = screen.state.get();

	let start = if state.start_failed {
		let screen = screen.clone();
		Some(calm::error_retry(
			"Couldn’t read your budget to imagine with.",
			move || screen.load(),
		))
	} else if state.start.is_none() {
		Some(calm::status("Reading your money…"))
	} else {
		None
	};
	let picked_idea = state.start.as_ref().and_then(|start| {
		start
			.ideas
			.iter()
			.find(|idea| Some(&idea.id) == state.picked.as_ref())
	});

	ScrollView().class("h-full w-full shrink-0").child(
		calm::column("max-w-[52rem]")
			.class("gap-6 pb-12")
			.child(
				calm::back(
					navigation,
					"More",
					More {
						entity_id: route.entity_id.clone(),
					},
				)
				.class("self-start"),
			)
			.child(calm::title("Imagine"))
			.child(
				Text("Try on a different future. See the tax, the whole month and the years ahead it would mean, next to today.")
					.class("text-base")
					.class(tone_class("text", INK_2)),
			)
			.children(state.note.clone().map(|note| Status(note).class("text-base")))
			.children(kept(&screen, &state))
			.children(start)
			.children(state.start.as_ref().map(|start| ideas(&screen, &state, start)))
			.children(state.picked.as_ref().map(|_| form(&screen, &state, picked_idea)))
			.children(
				state
					.future
					.as_ref()
					.map(|future| results(&screen, &state, future)),
			),
	)
}

fn hint(text: &str) -> Element {
	Text(text.to_owned())
		.class("text-sm")
		.class(tone_class("text", INK_2))
}

fn labelled(label: &str, body: Element) -> Element {
	View()
		.class("w-full gap-1")
		.child(Text(label.to_owned()).class("w-full text-base font-semibold"))
		.child(body)
}

fn kept(screen: &Screen, state: &State) -> Option<Element> {
	(state.kept_loaded && !state.kept.is_empty()).then(|| {
		View()
			.class("gap-1")
			.test_id("kept-futures")
			.child(calm::section_heading("Futures you kept"))
			.child(
				View()
					.role(Role::List)
					.aria_label("Futures you kept")
					.children(state.kept.iter().map(|row| {
						let money = |minor| format_minor_for_code(minor, &row.currency_code);
						let detail = format!(
							"{} a month in after tax, {} left over.",
							money(row.take_home_monthly_minor),
							money(row.left_over_monthly_minor)
						);
						let open = {
							let (screen, row) = (screen.clone(), row.clone());
							calm::action("Open")
								.aria_label(format!("Open {}", row.title))
								.on_press(move || screen.open_kept(&row))
						};
						let forget = row.id.clone().map(|id| {
							let screen = screen.clone();
							calm::action("Forget")
								.aria_label(format!("Forget {}", row.title))
								.on_press(move || screen.forget(id.clone()))
						});
						calm::spoken(
							View()
								.role(Role::ListItem)
								.class("relative flex-row flex-wrap items-center gap-3 py-2")
								.child(calm::row_rule(Rule::Light))
								.child(
									View()
										.class("min-w-0 flex-1 gap-0.5")
										.child(Text(row.title.clone()).class("text-base"))
										.child(hint(&detail)),
								)
								.child(open)
								.children(forget),
							format!("{}: {detail}", row.title),
						)
					})),
			)
	})
}

fn ideas(screen: &Screen, state: &State, start: &ImagineStartView) -> Element {
	let signal = screen.state;
	let today = format!(
		"Today: about {} a month comes in and {} goes out, with {} in the bank.",
		screen.money(start.monthly_income_minor),
		screen.money(start.monthly_spending_minor),
		screen.money(start.cash_minor),
	);
	let tax = (!start.tax_supported)
		.then(|| hint("There are no tax rules for your country yet, so pay is shown before tax."));
	let options = start
		.ideas
		.iter()
		.map(|idea| {
			let idea = idea.clone();
			let selected = state.picked.as_deref() == Some(idea.id.as_str());
			calm_forms::choice_detail(&idea.question, &idea.title, selected)
				.test_id(format!("idea-{}", idea.id))
				.on_press(move || signal.update(|state| pick(state, Some(&idea))))
		})
		.chain(std::iter::once(
			calm_forms::choice_detail(
				"What if… something else?",
				"Build your own from pay, costs and dreams",
				state.picked.as_deref() == Some(OWN),
			)
			.test_id("idea-own")
			.on_press(move || signal.update(|state| pick(state, None))),
		));
	View()
		.class("gap-3")
		.test_id("imagine-ideas")
		.child(calm::section_heading("What if…?"))
		.child(hint(&today))
		.children(tax)
		.child(calm_forms::radio_group(
			"Futures to imagine",
			"gap-0",
			options,
		))
}

/// A text field whose every change lands in the form.
fn input(
	screen: &Screen,
	label: &str,
	value: &str,
	keyboard: Keyboard,
	seed: i64,
	set: impl Fn(&mut Form, String) + Send + Sync + 'static,
) -> Element {
	let state = screen.state;
	let field = TextInput()
		.keyboard(keyboard)
		.value(value.to_owned())
		.on_change(move |text| {
			let text = text.to_owned();
			state.update(|state| {
				set(&mut state.form, text);
				state.problem = None;
			});
		});
	entry_form::field(label, field, None, seed)
}

fn choice_detail_words(
	screen: &Screen,
	choice: &openbudget_serverpod_client::ImagineChoiceView,
) -> String {
	match (
		choice.amount_minor,
		choice.reference_minor,
		&choice.reference_currency_code,
	) {
		(Some(amount), Some(reference), Some(code)) if code != &screen.currency => format!(
			"{} a year ({} as reported)",
			screen.money(amount),
			format_minor_for_code(reference, code)
		),
		(Some(amount), _, _) => format!("{} a year", screen.money(amount)),
		(None, Some(reference), Some(code)) => format!(
			"{} a year (no exchange rate yet)",
			format_minor_for_code(reference, code)
		),
		_ => String::new(),
	}
}

fn idea_inputs(screen: &Screen, state: &State, idea: &ImagineIdeaView) -> Vec<Element> {
	let mut rows = Vec::new();
	for (index, field) in idea.inputs.iter().enumerate() {
		let id = field.id.clone();
		let value = state.form.answers.get(&id).cloned().unwrap_or_default();
		if field.kind == "choice" {
			let signal = screen.state;
			let chosen = value.parse::<usize>().unwrap_or(0);
			let options = field.choices.iter().enumerate().map(|(position, choice)| {
				let id = id.clone();
				let detail = if field.id == "route" {
					choice
						.amount_minor
						.map(|amount| format!("About {} a square metre", screen.money(amount)))
						.unwrap_or_default()
				} else {
					choice_detail_words(screen, choice)
				};
				let row = if detail.is_empty() {
					calm_forms::choice(&choice.label, position == chosen)
				} else {
					calm_forms::choice_detail(&choice.label, &detail, position == chosen)
				};
				row.on_press(move || {
					signal.update(|state| {
						state.form.answers.insert(id.clone(), position.to_string());
					})
				})
			});
			rows.push(labelled(
				&field.label,
				calm_forms::radio_group(field.label.clone(), "gap-0", options),
			));
			continue;
		}
		let keyboard = match field.kind.as_str() {
			"money" => calm_forms::amount_keyboard(&screen.currency),
			"percent" => Keyboard::Decimal,
			_ => Keyboard::Number,
		};
		let label = match field.kind.as_str() {
			"percent" => format!("{} %", field.label),
			"months" => format!("{} (months)", field.label),
			_ => field.label.clone(),
		};
		rows.push(
			View()
				.class("gap-1")
				.child(input(
					screen,
					&label,
					&value,
					keyboard,
					61 + index as i64,
					move |form, value| {
						form.answers.insert(id.clone(), value);
					},
				))
				.children(field.hint.as_deref().map(hint)),
		);
	}
	rows
}

fn extra_changes(screen: &Screen, state: &State) -> Element {
	let signal = screen.state;
	let added = (!state.form.extra.is_empty()).then(|| {
		View()
			.role(Role::List)
			.aria_label("Changes added")
			.children(state.form.extra.iter().enumerate().map(|(index, change)| {
				let words = change_words(screen, change);
				View()
					.role(Role::ListItem)
					.class("relative flex-row items-center gap-3 py-2")
					.child(calm::row_rule(Rule::Light))
					.child(Text(words.clone()).class("min-w-0 flex-1 text-base"))
					.child(
						calm::action("Remove")
							.aria_label(format!("Remove {words}"))
							.on_press(move || {
								signal.update(|state| {
									if index < state.form.extra.len() {
										state.form.extra.remove(index);
									}
								})
							}),
					)
			}))
	});
	let draft = &state.form.draft;
	let kinds = ADDABLE.iter().map(|(kind, name, detail)| {
		let kind = *kind;
		calm_forms::choice_detail(name, detail, draft.kind == Some(kind)).on_press(move || {
			signal.update(|state| {
				state.form.draft.kind = Some(kind);
				state.problem = None;
			})
		})
	});
	let fields = draft.kind.map(|kind| {
		let figure_label = match kind {
			ImagineChangeKind::Salary => "Pay a year, before tax",
			ImagineChangeKind::ExtraIncome => "Extra a month, before tax",
			ImagineChangeKind::NewCost => "Cost a month",
			ImagineChangeKind::Lifestyle => "More or less on wants %",
			_ => "What it costs",
		};
		let keyboard = if kind == ImagineChangeKind::Lifestyle {
			Keyboard::Decimal
		} else {
			calm_forms::amount_keyboard(&screen.currency)
		};
		let years = (kind == ImagineChangeKind::BigCost).then(|| {
			input(
				screen,
				"Within how many years",
				&draft.years,
				Keyboard::Number,
				74,
				|form, value| form.draft.years = value,
			)
		});
		let add = {
			let screen = screen.clone();
			calm::forward_action("Add this change").on_press(move || {
				let decimals = screen.decimals();
				screen
					.state
					.update(|state| match draft_change(&state.form.draft, decimals) {
						Ok(change) => {
							state.form.extra.push(change);
							state.form.draft = Draft::default();
							state.problem = None;
						}
						Err(problem) => state.problem = Some(problem),
					})
			})
		};
		View()
			.class("gap-3")
			.child(input(
				screen,
				"Name it (optional)",
				&draft.label,
				Keyboard::Text,
				72,
				|form, value| form.draft.label = value,
			))
			.child(input(
				screen,
				figure_label,
				&draft.figure,
				keyboard,
				73,
				|form, value| form.draft.figure = value,
			))
			.children(years)
			.child(add.class("self-start"))
	});
	View()
		.class("gap-3")
		.test_id("imagine-changes")
		.child(Text("Add to it").class("text-base font-semibold"))
		.children(added)
		.child(calm_forms::radio_group("Kind of change", "gap-0", kinds))
		.children(fields)
}

fn form(screen: &Screen, state: &State, idea: Option<&ImagineIdeaView>) -> Element {
	let heading = idea.map_or("Build your own future", |idea| idea.question.as_str());
	let caution = idea.and_then(|idea| idea.caution.as_deref()).map(hint);
	// Once a future is shown, keeping it is the one primary action and
	// imagining again steps back to a secondary button.
	let run = {
		let screen = screen.clone();
		let busy = state.run == Run::Pending;
		if state.future.is_some() {
			SketchButton(if busy {
				"Imagining…"
			} else {
				"Imagine it again"
			})
			.class("self-start min-[600px]:w-auto")
			.unavailable(busy.then_some("Imagining this future now."))
			.on_press(move || screen.imagine())
		} else {
			entry_form::primary("Imagine it", "Imagining…", busy, move || screen.imagine())
		}
	};
	let failed = (state.run == Run::Failed).then(|| {
		let screen = screen.clone();
		calm::error_retry(
			"Couldn’t work this future out. Check the figures and try again.",
			move || screen.imagine(),
		)
	});
	View()
		.class("w-full gap-4")
		.test_id("imagine-form")
		.child(calm::section_heading(heading))
		.children(caution)
		.children(
			idea.map(|idea| idea_inputs(screen, state, idea))
				.unwrap_or_default(),
		)
		.child(extra_changes(screen, state))
		.child(
			View()
				.class("gap-1")
				.child(input(
					screen,
					"Your pay today, a year before tax (optional)",
					&state.form.gross,
					calm_forms::amount_keyboard(&screen.currency),
					75,
					|form, value| form.gross = value,
				))
				.child(hint(
					"Left blank, it’s worked back from the money that comes in.",
				)),
		)
		.child(input(
			screen,
			"Years to look ahead (optional)",
			&state.form.years,
			Keyboard::Number,
			76,
			|form, value| form.years = value,
		))
		.children(state.problem.clone().map(entry_form::error_text))
		.child(run)
		.children(failed)
}

fn tax_sentence(screen: &Screen, pay: &TakeHomeView) -> String {
	if !pay.supported {
		return format!(
			"On {} a year, nothing is taken off here: there are no tax rules for your country yet.",
			screen.money(pay.gross_annual_minor)
		);
	}
	let keeps = 10_000 - pay.marginal_rate_bps;
	format!(
		"On {} a year before tax, about {} goes in tax and {} in contributions: {} of it. Of each extra {} earned, about {} would be yours to keep.",
		screen.money(pay.gross_annual_minor),
		screen.money(pay.tax_minor),
		screen.money(pay.contributions_minor),
		percent(pay.effective_rate_bps),
		screen.money(10_000),
		screen.money(keeps),
	)
}

/// Scrolls the part with `test_id` into view once it has been drawn, so an
/// answer that lands below the form is seen without hunting for it.
fn reveal(test_id: &'static str) {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		use wasm_bindgen::JsCast;
		use wasm_bindgen::closure::Closure;
		let scroll = move || {
			if let Some(part) = web_sys::window()
				.and_then(|window| window.document())
				.and_then(|doc| {
					doc.query_selector(&format!("[data-testid=\"{test_id}\"]"))
						.ok()
						.flatten()
				}) {
				part.scroll_into_view();
			}
		};
		let callback = Closure::once_into_js(scroll);
		if let Some(window) = web_sys::window() {
			let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
				callback.unchecked_ref(),
				60,
			);
		}
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	let _ = test_id;
}

fn section_label(section: &str) -> &'static str {
	match section {
		"pay" | "deduction" | "otherIncome" | "takeHome" => "Coming in",
		"needs" => "Bills and needs",
		"wants" => "Wants",
		"newCost" => "New costs",
		"saving" => "Saving for dreams",
		_ => "Left over",
	}
}

fn budget(screen: &Screen, future: &ImaginedFutureView) -> Element {
	let mut view = View()
		.class("gap-1")
		.test_id("imagined-budget")
		.child(calm::section_heading("Your month, imagined"))
		.child(hint(&format!(
			"Month {} of this future beside today. Deductions and spending are shown as amounts; none are taken away twice.",
			future.budget_month
		)));
	let mut last = "";
	let mut rows: Vec<Element> = Vec::new();
	for line in &future.budget {
		let group = section_label(&line.section);
		if group != last && !rows.is_empty() {
			view = view.child(
				View()
					.role(Role::List)
					.aria_label(last)
					.children(std::mem::take(&mut rows)),
			);
		}
		if group != last {
			// "Left over" is its own one row: a heading would only repeat it.
			if line.section != "leftOver" {
				view = view.child(Text(group).class("pt-3 text-base font-semibold"));
			}
			last = group;
		}
		// A month that comes up short says so in words, never with a minus.
		let amount = |minor: i64| {
			if minor < 0 {
				format!("{} short", screen.money(-minor))
			} else {
				screen.money(minor)
			}
		};
		let today = amount(line.today_minor);
		let change = line.imagined_minor - line.today_minor;
		let taken = if line.section == "deduction" {
			"taken off pay, "
		} else {
			""
		};
		let secondary = match change.cmp(&0) {
			std::cmp::Ordering::Equal => format!("{taken}today {today}, the same"),
			std::cmp::Ordering::Greater => {
				format!("{taken}today {today}, {} more", screen.money(change))
			}
			std::cmp::Ordering::Less => {
				format!("{taken}today {today}, {} less", screen.money(-change))
			}
		};
		let label = line.label.clone();
		rows.push(calm::data_row(
			&label,
			Some(hint(&secondary)),
			&amount(line.imagined_minor),
		));
	}
	if !rows.is_empty() {
		view = view.child(View().role(Role::List).aria_label(last).children(rows));
	}
	view
}

fn big_cost(screen: &Screen, outcome: &BigCostOutcomeView) -> Element {
	let when = |month: Option<i32>| match month {
		Some(0) | Some(1) => "straight away".to_owned(),
		Some(month) => format!("in about {}", months_words(month)),
		None => "not within 100 years".to_owned(),
	};
	let sentences = [
		format!(
			"{} costs {}.",
			sentence_case(&outcome.label),
			screen.money(outcome.amount_minor)
		),
		format!(
			"With today’s money it would be paid for {}. In this future, {}.",
			when(outcome.month_on_todays_path),
			when(outcome.month_on_imagined_path)
		),
		format!(
			"Having it within {} takes about {} a month put aside, and pay of about {} a year before tax.",
			months_words(outcome.target_months),
			screen.money(outcome.monthly_saving_needed_minor),
			screen.money(outcome.gross_annual_needed_minor)
		),
	];
	let goal = {
		let (screen, outcome) = (screen.clone(), outcome.clone());
		calm::forward_action("Make it a goal")
			.aria_label(format!("Make {} a goal", outcome.label))
			.class("self-start")
			.on_press(move || screen.make_goal(&outcome))
	};
	View()
		.class("gap-1 py-2")
		.child(calm::row_rule(Rule::Light))
		.children(
			sentences
				.into_iter()
				.map(|sentence| Text(sentence).class("text-base")),
		)
		.child(goal)
}

fn chart(screen: &Screen, future: &ImaginedFutureView) -> Option<Element> {
	(future.years.len() > 1).then(|| {
		let labels: Vec<String> = future
			.years
			.iter()
			.map(|year| {
				if year.year == 0 {
					"Now".to_owned()
				} else {
					format!("{}y", year.year)
				}
			})
			.collect();
		let today: Vec<i64> = future
			.years
			.iter()
			.map(|y| y.today_net_worth_minor)
			.collect();
		let imagined: Vec<i64> = future
			.years
			.iter()
			.map(|y| y.imagined_net_worth_minor)
			.collect();
		let end = |points: &[i64]| points.last().copied().unwrap_or(0);
		let years = future.years.last().map_or(0, |year| year.year);
		let words = format!(
			"What you own minus what you owe over {years} years: {} as things are, {} in this future.",
			screen.money(end(&today)),
			screen.money(end(&imagined)),
		);
		View()
			.class("gap-2")
			.child(calm::section_heading("The years ahead"))
			.child(
				LineChart::new("imagine-net-worth", words, screen.currency.clone(), labels)
					.series(Series::new("As things are", today, GRAPE).stroke(Stroke::Dashed))
					.series(Series::new("Imagined", imagined, PINK))
					.now(0)
					.render(),
			)
	})
}

fn links(screen: &Screen, rows: &[ImagineSourceView]) -> Option<Element> {
	(!rows.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(calm::section_heading("Sources"))
			.children(rows.iter().map(|row| {
				let (screen, url) = (screen.clone(), row.url.clone());
				let title = if row.grade == "secondary" {
					format!("{} (reported, not official)", row.title)
				} else {
					row.title.clone()
				};
				calm::forward_action(title)
					.role(Role::Link)
					.class("self-start")
					.on_press(move || screen.open(url.clone()))
			}))
	})
}

fn results(screen: &Screen, state: &State, future: &ImaginedFutureView) -> Element {
	let today = future.take_home_today_minor();
	let imagined = future.take_home_imagined_minor();
	let difference = imagined - today;
	let compared = match difference.signum() {
		1 => format!(
			"{} more than today’s {}.",
			screen.money(difference),
			screen.money(today)
		),
		-1 => format!(
			"{} less than today’s {}.",
			screen.money(-difference),
			screen.money(today)
		),
		_ => format!("The same as today’s {}.", screen.money(today)),
	};
	let left = future.left_over_imagined_minor();
	let left_words = if left >= 0 {
		format!(
			"After everything, {} a month would be left over (today {}).",
			screen.money(left),
			screen.money(future.left_over_today_minor())
		)
	} else {
		format!(
			"After everything, the month would be {} short (today {} left over).",
			screen.money(-left),
			screen.money(future.left_over_today_minor())
		)
	};
	let short = future.first_month_cash_below_zero.map(|month| {
		Alert(format!(
			"In this future your savings would run out in month {month}. Something would have to give before then."
		))
		.class("text-base")
	});
	let estimated = future.gross_estimated.then(|| {
		hint(&format!(
			"Today’s pay before tax is taken as about {} a year, worked back from what comes in.",
			screen.money(future.today_gross_annual_minor)
		))
	});
	let deductions = (!future.take_home_imagined.lines.is_empty()).then(|| {
		View()
			.role(Role::List)
			.aria_label("Tax and contributions a year")
			.children(future.take_home_imagined.lines.iter().map(|line| {
				let today = future
					.take_home_today
					.lines
					.iter()
					.find(|row| row.label == line.label)
					.map_or(0, |row| row.annual_minor);
				calm::data_row(
					&line.label,
					Some(hint(&format!("a year · today {}", screen.money(today)))),
					&screen.money(line.annual_minor),
				)
			}))
	});
	let big_costs = (!future.big_costs.is_empty()).then(|| {
		View()
			.class("gap-1")
			.test_id("imagined-dreams")
			.child(calm::section_heading("What the dream takes"))
			.children(
				future
					.big_costs
					.iter()
					.map(|outcome| big_cost(screen, outcome)),
			)
	});
	let keep = {
		let screen = screen.clone();
		entry_form::primary(
			if state.kept_id.is_some() {
				"Keep the changes"
			} else {
				"Keep this future"
			},
			"Keeping…",
			state.saving,
			move || screen.keep(),
		)
	};
	View()
		.class("gap-6")
		.test_id("imagined-future")
		.child(
			View()
				.class("gap-2")
				.child(calm::headline(
					"Coming in each month, after tax",
					&screen.money(imagined),
				))
				.child(Text(compared).class("text-base"))
				.child(Text(left_words).class("text-base"))
				.children(short),
		)
		.child(
			View()
				.class("gap-1")
				.test_id("imagined-tax")
				.child(calm::section_heading("The tax it would mean"))
				.child(Text(tax_sentence(screen, &future.take_home_imagined)).class("text-base"))
				.children(deductions)
				.children(estimated),
		)
		.child(budget(screen, future))
		.children(big_costs)
		.children(chart(screen, future))
		.child(keep)
		.child(
			View()
				.class("gap-1")
				.child(calm::section_heading("How this was worked out"))
				.children(future.notes.iter().map(|line| hint(line))),
		)
		.children(links(screen, &future.sources))
		.child(hint(GUIDANCE))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn idea(inputs: Vec<ImagineInputView>) -> ImagineIdeaView {
		ImagineIdeaView {
			id: "buildHouse".into(),
			title: "Build my own house".into(),
			question: "What if I built my own house?".into(),
			inputs,
			source_ids: vec![],
			caution: None,
		}
	}

	fn field(id: &str, kind: &str, default_value: i64) -> ImagineInputView {
		ImagineInputView {
			id: id.into(),
			label: id.into(),
			kind: kind.into(),
			default_value,
			choices: vec![],
			hint: None,
		}
	}

	#[test]
	fn an_idea_request_reads_money_percent_counts_and_choices() {
		let idea = idea(vec![
			field("area", "count", 150),
			field("route", "choice", 0),
			field("plot", "money", 0),
			field("buffer", "percent", 1000),
		]);
		let mut form = Form::default();
		form.answers.insert("area".into(), "120".into());
		form.answers.insert("route".into(), "2".into());
		form.answers.insert("plot".into(), "85000".into());
		form.answers.insert("buffer".into(), "12.5".into());
		form.years = "20".into();
		let request = imagine_request(Some(&idea), &form, 2).unwrap();
		assert_eq!(request.idea_id.as_deref(), Some("buildHouse"));
		assert_eq!(request.answers["area"], 120);
		assert_eq!(request.answers["route"], 2);
		assert_eq!(request.answers["plot"], 8_500_000);
		assert_eq!(request.answers["buffer"], 1_250);
		assert_eq!(request.years, Some(20));
	}

	#[test]
	fn a_request_explains_what_is_missing() {
		let idea = idea(vec![field("plot", "money", 0)]);
		assert_eq!(
			imagine_request(Some(&idea), &Form::default(), 2).unwrap_err(),
			"plot needs an amount, such as 25000."
		);
		assert_eq!(
			imagine_request(None, &Form::default(), 2).unwrap_err(),
			"Add at least one change to imagine."
		);
		let mut form = Form::default();
		form.answers.insert("plot".into(), "1".into());
		form.years = "99".into();
		assert_eq!(
			imagine_request(Some(&idea), &form, 2).unwrap_err(),
			"Look ahead 1 to 50 years."
		);
	}

	#[test]
	fn a_draft_becomes_a_change() {
		let draft = Draft {
			kind: Some(ImagineChangeKind::BigCost),
			label: "a cabin by the sea".into(),
			figure: "150000".into(),
			years: "8".into(),
		};
		let change = draft_change(&draft, 2).unwrap();
		assert_eq!(change.amount_minor, 15_000_000);
		assert_eq!(change.months, Some(96));

		let wants = Draft {
			kind: Some(ImagineChangeKind::Lifestyle),
			figure: "-20".into(),
			..Draft::default()
		};
		let change = draft_change(&wants, 2).unwrap();
		assert_eq!(change.bps, -2_000);
		assert_eq!(change.label, "Spend more or less on wants");

		assert_eq!(
			draft_change(&Draft::default(), 2).unwrap_err(),
			"Pick what changes."
		);
	}

	#[test]
	fn months_and_amounts_read_as_people_say_them() {
		assert_eq!(months_words(1), "1 month");
		assert_eq!(months_words(30), "2 years 6 months");
		assert_eq!(months_words(67), "6 years");
		assert_eq!(months_words(360), "30 years");
		assert_eq!(plain_amount(8_500_000, 2), "85000");
		assert_eq!(plain_amount(8_500_050, 2), "85000.50");
		assert_eq!(parse_percent("-12.5%"), Some(-1_250));
	}
}
