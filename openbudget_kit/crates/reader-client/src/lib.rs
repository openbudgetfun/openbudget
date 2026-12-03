//! The OpenBudget reader's wire types and HTTP client.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use leptoskit_plugin_http::Header;
use leptoskit_plugin_http::Method;
use leptoskit_plugin_http::Request;
use leptoskit_plugin_http::Response;
pub use openbudget_intake::CurrencyCode;
pub use openbudget_intake::Date;
pub use openbudget_intake::Intake;
use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use url::Url;
use uuid::Uuid;

/// Maximum decoded file size.
pub const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
/// Maximum request body, including base64 overhead and context.
pub const MAX_REQUEST_BYTES: usize = MAX_FILE_BYTES.div_ceil(3) * 4 + 64 * 1024;
/// Maximum reader response body.
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
	pub input: Input,
	pub context: Context,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Input {
	Text { text: String },
	File { mime: MediaType, data: String },
}

impl Input {
	/// Encode one source file without including its filename or local path.
	pub fn file(mime: MediaType, bytes: &[u8]) -> Result<Self, ProblemCode> {
		if bytes.len() > MAX_FILE_BYTES {
			return Err(ProblemCode::InputTooLarge);
		}
		Ok(Self::File {
			mime,
			data: STANDARD.encode(bytes),
		})
	}
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum MediaType {
	#[serde(rename = "text/plain")]
	Text,
	#[serde(rename = "application/pdf")]
	Pdf,
	#[serde(rename = "image/png")]
	Png,
	#[serde(rename = "image/jpeg")]
	Jpeg,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
	pub currency: CurrencyCode,
	pub locale: String,
	pub today: Date,
	#[serde(default)]
	pub accounts: Vec<Destination>,
	#[serde(default)]
	pub categories: Vec<Destination>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Destination {
	pub id: Uuid,
	pub name: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Accepted {
	/// Present only when there is a job to poll.
	pub job_id: Option<Uuid>,
	pub expires_in_seconds: u64,
	pub progress: Progress,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Progress {
	Preparing,
	Reading,
	Complete { result: Box<Intake> },
	Failed { problem: Problem },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Problem {
	pub code: ProblemCode,
	pub message: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemCode {
	AuthenticationRequired,
	BudgetUnavailable,
	JobUnavailable,
	InvalidRequest,
	TypeMismatch,
	InputTooLarge,
	TooManyPages,
	BlankInput,
	UnreadableDocument,
	Busy,
	AllowanceExhausted,
	MeteringUnavailable,
	MeteringAnomaly,
	ProviderUnavailable,
	InvalidModelOutput,
	TimedOut,
	ServiceUnavailable,
}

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
