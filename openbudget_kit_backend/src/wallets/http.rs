//! One small HTTP seam for every wallet vendor client, so tests run without
//! the network and record exactly what would have been sent.

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;

/// One outbound request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpRequest {
	pub method: &'static str,
	pub url: String,
	pub headers: Vec<(String, String)>,
	pub body: Option<String>,
	pub timeout: Duration,
}

impl HttpRequest {
	pub fn get(url: impl Into<String>, timeout: Duration) -> Self {
		Self {
			method: "GET",
			url: url.into(),
			headers: Vec::new(),
			body: None,
			timeout,
		}
	}

	pub fn post_json(url: impl Into<String>, body: String, timeout: Duration) -> Self {
		Self {
			method: "POST",
			url: url.into(),
			headers: vec![("content-type".into(), "application/json".into())],
			body: Some(body),
			timeout,
		}
	}

	#[must_use]
	pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
		self.headers.push((name.to_ascii_lowercase(), value.into()));
		self
	}

	/// The value of header `name`, case-insensitively.
	pub fn header_value(&self, name: &str) -> Option<&str> {
		self.headers
			.iter()
			.find(|(key, _)| key.eq_ignore_ascii_case(name))
			.map(|(_, value)| value.as_str())
	}
}

/// One response.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpResponse {
	pub status: u16,
	pub headers: Vec<(String, String)>,
	pub body: String,
}

impl HttpResponse {
	pub fn ok(body: impl Into<String>) -> Self {
		Self {
			status: 200,
			headers: Vec::new(),
			body: body.into(),
		}
	}

	pub fn status(status: u16, body: impl Into<String>) -> Self {
		Self {
			status,
			headers: Vec::new(),
			body: body.into(),
		}
	}

	pub fn header_value(&self, name: &str) -> Option<&str> {
		self.headers
			.iter()
			.find(|(key, _)| key.eq_ignore_ascii_case(name))
			.map(|(_, value)| value.as_str())
	}
}

/// Why a request got no response.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HttpError {
	#[error("timed out")]
	Timeout,
	#[error("network error")]
	Network,
}

/// Sends one request.
#[async_trait]
pub trait HttpTransport: Send + Sync {
	async fn send(&self, request: HttpRequest) -> Result<HttpResponse, HttpError>;
}

/// The production transport. Errors carry no URL, so a key in a query
/// string never reaches a log.
pub struct ReqwestTransport {
	client: reqwest::Client,
}

impl ReqwestTransport {
	pub fn new() -> Self {
		Self {
			client: reqwest::Client::builder()
				.connect_timeout(Duration::from_secs(10))
				.build()
				.unwrap_or_default(),
		}
	}
}

impl Default for ReqwestTransport {
	fn default() -> Self {
		Self::new()
	}
}

#[async_trait]
impl HttpTransport for ReqwestTransport {
	async fn send(&self, request: HttpRequest) -> Result<HttpResponse, HttpError> {
		let method = reqwest::Method::from_bytes(request.method.as_bytes())
			.map_err(|_| HttpError::Network)?;
		let mut builder = self
			.client
			.request(method, &request.url)
			.timeout(request.timeout);
		for (name, value) in &request.headers {
			builder = builder.header(name, value);
		}
		if let Some(body) = request.body {
			builder = builder.body(body);
		}
		let response = builder.send().await.map_err(|error| {
			if error.is_timeout() {
				HttpError::Timeout
			} else {
				HttpError::Network
			}
		})?;
		let status = response.status().as_u16();
		let headers = response
			.headers()
			.iter()
			.filter_map(|(name, value)| {
				Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
			})
			.collect();
		let bytes = crate::provider_body::read(response)
			.await
			.map_err(|_| HttpError::Network)?;
		let body = String::from_utf8(bytes).map_err(|_| HttpError::Network)?;
		Ok(HttpResponse {
			status,
			headers,
			body,
		})
	}
}

type Handler = dyn Fn(&HttpRequest) -> Result<HttpResponse, HttpError> + Send + Sync;

/// A scripted transport for tests: answers through a closure and keeps
/// every request it saw.
#[derive(Clone)]
pub struct FakeHttp {
	handler: Arc<Handler>,
	pub requests: Arc<Mutex<Vec<HttpRequest>>>,
}

impl FakeHttp {
	pub fn new(
		handler: impl Fn(&HttpRequest) -> Result<HttpResponse, HttpError> + Send + Sync + 'static,
	) -> Self {
		Self {
			handler: Arc::new(handler),
			requests: Arc::default(),
		}
	}

	/// A transport that fails the test if anything is sent.
	pub fn unreachable() -> Self {
		Self::new(|request| panic!("unexpected HTTP request to {}", request.method))
	}

	pub fn seen(&self) -> Vec<HttpRequest> {
		self.requests.lock().expect("fake http lock").clone()
	}
}

#[async_trait]
impl HttpTransport for FakeHttp {
	async fn send(&self, request: HttpRequest) -> Result<HttpResponse, HttpError> {
		self.requests
			.lock()
			.expect("fake http lock")
			.push(request.clone());
		tokio::task::yield_now().await;
		(self.handler)(&request)
	}
}

/// Percent-encodes one URL path segment or query value.
pub fn encode_component(value: &str) -> String {
	url::form_urlencoded::byte_serialize(value.as_bytes())
		.collect::<String>()
		.replace('+', "%20")
}
