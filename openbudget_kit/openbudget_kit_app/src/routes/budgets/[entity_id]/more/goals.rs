//! Goals: "Set a new goal" from a template or the budget's own habits, what
//! it takes each month, where that could come from in the person's own
//! spending, and ways to earn more that they say they would enjoy.
//!
//! Every figure is the server's arithmetic. Pay figures and ways to earn
//! more are general information with their sources; investing shows growth
//! only as illustrations and never names a product. The screen says so.

use std::collections::BTreeMap;

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::parse_minor_units;
use openbudget_serverpod_client::GoalInputView;
use openbudget_serverpod_client::GoalPlanRequest;
use openbudget_serverpod_client::GoalPlanView;
use openbudget_serverpod_client::GoalSourceView;
use openbudget_serverpod_client::GoalStartView;
use openbudget_serverpod_client::GoalTemplateView;
use openbudget_serverpod_client::IncomeIdeaView;
use openbudget_serverpod_client::IncomeIdeasView;
use openbudget_serverpod_client::LifeGoalKind;
use openbudget_serverpod_client::LifeGoalView;
use openbudget_serverpod_client::PayBenchmarkView;

use super::index::More;
use super::what_if::ScenarioResults;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm_forms;
use crate::components::entry_form;
use crate::receipt_entry::open_link;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::Route as AppRoute;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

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
		Self {
			entity_id: entity_id.into(),
			kind: None,
			welcome: None,
		}
	}

	/// "Set a new goal" as the last step of setting up a budget.
	pub fn welcome(entity_id: impl Into<String>) -> Self {
		Self {
			welcome: Some("1".into()),
			..Self::new(entity_id)
		}
	}
}

const SHOW_PLAN: &str = "Show what it takes";

/// The words every plan and idea carries: general information, not advice.
pub(crate) const GUIDANCE: &str = "Guidance, not advice. These figures come from your own spending and published sources. They are not a recommendation of any investment, product or job.";

#[derive(Clone, Debug, Default, PartialEq)]
enum Run {
	#[default]
	Idle,
	Pending,
	Failed,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct GoalForm {
	title: String,
	/// Typed answers by input id.
	answers: BTreeMap<String, String>,
	months: String,
	saved: String,
	growth: String,
}

#[derive(Clone, Default)]
struct State {
	start: Option<GoalStartView>,
	start_failed: bool,
	/// Picking another scenario supersedes any calculation still in flight.
	selection: u64,
	goals: Vec<LifeGoalView>,
	goals_loaded: bool,
	picked: Option<LifeGoalKind>,
	form: GoalForm,
	problem: Option<String>,
	run: Run,
	plan: Option<(GoalForm, GoalPlanView)>,
	saving: bool,
	saved: Option<String>,
	ideas: Option<IncomeIdeasView>,
	ideas_failed: bool,
	/// Question keys being answered now.
	answering: Vec<String>,
	note: Option<String>,
}

#[derive(Clone)]
struct Screen {
	route: Goals,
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
				AppRoute::Goals(route) if route.entity_id == self.route.entity_id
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
		self.state.update(|state| {
			state.start_failed = false;
			state.ideas_failed = false;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let start = screen
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					async move { client.goal_start(&token, &entity_id).await }
				})
				.await;
			let goals = screen
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					async move { client.list_goals(&token, &entity_id).await }
				})
				.await;
			let ideas = screen
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					async move { client.income_ideas(&token, &entity_id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				match start {
					Ok(start) => {
						if state.picked.is_none() {
							let wanted = screen
								.route
								.kind
								.as_deref()
								.and_then(LifeGoalKind::from_key);
							if let Some(template) = wanted
								.and_then(|kind| start.templates.iter().find(|t| t.kind == kind))
							{
								pick(state, template);
							}
						}
						state.start = Some(start);
					}
					Err(_) => state.start_failed = true,
				}
				if let Ok(goals) = goals {
					state.goals = goals;
					state.goals_loaded = true;
				}
				match ideas {
					Ok(ideas) => state.ideas = Some(ideas),
					Err(_) => state.ideas_failed = true,
				}
			});
		});
	}

	fn plan(&self, show_results: bool) {
		if !self.active() {
			return;
		}
		let (request, pending, selection, form) = self.state.with_untracked(|state| {
			(
				state
					.picked
					.map(|kind| goal_request(kind, &state.form, self.decimals())),
				state.run == Run::Pending,
				state.selection,
				state.form.clone(),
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
		self.state.update(|state| {
			state.problem = None;
			state.saved = None;
			state.run = Run::Pending;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let (entity_id, request) = (screen.route.entity_id.clone(), request.clone());
					async move { client.plan_goal(&token, &entity_id, &request).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| match result {
				_ if state.selection != selection => {}
				Ok(plan) => {
					if show_results && state.form == form {
						screen.results.show();
					}
					state.plan = Some((form, plan));
					state.run = Run::Idle;
				}
				Err(_) => state.run = Run::Failed,
			});
		});
	}

	fn save(&self) {
		if !self.active() {
			return;
		}
		let (request, saving) = self.state.with_untracked(|state| {
			(
				state
					.picked
					.map(|kind| goal_request(kind, &state.form, self.decimals())),
				state.saving,
			)
		});
		if saving {
			return;
		}
		let Some(Ok(request)) = request else {
			return;
		};
		self.state.update(|state| {
			state.saving = true;
			state.problem = None;
		});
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
				state.saving = false;
				match result {
					Ok(saved) => {
						let name = saved
							.envelope_name
							.clone()
							.unwrap_or_else(|| saved.goal.title.clone());
						state.saved = Some(format!(
							"Saved. “{name}” has its own envelope under Goals on your plan, aiming for {} by {}.",
							format_minor_for_code(
								saved.goal.target_minor,
								&saved.goal.currency_code
							),
							calm_forms::display_date(&saved.goal.target_date),
						));
						state.goals.retain(|row| row.goal.id != saved.goal.id);
						state.goals.push(saved);
					}
					Err(_) => {
						state.problem = Some("The goal wasn’t saved. Try again.".into());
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
					async move { client.delete_goal(&token, &entity_id, &id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| match result {
				Ok(()) => {
					state
						.goals
						.retain(|row| row.goal.id.as_deref() != Some(id.as_str()));
					state.note = Some(
						"Goal forgotten. Its envelope and any money in it are still on your plan."
							.into(),
					);
				}
				Err(_) => state.note = Some("That goal wasn’t forgotten. Try again.".into()),
			});
		});
	}

	/// Keeps a yes or no, then reads the plan or ideas again so the answer
	/// shows in them.
	fn answer(&self, key: String, yes: bool) {
		if !self.active()
			|| self
				.state
				.with_untracked(|state| state.answering.contains(&key))
		{
			return;
		}
		self.state.update(|state| state.answering.push(key.clone()));
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let (entity_id, key) = (screen.route.entity_id.clone(), key.clone());
					async move {
						client
							.answer_goal_question(&token, &entity_id, &key, yes)
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			let replan = screen.state.with_untracked(|state| state.plan.is_some());
			screen.state.update(|state| {
				state.answering.retain(|pending| pending != &key);
				match result {
					Ok(_) => {
						if let Some((_, plan)) = state.plan.as_mut() {
							for question in &mut plan.spending_questions {
								if question.question_key == key {
									question.enjoys = Some(yes);
								}
							}
						}
						if let Some(ideas) = state.ideas.as_mut() {
							for idea in &mut ideas.ideas {
								if idea.question_key == key {
									idea.enjoys = Some(yes);
								}
							}
							ideas.ideas.sort_by_key(|idea| rank(idea.enjoys));
						}
					}
					Err(_) => state.note = Some("That answer wasn’t kept. Try again.".into()),
				}
			});
			if replan && key.starts_with("spending.") {
				screen.plan(false);
			}
		});
	}

	fn set_sector(&self, id: Option<String>) {
		if !self.active() {
			return;
		}
		self.state.update(|state| {
			if let Some(ideas) = state.ideas.as_mut() {
				ideas.sector_id = id.clone();
			}
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let (entity_id, id) = (screen.route.entity_id.clone(), id.clone());
					async move {
						client
							.set_goal_sector(&token, &entity_id, id.as_deref())
							.await
					}
				})
				.await;
			if result.is_err() && screen.active() {
				screen.state.update(|state| {
					state.note = Some("Your kind of work wasn’t kept. Try again.".into())
				});
			}
		});
	}

	fn open(&self, url: String) {
		tasks::spawn(async move {
			let _ = open_link(&url).await;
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
fn pick(state: &mut State, template: &GoalTemplateView) {
	state.selection += 1;
	state.picked = Some(template.kind);
	state.plan = None;
	state.problem = None;
	state.saved = None;
	state.run = Run::Idle;
	state.form = GoalForm {
		title: if template.kind == LifeGoalKind::Custom {
			String::new()
		} else {
			template.title.clone()
		},
		answers: template
			.inputs
			.iter()
			.filter_map(|input| {
				let value = input.default_value?;
				Some((input.id.clone(), default_text(input, value)))
			})
			.collect(),
		months: template.default_months.to_string(),
		saved: String::new(),
		growth: String::new(),
	};
}

fn default_text(input: &GoalInputView, value: i64) -> String {
	match input.kind.as_str() {
		"percent" => percent(value),
		_ => value.to_string(),
	}
	.trim_end_matches('%')
	.to_owned()
}

/// The request a filled form makes, or what is missing.
fn goal_request(
	kind: LifeGoalKind,
	form: &GoalForm,
	decimals: u8,
) -> Result<GoalPlanRequest, String> {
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
			"trips" | "months" => text.parse::<i64>().ok().filter(|v| *v >= 0),
			"depositPercent" => parse_minor_units(text.trim_end_matches('%'), 2)
				.filter(|v| (0..=10_000).contains(v)),
			_ => parse_minor_units(text, decimals).filter(|v| *v >= 0),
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
	let months = form
		.months
		.trim()
		.parse::<i32>()
		.ok()
		.filter(|months| (1..=600).contains(months))
		.ok_or_else(|| "Pick 1 to 600 months.".to_owned())?;
	request.months = Some(months);
	if !form.saved.trim().is_empty() {
		request.saved_minor = Some(
			parse_minor_units(&form.saved, decimals)
				.filter(|v| *v >= 0)
				.ok_or_else(|| "What you’ve saved needs an amount, such as 500.".to_owned())?,
		);
	}
	if !form.growth.trim().is_empty() {
		request.growth_bps = Some(
			parse_minor_units(form.growth.trim().trim_end_matches('%'), 2)
				.filter(|bps| (0..=2_000).contains(bps))
				.map(|bps| bps as i32)
				.ok_or_else(|| "Growth needs a percentage from 0 to 20.".to_owned())?,
		);
	}
	Ok(request)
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
		(years, rest) => format!("{} {}", unit(years, "year"), unit(rest, "month")),
	}
}

#[component]
pub fn Page(route: &Goals, navigation: &Navigation) -> Element {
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
		results: ScenarioResults::new(),
		currency,
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load());
	let state = screen.state.get();

	let welcome = route.welcome.is_some().then(|| {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		View()
			.class("gap-2")
			.child(
				Text("Your budget is ready. What would you like your money to do? Set a goal, or go straight to your plan.")
					.class("text-base"),
			)
			.child(
				calm::action("Not now, open my plan")
					.class("self-start")
					.on_press(move || navigation.replace(Plan::new(entity_id.clone()))),
			)
	});
	let back = route.welcome.is_none().then(|| {
		calm::back(
			navigation,
			"More",
			More {
				entity_id: route.entity_id.clone(),
			},
		)
		.class("self-start")
	});

	let start = if state.start_failed {
		let screen = screen.clone();
		Some(calm::error_retry(
			"Couldn’t read your budget for goals.",
			move || screen.load(),
		))
	} else if state.start.is_none() {
		Some(calm::status("Reading your spending…"))
	} else {
		None
	};

	ScrollView().class("h-full w-full shrink-0").child(
		calm::column("min-[900px]:w-[672px] max-w-full")
			.class("gap-6 pb-12")
			.child(calm::page_head(back, calm::title("Goals")))
			.children(welcome)
			.child(
				Text("Pick something you want your money to do. OpenBudget works out what it takes each month from your own spending, and where the money could come from.")
					.class("text-base")
					.class(tone_class("text", INK_2)),
			)
			.children(state.note.clone().map(|note| Status(note).class("text-base")))
			.children(saved_goals(&screen, &state))
			.children(start)
			.children(state.start.as_ref().map(|start| new_goal(&screen, &state, start)))
			.children(state.picked.and_then(|kind| {
				state
					.start
					.as_ref()
					.and_then(|start| start.templates.iter().find(|t| t.kind == kind))
					.map(|template| goal_form(&screen, &state, template))
			}))
			.children(state.plan.as_ref().map(|(form, plan)| {
				plan_results(&screen, &state, plan, form == &state.form)
			}))
			.child(earn_more(&screen, &state)),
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

fn pace_sentence(screen: &Screen, pace: &str, needed: i64, trimmed: bool) -> String {
	match pace {
		"reached" => "Already saved.".into(),
		"onTrack" => "Your spare money each month covers it.".into(),
		"needsTrims" => format!(
			"{} a month is more than you have spare now. Trimming some spending would cover it.",
			screen.money(needed)
		),
		_ if trimmed => format!(
			"{} a month is more than you have spare, even after trims. It needs more income too.",
			screen.money(needed)
		),
		_ => format!(
			"{} a month is more than you have spare. It needs more income too.",
			screen.money(needed)
		),
	}
}

/// Limit only the painted width. A goal can hold more than its target.
fn goal_progress(saved: i64, target: i64) -> Element {
	let fill = (saved > 0 && target > 0).then(|| {
		let percent = 100.0 * saved.min(target) as f64 / target as f64;
		View()
			.test_id("goal-fill")
			.class(format!("h-full w-[{percent:.4}%]"))
			.class(tone_class("bg", BALLPOINT))
	});
	View()
		.test_id("goal-progress")
		.class("h-3 w-full overflow-hidden rounded-[6px] border")
		.class(tone_class("border", CONTROL))
		.class(tone_class("bg", MIST_2))
		.children(fill)
}

fn saved_goal(screen: &Screen, row: &LifeGoalView) -> Element {
	let goal = &row.goal;
	let money = |minor| format_minor_for_code(minor, &goal.currency_code);
	let saved = money(row.saved_minor);
	let target = money(goal.target_minor);
	let reached = row.pace == "reached";
	let (pace, detail) = if reached {
		("Reached".to_owned(), format!("{saved} saved. Reached."))
	} else {
		let monthly = money(row.monthly_needed_minor);
		let pace = format!("{monthly} a month for {}", months_words(row.months_left));
		let detail = format!("{saved} of {target} saved. {pace}.");
		(pace, detail)
	};
	let forget = goal.id.clone().map(|id| {
		let screen = screen.clone();
		Pressable(format!("Forget {}", goal.title))
			.class(BODY)
			.class("min-h-11 min-w-11 shrink-0 justify-center rounded-lg px-2")
			.class(tone_class("hover:bg", MIST))
			.child(hint("Forget"))
			.on_press(move || screen.forget(id.clone()))
	});
	let amount = |label: &str, value: String| {
		View()
			.class("max-w-full gap-0.5")
			.child(hint(label))
			.child(Text(value).class(FIGURES).class("text-xl leading-snug"))
	};
	// The list item speaks the figures once. Keep Forget independently accessible.
	let item = View()
		.role(Role::ListItem)
		.aria_label(format!("{}: {detail}", goal.title));
	let item = if reached {
		item.aria_description(format!("Target {target}"))
	} else {
		item
	};
	item.class("relative gap-2 pb-3")
		.child(calm::row_rule(Rule::Light))
		.child(
			View()
				.class("flex-row items-center gap-2")
				.child(
					Text(goal.title.clone())
						.aria_hidden(true)
						.class("min-w-0 shrink text-lg font-semibold"),
				)
				.children(forget),
		)
		.child(
			View()
				.aria_hidden(true)
				.class("flex-row flex-wrap justify-between gap-2")
				.child(amount("Saved", saved))
				.child(amount("Target", target).class("items-end")),
		)
		.child(goal_progress(row.saved_minor, goal.target_minor).aria_hidden(true))
		.child(
			Text(pace)
				.aria_hidden(true)
				.class("text-base font-semibold tabular-nums")
				.class(tone_class("text", BALLPOINT)),
		)
}

fn saved_goals(screen: &Screen, state: &State) -> Option<Element> {
	(state.goals_loaded && !state.goals.is_empty()).then(|| {
		View()
			.class("gap-1")
			.test_id("your-goals")
			.child(calm::section_heading("Your goals"))
			.child(
				View()
					.role(Role::List)
					.aria_label("Your goals")
					.children(state.goals.iter().map(|row| saved_goal(screen, row))),
			)
			.child(hint(&format!(
				"Each goal is an envelope under Goals on your plan. Assign money to it there; what’s in it counts as saved. {} a month in all.",
				screen.money(state.goals.iter().map(|row| row.monthly_needed_minor).sum())
			)))
	})
}

fn new_goal(screen: &Screen, state: &State, start: &GoalStartView) -> Element {
	let signal = screen.state;
	let suggestions = (!start.suggestions.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(Text("From your spending").class("text-base font-semibold"))
			.children(start.suggestions.iter().filter_map(|suggestion| {
				let template = start
					.templates
					.iter()
					.find(|t| t.kind == suggestion.kind)?
					.clone();
				let label = template.title.clone();
				Some(
					View()
						.class("gap-0.5 pb-2")
						.child(
							calm::forward_action(label.clone())
								.aria_label(format!("{label}: {}", suggestion.sentence))
								.class("self-start")
								.on_press(move || signal.update(|state| pick(state, &template))),
						)
						.child(hint(&suggestion.sentence)),
				)
			}))
	});
	let templates = start.templates.iter().map(|template| {
		let template = template.clone();
		let selected = state.picked == Some(template.kind);
		calm_forms::choice_detail(&template.title, &template.example, selected)
			.on_press(move || signal.update(|state| pick(state, &template)))
	});
	View()
		.class("gap-3")
		.test_id("set-a-new-goal")
		.child(calm::section_heading("Set a new goal"))
		.children(suggestions)
		.child(labelled(
			"Or choose one",
			calm_forms::radio_group("Goals to choose from", "gap-2", templates),
		))
}

/// A text field whose every change lands in the form.
fn input(
	screen: &Screen,
	label: &str,
	value: &str,
	keyboard: Keyboard,
	seed: i64,
	set: impl Fn(&mut GoalForm, String) + Send + Sync + 'static,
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

fn goal_form(screen: &Screen, state: &State, template: &GoalTemplateView) -> Element {
	let form = &state.form;
	let mut view = View()
		.class("w-full gap-4")
		.test_id("goal-form")
		.child(calm::section_heading(&template.title))
		.child(input(
			screen,
			"Name it",
			&form.title,
			Keyboard::Text,
			31,
			|form, value| form.title = value,
		));
	for (index, goal_input) in template.inputs.iter().enumerate() {
		let id = goal_input.id.clone();
		let keyboard = match goal_input.kind.as_str() {
			"money" => calm_forms::amount_keyboard(&screen.currency),
			"percent" => Keyboard::Decimal,
			_ => Keyboard::Number,
		};
		let label = match goal_input.kind.as_str() {
			"percent" => format!("{} %", goal_input.label),
			_ if goal_input.optional => format!("{} (optional)", goal_input.label),
			_ => goal_input.label.clone(),
		};
		let value = form.answers.get(&id).cloned().unwrap_or_default();
		view = view.child(
			View()
				.class("gap-1")
				.child(input(
					screen,
					&label,
					&value,
					keyboard,
					32 + index as i64,
					move |form, value| {
						form.answers.insert(id.clone(), value);
					},
				))
				.children(goal_input.help.as_deref().map(hint)),
		);
	}
	view = view
		.child(input(
			screen,
			"How many months from now",
			&form.months,
			Keyboard::Number,
			41,
			|form, value| form.months = value,
		))
		.child(input(
			screen,
			"Already saved for it (optional)",
			&form.saved,
			calm_forms::amount_keyboard(&screen.currency),
			42,
			|form, value| form.saved = value,
		));
	if matches!(
		template.kind,
		LifeGoalKind::Invest | LifeGoalKind::SavingsTarget | LifeGoalKind::Custom
	) {
		view = view.child(
			View()
				.class("gap-1")
				.child(input(
					screen,
					"Growth to assume, % a year (optional)",
					&form.growth,
					Keyboard::Decimal,
					43,
					|form, value| form.growth = value,
				))
				.child(hint(
					"Leave it blank to plan as if savings don’t grow. Any rate is an assumption, not a promise.",
				)),
		);
	}
	let run = {
		let screen = screen.clone();
		entry_form::primary(
			SHOW_PLAN,
			"Working it out…",
			state.run == Run::Pending,
			move || screen.plan(true),
		)
	};
	let failed = (state.run == Run::Failed).then(|| {
		let screen = screen.clone();
		calm::error_retry(
			"Couldn’t work this out. Check the figures and try again.",
			move || screen.plan(true),
		)
	});
	view.children(state.problem.clone().map(entry_form::error_text))
		.child(run)
		.children(failed)
}

fn yes_no(
	screen: &Screen,
	state: &State,
	key: &str,
	question: &str,
	enjoys: Option<bool>,
) -> Element {
	let busy = state.answering.iter().any(|pending| pending == key);
	let options = [(true, "Yes"), (false, "No")].map(|(value, label)| {
		let (screen, key) = (screen.clone(), key.to_owned());
		calm_forms::choice_disabled(label, enjoys == Some(value), busy)
			.aria_label(format!("{question} {label}"))
			.on_press(move || screen.answer(key.clone(), value))
	});
	calm_forms::radio_group(question, "flex-row flex-wrap gap-3", options)
}

fn plan_results(screen: &Screen, state: &State, plan: &GoalPlanView, current: bool) -> Element {
	let headline = if plan.pace == "reached" {
		calm::headline("Already saved", &screen.money(plan.saved_minor))
	} else {
		calm::headline(
			&format!("Each month for {}", months_words(plan.months)),
			&screen.money(plan.monthly_needed_minor),
		)
	};
	let mut sentences = vec![format!(
		"{} is the target, by {}.",
		screen.money(plan.target_minor),
		calm_forms::display_date(&plan.target_date)
	)];
	if plan.saved_minor > 0 {
		sentences.push(format!(
			"{} is already saved.",
			screen.money(plan.saved_minor)
		));
	}
	sentences.push(format!(
		"You have {} spare each month now, on average.",
		screen.money(plan.surplus_now_minor.max(0))
	));
	sentences.push(pace_sentence(
		screen,
		&plan.pace,
		plan.monthly_needed_minor,
		!plan.adjustments.is_empty(),
	));
	if let Some(months) = plan
		.months_at_current_pace
		.filter(|_| plan.pace != "reached")
	{
		sentences.push(format!(
			"If all your spare money went to it, it would take {}.",
			months_words(months)
		));
	}

	let trims = (!plan.adjustments.is_empty()).then(|| {
		View()
			.class("gap-1")
			.test_id("goal-trims")
			.child(calm::section_heading("Where it could come from"))
			.child(hint(
				"Your own flexible spending, largest first. What you enjoy is asked last and least. Your choice what, if anything, changes.",
			))
			.child(
				View()
					.role(Role::List)
					.aria_label("Spending that could give")
					.children(plan.adjustments.iter().map(|row| {
						let secondary = if row.enjoyed {
							format!("now {} a month · you enjoy this", screen.money(row.monthly_minor))
						} else {
							format!("now {} a month", screen.money(row.monthly_minor))
						};
						calm::data_row(
							&row.name,
							Some(hint(&secondary)),
							&format!("−{}", screen.money(row.trim_minor)),
						)
					})),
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
			screen.money(plan.income_needed_minor)
		))
		.class("text-base")
	});

	let questions = (!plan.spending_questions.is_empty()).then(|| {
		View()
			.class("gap-2")
			.test_id("goal-enjoy")
			.child(calm::section_heading("Do you enjoy these?"))
			.child(hint(
				"Say yes to what makes your life better, and the plan trims it last. Your answers are kept for the Money Guide too.",
			))
			.children(plan.spending_questions.iter().map(|question| {
				View()
					.class("gap-1 py-1")
					.child(Text(format!(
						"{} · {} a month",
						question.name,
						screen.money(question.monthly_minor)
					)))
					.child(yes_no(
						screen,
						state,
						&question.question_key,
						&question.question,
						question.enjoys,
					))
			}))
	});

	let illustrations = (!plan.illustrations.is_empty()).then(|| {
		let rows = plan
			.illustrations
			.iter()
			.map(|row| {
				format!(
					"at {} a year, {}",
					percent(row.rate_bps as i64),
					screen.money(row.value_minor)
				)
			})
			.collect::<Vec<_>>()
			.join("; ");
		View()
			.class("gap-1")
			.child(calm::section_heading("If it were invested"))
			.child(Text(format!(
				"Putting in {} a month for {} might come to {rows}.",
				screen.money(plan.monthly_needed_minor),
				months_words(plan.months)
			)))
			.child(hint(
				"Illustrations at the rates the FCA sets for projections, not a forecast. Investments can fall as well as rise, and you may get back less than you put in.",
			))
	});

	let save = {
		let screen = screen.clone();
		entry_form::primary("Save this goal", "Saving…", state.saving, move || {
			screen.save()
		})
	};

	View()
		.class("gap-4")
		.test_id("goal-plan")
		.child(screen.results.heading("Your goal plan", current, SHOW_PLAN))
		.child(headline)
		.children(
			sentences
				.into_iter()
				.map(|line| Text(line).class("text-base")),
		)
		.children(plan.workings.iter().map(|line| hint(line)))
		.children(trims)
		.children(income)
		.children(questions)
		.children(illustrations)
		.children((!current).then(|| hint("Saving uses your edited goal.")))
		.child(save)
		.children(
			state
				.saved
				.clone()
				.map(|text| Status(text).class("text-base")),
		)
		.children(plan.baseline_notes.iter().map(|note| hint(note)))
		.child(footer(
			screen,
			&plan.assumptions,
			&plan.sources,
			&plan.signposts,
		))
}

fn links(screen: &Screen, heading: &str, rows: &[GoalSourceView]) -> Option<Element> {
	(!rows.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(calm::section_heading(heading))
			.children(rows.iter().map(|row| {
				let (screen, url) = (screen.clone(), row.url.clone());
				let title = if row.grade == "secondary" {
					format!("{} (read through a summary)", row.title)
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

fn footer(
	screen: &Screen,
	assumptions: &[String],
	sources: &[GoalSourceView],
	signposts: &[GoalSourceView],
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

fn pay_row(benchmark: &PayBenchmarkView) -> String {
	let money = format_minor_for_code(benchmark.median_annual_minor, &benchmark.currency_code);
	format!("{}: {money} a year", benchmark.label)
}

fn sector(screen: &Screen, ideas: &IncomeIdeasView) -> Option<Element> {
	if ideas.pay_benchmarks.is_empty() {
		return None;
	}
	let chosen = ideas
		.sector_id
		.as_deref()
		.and_then(|id| ideas.pay_benchmarks.iter().find(|row| row.id == id));
	let first = ideas.pay_benchmarks.first()?;
	let group = |name: &str, heading: &str| {
		let options = ideas
			.pay_benchmarks
			.iter()
			.filter(|row| row.group == name)
			.map(|row| {
				let (screen, id) = (screen.clone(), row.id.clone());
				let selected = chosen.is_some_and(|chosen| chosen.id == row.id);
				calm_forms::choice(&pay_row(row), selected)
					.aria_label(format!("I work in {}", pay_row(row)))
					.on_press(move || screen.set_sector(Some(id.clone())))
			})
			.collect::<Vec<_>>();
		(!options.is_empty())
			.then(|| labelled(heading, calm_forms::radio_group(heading, "gap-2", options)))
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

fn idea(screen: &Screen, state: &State, idea: &IncomeIdeaView) -> Element {
	let answer = yes_no(
		screen,
		state,
		&idea.question_key,
		&idea.question,
		idea.enjoys,
	);
	if idea.enjoys == Some(false) {
		return View()
			.role(Role::ListItem)
			.class("relative gap-1 py-2")
			.child(calm::row_rule(Rule::Light))
			.child(hint(&format!("Not for you: {}", idea.title)))
			.child(answer);
	}
	let steps = (idea.enjoys == Some(true)).then(|| {
		View()
			.class("gap-0.5")
			.child(Text("First steps").class("text-sm font-semibold"))
			.children(
				idea.first_steps
					.iter()
					.map(|step| hint(&format!("• {step}"))),
			)
	});
	View()
		.role(Role::ListItem)
		.class("relative gap-1 py-2")
		.child(calm::row_rule(Rule::Light))
		.child(Text(idea.title.clone()).class("text-base font-semibold"))
		.child(answer)
		.child(Text(idea.earnings.clone()).class("text-base"))
		.children(steps)
		.child(hint(&format!("The catch: {}", idea.watch_out)))
		.children(
			idea.tax_note
				.as_deref()
				.map(|note| hint(&format!("Tax: {note}"))),
		)
}

fn earn_more(screen: &Screen, state: &State) -> Element {
	let body = if state.ideas_failed {
		let screen = screen.clone();
		calm::error_retry("Couldn’t read ways to earn more.", move || screen.load())
	} else if let Some(ideas) = state.ideas.as_ref() {
		View()
			.class("gap-4")
			.children(sector(screen, ideas))
			.child(
				View()
					.role(Role::List)
					.aria_label("Ways to earn more")
					.children(ideas.ideas.iter().map(|row| idea(screen, state, row))),
			)
			.children(links(screen, "Sources", &ideas.sources))
			.child(hint(GUIDANCE))
	} else {
		calm::status("Reading ways to earn more…")
	};
	View()
		.class("gap-3 pt-4")
		.test_id("earn-more")
		.child(calm::section_heading("Ways to earn more"))
		.child(hint(
			"Answer what you would enjoy, and those come first. Ask the Money Guide to talk any of them through.",
		))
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
		assert_eq!(
			goal_request(LifeGoalKind::Custom, &form, 2).unwrap_err(),
			"Give the goal a name."
		);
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
		assert_eq!(percent(2_500), "25%");
		assert_eq!(rank(Some(true)), 0);
		assert_eq!(rank(Some(false)), 2);
	}
}
