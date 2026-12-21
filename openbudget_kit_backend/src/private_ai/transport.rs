//! The only path from the relay to the enclave provider.
//!
//! Every outbound request goes through [`EnclaveTransport`]: a name lookup
//! the egress guard checks, then one request pinned to the addresses it
//! checked. Production uses [`HttpEnclave`]; tests pass a scripted fake, so
//! no test touches the network.

use std::net::IpAddr;
use std::net::SocketAddr;
use std::time::Duration;

use async_trait::async_trait;
use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::http::HeaderName;
use axum::http::HeaderValue;
use axum::http::Method;
use url::Url;

use crate::api::guide::egress;

/// One request to the provider, ready to send.
#[derive(Clone)]
pub struct EnclaveRequest {
	pub method: Method,
	pub url: Url,
	/// The complete header list: nothing else is added but the host.
	pub headers: Vec<(HeaderName, HeaderValue)>,
	/// Sealed bytes the relay cannot read.
	pub body: Bytes,
	pub timeout: Duration,
	/// The reply is refused once it grows past this many bytes.
	pub max_response_bytes: usize,
	/// The addresses the egress guard checked for the URL's host; the
	/// connection goes to one of these and nowhere else.
	pub pinned: Vec<IpAddr>,
}

impl std::fmt::Debug for EnclaveRequest {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		// Header values carry the provider key; the body is sealed.
		f.debug_struct("EnclaveRequest")
			.field("method", &self.method)
			.field("url", &self.url.as_str())
			.field("headers", &self.headers.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>())
			.field("body_bytes", &self.body.len())
			.finish_non_exhaustive()
	}
}

/// What the provider answered.
#[derive(Clone, Debug)]
pub struct EnclaveResponse {
	pub status: u16,
	pub headers: HeaderMap,
	pub body: Bytes,
}

/// Why a request produced no usable response.
///
/// The relay charges by this: a request that never left costs nothing,
/// while one the provider may already have run is charged its whole hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnclaveError {
	/// No connection was made, so no request byte reached the provider: the
	/// name did not resolve, the connection or the TLS handshake failed or
	/// timed out.
	NotSent,
	/// The request may have reached the provider, but no complete answer
	/// came back: it timed out or broke after the connection was made.
	Lost,
	/// The reply was larger than the request allowed.
	TooLarge,
}

/// Name resolution and one request to the provider.
#[async_trait]
pub trait EnclaveTransport: Send + Sync {
	/// The addresses `host` resolves to.
	async fn lookup(&self, host: &str) -> std::io::Result<Vec<IpAddr>>;

	/// Sends `request` without following redirects.
	async fn send(&self, request: EnclaveRequest) -> Result<EnclaveResponse, EnclaveError>;
}

/// Resolves `url`'s host and returns its addresses when every one is public,
/// the guide's egress rule: a provider name that resolves into this
/// server's own network is never called.
pub async fn checked_addresses(transport: &dyn EnclaveTransport, url: &Url) -> Option<Vec<IpAddr>> {
	let host = url.host_str()?;
	egress::check_host_name(host).ok()?;
	let addresses = transport.lookup(host).await.ok()?;
	if addresses.is_empty() || addresses.iter().any(|a| egress::is_internal(*a)) {
		return None;
	}
	Some(addresses)
}

/// How long making the connection may take, TLS included.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// The production transport: system DNS and `reqwest` over rustls.
pub struct HttpEnclave;

#[async_trait]
impl EnclaveTransport for HttpEnclave {
	async fn lookup(&self, host: &str) -> std::io::Result<Vec<IpAddr>> {
		let addresses = tokio::net::lookup_host((host, 443)).await?;
		Ok(addresses.map(|address| address.ip()).collect())
	}

	async fn send(&self, request: EnclaveRequest) -> Result<EnclaveResponse, EnclaveError> {
		let host = request.url.host_str().ok_or(EnclaveError::NotSent)?.to_owned();
		let port = request.url.port_or_known_default().unwrap_or(443);
		let sockets: Vec<SocketAddr> = request.pinned.iter().map(|ip| SocketAddr::new(*ip, port)).collect();
		let client = reqwest::Client::builder()
			.redirect(reqwest::redirect::Policy::none())
			.no_proxy()
			// A connection that cannot be made in this time fails as not
			// sent, before the request's own time limit could charge it.
			.connect_timeout(CONNECT_TIMEOUT.min(request.timeout))
			.timeout(request.timeout)
			.resolve_to_addrs(&host, &sockets)
			.build()
			.map_err(|_| EnclaveError::NotSent)?;
		let mut outgoing = client.request(request.method.clone(), request.url.clone());
		for (name, value) in &request.headers {
			outgoing = outgoing.header(name, value);
		}
		let send = async {
			let mut response = outgoing.body(request.body.clone()).send().await.map_err(|error| {
				// Only a failure to connect proves nothing was sent.
				if error.is_connect() {
					EnclaveError::NotSent
				} else {
					EnclaveError::Lost
				}
			})?;
			if response.content_length().is_some_and(|length| length > request.max_response_bytes as u64) {
				return Err(EnclaveError::TooLarge);
			}
			let status = response.status().as_u16();
			let headers = response.headers().clone();
			let mut body = Vec::new();
			while let Some(chunk) = response.chunk().await.map_err(|_| EnclaveError::Lost)? {
				if body.len() + chunk.len() > request.max_response_bytes {
					return Err(EnclaveError::TooLarge);
				}
				body.extend_from_slice(&chunk);
			}
			Ok(EnclaveResponse {
				status,
				headers,
				body: Bytes::from(body),
			})
		};
		tokio::time::timeout(request.timeout, send)
			.await
			.unwrap_or(Err(EnclaveError::Lost))
	}
}
