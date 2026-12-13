//! The app's commands as a host's menu bar offers them.
//!
//! The Mac runner draws the menu bar, the Mac's keyboard surface, but the
//! pinned framework delivers no key to a native guest and gives the runner
//! no call into it. The runner instead registers the `openbudget-commands`
//! plugin, which the guest asks for the next chosen command and answers
//! when a menu item, or a key the runner watches for, is used. The guest
//! tells the runner which commands apply, so a menu item that would do
//! nothing is disabled rather than pretending.
//!
//! Hosts without the plugin (every host but the Mac) answer that it is
//! unavailable, and the guest stops asking.

use leptoskit::native::KeyPress;
use leptoskit_router::Routable;
use leptoskit::reactive::traits::GetUntracked;
use leptoskit::reactive::traits::Set;

use crate::components::budget_navigation::books_available;
use crate::navigation;
use crate::routes::*;
use crate::services::session::Session;

/// A command a menu item or a watched key stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Command {
	/// Go > Back: closes the open sheet, then the selection, then leaves
	/// the screen, as Back does everywhere.
	Back,
	/// Escape: closes the open sheet, then the selection; never leaves.
	Close,
	Show(Section),
	NewTransaction,
	NewEntry,
	Settings,
	ToggleSidebar,
	Undo,
	Redo,
	/// Go > Search…: opens the budget search.
	Search,
	/// A key the menu bar does not own, typed where no text field has
	/// focus, for the app's own shortcuts (N, ?, I and R).
	Key(KeyPress),
}

/// The screens the View menu shows, in its order, ⌘1 to ⌘7.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
	Plan,
	Accounts,
	Reflect,
	Recurring,
	Books,
	Taxes,
	Guide,
}

impl Section {
	const ALL: [(&'static str, Self); 7] = [
		("plan", Self::Plan),
		("accounts", Self::Accounts),
		("reflect", Self::Reflect),
		("recurring", Self::Recurring),
		("books", Self::Books),
		("taxes", Self::Taxes),
		("guide", Self::Guide),
	];

	fn route(self, entity_id: &str) -> Route {
		let entity_id = entity_id.to_owned();
		match self {
			Self::Plan => Plan::new(entity_id).into(),
			Self::Accounts => Accounts::new(entity_id).into(),
			Self::Reflect => Reflect::new(entity_id).into(),
			Self::Recurring => Recurring::new(entity_id).into(),
			Self::Books => Books::new(entity_id).into(),
			Self::Taxes => Tax { entity_id }.into(),
			Self::Guide => Assistant { entity_id }.into(),
		}
	}
}

impl Command {
	/// Reads the runner's words for a command: `back`, `close`,
	/// `show:<section>`, `new-transaction`, `new-entry`, `settings`,
	/// `toggle-sidebar`, `undo`, `redo`, `search`, or `key:<modifiers>:<key>`, where the
	/// modifiers are any of `p` (the modifier the app's shortcuts treat as
	/// primary), `m` (⌘), `c` (⌃), `a` (⌥) and `s` (⇧).
	pub(crate) fn parse(text: &str) -> Option<Self> {
		Some(match text {
			"back" => Self::Back,
			"close" => Self::Close,
			"new-transaction" => Self::NewTransaction,
			"new-entry" => Self::NewEntry,
			"settings" => Self::Settings,
			"toggle-sidebar" => Self::ToggleSidebar,
			"undo" => Self::Undo,
			"redo" => Self::Redo,
			"search" => Self::Search,
			_ => {
				if let Some(section) = text.strip_prefix("show:") {
					let (_, section) = Section::ALL.iter().find(|(name, _)| *name == section)?;
					return Some(Self::Show(*section));
				}
				let (modifiers, key) = text.strip_prefix("key:")?.split_once(':')?;
				if key.is_empty() {
					return None;
				}
				let mut press = KeyPress::new(key);
				for modifier in modifiers.chars() {
					press = match modifier {
						'p' => primary(press),
						'm' => press.meta(),
						'c' => press.ctrl(),
						'a' => press.alt(),
						's' => press.shift(),
						_ => return None,
					};
				}
				Self::Key(press)
			}
		})
	}
}

/// Holds the modifier the app's shortcuts treat as primary. The runner
/// cannot name it: the guest is built for a target with no vendor, so it
/// reads Control as primary even on a Mac, where the key pressed was ⌘.
fn primary(press: KeyPress) -> KeyPress {
	let meta = press.clone().meta();
	if meta.is_primary() {
		meta
	} else {
		press.ctrl()
	}
}

/// Which commands apply where the app is now, as the runner reads them to
/// enable its menu items: comma-separated words from `budget` (a budget is
/// open), `books` (it keeps books), `back` (a sheet to close or a screen
/// to go back to), `sidebar` (the window shows the full sidebar), `undo`
/// and `redo` (the screen offers them).
pub(crate) fn available(navigation: &Navigation, session: Option<&Session>) -> String {
	let entity = open_budget(navigation, session);
	let mut words = Vec::new();
	if let Some(entity_id) = &entity {
		words.push("budget");
		if keeps_books(session, entity_id) {
			words.push("books");
		}
		if navigation::full_sidebar_width() {
			words.push("sidebar");
		}
	}
	if navigation.previous().is_some() || navigation::sheet_open() {
		words.push("back");
	}
	let (undo, redo) = navigation::undo_offered();
	if undo {
		words.push("undo");
	}
	if redo {
		words.push("redo");
	}
	words.join(",")
}

/// Does what `command` asks, and says whether anything happened.
pub(crate) fn run(command: Command, navigation: &Navigation, session: Option<&Session>) -> bool {
	let route = navigation.current();
	let entity_id = open_budget(navigation, session);
	match command {
		Command::Back => navigation::handle_system_back() || navigation.back(),
		Command::Close => navigation::handle_system_back(),
		Command::Undo => navigation::undo(),
		Command::Redo => navigation::redo(),
		Command::Search => entity_id.is_some() && navigation::search(),
		Command::Key(press) => leptoskit::native::shortcut::dispatch(&press, false),
		Command::Show(section) => {
			let Some(entity_id) = entity_id else {
				return false;
			};
			if section == Section::Books && !keeps_books(session, &entity_id) {
				return false;
			}
			let target = section.route(&entity_id);
			// Already on that screen, in whichever month or view, is where
			// the command goes.
			if std::mem::discriminant(&route) == std::mem::discriminant(&target) {
				return false;
			}
			go(navigation, target)
		}
		Command::NewTransaction => {
			let Some(entity_id) = entity_id else {
				return false;
			};
			let add = match route {
				Route::Accounts(active) if active.sheet.is_none() => active.with_sheet("add"),
				Route::Accounts(_) => return false,
				_ => Accounts::new(entity_id).with_sheet("add"),
			};
			go(navigation, add.into())
		}
		Command::NewEntry => {
			let Some(entity_id) = entity_id.filter(|id| keeps_books(session, id)) else {
				return false;
			};
			go(navigation, JournalNew { entity_id }.into())
		}
		Command::Settings => {
			let Some(entity_id) = entity_id else {
				return false;
			};
			go(navigation, More { entity_id }.into())
		}
		Command::ToggleSidebar => {
			let Some(session) = session.filter(|_| entity_id.is_some()) else {
				return false;
			};
			if !navigation::full_sidebar_width() {
				return false;
			}
			session
				.sidebar_collapsed
				.set(!session.sidebar_collapsed.get_untracked());
			true
		}
	}
}

/// The budget the app shows, when someone is signed in to see it.
fn open_budget(navigation: &Navigation, session: Option<&Session>) -> Option<String> {
	let signed_in = session.is_some_and(Session::is_signed_in);
	navigation::entity_id(&navigation.current()).filter(|_| signed_in)
}

fn keeps_books(session: Option<&Session>, entity_id: &str) -> bool {
	session
		.and_then(|session| session.budget_entity(entity_id))
		.is_some_and(|entity| books_available(&entity))
}

/// Navigates unless the app is already there.
fn go(navigation: &Navigation, route: Route) -> bool {
	if navigation.current().href() == route.href() {
		return false;
	}
	navigation.navigate(route);
	true
}

/// Asks the runner for commands until it has none to give, and keeps its
/// menu in step with what applies.
#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
pub(crate) async fn listen(navigation: Navigation, session: Option<Session>) {
	use leptoskit_bridge::MethodId;
	use leptoskit_bridge::guest::Client;

	loop {
		let Ok(call) = Client::new(PLUGIN).and_then(|client| client.call(MethodId(0), &[])) else {
			return;
		};
		let Ok(reply) = call.await else {
			return;
		};
		if let Some(command) = std::str::from_utf8(&reply).ok().and_then(Command::parse) {
			run(command, &navigation, session.as_ref());
		}
	}
}

/// The runner's plugin, registered by the Mac host only.
#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
const PLUGIN: &str = "openbudget-commands";

#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
thread_local! {
	static REPORTED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
	/// The navigation last reported, so a part of a screen that offers a
	/// command after the screen itself was built can report again.
	static NAVIGATION: std::cell::RefCell<Option<Navigation>> = const { std::cell::RefCell::new(None) };
}

/// Reports again, for a part of the screen that offers a command (its
/// Undo, say) once its data has arrived, after the screen was built.
/// Untracked, so the part does not start following the route.
#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
pub(crate) fn refresh() {
	let Some(navigation) = NAVIGATION.with_borrow(Clone::clone) else {
		return;
	};
	leptoskit::reactive::graph::untrack(|| report(&navigation));
}

/// Tells the runner what applies now, when that has changed since it was
/// last told.
#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
pub(crate) fn report(navigation: &Navigation) {
	use leptoskit_bridge::MethodId;
	use leptoskit_bridge::guest::Client;

	NAVIGATION.set(Some(navigation.clone()));
	let words = available(navigation, crate::services::session::current().as_ref());
	if REPORTED.with_borrow(|last| last.as_deref() == Some(words.as_str())) {
		return;
	}
	let Ok(call) =
		Client::new(PLUGIN).and_then(|client| client.call(MethodId(1), words.as_bytes()))
	else {
		return;
	};
	REPORTED.set(Some(words));
	crate::services::tasks::spawn(async move {
		let _ = call.await;
	});
}
