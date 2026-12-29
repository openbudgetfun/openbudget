//! Imagine: try on a different future ("What if I earned a million?",
//! "What if I built my own house?") and see the tax, the whole month and
//! the years ahead it would mean, next to today.
//!
//! Every figure is the server's arithmetic. Tax is an estimate with its
//! assumptions, and pay and cost figures are references with their
//! sources. Nothing here is advice; the screen says so.

use std::collections::BTreeMap;

use openbudget_messages::En;
use openbudget_messages::Messages;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Route;
use openbudget_money::format_minor_for_code;
use openbudget_money::Sign;
use openbudget_api::{
	BigCostOutcomeView, GoalPlanRequest, ImagineChangeKind, ImagineChoiceView, ImagineIdeaView,
	ImagineInputView, ImagineRequest, ImagineStartView, ImaginedChangeInput, ImaginedFutureView,
	ImaginedScenario, LifeGoalKind, TakeHomeView,
};

use crate::components::calm::{self, Rule, Unavailable};
use crate::components::calm_forms;
use crate::components::charts::{LineChart, Series, Stroke};
use crate::components::entry_form;
use crate::components::ledger_icons::Icon;
use crate::components::number_field::{self, Kind};
use crate::components::planning::{
	self, Run, ScreenBase, hint, months_words_approx as months_words, parse_percent, percent_text,
	plain_amount, sentence_case,
};
use crate::components::sketch::SketchButton;
use crate::routes::{Navigation, Route as AppRoute};
use crate::services::{session, tasks};
use crate::theme::{GRAPE, PINK};

#[derive(Route, Clone, Debug, PartialEq, Default)]
pub struct Imagine {
	pub entity_id: String,
	/// An idea to open at, by id: `million`, `buildHouse`.
	pub idea: Option<String>,
}

impl Imagine {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self { entity_id: entity_id.into(), idea: None }
	}
}

/// The words every imagined future carries: an estimate, not advice.
pub(crate) const GUIDANCE: &str = "An estimate to imagine with, not advice. Tax uses this year's published rules for one earner, and pay and cost figures are published references. None of it is a recommendation of a job, product or investment.";

const SECONDARY_NOTE: Option<&str> = Some("reported, not official");
const OWN: &str = "own";

/// The kinds of change that can be added by hand, in the order offered.
const ADDABLE: [(ImagineChangeKind, &str, &str); 5] = [
	(ImagineChangeKind::Salary, "Different pay", "A new pay a year, before tax"),
	(ImagineChangeKind::ExtraIncome, "Something on the side", "Extra a month, before tax"),
	(ImagineChangeKind::NewCost, "A new monthly cost", "Such as a bigger home or a car"),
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

#[derive(Clone, Debug, Default, PartialEq)]
struct FormState {
	/// An idea id, or [`OWN`].
	picked: Option<String>,
	form: Form,
	problem: Option<String>,
}

#[derive(Clone, Default)]
struct DataState {
	start: Option<ImagineStartView>,
	start_failed: bool,
	kept: Vec<ImaginedScenario>,
	kept_loaded: bool,
	kept_failed: bool,
	run: Run,
	future: Option<ImaginedFutureView>,
	future_rev: u64,
	/// The request [`DataState::future`] was made from.
	asked: Option<ImagineRequest>,
	/// The kept future that is open, so keeping again changes it.
	kept_id: Option<String>,
	saving: bool,
	note: Option<String>,
}

#[derive(Clone)]
struct Screen {
	route: Imagine,
	base: ScreenBase,
	form: RwSignal<FormState>,
	data: RwSignal<DataState>,
}

impl Screen {
	fn active(&self) -> bool {
		let matches = matches!(
			self.base.navigation.current(),
			AppRoute::Imagine(route) if route.entity_id == self.route.entity_id
		);
		self.base.is_current(matches) && self.form.try_with_untracked(|_| ()).is_some()
	}

	fn pick(&self, idea: Option<&ImagineIdeaView>) {
		self.form.update(|f| pick_form(f, idea));
		self.data.update(|d| {
			d.future = None;
			d.asked = None;
			d.kept_id = None;
			d.run = Run::Idle;
		});
	}

	fn load(&self) {
		if !self.active() {
			return;
		}
		self.data.update(|d| d.start_failed = false);
		let screen = self.clone();
		tasks::spawn(async move {
			let start = screen
				.base
				.call(|c, t, e| async move { c.imagine_start(&t, &e).await })
				.await;
			if !screen.active() {
				return;
			}
			let initial_idea = match &start {
				Ok(start) if screen.form.with_untracked(|f| f.picked.is_none()) => screen
					.route
					.idea
					.as_deref()
					.and_then(|id| start.ideas.iter().find(|idea| idea.id == id))
					.cloned(),
				_ => None,
			};
			if let Some(idea) = &initial_idea {
				screen.form.update(|f| pick_form(f, Some(idea)));
			}
			screen.data.update(|d| {
				match start {
					Ok(start) => {
						if initial_idea.is_some() {
							d.future = None;
							d.asked = None;
							d.kept_id = None;
							d.run = Run::Idle;
						}
						d.start = Some(start);
					}
					Err(_) => d.start_failed = true,
				}
			});
		});
		let screen = self.clone();
		self.data.update(|d| d.kept_failed = false);
		tasks::spawn(async move {
			let result = screen
				.base
				.call(|c, t, e| async move { c.list_imagined(&t, &e).await })
				.await;
			if !screen.active() {
				return;
			}
			screen.data.update(|d| match result {
				Ok(rows) => {
					d.kept = rows;
					d.kept_loaded = true;
				}
				Err(_) => d.kept_failed = true,
			});
		});
	}

	fn imagine(&self) {
		if !self.active() || self.data.with_untracked(|d| d.run == Run::Pending) {
			return;
		}
		let Some(picked_id) = self.form.with_untracked(|f| f.picked.clone()) else {
			return;
		};
		let idea = self.data.with_untracked(|d| {
			d.start
				.as_ref()
				.and_then(|start| start.ideas.iter().find(|idea| idea.id == picked_id))
				.cloned()
		});
		let decimals = self.base.decimals();
		match self
			.form
			.with_untracked(|f| imagine_request(idea.as_ref(), &f.form, decimals))
		{
			Ok(request) => self.run(request),
			Err(problem) => self.form.update(|f| f.problem = Some(problem)),
		}
	}

	fn run(&self, request: ImagineRequest) {
		self.form.update(|f| f.problem = None);
		self.data.update(|d| {
			d.note = None;
			d.run = Run::Pending;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.base
				.call(|c, t, e| {
					let request = request.clone();
					async move { c.imagine_future(&t, &e, &request).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			let shown = result.is_ok();
			screen.data.update(|d| match result {
				Ok(future) => {
					d.future_rev = d.future_rev.wrapping_add(1);
					d.future = Some(future);
					d.asked = Some(request);
					d.run = Run::Idle;
				}
				Err(_) => d.run = Run::Failed,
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
			.data
			.with_untracked(|d| (d.asked.clone(), d.kept_id.clone(), d.saving));
		let Some(request) = request.filter(|_| !saving) else {
			return;
		};
		self.data.update(|d| d.saving = true);
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.base
				.call(|c, t, e| {
					let (request, id) = (request.clone(), id.clone());
					async move { c.save_imagined(&t, &e, &request, id.as_deref()).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.data.update(|d| {
				d.saving = false;
				match result {
					Ok(kept) => {
						d.note = Some(format!(
							"Kept “{}”. It’s at the top of this page to come back to.",
							kept.title
						));
						d.kept_id = kept.id.clone();
						d.kept.retain(|row| row.id != kept.id);
						d.kept.insert(0, kept);
					}
					Err(_) => d.note = Some("This future wasn’t kept. Try again.".into()),
				}
			});
		});
	}

	/// Opens a kept future and works it out again with today's money.
	fn open_kept(&self, scenario: &ImaginedScenario) {
		let Some(request) = scenario.request() else {
			self.data.update(|d| {
				d.note = Some(
					"That future can’t be read any more. Forget it and imagine it again.".into(),
				)
			});
			return;
		};
		let idea = request.idea_id.as_ref().and_then(|id| {
			self.data.with_untracked(|d| {
				d.start
					.as_ref()
					.and_then(|start| start.ideas.iter().find(|idea| &idea.id == id))
					.cloned()
			})
		});
		let decimals = self.base.decimals();
		self.form.update(|f| {
			pick_form(f, idea.as_ref());
			for (id, value) in &request.answers {
				let text = idea
					.as_ref()
					.and_then(|idea| idea.inputs.iter().find(|input| &input.id == id))
					.map(|input| answer_text(input, *value, decimals))
					.unwrap_or_else(|| value.to_string());
				f.form.answers.insert(id.clone(), text);
			}
			f.form.extra = request.changes.clone();
			f.form.gross = request
				.current_gross_annual_minor
				.map(|minor| plain_amount(minor, decimals))
				.unwrap_or_default();
			f.form.years = request.years.map(|y| y.to_string()).unwrap_or_default();
		});
		self.data.update(|d| {
			d.future = None;
			d.asked = None;
			d.run = Run::Idle;
			d.kept_id = scenario.id.clone();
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
				.base
				.call(|c, t, e| {
					let id = id.clone();
					async move { c.delete_imagined(&t, &e, &id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.data.update(|d| match result {
				Ok(()) => {
					d.kept.retain(|row| row.id.as_deref() != Some(id.as_str()));
					if d.kept_id.as_deref() == Some(id.as_str()) {
						d.kept_id = None;
					}
					d.note = Some("Forgotten.".into());
				}
				Err(_) => d.note = Some("That future wasn’t forgotten. Try again.".into()),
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
				.base
				.call(|c, t, e| {
					let request = request.clone();
					async move { c.save_goal(&t, &e, &request, None).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.data.update(|d| {
				d.note = Some(match result {
					Ok(saved) => format!(
						"“{}” is now a goal with its own envelope under Goals on your plan.",
						saved.goal.title
					),
					Err(_) => "The goal wasn’t set. Try again.".into(),
				})
			});
		});
	}
}

/// Opens an idea's form with its defaults filled in, or "Build your own".
fn pick_form(state: &mut FormState, idea: Option<&ImagineIdeaView>) {
	state.picked = Some(idea.map_or_else(|| OWN.to_owned(), |idea| idea.id.clone()));
	state.problem = None;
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
		"percent" => percent_text(value).trim_end_matches('%').to_owned(),
		"money" => plain_amount(value, decimals),
		_ => value.to_string(),
	}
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
			let text = form.answers.get(&input.id).map(|t| t.trim()).unwrap_or_default();
			if text.is_empty() {
				if input.kind == "money" {
					return Err(format!("{} needs an amount, such as 25000.", input.label));
				}
				continue;
			}
			let value = match input.kind.as_str() {
				"money" => number_field::amount(text, decimals, false),
				"percent" => parse_percent(text),
				_ => number_field::whole(text).filter(|v| *v >= 0),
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
	request.current_gross_annual_minor =
		planning::optional_money_example(&form.gross, decimals, "Today’s pay", "42000")?;
	if !form.years.trim().is_empty() {
		request.years = Some(planning::parse_whole_i32(
			&form.years,
			1..=50,
			"Look ahead 1 to 50 years.",
		)?);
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
		change.amount_minor = number_field::amount(draft.figure.trim(), decimals, false)
			.filter(|v| *v > 0)
			.ok_or("Give it an amount, such as 500.")?;
	}
	if kind == ImagineChangeKind::BigCost {
		let years = if draft.years.trim().is_empty() {
			10
		} else {
			planning::parse_whole_i32(&draft.years, 1..=100, "Say within how many years, 1 to 100.")?
		};
		change.months = Some(years * 12);
	}
	Ok(change)
}

/// A change as one short line: "Something on the side: £500.00 a month".
fn change_words(base: &ScreenBase, change: &ImaginedChangeInput) -> String {
	let figure = match change.kind {
		ImagineChangeKind::Salary => format!("{} a year", base.money(change.amount_minor)),
		ImagineChangeKind::ExtraIncome | ImagineChangeKind::NewCost => {
			format!("{} a month", base.money(change.amount_minor))
		}
		ImagineChangeKind::Raise | ImagineChangeKind::Lifestyle => {
			let sign = if change.bps > 0 { "+" } else { "" };
			format!("{sign}{}", percent_text(change.bps))
		}
		ImagineChangeKind::Pause => months_words(change.months.unwrap_or(0)),
		ImagineChangeKind::BigCost => format!(
			"{} within {}",
			base.money(change.amount_minor),
			months_words(change.months.unwrap_or(120))
		),
	};
	format!("{}: {figure}", sentence_case(&change.label))
}

#[component]
pub fn Page(route: &Imagine, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return planning::unavailable();
	};
	let generation = session.generation();
	let currency = ScreenBase::entity_currency(&session, &route.entity_id);
	let key = (&route.entity_id, generation);
	let screen = Screen {
		route: route.clone(),
		base: ScreenBase::new(&route.entity_id, navigation, &session, currency),
		form: remember_keyed(&key, FormState::default),
		data: remember_keyed(&key, DataState::default),
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load());

	let picked = screen.form.with(|f| f.picked.clone());
	let width_band = planning::chart_width_band();
	let (note, kept_el, start_notice, ideas_el, picked_idea, run_state, has_future, results_el) =
		screen.data.with(|data| {
			let start_notice = planning::load_notice(
				data.start.is_some(),
				data.start_failed,
				"Reading your money…",
				"Couldn’t read your budget to imagine with.",
				{
					let screen = screen.clone();
					move || screen.load()
				},
			);
			let picked_idea = picked.as_deref().and_then(|id| {
				data.start
					.as_ref()
					.and_then(|start| start.ideas.iter().find(|idea| idea.id == id))
					.cloned()
			});
			(
				data.note.as_deref().map(planning::status_line),
				kept(&screen, data),
				start_notice,
				data.start.as_ref().map(|s| ideas(&screen, picked.as_deref(), s)),
				picked_idea,
				data.run,
				data.future.is_some(),
				data.future.as_ref().map(|future| {
					results(&screen, data.future_rev, data.kept_id.is_some(), data.saving, width_band, future)
				}),
			)
		});
	let form_el = picked.is_some().then(|| {
		screen
			.form
			.with(|f| form(&screen, f, run_state, has_future, picked_idea.as_ref()))
	});
	let sections = [note, kept_el, start_notice, ideas_el, form_el, results_el]
		.into_iter()
		.flatten()
		.collect();

	planning::scroll_page(
		"max-w-[52rem]",
		Some(planning::back_to_more(navigation, &route.entity_id)),
		"Imagine",
		None,
		"Try on a different future. See the tax, the whole month and the years ahead it would mean, next to today.",
		sections,
	)
}

fn kept(screen: &Screen, data: &DataState) -> Option<Element> {
	if data.kept_failed {
		let screen = screen.clone();
		return planning::load_notice(true, true, "", En.prefs_futures_error(), move || {
			screen.load()
		});
	}
	(data.kept_loaded && !data.kept.is_empty()).then(|| {
		let rows: Vec<_> = data
			.kept
			.iter()
			.map(|row| {
				let money = |minor| format_minor_for_code(minor, &row.currency_code);
				let detail = format!(
					"{} a month in after tax, {} left over.",
					money(row.take_home_monthly_minor),
					money(row.left_over_monthly_minor)
				);
				let mut actions = vec![{
					let (screen, row) = (screen.clone(), row.clone());
					planning::action_labelled("Open", format!("Open {}", row.title), move || {
						screen.open_kept(&row)
					})
				}];
				if let Some(id) = row.id.clone() {
					let screen = screen.clone();
					actions.push(planning::forget_action(&row.title, move || {
						screen.forget(id.clone())
					}));
				}
				planning::saved_item_row(&row.title, &detail, true, true, actions)
			})
			.collect();
		planning::titled_list(
			Some("kept-futures"),
			"Futures you kept",
			"Futures you kept",
			None,
			rows,
			None,
		)
	})
}

/// The picture, colour and promise of an idea's card: what the card leads
/// to, not its title again.
fn idea_look(id: &str) -> (Icon, crate::theme::Hue, &'static str) {
	match id {
		"million" => (Icon::Wallet, crate::theme::MINT, "Pay after tax, and your month on it"),
		"raise" => (Icon::Up, crate::theme::SUN, "Your new take-home pay and your month"),
		"dreamJob" => (Icon::Books, crate::theme::SKY, "Another job's pay against your spending"),
		"footballer" => (Icon::Trophy, crate::theme::LIME, "A player's pay at each level, after tax"),
		"fourDayWeek" => (Icon::Recurring, crate::theme::TEAL, "Four days' pay against your spending"),
		"yearOff" => (Icon::Lock, crate::theme::GRAPE, "Months without pay against your savings"),
		"buildHouse" => (Icon::House, crate::theme::ORANGE, "Building costs against your savings"),
		"buildCity" => (Icon::Hammer, crate::theme::PINK, "A very big cost, and what it would take"),
		_ => (Icon::Pen, crate::theme::INDIGO, ""),
	}
}

/// One of today's figures on a small sticker: what it is, then the amount.
fn today_figure(label: &str, amount: String, hue: crate::theme::Hue, seed: i64) -> Element {
	let face = View()
		.class("w-full flex-row flex-wrap items-center justify-between gap-x-3 gap-y-0.5 px-3 py-2 min-[600px]:flex-col min-[600px]:items-start min-[600px]:justify-start")
		.child(Text(label.to_owned()).class("text-sm font-semibold"))
		.child(
			Text(amount)
				.class(crate::theme::FIGURES)
				.class("text-xl"),
		);
	// Full width on a phone, where three side by side cannot hold the
	// figures; a row of three from there up.
	View()
		.class("w-full min-w-0 min-[600px]:w-auto min-[600px]:grow min-[600px]:basis-[30%]")
		.child(crate::components::sketch::sticker(hue, seed, face))
}

fn ideas(screen: &Screen, picked: Option<&str>, start: &ImagineStartView) -> Element {
	let today = View()
		.role(Role::Group)
		.aria_label("Today")
		.class("w-full gap-2")
		.child(Text("Today, each scenario starts from").class("text-sm font-semibold"))
		.child(
			View()
				.class("w-full flex-row flex-wrap gap-3")
				.child(today_figure(
					"Comes in each month",
					screen.base.money(start.monthly_income_minor),
					crate::theme::MINT,
					31,
				))
				.child(today_figure(
					"Goes out each month",
					screen.base.money(start.monthly_spending_minor),
					crate::theme::PINK,
					32,
				))
				.child(today_figure(
					"In cash accounts",
					screen.base.money(start.cash_minor),
					crate::theme::SKY,
					33,
				)),
		);
	let tax = (!start.tax_supported)
		.then(|| hint("There are no tax rules for your country yet, so pay is shown before tax."));
	let options = start
		.ideas
		.iter()
		.map(|idea| {
			let (idea, screen) = (idea.clone(), screen.clone());
			let (icon, hue, promise) = idea_look(&idea.id);
			let detail = if promise.is_empty() { idea.title.clone() } else { promise.to_owned() };
			calm_forms::choice_card(&idea.question, &detail, icon, hue, None, picked == Some(idea.id.as_str()))
				.test_id(format!("idea-{}", idea.id))
				.on_press(move || screen.pick(Some(&idea)))
		})
		.chain(std::iter::once({
			let screen = screen.clone();
			calm_forms::choice_card(
				"What if… something else?",
				"Build your own from pay, costs and dreams",
				Icon::Pen,
				crate::theme::INDIGO,
				None,
				picked == Some(OWN),
			)
			.test_id("idea-own")
			.on_press(move || screen.pick(None))
		}))
		.collect::<Vec<_>>();
	View()
		.class("gap-4")
		.test_id("imagine-ideas")
		.child(today)
		.children(tax)
		.child(calm::section_heading("What if…?"))
		.child(planning::radio_list("Futures to imagine", "w-full flex-row flex-wrap gap-3", options))
}

#[inline(never)]
fn form_field(
	state: RwSignal<FormState>,
	label: &str,
	value: &str,
	kind: Option<Kind>,
	seed: i64,
	set: fn(&mut Form, String),
) -> Element {
	planning::input(label, value, kind, seed, move |text| {
		state.update(|s| {
			set(&mut s.form, text);
			s.problem = None;
		});
	})
}

fn choice_detail_words(base: &ScreenBase, choice: &ImagineChoiceView) -> String {
	match (
		choice.amount_minor,
		choice.reference_minor,
		&choice.reference_currency_code,
	) {
		(Some(amount), Some(reference), Some(code)) if code != &base.currency => format!(
			"{} a year ({} as reported)",
			base.money(amount),
			format_minor_for_code(reference, code)
		),
		(Some(amount), _, _) => format!("{} a year", base.money(amount)),
		(None, Some(reference), Some(code)) => {
			format!("{} a year (no exchange rate yet)", format_minor_for_code(reference, code))
		}
		_ => String::new(),
	}
}

fn idea_inputs(screen: &Screen, state: &FormState, idea: &ImagineIdeaView) -> Vec<Element> {
	let sig = screen.form;
	let mut rows = Vec::with_capacity(idea.inputs.len());
	for (index, field) in idea.inputs.iter().enumerate() {
		let id = field.id.clone();
		let value = state.form.answers.get(&id).map(String::as_str).unwrap_or("");
		if field.kind == "choice" {
			let chosen = value.parse::<usize>().unwrap_or(0);
			let options = field.choices.iter().enumerate().map(|(pos, choice)| {
				let id = id.clone();
				let detail = if field.id == "route" {
					choice
						.amount_minor
						.map(|amount| format!("About {} a square metre", screen.base.money(amount)))
						.unwrap_or_default()
				} else {
					choice_detail_words(&screen.base, choice)
				};
				let row = if detail.is_empty() {
					calm_forms::choice(&choice.label, pos == chosen)
				} else {
					calm_forms::choice_detail(&choice.label, &detail, pos == chosen)
				};
				row.on_press(move || {
					sig.update(|s| {
						s.form.answers.insert(id.clone(), pos.to_string());
					})
				})
			});
			rows.push(planning::labelled_radios(&field.label, options));
			continue;
		}
		let keyboard = planning::number_kind(&field.kind, &screen.base.currency, Sign::Signed);
		let label = match field.kind.as_str() {
			"percent" => format!("{} %", field.label),
			"months" => format!("{} (months)", field.label),
			_ => field.label.clone(),
		};
		let input = planning::input(&label, value, keyboard, 61 + index as i64, move |text| {
			sig.update(|s| {
				s.form.answers.insert(id.clone(), text);
				s.problem = None;
			});
		});
		rows.push(planning::with_hint(input, field.hint.as_deref()));
	}
	rows
}

fn extra_changes(screen: &Screen, state: &FormState) -> Element {
	let sig = screen.form;
	let f = |label: &str, val: &str, kb: Option<Kind>, seed: i64, set: fn(&mut Form, String)| {
		form_field(sig, label, val, kb, seed, set)
	};
	let added = (!state.form.extra.is_empty()).then(|| {
		View()
			.role(Role::List)
			.aria_label("Changes added")
			.children(state.form.extra.iter().enumerate().map(|(index, change)| {
				let words = change_words(&screen.base, change);
				View()
					.role(Role::ListItem)
					.class("relative flex-row items-center gap-3 py-2")
					.child(calm::row_rule(Rule::Light))
					.child(Text(words.clone()).class("min-w-0 flex-1 text-base"))
					.child(planning::action_labelled("Remove", format!("Remove {words}"), move || {
						sig.update(|s| {
							if index < s.form.extra.len() {
								s.form.extra.remove(index);
							}
						})
					}))
			}))
	});
	let draft = &state.form.draft;
	let kinds = ADDABLE.iter().map(|(kind, name, detail)| {
		let kind = *kind;
		calm_forms::choice_detail(name, detail, draft.kind == Some(kind)).on_press(move || {
			sig.update(|s| {
				s.form.draft.kind = Some(kind);
				s.problem = None;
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
			Some(Kind::percent(Sign::Signed))
		} else {
			screen.base.amount()
		};
		let years = (kind == ImagineChangeKind::BigCost).then(|| {
			f("Within how many years", &draft.years, Some(Kind::count()), 74, |f, v| {
				f.draft.years = v
			})
		});
		let decimals = screen.base.decimals();
		let add = calm::forward_action("Add this change").on_press(move || {
			sig.update(|s| match draft_change(&s.form.draft, decimals) {
				Ok(change) => {
					s.form.extra.push(change);
					s.form.draft = Draft::default();
					s.problem = None;
				}
				Err(problem) => s.problem = Some(problem),
			})
		});
		View()
			.class("gap-3")
			.child(f("Name it (optional)", &draft.label, None, 72, |f, v| {
				f.draft.label = v
			}))
			.child(f(figure_label, &draft.figure, keyboard, 73, |f, v| f.draft.figure = v))
			.children(years)
			.child(add.class("self-start"))
	});
	View()
		.class("gap-3")
		.test_id("imagine-changes")
		.child(Text("Add to it").class("text-base font-semibold"))
		.children(added)
		.child(planning::radio_list("Kind of change", "gap-0", kinds))
		.children(fields)
}

fn form(
	screen: &Screen,
	state: &FormState,
	run_state: Run,
	has_future: bool,
	idea: Option<&ImagineIdeaView>,
) -> Element {
	let sig = screen.form;
	let f = |label: &str, val: &str, kb: Option<Kind>, seed: i64, set: fn(&mut Form, String)| {
		form_field(sig, label, val, kb, seed, set)
	};
	let heading = idea.map_or("Build your own future", |idea| idea.question.as_str());
	// Once a future is shown, keeping it is the one primary action and
	// imagining again steps back to a secondary button.
	let run = {
		let screen = screen.clone();
		let busy = run_state == Run::Pending;
		if has_future {
			SketchButton(if busy { "Imagining…" } else { "Imagine it again" })
				.class("self-start min-[600px]:w-auto")
				.unavailable(busy.then_some("Imagining this future now."))
				.on_press(move || screen.imagine())
		} else {
			planning::primary("Imagine it", "Imagining…", busy, move || screen.imagine())
		}
	};
	let failed = {
		let screen = screen.clone();
		planning::run_failed(
			run_state,
			"Couldn’t work this future out. Check the figures and try again.",
			move || screen.imagine(),
		)
	};
	View()
		.class("w-full gap-4")
		.test_id("imagine-form")
		.child(calm::section_heading(heading))
		.children(idea.and_then(|idea| idea.caution.as_deref()).map(hint))
		.children(idea.map(|idea| idea_inputs(screen, state, idea)).unwrap_or_default())
		.child(extra_changes(screen, state))
		.child(planning::with_hint(
			f(
				"Your pay today, a year before tax (optional)",
				&state.form.gross,
				screen.base.amount(),
				75,
				|f, v| f.gross = v,
			),
			Some("Left blank, it’s worked back from the money that comes in."),
		))
		.child(f(
			"Years to look ahead (optional)",
			&state.form.years,
			Some(Kind::count()),
			76,
			|f, v| f.years = v,
		))
		.children(state.problem.clone().map(entry_form::error_text))
		.child(run)
		.children(failed)
}

fn tax_sentence(base: &ScreenBase, pay: &TakeHomeView) -> String {
	if !pay.supported {
		return format!(
			"On {} a year, nothing is taken off here: there are no tax rules for your country yet.",
			base.money(pay.gross_annual_minor)
		);
	}
	format!(
		"On {} a year before tax, about {} goes in tax and {} in contributions: {} of it. Of each extra {} earned, about {} would be yours to keep.",
		base.money(pay.gross_annual_minor),
		base.money(pay.tax_minor),
		base.money(pay.contributions_minor),
		percent_text(pay.effective_rate_bps),
		base.money(10_000),
		base.money(10_000 - pay.marginal_rate_bps),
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
				.and_then(|w| w.document())
				.and_then(|d| d.query_selector(&format!("[data-testid=\"{test_id}\"]")).ok().flatten())
			{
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

fn budget(base: &ScreenBase, future: &ImaginedFutureView) -> Element {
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
			if minor < 0 { format!("{} short", base.money(-minor)) } else { base.money(minor) }
		};
		let today = amount(line.today_minor);
		let change = line.imagined_minor - line.today_minor;
		let taken = if line.section == "deduction" { "taken off pay, " } else { "" };
		let secondary = match change.cmp(&0) {
			std::cmp::Ordering::Equal => format!("{taken}today {today}, the same"),
			std::cmp::Ordering::Greater => format!("{taken}today {today}, {} more", base.money(change)),
			std::cmp::Ordering::Less => format!("{taken}today {today}, {} less", base.money(-change)),
		};
		rows.push(calm::data_row(&line.label, Some(hint(&secondary)), &amount(line.imagined_minor)));
	}
	if !rows.is_empty() {
		view = view.child(View().role(Role::List).aria_label(last).children(rows));
	}
	view
}

fn big_cost(screen: &Screen, outcome: &BigCostOutcomeView) -> Element {
	let base = &screen.base;
	let when = |month: Option<i32>| match month {
		Some(0) | Some(1) => "straight away".to_owned(),
		Some(month) => format!("in about {}", months_words(month)),
		None => "not within 100 years".to_owned(),
	};
	let sentences = vec![
		format!("{} costs {}.", sentence_case(&outcome.label), base.money(outcome.amount_minor)),
		format!(
			"With today’s money it would be paid for {}. In this future, {}.",
			when(outcome.month_on_todays_path),
			when(outcome.month_on_imagined_path)
		),
		format!(
			"Having it within {} takes about {} a month put aside, and pay of about {} a year before tax.",
			months_words(outcome.target_months),
			base.money(outcome.monthly_saving_needed_minor),
			base.money(outcome.gross_annual_needed_minor)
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
		.children(planning::body_lines(sentences))
		.child(goal)
}

fn chart_view(base: &ScreenBase, future: &ImaginedFutureView) -> Element {
	let labels: Vec<String> = future
		.years
		.iter()
		.map(|year| planning::year_label(year.year, 1, true))
		.collect();
	let today: Vec<i64> = future.years.iter().map(|y| y.today_net_worth_minor).collect();
	let imagined: Vec<i64> = future.years.iter().map(|y| y.imagined_net_worth_minor).collect();
	let years = future.years.last().map_or(0, |year| year.year);
	let words = format!(
		"What you own minus what you owe over {years} years: {} as things are, {} in this future.",
		base.money(today.last().copied().unwrap_or(0)),
		base.money(imagined.last().copied().unwrap_or(0)),
	);
	planning::chart_section(
		"The years ahead",
		LineChart::new("imagine-net-worth", words, base.currency.clone(), labels)
			.series(Series::new("As things are", today, GRAPE).stroke(Stroke::Dashed))
			.series(Series::new("Imagined", imagined, PINK))
			.now(0)
			.render(),
	)
}

fn results(
	screen: &Screen,
	future_rev: u64,
	has_kept_id: bool,
	saving: bool,
	width_band: u8,
	future: &ImaginedFutureView,
) -> Element {
	let base = &screen.base;
	let today = future.take_home_today_minor();
	let imagined = future.take_home_imagined_minor();
	let difference = imagined - today;
	let compared = match difference.signum() {
		1 => format!("{} more than today’s {}.", base.money(difference), base.money(today)),
		-1 => format!("{} less than today’s {}.", base.money(-difference), base.money(today)),
		_ => format!("The same as today’s {}.", base.money(today)),
	};
	let left = future.left_over_imagined_minor();
	let left_words = if left >= 0 {
		format!(
			"After everything, {} a month would be left over (today {}).",
			base.money(left),
			base.money(future.left_over_today_minor())
		)
	} else {
		format!(
			"After everything, the month would be {} short (today {} left over).",
			base.money(-left),
			base.money(future.left_over_today_minor())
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
			base.money(future.today_gross_annual_minor)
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
					Some(hint(&format!("a year · today {}", base.money(today)))),
					&base.money(line.annual_minor),
				)
			}))
	});
	let big_costs = (!future.big_costs.is_empty()).then(|| {
		View()
			.class("gap-1")
			.test_id("imagined-dreams")
			.child(calm::section_heading("What the dream takes"))
			.children(future.big_costs.iter().map(|outcome| big_cost(screen, outcome)))
	});
	let budget_el = crate::services::display::memo((future_rev, &base.currency), || budget(base, future));
	let chart_el = (future.years.len() > 1).then(|| {
		crate::services::display::memo((future_rev, width_band, &base.currency), || chart_view(base, future))
	});
	let keep = {
		let screen = screen.clone();
		planning::primary(
			if has_kept_id { "Keep the changes" } else { "Keep this future" },
			"Keeping…",
			saving,
			move || screen.keep(),
		)
	};
	let footer_el = crate::services::display::memo(future_rev, || {
		planning::footer(&future.notes, &future.sources, &[], SECONDARY_NOTE, GUIDANCE)
	});
	View()
		.class("gap-6")
		.test_id("imagined-future")
		.child(
			View()
				.class("gap-2")
				.child(calm::headline("Coming in each month, after tax", &base.money(imagined)))
				.child(Text(compared).class("text-base"))
				.child(Text(left_words).class("text-base"))
				.children(short),
		)
		.child(
			View()
				.class("gap-1")
				.test_id("imagined-tax")
				.child(calm::section_heading("The tax it would mean"))
				.child(Text(tax_sentence(base, &future.take_home_imagined)).class("text-base"))
				.children(deductions)
				.children(estimated),
		)
		.child(budget_el)
		.children(big_costs)
		.children(chart_el)
		.child(keep)
		.child(footer_el)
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

		assert_eq!(draft_change(&Draft::default(), 2).unwrap_err(), "Pick what changes.");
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
