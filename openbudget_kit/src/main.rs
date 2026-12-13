//! Web SSR entrypoint. Application UI and backend handlers live in their
//! crates.
//!
//! Everything the server is built from comes through `leptoskit::server`:
//! `axum`, `tokio`, and `leptoskit_web::axum` are re-exported there, so this
//! package depends on `leptoskit` alone, apart from `tower-http`'s compression.

use std::net::SocketAddr;
use std::path::PathBuf;

use leptoskit::server::GracefulShutdown;
use leptoskit::server::Readiness;
use leptoskit::server::axum::Router;
use leptoskit::server::axum::body::Body;
use leptoskit::server::axum::http::Request;
use leptoskit::server::axum::routing::get;
use leptoskit::server::normalize_axum_path;
use leptoskit::server::render_app_async_with_parts;
use leptoskit::server::tokio;
use leptoskit::web::ShellOptions;
use leptoskit::web::SsrOptions;
use openbudget_kit_app::routes;
use openbudget_kit_app::ssr_document;
use openbudget_kit_app::web_security;
use openbudget_kit_backend::DOCUMENT_WORKER_ARGUMENT;
use openbudget_kit_backend::InvoiceMail;
use openbudget_kit_backend::Reader;

#[derive(Clone, Debug)]
struct ServerConfig {
	shell: ShellOptions,
	site_root: PathBuf,
	site_addr: SocketAddr,
}

impl ServerConfig {
	fn from_env() -> Self {
		let mut shell = ShellOptions::from_env();
		"openbudget_kit_app".clone_into(&mut shell.output_name);
		let site_root = std::env::var("LEPTOSKIT_SITE_ROOT")
			.or_else(|_| std::env::var("LEPTOS_SITE_ROOT"))
			.map_or_else(|_| PathBuf::from("dist"), PathBuf::from);
		let site_addr = std::env::var("LEPTOSKIT_SITE_ADDR")
			.or_else(|_| std::env::var("LEPTOS_SITE_ADDR"))
			.ok()
			.and_then(|addr| addr.parse().ok())
			.unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 3000)));
		Self {
			shell,
			site_root,
			site_addr,
		}
	}
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
	if std::env::args_os().nth(1).as_deref() == Some(DOCUMENT_WORKER_ARGUMENT.as_ref()) {
		return Ok(openbudget_kit_backend::run_document_worker()?);
	}
	serve()
}

#[tokio::main]
async fn serve() -> Result<(), Box<dyn std::error::Error>> {
	let reader = Reader::from_env()?;
	let config = ServerConfig::from_env();
	let address = config.site_addr;
	// `/readyz` answers 200 once every check passes, so a load balancer only
	// sends traffic to an instance that can serve it. Add a check with
	// `readiness.check("name")` for work that has to finish first.
	let readiness = Readiness::new();
	// `/mcp` for Claude, ChatGPT, Gemini, Grok and other AI apps. Dart signs
	// them in and runs the tools; see `openbudget_kit_backend::mcp`.
	let mcp = openbudget_kit_backend::mcp::Mcp::from_env()?;
	// Privacy mode's sealed requests reach Serverpod through the app's own
	// address; see `openbudget_kit_backend::PrivateAiRelay`.
	let private_ai = openbudget_kit_backend::PrivateAiRelay::from_env()?;
	let mut backend = reader
		.router()
		.merge(mcp.router())
		.merge(private_ai.router());
	// Serverpod hands invoice emails to this route; without a shared mail
	// secret it is not mounted.
	if let Some(mail) = InvoiceMail::from_env()? {
		backend = backend.merge(mail.router());
	}
	let app = app_router(config, &readiness, backend);
	let listener = tokio::net::TcpListener::bind(address).await?;

	println!("listening on http://{address}");
	// Serves until Ctrl-C or the SIGTERM a container runtime sends. Then
	// `/readyz` fails, and after a few seconds for the load balancer to
	// notice, the server stops accepting and finishes the requests in flight.
	let shutdown = GracefulShutdown::new().readiness(&readiness);
	leptoskit::server::serve_listener_with(listener, app, shutdown).await?;

	Ok(())
}

fn app_router(
	config: ServerConfig,
	readiness: &Readiness,
	backend: Router,
) -> leptoskit::server::axum::Router {
	let package_dir = config.site_root.join(&config.shell.site_pkg_dir);
	let assets_dir = config.site_root.join("assets");
	// The web typefaces' WOFF2 slices, which `public/` puts in the site root.
	let fonts_dir = config.site_root.join("fonts");
	let routes = leptoskit_router::ssr::route_listings(
		routes::axum_route_list()
			.into_iter()
			.map(axum_route_pattern),
	);
	// The built files are served with their precompressed brotli and gzip
	// copies when the browser accepts them.
	let mut router = backend
		.nest_service(
			"/fonts",
			leptoskit::server::static_files(fonts_dir.as_ref()),
		)
		.nest_service(
			"/pkg",
			leptoskit::server::static_files(package_dir.as_ref()),
		)
		.nest_service(
			"/assets",
			leptoskit::server::static_files(assets_dir.as_ref()),
		);
	for listing in routes {
		let axum_path = normalize_axum_path(listing.path());
		let base_shell = config.shell.clone();
		router = router.route(
			&axum_path,
			get(move |request: Request<Body>| {
				let mut options = SsrOptions::new(base_shell.clone());
				async move {
					let nonce = web_security::generate_nonce();
					options.shell.csp_nonce = Some(nonce.clone());
					let (parts, _) = request.into_parts();
					render_app_async_with_parts(
						options,
						parts,
						move || {
							web_security::install(Some(&nonce));
						},
						ssr_document,
					)
					.await
				}
			}),
		);
	}
	router.merge(readiness.routes()).layer(compress_pages())
}

/// Compresses the server-rendered pages. Built files already carry their
/// brotli and gzip copies, and the reader's replies are left as they are.
fn compress_pages() -> tower_http::compression::CompressionLayer<
	impl tower_http::compression::Predicate,
> {
	use leptoskit::server::axum::http::header::CONTENT_TYPE;
	use tower_http::compression::predicate::DefaultPredicate;
	use tower_http::compression::predicate::Predicate as _;

	let page = |_: leptoskit::server::axum::http::StatusCode,
	            _: leptoskit::server::axum::http::Version,
	            headers: &leptoskit::server::axum::http::HeaderMap,
	            _: &leptoskit::server::axum::http::Extensions| {
		headers
			.get(CONTENT_TYPE)
			.and_then(|value| value.to_str().ok())
			.is_some_and(|value| value.starts_with("text/html"))
	};
	tower_http::compression::CompressionLayer::new()
		.compress_when(DefaultPredicate::new().and(page))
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
		assert_eq!(route, routes::Route::Plan(routes::Plan::new(id)));
	}

	#[tokio::test]
	async fn pages_are_compressed_for_browsers_that_accept_it() {
		use std::future::IntoFuture;

		use tokio::io::AsyncReadExt;
		use tokio::io::AsyncWriteExt;

		let config = ServerConfig::from_env();
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let address = listener.local_addr().unwrap();
		let server = tokio::spawn(
			leptoskit::server::axum::serve(
				listener,
				app_router(config, &Readiness::new(), Router::new()),
			)
			.into_future(),
		);
		let mut browser = tokio::net::TcpStream::connect(address).await.unwrap();
		browser
			.write_all(
				b"GET /login HTTP/1.1\r\nHost: localhost\r\nAccept-Encoding: gzip\r\nConnection: \
				  close\r\n\r\n",
			)
			.await
			.unwrap();
		let mut response = Vec::new();
		browser.read_to_end(&mut response).await.unwrap();
		server.abort();

		let response = String::from_utf8_lossy(&response);
		let (headers, _) = response.split_once("\r\n\r\n").unwrap();
		assert!(headers.starts_with("HTTP/1.1 200"));
		assert!(headers.lines().any(|line| line == "content-encoding: gzip"));
	}

	#[tokio::test]
	async fn document_response_enforces_the_policy_and_matches_the_hydration_nonce() {
		use std::future::IntoFuture;

		use tokio::io::AsyncReadExt;
		use tokio::io::AsyncWriteExt;

		let config = ServerConfig::from_env();
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let address = listener.local_addr().unwrap();
		let server = tokio::spawn(
			leptoskit::server::axum::serve(
				listener,
				app_router(config, &Readiness::new(), Router::new()),
			)
			.into_future(),
		);
		let mut browser = tokio::net::TcpStream::connect(address).await.unwrap();
		browser
			.write_all(b"GET /login HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
			.await
			.unwrap();
		let mut document = String::new();
		browser.read_to_string(&mut document).await.unwrap();
		server.abort();

		let (headers, html) = document.split_once("\r\n\r\n").unwrap();
		assert!(headers.starts_with("HTTP/1.1 200"));
		let policy = headers
			.lines()
			.find_map(|line| line.strip_prefix("content-security-policy: "))
			.unwrap();
		let (directives, _) = policy.split_once("; style-src").unwrap();
		let nonce = directives
			.split("'nonce-")
			.nth(1)
			.unwrap()
			.strip_suffix('\'')
			.unwrap();
		assert!(html.contains(&format!("nonce=\"{nonce}\"")));
		for directive in [
			"default-src 'none'",
			"script-src 'self' 'wasm-unsafe-eval'",
			"style-src-attr 'none'",
			"img-src 'self' data: blob:",
			"font-src 'self'",
			"connect-src 'self'",
			"base-uri 'none'",
			"frame-ancestors 'none'",
			"form-action 'self'",
			"object-src 'none'",
		] {
			assert!(policy.contains(directive), "missing {directive}");
		}
	}
}
