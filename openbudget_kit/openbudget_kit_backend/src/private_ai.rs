//! Privacy mode's relay, reached at the app's own address.
//!
//! In privacy mode the browser seals each Money guide request to an attested
//! Tinfoil enclave before it leaves the device, and opens the reply itself.
//! Serverpod's web server holds the provider key, meters the call and passes
//! the sealed bytes on (`openbudget_server/lib/src/private_ai/`). This route
//! only forwards those sealed bytes there, so the browser talks to its own
//! origin and the page's content security policy stays `'self'`. It never
//! sees a key that opens them.
//!
//! Configuration, optional:
//!
//! - `OPENBUDGET_PRIVATE_AI_URL`: the Serverpod web server's origin. Falls
//!   back to `OPENBUDGET_MCP_GATEWAY_URL`, then `https://app.openbudget.app`.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::body::Bytes;
use axum::extract::DefaultBodyLimit;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::HeaderName;
use axum::http::HeaderValue;
use axum::http::Method;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::routing::post;
use reqwest::Client;
use reqwest::Url;

/// Where the browser sends sealed chat requests.
pub const CHAT_PATH: &str = "/private-ai/v1/chat/completions";
/// Where the browser sends sealed recordings to be written out.
pub const TRANSCRIPTION_PATH: &str = "/private-ai/v1/audio/transcriptions";
/// Where the browser reads the enclave's attestation bundle.
pub const ATTESTATION_PATH: &str = "/private-ai/attestation";

const URL: &str = "OPENBUDGET_PRIVATE_AI_URL";
const GATEWAY_URL: &str = "OPENBUDGET_MCP_GATEWAY_URL";
const DEFAULT_URL: &str = "https://app.openbudget.app";

/// Marks a request this route sent, so a deployment that points the relay
/// back at this server answers once instead of forwarding forever.
const RELAYED: &str = "x-openbudget-relayed";

/// Matches Serverpod's `PrivateAiConfig.maxChatRequestBytes`.
const MAX_CHAT_BYTES: usize = 512 * 1024;
/// Matches Serverpod's `PrivateAiConfig.maxAudioRequestBytes`.
const MAX_AUDIO_BYTES: usize = 8 * 1024 * 1024;
/// Matches Serverpod's `PrivateAiConfig.maxResponseBytes`.
const MAX_REPLY_BYTES: usize = 4 * 1024 * 1024;
/// A long answer with several thousand tokens can take a while.
const CALL_TIMEOUT: Duration = Duration::from_secs(180);

/// Request headers the relay needs. Everything else, cookies included,
/// stays here.
const REQUEST_HEADERS: [&str; 10] = [
	"authorization",
	"content-type",
	"accept",
	"ehbp-encapsulated-key",
	"x-tinfoil-enclave-url",
	"x-tinfoil-model",
	"x-tinfoil-max-output-tokens",
	"x-tinfoil-completion-count",
	"tinfoil-sdk",
	"tinfoil-sdk-version",
];

/// Reply headers the browser needs to open and cache the reply.
const REPLY_HEADERS: [&str; 3] = ["content-type", "ehbp-response-nonce", "cache-control"];

/// The relay could not be set up. Never repeats a URL.
#[derive(Debug, thiserror::Error)]
pub enum PrivateAiStartupError {
	#[error("invalid privacy mode configuration {0}")]
	InvalidConfiguration(&'static str),
}

/// Forwards privacy mode's sealed requests to Serverpod's web server.
#[derive(Clone)]
pub struct PrivateAiRelay(Arc<Relay>);

struct Relay {
	http: Client,
	origin: Url,
}

impl PrivateAiRelay {
	/// The relay for the origin in the environment.
	///
	/// # Errors
	///
	/// When the configured origin is not `https://`, or `http://` to a
	/// loopback address, with nothing after the host.
	pub fn from_env() -> Result<Self, PrivateAiStartupError> {
		let read = |name: &'static str| match std::env::var(name) {
			Ok(value) if value.trim().is_empty() => Ok(None),
			Ok(value) => Ok(Some(value.trim().to_owned())),
			Err(std::env::VarError::NotPresent) => Ok(None),
			Err(std::env::VarError::NotUnicode(_)) => {
				Err(PrivateAiStartupError::InvalidConfiguration(name))
			}
		};
		let (name, origin) = match read(URL)? {
			Some(origin) => (URL, origin),
			None => match read(GATEWAY_URL)? {
				Some(origin) => (GATEWAY_URL, origin),
				None => (URL, DEFAULT_URL.to_owned()),
			},
		};
		Self::new(&origin).ok_or(PrivateAiStartupError::InvalidConfiguration(name))
	}

	/// A relay to the Serverpod web server at `origin`, or `None` when the
	/// origin is not `https://`, or `http://` to a loopback address, with
	/// nothing after the host.
	#[must_use]
	pub fn new(origin: &str) -> Option<Self> {
		let origin = Url::parse(origin).ok()?;
		let loopback = match origin.host()? {
			url::Host::Ipv4(ip) => ip.is_loopback(),
			url::Host::Ipv6(ip) => ip.is_loopback(),
			url::Host::Domain(domain) => domain == "localhost",
		};
		if !(origin.scheme() == "https" || origin.scheme() == "http" && loopback)
			|| !origin.username().is_empty()
			|| origin.password().is_some()
			|| origin.query().is_some()
			|| origin.fragment().is_some()
			|| origin.path() != "/"
		{
			return None;
		}
		let http = Client::builder()
			.redirect(reqwest::redirect::Policy::none())
			.no_proxy()
			.timeout(CALL_TIMEOUT)
			.build()
			.ok()?;
		Some(Self(Arc::new(Relay { http, origin })))
	}

	/// The routes under `/private-ai`.
	pub fn router<S: Clone + Send + Sync + 'static>(self) -> Router<S> {
		Router::new()
			.route(
				CHAT_PATH,
				post(forward).layer(DefaultBodyLimit::max(MAX_CHAT_BYTES)),
			)
			.route(
				TRANSCRIPTION_PATH,
				post(forward).layer(DefaultBodyLimit::max(MAX_AUDIO_BYTES)),
			)
			.route(
				ATTESTATION_PATH,
				get(forward).layer(DefaultBodyLimit::max(0)),
			)
			.with_state(self)
	}
}

async fn forward(
	State(relay): State<PrivateAiRelay>,
	method: Method,
	uri: axum::http::Uri,
	headers: HeaderMap,
	body: Bytes,
) -> Response {
	if headers.contains_key(RELAYED) {
		return status(StatusCode::LOOP_DETECTED);
	}
	let mut target = relay.0.origin.clone();
	target.set_path(uri.path());
	let mut request = relay
		.0
		.http
		.request(method.clone(), target)
		.header(RELAYED, "1");
	for name in REQUEST_HEADERS {
		for value in headers.get_all(name) {
			request = request.header(name, value);
		}
	}
	if method == Method::POST {
		request = request.body(body);
	}
	let Ok(mut reply) = request.send().await else {
		return status(StatusCode::BAD_GATEWAY);
	};
	if reply
		.content_length()
		.is_some_and(|length| length > MAX_REPLY_BYTES as u64)
	{
		return status(StatusCode::BAD_GATEWAY);
	}
	let code = reply.status();
	let mut kept = HeaderMap::new();
	for name in REPLY_HEADERS {
		if let Some(value) = reply.headers().get(name) {
			kept.insert(HeaderName::from_static(name), value.clone());
		}
	}
	let mut bytes = Vec::new();
	loop {
		match reply.chunk().await {
			Ok(Some(chunk)) => {
				if bytes.len() + chunk.len() > MAX_REPLY_BYTES {
					return status(StatusCode::BAD_GATEWAY);
				}
				bytes.extend_from_slice(&chunk);
			}
			Ok(None) => break,
			Err(_) => return status(StatusCode::BAD_GATEWAY),
		}
	}
	let mut response = Response::new(Body::from(bytes));
	*response.status_mut() = code;
	*response.headers_mut() = kept;
	// The reply is sealed or describes the enclave; neither is for a shared
	// cache to keep under another person's request.
	if !response.headers().contains_key("cache-control") {
		response
			.headers_mut()
			.insert("cache-control", HeaderValue::from_static("no-store"));
	}
	response
}

fn status(code: StatusCode) -> Response {
	let mut response = Response::new(Body::empty());
	*response.status_mut() = code;
	response
		.headers_mut()
		.insert("cache-control", HeaderValue::from_static("no-store"));
	response
}

#[cfg(test)]
mod tests;
