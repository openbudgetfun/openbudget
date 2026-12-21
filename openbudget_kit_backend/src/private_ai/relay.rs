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
//! "Sealed" here means the request carries an EHBP encapsulated key; a
//! device that sends plain bytes under one only exposes its own request.
//! The output cap and the single completion are headers the relay sets and
//! the enclave applies: the relay cannot read the sealed body to check.
//!
//! It adds the provider key, so devices never hold it, and only for an
//! enclave a fetched attestation bundle named. It never logs a body or a
//! header value, and it stores only the charge.
//!
//! Once a request may have reached the enclave, it is charged: what the
//! enclave reports, or the whole hold when the answer is lost, times out,
//! is too large, or a success reports nothing. A request that never left,
//! or one the enclave answered with an error (other than a time-out)
//! without reporting usage, releases its hold, as on the earlier server.

use std::sync::Arc;
use std::time::Duration;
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
use tokio::sync::Mutex;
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
	/// Held across a fetch, so concurrent misses make one provider call.
	attestation: Mutex<Attestation>,
	read_timeout: Duration,
}

#[derive(Default)]
struct Attestation {
	bundle: Option<Bundle>,
	/// When the last fetch failed; answered from until it is old enough.
	failed_at: Option<Instant>,
	/// Enclave domains fetched bundles named, with when each was last named.
	domains: Vec<(String, Instant)>,
}

#[derive(Clone)]
struct Bundle {
	at: Instant,
	body: Bytes,
}

/// Settlement attempts after a call, and the pause before each retry.
const SETTLE_RETRY_DELAYS: [Duration; 3] = [Duration::from_millis(200), Duration::from_secs(1), Duration::from_secs(5)];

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
			attestation: Mutex::new(Attestation::default()),
			read_timeout: config::REQUEST_READ_TIMEOUT,
		}))
	}

	/// The same relay, giving callers `timeout` to send a body.
	#[cfg(test)]
	#[must_use]
	pub(crate) fn read_timeout(self, timeout: Duration) -> Self {
		let relay = Arc::try_unwrap(self.0).unwrap_or_else(|_| panic!("a relay not yet shared"));
		Self(Arc::new(Relay {
			read_timeout: timeout,
			..relay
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
		// Nothing of the body is read until the caller is known to be on the
		// plan and names an enclave the relay attested.
		match crate::billing::includes_privacy(&state.db, user_id, Utc::now()).await {
			Ok(true) => {}
			Ok(false) => return refusal(StatusCode::PAYMENT_REQUIRED, "private_plan_required"),
			Err(_) => {
				eprintln!("private-ai: the plan could not be read");
				return refusal(StatusCode::SERVICE_UNAVAILABLE, "metering_unavailable");
			}
		}
		if !self.attested(&enclave).await {
			return refusal(StatusCode::BAD_REQUEST, "enclave_not_allowed");
		}
		let read = Limited::new(body, kind.max_request_bytes()).collect();
		let body = match tokio::time::timeout(self.0.read_timeout, read).await {
			Ok(Ok(collected)) => collected.to_bytes(),
			Ok(Err(error)) if error.downcast_ref::<LengthLimitError>().is_some() => {
				return refusal(StatusCode::PAYLOAD_TOO_LARGE, "request_too_large");
			}
			Ok(Err(_)) => return refusal(StatusCode::BAD_REQUEST, "request_unreadable"),
			Err(_) => return refusal(StatusCode::REQUEST_TIMEOUT, "request_timeout"),
		};
		if body.is_empty() {
			return refusal(StatusCode::PAYLOAD_TOO_LARGE, "request_too_large");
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

/// What a finished call costs the person.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
	/// Nothing ran: the hold goes back.
	Release,
	/// Charge what the enclave reported, or the whole hold without a report.
	Charge(Option<EnclaveUsage>),
}

/// Decides the charge for what came back from the enclave.
///
/// A request the enclave may have run is charged even when its answer never
/// arrives, because the provider bills OpenBudget for it either way. A
/// usage report naming another model than the one asked for is no report.
fn outcome(model: &str, result: &Result<EnclaveResponse, EnclaveError>) -> Outcome {
	let response = match result {
		Err(EnclaveError::NotSent) => return Outcome::Release,
		Err(EnclaveError::Lost | EnclaveError::TooLarge) => return Outcome::Charge(None),
		Ok(response) => response,
	};
	let reported = response.headers.get(USAGE_HEADER).and_then(|v| v.to_str().ok());
	let usage = EnclaveUsage::parse(reported).filter(|u| u.model.as_deref().is_none_or(|m| m == model));
	// A failure without usage releases the hold, as on the earlier server,
	// except a time-out (408, 504), which may come after the model ran.
	let ok = (200..300).contains(&response.status);
	let timed_out = matches!(response.status, 408 | 504);
	if !ok && !timed_out && usage.is_none() {
		return Outcome::Release;
	}
	Outcome::Charge(usage)
}

impl Call {
	async fn finish(self, result: Result<EnclaveResponse, EnclaveError>) -> Response {
		match outcome(&self.model, &result) {
			Outcome::Release => self.release().await,
			Outcome::Charge(usage) => {
				if !self.settle(usage.as_ref()).await {
					// The enclave has already answered: the person gets the
					// reply and the charge keeps being retried, then the
					// expired-hold sweep charges the whole hold.
					tokio::spawn(self.settle_later(usage));
				}
			}
		}
		match result {
			Ok(response) => reply(response),
			Err(EnclaveError::TooLarge) => refusal(StatusCode::BAD_GATEWAY, "reply_too_large"),
			Err(EnclaveError::NotSent | EnclaveError::Lost) => refusal(StatusCode::BAD_GATEWAY, "enclave_unreachable"),
		}
	}

	async fn settle_later(self, usage: Option<EnclaveUsage>) {
		for delay in SETTLE_RETRY_DELAYS {
			tokio::time::sleep(delay).await;
			if self.settle(usage.as_ref()).await {
				return;
			}
		}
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
/// The body is sealed bytes, served as such whatever the enclave labelled
/// it, so a browser never renders it on OpenBudget's origin.
fn reply(response: EnclaveResponse) -> Response {
	let nonce = response.headers.get(NONCE_HEADER).cloned();
	let mut out = Response::new(Body::from(response.body));
	*out.status_mut() = StatusCode::from_u16(response.status).unwrap_or(StatusCode::BAD_GATEWAY);
	let headers = out.headers_mut();
	headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
	if let Some(nonce) = nonce {
		headers.insert(HeaderName::from_static(NONCE_HEADER), nonce);
	}
	headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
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
		match self.bundle().await {
			Some(bundle) => bundle_response(bundle),
			None => refusal(StatusCode::BAD_GATEWAY, "attestation_unavailable"),
		}
	}

	/// The current bundle: from memory while it is fresh, else fetched once
	/// for every caller waiting. A failed fetch is remembered for
	/// [`config::ATTESTATION_RETRY`], so an outage is not turned into a
	/// provider call per request.
	async fn bundle(&self) -> Option<Bundle> {
		let mut slot = self.0.attestation.lock().await;
		if let Some(bundle) = &slot.bundle
			&& bundle.at.elapsed() < config::ATTESTATION_CACHE
		{
			return Some(bundle.clone());
		}
		if slot.failed_at.is_some_and(|at| at.elapsed() < config::ATTESTATION_RETRY) {
			return None;
		}
		let Some(fetched) = self.fetch_bundle().await else {
			slot.failed_at = Some(Instant::now());
			return None;
		};
		slot.failed_at = None;
		let now = Instant::now();
		slot.domains.retain(|(_, at)| at.elapsed() < config::ATTESTED_DOMAIN_GRACE);
		if let Some(domain) = bundle_domain(&fetched.body) {
			slot.domains.retain(|(known, _)| *known != domain);
			slot.domains.push((domain, now));
		}
		slot.bundle = Some(fetched.clone());
		Some(fetched)
	}

	async fn fetch_bundle(&self) -> Option<Bundle> {
		let url = Url::parse(config::ATTESTATION_URL).ok()?;
		let pinned = checked_addresses(self.0.transport.as_ref(), &url).await?;
		let request = EnclaveRequest {
			method: Method::GET,
			url,
			headers: vec![(header::ACCEPT, HeaderValue::from_static("application/json"))],
			body: Bytes::new(),
			timeout: config::ATTESTATION_TIMEOUT,
			max_response_bytes: config::MAX_ATTESTATION_BYTES,
			pinned,
		};
		match self.0.transport.send(request).await {
			Ok(response) if response.status == 200 => Some(Bundle {
				at: Instant::now(),
				body: response.body,
			}),
			_ => None,
		}
	}

	/// Whether `enclave` is a domain a bundle the relay fetched named, the
	/// only hosts the provider key is sent to. Reads the bundle first when
	/// none is fresh, as the device did before it sealed anything.
	async fn attested(&self, enclave: &Url) -> bool {
		let Some(host) = enclave.host_str().map(str::to_ascii_lowercase) else {
			return false;
		};
		let _ = self.bundle().await;
		let slot = self.0.attestation.lock().await;
		slot.domains
			.iter()
			.any(|(domain, at)| *domain == host && at.elapsed() < config::ATTESTED_DOMAIN_GRACE)
	}
}

/// The enclave domain a bundle names, when it is one the relay may call.
fn bundle_domain(body: &[u8]) -> Option<String> {
	let value: serde_json::Value = serde_json::from_slice(body).ok()?;
	let domain = value.get("domain")?.as_str()?.trim().to_ascii_lowercase();
	config::enclave_url(&format!("https://{domain}"))?;
	Some(domain)
}

fn bundle_response(bundle: Bundle) -> Response {
	let mut response = Response::new(Body::from(bundle.body));
	let headers = response.headers_mut();
	// The bundle is JSON whatever the provider labelled it, so a browser
	// opening this URL never renders it.
	headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
	headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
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
	headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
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
