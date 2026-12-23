//! Dashboards: pages of widgets the person described, or added from the
//! gallery, filled with this budget's own figures.

use std::sync::Arc;

use leptoskit::native::Reveal;
use leptoskit::native::Role;
use leptoskit::native::ScrollAlign;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::ListingKind;
use openbudget_widgets::OpenDashboards;
use openbudget_widgets::OpenWidget;
use openbudget_widgets::Placed;
use openbudget_widgets::SavedDashboard;
use openbudget_widgets::SavedWidget;
use openbudget_widgets::WidgetEntry;
use openbudget_widgets::Width;
use openbudget_widgets::capabilities;
use openbudget_widgets::limits;
use serde_json::Value;
use serde_json::json;

use super::gallery::Gallery;
use super::index::More;
use super::widget::Widget;
use crate::components::calm;
use crate::components::calm::Unavailable as _;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::Form;
use crate::components::ledger_layout::Parts;
use crate::components::ledger_layout::chip;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::pane;
use crate::components::ledger_layout::quiet_action;
use crate::components::ledger_layout::quiet_danger;
use crate::components::ledger_layout::sheet;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::components::widgets::Desk;
use crate::components::widgets::Refusal;
use crate::components::widgets::Subject;
use crate::components::widgets::call;
use crate::components::widgets::Choose;
use crate::components::widgets::canvas;
use crate::components::widgets::leave_placed;
use crate::components::widgets::settings;
use crate::components::widgets::settings::Answers;
use crate::components::widgets::share::Shared;
use crate::components::widgets::share::share_sheet;
use crate::components::widgets::take_placed;
use crate::components::widgets::take_word;
use crate::components::widgets::words;
use crate::navigation;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::live;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

/// The section's colour.
pub(crate) const HUE: Hue = MAGENTA;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Dashboards {
	pub entity_id: String,
	/// The dashboard that is open; the first when absent.
	pub open: Option<String>,
}

impl Dashboards {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			open: None,
		}
	}

	pub fn at(entity_id: impl Into<String>, dashboard: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			open: Some(dashboard.into()),
		}
	}
}

#[derive(Clone, Debug, PartialEq)]
enum Over {
	/// What can be done with a widget.
	Menu(String),
	/// Its settings.
	Settings(String),
	/// A newer version its author shared.
	Update(String),
	/// Whether to delete it for good.
	Delete(String),
	Share(Shared),
	/// A name for a dashboard: a new one, or the open one.
	Name {
		new: bool,
	},
	/// Whether to delete the open dashboard.
	DeleteDashboard,
	/// Widgets the person keeps that are not on this dashboard.
	Library,
}

#[derive(Clone, Default)]
struct State {
	page: Option<Arc<OpenDashboards>>,
	loading: bool,
	failed: Option<Refusal>,
	over: Option<Over>,
	busy: bool,
	/// Why the last change here was not made.
	problem: Option<String>,
	/// The name being typed.
	name: String,
	/// OpenBudget's own widgets with their pictures, offered on a wide
	/// screen while there is no dashboard yet.
	starters: Option<Arc<openbudget_widgets::GalleryPage>>,
	/// The widget that was just put here, which the page goes to.
	placed: Option<String>,
}

#[cfg(test)]
thread_local! {
	/// Tests that read the starters opt in, so others keep their requests.
	pub(crate) static READS_STARTERS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn reads_starters() -> bool {
	#[cfg(test)]
	{
		READS_STARTERS.with(std::cell::Cell::get)
	}
	#[cfg(not(test))]
	{
		true
	}
}

#[derive(Clone)]
struct Screen {
	route: Dashboards,
	navigation: Navigation,
	desk: Desk,
	generation: u64,
	state: RwSignal<State>,
	answers: RwSignal<Answers>,
	/// Goes to the widget that was just put here.
	arrival: Reveal,
}

impl Screen {
	fn active(&self) -> bool {
		self.desk.session.generation() == self.generation
			&& matches!(
				self.navigation.current(),
				AppRoute::Dashboards(route) if route.entity_id == self.route.entity_id
			) && self.state.try_with_untracked(|_| ()).is_some()
	}

	/// The dashboard to ask for: the one on screen, so reading again never
	/// moves the person, or the one the address names.
	fn wanted(&self) -> Option<String> {
		self.route.open.clone().or_else(|| {
			self.state
				.with_untracked(|state| state.page.as_ref().and_then(|page| page.open.clone()))
		})
	}

	fn load(&self) {
		if !self.active() {
			return;
		}
		self.state.update(|state| {
			state.loading = true;
			state.failed = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let mut args = json!({
				"entityId": screen.route.entity_id,
				"capabilities": capabilities(),
			});
			if let Some(open) = screen.wanted() {
				args["dashboardId"] = json!(open);
			}
			let answer =
				call::<OpenDashboards>(&screen.desk.session, "dashboard", "get", args).await;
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
					Ok(page) => state.page = Some(Arc::new(page)),
					Err(Refusal::Gone) => {}
					Err(refusal) => state.failed = Some(refusal),
				}
			});
			screen.arrive();
		});
	}

	/// Goes to a widget that was just put on the open dashboard, which is at
	/// its end and often out of sight, and says so.
	fn arrive(&self) {
		if self.state.with_untracked(|state| state.page.is_none()) {
			return;
		}
		let word = take_word(&self.route.entity_id);
		let Some(id) = take_placed(&self.route.entity_id) else {
			if let Some(word) = word {
				self.desk.mention(word);
			}
			return;
		};
		let Some(open) = self.open_widget(&id) else {
			return;
		};
		self.state.update(|state| state.placed = Some(id));
		self.arrival.request();
		self.desk
			.mention(word.unwrap_or_else(|| En.dashboards_placed(&open.widget.spec.title)));
	}

	/// Makes one change, then reads the page again. `then` runs once it is
	/// made, before the page is read.
	fn change(
		&self,
		endpoint: &'static str,
		method: &'static str,
		args: Value,
		then: impl FnOnce(&Self, Value) + 'static,
	) {
		if self.state.with_untracked(|state| state.busy) {
			return;
		}
		self.state.update(|state| {
			state.busy = true;
			state.problem = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let answer = call::<Value>(&screen.desk.session, endpoint, method, args).await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				state.busy = false;
				match &answer {
					Ok(_) => state.over = None,
					Err(Refusal::Gone) => {}
					Err(refusal) => state.problem = Some(refusal.words()),
				}
			});
			if let Ok(answer) = answer {
				then(&screen, answer);
				screen.load();
			}
		});
	}

	fn over(&self, over: Over) {
		let name = match &over {
			Over::Name { new: false } => self.dashboard().map(|open| open.title),
			_ => None,
		};
		if let Over::Settings(id) = &over
			&& let Some(open) = self.open_widget(id)
		{
			let chosen = open
				.figures
				.as_ref()
				.map_or(&open.widget.settings, |figures| &figures.settings);
			self.answers.set(Answers::of(&open.widget.spec, chosen));
		}
		self.state.update(|state| {
			state.over = Some(over);
			state.problem = None;
			state.name = name.unwrap_or_default();
		});
	}

	fn close(&self) {
		self.state.update(|state| {
			if !state.busy {
				state.over = None;
				state.problem = None;
			}
		});
	}

	fn dashboard(&self) -> Option<SavedDashboard> {
		self.state.with_untracked(|state| {
			let page = state.page.as_ref()?;
			page.dashboards
				.iter()
				.find(|dashboard| Some(&dashboard.id) == page.open.as_ref())
				.cloned()
		})
	}

	fn open_widget(&self, id: &str) -> Option<OpenWidget> {
		self.state.with_untracked(|state| {
			state
				.page
				.as_ref()?
				.widgets
				.iter()
				.find(|open| open.widget.id == id)
				.cloned()
		})
	}

	/// Saves the open dashboard with its widgets arranged by `arrange`.
	fn arrange(&self, arrange: impl FnOnce(&mut Vec<Placed>)) {
		let Some(mut dashboard) = self.dashboard() else {
			return;
		};
		arrange(&mut dashboard.items);
		self.change(
			"dashboard",
			"save",
			json!({
				"entityId": self.route.entity_id,
				"dashboardId": dashboard.id,
				"title": dashboard.title,
				"items": dashboard.items,
			}),
			|_, _| {},
		);
	}

	fn move_widget(&self, id: &str, by: isize) {
		self.arrange(|items| {
			let Some(from) = items.iter().position(|item| item.widget_id == id) else {
				return;
			};
			let to = from
				.saturating_add_signed(by)
				.min(items.len().saturating_sub(1));
			items.swap(from, to);
		});
	}

	fn go(&self, dashboard: &str) {
		self.navigation
			.replace(Dashboards::at(&self.route.entity_id, dashboard));
	}

	fn save_name(&self, new: bool) {
		let name = self
			.state
			.with_untracked(|state| state.name.trim().to_owned());
		if name.is_empty() {
			self.state.update(|state| {
				state.problem = Some(En.dashboards_name_missing().to_owned());
			});
			return;
		}
		let open = self.dashboard().filter(|_| !new);
		let mut args = json!({
			"entityId": self.route.entity_id,
			"title": name,
			"items": open.as_ref().map(|open| open.items.clone()).unwrap_or_default(),
		});
		if let Some(open) = open {
			args["dashboardId"] = json!(open.id);
		}
		self.change("dashboard", "save", args, move |screen, made| {
			if new && let Some(id) = made["id"].as_str() {
				screen.go(id);
			}
		});
	}

	fn save_settings(&self, open: &OpenWidget) {
		let currency = open
			.figures
			.as_ref()
			.map_or("", |figures| figures.currency_code.as_str());
		match self
			.answers
			.with_untracked(|answers| answers.read(&open.widget.spec, currency))
		{
			Ok(choices) => self.change(
				"widget",
				"choose",
				json!({"widgetId": open.widget.id, "settings": choices}),
				|_, _| {},
			),
			Err(problem) => self.state.update(|state| state.problem = Some(problem)),
		}
	}
}

#[component]
pub fn Page(route: &Dashboards, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (&route.entity_id, generation);
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		desk: Desk::remember(&session, navigation, &route.entity_id),
		generation,
		state: remember_keyed(&key, State::default),
		answers: remember_keyed(&(key, "answers"), Answers::default),
		arrival: Reveal::new(),
	};
	// The figures are read when the screen opens, when another dashboard is
	// chosen, when a button here changed something, and when anything else
	// changed the budget.
	{
		let made = screen.desk.made().1;
		let opening = screen.clone();
		remember_keyed(&(key, &route.open, made), move || opening.load());
	}
	if live::observe(&route.entity_id, &key, live::Area::Reports, false) == live::Update::Refresh {
		screen.load();
	}
	let state = screen.state.get();

	let back = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		calm::back_action("More").on_press(move || {
			navigation::return_to(
				&navigation,
				More {
					entity_id: entity_id.clone(),
				},
			)
		})
	};
	let header = View()
		.class(
			"w-full items-start gap-x-6 gap-y-2 min-[600px]:flex-row min-[600px]:justify-between",
		)
		.child(
			View()
				.class("w-full min-w-0 gap-1 min-[600px]:flex-1")
				.child(calm::title_in(En.dashboards_title(), HUE))
				.child(
					Text(En.dashboards_intro())
						.class("max-w-2xl text-sm min-[900px]:text-base")
						.class(LARGE_LEADING)
						.class(TEXT_INK_2),
				),
		)
		.child(
			View()
				.class("flex-row flex-wrap items-center gap-2")
				.children(
					state
						.page
						.as_ref()
						.is_some_and(|page| !page.dashboards.is_empty())
						.then(|| describe(&screen)),
				)
				.child({
					let screen = screen.clone();
					let go = move || {
						screen
							.navigation
							.navigate(Gallery::new(&screen.route.entity_id));
					};
					// A phone has no room beside the title, and a button alone
					// on its own row reads as the page's main action: a link.
					if navigation::phone_width() {
						calm::action(En.gallery_title())
							.test_id("open-gallery")
							.on_press(go)
					} else {
						SketchButton(En.gallery_title())
							.test_id("open-gallery")
							.class("w-auto! shrink-0 px-4")
							.on_press(go)
					}
				}),
		);

	let body = match (&state.page, &state.failed) {
		(None, Some(refusal)) => {
			let screen = screen.clone();
			calm::error_retry(refusal.words(), move || screen.load())
		}
		(None, None) => calm::status(En.dashboards_loading()),
		(Some(page), _) if page.dashboards.is_empty() => empty(&screen, page),
		(Some(page), _) => open(&screen, page, &state),
	};
	let stale = state
		.page
		.as_ref()
		.and(state.failed.as_ref())
		.map(|refusal| {
			let screen = screen.clone();
			calm::error_retry(refusal.words(), move || screen.load())
		});

	let page = ScrollView().class("h-full w-full shrink-0").child(
		calm::column("max-w-[76rem]")
			.class("gap-5 pb-24")
			.child(calm::page_head(Some(back.class("self-start")), header))
			.children(stale)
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
		.children(over(&screen, &state))
		.children(screen.desk.sheet())
}

/// The way to a new widget.
fn describe(screen: &Screen) -> Element {
	let screen = screen.clone();
	SketchPrimary(En.widgets_describe())
		.test_id("describe-widget")
		.class("w-auto! shrink-0 px-4")
		.on_press(move || {
			let onto = screen.dashboard().map(|open| open.id);
			screen
				.navigation
				.navigate(Widget::describe(&screen.route.entity_id, onto));
		})
}

impl Screen {
	/// Reads the gallery's first page once, for OpenBudget's own entries.
	fn read_starters(&self) {
		let screen = self.clone();
		tasks::spawn(async move {
			let answer = call::<openbudget_widgets::GalleryPage>(
				&screen.desk.session,
				"gallery",
				"list",
				json!({"search": "", "page": 0}),
			)
			.await;
			if !screen.active() {
				return;
			}
			if let Ok(found) = answer {
				screen.state.update(|state| state.starters = Some(Arc::new(found)));
			}
		});
	}
}

/// Up to three of OpenBudget's own widgets, each drawn with made-up figures.
/// A card opens the entry in the gallery, which lists what it can do before
/// anything is added.
fn starters(screen: &Screen, page: &openbudget_widgets::GalleryPage) -> Option<Element> {
	let ours: Vec<_> = page
		.entries
		.iter()
		.filter(|entry| entry.publisher.is_none() && entry.kind == ListingKind::Widget)
		.filter_map(|entry| page.previews.get(&entry.id).map(|preview| (entry, preview)))
		.take(3)
		.collect();
	if ours.is_empty() {
		return None;
	}
	// A phone lists them one under another, each with its picture, so the
	// page shows what a widget looks like before anything is described.
	let wide = navigation::full_sidebar_width();
	let cards = ours.into_iter().enumerate().map(|(index, (entry, preview))| {
		let (navigation, entity_id, id) =
			(screen.navigation.clone(), screen.route.entity_id.clone(), entry.id.clone());
		// The picture holds the widget's own (switched-off) buttons, so it
		// sits beside the card's tap target rather than inside it.
		View()
			.role(Role::ListItem)
			.class(if wide { "min-w-0 flex-1 basis-0" } else { "w-full" })
			.class("overflow-hidden rounded-2xl border-2")
			.class(tone_class("border", GRAPE.pen))
			.class(BG_PAPER)
			.child({
				View().class("w-full px-3 pt-3").child(super::gallery::look_at(
					&screen.desk,
					&screen.route.entity_id,
					&entry.id,
					preview,
					super::gallery::look_hue(index),
				))
			})
			.child(
				Pressable(entry.title.clone())
					.test_id("dashboard-starter")
					.class(if wide { "w-full flex-1" } else { "w-full" })
					.class("gap-2 px-3 pt-3 pb-3.5")
					.class(HOVER_BG_MIST)
					.on_press(move || {
						navigation.navigate(Gallery {
							entity_id: entity_id.clone(),
							item: Some(id.clone()),
						})
					})
					.child(Text(entry.title.clone()).class(DISPLAY).class("text-lg"))
					.child(
						Text(entry.summary.clone())
							.class("text-sm")
							.class(LARGE_LEADING)
							.class(TEXT_INK_2),
					)
					.child(
						Text(En.gallery_card_open())
							.class("mt-auto pt-1 text-sm font-semibold")
							.class(TEXT_BALLPOINT),
					),
			)
	});
	Some(
		View()
			.class("w-full gap-3")
			.child(calm::section_heading(En.dashboards_starters_title()))
			.child(
				Text(En.dashboards_starters_hint())
					.class("text-sm")
					.class(TEXT_INK_2),
			)
			.child(
				View()
					.role(Role::List)
					.aria_label(En.dashboards_starters_title())
					.class(if wide {
						"w-full flex-row items-stretch gap-4"
					} else {
						"w-full gap-3"
					})
					.children(cards),
			),
	)
}

fn empty(screen: &Screen, page: &OpenDashboards) -> Element {
	let library = (!page.library.is_empty()).then(|| library(screen, &page.library));
	// Starters show on every screen; a wide one also shows their pictures.
	let wide = reads_starters();
	if wide {
		let reading = screen.clone();
		remember_keyed(&(&screen.route.entity_id, screen.generation, "starters"), move || {
			reading.read_starters()
		});
	}
	let starters = wide
		.then(|| screen.state.with(|state| state.starters.clone()))
		.flatten()
		.and_then(|page| starters(screen, &page));
	// Beside starters on a wide screen the hero is a low strip across the
	// column, so both share one edge; a phone keeps the stacked hero.
	let hero = if starters.is_some() && navigation::full_sidebar_width() {
		calm::empty_hero_full(
			Icon::Reflect,
			HUE,
			En.dashboards_empty_title(),
			En.dashboards_empty(),
			Some(describe(screen)),
		)
	} else {
		calm::empty_hero(
			Icon::Reflect,
			HUE,
			En.dashboards_empty_title(),
			En.dashboards_empty(),
			Some(describe(screen)),
			&[],
		)
	};
	View()
		.class("w-full gap-5")
		.child(hero)
		.children(library)
		.children(starters)
}

fn open(screen: &Screen, page: &Arc<OpenDashboards>, state: &State) -> Element {
	let many = page.dashboards.len() > 1;
	let tabs = View()
		.role(Role::Group)
		.aria_label(En.dashboards_title())
		.class("w-full flex-row flex-wrap items-center gap-2")
		.children(page.dashboards.iter().filter(|_| many).map(|dashboard| {
			let selected = page.open.as_ref() == Some(&dashboard.id);
			let (screen, id) = (screen.clone(), dashboard.id.clone());
			chip(&dashboard.title, dashboard.title.clone(), selected, None)
				.on_press(move || screen.go(&id))
		}))
		.child({
			let screen = screen.clone();
			quiet_action(En.dashboards_new(), Icon::Add)
				.on_press(move || screen.over(Over::Name { new: true }))
		});
	let Some(dashboard) = page
		.dashboards
		.iter()
		.find(|dashboard| Some(&dashboard.id) == page.open.as_ref())
	else {
		return tabs;
	};
	let title = View()
		.class("w-full flex-row flex-wrap items-center justify-between gap-x-4 gap-y-1")
		.child(calm::section_heading(&dashboard.title).class("min-w-0"))
		.child(
			View()
				.class("flex-row flex-wrap items-center gap-x-6")
				.child({
					let screen = screen.clone();
					calm::action(En.dashboards_rename())
						.on_press(move || screen.over(Over::Name { new: false }))
				})
				.children((!dashboard.items.is_empty()).then(|| {
					let screen = screen.clone();
					let shared = Shared {
						kind: ListingKind::Dashboard,
						id: dashboard.id.clone(),
						title: dashboard.title.clone(),
						summary: String::new(),
					};
					calm::action(En.gallery_share_action())
						.on_press(move || screen.over(Over::Share(shared.clone())))
				}))
				.child({
					let screen = screen.clone();
					calm::danger_action(En.widgets_delete())
						.aria_label(En.dashboards_delete())
						.on_press(move || screen.over(Over::DeleteDashboard))
				}),
		);
	let wide = navigation::table_width();
	let unplaced = page.library.iter().any(|entry| {
		!dashboard
			.items
			.iter()
			.any(|item| item.widget_id == entry.id)
	});
	View()
		.class("w-full gap-5")
		.child(tabs)
		.child(title)
		.children(dashboard.items.is_empty().then(|| {
			calm::empty_card(
				Icon::Reflect,
				HUE,
				En.dashboards_nothing_on_it(),
				Some(describe(screen)),
			)
		}))
		.children(rows(dashboard, wide).into_iter().map(|row| {
			View()
				.class("w-full gap-4")
				// A short one beside a tall one keeps its own height.
				.class(if wide { "flex-row items-start" } else { "flex-col" })
				.children(row.into_iter().filter_map(|item| {
					let open = page
						.widgets
						.iter()
						.find(|open| open.widget.id == item.widget_id)?;
					// Side by side they share the width; stacked, each is as
					// tall as what it holds.
					let card = card(screen, open).class(if wide { "flex-1" } else { "w-full" });
					Some(if state.placed.as_ref() == Some(&open.widget.id) {
						card.reveal_on(screen.arrival, ScrollAlign::Start)
					} else {
						card
					})
				}))
		}))
		.child(
			View()
				.class("w-full flex-row flex-wrap items-center gap-x-4 gap-y-1")
				.children(
					state
						.loading
						.then(|| calm::status(En.dashboards_refreshing())),
				)
				.children(
					(unplaced && dashboard.items.len() < limits::ON_DASHBOARD).then(|| {
						let screen = screen.clone();
						quiet_action(En.dashboards_add_saved(), Icon::Add)
							.on_press(move || screen.over(Over::Library))
					}),
				),
		)
}

/// The widgets in rows: two halves share one on a wide screen, and each has
/// its own on a phone.
fn rows(dashboard: &SavedDashboard, wide: bool) -> Vec<Vec<&Placed>> {
	let mut rows: Vec<Vec<&Placed>> = Vec::new();
	for item in &dashboard.items {
		let joins = wide
			&& item.width == Width::Half
			&& rows
				.last()
				.is_some_and(|row| row.len() == 1 && row[0].width == Width::Half);
		match rows.last_mut() {
			Some(row) if joins => row.push(item),
			_ => rows.push(vec![item]),
		}
	}
	rows
}

/// One widget in its frame. The frame, its title and its menu are the app's.
fn card(screen: &Screen, open: &OpenWidget) -> Element {
	let widget = &open.widget;
	let menu = {
		let (screen, id) = (screen.clone(), widget.id.clone());
		icon_button(&En.widgets_menu(&widget.spec.title), Icon::More)
			.on_press(move || screen.over(Over::Menu(id.clone())))
	};
	let update = widget.update.as_ref().map(|_| {
		let (screen, id) = (screen.clone(), widget.id.clone());
		quiet_action(En.widgets_update_waiting(), Icon::Refresh)
			.on_press(move || screen.over(Over::Update(id.clone())))
	});
	let choose = {
		let (screen, id) = (screen.clone(), widget.id.clone());
		Arc::new(move || screen.over(Over::Settings(id.clone()))) as Choose
	};
	View()
		.test_id("widget-card")
		.role(Role::Region)
		.aria_label(widget.spec.title.clone())
		.class("min-w-0 gap-3 rounded-2xl border-2 px-4 pt-2 pb-4")
		.class(BORDER_RULE)
		.class(BG_PAPER)
		.child(
			View()
				.class("w-full flex-row items-center justify-between gap-2")
				.child(
					Heading(3, widget.spec.title.clone())
						.class(DISPLAY)
						.class("min-w-0 flex-1 text-xl"),
				)
				.child(menu),
		)
		.children(update)
		.child(canvas(
			&screen.desk,
			&widget.id,
			Subject::Kept(widget.id.clone()),
			&widget.spec,
			open.figures.as_ref(),
			Some(choose),
		))
}

/// Widgets the person keeps, to put on a dashboard.
fn library(screen: &Screen, entries: &[WidgetEntry]) -> Element {
	View()
		.class("w-full gap-1")
		.child(calm::section_heading(En.dashboards_saved_widgets()))
		.child(
			View()
				.role(Role::List)
				.aria_label(En.dashboards_saved_widgets())
				.class("w-full")
				.children(entries.iter().map(|entry| {
					let (screen, id) = (screen.clone(), entry.id.clone());
					View()
						.role(Role::ListItem)
						.class("relative w-full flex-row items-center justify-between gap-3 py-2")
						.child(calm::row_rule(calm::Rule::Light))
						.child(
							View()
								.class("min-w-0 flex-1 gap-0.5")
								.child(Text(entry.title.clone()).class("text-base font-semibold"))
								.children((!entry.summary.is_empty()).then(|| {
									Text(entry.summary.clone())
										.class("text-sm")
										.class(TEXT_INK_2)
								})),
						)
						.child(
							calm::action(En.dashboards_add_here())
								.aria_label(En.dashboards_add_named(&entry.title))
								.on_press(move || {
									let mut args = json!({"widgetId": &id});
									if let Some(open) = screen.dashboard() {
										args["dashboardId"] = json!(open.id);
									}
									let id = id.clone();
									screen.change("dashboard", "place", args, move |screen, _| {
										leave_placed(&screen.route.entity_id, id);
									});
								}),
						)
				})),
		)
}

/// A sheet's title row.
fn header(screen: &Screen, title: &str) -> Element {
	let screen = screen.clone();
	View()
		.class("w-full flex-row items-start justify-between gap-2 px-4 pt-3")
		.child(
			Heading(2, title.to_owned())
				.class(DISPLAY)
				.class("min-w-0 flex-1 text-2xl leading-tight"),
		)
		.child(icon_button(En.widgets_close(), Icon::Close).on_press(move || screen.close()))
}

fn over(screen: &Screen, state: &State) -> Option<Element> {
	let over = state.over.as_ref()?;
	let problem = state
		.problem
		.clone()
		.map(|problem| Alert(problem).class("text-base").class(TEXT_OVERSPENT_PEN));
	let busy = state.busy.then_some(En.widgets_saving());
	let close = {
		let screen = screen.clone();
		move || screen.close()
	};
	Some(match over {
		Over::Menu(id) => {
			let open = screen.open_widget(id)?;
			let title = open.widget.spec.title.clone();
			sheet(
				&title,
				"widget-menu",
				Form::Dialog,
				Parts::new(pane(menu(screen, &open).children(problem)))
					.header(header(screen, &title)),
				close,
			)
		}
		Over::Settings(id) => {
			let open = screen.open_widget(id)?;
			let figures = open.figures.as_ref()?;
			let form = settings::form(&open.widget.spec, figures, screen.answers);
			let save = {
				let screen = screen.clone();
				let open = open.clone();
				SketchPrimary(En.widgets_save())
					.test_id("widget-settings-save")
					.class("w-full")
					.unavailable(busy.or_else(|| settings::still_asks(figures, screen.answers)))
					.on_press(move || screen.save_settings(&open))
			};
			sheet(
				En.widgets_settings(),
				"widget-settings-sheet",
				Form::Full,
				Parts::new(pane(form.children(problem)))
					.header(header(screen, En.widgets_settings()))
					.footer(View().class("w-full px-4 pt-2 pb-4").child(save)),
				close,
			)
		}
		Over::Update(id) => update(screen, &screen.open_widget(id)?.widget, busy, problem)?,
		Over::Delete(id) => {
			let widget = screen.open_widget(id)?.widget;
			let (go, id) = (screen.clone(), widget.id.clone());
			sure(
				screen,
				&En.widgets_delete_question(&widget.spec.title),
				En.widgets_delete_about(),
				En.widgets_delete(),
				busy,
				problem,
				move || go.change("widget", "delete", json!({"widgetId": id}), |_, _| {}),
			)
		}
		Over::DeleteDashboard => {
			let open = screen.dashboard()?;
			let (go, id) = (screen.clone(), open.id.clone());
			sure(
				screen,
				&En.dashboards_delete_question(&open.title),
				En.dashboards_delete_about(),
				En.dashboards_delete(),
				busy,
				problem,
				move || {
					go.change(
						"dashboard",
						"delete",
						json!({"dashboardId": id}),
						|screen, _| {
							// The page read next opens the first that is left.
							screen.state.update(|state| state.page = None);
							screen
								.navigation
								.replace(Dashboards::new(&screen.route.entity_id));
						},
					);
				},
			)
		}
		Over::Share(shared) => {
			let screen = screen.clone();
			share_sheet(&screen.desk.clone(), shared, move |_| screen.close())
		}
		Over::Name { new } => name(screen, *new, state, busy, problem),
		Over::Library => {
			let page = state.page.as_ref()?;
			let open = screen.dashboard()?;
			let left: Vec<_> = page
				.library
				.iter()
				.filter(|entry| !open.items.iter().any(|item| item.widget_id == entry.id))
				.cloned()
				.collect();
			sheet(
				En.dashboards_add_saved(),
				"widget-library",
				Form::Full,
				Parts::new(pane(library(screen, &left).children(problem)))
					.header(header(screen, En.dashboards_add_saved())),
				close,
			)
		}
	})
}

/// Everything that can be done with one widget.
fn menu(screen: &Screen, open: &OpenWidget) -> Element {
	let widget = &open.widget;
	let id = widget.id.clone();
	let place = screen.dashboard().and_then(|dashboard| {
		let index = dashboard
			.items
			.iter()
			.position(|item| item.widget_id == id)?;
		Some((index, dashboard.items.len(), dashboard.items[index].width))
	});
	let wide = navigation::table_width();
	let act = |label: &str, icon: Icon, run: Box<dyn Fn(&Screen, &str) + Send + Sync>| {
		let (screen, id) = (screen.clone(), id.clone());
		quiet_action(label, icon)
			.class("w-full")
			.on_press(move || run(&screen, &id))
	};
	let mut list = View().class("w-full gap-0.5");
	if !widget.spec.settings.is_empty() && open.figures.is_some() {
		list = list.child(act(
			En.widgets_settings(),
			Icon::Settings,
			Box::new(|screen, id| screen.over(Over::Settings(id.to_owned()))),
		));
	}
	list = list.child(act(
		En.widgets_change(),
		Icon::Pen,
		Box::new(|screen, id| {
			screen
				.navigation
				.navigate(Widget::change(&screen.route.entity_id, id));
		}),
	));
	if let Some((index, count, width)) = place {
		// A half that has its row to itself already fills it.
		let alone = screen.dashboard().is_some_and(|dashboard| {
			rows(&dashboard, wide)
				.iter()
				.any(|row| row.len() == 1 && row[0].widget_id == id)
		});
		if wide && !(alone && width == Width::Half) {
			let (label, icon, width) = match width {
				Width::Half => (En.widgets_wider(), Icon::Expand, Width::Full),
				Width::Full => (En.widgets_narrower(), Icon::Collapse, Width::Half),
			};
			list = list.child(act(
				label,
				icon,
				Box::new(move |screen, id| {
					screen.arrange(|items| {
						for item in items.iter_mut().filter(|item| item.widget_id == id) {
							item.width = width;
						}
					});
				}),
			));
		}
		if index > 0 {
			list = list.child(act(
				En.widgets_move_earlier(),
				Icon::Up,
				Box::new(|screen, id| screen.move_widget(id, -1)),
			));
		}
		if index + 1 < count {
			list = list.child(act(
				En.widgets_move_later(),
				Icon::DownArrow,
				Box::new(|screen, id| screen.move_widget(id, 1)),
			));
		}
	}
	// Somebody else's widget is not this person's to share.
	if !widget.from_gallery {
		let shared = Shared {
			kind: ListingKind::Widget,
			id: id.clone(),
			title: widget.spec.title.clone(),
			summary: widget.spec.summary.clone(),
		};
		list = list.child(act(
			En.gallery_share_widget(),
			Icon::Transfer,
			Box::new(move |screen, _| screen.over(Over::Share(shared.clone()))),
		));
	}
	if place.is_some() {
		list = list.child(act(
			En.widgets_take_off(),
			Icon::Close,
			Box::new(|screen, id| {
				screen.arrange(|items| items.retain(|item| item.widget_id != id));
			}),
		));
	}
	list = list.child({
		let (screen, id) = (screen.clone(), id.clone());
		quiet_danger(En.widgets_delete(), Icon::Alert)
			.class("w-full")
			.on_press(move || screen.over(Over::Delete(id.clone())))
	});
	View()
		.class("w-full gap-3")
		.child(list)
		.child(words::list(En.widgets_what_it_does(), &widget.permissions))
		.children(widget.from_gallery.then(|| {
			Text(En.widgets_from_gallery())
				.class("text-sm")
				.class(TEXT_INK_2)
		}))
}

/// A newer version from the gallery, taken only on the person's yes, with
/// anything new it could do said first.
fn update(
	screen: &Screen,
	widget: &SavedWidget,
	busy: Option<&'static str>,
	problem: Option<Element>,
) -> Option<Element> {
	let update = widget.update.as_ref()?;
	let news = if update.adds.is_empty() {
		Text(En.widgets_update_same())
			.class("text-base")
			.class(LARGE_LEADING)
	} else {
		words::list(En.widgets_update_adds(), &update.adds)
	};
	let go = screen.clone();
	let args = json!({"widgetId": widget.id, "hash": update.hash});
	let yes = SketchPrimary(En.widgets_update_take())
		.class("w-full")
		.unavailable(busy)
		.on_press(move || go.change("gallery", "update", args.clone(), |_, _| {}));
	let title = En.widgets_update_title(&widget.spec.title);
	let close = {
		let screen = screen.clone();
		move || screen.close()
	};
	Some(sheet(
		&title,
		"widget-update",
		Form::Dialog,
		Parts::new(pane(
			View().class("w-full gap-3").child(news).children(problem),
		))
		.header(header(screen, &title))
		.footer(View().class("w-full px-4 pt-2 pb-4").child(yes)),
		close,
	))
}

/// Asks before something is gone for good.
fn sure(
	screen: &Screen,
	title: &str,
	about: &str,
	yes: &str,
	busy: Option<&'static str>,
	problem: Option<Element>,
	go: impl Fn() + Send + Sync + 'static,
) -> Element {
	let close = {
		let screen = screen.clone();
		move || screen.close()
	};
	let body = View()
		.class("w-full gap-3")
		.child(
			Text(about.to_owned())
				.class("text-base")
				.class(LARGE_LEADING),
		)
		.children(problem);
	sheet(
		title,
		"widget-sure",
		Form::Dialog,
		Parts::new(pane(body)).header(header(screen, title)).footer(
			View()
				.class("w-full gap-1 px-4 pt-2 pb-4")
				.child(
					SketchPrimary(yes)
						.test_id("widget-sure-yes")
						.class("w-full")
						.unavailable(busy)
						.on_press(go),
				)
				.child(
					calm::action(En.widgets_keep())
						.class("self-center")
						.unavailable(busy)
						.on_press(close.clone()),
				),
		),
		close,
	)
}

fn name(
	screen: &Screen,
	new: bool,
	state: &State,
	busy: Option<&'static str>,
	problem: Option<Element>,
) -> Element {
	let title = if new {
		En.dashboards_new()
	} else {
		En.dashboards_rename()
	};
	let signal = screen.state;
	let submit = screen.clone();
	let field = labeled_editor(
		En.dashboards_name(),
		crate::components::calm_forms::submits(
			TextInput()
				.value(state.name.clone())
				.placeholder(En.dashboards_name_hint())
				.on_change(move |text| {
					let text: String = text.chars().take(limits::TITLE).collect();
					signal.update(|state| state.name = text);
				}),
			move || submit.save_name(new),
		),
		821,
	);
	let save = {
		let screen = screen.clone();
		SketchPrimary(En.widgets_save())
			.test_id("dashboard-name-save")
			.class("w-full")
			.unavailable(busy)
			.on_press(move || screen.save_name(new))
	};
	let close = {
		let screen = screen.clone();
		move || screen.close()
	};
	sheet(
		title,
		"dashboard-name",
		Form::Full,
		Parts::new(pane(
			View().class("w-full gap-3").child(field).children(problem),
		))
		.header(header(screen, title))
		.footer(View().class("w-full px-4 pt-2 pb-4").child(save)),
		close,
	)
}

/// The frame a widget is drawn in outside a dashboard, such as while it is
/// being written or looked at in the gallery.
pub(crate) fn frame(title: &str, inside: Element) -> Element {
	View()
		.role(Role::Region)
		.aria_label(title.to_owned())
		.class("w-full min-w-0 gap-3 rounded-2xl border-2 px-4 pt-3 pb-4")
		.class(tone_class("border", HUE.pen))
		.class(BG_PAPER)
		.child(
			Heading(3, title.to_owned())
				.class(DISPLAY)
				.class("min-w-0 text-xl"),
		)
		.child(inside)
}
