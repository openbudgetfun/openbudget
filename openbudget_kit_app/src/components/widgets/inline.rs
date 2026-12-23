//! A widget the Money guide made, under its reply: usable there, and kept or
//! changed from there.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::DefaultHasher;
use std::hash::Hash;
use std::hash::Hasher;
use std::sync::Arc;

use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::Choices;
use openbudget_widgets::Figures;
use openbudget_widgets::Permissions;
use openbudget_widgets::SavedDashboard;
use openbudget_widgets::SavedWidget;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::limits;
use serde_json::Value;
use serde_json::json;

use super::Choose;
use super::Desk;
use super::Draft;
use super::Refusal;
use super::Subject;
use super::call;
use super::canvas;
use super::leave_draft;
use super::settings;
use super::settings::Answers;
use super::words;
use crate::components::calm;
use crate::components::calm::Unavailable as _;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::quiet_action;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::remember_keyed;
use crate::routes;
use crate::routes::budgets::entity_id::more::dashboards::frame;
use crate::services::tasks;
use crate::theme::*;

/// A widget as a reply carries it: its document and what it can do. The
/// figures are not in the reply; the app reads them when it draws it.
pub(crate) struct Inline {
	spec: Arc<WidgetSpec>,
	permissions: Permissions,
	/// What it opens on, such as the envelope the person asked about.
	settings: Choices,
}

impl Inline {
	/// Reads the widget out of a reply's view.
	pub(crate) fn read(view: &Value) -> Option<Self> {
		let spec: WidgetSpec = serde_json::from_value(view.get("spec")?.clone()).ok()?;
		// The server holds every widget to these. One that breaks them did
		// not come from its builder.
		if spec.title.trim().is_empty()
			|| spec.title.chars().count() > limits::TITLE
			|| spec.source.len() > limits::SOURCE
			|| spec.queries.len() > limits::QUERIES
			|| spec.settings.len() > limits::SETTINGS
		{
			return None;
		}
		Some(Self {
			spec: Arc::new(spec),
			permissions: serde_json::from_value(view.get("permissions")?.clone()).ok()?,
			settings: view
				.get("settings")
				.and_then(|settings| serde_json::from_value(settings.clone()).ok())
				.unwrap_or_default(),
		})
	}
}

impl Inline {
	pub(crate) fn summary(&self) -> &str {
		&self.spec.summary
	}
}

#[derive(Clone, Default)]
struct State {
	/// The person asked to see it, or it is in the newest reply.
	open: bool,
	figures: Option<Arc<Figures>>,
	problem: Option<String>,
	/// The settings form is open.
	settings: bool,
	settings_problem: Option<String>,
	keeping: bool,
	kept: Option<Kept>,
}

/// Where a widget is once it is kept.
#[derive(Clone)]
struct Kept {
	widget: String,
	/// The dashboard it was put on.
	dashboard: Option<String>,
	/// That dashboard's name.
	title: String,
}

thread_local! {
	/// What the person chose in the settings of a widget in a reply, so
	/// coming back to it does not start over.
	static CHOSEN: RefCell<HashMap<u64, Choices>> = RefCell::default();
}

/// Stands for `widget` as the reply gave it. A reply's id does not: a new
/// one has an id of its own only once the conversation is read again. Another
/// person signing in on this device starts from the reply's own settings.
fn place(desk: &Desk, widget: &Inline) -> u64 {
	let mut hasher = DefaultHasher::new();
	desk.session.generation().hash(&mut hasher);
	desk.entity_id.hash(&mut hasher);
	json!([*widget.spec, widget.settings])
		.to_string()
		.hash(&mut hasher);
	hasher.finish()
}

/// Draws `widget` in the conversation. `newest` opens it at once; one in an
/// earlier reply waits to be asked for, so opening a long conversation does
/// not read the figures of every widget in it.
#[track_caller]
pub(crate) fn inline(desk: &Desk, key: &str, widget: &Inline, newest: bool) -> Element {
	let place = remember_keyed(&(key, "place"), || place(desk, widget)).get_untracked();
	let state = remember_keyed(&(key, "inline"), || State {
		open: newest,
		..State::default()
	});
	let now = state.get();
	let title = widget.spec.title.clone();
	if !now.open {
		return frame(
			&title,
			View()
				.class("w-full gap-3")
				.child(
					Text(widget.spec.summary.clone())
						.class("text-base")
						.class(LARGE_LEADING),
				)
				.child(
					SketchButton(En.widgets_show())
						.aria_label(En.widgets_show_named(&title))
						.class("self-start")
						.on_press(move || state.update(|state| state.open = true)),
				),
		)
		.test_id("guide-widget");
	}
	let answers = remember_keyed(&(key, "answers"), Answers::default);
	// Read once when it opens, and again when a button on this screen
	// changed the budget.
	{
		let (desk, spec) = (desk.clone(), Arc::clone(&widget.spec));
		let settings = now
			.figures
			.as_ref()
			.map(|figures| figures.settings.clone())
			.or_else(|| CHOSEN.with_borrow(|chosen| chosen.get(&place).cloned()))
			.unwrap_or_else(|| widget.settings.clone());
		remember_keyed(&(key, "figures", desk.made().1), move || {
			load(&desk, spec, settings, state, answers);
		});
	}
	let drawn = if let Some(figures) = &now.figures {
		canvas(
			desk,
			key,
			Subject::Draft(Arc::clone(&widget.spec)),
			&widget.spec,
			Some(figures),
			(!now.settings).then(|| {
				let spec = Arc::clone(&widget.spec);
				Arc::new(move || open_settings(&spec, state, answers)) as Choose
			}),
		)
	} else if let Some(problem) = &now.problem {
		let (desk, spec) = (desk.clone(), Arc::clone(&widget.spec));
		let settings = widget.settings.clone();
		calm::error_retry(problem.clone(), move || {
			state.update(|state| state.problem = None);
			load(&desk, Arc::clone(&spec), settings.clone(), state, answers);
		})
	} else {
		calm::status(En.widgets_loading())
	};
	View()
		.test_id("guide-widget")
		.class("w-full gap-3")
		.child(frame(&title, drawn))
		.children(chooser(desk, widget, &now, state, answers, place))
		.child(steps(desk, widget, &now, state, answers))
		.child(words::list(En.widgets_what_it_does(), &widget.permissions))
		.children(
			now.figures
				.is_some()
				.then_some(now.problem)
				.flatten()
				.map(|problem| Alert(problem).class("text-base").class(TEXT_OVERSPENT_PEN)),
		)
}

/// The widget's questions, such as which envelope it follows, while they are
/// open.
fn chooser(
	desk: &Desk,
	widget: &Inline,
	now: &State,
	state: RwSignal<State>,
	answers: RwSignal<Answers>,
	place: u64,
) -> Option<Element> {
	let figures = now.figures.as_ref().filter(|_| now.settings)?;
	let (desk, spec) = (desk.clone(), Arc::clone(&widget.spec));
	let currency = figures.currency_code.clone();
	Some(
		View()
			.class("w-full gap-4 rounded-xl border-2 p-4")
			.class(BORDER_RULE)
			.child(settings::form(&widget.spec, figures, answers))
			.children(
				now.settings_problem
					.clone()
					.map(|problem| Alert(problem).class("text-base").class(TEXT_OVERSPENT_PEN)),
			)
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-5 gap-y-2")
					.child(
						SketchPrimary(En.widgets_use_settings())
							.class("w-auto! px-4")
							.unavailable(settings::still_asks(figures, answers))
							.on_press(move || {
								match answers
									.with_untracked(|answers| answers.read(&spec, &currency))
								{
									Ok(chosen) => {
										CHOSEN.with_borrow_mut(|all| {
											all.insert(place, chosen.clone())
										});
										load(&desk, Arc::clone(&spec), chosen, state, answers);
									}
									Err(problem) => {
										state
											.update(|state| state.settings_problem = Some(problem));
									}
								}
							}),
					)
					.child(calm::action(En.widgets_not_now()).on_press(move || {
						state.update(|state| state.settings = false);
					})),
			),
	)
}

/// Keeping it, choosing what it follows and changing it, or where it was
/// kept.
fn steps(
	desk: &Desk,
	widget: &Inline,
	now: &State,
	state: RwSignal<State>,
	answers: RwSignal<Answers>,
) -> Element {
	let row = View().class("w-full flex-row flex-wrap items-center gap-x-3 gap-y-2");
	if let Some(kept) = &now.kept {
		let (navigation, entity_id) = (desk.navigation.clone(), desk.entity_id.clone());
		let Kept {
			widget,
			dashboard,
			title,
		} = kept.clone();
		return row
			.child(
				Status(if title.is_empty() {
					En.widgets_kept().to_owned()
				} else {
					En.widgets_kept_on(&title)
				})
				.class("text-base font-semibold"),
			)
			.child(calm::action(En.widgets_open_dashboard()).on_press(move || {
				navigation.navigate(match &dashboard {
					Some(id) => {
						super::leave_placed(&entity_id, widget.clone());
						routes::Dashboards::at(&entity_id, id.clone())
					}
					None => routes::Dashboards::new(&entity_id),
				});
			}));
	}
	let why = if now.keeping {
		Some(En.widgets_saving())
	} else if now.figures.is_none() {
		Some(En.widgets_loading())
	} else {
		None
	};
	let keep = {
		let (desk, spec) = (desk.clone(), Arc::clone(&widget.spec));
		SketchButton(En.widgets_keep_new())
			.test_id("guide-widget-keep")
			.unavailable(why)
			.on_press(move || keep(&desk, Arc::clone(&spec), state))
	};
	let change = {
		let (desk, spec) = (desk.clone(), Arc::clone(&widget.spec));
		let permissions = widget.permissions.clone();
		quiet_action(En.widgets_change(), Icon::Pen)
			.unavailable(why)
			.on_press(move || {
				let Some(figures) = state.with_untracked(|state| state.figures.clone()) else {
					return;
				};
				leave_draft(
					&desk.entity_id,
					Draft {
						spec: (*spec).clone(),
						permissions: permissions.clone(),
						figures: (*figures).clone(),
					},
				);
				desk.navigation
					.navigate(routes::Widget::describe(&desk.entity_id, None));
			})
	};
	let choose = (!widget.spec.settings.is_empty() && !now.settings).then(|| {
		let spec = Arc::clone(&widget.spec);
		quiet_action(En.widgets_settings(), Icon::Settings)
			.unavailable(why)
			.on_press(move || open_settings(&spec, state, answers))
	});
	row.child(keep).children(choose).child(change)
}

fn open_settings(spec: &WidgetSpec, state: RwSignal<State>, answers: RwSignal<Answers>) {
	let Some(chosen) = state.with_untracked(|state| Some(state.figures.as_ref()?.settings.clone()))
	else {
		return;
	};
	answers.set(Answers::of(spec, &chosen));
	state.update(|state| {
		state.settings = true;
		state.settings_problem = None;
	});
}

fn load(
	desk: &Desk,
	spec: Arc<WidgetSpec>,
	settings: Choices,
	state: RwSignal<State>,
	answers: RwSignal<Answers>,
) {
	let desk = desk.clone();
	tasks::spawn(async move {
		let answer = call::<Figures>(
			&desk.session,
			"widget",
			"getFigures",
			json!({"entityId": desk.entity_id, "spec": *spec, "settings": settings}),
		)
		.await;
		// It asks at once what only the person can say.
		let asks = matches!(&answer, Ok(figures) if !figures.unanswered.is_empty());
		if let Ok(figures) = &answer
			&& asks
		{
			answers.try_update(|answers| *answers = Answers::of(&spec, &figures.settings));
		}
		state.try_update(|state| match answer {
			Ok(figures) => {
				state.figures = Some(Arc::new(figures));
				state.problem = None;
				state.settings = asks;
			}
			Err(Refusal::Gone) => {}
			Err(refusal) => state.problem = Some(refusal.words()),
		});
	});
}

fn keep(desk: &Desk, spec: Arc<WidgetSpec>, state: RwSignal<State>) {
	let Some(settings) = state.with_untracked(|state| {
		let figures = state.figures.as_ref()?;
		(!state.keeping && state.kept.is_none()).then(|| figures.settings.clone())
	}) else {
		return;
	};
	state.update(|state| {
		state.keeping = true;
		state.problem = None;
	});
	let desk = desk.clone();
	tasks::spawn(async move {
		let args = json!({"entityId": desk.entity_id, "spec": *spec, "settings": settings});
		let saved = match call::<SavedWidget>(&desk.session, "widget", "save", args).await {
			Ok(saved) => saved,
			Err(refusal) => {
				state.try_update(|state| {
					state.keeping = false;
					if refusal != Refusal::Gone {
						state.problem = Some(refusal.words());
					}
				});
				return;
			}
		};
		let placed = call::<SavedDashboard>(
			&desk.session,
			"dashboard",
			"place",
			json!({"widgetId": &saved.id}),
		)
		.await;
		state.try_update(|state| {
			state.keeping = false;
			// Kept either way. Without a place on a dashboard it is among the
			// saved widgets, which the dashboards screen offers.
			let (dashboard, title) = placed.map_or_else(
				|_| (None, String::new()),
				|dashboard| (Some(dashboard.id), dashboard.title),
			);
			state.kept = Some(Kept {
				widget: saved.id,
				dashboard,
				title,
			});
		});
	});
}
