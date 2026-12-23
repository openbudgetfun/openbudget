//! The gallery: widgets and dashboards other people shared, and the ones
//! that come with OpenBudget.
//!
//! Everything in it was written by somebody else, so each entry says who
//! shared it and, in the app's words, what it can see and do. Looking at
//! one fills it with this budget's figures on this device's behalf only:
//! its author learns nothing, and its buttons do nothing until it is added.

use std::sync::Arc;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::Added;
use openbudget_widgets::Blocked;
use openbudget_widgets::Figures;
use openbudget_widgets::GalleryPage;
use openbudget_widgets::Listing;
use openbudget_widgets::ListingEntry;
use openbudget_widgets::ListingKind;
use openbudget_widgets::ListingStatus;
use serde_json::Value;
use serde_json::json;

use super::dashboards::Dashboards;
use super::dashboards::HUE;
use super::dashboards::frame;
use crate::components::calm;
use crate::components::calm::Unavailable as _;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::Form;
use crate::components::ledger_layout::Parts;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::pane;
use crate::components::ledger_layout::sheet;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::sketch_input;
use crate::components::widgets::Desk;
use crate::components::widgets::Refusal;
use crate::components::widgets::Subject;
use crate::components::widgets::call;
use crate::components::widgets::canvas;
use crate::components::widgets::leave_placed;
use crate::components::widgets::words;
use crate::navigation;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Gallery {
	pub entity_id: String,
	/// The entry that is open.
	pub item: Option<String>,
}

impl Gallery {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			item: None,
		}
	}
}

/// Which list is on screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
	#[default]
	Browse,
	/// What the person shared.
	Yours,
	/// People whose widgets they do not see.
	Hidden,
}

/// What the person is saying is wrong with an entry.
#[derive(Clone, Debug, Default, PartialEq)]
struct Report {
	reason: Option<&'static str>,
	note: String,
}

#[derive(Clone, Default)]
struct State {
	tab: Tab,
	search: String,
	/// The words the list on screen answers.
	searched: String,
	page: Option<GalleryPage>,
	yours: Option<Vec<ListingEntry>>,
	hidden: Option<Vec<Blocked>>,
	failed: Option<String>,
	/// The open entry, and each of its widgets with this budget's figures.
	open: Option<Arc<Listing>>,
	figures: Vec<Option<Arc<Figures>>>,
	open_failed: Option<String>,
	report: Option<Report>,
	/// The entry the person is taking back.
	withdraw: Option<ListingEntry>,
	busy: bool,
	problem: Option<String>,
	/// Counts reads of the list, so a slow answer to an old search is
	/// dropped.
	turn: u64,
}

#[derive(Clone)]
struct Screen {
	route: Gallery,
	navigation: Navigation,
	desk: Desk,
	generation: u64,
	state: RwSignal<State>,
}

impl Screen {
	fn active(&self) -> bool {
		self.desk.session.generation() == self.generation
			&& matches!(
				self.navigation.current(),
				AppRoute::Gallery(route) if route.entity_id == self.route.entity_id
			) && self.state.try_with_untracked(|_| ()).is_some()
	}

	/// Asks something for this screen, and hands the answer to `then` while
	/// the screen is still there.
	fn ask<T: openbudget_api::DeserializeOwned + 'static>(
		&self,
		endpoint: &'static str,
		method: &'static str,
		args: Value,
		then: impl FnOnce(&Self, Result<T, Refusal>) + 'static,
	) {
		let screen = self.clone();
		tasks::spawn(async move {
			let answer = call::<T>(&screen.desk.session, endpoint, method, args).await;
			if !screen.active() {
				return;
			}
			if !screen.desk.session.is_signed_in() {
				navigation::session_ended(&screen.navigation, &screen.desk.session, Login);
				return;
			}
			then(&screen, answer);
		});
	}

	fn load(&self, tab: Tab) {
		self.state.update(|state| {
			state.tab = tab;
			state.failed = None;
		});
		match tab {
			Tab::Browse => self.browse(0),
			Tab::Yours => {
				self.ask::<Vec<ListingEntry>>("gallery", "listMine", json!({}), |screen, answer| {
					screen.state.update(|state| match answer {
						Ok(yours) => state.yours = Some(yours),
						Err(refusal) => state.failed = Some(refusal.words()),
					});
				})
			}
			Tab::Hidden => {
				self.ask::<Vec<Blocked>>("gallery", "listBlocked", json!({}), |screen, answer| {
					screen.state.update(|state| match answer {
						Ok(hidden) => state.hidden = Some(hidden),
						Err(refusal) => state.failed = Some(refusal.words()),
					});
				})
			}
		}
	}

	/// Reads a page of what the search box asks for; the first replaces the
	/// list, and later ones go under it.
	fn browse(&self, page: u32) {
		let (search, turn) = self
			.state
			.try_update(|state| {
				state.turn += 1;
				state.failed = None;
				(state.search.trim().to_owned(), state.turn)
			})
			.unwrap_or_default();
		self.ask::<GalleryPage>(
			"gallery",
			"list",
			json!({"search": search, "page": page}),
			move |screen, answer| {
				screen.state.update(|state| {
					if state.turn != turn {
						return;
					}
					match answer {
						Ok(mut found) => {
							if page > 0
								&& let Some(before) = state.page.take()
							{
								let mut entries = before.entries;
								entries.append(&mut found.entries);
								found.entries = entries;
								let mut previews = before.previews;
								previews.append(&mut found.previews);
								found.previews = previews;
							}
							state.page = Some(found);
							state.searched = search;
						}
						Err(refusal) => state.failed = Some(refusal.words()),
					}
				});
			},
		);
	}

	/// Reads the entry the address names, then fills each of its widgets.
	fn open(&self, id: String) {
		self.state.update(|state| {
			state.open = None;
			state.figures.clear();
			state.open_failed = None;
			state.report = None;
			state.problem = None;
		});
		self.ask::<Listing>(
			"gallery",
			"get",
			json!({"listingId": id}),
			|screen, answer| {
				let listing = match answer {
					Ok(listing) => Arc::new(listing),
					Err(refusal) => {
						screen
							.state
							.update(|state| state.open_failed = Some(refusal.words()));
						return;
					}
				};
				screen.state.update(|state| {
					state.figures = vec![None; listing.widgets.len()];
					state.open = Some(listing.clone());
				});
				for (index, widget) in listing.widgets.iter().enumerate() {
					let id = listing.entry.id.clone();
					screen.ask::<Figures>(
						"widget",
						"getFigures",
						json!({"entityId": screen.route.entity_id, "spec": widget.spec}),
						move |screen, answer| {
							screen.state.update(|state| {
								if state.open.as_ref().is_none_or(|open| open.entry.id != id) {
									return;
								}
								match answer {
									Ok(figures) => {
										if let Some(place) = state.figures.get_mut(index) {
											*place = Some(Arc::new(figures));
										}
									}
									Err(refusal) => state.problem = Some(refusal.words()),
								}
							});
						},
					);
				}
			},
		);
	}

	fn go(&self, item: Option<String>) {
		let there = Gallery {
			entity_id: self.route.entity_id.clone(),
			item,
		};
		if there.item.is_some() {
			self.navigation.navigate(there);
		} else {
			navigation::return_to(&self.navigation, there);
		}
	}

	/// Makes one change. `done` runs once it is made.
	fn change<T: openbudget_api::DeserializeOwned + 'static>(
		&self,
		method: &'static str,
		args: Value,
		done: impl FnOnce(&Self, T) + 'static,
	) {
		if self.state.with_untracked(|state| state.busy) {
			return;
		}
		self.state.update(|state| {
			state.busy = true;
			state.problem = None;
		});
		self.ask::<T>("gallery", method, args, |screen, answer| {
			screen.state.update(|state| state.busy = false);
			match answer {
				Ok(answer) => done(screen, answer),
				Err(refusal) => screen
					.state
					.update(|state| state.problem = Some(refusal.words())),
			}
		});
	}

	fn add(&self, listing: &Listing) {
		// The hash is of what is on screen, so what is added is what the
		// person looked at, even if its author changed it a moment ago.
		self.change::<Added>(
			"add",
			json!({
				"listingId": listing.entry.id,
				"hash": listing.hash,
				"entityId": self.route.entity_id,
			}),
			|screen, added| {
				if let Some(widget) = added.widget_ids.first() {
					leave_placed(&screen.route.entity_id, widget);
				}
				screen
					.navigation
					.navigate(Dashboards::at(&screen.route.entity_id, added.dashboard_id));
			},
		);
	}

	fn send_report(&self, id: &str) {
		let Some(report) = self.state.with_untracked(|state| state.report.clone()) else {
			return;
		};
		let Some(reason) = report.reason else {
			self.state.update(|state| {
				state.problem = Some(En.gallery_report_pick().to_owned());
			});
			return;
		};
		self.change::<Value>(
			"report",
			json!({"listingId": id, "reason": reason, "note": report.note.trim()}),
			|screen, _| {
				screen.state.update(|state| state.report = None);
				screen.desk.say(En.gallery_reported());
			},
		);
	}

	fn block(&self, id: &str) {
		self.change::<Value>("block", json!({"listingId": id}), |screen, _| {
			screen.state.update(|state| state.hidden = None);
			screen.desk.say(En.gallery_hidden_done());
			screen.go(None);
			screen.browse(0);
		});
	}
}

#[component]
pub fn Page(route: &Gallery, navigation: &Navigation) -> Element {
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
	};
	{
		let list = screen.clone();
		remember_keyed(&(key, "list"), move || list.load(Tab::Browse));
		let item = screen.clone();
		remember_keyed(&(key, &route.item), move || {
			if let Some(id) = item.route.item.clone() {
				item.open(id);
			}
		});
	}
	let state = screen.state.get();
	let back = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		calm::back_action(En.dashboards_title()).on_press(move || {
			let dashboards = navigation::dashboards_left(&navigation, &entity_id);
			navigation::return_to(&navigation, dashboards);
		})
	};
	let header = View()
		.class("w-full min-w-0 gap-1")
		.child(calm::title_in(En.gallery_title(), HUE))
		.child(
			Text(En.gallery_intro())
				.class("max-w-2xl text-sm min-[900px]:text-base")
				.class(LARGE_LEADING)
				.class(TEXT_INK_2),
		);
	// One segmented control: the page's three parts side by side in one
	// frame, the open one filled.
	let tabs = View()
		.role(Role::Group)
		.aria_label(En.gallery_title())
		.test_id("gallery-tabs")
		.class("w-full flex-row gap-1 rounded-lg border-2 p-1 min-[600px]:w-auto min-[600px]:self-start")
		.class(tone_class("border", crate::theme::CONTROL))
		.class(tone_class("bg", crate::theme::PAPER))
		.children(
			[
				(Tab::Browse, En.gallery_browse()),
				(Tab::Yours, En.gallery_yours()),
				(Tab::Hidden, En.gallery_hidden()),
			]
			.into_iter()
			.map(|(tab, label)| {
				let screen = screen.clone();
				let open = state.tab == tab;
				Pressable(label.to_owned())
					.aria_pressed(open)
					.class("min-h-10 min-w-0 flex-auto items-center justify-center rounded-md px-2 min-[600px]:flex-none min-[600px]:px-5")
					.class(tone_class("bg", if open { crate::theme::SELECT } else { crate::theme::PAPER }))
					.class(tone_class("hover:bg", if open { crate::theme::SELECT } else { crate::theme::MIST }))
					.child(
						Text(label.to_owned())
							.aria_hidden(true)
							.class("min-w-0 text-center text-sm")
							.class(if open { "font-bold" } else { "font-semibold" })
							.class(tone_class("text", if open { crate::theme::INK } else { crate::theme::INK_2 })),
					)
					.on_press(move || screen.load(tab))
			}),
		);
	let failed = state.failed.clone().map(|problem| {
		let screen = screen.clone();
		let tab = state.tab;
		calm::error_retry(problem, move || screen.load(tab))
	});
	let body = match state.tab {
		Tab::Browse => browse(&screen, &state),
		Tab::Yours => yours(&screen, &state),
		Tab::Hidden => hidden(&screen, &state),
	};
	let page = ScrollView().class("h-full w-full shrink-0").child(
		calm::column("max-w-[76rem]")
			.class("gap-5 pb-24")
			.child(calm::page_head(Some(back.class("self-start")), header))
			.child(tabs)
			.children(failed)
			.child(body),
	);
	View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full")
		.class(BG_PAPER)
		.child(page)
		.children(route.item.as_ref().map(|_| detail(&screen, &state)))
		.children(
			state
				.withdraw
				.as_ref()
				.map(|entry| withdraw(&screen, entry, &state)),
		)
		.children(screen.desk.notice().map(|notice| {
			View()
				.class("absolute right-4 bottom-4 left-4 items-center")
				.child(notice.class("w-full max-w-[36rem]"))
		}))
}

fn browse(screen: &Screen, state: &State) -> Element {
	let signal = screen.state;
	let (submit, press) = (screen.clone(), screen.clone());
	let search = View()
		.class("w-full max-w-[32rem] flex-row items-center gap-2")
		.child(
			sketch_input(calm_forms::submits(
				TextInput()
					.aria_label(En.gallery_search())
					.placeholder(En.gallery_search_hint())
					.value(state.search.clone())
					.on_change(move |text| {
						let text: String = text.chars().take(60).collect();
						signal.update(|state| state.search = text);
					}),
				move || submit.browse(0),
			))
			.class("min-w-0 flex-1"),
		)
		.child(
			SketchButton(En.gallery_search_go())
				.class("w-auto! shrink-0 px-4")
				.on_press(move || press.browse(0)),
		);
	let list = match &state.page {
		None if state.failed.is_some() => View(),
		None => calm::status(En.gallery_loading()),
		Some(page) if page.entries.is_empty() => {
			calm::empty_card(Icon::Search, HUE, En.gallery_none(&state.searched), None)
		}
		Some(page) => cards(screen, &page.entries, &page.previews),
	};
	let more = state.page.as_ref().and_then(|page| page.next).map(|next| {
		let screen = screen.clone();
		SketchButton(En.gallery_more())
			.class("w-auto! self-center px-4")
			.on_press(move || screen.browse(next))
	});
	View()
		.class("w-full gap-5")
		.child(search)
		.child(list)
		.children(more)
}

fn cards(screen: &Screen, entries: &[ListingEntry], previews: &Previews) -> Element {
	View()
		.role(Role::List)
		.aria_label(En.gallery_title())
		.class("w-full gap-4 min-[700px]:grid min-[700px]:grid-cols-2 min-[1100px]:grid-cols-3")
		.children(
			entries
				.iter()
				.enumerate()
				.map(|(index, entry)| card(screen, entry, previews.get(&entry.id), look_hue(index))),
		)
}

type Previews = std::collections::BTreeMap<String, openbudget_widgets::ListingPreview>;

/// A card's picture: its first widget drawn with made-up figures in this
/// budget's currency. It only looks; its buttons do nothing.
fn look(
	screen: &Screen,
	entry: &ListingEntry,
	preview: &openbudget_widgets::ListingPreview,
	hue: Hue,
) -> Element {
	look_at(&screen.desk, &screen.route.entity_id, &entry.id, preview, hue)
}

/// The wash behind the `index`th picture, so a row of cards reads as
/// different widgets rather than one colour repeated.
pub(crate) fn look_hue(index: usize) -> Hue {
	const LOOKS: [Hue; 5] = [SUN, PINK, MINT, SKY, TEAL];
	LOOKS[index % LOOKS.len()]
}

/// An entry's picture anywhere it is shown: drawn with made-up figures in
/// the budget's currency, and only to look at.
pub(crate) fn look_at(
	desk: &Desk,
	entity_id: &str,
	id: &str,
	preview: &openbudget_widgets::ListingPreview,
	hue: Hue,
) -> Element {
	let currency = desk
		.session
		.budget_entity(entity_id)
		.map(|entity| entity.base_currency_code)
		.filter(|code| !code.is_empty())
		.unwrap_or_else(|| "GBP".to_owned());
	let figures = Figures {
		currency_code: currency,
		data: preview.data.clone(),
		..Figures::default()
	};
	View()
		.aria_hidden(true)
		.test_id("gallery-look")
		.class("relative h-52 w-full overflow-hidden rounded-xl px-3 pt-3 min-[600px]:h-64")
		.class(tone_class("bg", hue.wash))
		.child(
			// A browser fades this box with a mask, so the picture's foot
			// melts into the card while the card's colour stays whole.
			View().test_id("gallery-look-clip").class("h-full w-full overflow-hidden").child(
				crate::components::widgets::picture(
					desk,
					&format!("gallery-look-{id}"),
					&preview.spec,
					&figures,
				)
				// Only the open entry's widget answers to `widget-canvas`.
				.test_id("gallery-look-widget"),
			),
		)
		.child(fade(hue))
}

/// The foot of a cropped picture fades into its card, so a control cut in
/// half reads as more below rather than as a broken one.
fn fade(hue: Hue) -> Element {
	// Ten one-step bands read as a smooth fade over 40 points.
	let band = |opacity: &str| {
		View()
			.class("h-1 w-full")
			.class(opacity)
			.class(tone_class("bg", hue.wash))
	};
	// A browser fades the picture itself with a mask, and hides these.
	View()
		.test_id("gallery-fade")
		.class("absolute inset-x-0 bottom-0 w-full")
		.children(
			[
				"opacity-10",
				"opacity-20",
				"opacity-30",
				"opacity-40",
				"opacity-50",
				"opacity-60",
				"opacity-70",
				"opacity-80",
				"opacity-90",
				"opacity-100",
			]
			.into_iter()
			.map(band),
		)
}

/// Who shared it. A name is the author's own choice, so it is always
/// introduced as one, and only OpenBudget's own entries are unnamed.
fn by(entry: &ListingEntry) -> String {
	entry.publisher.as_ref().map_or_else(
		|| En.gallery_by_openbudget().to_owned(),
		|name| En.gallery_by(name),
	)
}

fn card(
	screen: &Screen,
	entry: &ListingEntry,
	preview: Option<&openbudget_widgets::ListingPreview>,
	wash: Hue,
) -> Element {
	let hue = if entry.publisher.is_none() {
		GRAPE
	} else {
		HUE
	};
	let mut notes = vec![by(entry)];
	if entry.kind == ListingKind::Dashboard {
		notes.push(En.gallery_is_dashboard().to_owned());
	}
	if entry.added > 0 {
		notes.push(En.gallery_added_by(i64::from(entry.added)));
	}
	let edits = if entry.permissions.edits.is_empty() {
		En.gallery_only_shows()
	} else {
		En.gallery_can_change()
	};
	let (go, id) = (screen.clone(), entry.id.clone());
	let look = preview.map(|preview| look(screen, entry, preview, wash));
	// The picture holds the widget's own (switched-off) buttons, so it sits
	// beside the card's tap target rather than inside it.
	View()
		.role(Role::ListItem)
		// Cards in a row are as tall as the tallest. In the single column of a
		// phone each is as tall as what it holds.
		.class("w-full min-w-0 overflow-hidden rounded-2xl border-2 min-[700px]:h-full")
		.class(tone_class("border", hue.pen))
		.class(BG_PAPER)
		.children(look.map(|look| View().class("w-full px-3 pt-3").child(look)))
		.child(
			Pressable(format!("{}, {}", entry.title, notes.join(", ")))
				.test_id("gallery-card")
				.class("w-full gap-2 px-3 pt-3 pb-3.5 min-[700px]:flex-1")
				.class(HOVER_BG_MIST)
				.on_press(move || go.go(Some(id.clone())))
				.child(
					Text(entry.title.clone())
						.class(DISPLAY)
						.class("text-xl")
						.class(LARGE_LEADING),
				)
				.child(
					Text(entry.summary.clone())
						.class("text-[0.9375rem]")
						.class(LARGE_LEADING),
				)
				.child(
					Text(notes.join(" · "))
						.class("text-sm font-semibold")
						.class(TEXT_INK_2),
				)
				.child(
					View()
						.class("w-full flex-row items-center gap-1.5")
						.child(
							(if entry.permissions.edits.is_empty() {
								Icon::Lock
							} else {
								Icon::Pen
							})
							.draw("size-4 shrink-0", INK_2),
						)
						.child(Text(edits).class("min-w-0 flex-1 text-sm").class(TEXT_INK_2)),
				)
				// Adding starts from the closer look, which lists what it can
				// do before anything is added.
				.child(
					Text(En.gallery_card_open())
						.class("mt-auto pt-1 text-sm font-semibold")
						.class(TEXT_BALLPOINT),
				),
		)
}

fn yours(screen: &Screen, state: &State) -> Element {
	let Some(yours) = &state.yours else {
		return if state.failed.is_some() {
			View()
		} else {
			calm::status(En.gallery_loading())
		};
	};
	if yours.is_empty() {
		return calm::empty_card(Icon::Transfer, HUE, En.gallery_yours_empty(), None);
	}
	View()
		.role(Role::List)
		.aria_label(En.gallery_yours())
		.class("w-full max-w-[48rem]")
		.children(yours.iter().map(|entry| {
			let status = match entry.status {
				ListingStatus::Held => En.gallery_status_held().to_owned(),
				ListingStatus::Withdrawn => En.gallery_status_withdrawn().to_owned(),
				ListingStatus::Listed => En.gallery_status_listed(i64::from(entry.added)),
			};
			let (screen, mine) = (screen.clone(), entry.clone());
			View()
				.role(Role::ListItem)
				.class("relative w-full flex-row items-center justify-between gap-3 py-2")
				.child(calm::row_rule(calm::Rule::Light))
				.child(
					View()
						.class("min-w-0 flex-1 gap-0.5")
						.child(Text(entry.title.clone()).class("text-base font-semibold"))
						.child(Text(status).class("text-sm").class(TEXT_INK_2)),
				)
				.children((entry.status != ListingStatus::Withdrawn).then(|| {
					calm::action(En.gallery_withdraw())
						.aria_label(En.gallery_withdraw_named(&entry.title))
						.on_press(move || {
							screen.state.update(|state| {
								state.withdraw = Some(mine.clone());
								state.problem = None;
							});
						})
				}))
		}))
}

fn hidden(screen: &Screen, state: &State) -> Element {
	let Some(hidden) = &state.hidden else {
		return if state.failed.is_some() {
			View()
		} else {
			calm::status(En.gallery_loading())
		};
	};
	if hidden.is_empty() {
		return calm::empty_card(Icon::Check, HUE, En.gallery_hidden_empty(), None);
	}
	View()
		.role(Role::List)
		.aria_label(En.gallery_hidden())
		.class("w-full max-w-[48rem]")
		.children(hidden.iter().map(|person| {
			let (screen, id) = (screen.clone(), person.id.clone());
			View()
				.role(Role::ListItem)
				.class("relative w-full flex-row items-center justify-between gap-3 py-2")
				.child(calm::row_rule(calm::Rule::Light))
				.child(Text(person.publisher.clone()).class("min-w-0 flex-1 text-base"))
				.child(
					calm::action(En.gallery_show_again())
						.aria_label(En.gallery_show_again_named(&person.publisher))
						.on_press(move || {
							screen.change::<Value>(
								"unblock",
								json!({"blockId": id}),
								|screen, _| {
									screen.load(Tab::Hidden);
								},
							);
						}),
				)
		}))
}

/// One entry, with each of its widgets filled from this budget.
fn detail(screen: &Screen, state: &State) -> Element {
	let close = {
		let screen = screen.clone();
		move || {
			if !screen.state.with_untracked(|state| state.busy) {
				screen.go(None);
			}
		}
	};
	let header = |title: &str| {
		View()
			.class("w-full flex-row items-start justify-between gap-2 px-4 pt-3")
			.child(
				Heading(2, title.to_owned())
					.class(DISPLAY)
					.class("min-w-0 flex-1 text-2xl leading-tight"),
			)
			.child(icon_button(En.widgets_close(), Icon::Close).on_press(close.clone()))
	};
	let Some(listing) = &state.open else {
		let body = match &state.open_failed {
			Some(problem) => Alert(problem.clone()).class("text-base"),
			None => calm::status(En.gallery_loading()),
		};
		return sheet(
			En.gallery_title(),
			"gallery-detail",
			Form::Wide,
			Parts::new(pane(body)).header(header(En.gallery_title())),
			close,
		);
	};
	let entry = &listing.entry;
	let widgets = listing.widgets.iter().enumerate().map(|(index, widget)| {
		let figures = state.figures.get(index).and_then(Option::as_ref);
		let inside = match figures {
			None if state.problem.is_some() => View(),
			None => calm::status(En.widgets_loading()),
			Some(figures) => canvas(
				&screen.desk,
				&format!("{}-{index}", listing.hash),
				Subject::Look,
				&widget.spec,
				Some(figures),
				None,
			),
		};
		frame(&widget.spec.title, inside)
	});
	let problem = state
		.problem
		.clone()
		.map(|problem| Alert(problem).class("text-base").class(TEXT_OVERSPENT_PEN));
	let others = (!entry.mine && entry.publisher.is_some()).then(|| {
		let (report, block, id) = (screen.clone(), screen.clone(), entry.id.clone());
		View()
			.class("w-full flex-row flex-wrap items-center gap-x-4")
			.child(calm::action(En.gallery_report()).on_press(move || {
				report.state.update(|state| {
					state.report = Some(Report::default());
					state.problem = None;
				});
			}))
			.child(
				calm::action(En.gallery_hide_person())
					.unavailable(state.busy.then_some(En.widgets_saving()))
					.on_press(move || block.block(&id)),
			)
	});
	let body = View()
		.class("w-full gap-4")
		.child(
			Text(entry.summary.clone())
				.class("text-base")
				.class(LARGE_LEADING),
		)
		.child(
			Text(by(entry))
				.class("text-sm font-semibold")
				.class(TEXT_INK_2),
		)
		.children(widgets)
		.child(
			Text(En.gallery_your_figures())
				.class("text-sm")
				.class(TEXT_INK_2),
		)
		.child(words::list(En.widgets_what_it_does(), &entry.permissions))
		.children(
			state
				.report
				.as_ref()
				.map(|report| reporting(screen, &entry.id, report, state.busy)),
		)
		.children(problem)
		.children(state.report.is_none().then_some(others).flatten());
	let add = {
		let (screen, listing) = (screen.clone(), listing.clone());
		SketchPrimary(En.gallery_add())
			.test_id("gallery-add")
			.class("w-full")
			.unavailable(state.busy.then_some(En.widgets_saving()))
			.on_press(move || screen.add(&listing))
	};
	sheet(
		&entry.title,
		"gallery-detail",
		Form::Wide,
		Parts::new(pane(body))
			.header(header(&entry.title))
			.footer(View().class("w-full px-4 pt-2 pb-4").child(add)),
		close,
	)
}

/// What is wrong with an entry, for OpenBudget to look at.
fn reporting(screen: &Screen, id: &str, report: &Report, busy: bool) -> Element {
	let signal = screen.state;
	let choices = [
		("misleading", En.gallery_report_misleading()),
		("offensive", En.gallery_report_offensive()),
		("broken", En.gallery_report_broken()),
		("other", En.gallery_report_other()),
	]
	.into_iter()
	.map(|(reason, label)| {
		calm_forms::choice(label, report.reason == Some(reason)).on_press(move || {
			signal.update(|state| {
				if let Some(report) = state.report.as_mut() {
					report.reason = Some(reason);
				}
			});
		})
	});
	let (send, id) = (screen.clone(), id.to_owned());
	View()
		.test_id("gallery-report")
		.class("w-full gap-3 rounded-xl border-2 p-4")
		.class(BORDER_RULE)
		.child(Heading(3, En.gallery_report_title()).class("text-base font-bold"))
		.child(calm_forms::radio_group(
			En.gallery_report_title(),
			"w-full",
			choices,
		))
		.child(crate::components::sketch::labeled_editor(
			En.gallery_report_note(),
			TextInput()
				.value(report.note.clone())
				.on_change(move |text| {
					let text: String = text.chars().take(500).collect();
					signal.update(|state| {
						if let Some(report) = state.report.as_mut() {
							report.note = text;
						}
					});
				}),
			831,
		))
		.child(
			View()
				.class("flex-row flex-wrap items-center gap-2")
				.child(
					SketchButton(En.gallery_report_send())
						.class("w-auto! px-4")
						.unavailable(busy.then_some(En.widgets_saving()))
						.on_press(move || send.send_report(&id)),
				)
				.child(calm::action(En.widgets_not_now()).on_press(move || {
					signal.update(|state| {
						state.report = None;
						state.problem = None;
					});
				})),
		)
}

/// Asks before taking something back from everyone.
fn withdraw(screen: &Screen, entry: &ListingEntry, state: &State) -> Element {
	let signal = screen.state;
	let close = move || {
		signal.update(|state| {
			if !state.busy {
				state.withdraw = None;
				state.problem = None;
			}
		});
	};
	let title = En.gallery_withdraw_question(&entry.title);
	let busy = state.busy.then_some(En.widgets_saving());
	let header = View()
		.class("w-full flex-row items-start justify-between gap-2 px-4 pt-3")
		.child(
			Heading(2, title.clone())
				.class(DISPLAY)
				.class("min-w-0 flex-1 text-2xl leading-tight"),
		)
		.child(icon_button(En.widgets_close(), Icon::Close).on_press(close));
	let (go, id) = (screen.clone(), entry.id.clone());
	let body = View()
		.class("w-full gap-3")
		.child(
			Text(En.gallery_withdraw_about())
				.class("text-base")
				.class(LARGE_LEADING),
		)
		.children(
			state
				.problem
				.clone()
				.map(|problem| Alert(problem).class("text-base").class(TEXT_OVERSPENT_PEN)),
		);
	sheet(
		&title,
		"gallery-withdraw",
		Form::Dialog,
		Parts::new(pane(body)).header(header).footer(
			View()
				.class("w-full gap-1 px-4 pt-2 pb-4")
				.child(
					SketchPrimary(En.gallery_withdraw())
						.test_id("gallery-withdraw-yes")
						.class("w-full")
						.unavailable(busy)
						.on_press(move || {
							go.change::<Value>(
								"withdraw",
								json!({"listingId": id}),
								|screen, _| {
									screen.state.update(|state| state.withdraw = None);
									screen.load(Tab::Yours);
								},
							);
						}),
				)
				.child(
					calm::action(En.widgets_not_now())
						.class("self-center")
						.unavailable(busy)
						.on_press(close),
				),
		),
		close,
	)
}
