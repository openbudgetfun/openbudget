//! The OpenBudget reader's wire types and HTTP client.

use std::time::Duration;

use leptoskit_plugin_http::Header;
use leptoskit_plugin_http::Method;
use leptoskit_plugin_http::Request;
use leptoskit_plugin_http::Response;
pub use openbudget_reader_types::*;
use serde::de::DeserializeOwned;
use url::Url;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum Error {
	#[error("invalid reader origin")]
	InvalidOrigin,
	#[error("reader request failed")]
	Transport,
	#[error("invalid reader response (HTTP {0})")]
	InvalidResponse(u16),
	#[error("reader request rejected (HTTP {status})")]
	Rejected { status: u16, problem: Problem },
	#[error("reader request exceeds the upload limit")]
	InputTooLarge,
}

/// Connects to the Kit reader origin. Web clients use the app's own origin.
pub struct Client {
	origin: Url,
	http: leptoskit_plugin_http::Client,
	#[cfg(all(target_arch = "wasm32", feature = "leptoskit-guest"))]
	guest: Option<leptoskit_plugin_http::guest::HttpClient>,
}

impl Client {
	pub fn new(origin: &str) -> Result<Self, Error> {
		let origin = Url::parse(origin).map_err(|_| Error::InvalidOrigin)?;
		let loopback = match origin.host() {
			Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
			Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
			Some(url::Host::Domain(domain)) => domain == "localhost",
			None => false,
		};
		if !(origin.scheme() == "https" || origin.scheme() == "http" && loopback)
			|| origin.path() != "/"
			|| origin.host_str().is_none()
			|| !origin.username().is_empty()
			|| origin.password().is_some()
			|| origin.query().is_some()
			|| origin.fragment().is_some()
		{
			return Err(Error::InvalidOrigin);
		}
		let mut config =
			leptoskit_plugin_http::Config::new([origin.origin().ascii_serialization()])
				.map_err(|_| Error::InvalidOrigin)?;
		config.max_body_bytes = MAX_REQUEST_BYTES;
		config.timeout = Duration::from_secs(25);
		let http = leptoskit_plugin_http::Client::new(config).map_err(|_| Error::Transport)?;
		Ok(Self {
			origin,
			http,
			#[cfg(all(target_arch = "wasm32", feature = "leptoskit-guest"))]
			guest: None,
		})
	}

	/// Connects through a native host that has allowlisted the reader origin.
	#[cfg(all(target_arch = "wasm32", feature = "leptoskit-guest"))]
	pub fn new_guest(origin: &str) -> Result<Self, Error> {
		let mut client = Self::new(origin)?;
		client.guest = Some(
			leptoskit_plugin_http::guest::HttpClient::connect().map_err(|_| Error::Transport)?,
		);
		Ok(client)
	}

	pub async fn submit(
		&self,
		token: &str,
		entity: Uuid,
		submission: &Submission,
	) -> Result<Accepted, Error> {
		let body = serde_json::to_vec(submission).map_err(|_| Error::Transport)?;
		if body.len() > MAX_REQUEST_BYTES {
			return Err(Error::InputTooLarge);
		}
		self.request(Method::Post, entity, None, token, body, 202)
			.await
	}

	pub async fn poll(&self, token: &str, entity: Uuid, job: Uuid) -> Result<Progress, Error> {
		self.request(Method::Get, entity, Some(job), token, Vec::new(), 200)
			.await
	}

	/// Draws a saved agent view with the person's `inputs`, for the app's
	/// `/views/<id>` page. The answer holds the view's `title` and a `result`
	/// to hand to the view's widget as a tool result.
	pub async fn render_view(
		&self,
		token: &str,
		view: Uuid,
		inputs: &serde_json::Value,
	) -> Result<serde_json::Value, Error> {
		let body = serde_json::to_vec(&serde_json::json!({ "inputs": inputs }))
			.map_err(|_| Error::Transport)?;
		let request = Request {
			method: Method::Post,
			url: self
				.origin
				.join(&format!("/api/views/v1/{view}/render"))
				.map_err(|_| Error::InvalidOrigin)?
				.to_string(),
			headers: vec![
				Header {
					name: "authorization".into(),
					value: format!("Bearer {token}").into_bytes(),
				},
				Header {
					name: "content-type".into(),
					value: b"application/json".to_vec(),
				},
			],
			body,
		};
		let Response { status, body, .. } = self.execute(request).await?;
		if body.len() > MAX_RESPONSE_BYTES {
			return Err(Error::InvalidResponse(status));
		}
		if status == 200 {
			return serde_json::from_slice(&body).map_err(|_| Error::InvalidResponse(status));
		}
		Err(Error::Rejected {
			status,
			problem: Problem {
				code: match status {
					401 => ProblemCode::AuthenticationRequired,
					404 => ProblemCode::BudgetUnavailable,
					_ => ProblemCode::ServiceUnavailable,
				},
				message: String::new(),
			},
		})
	}

	async fn request<T: DeserializeOwned>(
		&self,
		method: Method,
		entity: Uuid,
		job: Option<Uuid>,
		token: &str,
		body: Vec<u8>,
		expected: u16,
	) -> Result<T, Error> {
		let mut path = format!("/api/reader/v1/budgets/{entity}/jobs");
		if let Some(job) = job {
			path.push('/');
			path.push_str(&job.to_string());
		}
		let mut headers = vec![Header {
			name: "authorization".into(),
			value: format!("Bearer {token}").into_bytes(),
		}];
		if matches!(method, Method::Post) {
			headers.push(Header {
				name: "content-type".into(),
				value: b"application/json".to_vec(),
			});
		}
		let request = Request {
			method,
			url: self
				.origin
				.join(&path)
				.map_err(|_| Error::InvalidOrigin)?
				.to_string(),
			headers,
			body,
		};
		let Response { status, body, .. } = self.execute(request).await?;
		if body.len() > MAX_RESPONSE_BYTES {
			return Err(Error::InvalidResponse(status));
		}
		if status == expected {
			return serde_json::from_slice(&body).map_err(|_| Error::InvalidResponse(status));
		}
		let problem: Problem =
			serde_json::from_slice(&body).map_err(|_| Error::InvalidResponse(status))?;
		Err(Error::Rejected { status, problem })
	}

	async fn execute(&self, request: Request) -> Result<Response, Error> {
		#[cfg(all(target_arch = "wasm32", feature = "leptoskit-guest"))]
		if let Some(guest) = &self.guest {
			return guest.execute(request).await.map_err(|_| Error::Transport);
		}
		self.http
			.execute(request)
			.await
			.map_err(|_| Error::Transport)
	}
}
