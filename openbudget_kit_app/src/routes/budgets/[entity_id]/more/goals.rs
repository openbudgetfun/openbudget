//! Goals: "Set a new goal" from a template or the budget's own habits, what
//! it takes each month, where that could come from in the person's own
//! spending, and ways to earn more that they say they would enjoy.
//!
//! Every figure is the server's arithmetic. Pay figures and ways to earn
//! more are general information with their sources; investing shows growth
//! only as illustrations and never names a product. The screen says so.

use std::collections::BTreeMap;

use openbudget_messages::En;
use openbudget_messages::Messages;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use crate::remember_keyed;
use leptoskit_router::Route;
use openbudget_money::format_minor_for_code;
use openbudget_money::Sign;
use openbudget_api::{
	GoalInputView, GoalPlanRequest, GoalPlanView, GoalStartView, GoalTemplateView, IncomeIdeaView,
	IncomeIdeasView, LifeGoalKind, LifeGoalView, PayBenchmarkView,
};

use crate::components::calm::{self, Rule};
use crate::components::calm_forms;
use crate::components::entry_form;
use crate::components::ledger_icons::Icon;
use crate::components::number_field::{self, Kind};
use crate::components::planning::{self, Run, ScreenBase, hint, months_words, percent_text};
use crate::routes::{Navigation, Plan, Route as AppRoute};
use crate::services::{session, tasks};

#[derive(Route, Clone, Debug, PartialEq, Default)]
pub struct Goals {
	pub entity_id: String,
	/// A template to open at, by kind: `travel`, `firstHome`.
	pub kind: Option<String>,
	/// `1` right after setting up a budget: offers to skip to the plan.
	pub welcome: Option<String>,
}

impl Goals {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self { entity_id: entity_id.into(), kind: None, welcome: None }
	}

	/// "Set a new goal" as the last step of setting up a budget.
	pub fn welcome(entity_id: impl Into<String>) -> Self {
		Self { welcome: Some("1".into()), ..Self::new(entity_id) }
	}
}

/// The words every plan and idea carries: general information, not advice.
pub(crate) const GUIDANCE: &str = "Guidance, not advice. These figures come from your own spending and published sources. They are not a recommendation of any investment, product or job.";

const SECONDARY_NOTE: Option<&str> = Some("read through a summary");

#[derive(Clone, Debug, Default, PartialEq)]
struct GoalForm {
	title: String,
	/// Typed answers by input id.
	answers: BTreeMap<String, String>,
	months: String,
	saved: String,
	growth: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct FormState {
	picked: Option<LifeGoalKind>,
	form: GoalForm,
	problem: Option<String>,
}

#[derive(Clone, Default)]
struct DataState {
	start: Option<GoalStartView>,
	start_failed: bool,
	goals: Vec<LifeGoalView>,
	goals_loaded: bool,
	goals_failed: bool,
	run: Run,
	plan: Option<GoalPlanView>,
	saving: bool,
	saved: Option<String>,
	ideas: Option<IncomeIdeasView>,
	ideas_failed: bool,
	saving_sector: bool,
	/// Question keys being answered now.
	answering: Vec<String>,
	note: Option<String>,
}

#[derive(Clone)]
struct Screen {
	route: Goals,
	base: ScreenBase,
	form: RwSignal<FormState>,
	data: RwSignal<DataState>,
}

impl Screen {
	fn active(&self) -> bool {
		let matches = matches!(
			self.base.navigation.current(),
			AppRoute::Goals(route) if route.entity_id == self.route.entity_id
		);
		self.base.is_current(matches) && self.form.try_with_untracked(|_| ()).is_some()
	}

	fn pick(&self, template: &GoalTemplateView) {
		self.form.update(|form| pick_form(form, template));
		self.data.update(|data| {
			data.plan = None;
			data.saved = None;
			data.run = Run::Idle;
		});
	}

	fn load(&self) {
		if !self.active() {
			return;
		}
		self.data.update(|d| {
			d.start_failed = false;
			d.ideas_failed = false;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let start = screen
				.base
				.call(|c, t, e| async move { c.goal_start(&t, &e).await })
				.await;
			if !screen.active() {
				return;
			}
			let initial_template = match &start {
				Ok(start) if screen.form.with_untracked(|f| f.picked.is_none()) => screen
					.route
					.kind
					.as_deref()
					.and_then(LifeGoalKind::from_key)
					.and_then(|kind| start.templates.iter().find(|t| t.kind == kind))
					.cloned(),
				_ => None,
			};
			if let Some(template) = &initial_template {
				screen.form.update(|f| pick_form(f, template));
			}
			screen.data.update(|d| {
				match start {
					Ok(start) => {
						if initial_template.is_some() {
							d.plan = None;
							d.saved = None;
							d.run = Run::Idle;
						}
						d.start = Some(start);
					}
					Err(_) => d.start_failed = true,
				}
			});
		});
		let screen = self.clone();
		self.data.update(|d| d.goals_failed = false);
		tasks::spawn(async move {
			let result = screen
				.base
				.call(|c, t, e| async move { c.list_goals(&t, &e).await })
				.await;
			if !screen.active() {
				return;
			}
			screen.data.update(|d| match result {
				Ok(rows) => {
					d.goals = rows;
					d.goals_loaded = true;
				}
				Err(_) => d.goals_failed = true,
			});
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let ideas = screen
				.base
				.call(|c, t, e| async move { c.income_ideas(&t, &e).await })
				.await;
			if !screen.active() {
				return;
			}
			screen.data.update(|d| match ideas {
				Ok(ideas) => d.ideas = Some(ideas),
				Err(_) => d.ideas_failed = true,
			});
		});
	}

	fn plan(&self) {
		if !self.active() || self.data.with_untracked(|d| d.run == Run::Pending) {
			return;
		}
		let decimals = self.base.decimals();
		let request = self
			.form
			.with_untracked(|f| f.picked.map(|kind| goal_request(kind, &f.form, decimals)));
		let request = match request {
			Some(Ok(request)) => request,
			Some(Err(problem)) => {
				self.form.update(|f| f.problem = Some(problem));
				return;
			}
			None => return,
		};
		self.form.update(|f| f.problem = None);
		self.data.update(|d| {
			d.saved = None;
			d.run = Run::Pending;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.base
				.call(|c, t, e| {
					let request = request.clone();
					async move { c.plan_goal(&t, &e, &request).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.data.update(|d| match result {
				Ok(plan) => {
					d.plan = Some(plan);
					d.run = Run::Idle;
				}
				Err(_) => d.run = Run::Failed,
			});
		});
	}

	fn save(&self) {
		if !self.active() || self.data.with_untracked(|d| d.saving) {
			return;
		}
		let decimals = self.base.decimals();
		let Some(Ok(request)) = self
			.form
			.with_untracked(|f| f.picked.map(|kind| goal_request(kind, &f.form, decimals)))
		else {
			return;
		};
		self.form.update(|f| f.problem = None);
		self.data.update(|d| d.saving = true);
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
			let failed = result.is_err();
			screen.data.update(|d| {
				d.saving = false;
				if let Ok(saved) = result {
					let name = saved
						.envelope_name
						.clone()
						.unwrap_or_else(|| saved.goal.title.clone());
					d.saved = Some(format!(
						"Saved. “{name}” has its own envelope under Goals on your plan, aiming for {} by {}.",
						format_minor_for_code(saved.goal.target_minor, &saved.goal.currency_code),
						calm_forms::display_date(&saved.goal.target_date),
					));
					d.goals.retain(|row| row.goal.id != saved.goal.id);
					d.goals.push(saved);
				}
			});
			if failed {
				screen.form.update(|f| f.problem = Some("The goal wasn’t saved. Try again.".into()));
			}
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
					async move { c.delete_goal(&t, &e, &id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.data.update(|d| match result {
				Ok(()) => {
					d.goals.retain(|row| row.goal.id.as_deref() != Some(id.as_str()));
					d.note = Some(
						"Goal forgotten. Its envelope and any money in it are still on your plan."
							.into(),
					);
				}
				Err(_) => d.note = Some("That goal wasn’t forgotten. Try again.".into()),
			});
		});
	}

	/// Keeps a yes or no, then reads the plan or ideas again so the answer shows in them.
	fn answer(&self, key: String, yes: bool) {
		if !self.active() || self.data.with_untracked(|d| d.answering.contains(&key)) {
			return;
		}
		self.data.update(|d| d.answering.push(key.clone()));
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.base
				.call(|c, t, e| {
					let key = key.clone();
					async move { c.answer_goal_question(&t, &e, &key, yes).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			let replan = result.is_ok() && screen.data.with_untracked(|d| d.plan.is_some());
			screen.data.update(|d| {
				d.answering.retain(|pending| pending != &key);
				match result {
					Ok(_) => {
						if let Some(plan) = d.plan.as_mut() {
							for q in &mut plan.spending_questions {
								if q.question_key == key {
									q.enjoys = Some(yes);
								}
							}
						}
						if let Some(ideas) = d.ideas.as_mut() {
							for idea in &mut ideas.ideas {
								if idea.question_key == key {
									idea.enjoys = Some(yes);
								}
							}
							ideas.ideas.sort_by_key(|idea| rank(idea.enjoys));
						}
					}
					Err(_) => d.note = Some("That answer wasn’t kept. Try again.".into()),
				}
			});
			if replan && key.starts_with("spending.") {
				screen.plan();
			}
		});
	}

	fn set_sector(&self, id: Option<String>) {
		if !self.active() || self.data.with_untracked(|d| d.saving_sector) {
			return;
		}
		self.data.update(|d| {
			d.saving_sector = true;
			d.note = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.base
				.call(|c, t, e| {
					let id = id.clone();
					async move { c.set_goal_sector(&t, &e, id.as_deref()).await }
				})
				.await;
			if screen.active() {
				screen.data.update(|d| {
					d.saving_sector = false;
					if result.is_err() {
						d.note = Some(En.prefs_sector_error().to_owned());
					} else if let Some(ideas) = d.ideas.as_mut() {
						ideas.sector_id = id;
					}
				});
			}
		});
	}
}

/// Enjoyed first, then not yet asked, then not for them.
fn rank(enjoys: Option<bool>) -> u8 {
	match enjoys {
		Some(true) => 0,
		None => 1,
		Some(false) => 2,
	}
}

/// Opens a template's form with its defaults filled in.
fn pick_form(state: &mut FormState, template: &GoalTemplateView) {
	state.picked = Some(template.kind);
	state.problem = None;
	state.form = GoalForm {
		title: if template.kind == LifeGoalKind::Custom {
			String::new()
		} else {
			template.title.clone()
		},
		answers: template
			.inputs
			.iter()
			.filter_map(|input| Some((input.id.clone(), default_text(input, input.default_value?))))
			.collect(),
		months: template.default_months.to_string(),
		saved: String::new(),
		growth: String::new(),
	};
}

fn default_text(input: &GoalInputView, value: i64) -> String {
	match input.kind.as_str() {
		"percent" => percent_text(value),
		_ => value.to_string(),
	}
	.trim_end_matches('%')
	.to_owned()
}

/// The request a filled form makes, or what is missing.
fn goal_request(kind: LifeGoalKind, form: &GoalForm, decimals: u8) -> Result<GoalPlanRequest, String> {
	let mut request = GoalPlanRequest::new(kind);
	let title = form.title.trim();
	if title.is_empty() {
		return Err("Give the goal a name.".into());
	}
	if title.chars().count() > 80 {
		return Err("Keep the name to 80 characters.".into());
	}
	request.title = Some(title.to_owned());
	for (id, text) in &form.answers {
		let text = text.trim();
		if text.is_empty() {
			continue;
		}
		let value = match id.as_str() {
			"trips" | "months" => number_field::whole(text).filter(|v| *v >= 0),
			"depositPercent" => planning::parse_percent(text).filter(|v| (0..=10_000).contains(v)),
			_ => number_field::amount(text, decimals, false),
		};
		let Some(value) = value else {
			return Err(match id.as_str() {
				"trips" | "months" => "Use a whole number, such as 10.".into(),
				"depositPercent" => "The deposit needs a percentage, such as 10.".into(),
				_ => "Amounts need a figure, such as 2500.".into(),
			});
		};
		request.answers.insert(id.clone(), value);
	}
	request.months = Some(planning::parse_whole_i32(&form.months, 1..=600, "Pick 1 to 600 months.")?);
	request.saved_minor =
		planning::optional_money_example(&form.saved, decimals, "What you’ve saved", "500")?;
	if !form.growth.trim().is_empty() {
		request.growth_bps = Some(
			planning::parse_percent(&form.growth)
				.filter(|bps| (0..=2_000).contains(bps))
				.map(|bps| bps as i32)
				.ok_or_else(|| "Growth needs a percentage from 0 to 20.".to_owned())?,
		);
	}
	Ok(request)
}

#[component]
pub fn Page(route: &Goals, navigation: &Navigation) -> Element {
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

	let welcome = route.welcome.is_some().then(|| {
		let (navigation, entity_id) = (navigation.clone(), route.entity_id.clone());
		View()
			.class("gap-2")
			.child(Text("Your budget is ready. What would you like your money to do? Set a goal, or go straight to your plan.").class("text-base"))
			.child(
				calm::action("Not now, open my plan")
					.class("self-start")
					.on_press(move || navigation.replace(Plan::new(entity_id.clone()))),
			)
	});
	let back = route
		.welcome
		.is_none()
		.then(|| planning::back_to_more(navigation, &route.entity_id).class("self-start"));

	let picked = screen.form.with(|form| form.picked);
	let (note, saved, start_notice, choose, picked_template, run, plan_el, earn) =
		screen.data.with(|data| {
			let start_notice = planning::load_notice(
				data.start.is_some(),
				data.start_failed,
				"Reading your spending…",
				"Couldn’t read your budget for goals.",
				{
					let screen = screen.clone();
					move || screen.load()
				},
			);
			let picked_template = picked.and_then(|kind| {
				data.start
					.as_ref()
					.and_then(|start| start.templates.iter().find(|t| t.kind == kind))
					.cloned()
			});
			(
				data.note.as_deref().map(planning::status_line),
				saved_goals(&screen, data),
				start_notice,
				data.start.as_ref().map(|s| new_goal(&screen, picked, s)),
				picked_template,
				data.run,
				data.plan.as_ref().map(|p| plan_results(&screen, data, p)),
				earn_more(&screen, data),
			)
		});
	let form_el = picked_template
		.as_ref()
		.map(|template| screen.form.with(|form| goal_form(&screen, form, run, template)));
	let sections = [note, saved, start_notice, choose, form_el, plan_el, Some(earn)]
		.into_iter()
		.flatten()
		.collect();

	planning::scroll_page(
		"max-w-[48rem]",
		back,
		"Goals",
		welcome,
		"Pick something you want your money to do. OpenBudget works out what it takes each month from your own spending, and where the money could come from.",
		sections,
	)
}

fn pace_sentence(base: &ScreenBase, pace: &str, needed: i64, trimmed: bool) -> String {
	match pace {
		"reached" => "Already saved.".into(),
		"onTrack" => "Your spare money each month covers it.".into(),
		"needsTrims" => format!(
			"{} a month is more than you have spare now. Trimming some spending would cover it.",
			base.money(needed)
		),
		_ if trimmed => format!(
			"{} a month is more than you have spare, even after trims. It needs more income too.",
			base.money(needed)
		),
		_ => format!(
			"{} a month is more than you have spare. It needs more income too.",
			base.money(needed)
		),
	}
}

fn saved_goals(screen: &Screen, data: &DataState) -> Option<Element> {
	if data.goals_failed {
		let screen = screen.clone();
		return planning::load_notice(true, true, "", En.prefs_goals_error(), move || {
			screen.load()
		});
	}
	if !data.goals_loaded {
		return None;
	}
	if data.goals.is_empty() {
		return Some(no_goals_yet());
	}
	let wide = crate::navigation::full_sidebar_width();
	let cards: Vec<_> = data
		.goals
		.iter()
		.enumerate()
		.map(|(index, row)| {
			let goal = &row.goal;
			let money = |minor| format_minor_for_code(minor, &goal.currency_code);
			let by = calm_forms::display_date(&goal.target_date);
			let detail = if row.pace == "reached" {
				format!("{} saved. Reached.", money(row.saved_minor))
			} else {
				format!(
					"{} of {} saved. {} a month until {by}, {} from now.",
					money(row.saved_minor),
					money(goal.target_minor),
					money(row.monthly_needed_minor),
					months_words(row.months_left),
				)
			};
			// Where the pace stands, in the card's own words.
			let (pace_words, pace_hue) = match row.pace.as_str() {
				"reached" => ("Reached", crate::theme::MINT),
				"onTrack" => ("On track", crate::theme::MINT),
				_ => ("Needs more each month", crate::theme::SUN),
			};
			let (chip_bg, chip_ink) = pace_hue.badge();
			let pace_chip = View()
				.class("shrink-0 flex-row items-center gap-1 rounded-md border px-2 py-0.5")
				.class(tone_class("border", pace_hue.pen))
				.class(tone_class("bg", chip_bg))
				.test_id("goal-pace")
				.child(
					Text(pace_words)
						.class("text-[0.8125rem] font-bold")
						.class(tone_class("text", chip_ink)),
				);
			let next_month = (row.pace != "reached")
				.then(|| row.saved_minor.max(0).saturating_add(row.monthly_needed_minor.max(0)));
			let forget = goal.id.clone().map(|id| {
				let screen = screen.clone();
				planning::forget_action(&goal.title, move || screen.forget(id.clone()))
			});
			let (icon, hue) = goal_look(goal.kind);
			// The share saved is the card's headline; the one thing to do
			// next is to give the goal's envelope money on the plan.
			let share = if goal.target_minor <= 0 {
				100
			} else {
				row.saved_minor.clamp(0, goal.target_minor) * 100 / goal.target_minor
			};
			let assign = goal.envelope_id.clone().map(|envelope| {
				let navigation = screen.base.navigation.clone();
				let entity_id = screen.route.entity_id.clone();
				crate::components::sketch::SketchButton(En.goals_assign())
					.on_press(move || {
						let mut plan = Plan::new(entity_id.clone());
						plan.cat = Some(envelope.clone());
						navigation.navigate(plan);
					})
			});
			let face = View()
				.class("w-full gap-2 p-4")
				.child(
					View()
						.class("w-full flex-row items-center gap-3")
						.child(
							View()
								.aria_hidden(true)
								.class("size-9 shrink-0 items-center justify-center rounded-lg")
								.class(tone_class("bg", crate::theme::PAPER))
								.child(icon.draw("size-5", hue.pen)),
						)
						.child(Text(goal.title.clone()).class("min-w-0 flex-1 text-base font-semibold"))
						.child(
							Text(format!("{share}%"))
								.class(crate::theme::FIGURES)
								.class("text-2xl font-bold")
								.class(tone_class("text", hue.pen)),
						),
				)
				.child(progress(row.saved_minor, goal.target_minor, next_month, hue))
				.child(
					View()
						.class("w-full flex-row flex-wrap items-center justify-between gap-2")
						.child(pace_chip)
						.children(next_month.filter(|_| goal.target_minor > 0).map(|next| {
							let after = (next.min(goal.target_minor) as i128 * 100 / goal.target_minor as i128) as i64;
							Text(format!("{after}% after next month"))
								.class("text-[0.8125rem]")
								.class(crate::theme::TEXT_INK_2)
						})),
				)
				.child(
					Text(detail)
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				)
				.child(
					View()
						.class("mt-1 w-full flex-row flex-wrap items-center gap-x-4 gap-y-2")
						.children(assign)
						.children(forget),
				);
			let card = crate::components::sketch::sticker(hue, 61 + index as i64, face);
			View()
				.role(Role::ListItem)
				.class(if wide { "min-w-0 flex-1 basis-[18rem]" } else { "w-full" })
				.child(card)
		})
		.collect();
	let total_hint = "Each goal is an envelope under Goals on your plan. Assign money to it there; what’s in it counts as saved.";
	// Totals only when every goal counts in one currency.
	let one_currency = data
		.goals
		.first()
		.map(|row| row.goal.currency_code.clone())
		.filter(|code| data.goals.iter().all(|row| &row.goal.currency_code == code));
	let summary = one_currency.map(|code| {
		let money = |minor| format_minor_for_code(minor, &code);
		let saved: i64 = data.goals.iter().map(|row| row.saved_minor.max(0)).sum();
		let target: i64 = data.goals.iter().map(|row| row.goal.target_minor.max(0)).sum();
		let monthly: i64 = data
			.goals
			.iter()
			.filter(|row| row.pace != "reached")
			.map(|row| row.monthly_needed_minor.max(0))
			.sum();
		let figure = |value: String, words: &str| {
			View()
				.class("min-w-[9rem] gap-0.5")
				.child(
					Text(value)
						.class(crate::theme::FIGURES)
						.class("text-xl font-bold"),
				)
				.child(
					Text(words.to_owned())
						.class("text-[0.8125rem]")
						.class(crate::theme::TEXT_INK_2),
				)
		};
		View()
			.test_id("goals-summary")
			.class("w-full flex-row flex-wrap gap-x-8 gap-y-2 rounded-lg border px-4 py-3")
			.class(crate::theme::BORDER_RULE)
			.class(crate::theme::BG_PAPER)
			.child(figure(money(saved), "saved so far"))
			.child(figure(money(target), "aimed for in all"))
			.child(figure(money(monthly), "a month across goals"))
	});
	Some(
		View()
			.test_id("your-goals")
			.class("w-full gap-3")
			.child(calm::section_heading("Your goals"))
			.children(summary)
			.child(
				View()
					.role(Role::List)
					.aria_label("Your goals")
					.class("w-full flex-row flex-wrap items-stretch gap-4")
					.children(cards),
			)
			.child(
				Text(total_hint)
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2),
			),
	)
}

/// How far a goal is towards its target, in twentieths of its width, and,
/// paler beyond it, where `next` (a month more) would put it.
fn progress(saved: i64, target: i64, next: Option<i64>, hue: crate::theme::Hue) -> Element {
	const WIDTHS: [&str; 21] = [
		"w-0", "w-[5%]", "w-[10%]", "w-[15%]", "w-[20%]", "w-[25%]", "w-[30%]", "w-[35%]", "w-[40%]",
		"w-[45%]", "w-[50%]", "w-[55%]", "w-[60%]", "w-[65%]", "w-[70%]", "w-[75%]", "w-[80%]",
		"w-[85%]", "w-[90%]", "w-[95%]", "w-full",
	];
	let step_of = |saved: i64| {
		if target <= 0 {
			20
		} else {
			// The nearest twentieth, so the bar sits as close as it can to
			// the percentage written beside it; only a goal reached fills it.
			let near = ((saved.clamp(0, target) as i128 * 20 + target as i128 / 2) / target as i128) as usize;
			if saved < target { near.min(19) } else { 20 }
		}
	};
	let step = step_of(saved);
	let ahead = next.map_or(0, |next| step_of(next).saturating_sub(step));
	View()
		.aria_hidden(true)
		.class("h-3 w-full flex-row overflow-hidden rounded-sm border")
		.class(tone_class("border", hue.pen))
		.class(tone_class("bg", crate::theme::PAPER))
		.child(
			View()
				.class("h-full rounded-sm")
				.class(WIDTHS[step])
				.class(tone_class("bg", hue.pen)),
		)
		.children((ahead > 0).then(|| {
			View()
				.class("h-full")
				.class(WIDTHS[ahead])
				.class(tone_class("bg", hue.fill))
				.test_id("goal-next-month")
		}))
}

/// Before the first goal: a faint card where goals will sit.
fn no_goals_yet() -> Element {
	View()
		.test_id("no-goals-yet")
		.class("w-full flex-row items-center gap-3 rounded-xl border-2 px-4 py-4")
		.class(crate::theme::BORDER_RULE)
		.child(
			View()
				.aria_hidden(true)
				.class("h-2.5 w-24 shrink-0 rounded-sm")
				.class(tone_class("bg", crate::theme::MINT.wash)),
		)
		.child(
			Text("Your goals show here, each with how far along it is and what it takes a month.")
				.class("min-w-0 flex-1 text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
}

/// The picture and colour a goal's card wears.
fn goal_look(kind: LifeGoalKind) -> (Icon, crate::theme::Hue) {
	match kind {
		LifeGoalKind::Travel => (Icon::ArrowRight, crate::theme::SKY),
		LifeGoalKind::Invest => (Icon::Reflect, crate::theme::GRAPE),
		LifeGoalKind::SavingsTarget => (Icon::Wallet, crate::theme::MINT),
		LifeGoalKind::HomeForFamily => (Icon::HouseHeart, crate::theme::PINK),
		LifeGoalKind::FirstHome => (Icon::House, crate::theme::ORANGE),
		LifeGoalKind::EmergencyFund => (Icon::Lock, crate::theme::TEAL),
		LifeGoalKind::Custom => (Icon::Pen, crate::theme::INDIGO),
	}
}

/// Every goal as a card, the ones the budget's spending points to first,
/// marked as suggested and saying why in place of the example.
fn new_goal(screen: &Screen, picked: Option<LifeGoalKind>, start: &GoalStartView) -> Element {
	let suggested = |kind: LifeGoalKind| start.suggestions.iter().find(|s| s.kind == kind);
	let mut templates = start.templates.clone();
	templates.sort_by_key(|t| suggested(t.kind).is_none());
	let cards = templates
		.into_iter()
		.map(|template| {
			let (icon, hue) = goal_look(template.kind);
			let suggestion = suggested(template.kind);
			let detail = suggestion.map_or(template.example.clone(), |s| s.sentence.clone());
			let screen = screen.clone();
			calm_forms::choice_card(
				&template.title,
				&detail,
				icon,
				hue,
				suggestion.map(|_| "Suggested"),
				picked == Some(template.kind),
			)
			.on_press(move || screen.pick(&template))
		})
		.collect::<Vec<_>>();
	View()
		.class("gap-3")
		.test_id("set-a-new-goal")
		.child(calm::section_heading("Set a new goal"))
		.child(planning::radio_list(
			"Goals to choose from",
			"w-full flex-row flex-wrap gap-3",
			cards,
		))
}

#[inline(never)]
fn form_field(
	state: RwSignal<FormState>,
	label: &str,
	value: &str,
	kind: Option<Kind>,
	seed: i64,
	set: fn(&mut GoalForm, String),
) -> Element {
	planning::input(label, value, kind, seed, move |text| {
		state.update(|s| {
			set(&mut s.form, text);
			s.problem = None;
		});
	})
}

fn goal_form(
	screen: &Screen,
	state: &FormState,
	run_state: Run,
	template: &GoalTemplateView,
) -> Element {
	let form = &state.form;
	let sig = screen.form;
	let f = |label: &str, val: &str, kb: Option<Kind>, seed: i64, set: fn(&mut GoalForm, String)| {
		form_field(sig, label, val, kb, seed, set)
	};
	let mut view = View()
		.class("w-full gap-4")
		.test_id("goal-form")
		.child(calm::section_heading(&template.title))
		.child(f("Name it", &form.title, None, 31, |f, v| f.title = v));
	for (index, goal_input) in template.inputs.iter().enumerate() {
		let id = goal_input.id.clone();
		let keyboard = planning::number_kind(&goal_input.kind, &screen.base.currency, Sign::Unsigned);
		let label = match goal_input.kind.as_str() {
			"percent" => format!("{} %", goal_input.label),
			_ if goal_input.optional => format!("{} (optional)", goal_input.label),
			_ => goal_input.label.clone(),
		};
		let value = form.answers.get(&id).map(String::as_str).unwrap_or("");
		let field = planning::input(&label, value, keyboard, 32 + index as i64, move |text| {
			sig.update(|s| {
				s.form.answers.insert(id.clone(), text);
				s.problem = None;
			});
		});
		view = view.child(planning::with_hint(field, goal_input.help.as_deref()));
	}
	view = view
		.child(f("How many months from now", &form.months, Some(Kind::count()), 41, |f, v| {
			f.months = v
		}))
		.child(f(
			"Already saved for it (optional)",
			&form.saved,
			screen.base.amount(),
			42,
			|f, v| f.saved = v,
		));
	if matches!(
		template.kind,
		LifeGoalKind::Invest | LifeGoalKind::SavingsTarget | LifeGoalKind::Custom
	) {
		view = view.child(planning::with_hint(
			f(
				"Growth to assume, % a year (optional)",
				&form.growth,
				Some(Kind::percent(Sign::Unsigned)),
				43,
				|f, v| f.growth = v,
			),
			Some("Leave it blank to plan as if savings don’t grow. Any rate is an assumption, not a promise."),
		));
	}
	let run = {
		let screen = screen.clone();
		planning::primary(
			"Show what it takes",
			"Working it out…",
			run_state == Run::Pending,
			move || screen.plan(),
		)
	};
	let failed = {
		let screen = screen.clone();
		planning::run_failed(
			run_state,
			"Couldn’t work this out. Check the figures and try again.",
			move || screen.plan(),
		)
	};
	view.children(state.problem.clone().map(entry_form::error_text))
		.child(run)
		.children(failed)
}

fn yes_no(
	screen: &Screen,
	answering: &[String],
	key: &str,
	question: &str,
	enjoys: Option<bool>,
) -> Element {
	let busy = answering.iter().any(|pending| pending == key);
	let options = [(true, "Yes"), (false, "No")].map(|(value, label)| {
		let (screen, key) = (screen.clone(), key.to_owned());
		calm_forms::choice_disabled(label, enjoys == Some(value), busy)
			.aria_label(format!("{question} {label}"))
			.on_press(move || screen.answer(key.clone(), value))
	});
	planning::radio_list(question, "flex-row flex-wrap gap-x-4", options)
}

fn plan_results(screen: &Screen, data: &DataState, plan: &GoalPlanView) -> Element {
	let base = &screen.base;
	let headline = if plan.pace == "reached" {
		calm::headline("Already saved", &base.money(plan.saved_minor))
	} else {
		calm::headline(
			&format!("Each month for {}", months_words(plan.months)),
			&base.money(plan.monthly_needed_minor),
		)
	};
	let mut sentences = vec![format!(
		"{} is the target, by {}.",
		base.money(plan.target_minor),
		calm_forms::display_date(&plan.target_date)
	)];
	if plan.saved_minor > 0 {
		sentences.push(format!("{} is already saved.", base.money(plan.saved_minor)));
	}
	sentences.push(format!(
		"You have {} spare each month now, on average.",
		base.money(plan.surplus_now_minor.max(0))
	));
	sentences.push(pace_sentence(
		base,
		&plan.pace,
		plan.monthly_needed_minor,
		!plan.adjustments.is_empty(),
	));
	if let Some(months) = plan.months_at_current_pace.filter(|_| plan.pace != "reached") {
		sentences.push(format!(
			"If all your spare money went to it, it would take {}.",
			months_words(months)
		));
	}

	let trims = (!plan.adjustments.is_empty()).then(|| {
		let rows: Vec<_> = plan
			.adjustments
			.iter()
			.map(|row| {
				let secondary = if row.enjoyed {
					format!("now {} a month · you enjoy this", base.money(row.monthly_minor))
				} else {
					format!("now {} a month", base.money(row.monthly_minor))
				};
				calm::data_row(
					&row.name,
					Some(hint(&secondary)),
					&format!("−{}", base.money(row.trim_minor)),
				)
			})
			.collect();
		planning::titled_list(
			Some("goal-trims"),
			"Where it could come from",
			"Spending that could give",
			Some("Your own flexible spending, largest first. What you enjoy is asked last and least. Your choice what, if anything, changes."),
			rows,
			None,
		)
	});
	let income = (plan.income_needed_minor > 0).then(|| {
		let lead = if plan.adjustments.is_empty() {
			"It needs about"
		} else {
			"After those trims, it still needs about"
		};
		Text(format!(
			"{lead} {} more coming in each month. Ways to earn more are below.",
			base.money(plan.income_needed_minor)
		))
		.class("text-base")
	});
	let questions = (!plan.spending_questions.is_empty()).then(|| {
		View()
			.class("gap-2")
			.test_id("goal-enjoy")
			.child(calm::section_heading("Do you enjoy these?"))
			.child(hint("Say yes to what makes your life better, and the plan trims it last. Your answers are kept for the Money Guide too."))
			.children(plan.spending_questions.iter().map(|q| {
				View()
					.class("gap-1 py-1")
					.child(Text(format!("{} · {} a month", q.name, base.money(q.monthly_minor))))
					.child(yes_no(screen, &data.answering, &q.question_key, &q.question, q.enjoys))
			}))
	});
	let illustrations = (!plan.illustrations.is_empty()).then(|| {
		let rows = plan
			.illustrations
			.iter()
			.map(|row| {
				format!(
					"at {} a year, {}",
					percent_text(i64::from(row.rate_bps)),
					base.money(row.value_minor)
				)
			})
			.collect::<Vec<_>>()
			.join("; ");
		View()
			.class("gap-1")
			.child(calm::section_heading("If it were invested"))
			.child(Text(format!(
				"Putting in {} a month for {} might come to {rows}.",
				base.money(plan.monthly_needed_minor),
				months_words(plan.months)
			)))
			.child(hint("Illustrations at the rates the FCA sets for projections, not a forecast. Investments can fall as well as rise, and you may get back less than you put in."))
	});
	let save = {
		let screen = screen.clone();
		planning::primary("Save this goal", "Saving…", data.saving, move || screen.save())
	};

	View()
		.class("gap-4")
		.test_id("goal-plan")
		.child(headline)
		.children(planning::body_lines(sentences))
		.children(plan.workings.iter().map(|line| hint(line)))
		.children(trims)
		.children(income)
		.children(questions)
		.children(illustrations)
		.child(save)
		.children(data.saved.as_deref().map(|message| {
			View()
				.class("w-full flex-row items-center gap-2")
				.child(crate::components::nest::Reaction::Hug.show("size-16"))
				.child(planning::status_line(message).class("min-w-0 flex-1"))
		}))
		.children(plan.baseline_notes.iter().map(|note| hint(note)))
		.child(planning::footer(
			&plan.assumptions,
			&plan.sources,
			&plan.signposts,
			SECONDARY_NOTE,
			GUIDANCE,
		))
}

fn pay_row(benchmark: &PayBenchmarkView) -> String {
	let money = format_minor_for_code(benchmark.median_annual_minor, &benchmark.currency_code);
	format!("{}: {money} a year", benchmark.label)
}

fn sector(screen: &Screen, ideas: &IncomeIdeasView) -> Option<Element> {
	let first = ideas.pay_benchmarks.first()?;
	let chosen = ideas
		.sector_id
		.as_deref()
		.and_then(|id| ideas.pay_benchmarks.iter().find(|row| row.id == id));
	let group = |name: &str, heading: &str| {
		let options: Vec<_> = ideas
			.pay_benchmarks
			.iter()
			.filter(|row| row.group == name)
			.map(|row| {
				let (screen, id) = (screen.clone(), row.id.clone());
				let selected = chosen.is_some_and(|chosen| chosen.id == row.id);
				let label = pay_row(row);
				calm_forms::choice(&label, selected)
					.aria_label(format!("I work in {label}"))
					.on_press(move || screen.set_sector(Some(id.clone())))
			})
			.collect();
		(!options.is_empty()).then(|| planning::labelled_radios(heading, options))
	};
	let summary = chosen.map(|row| {
		Text(format!(
			"The middle of full-time pay for {} is {} a year ({}). If you earn less, it may be worth a pay review or a step up.",
			row.label.to_lowercase(),
			format_minor_for_code(row.median_annual_minor, &row.currency_code),
			row.period
		))
		.class("text-base")
	});
	let clear = chosen.map(|_| {
		let screen = screen.clone();
		calm::action("Forget my kind of work")
			.class("self-start")
			.on_press(move || screen.set_sector(None))
	});
	Some(
		View()
			.class("gap-2")
			.test_id("pay-by-work")
			.child(Text("What your kind of work pays").class("text-base font-semibold"))
			.children(summary)
			.child(hint(&format!(
				"Median pay before tax, {} ({}). Pick the closest to your work and OpenBudget remembers it.",
				first.period,
				first.basis.to_lowercase()
			)))
			.children(group("occupation", "By kind of work"))
			.children(group("industry", "By industry"))
			.children(clear),
	)
}

fn idea(screen: &Screen, answering: &[String], idea: &IncomeIdeaView) -> Element {
	let answer = yes_no(screen, answering, &idea.question_key, &idea.question, idea.enjoys);
	let row = View()
		.role(Role::ListItem)
		.class("relative gap-1 py-2")
		.child(calm::row_rule(Rule::Light));
	if idea.enjoys == Some(false) {
		return row.child(hint(&format!("Not for you: {}", idea.title))).child(answer);
	}
	let steps = (idea.enjoys == Some(true)).then(|| {
		View()
			.class("gap-0.5")
			.child(Text("First steps").class("text-sm font-semibold"))
			.children(idea.first_steps.iter().map(|step| hint(&format!("• {step}"))))
	});
	row.child(Text(idea.title.clone()).class("text-base font-semibold"))
		.child(answer)
		.child(Text(idea.earnings.clone()).class("text-base"))
		.children(steps)
		.child(hint(&format!("The catch: {}", idea.watch_out)))
		.children(idea.tax_note.as_deref().map(|note| hint(&format!("Tax: {note}"))))
}

fn earn_more(screen: &Screen, data: &DataState) -> Element {
	let body = if data.ideas_failed {
		let screen = screen.clone();
		planning::error_retry("Couldn’t read ways to earn more.", move || screen.load())
	} else if let Some(ideas) = data.ideas.as_ref() {
		View()
			.class("gap-4")
			.children(sector(screen, ideas))
			.child(
				View()
					.role(Role::List)
					.aria_label("Ways to earn more")
					.children(ideas.ideas.iter().map(|row| idea(screen, &data.answering, row))),
			)
			.children(planning::source_links("Sources", &ideas.sources, SECONDARY_NOTE))
			.child(hint(GUIDANCE))
	} else {
		calm::status("Reading ways to earn more…")
	};
	View()
		.class("gap-3 pt-4")
		.test_id("earn-more")
		.child(calm::section_heading("Ways to earn more"))
		.child(hint("Answer what you would enjoy, and those come first. Ask the Money Guide to talk any of them through."))
		.child(body)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_travel_request_reads_counts_and_amounts() {
		let mut form = GoalForm {
			title: " Visit 10 countries ".into(),
			months: "12".into(),
			..GoalForm::default()
		};
		form.answers.insert("trips".into(), "10".into());
		form.answers.insert("costPerTrip".into(), "800".into());
		let request = goal_request(LifeGoalKind::Travel, &form, 2).unwrap();
		assert_eq!(request.title.as_deref(), Some("Visit 10 countries"));
		assert_eq!(request.answers["trips"], 10);
		assert_eq!(request.answers["costPerTrip"], 80_000);
		assert_eq!(request.months, Some(12));
		assert_eq!(request.saved_minor, None);
		assert_eq!(request.growth_bps, None);
	}

	#[test]
	fn a_home_request_reads_the_deposit_as_basis_points() {
		let mut form = GoalForm {
			title: "Mum and dad's house".into(),
			months: "60".into(),
			saved: "5,000".into(),
			growth: "2.5".into(),
			..GoalForm::default()
		};
		form.answers.insert("price".into(), "200000".into());
		form.answers.insert("depositPercent".into(), "25".into());
		form.answers.insert("costs".into(), "".into());
		let request = goal_request(LifeGoalKind::HomeForFamily, &form, 2).unwrap();
		assert_eq!(request.answers["depositPercent"], 2_500);
		assert_eq!(request.answers["price"], 20_000_000);
		assert!(!request.answers.contains_key("costs"));
		assert_eq!(request.saved_minor, Some(500_000));
		assert_eq!(request.growth_bps, Some(250));
	}

	#[test]
	fn a_request_explains_what_is_wrong() {
		let mut form = GoalForm::default();
		assert_eq!(goal_request(LifeGoalKind::Custom, &form, 2).unwrap_err(), "Give the goal a name.");
		form.title = "A sabbatical".into();
		assert_eq!(
			goal_request(LifeGoalKind::Custom, &form, 2).unwrap_err(),
			"Pick 1 to 600 months."
		);
		form.months = "24".into();
		form.answers.insert("target".into(), "lots".into());
		assert_eq!(
			goal_request(LifeGoalKind::Custom, &form, 2).unwrap_err(),
			"Amounts need a figure, such as 2500."
		);
		form.answers.insert("target".into(), "6000".into());
		form.growth = "40".into();
		assert_eq!(
			goal_request(LifeGoalKind::Custom, &form, 2).unwrap_err(),
			"Growth needs a percentage from 0 to 20."
		);
	}

	#[test]
	fn months_read_as_people_say_them() {
		assert_eq!(months_words(1), "1 month");
		assert_eq!(months_words(12), "1 year");
		assert_eq!(months_words(120), "10 years");
		assert_eq!(months_words(18), "1 year 6 months");
		assert_eq!(months_words(26), "2 years 2 months");
		assert_eq!(percent_text(2_500), "25%");
		assert_eq!(rank(Some(true)), 0);
		assert_eq!(rank(Some(false)), 2);
	}
}
