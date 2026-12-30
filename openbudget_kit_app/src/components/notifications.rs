//! Notifications: what the person was told, and what they want to be told.
//!
//! They belong to the person, not to a budget, so the same screen opens in a
//! budget's frame and, for someone who has no budget yet, on its own. The
//! server sends a topic and ids, only for what the person may still know;
//! the words come from the topic, and the ids say which screen to open.

mod choices;
#[cfg(test)]
mod tests;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::Notification;
use openbudget_api::NotificationInbox;
use openbudget_api::NotificationTopic as Topic;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::navigation;
use crate::remember_keyed;
use crate::routes::Accounts;
use crate::routes::Budgets;
use crate::routes::FinesAndFees;
use crate::routes::Inbox;
use crate::routes::Join;
use crate::routes::Login;
use crate::routes::More;
use crate::routes::Navigation;
use crate::routes::Notifications;
use crate::routes::Plan;
use crate::routes::Post;
use crate::routes::Recurring;
use crate::routes::Route;
use crate::services::foreground;
use crate::services::session;
use crate::services::session::Session;
use crate::services::tasks;
use crate::services::unread::Unread;
use crate::theme::*;

/// The `view` that shows what the person wants to be told.
const CHOICES: &str = "choices";

/// What a notification says.
fn words(topic: Topic) -> &'static str {
	match topic {
		Topic::BillDue => En.notification_bill_due(),
		Topic::FineDeadline => En.notification_fine_deadline(),
		Topic::OverBudget => En.notification_over_budget(),
		Topic::ToSort => En.notification_to_sort(),
		Topic::BankStopped => En.notification_bank_stopped(),
		Topic::Invited => En.notification_invited(),
		Topic::Joined => En.notification_joined(),
		Topic::WeeklyReview => En.notification_weekly_review(),
		Topic::Other => En.notification_other(),
	}
}

/// The icon and colour of the screen it opens.
fn look(topic: Topic) -> (Icon, Hue) {
	match topic {
		Topic::BillDue => (Icon::Recurring, SUN),
		Topic::FineDeadline => (Icon::Alert, CORAL),
		Topic::OverBudget => (Icon::Plan, PINK),
		Topic::ToSort => (Icon::Check, INDIGO),
		Topic::BankStopped => (Icon::Accounts, MINT),
		Topic::Invited | Topic::Joined => (Icon::HouseHeart, GRAPE),
		Topic::WeeklyReview => (Icon::Reflect, SKY),
		Topic::Other => (Icon::Bell, SLATE),
	}
}

/// The screen it opens. The thing it is about may be gone, and then its
/// screen opens without it.
fn opens(item: &Notification) -> Option<Route> {
	let about = item.subject_id.clone();
	let Some(budget) = item.entity_id.clone() else {
		return Some(
			Join {
				invite: None,
				id: Some(about?),
			}
			.into(),
		);
	};
	Some(match item.topic {
		Topic::BillDue => {
			let mut route = Recurring::new(budget);
			route.id = about;
			route.into()
		}
		Topic::FineDeadline => FinesAndFees { entity_id: budget }.into(),
		Topic::OverBudget => {
			let mut route = Plan::new(budget);
			route.cat = about;
			route.into()
		}
		Topic::ToSort => Post::new(budget).into(),
		// It says there which bank, with the way to connect it again.
		Topic::BankStopped => Accounts::new(budget).into(),
		Topic::Joined => More { entity_id: budget }.into(),
		Topic::Invited | Topic::WeeklyReview | Topic::Other => Plan::new(budget).into(),
	})
}

/// The bell's name and drawing, for a link to the inbox. The name says how
/// many are new; the badge shows it, up to nine.
pub(crate) fn bell(session: &Session) -> (String, Element) {
	let count = session.slot::<Unread>().get();
	let name = match count {
		0 => En.inbox_title().to_owned(),
		count => En.inbox_link_unread(count.into()),
	};
	let badge = (count > 0).then(|| {
		View()
			.test_id("unread-badge")
			.class("absolute -right-[9px] -top-[8px] h-[1.125rem] min-w-[1.125rem] items-center justify-center rounded-[1rem] px-[4px]")
			.class(BG_BALLPOINT)
			.child(
				Text(if count > 9 { "9+".to_owned() } else { count.to_string() })
					.class(FIGURES)
					.class("text-[0.8125rem] leading-4 font-bold")
					.class(TEXT_PAPER),
			)
	});
	let mark = View()
		.aria_hidden(true)
		.class("relative size-[20px]")
		.child(Icon::Bell.draw("size-[20px]", INK_2))
		.children(badge);
	(name, mark)
}

/// Where the inbox is: in a budget's frame, or on its own.
#[derive(Clone)]
struct Place {
	navigation: Navigation,
	budget: Option<String>,
}

impl Place {
	fn route(&self, view: Option<&str>) -> Route {
		let view = view.map(str::to_owned);
		match &self.budget {
			Some(budget) => {
				Notifications {
					entity_id: budget.clone(),
					view,
				}
				.into()
			}
			None => Inbox { view }.into(),
		}
	}

	/// The way back from the inbox.
	fn parent(&self) -> (Route, &'static str) {
		match &self.budget {
			Some(budget) => {
				let more = More {
					entity_id: budget.clone(),
				};
				(more.into(), "More")
			}
			None => (Budgets::new().into(), En.prefs_budgets()),
		}
	}
}

/// The inbox, or with `view=choices` the person's choices.
pub(crate) fn page(navigation: &Navigation, budget: Option<String>, view: Option<&str>) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};
	// An expired session keeps the screen; the sign-in sheet is over it.
	if !session.is_signed_in() && !session.credentials_expired() {
		if budget.is_none() {
			return crate::routes::login::in_place(navigation);
		}
		navigation.replace(Login);
		return View();
	}
	let place = Place {
		navigation: navigation.clone(),
		budget,
	};
	let content = if view == Some(CHOICES) {
		choices::page(&session, &place)
	} else {
		inbox(&session, &place)
	};
	let framed = place.budget.is_some();
	ScrollView()
		.class(if framed {
			"h-full w-full shrink-0"
		} else {
			"h-screen w-full shrink-0"
		})
		.class(paper_ground())
		.child(content.class(BODY).class(GUTTER).class(if framed {
			"pb-6"
		} else {
			"py-6 md:py-12"
		}))
}

/// A way back over the page's title.
fn head(place: &Place, (parent, name): (Route, &str), title: &str, hue: Hue) -> Element {
	let navigation = place.navigation.clone();
	View()
		.class("w-full gap-1.5")
		.child(
			calm::back_action(name)
				.class("self-start")
				.on_press(move || navigation::return_to(&navigation, parent.clone())),
		)
		.child(calm::title_in(title, hue))
}

#[derive(Clone, Default)]
enum Read {
	#[default]
	Pending,
	Failed,
	Ready(NotificationInbox),
}

#[derive(Clone)]
struct Screen {
	session: Session,
	place: Place,
	read: RwSignal<Read>,
	problem: RwSignal<Option<&'static str>>,
}

impl Screen {
	/// Reads the inbox. One already shown stays until the answer, and when
	/// there is none.
	fn load(&self) {
		let screen = self.clone();
		tasks::spawn(async move {
			let sign_in = screen.session.generation();
			let result = screen
				.session
				.request(|client, token| async move { client.notifications(&token).await })
				.await;
			let Some(shown) = screen.read.try_get_untracked() else {
				return;
			};
			if screen.session.generation() != sign_in {
				return;
			}
			match result {
				Ok(inbox) => {
					screen.session.slot::<Unread>().set(inbox.unread);
					screen.read.set(Read::Ready(inbox));
				}
				Err(_) if matches!(shown, Read::Ready(_)) => {}
				Err(_) => screen.read.set(Read::Failed),
			}
		});
	}

	/// Marks `id` read, or everything up to it. It shows at once; if it did
	/// not go through, the inbox is read again.
	fn mark(&self, id: &str, all: bool) {
		self.problem.set(None);
		let mut unread = 0;
		self.read.update(|read| {
			if let Read::Ready(inbox) = read {
				for item in &mut inbox.items {
					item.read |= all || item.id == id;
				}
				inbox.unread = inbox.items.iter().filter(|item| !item.read).count() as u32;
				unread = inbox.unread;
			}
		});
		self.session.slot::<Unread>().set(unread);
		let screen = self.clone();
		let id = id.to_owned();
		tasks::spawn(async move {
			let sign_in = screen.session.generation();
			let result = screen
				.session
				.request(|client, token| {
					let id = id.clone();
					async move {
						if all {
							client.mark_notifications_read(&token, &id).await
						} else {
							client.mark_notification_read(&token, &id).await
						}
					}
				})
				.await;
			if screen.session.generation() != sign_in {
				return;
			}
			match result {
				Ok(left) => screen.session.slot::<Unread>().set(left),
				// The screen may be gone: a press on a row also opens it.
				Err(_) if screen.problem.try_get_untracked().is_some() => {
					screen.problem.set(Some(En.inbox_mark_failed()));
					screen.load();
				}
				Err(_) => {}
			}
		});
	}
}

fn inbox(session: &Session, place: &Place) -> Element {
	let key = (session.generation(), "inbox");
	let screen = Screen {
		session: session.clone(),
		place: place.clone(),
		read: remember_keyed(&key, Read::default),
		problem: remember_keyed(&key, || None),
	};
	let initial = screen.clone();
	let _started = remember_keyed(&key, move || {
		initial.load();
		true
	});
	if foreground::came_back(&key) {
		screen.load();
	}

	let read = screen.read.get();
	let (unread, newest) = match &read {
		Read::Ready(inbox) => {
			(
				inbox.unread,
				inbox.items.first().map(|item| item.id.clone()),
			)
		}
		_ => (0, None),
	};
	let choose = place
		.navigation
		.link(place.route(Some(CHOICES)), En.inbox_choose())
		.role(Role::Link)
		.class("min-h-11 max-w-full flex-row items-center gap-1.5 rounded-lg px-2 -ml-2")
		.class(HOVER_BG_MIST)
		.child(Icon::Settings.draw("size-4 shrink-0", BALLPOINT))
		.child(
			Text(En.inbox_choose())
				.class("min-w-0 shrink text-base font-semibold")
				.class(TEXT_BALLPOINT),
		);
	let mark_all = newest.filter(|_| unread > 0).map(|newest| {
		let screen = screen.clone();
		ledger_layout::quiet_action(En.inbox_mark_all_read(), Icon::Check)
			.class("-ml-2")
			.on_press(move || screen.mark(&newest, true))
	});
	let body = match read {
		Read::Pending => {
			ledger_layout::sketch(
				"inbox",
				En.inbox_loading(),
				En.inbox_loading(),
				ledger_layout::sketch_rows(4),
			)
		}
		Read::Failed => {
			let screen = screen.clone();
			calm::error_retry(En.inbox_load_failed(), move || {
				screen.read.set(Read::Pending);
				screen.load();
			})
		}
		Read::Ready(inbox) if inbox.items.is_empty() => empty(),
		Read::Ready(inbox) => list(&screen, &inbox.items),
	};
	calm::column("max-w-[44rem]")
		.class("gap-5")
		.child(
			View()
				.class("w-full gap-2")
				.child(head(place, place.parent(), En.inbox_title(), GRAPE))
				.children((unread > 0).then(|| {
					Text(En.inbox_unread(unread.into()))
						.role(Role::Status)
						.class("text-base")
						.class(TEXT_INK_2)
				}))
				.child(
					View()
						.class("w-full flex-row flex-wrap items-center gap-x-6")
						.children(mark_all)
						.child(choose),
				),
		)
		.children(
			screen
				.problem
				.get()
				.map(|problem| Alert(problem).class("text-base").class(TEXT_OVERSPENT_PEN)),
		)
		.child(body)
}

fn empty() -> Element {
	calm::empty_hero(
		Icon::Bell,
		GRAPE,
		En.inbox_empty_headline(),
		En.inbox_empty(),
		None,
		&[
			(
				Icon::Recurring,
				En.inbox_empty_due(),
				En.inbox_empty_due_line(),
			),
			(
				Icon::Plan,
				En.inbox_empty_money(),
				En.inbox_empty_money_line(),
			),
			(
				Icon::HouseHeart,
				En.inbox_empty_people(),
				En.inbox_empty_people_line(),
			),
		],
	)
}

fn list(screen: &Screen, items: &[Notification]) -> Element {
	// Which budget it is about, once there is more than one to tell apart.
	let mut budgets = items.iter().filter_map(|item| item.entity_id.as_deref());
	let first = budgets.next();
	let several = budgets.any(|budget| Some(budget) != first);
	View().class("w-full").child(calm::rule(Rule::Light)).child(
		View()
			.role(Role::List)
			.aria_label(En.inbox_title())
			.class("w-full")
			.children(items.iter().map(|item| row(screen, item, several))),
	)
}

/// One notification: the whole line opens its screen and counts as reading
/// it; the tick beside an unread one only marks it.
fn row(screen: &Screen, item: &Notification, several: bool) -> Element {
	let (icon, hue) = look(item.topic);
	let what = words(item.topic);
	let when = crate::services::current_unix_ms()
		.and_then(|now| crate::components::account_register::ago(&item.created_at, now))
		.unwrap_or_default();
	let about = match item.entity_name.as_deref().filter(|_| several) {
		Some(budget) => format!("{budget} · {when}"),
		None => when,
	};
	let spoken = if item.read {
		format!("{what}. {about}")
	} else {
		format!("{}: {what}. {about}", En.inbox_new())
	};
	let route = opens(item);
	let open = {
		let screen = screen.clone();
		let (id, topic, read) = (item.id.clone(), item.topic, item.read);
		let route = route.clone();
		move || {
			if !read {
				screen.mark(&id, false);
			}
			let Some(route) = route.clone() else {
				return;
			};
			if topic == Topic::Joined {
				crate::components::people::open_next();
			}
			screen.place.navigation.navigate(route);
		}
	};
	let line = match route {
		Some(route) => screen.place.navigation.link(route, spoken).role(Role::Link),
		None => Pressable(spoken),
	}
	.test_id("notification")
	.on_press(open)
	.class("min-h-[4.25rem] min-w-0 flex-1 flex-row items-center gap-3 rounded-lg px-1 py-3")
	.class(HOVER_BG_MIST)
	.child(
		View()
			.aria_hidden(true)
			.class("size-10 shrink-0 items-center justify-center rounded-lg border-2")
			.class(tone_class("bg", hue.wash))
			.class(tone_class("border", hue.pen))
			.child(icon.draw("size-5", hue.pen)),
	)
	.child(
		View()
			.class("min-w-0 flex-1 gap-0.5")
			.child(
				Text(what)
					.class("text-base")
					.class(if item.read { "" } else { "font-bold" }),
			)
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-2")
					.children((!item.read).then(|| {
						Text(En.inbox_new())
							.test_id("notification-new")
							.class("rounded-md px-1.5 text-[0.8125rem] font-bold")
							.class(tone_class("bg", GRAPE.badge().0))
							.class(tone_class("text", GRAPE.badge().1))
					}))
					.child(
						Text(about)
							.class("min-w-0 shrink text-sm")
							.class(TEXT_INK_2),
					),
			),
	);
	let tick = (!item.read).then(|| {
		let screen = screen.clone();
		let id = item.id.clone();
		ledger_layout::icon_button(&En.inbox_mark_read_of(what), Icon::Check)
			.on_press(move || screen.mark(&id, false))
	});
	View()
		.role(Role::ListItem)
		.class("relative w-full flex-row items-center gap-1")
		.child(calm::row_rule(Rule::Light))
		.child(line)
		.children(tick)
}
