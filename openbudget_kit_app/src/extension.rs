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
	let session = session::create(cfg!(target_arch = "wasm32"));
	#[cfg(target_arch = "wasm32")]
	if let Ok(session) = &session {
		session.watch_popup_sign_out(navigation.clone());
		let session = session.clone();
		let navigation = navigation.clone();
		crate::services::tasks::spawn(async move {
			crate::services::display::restore().await;
			session
				.restore(|outcome| {
					let session = session.clone();
					async move {
						match outcome {
							session::Restoration::Rejected
							| session::Restoration::Unreachable => {
								navigation.replace(crate::routes::Login)
							}
							session::Restoration::Restored => {
								if let Some(binding) = session.binding()
									&& let Some(path) = session.popup_path(&binding).await
									&& let Some(route) = popup_route(&path)
								{
									navigation.replace(route);
								}
							}
							session::Restoration::Absent => {}
						}
					}
				})
				.await;
		});
	}
	#[cfg(target_arch = "wasm32")]
	let last = std::sync::Mutex::new(None);
	let state = ScreenState::new();
	move || {
		state.provide();
		session::install(session.clone());
		#[cfg(target_arch = "wasm32")]
		if let Ok(session) = &session
			&& !session.restoring()
			&& session.is_signed_in()
			&& let Some(binding) = session.binding()
		{
			let href = navigation.current().href();
			let path = href
				.as_str()
				.split_once('?')
				.map_or(href.as_str(), |(path, _)| path);
			let path = if popup_route(path).is_some() {
				path
			} else {
				"/"
			}
			.to_owned();
			let mut last = last.lock().expect("popup route lock poisoned");
			if last.as_ref() != Some(&(binding.clone(), path.clone())) {
				*last = Some((binding.clone(), path.clone()));
				let session = session.clone();
				crate::services::tasks::spawn(async move {
					session.save_popup_path(binding, path).await
				});
			}
		}
		state.build(|| crate::navigation::render(&navigation))
	}
}

#[cfg(any(test, target_arch = "wasm32"))]
fn popup_route(path: &str) -> Option<Route> {
	if path.len() > 512
		|| !path.starts_with('/')
		|| path.starts_with("//")
		|| path.contains(['?', '#', '\\'])
		|| path.chars().any(char::is_control)
	{
		return None;
	}
	let route = Route::parse(path).ok()?;
	if route.href().as_str() != path {
		return None;
	}
	match route {
		Route::Home | Route::Budgets(_) => Some(route),
		_ if crate::navigation::entity_id(&route).is_some() => Some(route),
		_ => None,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn popup_restores_only_known_internal_paths_without_query_or_fragment() {
		let path = "/budgets/studio/plan";
		assert!(popup_route(path).is_some_and(|route| route.href().as_str() == path));
		for other in [
			"/login",
			"//example.com/budgets",
			"/budgets/studio/plan?a=b",
			"/budgets/studio/plan#section",
			"/budgets/studio/unknown",
		] {
			assert!(popup_route(other).is_none());
		}
	}
}
