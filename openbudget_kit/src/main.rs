//! Web SSR entrypoint. Application UI and backend handlers live in their
//! crates.
//!
//! Everything the server is built from comes through `leptoskit::server`:
//! `axum`, `tokio`, `tower`, `tower_http`, and the SSR helpers are re-exported
//! there, so this package depends on `leptoskit` alone apart from `tower-http`'s
//! response compression and the CSP nonce crates (`base64`, `uuid`).

use std::net::SocketAddr;

use base64::Engine as _;
use leptoskit::server::GracefulShutdown;
use leptoskit::server::Readiness;
use leptoskit::server::axum::Router;
use leptoskit::server::axum::body::Body;
use leptoskit::server::axum::http::HeaderValue;
use leptoskit::server::axum::http::Request;
use leptoskit::server::axum::http::header;
use leptoskit::server::axum::routing::get;
use leptoskit::server::normalize_axum_path;
use leptoskit::server::render_app_async_with_parts;
use leptoskit::server::tokio;
use leptoskit::server::tower::Layer as _;
use leptoskit::server::tower_http::services::ServeFile;
use leptoskit::server::tower_http::set_header::SetResponseHeaderLayer;
use leptoskit::web::ShellOptions;
use leptoskit::web::SsrOptions;
use openbudget_kit_app::CspNonce;
use openbudget_kit_app::routes;
use openbudget_kit_app::shell;
use openbudget_kit_backend::BackendState;
use openbudget_kit_backend::DOCUMENT_WORKER_ARGUMENT;
use openbudget_kit_backend::InvoiceMail;
use openbudget_kit_backend::PrivateAiRelay;
use openbudget_kit_backend::Reader;

#[derive(Clone, Debug)]
struct SiteConfig {
	site_root: String,
	site_pkg_dir: String,
	site_addr: SocketAddr,
	output_name: String,
}

impl Default for SiteConfig {
	fn default() -> Self {
		Self {
			site_root: "dist".to_owned(),
			site_pkg_dir: "pkg".to_owned(),
			site_addr: SocketAddr::from(([127, 0, 0, 1], 3000)),
			output_name: "openbudget_kit_app".to_owned(),
		}
	}
}

impl SiteConfig {
	fn from_env() -> Result<Self, std::net::AddrParseError> {
		let defaults = Self::default();
		Ok(Self {
			site_root: env_or("LEPTOSKIT_SITE_ROOT", "LEPTOS_SITE_ROOT", &defaults.site_root),
			site_pkg_dir: env_or(
				"LEPTOSKIT_SITE_PKG_DIR",
				"LEPTOS_SITE_PKG_DIR",
				&defaults.site_pkg_dir,
			),
			site_addr: env_or("LEPTOSKIT_SITE_ADDR", "LEPTOS_SITE_ADDR", "127.0.0.1:3000")
				.parse()?,
			output_name: env_or(
				"LEPTOSKIT_OUTPUT_NAME",
				"LEPTOS_OUTPUT_NAME",
				&defaults.output_name,
			),
		})
	}

	fn shell_options(&self) -> ShellOptions {
		ShellOptions::new(&self.output_name).site_pkg_dir(&self.site_pkg_dir)
	}
}

fn env_or(primary: &str, legacy: &str, default: &str) -> String {
	std::env::var(primary)
		.ok()
		.filter(|value| !value.is_empty())
		.or_else(|| std::env::var(legacy).ok().filter(|value| !value.is_empty()))
		.unwrap_or_else(|| default.to_owned())
}

fn csp_nonce() -> String {
	base64::engine::general_purpose::STANDARD.encode(uuid::Uuid::new_v4().as_bytes())
}

fn cache_control(value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
	SetResponseHeaderLayer::if_not_present(header::CACHE_CONTROL, HeaderValue::from_static(value))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
	if std::env::args_os().nth(1).as_deref() == Some(DOCUMENT_WORKER_ARGUMENT.as_ref()) {
		return Ok(openbudget_kit_backend::run_document_worker()?);
	}
	serve()
}

#[tokio::main]
async fn serve() -> Result<(), Box<dyn std::error::Error>> {
	Reader::validate_env()?;
	let config = SiteConfig::from_env()?;
	let address = config.site_addr;

	let database_url = std::env::var("DATABASE_URL")
		.ok()
		.filter(|s| !s.trim().is_empty())
		.unwrap_or_else(|| "sqlite://openbudget.db".to_owned());
	let pool_size = std::env::var("OPENBUDGET_DB_MAX_CONNECTIONS")
		.ok()
		.and_then(|s| s.parse::<usize>().ok())
		.unwrap_or(16);
	let db = openbudget_db::connect_and_migrate(&database_url, pool_size).await?;

	let public_origin = std::env::var("OPENBUDGET_PUBLIC_ORIGIN")
		.ok()
		.filter(|s| !s.trim().is_empty())
		.unwrap_or_else(|| format!("http://{address}"));
	let signing_secret = std::env::var("OPENBUDGET_SIGNING_KEY")
		.ok()
		.filter(|s| !s.trim().is_empty())
		.unwrap_or_else(|| "openbudget-dev-signing-key-change-in-production".to_owned());

	let direct_mail = InvoiceMail::from_env_direct().ok();
	let state = BackendState::new(db, public_origin, signing_secret.as_bytes(), direct_mail)
		.map_err(|e| format!("backend startup failed: {e}"))?;

	// `/readyz` answers 200 once every check passes, so a load balancer only
	// sends traffic to an instance that can serve it. Add a check with
	// `readiness.check("name")` for work that has to finish first.
	let readiness = Readiness::new();
	let reader = Reader::from_state(state.clone())?;
	// `/mcp` for Claude, ChatGPT, Gemini, Grok and other AI apps, running
	// natively in-process against `BackendState`.
	let mcp = openbudget_kit_backend::mcp::Mcp::from_state(state.clone())?;
	// Privacy mode's sealed requests reach the enclave upstream through the
	// app's own address; see `openbudget_kit_backend::PrivateAiRelay`.
	let private_ai = PrivateAiRelay::from_env()?;
	let mut backend: Router = openbudget_kit_backend::api::router(state.clone())
		.merge(reader.router())
		.merge(mcp.router())
		.merge(private_ai.router());
	// Optional signed-webhook invoice mail route; without a shared mail secret
	// it is not mounted (in-process delivery uses `direct_mail`).
	if let Some(mail) = InvoiceMail::from_env()? {
		backend = backend.merge(mail.router());
	}
	let app = app_router(&config, &readiness, backend);
	let listener = tokio::net::TcpListener::bind(address).await?;

	println!("listening on http://{address}");
	// Serves until Ctrl-C or the SIGTERM a container runtime sends. Then
	// `/readyz` fails, and after a few seconds for the load balancer to
	// notice, the server stops accepting and finishes the requests in flight.
	let shutdown = GracefulShutdown::new().readiness(&readiness);
	leptoskit::server::serve_listener_with(listener, app, shutdown).await?;

	Ok(())
}

fn app_router(config: &SiteConfig, readiness: &Readiness, backend: Router) -> Router {
	let package_dir = format!("{}/{}", config.site_root, config.site_pkg_dir);
	let assets_dir = format!("{}/assets", config.site_root);
	// The web typefaces' WOFF2 slices, which `public/` puts in the site root.
	let fonts_dir = format!("{}/fonts", config.site_root);
	let tinfoil_bridge = SetResponseHeaderLayer::if_not_present(
		header::VARY,
		HeaderValue::from_static("accept-encoding"),
	)
	.layer(
		cache_control("public, max-age=31536000, immutable").layer(
			ServeFile::new(format!(
				"{}/private-ai/tinfoil-bridge-1.4.0.js",
				config.site_root
			))
			.precompressed_br()
			.precompressed_gzip(),
		),
	);
	let shell_options = config.shell_options();

	// The built files are served with their precompressed brotli and gzip
	// copies when the browser accepts them.
	let mut app = backend
		.nest_service(
			"/fonts",
			leptoskit::server::static_files(fonts_dir.as_ref())
				.layer(cache_control("public, max-age=31536000, immutable")),
		)
		.nest_service(
			"/pkg",
			leptoskit::server::static_files(package_dir.as_ref())
				.layer(cache_control("public, max-age=300, must-revalidate")),
		)
		.nest_service(
			"/assets",
			leptoskit::server::static_files(assets_dir.as_ref())
				.layer(cache_control("public, max-age=300, must-revalidate")),
		)
		.route_service("/private-ai/tinfoil-bridge-1.4.0.js", tinfoil_bridge);

	for pattern in routes::axum_route_list() {
		let axum_path = axum_route_pattern(pattern);
		let shell_options = shell_options.clone();
		app = app.route(
			&axum_path,
			get(move |request: Request<Body>| {
				let shell_options = shell_options.clone();
				async move {
					let (parts, _) = request.into_parts();
					let nonce = csp_nonce();
					let ssr = SsrOptions::new(shell_options.csp_nonce(nonce.clone()));
					render_app_async_with_parts(
						ssr,
						parts,
						move || leptoskit::reactive::provide_context(CspNonce(nonce)),
						shell,
					)
					.await
				}
			}),
		);
	}

	app.merge(readiness.routes()).layer(compress_pages())
}

/// Compresses server-rendered HTML and JSON responses (brotli/gzip). Built
/// static files carry precompressed copies, and LKW v1 responses are already
/// LZ4-compressed inside `leptoskit_wire`.
fn compress_pages() -> tower_http::compression::CompressionLayer<
	impl tower_http::compression::Predicate,
> {
	use leptoskit::server::axum::http::header::CONTENT_TYPE;
	use tower_http::compression::predicate::DefaultPredicate;
	use tower_http::compression::predicate::Predicate as _;

	let compressible = |_: leptoskit::server::axum::http::StatusCode,
	                    _: leptoskit::server::axum::http::Version,
	                    headers: &leptoskit::server::axum::http::HeaderMap,
	                    _: &leptoskit::server::axum::http::Extensions| {
		headers
			.get(CONTENT_TYPE)
			.and_then(|value| value.to_str().ok())
			.is_some_and(|value| {
				value.starts_with("text/html") || value.starts_with("application/json")
			})
	};
	tower_http::compression::CompressionLayer::new()
		.compress_when(DefaultPredicate::new().and(compressible))
}

// The router emits `:name` segments, while Axum 0.8 accepts `{name}`.
// Wildcard segments already use Axum's brace syntax and stay intact.
fn axum_route_pattern(path: String) -> String {
	normalize_axum_path(&path)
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

		let config = SiteConfig::default();
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let address = listener.local_addr().unwrap();
		let server = tokio::spawn(
			leptoskit::server::axum::serve(
				listener,
				app_router(&config, &Readiness::new(), Router::new()),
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

		let config = SiteConfig::default();
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let address = listener.local_addr().unwrap();
		let server = tokio::spawn(
			leptoskit::server::axum::serve(
				listener,
				app_router(&config, &Readiness::new(), Router::new()),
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

	#[tokio::test]
	async fn ssr_renders_entry_screens_and_opening_shell_for_authenticated_routes() {
		use std::future::IntoFuture;

		use tokio::io::AsyncReadExt;
		use tokio::io::AsyncWriteExt;

		let config = SiteConfig::default();
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let address = listener.local_addr().unwrap();
		let server = tokio::spawn(
			leptoskit::server::axum::serve(
				listener,
				app_router(&config, &Readiness::new(), Router::new()),
			)
			.into_future(),
		);

		for (path, expected_snippet) in [
			("/", "Give your money"),
			("/register", "Create an account"),
			("/reset-password", "Reset"),
			(
				"/budgets/00000000-0000-0000-0000-000000000001/plan",
				"Opening OpenBudget",
			),
		] {
			let mut browser = tokio::net::TcpStream::connect(address).await.unwrap();
			browser
				.write_all(
					format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
						.as_bytes(),
				)
				.await
				.unwrap();
			let mut document = String::new();
			browser.read_to_string(&mut document).await.unwrap();
			let (headers, html) = document.split_once("\r\n\r\n").unwrap();
			assert!(
				headers.starts_with("HTTP/1.1 200"),
				"unexpected status for {path}: {headers}"
			);
			assert!(
				html.contains(expected_snippet),
				"expected {expected_snippet:?} in SSR output for {path}"
			);
		}
		server.abort();
	}
}
