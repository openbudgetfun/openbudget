//! Shared policies for the generated router's entry and return paths.

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
use std::cell::RefCell;
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
use std::rc::Rc;

use leptoskit::native::reactive::Show;
use leptoskit::prelude::*;
use leptoskit_router::Render;
use leptoskit_router::Routable;
use leptoskit_router::RouteUrl;

use crate::components::entry_form::SignIn;
use crate::components::widths;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::routes::layout;
use crate::routes::login;
use crate::services::session;

/// The browser window's width band: which of the width model's thresholds
/// it has passed. Only a change of band re-renders, not every resized pixel.
#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
#[derive(Clone)]
pub(crate) struct WideViewport(reactive_graph::signal::ArcRwSignal<(bool, bool, bool, bool)>);

#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
impl WideViewport {
	pub(crate) fn watch() -> Self {
		use leptos::leptos_dom::helpers::window_event_listener_untyped;
		use reactive_graph::owner::on_cleanup;
		use reactive_graph::traits::GetUntracked;

		let band = || {
			let width = web_sys::window()
				.and_then(|window| window.inner_width().ok())
				.and_then(|width| width.as_f64())
				.unwrap_or_default();
			(
				width >= widths::FULL_SIDEBAR,
				widths::docks(width),
				width >= widths::TABLE,
				width < widths::PHONE,
			)
		};
		let state = reactive_graph::signal::ArcRwSignal::new(band());
		let signal = state.clone();
		let listener = window_event_listener_untyped("resize", move |_| {
			let next = band();
			if signal.get_untracked() != next {
				signal.set(next);
			}
		});
		on_cleanup(move || listener.remove());
		Self(state)
	}
}

#[cfg(test)]
thread_local! {
	/// The window width a test renders at.
	pub(crate) static TEST_WIDTH: std::cell::Cell<f32> = const { std::cell::Cell::new(390.0) };
}

/// The window's width in points, where the host reports one.
#[cfg(not(all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
fn window_width() -> Option<f64> {
	#[cfg(test)]
	{
		Some(f64::from(TEST_WIDTH.get()))
	}
	#[cfg(all(
		not(test),
		target_arch = "wasm32",
		feature = "native",
		not(feature = "web")
	))]
	{
		leptoskit::guest::viewport().map(|(width, _)| f64::from(width))
	}
	#[cfg(all(
		not(test),
		not(all(target_arch = "wasm32", feature = "native", not(feature = "web")))
	))]
	{
		None
	}
}

/// Only the full sidebar needs an account list before Accounts is visited.
pub(crate) fn full_sidebar_width() -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	{
		reactive_graph::owner::use_context::<WideViewport>().is_some_and(|width| width.0.get().0)
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
	{
		window_width().is_some_and(|width| width >= widths::FULL_SIDEBAR)
	}
}

/// Whether the window is wide enough for tables, from which a hardware
/// keyboard is assumed; below it amounts are typed on the app keypad.
pub(crate) fn table_width() -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	{
		reactive_graph::owner::use_context::<WideViewport>().is_some_and(|width| width.0.get().2)
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
	{
		window_width().is_some_and(|width| width >= widths::TABLE)
	}
}

/// Whether the window is a phone's: below the width where the tab bar
/// gives way to the rail.
pub(crate) fn phone_width() -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	{
		reactive_graph::owner::use_context::<WideViewport>().is_some_and(|width| width.0.get().3)
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
	{
		window_width().is_some_and(|width| width < widths::PHONE)
	}
}

/// Whether a selected row's inspector docks beside the table at this window
/// width, by the width model in [`widths`].
pub(crate) fn inspector_docks() -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	{
		reactive_graph::owner::use_context::<WideViewport>().is_some_and(|width| width.0.get().1)
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
	{
		window_width().is_some_and(widths::docks)
	}
}

#[cfg(all(
	target_arch = "wasm32",
	any(feature = "native", all(feature = "web", not(feature = "extension")))
))]
pub(crate) async fn restore_session(session: session::Session, navigation: Navigation) {
	session
		.restore(|outcome| {
			async move {
				if matches!(outcome, session::Restoration::Rejected)
					&& navigation.current() == Route::Home
				{
					navigation.replace(crate::routes::Login);
				}
			}
		})
		.await;
}

/// Keeps a matched entity link in place while an unauthenticated reader signs in.
pub(crate) fn render(navigation: &Navigation) -> Element {
	let screen = render_route(navigation);
	// The Mac runner's menu follows what applies on the screen just built.
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	crate::commands::report(navigation);
	screen
}

/// Screens anyone can open signed out.
fn entry(route: &Route) -> bool {
	matches!(
		route,
		Route::Home | Route::Login | Route::Register | Route::ResetPassword | Route::NotFound(_)
	)
}

/// What a screen shows while the app gets ready to draw it.
fn opening() -> Element {
	View()
		.class("h-screen w-screen items-center justify-center")
		.child(Text("Opening OpenBudget…").role(leptoskit::native::Role::Status))
}

/// The route's screen, or the status to show until it can be drawn.
fn page(route: &Route, navigation: &Navigation) -> Result<Element, Element> {
	#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
	{
		later::page(route, navigation)
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "hydrate")))]
	{
		Ok(route.render(navigation))
	}
}

/// Downloads the code of the screens behind sign-in, which the browser
/// keeps apart from the entry screens.
#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
pub(crate) fn load_screens() {
	later::load();
}

/// The browser downloads the screens behind sign-in in a chunk of their
/// own, after the entry screens are up and working, so a visitor can sign
/// in without waiting for code they cannot see yet. The entry screens must
/// never call the generated router's `render`, which names every screen
/// and would keep them all in the first download.
#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
mod later {
	use futures::FutureExt as _;
	use leptos::wasm_split::SplitLoaderError;
	use reactive_graph::signal::ArcRwSignal;

	use super::*;
	use crate::components::sketch::SketchButton;
	use crate::routes::index;
	use crate::routes::not_found;
	use crate::routes::register;
	use crate::routes::reset_password;

	#[derive(Clone, Copy, PartialEq)]
	enum Load {
		Pending,
		Done,
		Failed,
	}

	thread_local! {
		static LOAD: ArcRwSignal<Load> = ArcRwSignal::new(Load::Pending);
	}

	fn state() -> ArcRwSignal<Load> {
		LOAD.with(Clone::clone)
	}

	#[leptos::lazy(fallible)]
	fn screen(route: Route, navigation: Navigation) -> Result<Element, SplitLoaderError> {
		Ok(route.render(&navigation))
	}

	/// Starts the download, or starts it again after it failed. A load in
	/// flight is never dropped: the task holds it until it ends.
	pub(super) fn load() {
		let state = state();
		state.set(Load::Pending);
		crate::services::tasks::spawn(async move {
			let loaded = __preload_screen().await.is_ok();
			state.set(if loaded { Load::Done } else { Load::Failed });
		});
	}

	pub(super) fn page(route: &Route, navigation: &Navigation) -> Result<Element, Element> {
		let entry = |page: Element| Ok(layout::Layout(Fragment::new().with(page)));
		match route {
			Route::Home => return entry(index::Page(navigation)),
			Route::Login => return entry(login::Page(navigation)),
			Route::Register => return entry(register::Page(navigation)),
			Route::ResetPassword => return entry(reset_password::Page(navigation)),
			Route::NotFound(_) => return entry(not_found::Page(navigation)),
			_ => {}
		}
		match state().get() {
			Load::Pending => Err(opening()),
			Load::Failed => Err(View()
				.class("h-screen w-screen items-center justify-center gap-4")
				.child(
					Text("OpenBudget could not finish loading. Check your connection.")
						.role(leptoskit::native::Role::Status),
				)
				.child(SketchButton("Try again").on_press(load))),
			// A loaded chunk answers at once, so the screen is drawn now.
			Load::Done => screen(route.clone(), navigation.clone())
				.now_or_never()
				.and_then(Result::ok)
				.ok_or_else(opening),
		}
	}
}

fn render_route(navigation: &Navigation) -> Element {
	// While a saved sign-in is restored, a screen that needs one waits. A
	// browser that holds none draws the entry screens straight away, and so
	// does the server, which sends them drawn instead of a status that stays
	// up until the whole client has downloaded.
	if session::current().is_some_and(|session| session.restoring())
		&& (session::hint::present() || !entry(&navigation.current()))
	{
		return opening();
	}

	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	{
		SYSTEM_BACK.set(None);
		SHEET_BACK.set(None);
		EDIT_BACK.set(None);
		SEARCH.set(None);
		UNDO.set(Undo::default());
	}
	let route = navigation.current();

	// Opened while signed out: sign in in place, keeping the link.
	if session::current()
		.is_some_and(|session| !session.is_signed_in() && !session.credentials_expired())
		&& let Some(entity_id) = entity_id(&route)
	{
		return layout::Layout(
			Fragment::new().with(login::for_entity_route(navigation, route, entity_id)),
		);
	}

	// The file door's drop state covers every screen, so a file held over
	// one that cannot take it says why.
	#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "macos")))]
	crate::components::intake::install(navigation);
	let screen = match page(&route, navigation) {
		Ok(screen) => screen,
		Err(status) => return status,
	};
	let screen = match session::current() {
		Some(session) => screen.children(crate::components::intake::overlay(&session, navigation)),
		None => screen,
	};
	// The consent screen for an assistant asks for a sign-in of its own, so
	// an ended session does not open the sheet over it either.
	let Some(session) = session::current()
		.filter(|_| !entry(&route) && !matches!(route, Route::Connect(_)))
	else {
		return screen;
	};
	// A session that ends without anyone signing out opens a sign-in sheet
	// over the screen. Only the sheet follows the signal, so the screen
	// stays as it was beneath it, and signing in reads it again in place.
	let state = SignIn::remembered("expired-session");
	let sheet = {
		let navigation = navigation.clone();
		let watched = session.clone();
		Show(
			move || watched.expired(),
			move || {
				View()
					.class("h-screen w-screen")
					.child(login::expired_sheet(&navigation, &session, state))
			},
		)
	};
	// The sheet's anchor in the app's frame has no size of its own, so while
	// the session is fine it covers nothing and takes no presses.
	screen.child(sheet.class("absolute left-0 top-0"))
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
type SystemBack = Rc<dyn Fn() -> bool>;

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
thread_local! {
	static SYSTEM_BACK: RefCell<Option<SystemBack>> = const { RefCell::new(None) };
	/// Closes the topmost open sheet.
	static SHEET_BACK: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
	/// Cancels a figure being typed, which may sit in the open sheet.
	static EDIT_BACK: RefCell<Option<Rc<dyn Fn() -> bool>>> = const { RefCell::new(None) };
	/// Opens the budget search.
	static SEARCH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

/// Lets the budget shell offer its search to a host's menu.
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(crate) fn on_search(open: impl Fn() + 'static) {
	SEARCH.set(Some(Rc::new(open)));
}

/// Opens the budget search, and says whether there is one to open.
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(crate) fn search() -> bool {
	let open = SEARCH.with_borrow(Clone::clone);
	open.is_some_and(|open| {
		open();
		true
	})
}

/// Lets the active route consume Back before the generated router pops it.
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(crate) fn on_system_back(handle: impl Fn() -> bool + 'static) {
	SYSTEM_BACK.set(Some(Rc::new(handle)));
}

/// Lets an open sheet close on Back before its route sees it. Sheets build
/// inside out, so the last one registered is the topmost.
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(crate) fn on_sheet_back(close: impl Fn() + 'static) {
	SHEET_BACK.set(Some(Rc::new(close)));
}

/// Lets a figure being typed (a keypad or a field, in a sheet or not) be
/// put away on Back before its sheet closes: `cancel` says whether there
/// was one to put away.
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(crate) fn on_edit_back(cancel: impl Fn() -> bool + 'static) {
	EDIT_BACK.set(Some(Rc::new(cancel)));
}

/// The screen's Undo and Redo for a host's Edit menu: what the Undo in its
/// notice does, and its Redo where it has one. Each is present only while
/// there is something for it to do, so the menu item is disabled otherwise.
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
#[derive(Default)]
struct Undo {
	undo: Option<Rc<dyn Fn()>>,
	redo: Option<Rc<dyn Fn()>>,
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
thread_local! {
	static UNDO: RefCell<Undo> = RefCell::new(Undo::default());
}

/// Lets the screen being built offer an Undo and a Redo to a host's Edit
/// menu. Pass `None` for whichever has nothing to do right now; the screen
/// offers again as its history changes.
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(crate) fn on_undo(undo: Option<Rc<dyn Fn()>>, redo: Option<Rc<dyn Fn()>>) {
	UNDO.set(Undo { undo, redo });
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	crate::commands::refresh();
}

/// Whether the screen offers an Undo, and a Redo.
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(crate) fn undo_offered() -> (bool, bool) {
	UNDO.with_borrow(|undo| (undo.undo.is_some(), undo.redo.is_some()))
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(crate) fn undo() -> bool {
	let undo = UNDO.with_borrow(|undo| undo.undo.clone());
	undo.map(|undo| undo()).is_some()
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(crate) fn redo() -> bool {
	let redo = UNDO.with_borrow(|undo| undo.redo.clone());
	redo.map(|redo| redo()).is_some()
}

/// Whether a sheet is open for Back to close.
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(crate) fn sheet_open() -> bool {
	SHEET_BACK.with_borrow(Option::is_some)
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(crate) fn handle_system_back() -> bool {
	let cancel = EDIT_BACK.with_borrow(Clone::clone);
	if cancel.is_some_and(|cancel| cancel()) {
		return true;
	}
	if let Some(close) = SHEET_BACK.take() {
		close();
		return true;
	}
	let handle = SYSTEM_BACK.with_borrow(Clone::clone);
	handle.is_some_and(|handle| handle())
}

/// Reads the entity scope of a matched route from its generated internal href.
pub(crate) fn entity_id(route: &Route) -> Option<String> {
	if matches!(route, Route::NotFound(_)) {
		return None;
	}

	let url = RouteUrl::parse(route.href().as_str());
	match url.segments() {
		[namespace, entity, _, ..] if namespace == "budgets" => Some(entity.clone()),
		_ => None,
	}
}

/// Where a screen goes when a request finds no session: to `then` when
/// someone signed out, and nowhere when the session expired, because the
/// sign-in sheet is already open over the screen.
pub(crate) fn session_ended(
	navigation: &Navigation,
	session: &session::Session,
	then: impl Into<Route>,
) {
	if !session.credentials_expired() {
		navigation.replace(then);
	}
}

/// Pops to the expected parent when it is immediately behind this route.
/// A direct entry or differently scoped predecessor replaces the child in place.
pub(crate) fn return_to(navigation: &Navigation, parent: impl Into<Route>) {
	let parent = parent.into();
	let previous = navigation.previous();
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	let previous = previous.or_else(browser_previous);

	if previous.as_ref() != Some(&parent) || !navigation.back() {
		navigation.replace(parent);
	}
}

#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
/// Reads the same-origin adjacent browser entry without maintaining another stack.
fn browser_previous() -> Option<Route> {
	use wasm_bindgen::JsCast;
	use web_sys::Url;

	let window = web_sys::window()?;
	let browser = window.navigation();

	// Older engines cannot inspect an adjacent entry. In that case use the
	// typed parent rather than guessing where a history traversal would land.
	if browser.is_undefined() || browser.is_null() {
		return None;
	}

	let index = browser.current_entry()?.index() as u32;
	let previous = browser.entries().get(index.checked_sub(1)?);
	let previous = previous
		.dyn_into::<web_sys::NavigationHistoryEntry>()
		.ok()?;
	let url = Url::new(&previous.url()?).ok()?;

	if url.origin() != window.location().origin().ok()? {
		return None;
	}

	let document = window.document()?;
	let pathname = url.pathname();
	let path = if document
		.query_selector("base[href]")
		.ok()
		.flatten()
		.is_some()
	{
		let base = Url::new(&document.base_uri().ok().flatten()?)
			.ok()?
			.pathname();
		let (directory, _) = base.rsplit_once('/')?;
		let path = pathname.strip_prefix(directory)?;

		if !path.is_empty() && !path.starts_with('/') {
			return None;
		}

		path
	} else {
		&pathname
	};
	Route::parse(&format!("{path}{}", url.search())).ok()
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::routes::Books;
	use crate::routes::JournalDetail;
	use crate::routes::Journals;

	#[test]
	fn nested_journal_params_round_trip_and_unknown_paths_stay_unscoped() {
		let route = Route::parse("/budgets/studio/books/journals/draft-1/edit").unwrap();
		assert!(matches!(&route, Route::JournalEdit(edit)
			if edit.entity_id == "studio" && edit.journal_id == "draft-1"));
		assert_eq!(entity_id(&route).as_deref(), Some("studio"));
		assert_eq!(Route::parse(route.href().as_str()), Ok(route));

		let unknown = Route::parse("/budgets/studio/books/journals/draft-1/missing").unwrap();
		assert!(matches!(unknown, Route::NotFound(_)));
		assert_eq!(entity_id(&unknown), None);
	}

	#[test]
	fn journal_parent_pops_without_reopening_the_child_on_back() {
		let books = Books::new("studio");
		let journals = Journals {
			entity_id: books.entity_id.clone(),
		};
		let navigation = Navigation::new(books.clone());
		navigation.navigate(journals.clone());
		navigation.navigate(JournalDetail {
			entity_id: journals.entity_id.clone(),
			journal_id: "draft-1".into(),
		});

		return_to(&navigation, journals.clone());
		assert_eq!(navigation.current(), journals.into());
		assert!(navigation.back());
		assert_eq!(navigation.current(), books.into());
		assert!(!navigation.back());
	}

	#[test]
	fn journal_parent_replaces_direct_entry_and_ignores_another_entity() {
		let detail = JournalDetail {
			entity_id: "studio".into(),
			journal_id: "draft-1".into(),
		};
		let parent = Journals {
			entity_id: detail.entity_id.clone(),
		};
		let direct = Navigation::new(detail.clone());
		return_to(&direct, parent.clone());
		assert_eq!(direct.current(), parent.clone().into());
		assert!(!direct.back());

		let other = Journals {
			entity_id: "household".into(),
		};
		let navigation = Navigation::new(other.clone());
		navigation.navigate(detail);
		return_to(&navigation, parent.clone());
		assert_eq!(navigation.current(), parent.into());
		assert!(navigation.back());
		assert_eq!(navigation.current(), other.into());
	}
}
