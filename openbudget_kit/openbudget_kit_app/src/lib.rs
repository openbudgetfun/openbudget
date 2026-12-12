//! One application shared by the browser, server, and native runners.

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
mod commands;
pub mod components;
mod documents;
mod journal_editor;
mod invoices;
mod navigation;
mod receipt_entry;
pub mod routes;
pub mod services;
pub mod theme;
#[cfg(all(not(target_arch = "wasm32"), feature = "ssr"))]
pub mod web_security;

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
mod imagine_tests;
#[cfg(test)]
mod invoice_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod join_tests;
#[cfg(test)]
mod recurring_tests;
#[cfg(test)]
mod reflect_tests;
#[cfg(test)]
mod settings_tests;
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

#[cfg(feature = "extension")]
mod extension;

#[cfg(feature = "extension")]
leptoskit::extension::entry!(main: extension::main);

/// Creates a portable, independently owned app for headless hosts.
/// Reuse the returned renderer for every frame of the same application.
pub fn screen() -> impl Fn() -> leptoskit::prelude::Element {
	let owner = leptoskit::reactive::owner::Owner::new();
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

/// Configures document `<head>` metadata and renders the application tree for SSR.
#[cfg(feature = "web")]
pub fn ssr_document() -> leptoskit::web::HtmlNode {
	use leptoskit::web::MetaContext;
	use leptoskit::web::RawHtml;
	use leptoskit::web::html::link;
	use leptoskit::web::html::style;

	if let Some(meta) = MetaContext::current() {
		meta.set_title("OpenBudget");
		meta.set_meta(
			"viewport",
			"width=device-width, initial-scale=1, viewport-fit=cover",
		);
		meta.add_link(
			link()
				.attr("rel", "icon")
				.attr("href", "/assets/mark-small.svg")
				.attr("type", "image/svg+xml"),
		);
		// app.css declares the typefaces as WOFF2 slices. LeptosKit's
		// generated `leptoskit-fonts.css` names the same families with
		// the whole TrueType files, and linking it after app.css would
		// make browsers download those instead.
		meta.add_link(
			link()
				.attr("rel", "stylesheet")
				.attr("href", "/assets/app.css"),
		);
		meta.add_head_node(style().raw_html(RawHtml::trusted(theme::budget_chrome_css())));
	}

	let navigation = {
		#[cfg(target_arch = "wasm32")]
		{
			routes::Navigation::from_browser()
				.unwrap_or_else(|_| routes::Navigation::new(routes::Route::Home))
		}
		#[cfg(not(target_arch = "wasm32"))]
		{
			#[cfg(feature = "ssr")]
			{
				leptoskit_router::ssr::navigation_from_request::<routes::Route>()
					.unwrap_or_else(|_| routes::Navigation::new(routes::Route::Home))
			}
			#[cfg(not(feature = "ssr"))]
			{
				routes::Navigation::new(routes::Route::Home)
			}
		}
	};

	let session = services::session::create(cfg!(any(target_arch = "wasm32", feature = "ssr")));
	leptoskit::web::screen(move || {
		services::session::install(session.clone());
		crate::navigation::render(&navigation)
	})
}

/// Builds the browser client root closure shared by hydration and CSR mounts.
#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
fn browser_app() -> impl Fn() -> leptoskit::prelude::Element + Send + Sync + 'static {
	let listeners = leptoskit::reactive::Owner::new_root(None);
	let wide = listeners.with(navigation::WideViewport::watch);
	let navigation = routes::Navigation::from_browser()
		.unwrap_or_else(|_| routes::Navigation::new(routes::Route::Home));
	let session = services::session::create(true);
	if let Ok(session) = &session {
		listeners.with(|| session.watch_sign_out(navigation.clone()));
		let session = session.clone();
		let navigation = navigation.clone();
		services::tasks::spawn(navigation::restore_session(session, navigation));
	}
	move || {
		let _keep = &listeners;
		if leptoskit::reactive::use_context::<navigation::WideViewport>().is_none() {
			leptoskit::reactive::provide_context(wide.clone());
		}
		services::session::install(session.clone());
		crate::navigation::render(&navigation)
	}
}

/// Hydrates server markup when the document's hydration script calls it.
#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
	leptoskit::reactive::Executor::init_wasm_bindgen();
	services::appearance::restore();
	#[cfg(feature = "devtools")]
	leptoskit::devtools::install(env!("CARGO_PKG_NAME"));
	leptoskit::web::hydrate_element_body(browser_app()).forget();
	navigation::load_screens();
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
	leptoskit::reactive::Executor::init_wasm_bindgen();
	theme::install_budget_chrome_css();
	services::appearance::restore();
	#[cfg(feature = "devtools")]
	leptoskit::devtools::install(env!("CARGO_PKG_NAME"));
	leptoskit::web::mount_element_to_body(browser_app()).forget();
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
