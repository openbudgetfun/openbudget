//! A scripted enclave provider, a relay over it, and the people, plans and
//! requests the tests use.

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::body::Bytes;
use axum::body::to_bytes;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::Request;
use axum::http::StatusCode;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentUsageRecord;
use openbudget_db::AgentUsageReservation;
use openbudget_db::Id;
use tower::ServiceExt;

use crate::api::guide::tests::support;
use crate::api::state::BackendState;
use crate::private_ai::PrivateAiRelay;
use crate::private_ai::transport::EnclaveError;
use crate::private_ai::transport::EnclaveRequest;
use crate::private_ai::transport::EnclaveResponse;
use crate::private_ai::transport::EnclaveTransport;

pub const KEY: &str = "tinfoil-test-key";
pub const ENCLAVE: &str = "https://inference.tinfoil.sh";
/// The domain the scripted attestation bundle names.
pub const ENCLAVE_DOMAIN: &str = "inference.tinfoil.sh";

/// An attestation bundle naming `domain`, as the provider serves it.
pub fn bundle(domain: &str) -> Result<EnclaveResponse, EnclaveError> {
	let mut headers = HeaderMap::new();
	headers.insert("content-type", HeaderValue::from_static("application/json"));
	Ok(EnclaveResponse {
		status: 200,
		headers,
		body: Bytes::from(format!(r#"{{"domain":"{domain}","format":"test"}}"#)),
	})
}

pub fn sealed_key() -> String {
	"ab".repeat(32)
}

type Answer = Box<dyn Fn(&EnclaveRequest) -> Result<EnclaveResponse, EnclaveError> + Send + Sync>;

/// Records every request and answers each with `answer`. With a gate, each
/// call waits for a permit before answering, so a test can hold calls in
/// flight.
///
/// Unless built with [`FakeEnclave::attestation`], the attestation fetch the
/// relay makes before forwarding is answered with a bundle naming
/// [`ENCLAVE_DOMAIN`], counted in `bundles`, and kept out of `sent`.
pub struct FakeEnclave {
	pub sent: Mutex<Vec<EnclaveRequest>>,
	pub lookups: Mutex<Vec<String>>,
	pub addresses: Mutex<Vec<IpAddr>>,
	pub entered: AtomicUsize,
	pub bundles: AtomicUsize,
	pub gate: Option<tokio::sync::Semaphore>,
	pub bundle_domain: Mutex<String>,
	intercept_attestation: bool,
	answer: Answer,
}

impl FakeEnclave {
	pub fn answering(answer: impl Fn(&EnclaveRequest) -> Result<EnclaveResponse, EnclaveError> + Send + Sync + 'static) -> Arc<Self> {
		Arc::new(Self::build(answer, None))
	}

	/// Each call waits for a permit from [`FakeEnclave::open`].
	pub fn gated(answer: impl Fn(&EnclaveRequest) -> Result<EnclaveResponse, EnclaveError> + Send + Sync + 'static) -> Arc<Self> {
		Arc::new(Self::build(answer, Some(tokio::sync::Semaphore::new(0))))
	}

	/// Answers every request, attestation fetches included, with `answer`.
	pub fn attestation(answer: impl Fn(&EnclaveRequest) -> Result<EnclaveResponse, EnclaveError> + Send + Sync + 'static) -> Arc<Self> {
		Arc::new(Self {
			intercept_attestation: false,
			..Self::build(answer, None)
		})
	}

	/// Like [`FakeEnclave::attestation`], with each call waiting at the gate.
	pub fn gated_attestation(answer: impl Fn(&EnclaveRequest) -> Result<EnclaveResponse, EnclaveError> + Send + Sync + 'static) -> Arc<Self> {
		Arc::new(Self {
			intercept_attestation: false,
			..Self::build(answer, Some(tokio::sync::Semaphore::new(0)))
		})
	}

	fn build(answer: impl Fn(&EnclaveRequest) -> Result<EnclaveResponse, EnclaveError> + Send + Sync + 'static, gate: Option<tokio::sync::Semaphore>) -> Self {
		Self {
			sent: Mutex::new(Vec::new()),
			lookups: Mutex::new(Vec::new()),
			addresses: Mutex::new(vec!["203.0.113.7".parse().unwrap()]),
			entered: AtomicUsize::new(0),
			bundles: AtomicUsize::new(0),
			gate,
			bundle_domain: Mutex::new(ENCLAVE_DOMAIN.to_owned()),
			intercept_attestation: true,
			answer: Box::new(answer),
		}
	}

	pub fn open(&self, calls: usize) {
		if let Some(gate) = &self.gate {
			gate.add_permits(calls);
		}
	}

	pub fn resolve_to(&self, addresses: Vec<IpAddr>) {
		*self.addresses.lock().unwrap() = addresses;
	}

	pub fn sent_count(&self) -> usize {
		self.sent.lock().unwrap().len()
	}

	pub fn last(&self) -> EnclaveRequest {
		self.sent.lock().unwrap().last().cloned().expect("a request reached the enclave")
	}
}

#[async_trait]
impl EnclaveTransport for FakeEnclave {
	async fn lookup(&self, host: &str) -> std::io::Result<Vec<IpAddr>> {
		self.lookups.lock().unwrap().push(host.to_owned());
		// `resolve_to` scripts the enclave's name; the bundle host stays public.
		if self.intercept_attestation && host == "atc.tinfoil.sh" {
			return Ok(vec!["203.0.113.8".parse().unwrap()]);
		}
		Ok(self.addresses.lock().unwrap().clone())
	}

	async fn send(&self, request: EnclaveRequest) -> Result<EnclaveResponse, EnclaveError> {
		if self.intercept_attestation && request.url.as_str() == crate::private_ai::config::ATTESTATION_URL {
			self.bundles.fetch_add(1, Ordering::SeqCst);
			let domain = self.bundle_domain.lock().unwrap().clone();
			return bundle(&domain);
		}
		self.sent.lock().unwrap().push(request.clone());
		self.entered.fetch_add(1, Ordering::SeqCst);
		if let Some(gate) = &self.gate {
			gate.acquire().await.expect("gate").forget();
		}
		(self.answer)(&request)
	}
}

/// A sealed reply, with the usage header when given.
pub fn sealed(usage: Option<&str>, status: u16) -> Result<EnclaveResponse, EnclaveError> {
	let mut headers = HeaderMap::new();
	headers.insert("content-type", HeaderValue::from_static("application/octet-stream"));
	headers.insert("ehbp-response-nonce", HeaderValue::from_str(&"cd".repeat(32)).unwrap());
	headers.insert("set-cookie", HeaderValue::from_static("upstream=1"));
	if let Some(usage) = usage {
		headers.insert("x-tinfoil-usage-metrics", HeaderValue::from_str(usage).unwrap());
	}
	Ok(EnclaveResponse {
		status,
		headers,
		body: Bytes::from_static(b"sealed-reply"),
	})
}

/// A backend with the enclave key, unless `with_key` is false.
pub async fn state(with_key: bool) -> BackendState {
	support::state_with(move |name| match name {
		"TINFOIL_API_KEY" if with_key => Some(KEY.to_owned()),
		_ => None,
	})
	.await
}

pub async fn person(state: &BackendState) -> (Id<AuthAccount>, String) {
	support::person(state, &format!("{}@openbudget.test", uuid::Uuid::new_v4().simple())).await
}

pub fn router(state: &BackendState, enclave: &Arc<FakeEnclave>) -> Router {
	PrivateAiRelay::with_transport(state.clone(), Arc::clone(enclave) as Arc<dyn EnclaveTransport>).router::<()>()
}

/// A sealed chat request as the device sends it, with a cookie and
/// forwarding headers the relay must drop.
pub fn chat(token: Option<&str>, headers: &[(&str, &str)], bytes: usize) -> Request<Body> {
	request("/private-ai/v1/chat/completions", "deepseek-v4-1-flash", token, headers, bytes)
}

pub fn audio(token: Option<&str>, headers: &[(&str, &str)], bytes: usize) -> Request<Body> {
	request("/private-ai/v1/audio/transcriptions", "whisper-large-v3-turbo", token, headers, bytes)
}

fn request(path: &str, model: &str, token: Option<&str>, headers: &[(&str, &str)], bytes: usize) -> Request<Body> {
	let sealed = sealed_key();
	let mut defaults: Vec<(&str, &str)> = vec![
		("content-type", "application/octet-stream"),
		("ehbp-encapsulated-key", &sealed),
		("x-tinfoil-model", model),
		("x-tinfoil-enclave-url", ENCLAVE),
		("x-tinfoil-max-output-tokens", "100000"),
		("cookie", "session=secret"),
		("x-forwarded-for", "203.0.113.9"),
		("proxy-authorization", "Basic c2VjcmV0"),
	];
	defaults.retain(|(name, _)| !headers.iter().any(|(n, _)| n == name));
	let mut builder = Request::post(path);
	if let Some(token) = token {
		builder = builder.header("authorization", format!("Bearer {token}"));
	}
	for (name, value) in defaults.iter().chain(headers) {
		if !value.is_empty() || *name == "ehbp-encapsulated-key" {
			builder = builder.header(*name, *value);
		}
	}
	builder.body(Body::from(vec![7_u8; bytes])).unwrap()
}

#[derive(Debug)]
pub struct Reply {
	pub status: StatusCode,
	pub headers: HeaderMap,
	pub body: Bytes,
}

impl Reply {
	pub fn text(&self) -> String {
		String::from_utf8_lossy(&self.body).into_owned()
	}
}

pub async fn send(router: &Router, request: Request<Body>) -> Reply {
	let response = router.clone().oneshot(request).await.unwrap();
	let status = response.status();
	let headers = response.headers().clone();
	let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
	Reply { status, headers, body }
}

pub async fn charges(state: &BackendState, user: Id<AuthAccount>) -> Vec<AgentUsageRecord> {
	AgentUsageRecord::query().filter(|r| r.user_id.eq(user)).all(&state.db).await.unwrap()
}

pub async fn holds(state: &BackendState, user: Id<AuthAccount>) -> Vec<AgentUsageReservation> {
	AgentUsageReservation::query().filter(|r| r.user_id.eq(user)).all(&state.db).await.unwrap()
}
