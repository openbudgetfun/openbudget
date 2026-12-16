//! Privacy mode's relay, reached at the app's own address.
//!
//! Sealed chat completions and audio transcriptions fail closed (`503 Service
//! Unavailable`) until the native backend implements local session
//! authorization, entitlement/allowance enforcement, and separate server-held
//! provider credentials. Client `Authorization` and cookie headers are never
//! forwarded upstream.
//!
//! Only `GET /private-ai/attestation` forwards public, unauthenticated enclave
//! attestation reads to the configured upstream origin.
//!
//! Configuration, optional:
//!
//! - `OPENBUDGET_PRIVATE_AI_URL`: the enclave upstream origin (defaults to
//!   `https://api.tinfoil.sh`).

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
const DEFAULT_URL: &str = "https://api.tinfoil.sh";

/// Marks a request this route sent, so a deployment that points the relay
/// back at this server answers once instead of forwarding forever.
const RELAYED: &str = "x-openbudget-relayed";

/// Maximum attestation response payload size (4 MiB).
const MAX_REPLY_BYTES: usize = 4 * 1024 * 1024;
/// A long answer with several thousand tokens can take a while.
const CALL_TIMEOUT: Duration = Duration::from_secs(180);
/// JSON error payload returned while chat and transcription fail closed.
const UNAVAILABLE_BODY: &str = r#"{"error":"private_ai_unavailable"}"#;

/// Request headers forwarded for public enclave attestation reads only.
/// Credentials (`authorization`, `proxy-authorization`, `cookie`, etc.) are
/// never forwarded upstream.
const ATTESTATION_REQUEST_HEADERS: [&str; 3] = [
	"accept",
	"tinfoil-sdk",
	"tinfoil-sdk-version",
];

/// Reply headers the browser needs to read and cache the attestation bundle.
const REPLY_HEADERS: [&str; 2] = ["content-type", "cache-control"];

/// The relay could not be set up. Never repeats a URL.
#[derive(Debug, thiserror::Error)]
pub enum PrivateAiStartupError {
	#[error("invalid privacy mode configuration {0}")]
	InvalidConfiguration(&'static str),
}

/// Serves `/private-ai/*`: fails closed on chat and transcription, and
/// forwards unauthenticated public enclave attestation reads.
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
		let origin = read(URL)?.unwrap_or_else(|| DEFAULT_URL.to_owned());
		Self::new(&origin).ok_or(PrivateAiStartupError::InvalidConfiguration(URL))
	}

	/// A relay to the enclave upstream at `origin`, or `None` when the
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
	///
	/// Chat completions and audio transcriptions fail closed until local
	/// authorization and separate server-held provider credentials are in place.
	pub fn router<S: Clone + Send + Sync + 'static>(self) -> Router<S> {
		Router::new()
			.route(CHAT_PATH, post(disabled))
			.route(TRANSCRIPTION_PATH, post(disabled))
			.route(
				ATTESTATION_PATH,
				get(forward).layer(DefaultBodyLimit::max(0)),
			)
			.with_state(self)
	}
}

async fn disabled() -> Response {
	unavailable()
}

async fn forward(
	State(relay): State<PrivateAiRelay>,
	method: Method,
	uri: axum::http::Uri,
	headers: HeaderMap,
	_body: Bytes,
) -> Response {
	if method != Method::GET || uri.path() != ATTESTATION_PATH {
		return unavailable();
	}
	if headers.contains_key(RELAYED) {
		return status(StatusCode::LOOP_DETECTED);
	}
	let mut target = relay.0.origin.clone();
	target.set_path(ATTESTATION_PATH);
	let mut request = relay
		.0
		.http
		.request(Method::GET, target)
		.header(RELAYED, "1");
	for name in ATTESTATION_REQUEST_HEADERS {
		for value in headers.get_all(name) {
			request = request.header(name, value);
		}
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
	// The reply describes the enclave; do not let a shared cache retain it
	// without an explicit upstream cache-control directive.
	if !response.headers().contains_key("cache-control") {
		response
			.headers_mut()
			.insert("cache-control", HeaderValue::from_static("no-store"));
	}
	response
}

fn unavailable() -> Response {
	let mut response = Response::new(Body::from(UNAVAILABLE_BODY));
	*response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
	let headers = response.headers_mut();
	headers.insert("content-type", HeaderValue::from_static("application/json"));
	headers.insert("cache-control", HeaderValue::from_static("no-store"));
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
