//! Web SSR entrypoint. Application UI and backend handlers live in their
//! crates.
//!
//! Everything the server is built from comes through `leptoskit::server`:
//! `axum`, `tokio`, `tower`, `tower_http`, and the SSR helpers are re-exported
//! there, so this package depends on `leptoskit` alone apart from `tower-http`'s
//! response compression, `url` for configuration validation, and the CSP nonce
//! crates (`base64`, `uuid`).

mod package;
mod store_pages;

use std::fmt;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;

use base64::Engine as _;
use leptoskit::server::GracefulShutdown;
use leptoskit::server::Readiness;
use leptoskit::server::axum::Router;
use leptoskit::server::axum::body::Body;
use leptoskit::server::axum::http::HeaderValue;
use leptoskit::server::axum::http::Request;
use leptoskit::server::axum::http::StatusCode;
use leptoskit::server::axum::http::header;
use leptoskit::server::axum::middleware::Next;
use leptoskit::server::axum::middleware::from_fn;
use leptoskit::server::axum::response::Html;
use leptoskit::server::axum::response::IntoResponse;
use leptoskit::server::axum::response::Response;
use leptoskit::server::axum::routing::any;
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
use url::Url;

const DEV_SIGNING_KEY: &str = "openbudget-dev-signing-key-change-in-production";
const MIN_CLOUD_SIGNING_KEY_BYTES: usize = 32;
const DEFAULT_DB_POOL_SIZE: usize = 16;

type EnvLookup<'a> = &'a dyn Fn(&str) -> Option<String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StartupConfigError {
	SiteAddress,
	Missing(&'static str),
	Invalid(&'static str),
}

impl fmt::Display for StartupConfigError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::SiteAddress => formatter
				.write_str("LEPTOSKIT_SITE_ADDR or LEPTOS_SITE_ADDR must be a socket address"),
			Self::Missing(name) => write!(formatter, "{name} is required in LeptosKit Cloud"),
			Self::Invalid(name) => write!(formatter, "{name} is invalid in LeptosKit Cloud"),
		}
	}
}

impl std::error::Error for StartupConfigError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloudStartupError {
	Database,
	Backend,
}

impl fmt::Display for CloudStartupError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str(match self {
			Self::Database => "database startup failed",
			Self::Backend => "backend startup failed",
		})
	}
}

impl std::error::Error for CloudStartupError {}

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
	fn from_lookup(lookup: EnvLookup<'_>) -> Result<Self, StartupConfigError> {
		let defaults = Self::default();
		Ok(Self {
			site_root: env_or(
				lookup,
				"LEPTOSKIT_SITE_ROOT",
				"LEPTOS_SITE_ROOT",
				&defaults.site_root,
			),
			site_pkg_dir: env_or(
				lookup,
				"LEPTOSKIT_SITE_PKG_DIR",
				"LEPTOS_SITE_PKG_DIR",
				&defaults.site_pkg_dir,
			),
			site_addr: env_or(
				lookup,
				"LEPTOSKIT_SITE_ADDR",
				"LEPTOS_SITE_ADDR",
				"127.0.0.1:3000",
			)
			.parse()
			.map_err(|_| StartupConfigError::SiteAddress)?,
			output_name: env_or(
				lookup,
				"LEPTOSKIT_OUTPUT_NAME",
				"LEPTOS_OUTPUT_NAME",
				&defaults.output_name,
			),
		})
	}
}

struct StartupConfig {
	site: SiteConfig,
	database_url: String,
	pool_size: usize,
	public_origin: String,
	signing_key: String,
	cloud: bool,
}

impl StartupConfig {
	fn from_env() -> Result<Self, StartupConfigError> {
		let cloud = std::env::var_os("LEPTOSKIT_ENVIRONMENT").is_some();
		Self::resolve(cloud, &|name| std::env::var(name).ok())
	}

	#[cfg(test)]
	fn from_lookup(lookup: EnvLookup<'_>) -> Result<Self, StartupConfigError> {
		Self::resolve(lookup("LEPTOSKIT_ENVIRONMENT").is_some(), lookup)
	}

	fn resolve(cloud: bool, lookup: EnvLookup<'_>) -> Result<Self, StartupConfigError> {
		let mut site = SiteConfig::from_lookup(lookup)?;
		let (database_url, pool_size, public_origin, signing_key) = if cloud {
			site.site_addr = cloud_site_addr(lookup)?;
			(
				cloud_database_url(lookup)?,
				cloud_pool_size(lookup)?,
				cloud_public_origin(lookup)?,
				cloud_signing_key(lookup)?,
			)
		} else {
			let address = site.site_addr;
			(
				non_empty(lookup, "DATABASE_URL")
					.unwrap_or_else(|| "sqlite://openbudget.db".to_owned()),
				non_empty(lookup, "OPENBUDGET_DB_MAX_CONNECTIONS")
					.and_then(|value| value.parse::<usize>().ok())
					.unwrap_or(DEFAULT_DB_POOL_SIZE),
				non_empty(lookup, "OPENBUDGET_PUBLIC_ORIGIN")
					.unwrap_or_else(|| format!("http://{address}")),
				non_empty(lookup, "OPENBUDGET_SIGNING_KEY")
					.unwrap_or_else(|| DEV_SIGNING_KEY.to_owned()),
			)
		};
		Ok(Self {
			site,
			database_url,
			pool_size,
			public_origin,
			signing_key,
			cloud,
		})
	}
}

fn env_or(lookup: EnvLookup<'_>, primary: &str, legacy: &str, default: &str) -> String {
	lookup(primary)
		.filter(|value| !value.is_empty())
		.or_else(|| lookup(legacy).filter(|value| !value.is_empty()))
		.unwrap_or_else(|| default.to_owned())
}

fn non_empty(lookup: EnvLookup<'_>, name: &str) -> Option<String> {
	lookup(name).filter(|value| !value.trim().is_empty())
}

fn valid_signing_key(key: &str) -> bool {
	let key = key.trim();
	key != DEV_SIGNING_KEY && key.len() >= MIN_CLOUD_SIGNING_KEY_BYTES
}

fn cloud_signing_key(lookup: EnvLookup<'_>) -> Result<String, StartupConfigError> {
	let key = non_empty(lookup, "OPENBUDGET_SIGNING_KEY")
		.ok_or(StartupConfigError::Missing("OPENBUDGET_SIGNING_KEY"))?;
	let key = key.trim();
	if !valid_signing_key(key) {
		return Err(StartupConfigError::Invalid("OPENBUDGET_SIGNING_KEY"));
	}
	Ok(key.to_owned())
}

fn cloud_database_url(lookup: EnvLookup<'_>) -> Result<String, StartupConfigError> {
	let url =
		non_empty(lookup, "DATABASE_URL").ok_or(StartupConfigError::Missing("DATABASE_URL"))?;
	let url = url.trim();
	if !is_managed_postgres_url(url) {
		return Err(StartupConfigError::Invalid("DATABASE_URL"));
	}
	Ok(url.to_owned())
}

/// LeptosKit Cloud hands the server a tagged connection string shaped like
/// `postgres://name:password@host:port/name?sslmode=require` (or `disable`),
/// where the host may be the database pooler. Everything else is rejected
/// before it reaches the database driver.
fn is_managed_postgres_url(value: &str) -> bool {
	if has_forbidden_url_characters(value) {
		return false;
	}
	let Ok(url) = Url::parse(value) else {
		return false;
	};
	if !matches!(url.scheme(), "postgres" | "postgresql")
		|| url.fragment().is_some()
		|| url.username().is_empty()
		|| url.password().is_none_or(str::is_empty)
		|| !url.host_str().is_some_and(|host| !host.is_empty())
		|| !url.port().is_some_and(|port| port > 0)
	{
		return false;
	}
	let Some(mut segments) = url.path_segments() else {
		return false;
	};
	if !segments.next().is_some_and(|segment| !segment.is_empty()) || segments.next().is_some() {
		return false;
	}
	let Some(query) = url.query() else {
		return false;
	};
	if query.contains('&') {
		return false;
	}
	let mut parameters = url.query_pairs();
	let Some((key, mode)) = parameters.next() else {
		return false;
	};
	key == "sslmode"
		&& matches!(mode.as_ref(), "require" | "disable")
		&& parameters.next().is_none()
}

fn has_forbidden_url_characters(value: &str) -> bool {
	value
		.chars()
		.any(|character| character.is_whitespace() || character.is_control())
}

fn cloud_public_origin(lookup: EnvLookup<'_>) -> Result<String, StartupConfigError> {
	let origin = non_empty(lookup, "LEPTOSKIT_PUBLIC_ORIGIN")
		.ok_or(StartupConfigError::Missing("LEPTOSKIT_PUBLIC_ORIGIN"))?;
	let origin = origin.trim();
	if !is_https_origin(origin) {
		return Err(StartupConfigError::Invalid("LEPTOSKIT_PUBLIC_ORIGIN"));
	}
	Ok(origin.to_owned())
}

fn is_https_origin(origin: &str) -> bool {
	if has_forbidden_url_characters(origin) || origin.contains('@') || origin.contains('\\') {
		return false;
	}
	let Ok(url) = Url::parse(origin) else {
		return false;
	};
	url.scheme() == "https"
		&& url.host_str().is_some_and(|host| !host.is_empty())
		&& url.port() != Some(0)
		&& url.path() == "/"
		&& url.query().is_none()
		&& url.fragment().is_none()
}

fn cloud_site_addr(lookup: EnvLookup<'_>) -> Result<SocketAddr, StartupConfigError> {
	let port = non_empty(lookup, "PORT").ok_or(StartupConfigError::Missing("PORT"))?;
	let port = port
		.trim()
		.parse::<u16>()
		.map_err(|_| StartupConfigError::Invalid("PORT"))?;
	if port == 0 {
		return Err(StartupConfigError::Invalid("PORT"));
	}
	Ok(SocketAddr::from(([0, 0, 0, 0], port)))
}

fn cloud_pool_size(lookup: EnvLookup<'_>) -> Result<usize, StartupConfigError> {
	let cap = non_empty(lookup, "LEPTOSKIT_DB_MAX_CONNECTIONS")
		.ok_or(StartupConfigError::Missing("LEPTOSKIT_DB_MAX_CONNECTIONS"))?;
	let cap = cap
		.trim()
		.parse::<usize>()
		.map_err(|_| StartupConfigError::Invalid("LEPTOSKIT_DB_MAX_CONNECTIONS"))?;
	if cap == 0 {
		return Err(StartupConfigError::Invalid("LEPTOSKIT_DB_MAX_CONNECTIONS"));
	}
	let Some(local) = non_empty(lookup, "OPENBUDGET_DB_MAX_CONNECTIONS") else {
		return Ok(cap);
	};
	let local = local
		.trim()
		.parse::<usize>()
		.map_err(|_| StartupConfigError::Invalid("OPENBUDGET_DB_MAX_CONNECTIONS"))?;
	if local == 0 {
		return Err(StartupConfigError::Invalid("OPENBUDGET_DB_MAX_CONNECTIONS"));
	}
	Ok(cap.min(local))
}

async fn connect_database(
	config: &StartupConfig,
) -> Result<openbudget_db::Db, Box<dyn std::error::Error>> {
	match openbudget_db::connect_and_migrate(&config.database_url, config.pool_size).await {
		Ok(db) => Ok(db),
		Err(_) if config.cloud => Err(CloudStartupError::Database.into()),
		Err(error) => Err(error.into()),
	}
}

fn csp_nonce() -> String {
	base64::engine::general_purpose::STANDARD.encode(uuid::Uuid::new_v4().as_bytes())
}

fn cache_control(value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
	SetResponseHeaderLayer::if_not_present(header::CACHE_CONTROL, HeaderValue::from_static(value))
}

fn store_page_response(page: store_pages::StorePage) -> Response {
	let nonce = csp_nonce();
	let mut response = Html(store_pages::render(page, &nonce)).into_response();
	let headers = response.headers_mut();
	headers.insert(
		header::CONTENT_SECURITY_POLICY,
		HeaderValue::from_str(&store_pages::content_security_policy(&nonce))
			.expect("store page CSP is a valid header value"),
	);
	headers.insert(
		header::X_CONTENT_TYPE_OPTIONS,
		HeaderValue::from_static("nosniff"),
	);
	headers.insert(
		header::REFERRER_POLICY,
		HeaderValue::from_static("strict-origin-when-cross-origin"),
	);
	// `no-transform` stops Cloudflare from rewriting mailto links and
	// injecting its email-obfuscation script, which our CSP blocks.
	headers.insert(
		header::CACHE_CONTROL,
		HeaderValue::from_static("public, max-age=300, must-revalidate, no-transform"),
	);
	response
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
	if std::env::args_os().nth(1).as_deref() == Some(DOCUMENT_WORKER_ARGUMENT.as_ref()) {
		return Ok(openbudget_kit_backend::run_document_worker()?);
	}
	serve()
}

#[tokio::main]
async fn serve() -> Result<(), Box<dyn std::error::Error>> {
	let config = StartupConfig::from_env()?;
	Reader::validate_env()?;
	let address = config.site.site_addr;

	let db = connect_database(&config).await?;

	let direct_mail = InvoiceMail::from_env_direct().ok();
	let allow_providers = valid_signing_key(&config.signing_key);
	let state = match BackendState::new_with_providers(
		db,
		config.public_origin.clone(),
		config.signing_key.as_bytes(),
		direct_mail,
		move |name| allow_providers.then(|| std::env::var(name).ok()).flatten(),
	) {
		Ok(state) => state,
		Err(_) if config.cloud => return Err(CloudStartupError::Backend.into()),
		Err(error) => return Err(format!("backend startup failed: {error}").into()),
	};

	// `/readyz` answers 200 once every check passes, so a load balancer only
	// sends traffic to an instance that can serve it. Add a check with
	// `readiness.check("name")` for work that has to finish first.
	let readiness = Readiness::new();
	// Says once whether receipt photos and scanned pages can be read here.
	openbudget_kit_backend::api::books::announce_receipt_reading();
	let reader = Reader::from_state(state.clone())?;
	// `/mcp` for Claude, ChatGPT, Gemini, Grok and other AI apps, running
	// natively in-process against `BackendState`.
	let mcp = openbudget_kit_backend::mcp::Mcp::from_state(state.clone())?;
	// Privacy mode's sealed requests reach the enclave through the app's own
	// address; see `openbudget_kit_backend::PrivateAiRelay`.
	let private_ai = PrivateAiRelay::from_state(state.clone());
	// Wallet refreshes, subscription collection and bank feed upkeep. Each
	// starts only when its provider settings are present.
	openbudget_kit_backend::background::spawn(&state);
	let mut backend: Router = openbudget_kit_backend::api::router(state.clone())
		.merge(leptoskit::server::app_associations(&state.native_apps))
		.merge(reader.router())
		.merge(mcp.router())
		.merge(private_ai.router());
	// Optional signed-webhook invoice mail route; without a shared mail secret
	// it is not mounted (in-process delivery uses `direct_mail`).
	if let Some(mail) = InvoiceMail::from_env()? {
		backend = backend.merge(mail.router());
	}
	let app = app_router(&config.site, &readiness, backend);
	let listener = tokio::net::TcpListener::bind(address).await?;

	if config.cloud {
		println!("listening on 0.0.0.0");
	} else {
		println!("listening on http://{address}");
	}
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
	let client = package::Package::read(config);
	let shell_options = ShellOptions::new(&config.output_name).site_pkg_dir(&client.url_dir);
	let page_assets = client.page_assets();

	// The built files are served with their precompressed brotli and gzip
	// copies when the browser accepts them.
	let mut app = backend
		.nest_service(
			"/fonts",
			leptoskit::server::static_files(fonts_dir.as_ref())
				.layer(cache_control("public, max-age=31536000, immutable")),
		)
		.nest_service(
			&format!("/{}", config.site_pkg_dir),
			leptoskit::server::static_files(package_dir.as_ref())
				.layer(cache_control("public, max-age=300, must-revalidate")),
		)
		.nest_service(
			"/assets",
			leptoskit::server::static_files(assets_dir.as_ref())
				.layer(from_fn(keep_versioned(client.version.clone())))
				.layer(cache_control("public, max-age=300, must-revalidate")),
		)
		.route_service("/private-ai/tinfoil-bridge-1.4.0.js", tinfoil_bridge);

	// The same files under a path that names their contents. A browser never
	// asks for them twice, and a new release is a new path.
	if client.version.is_some() {
		app = app.nest_service(
			&format!("/{}", client.url_dir),
			leptoskit::server::static_files(package_dir.as_ref())
				.layer(cache_control("public, max-age=31536000, immutable")),
		);
	}

	// Public privacy, support and account-deletion pages. Store listings link
	// here, so they answer unauthenticated GET requests as plain server HTML.
	for (path, page) in store_pages::ROUTES {
		app = app.route(path, get(move || async move { store_page_response(page) }));
	}

	// Machines ask for these, and the app's own page would pass for an answer:
	// Android and Apple read a 200 as the file that verifies our links.
	for path in ["/.well-known", "/.well-known/", "/.well-known/{*path}"] {
		app = app.route(path, any(|| async { StatusCode::NOT_FOUND }));
	}

	for pattern in routes::axum_route_list() {
		let axum_path = axum_route_pattern(pattern);
		let shell_options = shell_options.clone();
		let page_assets = page_assets.clone();
		app = app.route(
			&axum_path,
			get(move |request: Request<Body>| {
				let shell_options = shell_options.clone();
				let page_assets = page_assets.clone();
				async move {
					let (parts, _) = request.into_parts();
					let nonce = csp_nonce();
					let ssr = SsrOptions::new(shell_options.csp_nonce(nonce.clone()));
					render_app_async_with_parts(
						ssr,
						parts,
						move || {
							leptoskit::reactive::provide_context(CspNonce(nonce));
							leptoskit::reactive::provide_context(page_assets);
						},
						shell,
					)
					.await
				}
			}),
		);
	}

	contain_panics(app.merge(readiness.routes()).layer(compress_pages()))
}

/// Answers a request that panicked with a plain 500, so a bug in one request
/// neither drops its connection nor reaches anyone else's.
fn contain_panics(app: Router) -> Router {
	app.layer(tower_http::catch_panic::CatchPanicLayer::custom(
		|_: Box<dyn std::any::Any + Send>| {
			// The panic hook has already logged where and why.
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				[(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
				"Something went wrong on the server. Try again.",
			)
				.into_response()
		},
	))
}

/// Lets browsers keep an asset for good when the request names the version it
/// belongs to, as the page's own links do (`/assets/app.css?v=…`).
fn keep_versioned(
	version: Option<String>,
) -> impl Fn(Request<Body>, Next) -> Pin<Box<dyn Future<Output = Response> + Send>> + Clone {
	let named = version.map(|version| format!("v={version}"));
	move |request, next| {
		let keep = named.is_some() && request.uri().query() == named.as_deref();
		Box::pin(async move {
			let mut response = next.run(request).await;
			if keep && response.status().is_success() {
				response.headers_mut().insert(
					header::CACHE_CONTROL,
					HeaderValue::from_static("public, max-age=31536000, immutable"),
				);
			}
			response
		})
	}
}

/// Compresses server-rendered HTML and JSON responses (brotli/gzip). Built
/// static files carry precompressed copies, and LKW v1 responses are already
/// LZ4-compressed inside `leptoskit_wire`.
fn compress_pages()
-> tower_http::compression::CompressionLayer<impl tower_http::compression::Predicate> {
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
	use std::collections::HashMap;
	use std::future::IntoFuture;

	use leptoskit_router::Routable;
	use tokio::io::AsyncReadExt;
	use tokio::io::AsyncWriteExt;

	use super::*;

	async fn spawn_test_router() -> (SocketAddr, tokio::task::JoinHandle<()>) {
		let config = SiteConfig::default();
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let address = listener.local_addr().unwrap();
		let server = tokio::spawn(async move {
			let _ = leptoskit::server::axum::serve(
				listener,
				app_router(&config, &Readiness::new(), Router::new()),
			)
			.into_future()
			.await;
		});
		(address, server)
	}

	#[tokio::test]
	async fn a_panicking_request_answers_and_leaves_the_server_up() {
		let app = contain_panics(
			Router::new()
				.route("/broken", get(|| async { panic!("a bug in one request") as &'static str }))
				.route("/fine", get(|| async { "fine" })),
		);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let address = listener.local_addr().unwrap();
		let server = tokio::spawn(async move {
			let _ = leptoskit::server::axum::serve(listener, app).into_future().await;
		});
		let (head, body) = get_page(address, "/broken").await;
		assert!(head.starts_with("HTTP/1.1 500"), "{head}");
		assert_eq!(body, "Something went wrong on the server. Try again.");
		let (head, body) = get_page(address, "/fine").await;
		assert!(head.starts_with("HTTP/1.1 200"), "{head}");
		assert_eq!(body, "fine");
		server.abort();
	}

	async fn raw_request(address: SocketAddr, request: &str) -> (String, String) {
		let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
		stream.write_all(request.as_bytes()).await.unwrap();
		let mut response = Vec::new();
		stream.read_to_end(&mut response).await.unwrap();
		let response = String::from_utf8(response).expect("HTTP response is UTF-8");
		let (headers, body) = response
			.split_once("\r\n\r\n")
			.expect("HTTP response has a header separator");
		(headers.replace("\r\n", "\n"), body.to_owned())
	}

	async fn get_page(address: SocketAddr, path: &str) -> (String, String) {
		raw_request(
			address,
			&format!("GET {path} HTTP/1.1\r\nHost: openbudget.fun\r\nConnection: close\r\n\r\n"),
		)
		.await
	}

	fn header_value<'a>(headers: &'a str, name: &str) -> &'a str {
		let prefix = format!("{name}: ");
		headers
			.lines()
			.find_map(|line| line.strip_prefix(&prefix))
			.unwrap_or_else(|| panic!("missing header {name} in {headers}"))
	}

	fn cloud_vars() -> HashMap<&'static str, &'static str> {
		HashMap::from([
			("LEPTOSKIT_ENVIRONMENT", "production"),
			("OPENBUDGET_SIGNING_KEY", "0123456789abcdef0123456789abcdef"),
			(
				"DATABASE_URL",
				"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require",
			),
			("LEPTOSKIT_PUBLIC_ORIGIN", "https://budget.example.com"),
			("PORT", "8080"),
			("LEPTOSKIT_DB_MAX_CONNECTIONS", "20"),
		])
	}

	fn startup_config(
		vars: &HashMap<&'static str, &'static str>,
	) -> Result<StartupConfig, StartupConfigError> {
		StartupConfig::from_lookup(&|name| vars.get(name).map(|value| (*value).to_owned()))
	}

	fn config_error(vars: &HashMap<&'static str, &'static str>) -> StartupConfigError {
		match startup_config(vars) {
			Ok(_) => panic!("the configuration must be rejected"),
			Err(error) => error,
		}
	}

	#[test]
	fn cloud_configuration_comes_from_the_leptoskit_environment() {
		let config = startup_config(&cloud_vars()).unwrap();
		assert!(config.cloud);
		assert_eq!(
			config.site.site_addr,
			SocketAddr::from(([0, 0, 0, 0], 8080))
		);
		assert_eq!(
			config.database_url,
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require"
		);
		assert_eq!(config.pool_size, 20);
		assert_eq!(config.public_origin, "https://budget.example.com");
		assert_eq!(config.signing_key, "0123456789abcdef0123456789abcdef");
	}

	#[test]
	fn leptoskit_environment_presence_requires_cloud_settings() {
		let vars = HashMap::from([("LEPTOSKIT_ENVIRONMENT", "")]);
		assert_eq!(config_error(&vars), StartupConfigError::Missing("PORT"));
	}

	#[test]
	fn cloud_signing_key_must_be_explicit_long_and_not_the_dev_default() {
		let mut vars = cloud_vars();
		vars.remove("OPENBUDGET_SIGNING_KEY");
		assert_eq!(
			config_error(&vars),
			StartupConfigError::Missing("OPENBUDGET_SIGNING_KEY")
		);

		vars.insert("OPENBUDGET_SIGNING_KEY", "too-short");
		let error = config_error(&vars);
		assert_eq!(error, StartupConfigError::Invalid("OPENBUDGET_SIGNING_KEY"));
		assert!(!error.to_string().contains("too-short"));

		vars.insert("OPENBUDGET_SIGNING_KEY", DEV_SIGNING_KEY);
		assert_eq!(
			config_error(&vars),
			StartupConfigError::Invalid("OPENBUDGET_SIGNING_KEY")
		);

		vars.insert("OPENBUDGET_SIGNING_KEY", "  ");
		assert_eq!(
			config_error(&vars),
			StartupConfigError::Missing("OPENBUDGET_SIGNING_KEY")
		);
	}

	#[test]
	fn cloud_database_must_be_a_complete_tagged_postgres_url() {
		let mut vars = cloud_vars();
		vars.remove("DATABASE_URL");
		assert_eq!(
			config_error(&vars),
			StartupConfigError::Missing("DATABASE_URL")
		);

		vars.insert("DATABASE_URL", "sqlite://openbudget.db");
		let error = config_error(&vars);
		assert_eq!(error, StartupConfigError::Invalid("DATABASE_URL"));
		assert!(!error.to_string().contains("sqlite"));

		for invalid in [
			"postgres://",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget",
			"postgres://openbudget@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require",
			"postgres://:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require",
			"postgres://openbudget:@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require",
			"postgres://openbudget:secret@:5432/openbudget?sslmode=require",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com/openbudget?sslmode=require",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:0/openbudget?sslmode=require",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:00/openbudget?sslmode=require",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:notaport/openbudget?sslmode=require",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432?sslmode=require",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/?sslmode=require",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget/?sslmode=require",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/open/budget?sslmode=require",
			"postgres://openbudget:secret@[bad]:5432/openbudget?sslmode=require",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode=prefer",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require&sslmode=disable",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require&application_name=openbudget",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require&",
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require#fragment",
			"postgres://openbudget secre:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require",
			"mysql://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require",
		] {
			vars.insert("DATABASE_URL", invalid);
			assert_eq!(
				config_error(&vars),
				StartupConfigError::Invalid("DATABASE_URL"),
				"{invalid}"
			);
		}

		vars.insert(
			"DATABASE_URL",
			"postgres://openbudget:hunter2@openbudget-db-pooler.example.com:5432/openbudget?sslmode=prefer",
		);
		let error = config_error(&vars);
		assert_eq!(error, StartupConfigError::Invalid("DATABASE_URL"));
		assert!(!error.to_string().contains("hunter2"));

		for valid in [
			"postgres://openbudget:secret@openbudget-db-pooler.example.com:5432/openbudget?sslmode=require",
			"postgresql://openbudget:secret@openbudget-db-pooler.example.com:6543/openbudget?sslmode=disable",
		] {
			vars.insert("DATABASE_URL", valid);
			assert_eq!(startup_config(&vars).unwrap().database_url, valid);
		}
	}

	#[test]
	fn cloud_public_origin_must_be_a_bare_https_origin() {
		let mut vars = cloud_vars();
		vars.remove("LEPTOSKIT_PUBLIC_ORIGIN");
		assert_eq!(
			config_error(&vars),
			StartupConfigError::Missing("LEPTOSKIT_PUBLIC_ORIGIN")
		);

		for invalid in [
			"http://budget.example.com",
			"https://",
			"https://budget.example.com/login",
			"https://budget.example.com?next=/login",
			"https://budget.example.com#login",
			"https://user@budget.example.com",
			"https://user:secret@budget.example.com",
			"https://@budget.example.com",
			"https://budget.example.com:0",
			"https://budget.example.com:65536",
			"https://budget.example.com\\",
			"https://bud\\get.example.com",
			"budget.example.com",
		] {
			vars.insert("LEPTOSKIT_PUBLIC_ORIGIN", invalid);
			assert_eq!(
				config_error(&vars),
				StartupConfigError::Invalid("LEPTOSKIT_PUBLIC_ORIGIN"),
				"{invalid}"
			);
		}

		vars.insert("LEPTOSKIT_PUBLIC_ORIGIN", "https://budget.example.com/");
		assert_eq!(
			startup_config(&vars).unwrap().public_origin,
			"https://budget.example.com/"
		);

		vars.insert("LEPTOSKIT_PUBLIC_ORIGIN", "https://budget.example.com:8443");
		assert_eq!(
			startup_config(&vars).unwrap().public_origin,
			"https://budget.example.com:8443"
		);
	}

	#[test]
	fn cloud_port_binds_all_interfaces() {
		let mut vars = cloud_vars();
		vars.insert("LEPTOSKIT_SITE_ADDR", "127.0.0.1:9999");
		assert_eq!(
			startup_config(&vars).unwrap().site.site_addr,
			SocketAddr::from(([0, 0, 0, 0], 8080))
		);

		vars.remove("PORT");
		assert_eq!(config_error(&vars), StartupConfigError::Missing("PORT"));

		for invalid in ["0", "70000", "eight", "8080.5"] {
			vars.insert("PORT", invalid);
			assert_eq!(config_error(&vars), StartupConfigError::Invalid("PORT"));
		}
	}

	#[test]
	fn cloud_pool_cap_is_positive_and_keeps_a_lower_local_limit() {
		let mut vars = cloud_vars();
		vars.remove("LEPTOSKIT_DB_MAX_CONNECTIONS");
		assert_eq!(
			config_error(&vars),
			StartupConfigError::Missing("LEPTOSKIT_DB_MAX_CONNECTIONS")
		);

		for invalid in ["0", "many", "-1"] {
			vars.insert("LEPTOSKIT_DB_MAX_CONNECTIONS", invalid);
			assert_eq!(
				config_error(&vars),
				StartupConfigError::Invalid("LEPTOSKIT_DB_MAX_CONNECTIONS")
			);
		}

		vars.insert("LEPTOSKIT_DB_MAX_CONNECTIONS", "20");
		vars.insert("OPENBUDGET_DB_MAX_CONNECTIONS", "8");
		assert_eq!(startup_config(&vars).unwrap().pool_size, 8);

		vars.insert("OPENBUDGET_DB_MAX_CONNECTIONS", "80");
		assert_eq!(startup_config(&vars).unwrap().pool_size, 20);

		for invalid in ["0", "many"] {
			vars.insert("OPENBUDGET_DB_MAX_CONNECTIONS", invalid);
			assert_eq!(
				config_error(&vars),
				StartupConfigError::Invalid("OPENBUDGET_DB_MAX_CONNECTIONS")
			);
		}
	}

	#[test]
	fn local_defaults_are_unchanged_without_leptoskit_environment() {
		let vars: HashMap<&'static str, &'static str> = HashMap::new();
		let config = startup_config(&vars).unwrap();
		assert!(!config.cloud);
		assert_eq!(
			config.site.site_addr,
			SocketAddr::from(([127, 0, 0, 1], 3000))
		);
		assert_eq!(config.database_url, "sqlite://openbudget.db");
		assert_eq!(config.pool_size, DEFAULT_DB_POOL_SIZE);
		assert_eq!(config.public_origin, "http://127.0.0.1:3000");
		assert_eq!(config.signing_key, DEV_SIGNING_KEY);
	}

	#[test]
	fn local_configuration_ignores_cloud_variables() {
		let vars = HashMap::from([
			("DATABASE_URL", "sqlite://local.db"),
			("OPENBUDGET_DB_MAX_CONNECTIONS", "4"),
			("OPENBUDGET_PUBLIC_ORIGIN", "http://localhost:4000"),
			("OPENBUDGET_SIGNING_KEY", "local-key"),
			("LEPTOSKIT_PUBLIC_ORIGIN", "not-https"),
			("LEPTOSKIT_DB_MAX_CONNECTIONS", "0"),
			("PORT", "0"),
		]);
		let config = startup_config(&vars).unwrap();
		assert!(!config.cloud);
		assert_eq!(config.database_url, "sqlite://local.db");
		assert_eq!(config.pool_size, 4);
		assert_eq!(config.public_origin, "http://localhost:4000");
		assert_eq!(config.signing_key, "local-key");
	}

	#[tokio::test]
	async fn cloud_database_failures_do_not_repeat_configuration() {
		let config = StartupConfig {
			site: SiteConfig::default(),
			database_url: "sqlite:///definitely/not/a/real/openbudget-secret.db".to_owned(),
			pool_size: 1,
			public_origin: "https://budget.example.com".to_owned(),
			signing_key: "0123456789abcdef0123456789abcdef".to_owned(),
			cloud: true,
		};
		let error = match connect_database(&config).await {
			Ok(_) => panic!("the invalid database path must fail"),
			Err(error) => error,
		};
		assert_eq!(
			error.downcast_ref::<CloudStartupError>(),
			Some(&CloudStartupError::Database)
		);
		let message = error.to_string();
		assert!(!message.contains("openbudget-secret.db"));
		assert!(!message.contains("sqlite"));
	}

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

	#[tokio::test]
	async fn store_pages_answer_unauthenticated_with_content_links_and_security_headers() {
		let (address, server) = spawn_test_router().await;
		let mut nonces = std::collections::HashSet::new();
		for (path, title, heading, canonical, current) in [
			(
				"/privacy",
				"Privacy policy | OpenBudgetFun",
				"Privacy policy",
				"/privacy",
				"Privacy",
			),
			(
				"/privacy/",
				"Privacy policy | OpenBudgetFun",
				"Privacy policy",
				"/privacy",
				"Privacy",
			),
			(
				"/support",
				"Support | OpenBudgetFun",
				"Support",
				"/support",
				"Support",
			),
			(
				"/support/",
				"Support | OpenBudgetFun",
				"Support",
				"/support",
				"Support",
			),
			(
				"/delete-account",
				"Deleting your account | OpenBudgetFun",
				"Deleting your account",
				"/delete-account",
				"Delete account",
			),
			(
				"/delete-account/",
				"Deleting your account | OpenBudgetFun",
				"Deleting your account",
				"/delete-account",
				"Delete account",
			),
			(
				"/account-deletion",
				"Deleting your account | OpenBudgetFun",
				"Deleting your account",
				"/delete-account",
				"Delete account",
			),
			(
				"/account-deletion/",
				"Deleting your account | OpenBudgetFun",
				"Deleting your account",
				"/delete-account",
				"Delete account",
			),
		] {
			let (headers, body) = get_page(address, path).await;
			assert!(
				headers.starts_with("HTTP/1.1 200 OK"),
				"unexpected status for {path}: {headers}"
			);
			assert_eq!(
				header_value(&headers, "content-type"),
				"text/html; charset=utf-8",
				"{path}"
			);
			assert_eq!(
				header_value(&headers, "x-content-type-options"),
				"nosniff",
				"{path}"
			);
			assert_eq!(
				header_value(&headers, "referrer-policy"),
				"strict-origin-when-cross-origin",
				"{path}"
			);
			assert_eq!(
				header_value(&headers, "cache-control"),
				"public, max-age=300, must-revalidate, no-transform",
				"{path}"
			);
			let policy = header_value(&headers, "content-security-policy");
			for directive in [
				"default-src 'none'",
				"script-src 'none'",
				"style-src-attr 'none'",
				"img-src 'self'",
				"font-src 'self'",
				"connect-src 'none'",
				"base-uri 'none'",
				"form-action 'none'",
				"frame-ancestors 'none'",
				"object-src 'none'",
			] {
				assert!(
					policy.contains(directive),
					"{path}: missing {directive} in {policy}"
				);
			}
			assert_eq!(
				policy.matches("'nonce-").count(),
				1,
				"{path}: exactly one nonce in {policy}"
			);
			let nonce = policy
				.split("'nonce-")
				.nth(1)
				.and_then(|rest| rest.split('\'').next())
				.expect("CSP nonce");
			assert!(
				nonces.insert(nonce.to_owned()),
				"{path}: nonce must be per response"
			);
			assert!(
				body.contains(&format!("<style nonce=\"{nonce}\">")),
				"{path}: stylesheet nonce must match the header"
			);
			assert!(body.contains(&format!("<title>{title}</title>")), "{path}");
			assert!(title.ends_with("| OpenBudgetFun"), "{path}");
			assert!(
				body.contains(r#"<p class="kicker">OpenBudgetFun</p>"#),
				"{path}"
			);
			assert!(body.contains(&format!("<h1>{heading}</h1>")), "{path}");
			assert!(
				body.contains(&format!("<link rel=\"canonical\" href=\"{canonical}\">")),
				"{path}"
			);
			assert!(
				body.contains(&format!("aria-current=\"page\">{current}<")),
				"{path}"
			);
			assert!(!body.contains("<script"), "{path}");
			assert!(!body.contains("@openbudget."), "{path}");
			for expected in [
				"support@kickjump.co",
				"href=\"mailto:support@kickjump.co\"",
				"KickJump Limited",
				"OpenBudgetFun",
				"href=\"/\"",
				"href=\"/privacy\"",
				"href=\"/support\"",
				"href=\"/delete-account\"",
				"href=\"https://github.com/openbudgetfun/openbudget\"",
			] {
				assert!(body.contains(expected), "{path}: missing {expected:?}");
			}
		}
		server.abort();
	}

	#[tokio::test]
	async fn store_pages_explain_in_app_and_email_deletion_requests() {
		let (address, server) = spawn_test_router().await;

		let (_, privacy) = get_page(address, "/privacy").await;
		for expected in [
			"Google or Apple sign-in when it is offered",
			"OpenCode Zen",
			"opencode.ai",
			"OpenBudget access tokens are stored as one-way hashes",
			"Connected AI apps",
			"verify your identity before taking any action",
			"Sending an email does not delete anything by itself",
			"Plaid",
			"RevenueCat",
			"CoinGecko",
			"DefiLlama",
			"Stripe",
			"Wallet sync is read-only",
			"Privacy mode",
			"Tinfoil",
			"tool requests and results",
			"without saving a chat transcript",
		] {
			assert!(privacy.contains(expected), "privacy missing {expected:?}");
		}
		for stale in [
			"Not available yet",
			"does not currently offer",
			"PostHog",
			"Shorebird",
			"USDC",
			"we will respond within one month",
			"this server",
			"switched on",
			"rotated out",
			"we will delete it",
			"will not treat you differently",
			"under data protection law",
			"relevant authorities",
			"we will also tell you in the app",
		] {
			assert!(!privacy.contains(stale), "privacy still says {stale:?}");
		}

		let (_, support) = get_page(address, "/support").await;
		for expected in [
			"href=\"mailto:support@kickjump.co\"",
			"https://github.com/openbudgetfun/openbudget/issues",
			"Keep secrets out of email",
			"Privacy mode",
			"In More or Your budgets, choose Delete my OpenBudget account, then Send deletion request.",
			"verify your identity before taking any action",
			"sending an email does not delete anything by itself",
		] {
			assert!(support.contains(expected), "support missing {expected:?}");
		}
		for stale in [
			"this server",
			"not switched on",
			"as soon as we can",
			"takes effect at once",
			"Delete account and confirm",
		] {
			assert!(!support.contains(stale), "support still says {stale:?}");
		}

		let (_, delete) = get_page(address, "/delete-account").await;
		for expected in [
			"href=\"mailto:support@kickjump.co?subject=Delete%20my%20OpenBudget%20account\"",
			"The button opens a new email with the subject “Delete my OpenBudget account”",
			"In More or Your budgets, choose Delete my OpenBudget account, then Send deletion request.",
			"from the email address on your OpenBudget account",
			"verify your identity before taking any action",
			"Sending an email does not delete your account or data by itself.",
			"Email alone does not delete anything",
			"Keep secrets out of email",
			"Shared budgets",
			"What a request can cover",
			"What may be kept, and limits",
		] {
			assert!(
				delete.contains(expected),
				"delete account missing {expected:?}"
			);
		}
		for obsolete in [
			"Settings, Account settings",
			"Delete account and confirm",
			"within 30 days",
			"six to ten years",
			"Delete my account”",
			"confirm the request before we delete anything",
			"rotated out",
			"we will delete",
			"once we have confirmed",
			"reply to tell you when it is done",
			"also removes its access tokens",
			"automatically",
			"this server",
		] {
			assert!(
				!delete.contains(obsolete),
				"delete account still says {obsolete:?}"
			);
		}
		server.abort();
	}

	#[tokio::test]
	async fn unknown_well_known_paths_are_not_found_and_known_ones_still_answer() {
		let backend = Router::new().route(
			"/.well-known/oauth-protected-resource/{*resource}",
			get(|| async { "known" }),
		);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let address = listener.local_addr().unwrap();
		let server = tokio::spawn(async move {
			let app = app_router(&SiteConfig::default(), &Readiness::new(), backend);
			let _ = leptoskit::server::axum::serve(listener, app).into_future().await;
		});
		for path in [
			"/.well-known",
			"/.well-known/",
			"/.well-known/assetlinks.json",
			"/.well-known/apple-app-site-association",
			"/.well-known/anything/else",
		] {
			let (head, body) = get_page(address, path).await;
			assert!(head.starts_with("HTTP/1.1 404"), "{path}: {head}");
			assert!(body.is_empty(), "{path}");
		}
		let (head, body) = get_page(address, "/.well-known/oauth-protected-resource/mcp").await;
		assert!(head.starts_with("HTTP/1.1 200"), "{head}");
		assert_eq!(body, "known");
		server.abort();
	}

	#[tokio::test]
	async fn store_pages_leave_existing_app_routes_and_the_catch_all_unchanged() {
		let (address, server) = spawn_test_router().await;

		let (headers, home) = get_page(address, "/").await;
		assert!(headers.starts_with("HTTP/1.1 200"));
		assert!(home.contains("Give your money"));
		assert!(!home.contains("OpenBudget is operated by KickJump Limited"));
		assert!(!home.contains("OpenBudgetFun is operated by KickJump Limited"));

		let (headers, login) = get_page(address, "/login").await;
		assert!(headers.starts_with("HTTP/1.1 200"));
		assert!(login.contains("<title>OpenBudget</title>"));
		let policy = header_value(&headers, "content-security-policy");
		assert!(policy.contains("'wasm-unsafe-eval'"));
		assert!(!policy.contains("script-src 'none'"));

		for path in ["/privacy/extra", "/support/extra", "/delete-account/extra"] {
			let (headers, html) = get_page(address, path).await;
			assert!(
				headers.starts_with("HTTP/1.1 200"),
				"unexpected status for {path}: {headers}"
			);
			assert!(
				html.contains("Page not found"),
				"{path} should fall through to the app"
			);
			assert!(!html.contains("Last updated"), "{path}");
		}

		let (headers, body) = raw_request(
			address,
			"HEAD /privacy HTTP/1.1\r\nHost: openbudget.fun\r\nConnection: close\r\n\r\n",
		)
		.await;
		assert!(headers.starts_with("HTTP/1.1 200"));
		assert!(body.is_empty());
		assert!(header_value(&headers, "content-security-policy").contains("script-src 'none'"));

		let (headers, _) = raw_request(
			address,
			"POST /privacy HTTP/1.1\r\nHost: openbudget.fun\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
		)
		.await;
		assert!(
			headers.starts_with("HTTP/1.1 405"),
			"POST /privacy must not be handled by the GET page: {headers}"
		);
		server.abort();
	}

	#[tokio::test]
	async fn store_pages_are_compressed_without_losing_security_headers() {
		let (address, server) = spawn_test_router().await;
		let mut browser = tokio::net::TcpStream::connect(address).await.unwrap();
		browser
			.write_all(
				b"GET /delete-account HTTP/1.1\r\nHost: openbudget.fun\r\nAccept-Encoding: gzip\r\nConnection: close\r\n\r\n",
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
		assert!(
			headers
				.lines()
				.any(|line| line.starts_with("content-security-policy: ")
					&& line.contains("script-src 'none'"))
		);
		assert!(
			headers
				.lines()
				.any(|line| line == "x-content-type-options: nosniff")
		);
	}
}
