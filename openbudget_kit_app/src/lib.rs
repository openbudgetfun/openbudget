//! One application shared by the browser, server, and native runners.

mod admission;
#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
mod commands;
pub mod components;
mod documents;
mod journal_editor;
mod invoices;
mod navigation;
mod projects;
mod receipt_entry;
pub mod routes;
pub mod services;
pub mod theme;
#[cfg(feature = "ssr")]
mod web_security;

#[cfg(test)]
mod account_lifecycle_tests;
#[cfg(test)]
mod business_tests;
#[cfg(test)]
mod connect_tests;
#[cfg(test)]
mod entry_tests;
#[cfg(test)]
mod goals_tests;
#[cfg(test)]
mod guide_tests;
#[cfg(test)]
mod guide_parity_tests;
#[cfg(test)]
mod imagine_tests;
#[cfg(test)]
mod invoice_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod hide_amounts_tests;
#[cfg(test)]
mod join_tests;
#[cfg(test)]
mod payees_rules_tests;
#[cfg(test)]
mod plans_tests;
#[cfg(test)]
mod recurring_tests;
#[cfg(test)]
mod reflect_tests;
#[cfg(test)]
mod settings_tests;
#[cfg(test)]
mod spending_cuts_tests;
#[cfg(test)]
mod widgets_tests;
#[cfg(test)]
mod tax_tests;
#[cfg(test)]
mod views_tests;
#[cfg(test)]
mod test_api;
#[cfg(test)]
mod wallet_tests;
#[cfg(test)]
mod what_if_tests;
#[cfg(test)]
mod your_ai_tests;

#[cfg(feature = "extension")]
mod extension;

#[cfg(feature = "extension")]
leptoskit::extension::entry!(main: extension::main);

/// The release this build is, from `[app].version` in leptoskit.toml. This
/// crate's own version never moves.
pub(crate) const VERSION: &str = env!("OPENBUDGET_VERSION");

struct Fnv1a(u64);

impl std::hash::Hasher for Fnv1a {
	#[inline]
	fn finish(&self) -> u64 {
		self.0
	}

	#[inline(never)]
	fn write(&mut self, bytes: &[u8]) {
		for &b in bytes {
			self.0 ^= u64::from(b);
			self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
		}
	}
}

/// Type-erased wrapper around [`leptoskit::prelude::remember_keyed`] that hashes
/// heterogeneous key tuples into a single `u64` and erases the initializer
/// closure type `F` so `ScreenState::signal` is monomorphized once per value
/// type `T` instead of once per `(K, T, F)` call site.
#[track_caller]
#[inline]
pub(crate) fn remember_keyed<K, T>(
	key: &K,
	init: impl FnOnce() -> T,
) -> leptoskit::reactive::RwSignal<T>
where
	K: std::hash::Hash + ?Sized,
	T: Send + Sync + 'static,
{
	use std::hash::Hasher as _;

	let mut hasher = Fnv1a(0xcbf2_9ce4_8422_2325);
	key.hash(&mut hasher);
	let hashed = hasher.finish();
	let mut init = Some(init);
	remember_keyed_hashed(hashed, &mut || {
		init.take().expect("remember_keyed initializer runs once")()
	})
}

#[track_caller]
#[inline(never)]
fn remember_keyed_hashed<T>(
	key: u64,
	init: &mut dyn FnMut() -> T,
) -> leptoskit::reactive::RwSignal<T>
where
	T: Send + Sync + 'static,
{
	leptoskit::prelude::remember_keyed(&key, || init())
}

/// Creates a portable, independently owned app for headless hosts.
/// Reuse the returned renderer for every frame of the same application.
pub fn screen() -> impl Fn() -> leptoskit::prelude::Element {
	let owner = leptoskit::reactive::Owner::new();
	let state = owner.with(leptoskit::remember::ScreenState::new);
	let navigation = routes::Navigation::new(routes::Route::Home);
	let session = services::session::create(false);
	move || {
		owner.with(|| {
			state.provide();
			services::session::install(session.clone());
			state.build(|| navigation::render(&navigation))
		})
	}
}

/// Per-request Content-Security-Policy nonce provided in reactive context during SSR.
#[cfg(feature = "ssr")]
#[derive(Clone)]
pub struct CspNonce(pub String);

/// The built client's version, provided by the server so the page's head links
/// files a browser may keep for good. Without one the plain links serve.
#[cfg(feature = "ssr")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageAssets {
	pub version: Option<String>,
}

#[cfg(feature = "ssr")]
impl PageAssets {
	fn link(&self, path: &str) -> String {
		match &self.version {
			Some(version) => format!("{path}?v={version}"),
			None => path.to_owned(),
		}
	}
}

/// Builds the persistent browser owner, viewport watcher, router, and session
/// once, returning the router and reactive root screen closure for hydration or
/// CSR mount.
#[cfg(all(
	target_arch = "wasm32",
	any(feature = "hydrate", all(feature = "web", not(feature = "extension")))
))]
fn browser_app() -> (
	routes::Navigation,
	impl Fn() -> leptoskit::prelude::Element + Send + Sync + 'static,
) {
	leptoskit::reactive::Executor::init_wasm_bindgen();
	let owner = leptoskit::reactive::Owner::new_root(None);
	let (state, navigation, session) = owner.with(|| {
		let state = leptoskit::remember::ScreenState::new();
		state.provide();
		#[cfg(not(feature = "extension"))]
		leptoskit::reactive::provide_context(navigation::WideViewport::watch());
		let navigation = routes::Navigation::from_browser()
			.unwrap_or_else(|_| routes::Navigation::new(routes::Route::Home));
		let session = services::session::create(true);
		services::session::install(session.clone());
		#[cfg(not(feature = "extension"))]
		if let Ok(session) = &session {
			session.setup().open_after_trip();
			session.watch_sign_out(navigation.clone());
			let session = session.clone();
			let navigation = navigation.clone();
			services::tasks::spawn(navigation::restore_session(session, navigation));
		}
		services::foreground::watch();
		(state, navigation, session)
	});
	let initial_navigation = navigation.clone();
	let view = move || {
		owner.with(|| {
			state.provide();
			services::session::install(session.clone());
			state.build(|| crate::navigation::render(&navigation))
		})
	};
	(initial_navigation, view)
}

/// The SSR document body and `<head>` metadata sent by the server.
#[cfg(feature = "ssr")]
pub fn shell() -> leptoskit::web::HtmlNode {
	use leptoskit::web::HtmlNode;
	use leptoskit::web::MetaContext;
	use leptoskit::web::RawHtml;
	use leptoskit::web::html;

	web_security::install();
	let nonce = leptoskit::reactive::use_context::<CspNonce>().map(|nonce| nonce.0);
	let assets = leptoskit::reactive::use_context::<PageAssets>().unwrap_or_default();
	if let Some(meta) = MetaContext::current() {
		meta.set_title("OpenBudget");
		meta.set_meta(
			"viewport",
			"width=device-width, initial-scale=1, viewport-fit=cover",
		);
		meta.add_link(
			html::link()
				.attr("rel", "icon")
				.attr("href", assets.link("/assets/mark-small.svg"))
				.attr("type", "image/svg+xml"),
		);
		meta.add_link(
			html::link()
				.attr("rel", "preload")
				.attr("as", "font")
				.attr("type", "font/woff2")
				.attr("href", "/fonts/SkribbleNoto-Regular.latin.woff2")
				.attr("crossorigin", "anonymous"),
		);
		meta.add_link(
			html::link()
				.attr("rel", "preload")
				.attr("as", "font")
				.attr("type", "font/woff2")
				.attr("href", "/fonts/SkribbleLinearPlayful-Bold.latin.woff2")
				.attr("crossorigin", "anonymous"),
		);
		// app.css declares the typefaces as WOFF2 slices. LeptosKit's
		// generated `leptoskit-fonts.css` names the same families with
		// the whole TrueType files, and linking it after app.css would
		// make browsers download those instead.
		meta.add_link(
			html::link()
				.attr("rel", "stylesheet")
				.attr("href", assets.link("/assets/app.css")),
		);
		meta.add_head_node(
			html::style()
				.attr_opt("nonce", nonce.as_deref())
				.raw_html(RawHtml::trusted(theme::budget_chrome_css())),
		);
	}

	let navigation = {
		#[cfg(not(target_arch = "wasm32"))]
		{
			leptoskit_router::ssr::navigation_from_request::<routes::Route>()
				.unwrap_or_else(|_| routes::Navigation::new(routes::Route::Home))
		}
		#[cfg(target_arch = "wasm32")]
		{
			routes::Navigation::new(routes::Route::Home)
		}
	};
	let state = leptoskit::reactive::use_context::<leptoskit::remember::ScreenState>()
		.unwrap_or_else(|| {
			let state = leptoskit::remember::ScreenState::new();
			state.provide();
			state
		});
	let session = services::session::create(true);
	services::session::install(session);
	HtmlNode::native(state.build(|| navigation::render(&navigation)))
}

/// Hydrates server markup when the document's hydration script calls it.
#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
	services::appearance::restore();
	#[cfg(feature = "devtools")]
	leptoskit::devtools::install(env!("CARGO_PKG_NAME"));
	let (navigation, view) = browser_app();
	leptoskit::web::hydrate_element_body(view).forget();
	navigation::preload_if_needed(&navigation.current());
}

/// Mounts the CSR application when the browser loads its Wasm module.
#[cfg(all(
	target_arch = "wasm32",
	feature = "web",
	not(feature = "hydrate"),
	not(feature = "extension")
))]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
	theme::install_budget_chrome_css();
	services::appearance::restore();
	#[cfg(feature = "devtools")]
	leptoskit::devtools::install(env!("CARGO_PKG_NAME"));
	let (_, view) = browser_app();
	leptoskit::web::mount_element_to_body(view).forget();
}

/// Mounts the same application in the native Wasm runtime.
#[cfg(all(target_arch = "wasm32", feature = "native"))]
#[unsafe(no_mangle)]
pub extern "C" fn leptoskit_main() {
	let navigation = routes::Navigation::new(routes::Route::Home);
	let session = services::session::create(true);
	navigation.bind_system_back();
	if let Ok(session) = &session {
		let session = session.clone();
		let navigation = navigation.clone();
		services::tasks::spawn(navigation::restore_session(session, navigation));
	}
	#[cfg(not(feature = "web"))]
	services::tasks::spawn(commands::listen(navigation.clone(), session.clone().ok()));
	// Links the host was opened with, and each one after.
	#[cfg(not(feature = "web"))]
	services::tasks::spawn(services::deep_link::listen(navigation.clone()));
	services::foreground::watch();
	leptoskit::guest::mount(move || {
		services::session::install(session.clone());
		crate::navigation::render(&navigation)
	});
}

/// Receives the logical window size before first render and on native resize.
#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
#[unsafe(no_mangle)]
pub extern "C" fn leptoskit_viewport(width: f32, height: f32) {
	leptoskit::guest::set_viewport(width, height);
}

/// Android system Back and similar host signals: 1 when the app handled Back,
/// 0 when the host should leave the app.
#[cfg(all(target_arch = "wasm32", feature = "native"))]
#[unsafe(no_mangle)]
pub extern "C" fn leptoskit_system_back() -> i32 {
	if navigation::handle_system_back() {
		return 1;
	}

	match leptoskit_router::dispatch_system_back() {
		leptoskit_router::SystemBack::Consumed => 1,
		leptoskit_router::SystemBack::Propagate => 0,
	}
}

/// Forwards platform-neutral events to the shared tree's handlers.
#[cfg(all(target_arch = "wasm32", feature = "native"))]
#[unsafe(no_mangle)]
pub extern "C" fn leptoskit_event(node: i64, kind: i32, ptr: i32, len: i32) -> i32 {
	leptoskit::guest::dispatch(node, kind, ptr, len)
}

/// Settles the values application state bound, after a turn.
#[cfg(all(target_arch = "wasm32", feature = "native"))]
#[unsafe(no_mangle)]
pub extern "C" fn leptoskit_flush() {
	leptoskit::guest::flush();
}

/// Runs tasks the runtime queued, then settles what they wrote. The host calls
/// this after a plugin reply.
#[cfg(all(target_arch = "wasm32", feature = "native"))]
#[unsafe(no_mangle)]
pub extern "C" fn leptoskit_poll() {
	leptoskit::guest::poll();
}

/// Allocates the native runtime's event payload buffer.
#[cfg(all(target_arch = "wasm32", feature = "native"))]
#[unsafe(no_mangle)]
pub extern "C" fn leptoskit_alloc(len: i32) -> i32 {
	leptoskit::guest::alloc(len)
}

/// Reports the native UI bridge ABI implemented by this app.
#[cfg(all(target_arch = "wasm32", feature = "native"))]
#[unsafe(no_mangle)]
pub extern "C" fn leptoskit_abi_version() -> i32 {
	leptoskit::guest::ABI_VERSION as i32
}
