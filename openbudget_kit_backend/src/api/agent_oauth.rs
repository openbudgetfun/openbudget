//! Outside AI apps, such as Claude, ChatGPT and Gemini, connecting to the MCP
//! server through `leptoskit_idp`, the OAuth 2.1 authorization server.
//!
//! `leptoskit_idp` keeps the apps, grants, codes and refresh tokens, and
//! serves discovery, registration, the token, revocation and key endpoints.
//! This module adds what OpenBudget needs around it:
//!
//! - the hand-off from the browser the app opens, which carries no session,
//!   to the app's connect screen, which signs the person in and decides with
//!   their own session;
//! - the `openbudget.*` scopes and the read, propose and write levels;
//! - the budgets each connection may reach, checked on every MCP call;
//! - the routes, mounted so that `/mcp` keeps taking personal access tokens.

use std::collections::BTreeSet;
use std::net::IpAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::body::to_bytes;
use axum::extract::OriginalUri;
use axum::extract::Query;
use axum::extract::Request;
use axum::extract::State;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::middleware::Next;
use axum::middleware::from_fn;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::get;
use axum::routing::get_service;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use hmac::Hmac;
use hmac::Mac;
use leptoskit_auth::RequestInfo;
use leptoskit_auth::SignedIn;
use leptoskit_idp::AuthorizeOutcome;
use leptoskit_idp::AuthorizeRequest;
use leptoskit_idp::ClientDocuments;
use leptoskit_idp::IdpBuilder;
use leptoskit_idp::Registration;
use openbudget_db::AgentAccessToken;
use openbudget_db::AgentConnectHandoff;
use openbudget_db::AgentConnectionBudget;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Json;
use openbudget_db::NewAgentConnectHandoff;
use openbudget_db::NewAgentConnectionBudget;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use sha2::Sha256;

use super::codec::ApiError;
use super::state::BackendState;
use super::state::Reach;
use super::state::RoleLevel;

#[cfg(test)]
mod tests;

type HmacSha256 = Hmac<Sha256>;

pub const READ_SCOPE: &str = "openbudget.read";
pub const PROPOSE_SCOPE: &str = "openbudget.propose";
pub const WRITE_SCOPE: &str = "openbudget.write";

/// Comma-separated extra URL schemes desktop AI apps may return to, beyond
/// the editor schemes `leptoskit_idp` allows. A malformed entry stops the
/// server from starting.
pub const APP_SCHEMES_SETTING: &str = "OPENBUDGET_AGENT_OAUTH_APP_SCHEMES";
/// How many reverse proxies in front of the server append to
/// `X-Forwarded-For`, for the per-address OAuth rate limits. Unset is none;
/// a value that is not a number from 0 to 10 stops the server from starting.
pub const TRUSTED_PROXY_HOPS_SETTING: &str = "OPENBUDGET_OAUTH_TRUSTED_PROXY_HOPS";

/// Where `leptoskit_idp` sends a browser that is not signed in. The server
/// answers it by handing the request to the connect screen.
const HANDOFF_PATH: &str = "/oauth/continue";
/// The app's connect screen: the consent page, and where hand-offs go.
const CONNECT_PATH: &str = "/connect";
/// Marks a hand-off handle; `leptoskit_idp`'s own handles have no dot.
const HANDOFF_PREFIX: &str = "ob1.";
/// How long the person has to decide, matching `leptoskit_idp`'s consent.
const HANDOFF_LIFETIME_MINUTES: i64 = 10;
/// The scopes a registering app gets when it names none.
const DEFAULT_REGISTRATION_SCOPE: &str = "openbudget.read openbudget.propose openbudget.write";
/// The scopes an authorization request gets when it names none.
const DEFAULT_REQUEST_SCOPE: &str = "openbudget.read openbudget.propose";
/// The largest registration body read before `leptoskit_idp`'s own limit.
const MAX_REGISTRATION_BYTES: usize = 64 * 1024;
/// Schemes never allowed as a redirect, whatever the setting says.
const BLOCKED_SCHEMES: [&str; 13] = [
	"http",
	"https",
	"javascript",
	"data",
	"file",
	"blob",
	"about",
	"chrome",
	"vbscript",
	"ftp",
	"ws",
	"wss",
	"mailto",
];

leptoskit_idp::scopes! {
	/// What an outside AI app may do with a person's budgets.
	pub enum OpenBudgetScope {
		/// Read your budgets, envelopes, accounts and transactions.
		Read = "openbudget.read",
		/// Suggest changes for you to accept in OpenBudget.
		Propose = "openbudget.propose",
		/// Add, edit and delete transactions, envelopes and accounts.
		Write = "openbudget.write",
	}
}

/// How much an outside AI app may do. Each level includes the ones before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
	Read,
	Propose,
	Write,
}

impl Level {
	#[must_use]
	pub fn name(self) -> &'static str {
		match self {
			Self::Read => "read",
			Self::Propose => "propose",
			Self::Write => "write",
		}
	}

	#[must_use]
	pub fn parse(name: &str) -> Option<Self> {
		match name {
			"read" => Some(Self::Read),
			"propose" => Some(Self::Propose),
			"write" => Some(Self::Write),
			_ => None,
		}
	}

	/// The scopes this level grants.
	#[must_use]
	pub fn scopes(self) -> &'static [&'static str] {
		match self {
			Self::Read => &[READ_SCOPE],
			Self::Propose => &[READ_SCOPE, PROPOSE_SCOPE],
			Self::Write => &[READ_SCOPE, PROPOSE_SCOPE, WRITE_SCOPE],
		}
	}

	/// The highest level among `scopes`, or `None` when they name none.
	#[must_use]
	pub fn granted_by<'a>(scopes: impl IntoIterator<Item = &'a str>) -> Option<Self> {
		let names: BTreeSet<&str> = scopes.into_iter().collect();
		if names.contains(WRITE_SCOPE) {
			Some(Self::Write)
		} else if names.contains(PROPOSE_SCOPE) {
			Some(Self::Propose)
		} else if names.contains(READ_SCOPE) {
			Some(Self::Read)
		} else {
			None
		}
	}

	/// The level an app asked for: the highest it named, or propose.
	#[must_use]
	pub fn requested_by(scope: &str) -> Self {
		Self::granted_by(scope.split(' ')).unwrap_or(Self::Propose)
	}
}

/// Sets up `leptoskit_idp` for outside AI apps: the scopes, the hand-off and
/// connect pages, open registration, apps named by their metadata document,
/// the MCP server as the resource, and the redirect schemes and proxy hops
/// from the settings.
///
/// # Errors
///
/// When a setting is malformed, so the server does not start with a weaker
/// configuration than the one asked for.
pub fn configure(
	builder: IdpBuilder,
	lookup: &dyn Fn(&str) -> Option<String>,
) -> Result<IdpBuilder, String> {
	let mut builder = builder
		.scopes::<OpenBudgetScope>()
		.sign_in_page(HANDOFF_PATH)
		.consent_page(CONNECT_PATH)
		.dynamic_registration(Registration::default())
		.client_documents(ClientDocuments::from_anywhere())
		.resource("/mcp")
		.oauth_rate_limits(true)
		.trusted_proxy_hops(trusted_proxy_hops(lookup)?);
	for scheme in app_schemes(lookup)? {
		builder = builder.allow_redirect_scheme(scheme);
	}
	Ok(builder)
}

fn setting(lookup: &dyn Fn(&str) -> Option<String>, name: &str) -> Option<String> {
	lookup(name)
		.map(|value| value.trim().to_owned())
		.filter(|value| !value.is_empty())
}

/// The trusted proxy hops setting.
///
/// # Errors
///
/// When it is set to anything but a number from 0 to 10.
pub fn trusted_proxy_hops(lookup: &dyn Fn(&str) -> Option<String>) -> Result<u8, String> {
	match setting(lookup, TRUSTED_PROXY_HOPS_SETTING) {
		None => Ok(0),
		Some(value) => value
			.parse::<u8>()
			.ok()
			.filter(|hops| *hops <= 10)
			.ok_or_else(|| format!("{TRUSTED_PROXY_HOPS_SETTING} must be a number from 0 to 10")),
	}
}

/// The extra redirect schemes setting, lower-cased.
///
/// # Errors
///
/// When an entry is not a URL scheme, or is a web or script scheme.
pub fn app_schemes(lookup: &dyn Fn(&str) -> Option<String>) -> Result<Vec<String>, String> {
	let Some(value) = setting(lookup, APP_SCHEMES_SETTING) else {
		return Ok(Vec::new());
	};
	let mut schemes = Vec::new();
	for entry in value.split(',') {
		let scheme = entry.trim().to_ascii_lowercase();
		let well_formed = scheme
			.chars()
			.next()
			.is_some_and(|first| first.is_ascii_lowercase())
			&& scheme
				.chars()
				.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '+' | '-' | '.'));
		if !well_formed || BLOCKED_SCHEMES.contains(&scheme.as_str()) {
			return Err(format!(
				"{APP_SCHEMES_SETTING} must list URL schemes such as `myapp`, separated by commas"
			));
		}
		schemes.push(scheme);
	}
	Ok(schemes)
}

// Routes --------------------------------------------------------------------

/// The paths `leptoskit_idp`'s layer answers that this server offers.
const ENDPOINT_PATHS: [&str; 8] = [
	"/.well-known/openid-configuration",
	"/.well-known/oauth-authorization-server",
	"/.well-known/oauth-protected-resource",
	"/.well-known/oauth-protected-resource/{*resource}",
	"/oauth/jwks",
	"/oauth/token",
	"/oauth/revoke",
	"/oauth/par",
];

/// Where an app registers itself, and below which it manages that.
const REGISTRATION_PATH: &str = "/oauth/register";

/// The OAuth routes: discovery, registration, the token, revocation, key and
/// pushed-request endpoints from `leptoskit_idp`'s layer; its authorization
/// endpoint; and the hand-off to the connect screen.
///
/// `leptoskit_idp`'s layer is mounted on these paths only, so `/mcp` keeps
/// taking personal access tokens as well as its OAuth tokens.
pub fn router<S: Clone + Send + Sync + 'static>(state: BackendState) -> Router<S> {
	let idp = state.idp.clone();
	let endpoints: Router = Router::new()
		.fallback(|| async { StatusCode::NOT_FOUND })
		.layer(idp.layer());
	let registration = endpoints
		.clone()
		.layer(from_fn(default_registration_scope))
		.layer(from_fn(whole_path));
	let resource: std::sync::Arc<str> = idp.resources().first().map_or("", String::as_str).into();
	let authorize = idp.router::<()>().layer(from_fn(move |request, next| {
		default_request(request, next, resource.clone())
	}));

	// axum routes a `Router` only by nesting, which would strip the path the
	// layer matches on: each is routed as a plain service instead.
	let endpoints = endpoints.into_service::<Body>();
	let mut router = Router::new()
		.route(
			"/oauth/authorize",
			get_service(authorize.into_service::<Body>()).post_service(endpoints.clone()),
		)
		// Nested, not routed as `/oauth/register/{client_id}`: axum would add
		// that capture to the one the layer's own route makes, and its handler,
		// which takes a single value, would answer 500.
		.nest_service(REGISTRATION_PATH, registration.into_service::<Body>());
	for path in ENDPOINT_PATHS {
		router = router.route_service(path, endpoints.clone());
	}
	let hops = trusted_proxy_hops(&|name| state.secret(name)).unwrap_or(0);
	router
		.merge(
			Router::new()
				.route(HANDOFF_PATH, get(handoff))
				.with_state(state),
		)
		.layer(from_fn(move |request: Request, next: Next| {
			warn_untrusted_forwarding(request, next, hops)
		}))
}

/// Warns once, when a forwarded address reaches the OAuth routes while no
/// proxy is trusted: the rate limits then key on the nearest proxy, which
/// all callers share.
async fn warn_untrusted_forwarding(request: Request, next: Next, hops: u8) -> Response {
	static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
	if hops == 0
		&& request.headers().contains_key("x-forwarded-for")
		&& !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed)
	{
		eprintln!(
			"warning: OAuth requests carry X-Forwarded-For but {TRUSTED_PROXY_HOPS_SETTING} is unset, so \
			 their rate limits count every caller behind the proxy together; set it to the number of \
			 proxies that append the header (2 behind Google's HTTPS load balancer)"
		);
	}
	next.run(request).await
}

/// Gives a nested request back the path nesting took off, which
/// `leptoskit_idp`'s layer matches on.
async fn whole_path(OriginalUri(uri): OriginalUri, mut request: Request, next: Next) -> Response {
	*request.uri_mut() = uri;
	next.run(request).await
}

/// Gives a registering app that names no scopes the OpenBudget scopes, so it
/// may ask for any level; the person still chooses on the connect screen.
async fn default_registration_scope(request: Request, next: Next) -> Response {
	if request.uri().path() != REGISTRATION_PATH {
		return next.run(request).await;
	}
	let (mut parts, body) = request.into_parts();
	let Ok(bytes) = to_bytes(body, MAX_REGISTRATION_BYTES).await else {
		return (StatusCode::PAYLOAD_TOO_LARGE, "registration is too large").into_response();
	};
	let body = match serde_json::from_slice::<Value>(&bytes) {
		Ok(Value::Object(mut metadata)) if !metadata.contains_key("scope") => {
			metadata.insert("scope".into(), json!(DEFAULT_REGISTRATION_SCOPE));
			parts.headers.remove(header::CONTENT_LENGTH);
			Body::from(Value::Object(metadata).to_string())
		}
		_ => Body::from(bytes),
	};
	next.run(Request::from_parts(parts, body)).await
}

/// Gives an authorization request that names no scope read and propose, the
/// level an app gets when it does not say, and one that names no resource
/// the MCP server, so its tokens work there (RFC 8707).
async fn default_request(mut request: Request, next: Next, resource: std::sync::Arc<str>) -> Response {
	let query = request.uri().query().unwrap_or_default();
	let mut pairs: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes())
		.into_owned()
		.collect();
	let named = pairs
		.iter()
		.any(|(key, value)| key == "scope" && !value.trim().is_empty());
	let pushed = pairs.iter().any(|(key, _)| key == "request_uri");
	let aimed = pairs.iter().any(|(key, _)| key == "resource");
	if !pushed && (!named || (!aimed && !resource.is_empty())) {
		if !named {
			pairs.retain(|(key, _)| key != "scope");
			pairs.push(("scope".into(), DEFAULT_REQUEST_SCOPE.into()));
		}
		if !aimed && !resource.is_empty() {
			pairs.push(("resource".into(), resource.to_string()));
		}
		let query = url::form_urlencoded::Serializer::new(String::new())
			.extend_pairs(&pairs)
			.finish();
		if let Ok(uri) = format!("{}?{query}", request.uri().path()).parse() {
			*request.uri_mut() = uri;
		}
	}
	next.run(request).await
}

#[derive(Deserialize)]
struct HandoffQuery {
	return_to: Option<String>,
}

/// Sends a browser that is not signed in from `leptoskit_idp`'s authorization
/// endpoint to the connect screen, carrying the checked request in a sealed
/// handle that expires with it.
async fn handoff(
	State(state): State<BackendState>,
	Query(query): Query<HandoffQuery>,
) -> Response {
	let request = query
		.return_to
		.as_deref()
		.and_then(|to| to.strip_prefix("/oauth/authorize?"))
		.filter(|raw| serde_urlencoded::from_str::<AuthorizeRequest>(raw).is_ok());
	let Some(raw) = request else {
		return page(
			StatusCode::BAD_REQUEST,
			"This sign-in link is not valid. Start again from your AI app.",
		);
	};
	let handle = seal_handoff(&state.signing_key[..], raw, Utc::now());
	let location = format!("{CONNECT_PATH}?request={handle}");
	let mut response = StatusCode::SEE_OTHER.into_response();
	let headers = response.headers_mut();
	if let Ok(value) = HeaderValue::from_str(&location) {
		headers.insert(header::LOCATION, value);
	}
	headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
	response
}

fn page(status: StatusCode, message: &str) -> Response {
	let body = format!(
		"<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>OpenBudget</title></head>\
		 <body><p>{message}</p></body></html>"
	);
	(
		status,
		[
			(header::CONTENT_TYPE, "text/html; charset=utf-8"),
			(header::CACHE_CONTROL, "no-store"),
		],
		body,
	)
		.into_response()
}

// Hand-off handles ------------------------------------------------------------

/// A key of its own for one `purpose`, from the server's.
pub(crate) fn derived_key(server_key: &[u8], purpose: &[u8]) -> [u8; 32] {
	let mut mac = HmacSha256::new_from_slice(server_key).expect("HMAC accepts any key");
	mac.update(purpose);
	mac.finalize().into_bytes().into()
}

fn handoff_mac(server_key: &[u8], signed: &str) -> Vec<u8> {
	let key = derived_key(server_key, b"openbudget-connect-handoff-v1");
	let mut mac = HmacSha256::new_from_slice(&key).expect("HMAC accepts any key");
	mac.update(signed.as_bytes());
	mac.finalize().into_bytes().to_vec()
}

/// A handle carrying `query`, an authorization request `leptoskit_idp`
/// checked, until it expires.
#[must_use]
pub fn seal_handoff(server_key: &[u8], query: &str, now: DateTime<Utc>) -> String {
	let expires = (now + Duration::minutes(HANDOFF_LIFETIME_MINUTES)).timestamp();
	// A fresh nonce makes every hand-off its own, so answering one never
	// answers a later one for the same request.
	let nonce = random_token(12);
	let signed = format!("{expires}.{nonce}.{}", URL_SAFE_NO_PAD.encode(query));
	let mac = URL_SAFE_NO_PAD.encode(handoff_mac(server_key, &signed));
	format!("{HANDOFF_PREFIX}{signed}.{mac}")
}

/// The request and expiry in a hand-off handle this server sealed, while it
/// lasts.
#[must_use]
pub fn open_handoff(
	server_key: &[u8],
	handle: &str,
	now: DateTime<Utc>,
) -> Option<(AuthorizeRequest, DateTime<Utc>)> {
	let rest = handle.strip_prefix(HANDOFF_PREFIX)?;
	let (signed, mac) = rest.rsplit_once('.')?;
	let given = URL_SAFE_NO_PAD.decode(mac).ok()?;
	if !constant_time_eq(&given, &handoff_mac(server_key, signed)) {
		return None;
	}
	let (expires, rest) = signed.split_once('.')?;
	let (_nonce, query) = rest.split_once('.')?;
	let expires = DateTime::from_timestamp(expires.parse().ok()?, 0)?;
	if expires <= now {
		return None;
	}
	let query = String::from_utf8(URL_SAFE_NO_PAD.decode(query).ok()?).ok()?;
	let request = serde_urlencoded::from_str(&query).ok()?;
	Some((request, expires))
}

fn consent_key(server_key: &[u8]) -> String {
	STANDARD.encode(derived_key(server_key, b"openbudget-connect-consent-v1"))
}

// The connect screen ---------------------------------------------------------

fn expired() -> ApiError {
	ApiError::not_found("This connection request has expired. Start again from your AI app.")
}

/// The `leptoskit_idp` consent request behind `handle` for `me`: started
/// once per person and hand-off, so a pushed request is used once, and kept
/// until the hand-off expires.
async fn consent_for(
	state: &BackendState,
	me: &SignedIn,
	handle: &str,
	info: &RequestInfo,
) -> Result<(String, Option<AuthorizeRequest>, DateTime<Utc>), ApiError> {
	if !handle.starts_with(HANDOFF_PREFIX) {
		return Err(expired());
	}
	let now = Utc::now();
	let (request, expires) = open_handoff(&state.signing_key[..], handle, now).ok_or_else(expired)?;
	let handle_hash = hash(handle);
	let key = consent_key(&state.signing_key[..]);
	let account = me.account;

	let used = AgentConnectHandoff::query()
		.filter(|h| h.handle_hash.eq(handle_hash.clone()) & h.consent.eq(String::new()))
		.count(&state.db)
		.await?;
	if used > 0 {
		return Err(expired());
	}
	let stored = AgentConnectHandoff::query()
		.filter(|h| h.handle_hash.eq(handle_hash.clone()) & h.user_id.eq(account))
		.first(&state.db)
		.await?;
	if let Some(stored) = stored {
		let (ciphertext, nonce) = stored.consent.split_once(':').ok_or_else(expired)?;
		let consent = crate::secret_box::open(ciphertext, nonce, &key).map_err(|_| expired())?;
		return Ok((consent, Some(request), expires));
	}

	let consent = start_consent(state, me, &request, info).await?;
	let sealed = crate::secret_box::seal(&consent, &key)
		.map_err(|_| ApiError::internal("Could not start the connection."))?;
	AgentConnectHandoff::query()
		.filter(|h| h.expires_at.lte(now))
		.delete(&state.db)
		.await?;
	let inserted = NewAgentConnectHandoff {
		handle_hash: handle_hash.clone(),
		user_id: account,
		consent: format!("{}:{}", sealed.ciphertext, sealed.nonce),
		expires_at: expires,
	}
	.insert(&state.db)
	.await;
	if inserted.is_err() {
		// Another request from this person stored one first: use theirs.
		let stored = AgentConnectHandoff::query()
			.filter(|h| h.handle_hash.eq(handle_hash) & h.user_id.eq(account))
			.first(&state.db)
			.await?
			.ok_or_else(expired)?;
		let (ciphertext, nonce) = stored.consent.split_once(':').ok_or_else(expired)?;
		let consent = crate::secret_box::open(ciphertext, nonce, &key).map_err(|_| expired())?;
		return Ok((consent, Some(request), expires));
	}
	Ok((consent, Some(request), expires))
}

/// Starts `leptoskit_idp`'s consent for `request` as `me`, always asking:
/// the connect screen is where the level and budgets are chosen. The request
/// is widened to every OpenBudget scope the app may ask for, so the person
/// may grant more than it asked; an app that registered fewer keeps its own.
async fn start_consent(
	state: &BackendState,
	me: &SignedIn,
	request: &AuthorizeRequest,
	info: &RequestInfo,
) -> Result<String, ApiError> {
	let mut asking = request.clone();
	asking.prompt = Some("consent".into());
	if asking.request_uri.is_none() {
		let mut widened = asking.clone();
		let mut scopes: Vec<String> = request
			.scope
			.as_deref()
			.unwrap_or_default()
			.split(' ')
			.filter(|scope| !scope.is_empty())
			.map(str::to_owned)
			.collect();
		for scope in Level::Write.scopes() {
			if !scopes.iter().any(|named| named == scope) {
				scopes.push((*scope).to_owned());
			}
		}
		widened.scope = Some(scopes.join(" "));
		if let Some(consent) = authorize_for_consent(state, me, &widened, info).await? {
			return Ok(consent);
		}
	}
	authorize_for_consent(state, me, &asking, info)
		.await?
		.ok_or_else(|| {
			ApiError::validation("This app's request can't be used. Start again from your AI app.")
		})
}

/// The consent handle `leptoskit_idp` starts for `request`, or `None` when it
/// refused the request.
async fn authorize_for_consent(
	state: &BackendState,
	me: &SignedIn,
	request: &AuthorizeRequest,
	info: &RequestInfo,
) -> Result<Option<String>, ApiError> {
	let outcome = state
		.idp
		.authorize(request, Some(me), info)
		.await
		.map_err(|_| ApiError::internal("Could not read the connection request."))?;
	let AuthorizeOutcome::Redirect(to) = outcome else {
		return Ok(None);
	};
	let Some(query) = to.strip_prefix(&format!("{CONNECT_PATH}?")) else {
		return Ok(None);
	};
	Ok(url::form_urlencoded::parse(query.as_bytes())
		.find(|(key, _)| key == "request")
		.map(|(_, value)| value.into_owned()))
}

/// What the connect screen shows for `handle`.
///
/// # Errors
///
/// Not found when the request has expired or was already answered.
pub async fn describe(
	state: &BackendState,
	me: &SignedIn,
	handle: &str,
	info: &RequestInfo,
) -> Result<Value, ApiError> {
	let (consent, request, expires) = consent_for(state, me, handle, info).await?;
	let details = state
		.idp
		.consent_request(me, &consent)
		.await
		.map_err(|_| expired())?;
	let requested = match request.as_ref().and_then(|r| r.scope.as_deref()) {
		Some(scope) => Level::requested_by(scope),
		None => Level::granted_by(details.scopes.iter().map(|s| s.name.as_str()))
			.unwrap_or(Level::Propose),
	};
	let suggested = if requested == Level::Write {
		Level::Propose
	} else {
		requested
	};
	Ok(json!({
		"clientName": details.app.name,
		"clientSite": details.app.site,
		"redirectHost": details.redirect_host,
		"loopbackOnly": details.returns_to_device || is_this_device(&details.redirect_host),
		"requestedLevel": requested.name(),
		"suggestedLevel": suggested.name(),
		"expiresAt": expires.to_rfc3339(),
	}))
}

/// Whether `host`, as a URL writes it, is the person's own device. The
/// provider says so only for apps named by their document's URL, so this
/// covers the ones that register themselves.
fn is_this_device(host: &str) -> bool {
	let address = host
		.strip_prefix('[')
		.and_then(|host| host.strip_suffix(']'))
		.unwrap_or(host);
	host == "localhost" || address.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Approves `handle` for `me` at `level`, reaching `budgets` when given, and
/// returns where to send the browser.
///
/// Without `budgets`, a connection that was limited to some budgets keeps
/// that limit; a new one reaches every budget the person can read. The
/// budgets are saved before the grant is decided, and approving a level
/// lower than the app holds first disconnects it, so its earlier tokens stop
/// and the new grant holds only the new level.
///
/// # Errors
///
/// Not found when the request has expired or was answered; a validation
/// error when the app may not be given `level`, or a budget is not one the
/// person can read.
pub async fn approve(
	state: &BackendState,
	me: &SignedIn,
	handle: &str,
	level: Level,
	budgets: Option<Vec<Id<Entity>>>,
	info: &RequestInfo,
) -> Result<String, ApiError> {
	if let Some(budgets) = &budgets {
		if budgets.is_empty() {
			return Err(ApiError::validation("Choose at least one budget."));
		}
		for entity in budgets {
			state
				.require_entity(me.account, *entity, RoleLevel::Viewer)
				.await?;
		}
	}
	let (consent, request, _) = consent_for(state, me, handle, info).await?;
	let details = state
		.idp
		.consent_request(me, &consent)
		.await
		.map_err(|_| expired())?;
	let offered: BTreeSet<&str> = details.scopes.iter().map(|s| s.name.as_str()).collect();
	if let Some(missing) = level.scopes().iter().find(|scope| !offered.contains(**scope)) {
		let most = Level::granted_by(offered.iter().copied()).unwrap_or(Level::Read);
		return Err(ApiError::validation(format!(
			"This app can be given {} access at most ({missing} was not offered).",
			most.name()
		)));
	}
	let mut chosen: Vec<String> = level.scopes().iter().map(|s| (*s).to_owned()).collect();
	chosen.extend(
		offered
			.iter()
			.filter(|scope| !scope.starts_with("openbudget."))
			.map(|scope| (*scope).to_owned()),
	);
	let client_id = details.app.client_id.clone();
	let reach = match budgets {
		Some(budgets) => Reach::Only(Arc::new(budgets)),
		None => connection_row(state, me.account, &client_id).await?.map_or(Reach::Every, reach_of),
	};
	let held: BTreeSet<String> = state
		.idp
		.connected_apps(me)
		.await
		.map_err(|_| ApiError::internal("Could not read your connected apps."))?
		.into_iter()
		.filter(|app| app.app.client_id == client_id)
		.flat_map(|app| app.scopes.into_iter().map(|scope| scope.name))
		.collect();
	let lowered = held
		.iter()
		.any(|scope| scope.starts_with("openbudget.") && !chosen.contains(scope));
	// Disconnecting also removes the pending request, so the same request
	// is asked again for the new grant. A request the app pushed works once:
	// then the app stays disconnected and is connected again from the app.
	let consent = if lowered {
		state
			.idp
			.disconnect(me, &client_id, info)
			.await
			.map_err(|_| ApiError::internal("Could not change the app's access."))?;
		let request = request.ok_or_else(expired)?;
		start_consent(state, me, &request, info).await?
	} else {
		consent
	};
	save_budgets(state, me, &client_id, reach).await?;
	let redirect = state
		.idp
		.decide_with_scopes(me, &consent, true, Some(&chosen), info)
		.await
		.map_err(|_| expired())?;
	forget_handoff(state, handle).await?;
	Ok(redirect)
}

/// Denies `handle` for `me` and returns where to send the browser.
///
/// # Errors
///
/// Not found when the request has expired or was answered.
pub async fn deny(
	state: &BackendState,
	me: &SignedIn,
	handle: &str,
	info: &RequestInfo,
) -> Result<String, ApiError> {
	let (consent, _, _) = consent_for(state, me, handle, info).await?;
	let redirect = state
		.idp
		.decide(me, &consent, false, info)
		.await
		.map_err(|_| expired())?;
	forget_handoff(state, handle).await?;
	Ok(redirect)
}

/// Marks the handle used, for everyone, until it expires: the stored
/// consent is cleared rather than the row removed, so the still-valid
/// handle cannot start a new consent.
async fn forget_handoff(state: &BackendState, handle: &str) -> Result<(), ApiError> {
	let handle_hash = hash(handle);
	AgentConnectHandoff::update()
		.filter(|h| h.handle_hash.eq(handle_hash))
		.set(|h| h.consent, String::new())
		.run(&state.db)
		.await?;
	Ok(())
}

async fn save_budgets(
	state: &BackendState,
	me: &SignedIn,
	client_id: &str,
	reach: Reach,
) -> Result<(), ApiError> {
	let account = me.account;
	let (all_budgets, unique) = match reach {
		Reach::Every => (true, Vec::new()),
		Reach::Only(budgets) => {
			let mut unique: Vec<Id<Entity>> = Vec::with_capacity(budgets.len());
			for entity in budgets.iter() {
				if !unique.contains(entity) {
					unique.push(*entity);
				}
			}
			(false, unique)
		}
	};
	let client = client_id.to_owned();
	let updated = AgentConnectionBudget::update()
		.filter(|b| b.user_id.eq(account) & b.client_id.eq(client.clone()))
		.set(|b| b.all_budgets, all_budgets)
		.set(|b| b.entity_ids, Json(unique.clone()))
		.run(&state.db)
		.await?;
	if updated == 0 {
		NewAgentConnectionBudget {
			user_id: account,
			client_id: client,
			all_budgets,
			entity_ids: Json(unique),
			last_used_at: None,
		}
		.insert(&state.db)
		.await?;
	}
	Ok(())
}

/// What `account` stored for the app `client_id`.
async fn connection_row(
	state: &BackendState,
	account: Id<leptoskit_auth::Account>,
	client_id: &str,
) -> Result<Option<AgentConnectionBudget>, ApiError> {
	let client = client_id.to_owned();
	Ok(AgentConnectionBudget::query()
		.filter(|b| b.user_id.eq(account) & b.client_id.eq(client))
		.first(&state.db)
		.await?)
}

/// The budgets the stored choice reaches.
fn reach_of(row: AgentConnectionBudget) -> Reach {
	if row.all_budgets {
		Reach::Every
	} else {
		Reach::Only(Arc::new(row.entity_ids.0))
	}
}

// Connections ----------------------------------------------------------------

/// The person's connected AI apps and personal access tokens, newest first.
///
/// # Errors
///
/// When the database fails.
pub async fn list_connections(state: &BackendState, me: &SignedIn) -> Result<Vec<Value>, ApiError> {
	let apps = state
		.idp
		.connected_apps(me)
		.await
		.map_err(|_| ApiError::internal("Could not list your connected apps."))?;
	let account = me.account;
	let tokens = AgentAccessToken::query()
		.filter(|t| t.user_id.eq(account))
		.all(&state.db)
		.await?;
	let mut views: Vec<(DateTime<Utc>, Value)> = Vec::new();
	for app in apps {
		let level = Level::granted_by(app.scopes.iter().map(|s| s.name.as_str()));
		let Some(level) = level else { continue };
		let row = connection_row(state, account, &app.app.client_id).await?;
		let last_used_at = row.as_ref().and_then(|row| row.last_used_at);
		let budgets = row.map(reach_of);
		views.push((
			app.connected_at,
			json!({
				"id": app.app.client_id,
				"kind": "oauth",
				"name": app.app.name,
				"accessLevel": level.name(),
				"entityIds": match budgets {
					Some(Reach::Every) => Value::Null,
					Some(Reach::Only(ids)) => json!(ids.iter().map(ToString::to_string).collect::<Vec<_>>()),
					None => json!([]),
				},
				"createdAt": app.connected_at.to_rfc3339(),
				"lastUsedAt": last_used_at.map(|d| d.to_rfc3339()),
				"revokedAt": Value::Null,
			}),
		));
	}
	for t in tokens {
		let level = crate::api::agent_tokens::level_of(&t);
		views.push((
			t.created_at,
			json!({
				"id": t.id.to_string(),
				"kind": "token",
				"name": t.name,
				"accessLevel": level.name(),
				"createdAt": t.created_at.to_rfc3339(),
				"lastUsedAt": t.last_used_at.map(|d| d.to_rfc3339()),
				"revokedAt": t.revoked_at.map(|d| d.to_rfc3339()),
			}),
		));
	}
	views.sort_by(|a, b| b.0.cmp(&a.0));
	Ok(views.into_iter().map(|(_, view)| view).collect())
}

/// Disconnects the app `client_id` from `me`: its tokens stop at once.
///
/// # Errors
///
/// Not found when the app is not connected to this person.
pub async fn disconnect(
	state: &BackendState,
	me: &SignedIn,
	client_id: &str,
	info: &RequestInfo,
) -> Result<(), ApiError> {
	let connected = state
		.idp
		.disconnect(me, client_id, info)
		.await
		.map_err(|_| ApiError::internal("Could not disconnect the app."))?;
	let (account, client) = (me.account, client_id.to_owned());
	AgentConnectionBudget::query()
		.filter(|b| b.user_id.eq(account) & b.client_id.eq(client))
		.delete(&state.db)
		.await?;
	if connected {
		Ok(())
	} else {
		Err(ApiError::not_found("Connection not found."))
	}
}

/// Ends every outside access to `account`: each connected AI app is
/// disconnected, with its tokens and budget choice, and each personal access
/// token is revoked. Used when all of the person's sessions end.
///
/// # Errors
///
/// When the database fails; access ended before the failure stays ended.
pub async fn end_outside_access(
	state: &BackendState,
	account: Id<leptoskit_auth::Account>,
	info: &RequestInfo,
) -> Result<(), ApiError> {
	let failed = |_| ApiError::internal("Could not end the access of your connected apps.");
	let now = Utc::now();
	AgentAccessToken::update()
		.filter(|t| t.user_id.eq(account) & t.revoked_at.is_null())
		.set(|t| t.revoked_at, Some(now))
		.run(&state.db)
		.await?;
	let me = SignedIn {
		account,
		session: Id::from_uuid(uuid::Uuid::nil()),
		aal: leptoskit_auth::Aal::One,
		authenticated_at: leptoskit_db::now(),
		mfa_at: None,
	};
	for app in state.idp.connected_apps(&me).await.map_err(failed)? {
		state
			.idp
			.disconnect(&me, &app.app.client_id, info)
			.await
			.map_err(failed)?;
	}
	AgentConnectionBudget::query()
		.filter(|b| b.user_id.eq(account))
		.delete(&state.db)
		.await?;
	Ok(())
}

// MCP ------------------------------------------------------------------------

/// The person and access behind an OAuth access token at `/mcp`.
#[derive(Clone, Debug)]
pub struct OAuthCaller {
	pub account: Id<leptoskit_auth::Account>,
	pub client_id: String,
	pub level: Level,
	/// The budgets it may reach.
	pub reach: Reach,
	/// When it was last recorded using a tool, prompt or resource.
	pub last_used_at: Option<DateTime<Utc>>,
}

/// Whether `token` has the shape of an OAuth access token.
#[must_use]
pub fn is_access_token(token: &str) -> bool {
	token.split('.').count() == 3 && token.starts_with("ey")
}

/// The caller behind `token`, an access token `leptoskit_idp` issued for the
/// MCP server: checked on every call, so a disconnected app, a revoked
/// token or a person who can no longer sign in stops at once.
///
/// # Errors
///
/// When the database fails.
pub async fn authenticate(state: &BackendState, token: &str) -> Result<Option<OAuthCaller>, ApiError> {
	let Some(resource) = state.idp.resources().first().cloned() else {
		return Ok(None);
	};
	let access = state
		.idp
		.verify_access_token_for(token, &resource)
		.await
		.map_err(|_| ApiError::internal("Could not check the access token."))?;
	let Some(access) = access else {
		return Ok(None);
	};
	let Some(account) = access.account else {
		return Ok(None);
	};
	let Some(level) = Level::granted_by(access.scopes.iter().map(String::as_str)) else {
		return Ok(None);
	};
	// A connection without a stored budget choice reaches nothing.
	let Some(row) = connection_row(state, account, &access.client_id).await? else {
		return Ok(None);
	};
	let last_used_at = row.last_used_at;
	Ok(Some(OAuthCaller {
		account,
		client_id: access.client_id,
		level,
		reach: reach_of(row),
		last_used_at,
	}))
}

/// Records that `caller` used a tool, prompt or resource, at most once a
/// minute. An app disconnected meanwhile has no row, so nothing is written.
///
/// # Errors
///
/// When the database fails.
pub async fn record_use(state: &BackendState, caller: &OAuthCaller, now: DateTime<Utc>) -> Result<(), ApiError> {
	if caller
		.last_used_at
		.is_some_and(|last| now - last < Duration::minutes(1))
	{
		return Ok(());
	}
	let (account, client) = (caller.account, caller.client_id.clone());
	AgentConnectionBudget::update()
		.filter(|b| b.user_id.eq(account) & b.client_id.eq(client))
		.set(|b| b.last_used_at, Some(now))
		.run(&state.db)
		.await?;
	Ok(())
}

/// How much of an app's name is kept beside what the app made, in characters.
/// An app may register a longer one.
const MAX_APP_NAME_CHARS: usize = 80;

/// All that is read of a registered app to name it. `public` refuses to compile
/// if this ever names a secret column, such as the app's hashed secret.
#[derive(leptoskit_db::Shape)]
#[db(from = leptoskit_idp::Client, public)]
struct AppName {
	name: String,
}

/// The name the app `client_id` registered with. The app chose it, so it
/// says what the app calls itself and proves nothing about who made it. A long
/// one is cut.
///
/// Only the account that registered an app may read its row, and an app that
/// registers itself has none, so a plain read finds nothing. This one bypasses
/// that rule for one column of one row: call it only for the app whose token
/// is being served.
///
/// # Errors
///
/// When the database fails.
pub(crate) async fn app_name(
	state: &BackendState,
	client_id: &str,
) -> Result<Option<String>, ApiError> {
	let client_id = client_id.to_owned();
	Ok(leptoskit_idp::Client::query()
		.filter(|client| client.client_id.eq(client_id))
		.shape::<AppName>()
		.first(&state.db.system("openbudget-connected-app-name"))
		.await?
		.map(|client| client.name.trim().chars().take(MAX_APP_NAME_CHARS).collect()))
}

// Helpers --------------------------------------------------------------------

/// The SHA-256 of `secret`, hex.
#[must_use]
pub fn hash(secret: &str) -> String {
	BackendState::sha256_hex(secret.as_bytes())
}

/// Compares two byte strings without stopping at the first difference.
#[must_use]
pub fn constant_time_eq(first: &[u8], second: &[u8]) -> bool {
	if first.len() != second.len() {
		return false;
	}
	let difference = first
		.iter()
		.zip(second)
		.fold(0u8, |acc, (a, b)| acc | (a ^ b));
	std::hint::black_box(difference) == 0
}

/// `bytes` random bytes from the operating system, base64url without padding.
#[must_use]
pub fn random_token(bytes: usize) -> String {
	use aes_gcm::aead::rand_core::RngCore;
	let mut buffer = vec![0u8; bytes];
	aes_gcm::aead::OsRng.fill_bytes(&mut buffer);
	URL_SAFE_NO_PAD.encode(buffer)
}

/// The query pairs of `url`, absolute or a path, for tests of redirects.
#[cfg(test)]
pub(crate) fn query_of(url: &str) -> Vec<(String, String)> {
	let parsed = url::Url::parse(url)
		.or_else(|_| url::Url::parse(&format!("https://app.openbudget.test{url}")))
		.unwrap();
	parsed.query_pairs().into_owned().collect()
}
