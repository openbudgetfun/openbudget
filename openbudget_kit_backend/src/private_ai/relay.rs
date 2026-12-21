//! Forwards sealed requests to an attested enclave and meters them.
//!
//! The device encrypts each request to a key it has checked belongs to an
//! attested enclave (EHBP, HPKE), so the relay forwards bytes it cannot
//! open. What it can see, and what it does with it:
//!
//! - who is asking, so it can check the plan and the allowance;
//! - the model, the output cap and the enclave host, from headers it
//!   enforces;
//! - the body size, to size the allowance hold;
//! - the usage the enclave reports, to charge the allowance.
//!
//! It adds the provider key, so devices never hold it. It never logs a body
//! or a header value, and it stores only the charge.

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Instant;

use axum::Router;
use axum::body::Body;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::HeaderName;
use axum::http::HeaderValue;
use axum::http::Method;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::Response;
use axum::routing::get;
use axum::routing::post;
use chrono::Utc;
use http_body_util::BodyExt;
use http_body_util::LengthLimitError;
use http_body_util::Limited;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Id;
use url::Url;
use uuid::Uuid;

use super::config;
use super::config::ModelRate;
use super::metrics;
use super::metrics::EnclaveUsage;
use super::transport::EnclaveError;
use super::transport::EnclaveRequest;
use super::transport::EnclaveResponse;
use super::transport::EnclaveTransport;
use super::transport::HttpEnclave;
use super::transport::checked_addresses;
use crate::api::guide::completions::CompletionUsage;
use crate::api::guide::usage;
use crate::api::guide::usage::Charge;
use crate::api::guide::usage::Purpose;
use crate::api::guide::usage::UsageError;
use crate::api::state::BackendState;

/// Where the browser sends sealed chat requests.
pub const CHAT_PATH: &str = "/private-ai/v1/chat/completions";
/// Where the browser sends sealed recordings to be written out.
pub const TRANSCRIPTION_PATH: &str = "/private-ai/v1/audio/transcriptions";
/// Where the browser reads the enclave's attestation bundle.
pub const ATTESTATION_PATH: &str = "/private-ai/attestation";

/// The paths on the enclave, as the earlier relay forwarded them.
const ENCLAVE_CHAT_PATH: &str = "/v1/chat/completions";
const ENCLAVE_AUDIO_PATH: &str = "/v1/audio/transcriptions";

const USAGE_HEADER: &str = "x-tinfoil-usage-metrics";
const NONCE_HEADER: &str = "ehbp-response-nonce";

/// Serves `/private-ai/*` for signed-in people on the Private plan.
#[derive(Clone)]
pub struct PrivateAiRelay(Arc<Relay>);

struct Relay {
	state: BackendState,
	transport: Arc<dyn EnclaveTransport>,
	attestation: Mutex<Option<Bundle>>,
}

#[derive(Clone)]
struct Bundle {
	at: Instant,
	body: Bytes,
	content_type: HeaderValue,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
	Chat,
	Audio,
}

impl Kind {
	fn max_request_bytes(self) -> usize {
		match self {
			Self::Chat => config::MAX_CHAT_REQUEST_BYTES,
			Self::Audio => config::MAX_AUDIO_REQUEST_BYTES,
		}
	}

	fn enclave_path(self) -> &'static str {
		match self {
			Self::Chat => ENCLAVE_CHAT_PATH,
			Self::Audio => ENCLAVE_AUDIO_PATH,
		}
	}
}

impl PrivateAiRelay {
	/// The relay for this server, calling the provider over the network.
	#[must_use]
	pub fn from_state(state: BackendState) -> Self {
		Self::with_transport(state, Arc::new(HttpEnclave))
	}

	/// The relay calling the provider through `transport`.
	#[must_use]
	pub(crate) fn with_transport(state: BackendState, transport: Arc<dyn EnclaveTransport>) -> Self {
		Self(Arc::new(Relay {
			state,
			transport,
			attestation: Mutex::new(None),
		}))
	}

	/// The routes under `/private-ai`. The app's enclave client calls them
	/// from the browser, so they answer CORS preflights; they authenticate
	/// with a bearer token and no cookies, so any origin may call them.
	pub fn router<S: Clone + Send + Sync + 'static>(self) -> Router<S> {
		Router::new()
			.route(CHAT_PATH, post(chat).options(preflight))
			.route(TRANSCRIPTION_PATH, post(audio).options(preflight))
			.route(ATTESTATION_PATH, get(attestation).options(preflight))
			.with_state(self)
	}
}

async fn chat(State(relay): State<PrivateAiRelay>, headers: HeaderMap, body: Body) -> Response {
	relay.forward(Kind::Chat, &headers, body).await
}

async fn audio(State(relay): State<PrivateAiRelay>, headers: HeaderMap, body: Body) -> Response {
	relay.forward(Kind::Audio, &headers, body).await
}

async fn preflight() -> Response {
	let mut response = Response::new(Body::empty());
	*response.status_mut() = StatusCode::NO_CONTENT;
	cors(response.headers_mut());
	response
}

/// A trimmed request header, or empty.
fn header_text<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
	headers.get(name).and_then(|v| v.to_str().ok()).map_or("", str::trim)
}

/// The encapsulated key of an EHBP-sealed body: 32 bytes as hex.
fn is_sealed_key(value: &str) -> bool {
	value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The output cap the device asked for, never above the relay's.
fn output_cap(headers: &HeaderMap) -> i64 {
	match header_text(headers, "x-tinfoil-max-output-tokens").parse::<i64>() {
		Ok(asked) if asked > 0 => asked.min(config::MAX_OUTPUT_TOKENS),
		_ => config::MAX_OUTPUT_TOKENS,
	}
}

impl PrivateAiRelay {
	async fn forward(&self, kind: Kind, headers: &HeaderMap, body: Body) -> Response {
		let state = &self.0.state;
		let Ok(user_id) = state.authenticate(headers).await else {
			return refusal(StatusCode::UNAUTHORIZED, "sign_in_required");
		};
		let Some(api_key) = config::api_key(state) else {
			return refusal(StatusCode::SERVICE_UNAVAILABLE, "private_ai_unavailable");
		};
		let model = header_text(headers, "x-tinfoil-model").to_owned();
		let rate = match kind {
			Kind::Chat => config::chat_rate(&model),
			Kind::Audio => None,
		};
		let allowed = match kind {
			Kind::Chat => rate.is_some(),
			Kind::Audio => config::AUDIO_MODELS.contains(&model.as_str()),
		};
		if !allowed {
			return refusal(StatusCode::BAD_REQUEST, "model_not_allowed");
		}
		let Some(enclave) = config::enclave_url(header_text(headers, "x-tinfoil-enclave-url")) else {
			return refusal(StatusCode::BAD_REQUEST, "enclave_not_allowed");
		};
		let sealed_key = header_text(headers, "ehbp-encapsulated-key").to_owned();
		if !is_sealed_key(&sealed_key) {
			// Privacy mode only forwards sealed bodies; a plain one would be
			// readable here, which is exactly what the person paid to avoid.
			return refusal(StatusCode::BAD_REQUEST, "sealed_body_required");
		}
		let body = match Limited::new(body, kind.max_request_bytes()).collect().await {
			Ok(collected) => collected.to_bytes(),
			Err(error) if error.downcast_ref::<LengthLimitError>().is_some() => {
				return refusal(StatusCode::PAYLOAD_TOO_LARGE, "request_too_large");
			}
			Err(_) => return refusal(StatusCode::BAD_REQUEST, "request_unreadable"),
		};
		if body.is_empty() {
			return refusal(StatusCode::PAYLOAD_TOO_LARGE, "request_too_large");
		}
		match crate::billing::includes_privacy(&state.db, user_id, Utc::now()).await {
			Ok(true) => {}
			Ok(false) => return refusal(StatusCode::PAYMENT_REQUIRED, "private_plan_required"),
			Err(_) => {
				eprintln!("private-ai: the plan could not be read");
				return refusal(StatusCode::SERVICE_UNAVAILABLE, "metering_unavailable");
			}
		}
		let Some(pinned) = checked_addresses(self.0.transport.as_ref(), &enclave).await else {
			return refusal(StatusCode::BAD_GATEWAY, "enclave_unreachable");
		};

		let hold = match (kind, rate) {
			(Kind::Chat, Some(rate)) => metrics::chat_hold_micro_usd(rate, body.len()),
			_ => config::AUDIO_HOLD_MICRO_USD,
		};
		let attempt = Uuid::new_v4();
		if let Err(error) = usage::reserve(&state.db, attempt, user_id, Purpose::PrivateAi, Some(hold), Utc::now()).await {
			return match error {
				UsageError::Api(e) if e.code == "AgentAllowanceExhaustedException" => {
					refusal(StatusCode::TOO_MANY_REQUESTS, "allowance_exhausted")
				}
				UsageError::Api(e) if e.code == "EntitlementRequiredException" => {
					refusal(StatusCode::PAYMENT_REQUIRED, "private_plan_required")
				}
				_ => {
					eprintln!("private-ai: the allowance hold could not be taken");
					refusal(StatusCode::SERVICE_UNAVAILABLE, "metering_unavailable")
				}
			};
		}

		let mut url = enclave;
		url.set_path(kind.enclave_path());
		let request = upstream_request(url, headers, &api_key, &sealed_key, &model, body, pinned);
		let call = Call {
			state: state.clone(),
			attempt,
			user_id,
			model,
			rate,
			hold,
		};
		// The call and its settlement run on their own, so a person who
		// closes the page mid-call is still charged what the enclave billed
		// and the hold does not linger until it expires.
		let transport = Arc::clone(&self.0.transport);
		let task = tokio::spawn(async move {
			let outcome = transport.send(request).await;
			call.finish(outcome).await
		});
		task.await.unwrap_or_else(|_| {
			eprintln!("private-ai: a relayed call stopped");
			refusal(StatusCode::BAD_GATEWAY, "enclave_unreachable")
		})
	}
}

/// The request the enclave receives: only the headers the relay chose, the
/// provider key, and the sealed bytes. Nothing the caller sent as a
/// credential, cookie or forwarding header goes on.
fn upstream_request(
	url: Url,
	headers: &HeaderMap,
	api_key: &str,
	sealed_key: &str,
	model: &str,
	body: Bytes,
	pinned: Vec<std::net::IpAddr>,
) -> EnclaveRequest {
	let pass = |name: &str, fallback: &'static str| {
		headers
			.get(name)
			.cloned()
			.unwrap_or_else(|| HeaderValue::from_static(fallback))
	};
	let text = |value: &str| HeaderValue::from_str(value).unwrap_or_else(|_| HeaderValue::from_static(""));
	let mut authorization = text(&format!("Bearer {api_key}"));
	authorization.set_sensitive(true);
	EnclaveRequest {
		method: Method::POST,
		url,
		headers: vec![
			(header::AUTHORIZATION, authorization),
			(header::CONTENT_TYPE, pass("content-type", "application/octet-stream")),
			(header::ACCEPT, pass("accept", "application/json")),
			(HeaderName::from_static("ehbp-encapsulated-key"), text(sealed_key)),
			(HeaderName::from_static("x-tinfoil-model"), text(model)),
			(
				HeaderName::from_static("x-tinfoil-max-output-tokens"),
				text(&output_cap(headers).to_string()),
			),
			(HeaderName::from_static("x-tinfoil-completion-count"), HeaderValue::from_static("1")),
			(HeaderName::from_static("x-tinfoil-request-usage-metrics"), HeaderValue::from_static("true")),
		],
		body,
		timeout: config::UPSTREAM_TIMEOUT,
		max_response_bytes: config::MAX_RESPONSE_BYTES,
		pinned,
	}
}

/// One metered call, settled once whatever the enclave answers.
struct Call {
	state: BackendState,
	attempt: Uuid,
	user_id: Id<AuthAccount>,
	model: String,
	rate: Option<ModelRate>,
	hold: i64,
}

impl Call {
	async fn finish(self, outcome: Result<EnclaveResponse, EnclaveError>) -> Response {
		let response = match outcome {
			Ok(response) => response,
			Err(error) => {
				self.release().await;
				return match error {
					EnclaveError::TooLarge => refusal(StatusCode::BAD_GATEWAY, "reply_too_large"),
					EnclaveError::Unreachable => refusal(StatusCode::BAD_GATEWAY, "enclave_unreachable"),
				};
			}
		};
		let reported = response.headers.get(USAGE_HEADER).and_then(|v| v.to_str().ok());
		let usage = EnclaveUsage::parse(reported);
		let ok = (200..300).contains(&response.status);
		if !ok && usage.is_none() {
			self.release().await;
		} else if !self.settle(usage.as_ref()).await {
			return refusal(StatusCode::SERVICE_UNAVAILABLE, "metering_unavailable");
		}
		reply(response)
	}

	async fn settle(&self, usage: Option<&EnclaveUsage>) -> bool {
		let cost = metrics::charge_micro_usd(usage, self.rate, self.hold);
		let charge = Charge {
			usage: CompletionUsage {
				prompt_tokens: usage.map_or(0, |u| u.prompt_tokens),
				cached_tokens: 0,
				completion_tokens: usage.map_or(0, |u| u.completion_tokens),
			},
			conversation_id: None,
			provider: "enclave",
			model: Some(&self.model),
			cost_micro_usd: Some(cost),
		};
		let settled = usage::settle(&self.state.db, self.attempt, self.user_id, Purpose::PrivateAi, charge, Utc::now()).await;
		if settled.is_err() {
			eprintln!("private-ai: usage could not be settled attempt={}", self.attempt);
		}
		settled.is_ok()
	}

	async fn release(&self) {
		if usage::release(&self.state.db, self.attempt, self.user_id, Purpose::PrivateAi).await.is_err() {
			eprintln!("private-ai: a hold could not be released attempt={}", self.attempt);
		}
	}
}

/// The enclave's answer, passed back with only the headers the device needs.
fn reply(response: EnclaveResponse) -> Response {
	let content_type = response
		.headers
		.get(header::CONTENT_TYPE)
		.cloned()
		.unwrap_or_else(|| HeaderValue::from_static("application/octet-stream"));
	let nonce = response.headers.get(NONCE_HEADER).cloned();
	let mut out = Response::new(Body::from(response.body));
	*out.status_mut() = StatusCode::from_u16(response.status).unwrap_or(StatusCode::BAD_GATEWAY);
	let headers = out.headers_mut();
	headers.insert(header::CONTENT_TYPE, content_type);
	if let Some(nonce) = nonce {
		headers.insert(HeaderName::from_static(NONCE_HEADER), nonce);
	}
	headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	cors(headers);
	out
}

async fn attestation(State(relay): State<PrivateAiRelay>) -> Response {
	relay.attestation().await
}

impl PrivateAiRelay {
	/// Passes the provider's attestation bundle through, so the browser can
	/// verify the enclave without calling a third party first.
	///
	/// The relay cannot forge it: the bundle is signed by the hardware vendor
	/// and checked on the device. A short cache keeps the provider from being
	/// called for every page load.
	async fn attestation(&self) -> Response {
		if config::api_key(&self.0.state).is_none() {
			return refusal(StatusCode::SERVICE_UNAVAILABLE, "private_ai_unavailable");
		}
		let cached = self.0.attestation.lock().ok().and_then(|slot| slot.clone());
		if let Some(bundle) = cached
			&& bundle.at.elapsed() < config::ATTESTATION_CACHE
		{
			return bundle_response(bundle);
		}
		let Ok(url) = Url::parse(config::ATTESTATION_URL) else {
			return refusal(StatusCode::BAD_GATEWAY, "attestation_unavailable");
		};
		let Some(pinned) = checked_addresses(self.0.transport.as_ref(), &url).await else {
			return refusal(StatusCode::BAD_GATEWAY, "attestation_unavailable");
		};
		let request = EnclaveRequest {
			method: Method::GET,
			url,
			headers: vec![(header::ACCEPT, HeaderValue::from_static("application/json"))],
			body: Bytes::new(),
			timeout: config::ATTESTATION_TIMEOUT,
			max_response_bytes: config::MAX_ATTESTATION_BYTES,
			pinned,
		};
		let response = match self.0.transport.send(request).await {
			Ok(response) if response.status == 200 => response,
			_ => return refusal(StatusCode::BAD_GATEWAY, "attestation_unavailable"),
		};
		let bundle = Bundle {
			at: Instant::now(),
			content_type: response
				.headers
				.get(header::CONTENT_TYPE)
				.cloned()
				.unwrap_or_else(|| HeaderValue::from_static("application/json")),
			body: response.body,
		};
		if let Ok(mut slot) = self.0.attestation.lock() {
			*slot = Some(bundle.clone());
		}
		bundle_response(bundle)
	}
}

fn bundle_response(bundle: Bundle) -> Response {
	let mut response = Response::new(Body::from(bundle.body));
	let headers = response.headers_mut();
	headers.insert(header::CONTENT_TYPE, bundle.content_type);
	headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=300"));
	cors(headers);
	response
}

/// An answer from the relay itself, never from the enclave.
fn refusal(status: StatusCode, code: &'static str) -> Response {
	let mut response = Response::new(Body::from(format!(r#"{{"error":"{code}"}}"#)));
	*response.status_mut() = status;
	let headers = response.headers_mut();
	headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
	headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	cors(headers);
	response
}

fn cors(headers: &mut HeaderMap) {
	headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
	headers.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, OPTIONS"));
	headers.insert(
		header::ACCESS_CONTROL_ALLOW_HEADERS,
		HeaderValue::from_static(
			"authorization, content-type, accept, ehbp-encapsulated-key, x-tinfoil-enclave-url, x-tinfoil-model, x-tinfoil-max-output-tokens",
		),
	);
	headers.insert(header::ACCESS_CONTROL_EXPOSE_HEADERS, HeaderValue::from_static("ehbp-response-nonce"));
	headers.insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
}
