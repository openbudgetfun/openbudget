//! Shared policies for the generated router's entry and return paths.

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
use std::cell::RefCell;
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
use std::rc::Rc;

use leptoskit::native::reactive::Show;
use leptoskit::prelude::*;
#[cfg(not(any(
	all(target_arch = "wasm32", feature = "hydrate"),
	all(feature = "ssr", not(target_arch = "wasm32"), not(test))
)))]
use leptoskit_router::Render;
use leptoskit_router::Routable;
use leptoskit_router::RouteUrl;

use crate::components::entry_form::SignIn;
use crate::components::widths;
use crate::routes::Dashboards;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::routes::layout;
use crate::routes::login;
use crate::services::session;

/// The browser window's band: which of the width model's thresholds it has
/// passed, and whether it is shorter than [`widths::SHORT`]. Only a change of
/// band re-renders, not every resized pixel.
#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
#[derive(Clone)]
pub(crate) struct WideViewport(leptoskit::reactive::ArcRwSignal<(bool, bool, bool, bool, bool)>);

#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
impl WideViewport {
	pub(crate) fn watch() -> Self {
		let band = || {
			let window = web_sys::window();
			let width = window
				.as_ref()
				.and_then(|window| window.inner_width().ok())
				.and_then(|width| width.as_f64())
				.unwrap_or_default();
			let height = window
				.as_ref()
				.and_then(|window| window.inner_height().ok())
				.and_then(|height| height.as_f64());
			(
				width >= widths::FULL_SIDEBAR,
				widths::docks(width),
				width >= widths::TABLE,
				width < widths::PHONE,
				height.is_some_and(|height| height < widths::SHORT),
			)
		};
		let state = leptoskit::reactive::ArcRwSignal::new(band());
		let signal = state.clone();
		leptoskit::web::window_event_listener("resize", move |_| {
			let next = band();
			if signal.get_untracked() != next {
				signal.set(next);
			}
		});
		Self(state)
	}
}

/// An attached `window` DOM event listener that detaches itself on drop.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) struct WindowListener {
	event_type: &'static str,
	listener: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>,
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
impl WindowListener {
	pub(crate) fn new(
		event_type: &'static str,
		handler: impl FnMut(web_sys::Event) + 'static,
	) -> Self {
		use wasm_bindgen::JsCast as _;

		let listener = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(handler);
		if let Some(window) = web_sys::window() {
			let _ = window.add_event_listener_with_callback(
				event_type,
				listener.as_ref().unchecked_ref(),
			);
		}
		Self {
			event_type,
			listener,
		}
	}

	pub(crate) fn remove(self) {
		drop(self);
	}
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
impl Drop for WindowListener {
	fn drop(&mut self) {
		use wasm_bindgen::JsCast as _;

		if let Some(window) = web_sys::window() {
			let _ = window.remove_event_listener_with_callback(
				self.event_type,
				self.listener.as_ref().unchecked_ref(),
			);
		}
	}
}

#[cfg(test)]
thread_local! {
	/// The window width a test renders at.
	pub(crate) static TEST_WIDTH: std::cell::Cell<f32> = const { std::cell::Cell::new(390.0) };
	/// The window height a test renders at.
	pub(crate) static TEST_HEIGHT: std::cell::Cell<f32> = const { std::cell::Cell::new(844.0) };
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

/// The window's width in points on a native host. A browser has none to give:
/// its pages are laid out by the stylesheet.
pub(crate) fn native_width() -> Option<f64> {
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	{
		None
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
	{
		window_width()
	}
}

/// The window's height in points, where the host reports one.
#[cfg(not(all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
fn window_height() -> Option<f64> {
	#[cfg(test)]
	{
		Some(f64::from(TEST_HEIGHT.get()))
	}
	#[cfg(all(
		not(test),
		target_arch = "wasm32",
		feature = "native",
		not(feature = "web")
	))]
	{
		leptoskit::guest::viewport().map(|(_, height)| f64::from(height))
	}
	#[cfg(all(
		not(test),
		not(all(target_arch = "wasm32", feature = "native", not(feature = "web")))
	))]
	{
		None
	}
}

/// Whether the window is too short for a page to keep a bar fixed above
/// what scrolls: below [`widths::SHORT`] points the bar scrolls away too.
pub(crate) fn short_height() -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	{
		leptoskit::reactive::use_context::<WideViewport>().is_some_and(|band| band.0.get().4)
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web", not(feature = "extension"))))]
	{
		window_height().is_some_and(|height| height < widths::SHORT)
	}
}

/// Only the full sidebar needs an account list before Accounts is visited.
pub(crate) fn full_sidebar_width() -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	{
		leptoskit::reactive::use_context::<WideViewport>().is_some_and(|width| width.0.get().0)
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
		leptoskit::reactive::use_context::<WideViewport>().is_some_and(|width| width.0.get().2)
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
		leptoskit::reactive::use_context::<WideViewport>().is_some_and(|width| width.0.get().3)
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
		leptoskit::reactive::use_context::<WideViewport>().is_some_and(|width| width.0.get().1)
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
	crate::services::display::restore().await;
	session
		.restore(|outcome| {
			async move {
				if matches!(
					outcome,
					session::Restoration::Rejected | session::Restoration::Unreachable
				) && navigation.current() == Route::Home
				{
					navigation.replace(crate::routes::Login);
				}
			}
		})
		.await;
}

/// Keeps a matched entity link in place while an unauthenticated reader signs in.
pub(crate) fn render(navigation: &Navigation) -> Element {
	#[cfg(all(
		target_arch = "wasm32",
		any(feature = "ios", feature = "android"),
		not(feature = "web")
	))]
	if !waits_for_sign_in(navigation) {
		crate::services::splash::finish();
	}
	if let Some(notes) = crate::services::display::watch() {
		return notes;
	}
	crate::components::number_field::watch();
	let hidden = crate::services::display::get().money.hidden;
	// Every other screen stays usable with its figures masked below. A
	// saved view exists only to show figures, drawn by the server inside a
	// sandboxed frame the masking cannot reach, so it waits instead.
	if hidden && matches!(navigation.current(), Route::SavedView(_)) {
		use openbudget_messages::Messages;
		return View()
			.class("h-screen items-center justify-center gap-4")
			.child(Text(openbudget_messages::En.prefs_locked()))
			.child(crate::services::display::toggle())
			.child(crate::components::calm::back(
				navigation,
				openbudget_messages::En.prefs_budgets(),
				crate::routes::Budgets::new(),
			));
	}
	let mut screen = render_route(navigation);
	if hidden && !entry(&navigation.current()) {
		crate::services::display::mask_amounts(&mut screen);
	}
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
		.class("h-screen w-screen items-center justify-center gap-4 px-6")
		.class(crate::theme::BG_PAPER)
		.child(crate::components::nest::brand_mark("size-20"))
		.child(
			Text("Opening OpenBudget…")
				.class(crate::theme::TEXT_INK_3)
				.role(leptoskit::native::Role::Status),
		)
}

/// The route's screen, or the status to show until it can be drawn.
fn page(route: &Route, navigation: &Navigation) -> Result<Element, Element> {
	#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
	{
		later::page(route, navigation)
	}
	// SSR renders only signed-out entry screens (`shell()` initializes a
	// restoring, signed-out session, so authenticated routes always display
	// `opening()` until hydration). Keeping `Route::render` out of the server
	// binary avoids linking ~33 client-only post-sign-in screens and their
	// transitive dependencies (wallet, scan, intake, etc.) into `openbudget_kit`.
	#[cfg(all(feature = "ssr", not(target_arch = "wasm32"), not(test)))]
	{
		let entry_frame = |page: Element| Ok(layout::Layout(Fragment::new().with(page)));
		match route {
			Route::Home => entry_frame(crate::routes::index::signed_out_page(navigation)),
			Route::Login => entry_frame(login::Page(navigation)),
			Route::Register => entry_frame(crate::routes::register::Page(navigation)),
			Route::ResetPassword => entry_frame(crate::routes::reset_password::Page(navigation)),
			Route::NotFound(_) => entry_frame(crate::routes::not_found::Page(navigation)),
			_ => Err(opening()),
		}
	}
	#[cfg(not(any(
		all(target_arch = "wasm32", feature = "hydrate"),
		all(feature = "ssr", not(target_arch = "wasm32"), not(test))
	)))]
	{
		let signed_out_entry =
			entry(route) && !session::current().is_some_and(|session| session.is_signed_in());
		#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "macos")))]
		if !signed_out_entry {
			crate::components::intake::install(navigation);
		}
		let screen = route.render(navigation);
		if signed_out_entry {
			return Ok(screen);
		}
		Ok(match session::current() {
			Some(session) => {
				screen.children(crate::components::intake::overlay(&session, navigation))
			}
			None => screen,
		})
	}
}

/// Downloads the core post-sign-in chunk, kept apart from the entry screens.
#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
pub(crate) fn load_screens() {
	later::load_core();
}

/// Preloads only the chunk needed for `route` (or the core chunk when a saved
/// sign-in cookie is present). Signed-out visitors on entry routes download
/// zero post-sign-in chunks.
#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
pub(crate) fn preload_if_needed(route: &Route) {
	if let Some(chunk) = later::chunk_for_non_entry(route) {
		later::load(chunk);
	} else if session::hint::present() {
		later::load_core();
	}
}

/// The browser downloads the screens behind sign-in in six feature-group chunks
/// on demand, after the entry screens are up and working, so a visitor can sign
/// in without waiting for code they cannot see yet. The entry screens must
/// never call the generated router's `render`, which names every screen
/// and would keep them all in the first download.
#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
mod later {
	use futures::FutureExt as _;
	use leptoskit::reactive::ArcRwSignal;
	use leptoskit::reactive::UpdateUntracked as _;
	use leptoskit::split::SplitLoaderError;

	use super::*;
	use crate::components::sketch::SketchButton;
	use crate::routes::banks;
	use crate::routes::budgets;
	use crate::routes::connect;
	use crate::routes::entities;
	use crate::routes::index;
	use crate::routes::join;
	use crate::routes::not_found;
	use crate::routes::notifications;
	use crate::routes::register;
	use crate::routes::reset_password;
	use crate::routes::views;

	#[derive(Clone, Copy, PartialEq, Eq)]
	enum Load {
		Idle,
		Pending,
		Done,
		Failed,
	}

	#[derive(Clone, Copy, PartialEq, Eq)]
	pub(super) enum Chunk {
		Core = 0,
		Reflect = 1,
		Books = 2,
		Assistant = 3,
		Tax = 4,
		More = 5,
	}

	impl Chunk {
		const COUNT: usize = 6;

		const fn index(self) -> usize {
			self as usize
		}

		fn for_route(route: &Route) -> Option<Self> {
			match route {
				Route::Login
				| Route::Register
				| Route::ResetPassword
				| Route::NotFound(_) => None,
				Route::Home
				| Route::Budgets(_)
				| Route::Plan(_)
				| Route::Accounts(_)
				| Route::Import(_)
				| Route::Spending(_)
				| Route::Transfer(_)
				| Route::Create(_)
				| Route::Connect(_)
				| Route::Join(_)
				| Route::ConnectMonzo(_)
				| Route::ConnectToken
				| Route::SavedView(_) => Some(Self::Core),
				Route::Reflect(_) => Some(Self::Reflect),
				Route::Books(_)
				| Route::Journals(_)
				| Route::JournalNew(_)
				| Route::JournalBank(_)
				| Route::JournalManual(_)
				| Route::JournalReceipt(_)
				| Route::JournalDetail(_)
				| Route::JournalEdit(_)
				| Route::Receipts(_)
				| Route::Invoices(_) => Some(Self::Books),
				// They draw the documents an AI writes, as the guide does.
				Route::Assistant(_)
				| Route::Dashboards(_)
				| Route::Widget(_)
				| Route::Gallery(_) => Some(Self::Assistant),
				Route::Tax(_) | Route::TaxProfile(_) => Some(Self::Tax),
				Route::More(_)
				| Route::YourAi(_)
				| Route::Recurring(_)
				| Route::RecurringCalendar(_)
				| Route::Goals(_)
				| Route::Imagine(_)
				| Route::WhatIf(_)
				| Route::CutSpending(_)
				| Route::FinesAndFees(_)
				| Route::Payees(_)
				| Route::Plans(_)
				| Route::Rules(_)
				| Route::Post(_)
				| Route::AppImport(_)
				| Route::InboxReceipts(_)
				| Route::AccountSettings(_)
				| Route::DeleteAccount(_)
				| Route::Notifications(_)
				| Route::Inbox(_) => Some(Self::More),
			}
		}
	}

	thread_local! {
		static LOADS: [ArcRwSignal<Load>; Chunk::COUNT] =
			std::array::from_fn(|_| ArcRwSignal::new(Load::Idle));
	}

	fn state(chunk: Chunk) -> ArcRwSignal<Load> {
		LOADS.with(|loads| loads[chunk.index()].clone())
	}

	/// Returns the chunk to preload for non-entry routes (`Home` is excluded
	/// because signed-out `/` renders in the entry chunk).
	pub(super) fn chunk_for_non_entry(route: &Route) -> Option<Chunk> {
		if entry(route) {
			return None;
		}
		Chunk::for_route(route)
	}

	/// Wraps a rendered screen in the root frame and attaches the file door
	/// inside the lazy chunks so logged-out entry screens never link intake,
	/// receipt scanning, or wallet code.
	fn root_frame(navigation: &Navigation, view: Element) -> Element {
		#[cfg(any(feature = "web", feature = "macos"))]
		crate::components::intake::install(navigation);
		let screen = layout::Layout(Fragment::new().with(view));
		match session::current() {
			Some(session) => {
				screen.children(crate::components::intake::overlay(&session, navigation))
			}
			None => screen,
		}
	}

	fn budget_frame(route: &Route, navigation: &Navigation, view: Element) -> Element {
		let wrapped = budgets::entity_id::layout::Layout(
			route,
			navigation,
			Fragment::new().with(view),
		);
		root_frame(navigation, wrapped)
	}

	#[leptoskit::lazy(core_screens, preload = __preload_core)]
	fn core_screens(
		route: Route,
		navigation: Navigation,
		inner: Option<Element>,
	) -> Result<Element, SplitLoaderError> {
		if let Some(view) = inner {
			return Ok(match route {
				// A screen of the person's own, outside any budget.
				Route::Inbox(_) => root_frame(&navigation, view),
				_ => budget_frame(&route, &navigation, view),
			});
		}
		let screen = match &route {
			Route::Home => root_frame(&navigation, index::Page(&navigation)),
			Route::Budgets(_) => root_frame(&navigation, budgets::index::Page(&navigation)),
			Route::Connect(_) => root_frame(&navigation, connect::Page(&navigation)),
			Route::Join(_) => root_frame(&navigation, join::Page(&navigation)),
			Route::ConnectMonzo(inner) => {
				root_frame(&navigation, banks::monzo::Page(inner, &navigation))
			}
			Route::ConnectToken => root_frame(&navigation, banks::token::Page(&navigation)),
			Route::Create(inner) => {
				root_frame(&navigation, entities::create::Page(inner, &navigation))
			}
			Route::SavedView(_) => root_frame(&navigation, views::view_id::Page(&navigation)),
			Route::Plan(inner) => budget_frame(
				&route,
				&navigation,
				budgets::entity_id::plan::Page(inner, &navigation),
			),
			Route::Accounts(inner) => budget_frame(
				&route,
				&navigation,
				budgets::entity_id::accounts::Page(inner, &navigation),
			),
			Route::Import(inner) => budget_frame(
				&route,
				&navigation,
				budgets::entity_id::import::Page(inner, &navigation),
			),
			Route::Spending(inner) => budget_frame(
				&route,
				&navigation,
				budgets::entity_id::spending::Page(inner, &navigation),
			),
			Route::Transfer(inner) => budget_frame(
				&route,
				&navigation,
				budgets::entity_id::transfer::Page(inner, &navigation),
			),
			_ => opening(),
		};
		Ok(screen)
	}

	#[leptoskit::lazy(reflect_screens, preload = __preload_reflect)]
	fn reflect_screens(route: Route, navigation: Navigation) -> Result<Element, SplitLoaderError> {
		let screen = match &route {
			Route::Reflect(inner) => budgets::entity_id::reflect::Page(inner, &navigation),
			_ => opening(),
		};
		Ok(screen)
	}

	#[leptoskit::lazy(books_screens, preload = __preload_books)]
	fn books_screens(route: Route, navigation: Navigation) -> Result<Element, SplitLoaderError> {
		let screen = match &route {
			Route::Books(inner) => budgets::entity_id::books::index::Page(inner, &navigation),
			Route::Journals(inner) => {
				budgets::entity_id::books::journals::index::Page(inner, &navigation)
			}
			Route::JournalNew(inner) => {
				budgets::entity_id::books::journals::new::index::Page(inner, &navigation)
			}
			Route::JournalBank(inner) => {
				budgets::entity_id::books::journals::new::bank::Page(inner, &navigation)
			}
			Route::JournalManual(inner) => {
				budgets::entity_id::books::journals::new::manual::Page(inner, &navigation)
			}
			Route::JournalReceipt(inner) => {
				budgets::entity_id::books::journals::new::receipt::Page(inner, &navigation)
			}
			Route::JournalDetail(inner) => {
				budgets::entity_id::books::journals::journal_id::index::Page(inner, &navigation)
			}
			Route::JournalEdit(inner) => {
				budgets::entity_id::books::journals::journal_id::edit::Page(inner, &navigation)
			}
			Route::Receipts(inner) => budgets::entity_id::books::receipts::Page(inner, &navigation),
			Route::Invoices(inner) => {
				budgets::entity_id::more::invoices::Page(inner, &navigation)
			}
			_ => opening(),
		};
		Ok(screen)
	}

	#[leptoskit::lazy(assistant_screens, preload = __preload_assistant)]
	fn assistant_screens(
		route: Route,
		navigation: Navigation,
	) -> Result<Element, SplitLoaderError> {
		let screen = match &route {
			Route::Assistant(inner) => budgets::entity_id::assistant::Page(inner, &navigation),
			Route::Dashboards(inner) => {
				budgets::entity_id::more::dashboards::Page(inner, &navigation)
			}
			Route::Widget(inner) => budgets::entity_id::more::widget::Page(inner, &navigation),
			Route::Gallery(inner) => budgets::entity_id::more::gallery::Page(inner, &navigation),
			_ => opening(),
		};
		Ok(screen)
	}

	#[leptoskit::lazy(tax_screens, preload = __preload_tax)]
	fn tax_screens(route: Route, navigation: Navigation) -> Result<Element, SplitLoaderError> {
		let screen = match &route {
			Route::Tax(inner) => budgets::entity_id::tax::index::Page(inner, &navigation),
			Route::TaxProfile(inner) => budgets::entity_id::tax::profile::Page(inner, &navigation),
			_ => opening(),
		};
		Ok(screen)
	}

	#[leptoskit::lazy(more_screens, preload = __preload_more)]
	fn more_screens(route: Route, navigation: Navigation) -> Result<Element, SplitLoaderError> {
		let screen = match &route {
			Route::More(inner) => budgets::entity_id::more::index::Page(inner, &navigation),
			Route::YourAi(inner) => budgets::entity_id::your_ai::Page(inner, &navigation),
			Route::Recurring(inner) => {
				budgets::entity_id::more::recurring::index::Page(inner, &navigation)
			}
			Route::RecurringCalendar(inner) => {
				budgets::entity_id::more::recurring::calendar::Page(inner, &navigation)
			}
			Route::Goals(inner) => budgets::entity_id::more::goals::Page(inner, &navigation),
			Route::Imagine(inner) => budgets::entity_id::more::imagine::Page(inner, &navigation),
			Route::WhatIf(inner) => budgets::entity_id::more::what_if::Page(inner, &navigation),
			Route::CutSpending(inner) => {
				budgets::entity_id::more::cut_spending::Page(inner, &navigation)
			}
			Route::FinesAndFees(inner) => budgets::entity_id::more::fines::Page(inner, &navigation),
			Route::Payees(inner) => budgets::entity_id::more::payees::Page(inner, &navigation),
			Route::Plans(inner) => budgets::entity_id::more::plans::Page(inner, &navigation),

			Route::AccountSettings(inner) => {
				budgets::entity_id::more::account::Page(inner, &navigation)
			}
			Route::DeleteAccount(inner) => {
				budgets::entity_id::more::delete_account::Page(inner, &navigation)
			}
			Route::Notifications(inner) => {
				budgets::entity_id::more::notifications::Page(inner, &navigation)
			}
			Route::Inbox(inner) => notifications::Page(inner, &navigation),
			Route::Rules(inner) => budgets::entity_id::more::rules::Page(inner, &navigation),
			Route::Post(inner) => budgets::entity_id::post::Page(inner, &navigation),
			Route::AppImport(inner) => budgets::entity_id::more::import::Page(inner, &navigation),
			Route::InboxReceipts(inner) => {
				budgets::entity_id::more::receipts::Page(inner, &navigation)
			}
			_ => opening(),
		};
		Ok(screen)
	}

	/// Downloads `chunk`. A page left open across a release asks for files the
	/// server no longer has, so when a second try fails too, although the
	/// browser is online, the page opens again with the files of the release.
	fn spawn_preload(chunk: Chunk, state: ArcRwSignal<Load>, again: bool) {
		crate::services::tasks::spawn(async move {
			let loaded = match chunk {
				Chunk::Core => __preload_core().await.is_ok(),
				Chunk::Reflect => __preload_reflect().await.is_ok(),
				Chunk::Books => __preload_books().await.is_ok(),
				Chunk::Assistant => __preload_assistant().await.is_ok(),
				Chunk::Tax => __preload_tax().await.is_ok(),
				Chunk::More => __preload_more().await.is_ok(),
			};
			state.set(if loaded { Load::Done } else { Load::Failed });
			if !loaded
				&& again
				&& let Some(window) = web_sys::window()
				&& window.navigator().on_line()
			{
				let _ = window.location().reload();
			}
		});
	}

	fn load_single(chunk: Chunk) {
		let state = state(chunk);
		if !state.with_untracked(|current| *current == Load::Idle) {
			return;
		}
		state.update_untracked(|current| *current = Load::Pending);
		spawn_preload(chunk, state, false);
	}

	/// Starts downloading `chunk` (and `Chunk::Core` for the shared budget frame)
	/// if not started yet. A load in flight is never dropped.
	pub(super) fn load(chunk: Chunk) {
		load_single(Chunk::Core);
		if chunk != Chunk::Core {
			load_single(chunk);
		}
	}

	pub(super) fn load_core() {
		load_single(Chunk::Core);
	}

	fn retry_single(chunk: Chunk) {
		let state = state(chunk);
		if state.with_untracked(|current| *current != Load::Failed) {
			return;
		}
		state.set(Load::Pending);
		spawn_preload(chunk, state, true);
	}

	fn retry(chunk: Chunk) {
		retry_single(Chunk::Core);
		if chunk != Chunk::Core {
			retry_single(chunk);
		}
	}

	fn invoke(chunk: Chunk, route: Route, navigation: Navigation) -> Result<Element, Element> {
		if chunk == Chunk::Core {
			return core_screens(route, navigation, None)
				.now_or_never()
				.and_then(Result::ok)
				.ok_or_else(opening);
		}
		let inner = match chunk {
			Chunk::Core => unreachable!(),
			Chunk::Reflect => reflect_screens(route.clone(), navigation.clone()).now_or_never(),
			Chunk::Books => books_screens(route.clone(), navigation.clone()).now_or_never(),
			Chunk::Assistant => assistant_screens(route.clone(), navigation.clone()).now_or_never(),
			Chunk::Tax => tax_screens(route.clone(), navigation.clone()).now_or_never(),
			Chunk::More => more_screens(route.clone(), navigation.clone()).now_or_never(),
		}
		.and_then(Result::ok)
		.ok_or_else(opening)?;
		core_screens(route, navigation, Some(inner))
			.now_or_never()
			.and_then(Result::ok)
			.ok_or_else(opening)
	}

	pub(super) fn page(route: &Route, navigation: &Navigation) -> Result<Element, Element> {
		let entry_frame = |page: Element| Ok(layout::Layout(Fragment::new().with(page)));
		match route {
			Route::Home if !session::current().is_some_and(|session| session.is_signed_in()) => {
				return entry_frame(index::signed_out_page(navigation));
			}
			Route::Login => return entry_frame(login::Page(navigation)),
			Route::Register => return entry_frame(register::Page(navigation)),
			Route::ResetPassword => return entry_frame(reset_password::Page(navigation)),
			Route::NotFound(_) => return entry_frame(not_found::Page(navigation)),
			_ => {}
		}
		let Some(chunk) = Chunk::for_route(route) else {
			return Err(opening());
		};
		let core_status = state(Chunk::Core).get();
		let chunk_status = if chunk == Chunk::Core {
			core_status
		} else {
			state(chunk).get()
		};
		if core_status == Load::Idle || chunk_status == Load::Idle {
			load(chunk);
			return Err(opening());
		}
		if core_status == Load::Failed || chunk_status == Load::Failed {
			return Err(View()
				.class("h-screen w-screen items-center justify-center gap-4")
				.child(
					Text("OpenBudget could not finish loading. Check your connection.")
						.role(leptoskit::native::Role::Status),
				)
				.child(SketchButton("Try again").on_press(move || retry(chunk))));
		}
		if core_status == Load::Done && chunk_status == Load::Done {
			// Both chunks are loaded and answer synchronously, so the screen draws now.
			return invoke(chunk, route.clone(), navigation.clone());
		}
		Err(opening())
	}
}

/// While a saved sign-in is restored, a screen that needs one waits. A
/// browser that holds none draws the entry screens straight away, and so
/// does the server, which sends them drawn instead of a status that stays
/// up until the whole client has downloaded.
fn waits_for_sign_in(navigation: &Navigation) -> bool {
	session::current().is_some_and(|session| session.restoring())
		&& (session::hint::present() || !entry(&navigation.current()))
}

fn render_route(navigation: &Navigation) -> Element {
	if waits_for_sign_in(navigation) {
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

	let screen = match page(&route, navigation) {
		Ok(screen) => screen,
		Err(status) => return status,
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

	if came_from(navigation).as_ref() != Some(&parent) || !navigation.back() {
		navigation.replace(parent);
	}
}

/// The dashboard this screen was opened from, whichever is open there, or the
/// budget's first one.
pub(crate) fn dashboards_left(navigation: &Navigation, entity_id: &str) -> Dashboards {
	match came_from(navigation) {
		Some(Route::Dashboards(from)) if from.entity_id == entity_id => from,
		_ => Dashboards::new(entity_id),
	}
}

/// The screen this one was opened from, as far as the app or the browser
/// remembers it.
fn came_from(navigation: &Navigation) -> Option<Route> {
	let previous = navigation.previous();
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	let previous = previous.or_else(browser_previous);
	previous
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

	/// Only the browser's build draws screens from these downloads, so a
	/// screen one of them forgets would stay on "Opening OpenBudget…" there
	/// and pass every other test.
	#[test]
	fn every_download_draws_each_screen_it_holds() {
		let source = include_str!("navigation.rs");
		let between = |from: &str, to: &str| {
			let rest = source.split_once(from).unwrap_or_else(|| panic!("{from}")).1;
			rest.split_once(to).unwrap_or_else(|| panic!("{to}")).0
		};
		let screens = |text: &str| {
			text.split("Route::")
				.skip(1)
				.map(|name| {
					name.chars()
						.take_while(char::is_ascii_alphanumeric)
						.collect::<String>()
				})
				.collect::<Vec<_>>()
		};
		let mut held = 0;
		let mut waiting = String::new();
		for arm in between("fn for_route(", "\n\t}\n").split_inclusive("=>") {
			// What an arm answers with comes before the next arm's screens.
			let (answer, next) = arm.split_once(',').unwrap_or(("", arm));
			if let Some(chunk) = answer.trim().strip_prefix("Some(Self::") {
				let chunk = chunk.trim_end_matches(')').to_lowercase();
				let drawn = screens(between(
					&format!("fn {chunk}_screens("),
					"_ => opening()",
				));
				for screen in screens(&waiting) {
					held += 1;
					assert!(
						drawn.contains(&screen),
						"{chunk}_screens never draws {screen}"
					);
				}
			}
			next.clone_into(&mut waiting);
		}
		assert!(held > 30, "only {held} screens were read");
	}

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
