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
		let path = format!("/api/reader/v1/budgets/{entity}/jobs");
		self.request(Method::Post, &path, Some("application/json"), token, body, 202)
			.await
	}

	pub async fn poll(&self, token: &str, entity: Uuid, job: Uuid) -> Result<Progress, Error> {
		let path = format!("/api/reader/v1/budgets/{entity}/jobs/{job}");
		self.request(Method::Get, &path, None, token, Vec::new(), 200)
			.await
	}

	/// Writes down a spoken note recorded as `kind`.
	pub async fn transcribe(
		&self,
		token: &str,
		entity: Uuid,
		kind: AudioType,
		audio: Vec<u8>,
	) -> Result<Transcript, Error> {
		if audio.len() > MAX_AUDIO_BYTES {
			return Err(Error::InputTooLarge);
		}
		let path = format!("/api/reader/v1/budgets/{entity}/transcriptions");
		self.request(Method::Post, &path, Some(kind.mime()), token, audio, 200)
			.await
	}

	async fn request<T: DeserializeOwned>(
		&self,
		method: Method,
		path: &str,
		content_type: Option<&str>,
		token: &str,
		body: Vec<u8>,
		expected: u16,
	) -> Result<T, Error> {
		let mut headers = vec![Header {
			name: "authorization".into(),
			value: format!("Bearer {token}").into_bytes(),
		}];
		if let Some(content_type) = content_type {
			headers.push(Header {
				name: "content-type".into(),
				value: content_type.as_bytes().to_vec(),
			});
		}
		let request = Request {
			method,
			url: self
				.origin
				.join(path)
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
