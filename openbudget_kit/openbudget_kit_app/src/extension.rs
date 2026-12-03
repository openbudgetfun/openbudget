//! The popup uses the same routes and session flow as the app.

use leptoskit::extension::Surface;
use leptoskit::prelude::Element;
use leptoskit::remember::ScreenState;
use leptoskit_router::Routable;

use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::session;

pub fn main(surface: Surface) -> impl Fn() -> Element + Send + Sync + 'static {
	#[cfg(target_arch = "wasm32")]
	crate::theme::install_budget_chrome_css();
	#[cfg(target_arch = "wasm32")]
	crate::services::appearance::restore();
	let route = Route::parse(surface.route()).unwrap_or(Route::Home);
	let navigation = Navigation::new(route);
	let session = session::create();
	let state = ScreenState::new();
	move || {
		state.provide();
		session::install(session.clone());
		state.build(|| crate::navigation::render(&navigation))
	}
}
