//! Make a widget: say what it shows and does, look at it with this budget's
//! own figures, ask for changes until it is right, then keep it.

use std::sync::Arc;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::Choices;
use openbudget_widgets::Composed;
use openbudget_widgets::Figures;
use openbudget_widgets::OpenWidget;
use openbudget_widgets::Permissions;
use openbudget_widgets::SavedDashboard;
use openbudget_widgets::SavedWidget;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::WidgetVersion;
use openbudget_widgets::capabilities;
use serde_json::Value;
use serde_json::json;

use super::dashboards::Dashboards;
use super::dashboards::HUE;
use super::dashboards::frame;
use super::gallery::Gallery;
use crate::components::calm;
use crate::components::calm::Unavailable as _;
use crate::components::calm_forms::display_date;
use crate::components::guide::failure;
use crate::components::guide::failure::Failure;
use crate::components::guide::failure::Step;
use crate::components::guide::provider;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::Form;
use crate::components::ledger_layout::Parts;
use leptoskit_skribble::ink::tone_class;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::pane;
use crate::components::ledger_layout::quiet_action;
use crate::components::ledger_layout::sheet;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::sketch_input;
use crate::components::widgets::Desk;
use crate::components::widgets::Refusal;
use crate::components::widgets::Subject;
use crate::components::widgets::call;
use crate::components::widgets::Choose;
use crate::components::widgets::canvas;
use crate::components::widgets::settings;
use crate::components::widgets::settings::Answers;
use crate::components::widgets::leave_placed;
use crate::components::widgets::leave_word;
use crate::components::widgets::take_draft;
use crate::components::widgets::words;
use crate::navigation;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Plans;
use crate::routes::Route as AppRoute;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

/// The longest request, in characters. The server holds to the same.
const REQUEST: usize = 2000;
/// How many earlier requests go along with a new one, so "make it smaller"
/// means the same thing to whoever writes the widget.
const EARLIER: usize = 6;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Widget {
	pub entity_id: String,
	/// The widget to change; a new one when absent.
	pub id: Option<String>,
	/// The dashboard a new one goes on.
	pub onto: Option<String>,
}

impl Widget {
	/// A new widget, for the dashboard `onto`.
	pub fn describe(entity_id: impl Into<String>, onto: Option<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			id: None,
			onto,
		}
	}

	/// A widget the person keeps.
	pub fn change(entity_id: impl Into<String>, id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			id: Some(id.into()),
			onto: None,
		}
	}
}

/// One version of the widget being made.
#[derive(Clone, Debug, PartialEq)]
struct Made {
	/// Names this version, so what is typed into one does not show in the
	/// next.
	number: usize,
	spec: Arc<WidgetSpec>,
	permissions: Permissions,
	figures: Arc<Figures>,
	/// What the person asked for, or nothing for the version they kept.
	request: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Trouble {
	/// The AI could not be asked, or did not answer.
	Guide(Failure),
	/// The server's sentence, or why the AI says it cannot be made.
	Said(String),
}

#[derive(Clone, Default)]
struct State {
	/// The widget as the person keeps it.
	kept: Option<Arc<SavedWidget>>,
	loading: bool,
	failed: Option<String>,
	/// Every version since the screen opened, and the one on screen.
	made: Vec<Made>,
	at: usize,
	/// Counts versions, so no two share a number.
	count: usize,
	asking: bool,
	trouble: Option<Trouble>,
	saving: bool,
	/// The settings form is open.
	settings: bool,
	settings_problem: Option<String>,
	/// Earlier saved versions, once asked for.
	history: Option<Vec<WidgetVersion>>,
	history_open: bool,
	/// The message box's words are set from here when this grows.
	typed: u64,
}

impl State {
	fn now(&self) -> Option<&Made> {
		self.made.get(self.at)
	}

	/// Puts a new version on screen. What came after the one it was made
	/// from is gone, as undo works everywhere.
	fn push(
		&mut self,
		spec: WidgetSpec,
		permissions: Permissions,
		figures: Figures,
		request: Option<String>,
	) {
		self.count += 1;
		if !self.made.is_empty() {
			self.made.truncate(self.at + 1);
		}
		self.made.push(Made {
			number: self.count,
			spec: Arc::new(spec),
			permissions,
			figures: Arc::new(figures),
			request,
		});
		self.at = self.made.len() - 1;
	}

	/// Whether the version on screen differs from the one that is kept.
	fn unsaved(&self) -> bool {
		self.now().is_some_and(|now| {
			self.kept
				.as_ref()
				.is_none_or(|kept| kept.spec != *now.spec || kept.settings != now.figures.settings)
		})
	}
}

#[derive(Clone)]
struct Screen {
	route: Widget,
	navigation: Navigation,
	desk: Desk,
	generation: u64,
	state: RwSignal<State>,
	text: RwSignal<String>,
	answers: RwSignal<Answers>,
	provider: provider::Sheet,
	provider_open: RwSignal<bool>,
}

impl Screen {
	fn active(&self) -> bool {
		self.desk.session.generation() == self.generation
			&& self.navigation.current() == AppRoute::Widget(self.route.clone())
			&& self.state.try_with_untracked(|_| ()).is_some()
	}

	fn load(&self) {
		let Some(id) = self.route.id.clone() else {
			return;
		};
		self.state.update(|state| {
			state.loading = true;
			state.failed = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let answer = call::<OpenWidget>(
				&screen.desk.session,
				"widget",
				"get",
				json!({"widgetId": id, "capabilities": capabilities()}),
			)
			.await;
			if !screen.active() {
				return;
			}
			if !screen.desk.session.is_signed_in() {
				navigation::session_ended(&screen.navigation, &screen.desk.session, Login);
				return;
			}
			screen.state.update(|state| {
				state.loading = false;
				match answer {
					Ok(open) => {
						let widget = open.widget;
						match open.figures {
							Some(figures) => state.push(
								widget.spec.clone(),
								widget.permissions.clone(),
								figures,
								None,
							),
							None => state.failed = Some(En.widgets_too_new().to_owned()),
						}
						state.kept = Some(Arc::new(widget));
					}
					Err(Refusal::Gone) => {}
					Err(refusal) => state.failed = Some(refusal.words()),
				}
			});
		});
	}

	/// Reads the version on screen's figures again, with `settings`.
	fn refresh(&self, settings: Option<Choices>) {
		let Some(now) = self.state.with_untracked(|state| state.now().cloned()) else {
			return;
		};
		let settings = settings.unwrap_or_else(|| now.figures.settings.clone());
		let screen = self.clone();
		tasks::spawn(async move {
			let answer = call::<Figures>(
				&screen.desk.session,
				"widget",
				"getFigures",
				json!({
					"entityId": screen.route.entity_id,
					"spec": *now.spec,
					"settings": settings,
				}),
			)
			.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| match answer {
				Ok(figures) => {
					let figures = Arc::new(figures);
					for made in &mut state.made {
						if made.number == now.number {
							made.figures = figures.clone();
						}
					}
					state.settings = false;
				}
				Err(Refusal::Gone) => {}
				Err(refusal) => state.settings_problem = Some(refusal.words()),
			});
		});
	}

	/// Asks for a widget, or for a change to the one on screen.
	fn ask(&self) {
		let request: String = self
			.text
			.with_untracked(|text| text.trim().chars().take(REQUEST).collect());
		if request.is_empty() {
			self.state.update(|state| {
				state.trouble = Some(Trouble::Said(En.widgets_ask_empty().to_owned()));
			});
			return;
		}
		let Some((now, earlier)) = self.state.with_untracked(|state| {
			(!state.asking && !state.saving && !state.loading).then(|| {
				let mut earlier: Vec<String> = state
					.made
					.iter()
					.take(state.at + 1)
					.filter_map(|made| made.request.clone())
					.collect();
				let extra = earlier.len().saturating_sub(EARLIER);
				earlier.drain(..extra);
				(state.now().cloned(), earlier)
			})
		}) else {
			return;
		};
		self.state.update(|state| {
			state.asking = true;
			state.trouble = None;
			state.settings = false;
		});
		self.desk.hush();
		let mut args = json!({
			"entityId": self.route.entity_id,
			"request": request,
			"earlier": earlier,
			"capabilities": capabilities(),
		});
		if let Some(now) = &now {
			args["spec"] = json!(*now.spec);
			args["settings"] = json!(now.figures.settings);
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let answer = call::<Value>(&screen.desk.session, "widget", "compose", args).await;
			if !screen.active() {
				return;
			}
			let made = match answer {
				Ok(answer) => serde_json::from_value::<Composed>(answer["made"].clone())
					.map_err(|_| {
						Trouble::Said(
							answer["cannot"]
								.as_str()
								.unwrap_or(En.widgets_failed())
								.to_owned(),
						)
					}),
				Err(Refusal::Said(sentence)) => Err(Trouble::Said(sentence)),
				Err(Refusal::Failed(failure)) => Err(Trouble::Guide(failure)),
				Err(Refusal::Gone) => {
					screen.state.update(|state| state.asking = false);
					return;
				}
			};
			// The box empties before the screen redraws, because it is drawn
			// with the words it holds then.
			if made.is_ok() {
				screen.text.set(String::new());
			}
			screen.state.update(|state| {
				state.asking = false;
				match made {
					Ok(made) => {
						state.push(made.spec, made.permissions, made.figures, Some(request));
						state.typed += 1;
					}
					Err(trouble) => state.trouble = Some(trouble),
				}
			});
		});
	}

	fn step(&self, by: isize) {
		self.state.update(|state| {
			state.at = state
				.at
				.saturating_add_signed(by)
				.min(state.made.len().saturating_sub(1));
			state.settings = false;
			state.trouble = None;
		});
	}

	fn suggest(&self, words: &str) {
		self.text.set(words.to_owned());
		self.state.update(|state| state.typed += 1);
	}

	fn open_settings(&self) {
		let Some(now) = self.state.with_untracked(|state| state.now().cloned()) else {
			return;
		};
		self.answers
			.set(Answers::of(&now.spec, &now.figures.settings));
		self.state.update(|state| {
			state.settings = true;
			state.settings_problem = None;
		});
	}

	fn save_settings(&self) {
		let Some(now) = self.state.with_untracked(|state| state.now().cloned()) else {
			return;
		};
		match self
			.answers
			.with_untracked(|answers| answers.read(&now.spec, &now.figures.currency_code))
		{
			Ok(choices) => self.refresh(Some(choices)),
			Err(problem) => {
				self.state
					.update(|state| state.settings_problem = Some(problem));
			}
		}
	}

	/// Keeps the version on screen, then shows it on its dashboard.
	fn save(&self) {
		let Some((now, kept)) = self.state.with_untracked(|state| {
			let now = state.now()?.clone();
			(!state.saving && !state.asking).then(|| (now, state.kept.clone()))
		}) else {
			return;
		};
		self.state.update(|state| {
			state.saving = true;
			state.trouble = None;
		});
		let mut args = json!({
			"entityId": self.route.entity_id,
			"spec": *now.spec,
			"settings": now.figures.settings,
			"request": now.request,
		});
		if let Some(kept) = &kept {
			args["widgetId"] = json!(kept.id);
			args["revision"] = json!(kept.revision);
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let session = &screen.desk.session;
			let saved = call::<SavedWidget>(session, "widget", "save", args).await;
			let saved = match saved {
				Ok(saved) => saved,
				Err(refusal) => {
					screen.state.try_update(|state| {
						state.saving = false;
						if refusal != Refusal::Gone {
							state.trouble = Some(Trouble::Said(refusal.words()));
						}
					});
					return;
				}
			};
			let id = saved.id.clone();
			let title = saved.spec.title.clone();
			// Kept from here on: trying again after a failure below changes
			// this widget rather than making a second one.
			screen
				.state
				.try_update(|state| state.kept = Some(Arc::new(saved)));
			if kept.is_some() {
				if screen.active() {
					navigation::return_to(
						&screen.navigation,
						Dashboards::new(&screen.route.entity_id),
					);
				}
				return;
			}
			let mut args = json!({"widgetId": &id});
			if let Some(onto) = &screen.route.onto {
				args["dashboardId"] = json!(onto);
			}
			let placed = call::<SavedDashboard>(session, "dashboard", "place", args).await;
			if !screen.active() {
				return;
			}
			match placed {
				Ok(dashboard) => {
					let onto = screen.route.onto.as_ref();
					if onto.is_some_and(|onto| *onto != dashboard.id) {
						leave_word(
							&screen.route.entity_id,
							En.dashboards_placed_elsewhere(&title),
						);
					}
					leave_placed(&screen.route.entity_id, id);
					navigation::return_to(
						&screen.navigation,
						Dashboards::at(&screen.route.entity_id, dashboard.id),
					);
				}
				// It is kept, so the dashboards screen offers it from there.
				Err(_) => {
					leave_word(&screen.route.entity_id, En.widgets_kept().to_owned());
					navigation::return_to(
						&screen.navigation,
						Dashboards::new(&screen.route.entity_id),
					);
				}
			}
		});
	}

	fn show_history(&self) {
		let Some(kept) = self.state.with_untracked(|state| state.kept.clone()) else {
			return;
		};
		self.state.update(|state| state.history_open = true);
		let screen = self.clone();
		tasks::spawn(async move {
			let answer = call::<Vec<WidgetVersion>>(
				&screen.desk.session,
				"widget",
				"listVersions",
				json!({"widgetId": kept.id}),
			)
			.await;
			screen.state.try_update(|state| match answer {
				Ok(versions) => state.history = Some(versions),
				Err(Refusal::Gone) => {}
				Err(refusal) => {
					state.history_open = false;
					state.trouble = Some(Trouble::Said(refusal.words()));
				}
			});
		});
	}

	fn restore(&self, revision: i32) {
		let Some(kept) = self.state.with_untracked(|state| state.kept.clone()) else {
			return;
		};
		let screen = self.clone();
		tasks::spawn(async move {
			let answer = call::<SavedWidget>(
				&screen.desk.session,
				"widget",
				"restore",
				json!({"widgetId": kept.id, "revision": revision}),
			)
			.await;
			let gone_back = answer.is_ok();
			screen.state.try_update(|state| {
				state.history_open = false;
				state.history = None;
				match answer {
					Ok(_) => {
						state.made.clear();
						state.at = 0;
					}
					Err(Refusal::Gone) => {}
					Err(refusal) => state.trouble = Some(Trouble::Said(refusal.words())),
				}
			});
			if gone_back && screen.active() {
				screen.load();
			}
		});
	}

	fn leave(&self) {
		navigation::return_to(&self.navigation, Dashboards::new(&self.route.entity_id));
	}
}

#[component]
pub fn Page(route: &Widget, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (&route.entity_id, &route.id, generation);
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		desk: Desk::remember(&session, navigation, &route.entity_id),
		generation,
		state: remember_keyed(&key, || {
			let mut state = State::default();
			// The Money guide may have left one to change.
			if route.id.is_none()
				&& let Some(draft) = take_draft(&route.entity_id)
			{
				state.push(draft.spec, draft.permissions, draft.figures, None);
			}
			state
		}),
		text: remember_keyed(&(key, "text"), String::new),
		answers: remember_keyed(&(key, "answers"), Answers::default),
		provider: provider::Sheet::remember(&session),
		provider_open: remember_keyed(&(key, "provider"), || false),
	};
	{
		let opening = screen.clone();
		remember_keyed(&(key, "load"), move || opening.load());
		// A button in the preview changed something: show it.
		let made = screen.desk.made().1;
		let changed = screen.clone();
		remember_keyed(&(key, "made", made), move || {
			if made > 0 {
				changed.refresh(None);
			}
		});
	}
	let state = screen.state.get();
	let new = route.id.is_none();

	let back = {
		let screen = screen.clone();
		calm::back_action(En.dashboards_title()).on_press(move || screen.leave())
	};
	let title = calm::title_in(
		if new {
			En.widgets_make_title()
		} else {
			En.widgets_change_title()
		},
		HUE,
	);
	let body = if let Some(problem) = &state.failed {
		let screen = screen.clone();
		calm::error_retry(problem.clone(), move || screen.load())
	} else if state.loading {
		calm::status(En.widgets_loading())
	} else {
		let wide = navigation::table_width();
		let preview = preview(&screen, &state);
		let talk = talk(&screen, &state, new);
		// On a phone what was made comes first, with the box to change it
		// under it; on a wide screen they sit side by side.
		View()
			.class("w-full items-start gap-6")
			.class(if wide { "flex-row" } else { "flex-col" })
			.children(if wide {
				vec![
					talk.class("w-[24rem] shrink-0"),
					preview.unwrap_or_else(nothing_yet).class("min-w-0 flex-1"),
				]
			} else {
				// Before anything is made, a short example leads instead.
				preview
					.or_else(|| new.then(nothing_yet_compact))
					.into_iter()
					.chain([talk.class("w-full")])
					.collect()
			})
	};
	let page = ScrollView().class("h-full w-full shrink-0").child(
		calm::column("max-w-[76rem]")
			.class("gap-5 pb-24")
			.child(calm::page_head(Some(back.class("self-start")), title))
			.child(body),
	);
	View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full")
		.class(BG_PAPER)
		.child(page)
		.children(screen.desk.notice().map(|notice| {
			View()
				.class("absolute right-4 bottom-4 left-4 items-center")
				.child(notice.class("w-full max-w-[36rem]"))
		}))
		.children(history(&screen, &state))
		.children(screen.desk.sheet())
		.children(screen.provider_open.get().then(|| provider_sheet(&screen)))
}

/// The person's own AI provider, for when OpenBudget's cannot answer.
fn provider_sheet(screen: &Screen) -> Element {
	let (provider, open, state) = (screen.provider, screen.provider_open, screen.state);
	provider::sheet(
		provider,
		&screen.desk.session,
		move || {
			provider.close();
			open.set(false);
		},
		move || state.update(|state| state.trouble = None),
	)
}

/// One idea to start from: a full-width row with its icon in its own hue,
/// the words on the left.
fn idea(words: &str, icon: Icon, hue: crate::theme::Hue) -> Element {
	Pressable(words.to_owned())
		.class("min-h-12 w-full flex-row items-center gap-3 rounded-xl border-2 px-3 py-2")
		.class(tone_class("border", hue.pen))
		.class(tone_class("bg", hue.wash))
		.child(
			View()
				.aria_hidden(true)
				.class("size-8 shrink-0 items-center justify-center rounded-lg")
				.class(tone_class("bg", PAPER))
				.child(icon.draw("size-5", hue.pen)),
		)
		.child(
			Text(words.to_owned())
				.class("min-w-0 flex-1 text-[0.9375rem] font-semibold")
				.class(TEXT_INK),
		)
}

/// Where the widget will be, before there is one: a tall drawn card with a
/// faint example chart in it (groceries by day, with its figures and days),
/// as tall as the box beside it.
fn nothing_yet() -> Element {
	example(false)
}

/// The example chart on its own, shorter, for a phone: it leads the page
/// so the first screen shows what a widget can be.
fn nothing_yet_compact() -> Element {
	example(true)
}

fn example(compact: bool) -> Element {
	// One series in one colour: the page's hue, with the latest day drawn
	// at full strength.
	// The last seven days, ending today. Heights leave room above the
	// tallest bar for its figure, so no figure reaches the title.
	let bars = [
		("W", "£24", "h-[44%]", false),
		("T", "£38", "h-[70%]", false),
		("F", "£14", "h-[26%]", false),
		("S", "£28", "h-[51%]", false),
		("S", "£22", "h-[40%]", false),
		("M", "£18", "h-[33%]", false),
		("T", "£32", "h-[58%]", true),
	];
	let column = |(day, figure, height, latest): (&str, &str, &str, bool)| {
		View()
			.class("h-full min-w-0 flex-1 items-center justify-end gap-0")
			.child(
				Text(figure.to_owned())
					.class("pb-1 text-[0.8125rem]")
					.class(crate::theme::FIGURES)
					.class(TEXT_INK_2),
			)
			.child(
				View().class("w-full px-1.5").class(height).child(
					View()
						.class("h-full w-full rounded-t-md border-2")
						.class(tone_class("border", HUE.pen))
						.class(tone_class("bg", if latest { HUE.pen } else { HUE.wash })),
				),
			)
			.child(View().class("h-0.5 w-full").class(tone_class("bg", crate::theme::INK_3)))
			.child(Text(day.to_owned()).class("pt-1 text-[0.8125rem] font-semibold").class(TEXT_INK_2))
	};
	let ghost = View()
		.aria_hidden(true)
		.class("w-full gap-3")
		.child(
			View()
				.class("w-full flex-row items-center justify-between gap-3")
				.child(Text(En.widgets_preview_example()).class(DISPLAY).class("min-w-0 flex-1 text-lg"))
				.child(
					Text("£176")
						.class("shrink-0 text-lg")
						.class(crate::theme::FIGURES)
						.class(TEXT_INK),
				),
		)
		.child(
			View()
				.class(if compact { "h-36" } else { "h-48" })
				.class("w-full flex-row items-end gap-0 px-2")
				.children(bars.into_iter().map(column)),
		);
	if compact {
		return crate::components::sketch::sticker(
			HUE,
			52,
			View().class("w-full gap-3 px-4 py-4").child(ghost),
		);
	}
	crate::components::sketch::sticker(
		HUE,
		52,
		View()
			.class("min-h-[26rem] w-full justify-center gap-6 px-6 py-8")
			.child(ghost)
			.child(calm::rule(calm::Rule::Light))
			.child(
				Text(En.widgets_preview_empty())
					.class("w-full text-center text-base")
					.class(LARGE_LEADING)
					.class(TEXT_INK_2),
			),
	)
}

/// The version on screen, with this budget's own figures.
fn preview(screen: &Screen, state: &State) -> Option<Element> {
	let now = state.now()?;
	let key = format!("draft-{}", now.number);
	let canvas = canvas(
		&screen.desk,
		&key,
		Subject::Draft(now.spec.clone()),
		&now.spec,
		Some(&now.figures),
		(!state.settings).then(|| {
			let screen = screen.clone();
			Arc::new(move || screen.open_settings()) as Choose
		}),
	);
	let step = |label: &str, icon: Icon, by: isize, can: bool, why: &'static str| {
		let screen = screen.clone();
		quiet_action(label, icon)
			.unavailable((!can).then_some(why))
			.class(if can { "" } else { "opacity-50!" })
			.on_press(move || screen.step(by))
	};
	let controls = View()
		.class("w-full flex-row flex-wrap items-center gap-x-3 gap-y-1")
		.children((state.made.len() > 1).then(|| {
			step(
				En.widgets_undo(),
				Icon::Left,
				-1,
				state.at > 0,
				En.widgets_undo_first(),
			)
		}))
		.children((state.made.len() > 1).then(|| {
			step(
				En.widgets_redo(),
				Icon::Right,
				1,
				state.at + 1 < state.made.len(),
				En.widgets_redo_last(),
			)
		}))
		.children(
			(!now.spec.settings.is_empty() && now.figures.missing.is_none() && !state.settings)
				.then(|| {
					let screen = screen.clone();
					quiet_action(En.widgets_settings(), Icon::Settings)
						.on_press(move || screen.open_settings())
				}),
		);
	let settings = state.settings.then(|| {
		let (save, close) = (screen.clone(), screen.state);
		View()
			.class("w-full gap-4 rounded-xl border-2 p-4")
			.class(BORDER_RULE)
			.child(settings::form(&now.spec, &now.figures, screen.answers))
			.children(
				state
					.settings_problem
					.clone()
					.map(|problem| Alert(problem).class("text-base").class(TEXT_OVERSPENT_PEN)),
			)
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-5 gap-y-2")
					.child(
						SketchPrimary(En.widgets_use_settings())
							.class("w-auto! px-4")
							.unavailable(settings::still_asks(&now.figures, screen.answers))
							.on_press(move || save.save_settings()),
					)
					.child(calm::action(En.widgets_not_now()).on_press(move || {
						close.update(|state| state.settings = false);
					})),
			)
	});
	Some(
		View()
			.class("w-full gap-3")
			.child(frame(&now.spec.title, canvas))
			.child(controls)
			.children(settings)
			.child(words::list(En.widgets_what_it_does(), &now.permissions)),
	)
}

/// The box the person describes it in, and what to do with the result.
fn talk(screen: &Screen, state: &State, new: bool) -> Element {
	let first = state.made.is_empty();
	let text = screen.text;
	let label = if first {
		En.widgets_ask_first()
	} else {
		En.widgets_ask_change()
	};
	let key_screen = screen.clone();
	let _ = state.typed;
	let field = sketch_input(
		TextArea()
			.aria_label(label)
			.placeholder(if first {
				En.widgets_ask_first_hint()
			} else {
				En.widgets_ask_change_hint()
			})
			.class(concat!(
				"h-28 min-h-28 max-h-56 py-2.5 font-[var(--body)]",
				"!"
			))
			.bind_value(move || text.get())
			.on_change(move |value| text.set(value.to_owned()))
			.on_key(move |press| {
				if press.key == "Enter" && !press.shift && !press.alt {
					key_screen.ask();
					return EventOutcome::Handled;
				}
				EventOutcome::Unhandled
			}),
	);
	let ask = {
		let screen = screen.clone();
		let label = if first {
			En.widgets_make()
		} else {
			En.widgets_make_change()
		};
		SketchPrimary(label)
			.test_id("widget-ask")
			.class("w-auto! px-4")
			.unavailable(state.asking.then_some(En.widgets_making()))
			.on_press(move || screen.ask())
	};
	let suggestions = first.then(|| {
		View()
			.class("w-full gap-2")
			.child(
				Text(En.widgets_suggestions())
					.class("text-sm font-semibold")
					.class(TEXT_INK_2),
			)
			.child(
				View().class("w-full gap-2").children(
					[
						(En.widgets_suggest_week(), Icon::Recurring, SUN),
						(En.widgets_suggest_bills(), Icon::Invoice, PINK),
						(En.widgets_suggest_move(), Icon::Transfer, GRAPE),
						(En.widgets_suggest_goal(), Icon::PiggyBank, MINT),
						(En.widgets_suggest_split(), Icon::Reflect, TEAL),
					]
					.into_iter()
					.map(|(words, icon, hue)| {
						let screen = screen.clone();
						idea(words, icon, hue).on_press(move || screen.suggest(words))
					}),
				),
			)
	});
	let trouble = state.trouble.clone().map(|trouble| match trouble {
		Trouble::Said(sentence) => Alert(sentence)
			.test_id("widget-trouble")
			.class("text-base")
			.class(LARGE_LEADING)
			.class(TEXT_OVERSPENT_PEN),
		Trouble::Guide(failure) => {
			let screen = screen.clone();
			failure::panel(failure, false, move |step| match step {
				Step::Plans => screen
					.navigation
					.navigate(Plans::new(&screen.route.entity_id)),
				Step::Provider(_) => {
					screen.provider.load(&screen.desk.session);
					screen.provider_open.set(true);
				}
				_ => screen.ask(),
			})
		}
	});
	let save = (!first).then(|| {
		let save = screen.clone();
		let unsaved = state.unsaved();
		let why = if state.saving {
			Some(En.widgets_saving())
		} else if state.asking {
			Some(En.widgets_making())
		} else if !unsaved {
			Some(En.widgets_nothing_to_save())
		} else {
			None
		};
		View()
			.class("relative w-full gap-2 pt-4")
			.child(calm::rule(calm::Rule::Light).class("absolute top-0 left-0"))
			.child(
				SketchPrimary(if new {
					En.widgets_keep_new()
				} else {
					En.widgets_keep_changes()
				})
				.test_id("widget-save")
				.class("w-full")
				.unavailable(why)
				.on_press(move || save.save()),
			)
			.children(state.kept.is_some().then(|| {
				let screen = screen.clone();
				calm::action(En.widgets_history())
					.class("self-start")
					.on_press(move || screen.show_history())
			}))
	});
	let gallery = first.then(|| {
		let screen = screen.clone();
		calm::action(En.widgets_or_gallery())
			.class("self-start")
			.on_press(move || {
				screen
					.navigation
					.navigate(Gallery::new(&screen.route.entity_id));
			})
	});
	View()
		.class("gap-4")
		.child(
			View()
				.class("w-full gap-2")
				.child(
					Text(label)
						.aria_hidden(true)
						.class("text-base font-semibold"),
				)
				.child(field)
				.child(
					View()
						.class("w-full flex-row flex-wrap items-center gap-x-4 gap-y-2")
						.child(ask)
						.children(state.asking.then(|| calm::status(En.widgets_making()))),
				),
		)
		.children(trouble)
		.children(suggestions)
		.children(save)
		.children(gallery)
		.child(
			Text(En.widgets_guidance())
				.class("text-[0.8125rem]")
				.class(TEXT_INK_2),
		)
}

/// Earlier saved versions, to go back to.
fn history(screen: &Screen, state: &State) -> Option<Element> {
	if !state.history_open {
		return None;
	}
	let signal = screen.state;
	let close = move || signal.update(|state| state.history_open = false);
	let header = View()
		.class("w-full flex-row items-start justify-between gap-2 px-4 pt-3")
		.child(
			Heading(2, En.widgets_history())
				.class(DISPLAY)
				.class("min-w-0 flex-1 text-2xl leading-tight"),
		)
		.child(icon_button(En.widgets_close(), Icon::Close).on_press(close));
	let body = match &state.history {
		None => calm::status(En.widgets_loading()),
		Some(versions) if versions.is_empty() => Text(En.widgets_history_empty())
			.class("text-base")
			.class(LARGE_LEADING),
		Some(versions) => View()
			.role(Role::List)
			.aria_label(En.widgets_history())
			.class("w-full")
			.children(versions.iter().map(|version| {
				let day = version.created_at.get(..10).unwrap_or(&version.created_at);
				let (screen, revision) = (screen.clone(), version.revision);
				View()
					.role(Role::ListItem)
					.class("relative w-full flex-row items-center justify-between gap-3 py-2")
					.child(calm::row_rule(calm::Rule::Light))
					.child(
						View()
							.class("min-w-0 flex-1 gap-0.5")
							.child(Text(version.title.clone()).class("text-base font-semibold"))
							.child(
								Text(version.request.as_ref().map_or_else(
									|| display_date(day),
									|request| format!("{} · {request}", display_date(day)),
								))
								.class("text-sm")
								.class(TEXT_INK_2),
							),
					)
					.child(
						calm::action(En.widgets_go_back())
							.aria_label(En.widgets_go_back_to(&version.title, &display_date(day)))
							.on_press(move || screen.restore(revision)),
					)
			})),
	};
	Some(sheet(
		En.widgets_history(),
		"widget-history",
		Form::Fit,
		Parts::new(pane(body)).header(header),
		close,
	))
}
