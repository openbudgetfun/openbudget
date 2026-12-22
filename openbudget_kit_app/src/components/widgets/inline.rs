//! A widget the Money guide made, under its reply: usable there, and kept or
//! changed from there.

use std::sync::Arc;

use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::Figures;
use openbudget_widgets::Permissions;
use openbudget_widgets::SavedDashboard;
use openbudget_widgets::SavedWidget;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::limits;
use serde_json::Value;
use serde_json::json;

use super::Desk;
use super::Draft;
use super::Refusal;
use super::Subject;
use super::call;
use super::canvas;
use super::leave_draft;
use super::words;
use crate::components::calm;
use crate::components::calm::Unavailable as _;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::quiet_action;
use crate::components::sketch::SketchButton;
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
	keeping: bool,
	/// The dashboard it was put on, once kept: its id and name.
	kept: Option<(Option<String>, String)>,
}

/// Draws `widget` in the conversation. `newest` opens it at once; one in an
/// earlier reply waits to be asked for, so opening a long conversation does
/// not read the figures of every widget in it.
#[track_caller]
pub(crate) fn inline(desk: &Desk, key: &str, widget: &Inline, newest: bool) -> Element {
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
	// Read once when it opens, and again when a button on this screen
	// changed the budget.
	{
		let (desk, spec) = (desk.clone(), Arc::clone(&widget.spec));
		remember_keyed(&(key, "figures", desk.made().1), move || {
			load(&desk, spec, state);
		});
	}
	let drawn = if let Some(figures) = &now.figures {
		canvas(
			desk,
			key,
			Subject::Draft(Arc::clone(&widget.spec)),
			&widget.spec,
			Some(figures),
		)
	} else if let Some(problem) = &now.problem {
		let (desk, spec) = (desk.clone(), Arc::clone(&widget.spec));
		calm::error_retry(problem.clone(), move || {
			state.update(|state| state.problem = None);
			load(&desk, Arc::clone(&spec), state);
		})
	} else {
		calm::status(En.widgets_loading())
	};
	View()
		.test_id("guide-widget")
		.class("w-full gap-2")
		.child(frame(&title, drawn))
		.child(words::list(En.widgets_what_it_does(), &widget.permissions))
		.child(steps(desk, widget, &now, state))
		.children(
			now.figures
				.is_some()
				.then_some(now.problem)
				.flatten()
				.map(|problem| Alert(problem).class("text-base").class(TEXT_OVERSPENT_PEN)),
		)
}

/// Keeping it, and changing it, or where it was kept.
fn steps(desk: &Desk, widget: &Inline, now: &State, state: RwSignal<State>) -> Element {
	let row = View().class("w-full flex-row flex-wrap items-center gap-x-3 gap-y-2");
	if let Some((dashboard, title)) = &now.kept {
		let (navigation, entity_id) = (desk.navigation.clone(), desk.entity_id.clone());
		let dashboard = dashboard.clone();
		return row
			.child(
				Status(if title.is_empty() {
					En.widgets_kept().to_owned()
				} else {
					En.widgets_kept_on(title)
				})
				.class("text-base font-semibold"),
			)
			.child(calm::action(En.widgets_open_dashboard()).on_press(move || {
				navigation.navigate(match &dashboard {
					Some(id) => routes::Dashboards::at(&entity_id, id.clone()),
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
		quiet_action(En.widgets_change(), Icon::Settings)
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
	row.child(keep).child(change)
}

fn load(desk: &Desk, spec: Arc<WidgetSpec>, state: RwSignal<State>) {
	let desk = desk.clone();
	tasks::spawn(async move {
		let answer = call::<Figures>(
			&desk.session,
			"widget",
			"getFigures",
			json!({"entityId": desk.entity_id, "spec": *spec, "settings": {}}),
		)
		.await;
		state.try_update(|state| match answer {
			Ok(figures) => {
				state.figures = Some(Arc::new(figures));
				state.problem = None;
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
			json!({"widgetId": saved.id}),
		)
		.await;
		state.try_update(|state| {
			state.keeping = false;
			// Kept either way. Without a place on a dashboard it is among the
			// saved widgets, which the dashboards screen offers.
			state.kept = Some(placed.map_or_else(
				|_| (None, String::new()),
				|dashboard| (Some(dashboard.id), dashboard.title),
			));
		});
	});
}
