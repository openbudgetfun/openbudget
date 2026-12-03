//! Web SSR entrypoint. Application UI and backend handlers live in their
//! crates.
//!
//! Everything the server is built from comes through `leptoskit::server`:
//! `axum`, `tokio`, and `leptos_axum` are re-exported there, so this package
//! depends on `leptoskit` alone.

use std::path::Path;

use leptoskit::server::GracefulShutdown;
use leptoskit::server::Readiness;
use leptoskit::server::leptos_axum::LeptosRoutes;
use leptoskit::server::tokio;
use openbudget_kit_app::routes;
use openbudget_kit_app::shell;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	let mut options = leptoskit::leptos::config::get_configuration(None)?.leptos_options;
	options.output_name = "openbudget_kit_app".into();

	if std::env::var_os("LEPTOS_SITE_ROOT").is_none() {
		options.site_root = "dist".into();
	}

	let address = options.site_addr;
	let package_dir = format!("{}/{}", options.site_root, options.site_pkg_dir);
	let assets_dir = format!("{}/assets", options.site_root);
	// `/readyz` answers 200 once every check passes, so a load balancer only
	// sends traffic to an instance that can serve it. Add a check with
	// `readiness.check("name")` for work that has to finish first.
	let readiness = Readiness::new();
	let routes = leptoskit_router::ssr::route_listings(
		routes::axum_route_list()
			.into_iter()
			.map(axum_route_pattern),
	);
	let app_options = options.clone();
	// The built files are served with their precompressed brotli and gzip
	// copies when the browser accepts them.
	let app = openbudget_kit_backend::router()
		.route_service(
			"/leptoskit-fonts.css",
			leptoskit::server::static_files(Path::new(options.site_root.as_ref())),
		)
		.nest_service(
			"/pkg",
			leptoskit::server::static_files(package_dir.as_ref()),
		)
		.nest_service(
			"/assets",
			leptoskit::server::static_files(assets_dir.as_ref()),
		)
		.leptos_routes(&options, routes, move || shell(app_options.clone()))
		.with_state(options)
		.merge(readiness.routes());
	let listener = tokio::net::TcpListener::bind(address).await?;

	println!("listening on http://{address}");
	// Serves until Ctrl-C or the SIGTERM a container runtime sends. Then
	// `/readyz` fails, and after a few seconds for the load balancer to
	// notice, the server stops accepting and finishes the requests in flight.
	let shutdown = GracefulShutdown::new().readiness(&readiness);
	leptoskit::server::serve_listener_with(listener, app, shutdown).await?;

	Ok(())
}

// The pinned router emits `:name` segments, while Axum 0.8 accepts `{name}`.
// Wildcard segments already use Axum's brace syntax and must remain intact.
fn axum_route_pattern(path: String) -> String {
	path.split('/')
		.map(|segment| {
			match segment.strip_prefix(':') {
				Some(name) if !name.is_empty() => format!("{{{name}}}"),
				_ => segment.to_owned(),
			}
		})
		.collect::<Vec<_>>()
		.join("/")
}

#[cfg(test)]
mod tests {
	use leptoskit_router::Routable;

	use super::*;

	#[test]
	fn converts_generated_capture_segments_and_preserves_other_routes() {
		let paths: Vec<_> = routes::axum_route_list()
			.into_iter()
			.map(axum_route_pattern)
			.collect();
		assert!(paths.contains(&"/budgets/{entity_id}/plan".to_owned()));
		assert!(paths.contains(&"/budgets/{entity_id}/reflect".to_owned()));
		assert!(paths.contains(&"/".to_owned()));
		assert!(paths.contains(&"/login".to_owned()));
		assert!(paths.contains(&"/{*path}".to_owned()));
		assert_eq!(
			axum_route_pattern("/a/:first/b/:second".into()),
			"/a/{first}/b/{second}"
		);
	}

	#[test]
	fn parameterized_plan_keeps_the_requested_entity() {
		let id = "00000000-0000-0000-0000-000000000001";
		let route = routes::Route::parse(&format!("/budgets/{id}/plan")).unwrap();
		assert_eq!(
			route,
			routes::Route::Plan(routes::Plan {
				entity_id: id.into()
			})
		);
	}
}
