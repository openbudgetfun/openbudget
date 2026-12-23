//! The only path from a guide turn to a model provider.
//!
//! Every outbound byte of the Money guide goes through [`GuideTransport`]:
//! the name lookup the egress guard checks, and one HTTPS POST. Production
//! uses [`HttpTransport`]; tests install a scripted fake with [`install`],
//! so no test touches the network.

use std::collections::HashMap;
use std::net::IpAddr;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::RwLock;
use std::sync::Weak;
use std::time::Duration;

use async_trait::async_trait;
use url::Url;

use crate::api::state::BackendState;

/// One completion request, ready to send.
#[derive(Clone)]
pub struct ProviderRequest {
	pub url: Url,
	/// Sent only as `Authorization: Bearer`, to the provider that issued it.
	pub api_key: String,
	pub body: Vec<u8>,
	pub timeout: Duration,
	/// The addresses the egress guard checked for the URL's host. When set,
	/// the connection goes to one of these and nowhere else, so a DNS answer
	/// that changes after the check cannot redirect the call.
	pub pinned: Option<Vec<IpAddr>>,
}

impl std::fmt::Debug for ProviderRequest {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("ProviderRequest")
			.field("url", &self.url.as_str())
			.field("api_key", &"[redacted]")
			.field("body_bytes", &self.body.len())
			.finish_non_exhaustive()
	}
}

/// What the provider answered: its status and the whole body.
#[derive(Clone, Debug)]
pub struct ProviderResponse {
	pub status: u16,
	pub body: Vec<u8>,
	/// How long a busy provider asks to wait, when it says so in seconds.
	pub retry_after: Option<Duration>,
}

/// Why a request produced no response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
	/// The provider did not finish answering within the request's timeout.
	Timeout,
	/// The request failed before a response arrived. Never carries the key.
	Failed(String),
}

/// Name resolution and one POST to a provider.
#[async_trait]
pub trait GuideTransport: Send + Sync {
	/// The addresses `host` resolves to.
	async fn lookup(&self, host: &str) -> std::io::Result<Vec<IpAddr>>;

	/// Sends `request` without following redirects.
	async fn post(&self, request: ProviderRequest) -> Result<ProviderResponse, TransportError>;
}

/// The production transport: system DNS and `reqwest` over rustls.
pub struct HttpTransport;

#[async_trait]
impl GuideTransport for HttpTransport {
	async fn lookup(&self, host: &str) -> std::io::Result<Vec<IpAddr>> {
		let addrs = tokio::net::lookup_host((host, 443)).await?;
		Ok(addrs.map(|addr| addr.ip()).collect())
	}

	async fn post(&self, request: ProviderRequest) -> Result<ProviderResponse, TransportError> {
		// A provider that redirects is not the endpoint it was checked as, so
		// the request never follows one; a 3xx fails the status check.
		let mut builder = reqwest::Client::builder()
			.redirect(reqwest::redirect::Policy::none())
			.timeout(request.timeout);
		if let (Some(addrs), Some(host)) = (&request.pinned, request.url.host_str()) {
			let port = request.url.port_or_known_default().unwrap_or(443);
			let sockets: Vec<SocketAddr> = addrs.iter().map(|ip| SocketAddr::new(*ip, port)).collect();
			builder = builder.resolve_to_addrs(host, &sockets);
		}
		let client = builder
			.build()
			.map_err(|error| TransportError::Failed(error.without_url().to_string()))?;
		let send = async {
			let response = client
				.post(request.url.clone())
				.header("Authorization", format!("Bearer {}", request.api_key))
				.header("Content-Type", "application/json")
				.header("Accept", "application/json")
				.body(request.body)
				.send()
				.await?;
			let status = response.status().as_u16();
			let retry_after = response
				.headers()
				.get("Retry-After")
				.and_then(|value| value.to_str().ok()?.trim().parse().ok())
				.map(Duration::from_secs);
			let body = response.bytes().await?.to_vec();
			Ok::<_, reqwest::Error>(ProviderResponse { status, body, retry_after })
		};
		match tokio::time::timeout(request.timeout, send).await {
			Err(_) => Err(TransportError::Timeout),
			Ok(Err(error)) if error.is_timeout() => Err(TransportError::Timeout),
			Ok(Err(error)) => Err(TransportError::Failed(error.without_url().to_string())),
			Ok(Ok(response)) => Ok(response),
		}
	}
}

type Installed = (Weak<[u8; 32]>, Arc<dyn GuideTransport>);

/// Transports installed for one backend state, keyed by the address of the
/// state's signing key. The weak reference tells a live state from a
/// dropped one whose address was reused.
static INSTALLED: LazyLock<RwLock<HashMap<usize, Installed>>> =
	LazyLock::new(|| RwLock::new(HashMap::new()));

fn key(state: &BackendState) -> usize {
	Arc::as_ptr(&state.signing_key) as usize
}

/// Routes every guide call of `state` (and its clones) through `transport`.
/// Tests use it to script the provider; production never calls it.
pub fn install(state: &BackendState, transport: Arc<dyn GuideTransport>) {
	if let Ok(mut map) = INSTALLED.write() {
		map.retain(|_, (weak, _)| weak.strong_count() > 0);
		map.insert(key(state), (Arc::downgrade(&state.signing_key), transport));
	}
}

/// The transport for `state`: the installed one, or [`HttpTransport`].
pub fn for_state(state: &BackendState) -> Arc<dyn GuideTransport> {
	if let Ok(map) = INSTALLED.read()
		&& let Some((weak, transport)) = map.get(&key(state))
		&& weak.upgrade().is_some_and(|live| Arc::ptr_eq(&live, &state.signing_key))
	{
		return Arc::clone(transport);
	}
	Arc::new(HttpTransport)
}
