//! The OpenBudget reader's wire types and HTTP client.

#[cfg(any(not(target_arch = "wasm32"), feature = "browser"))]
use std::time::Duration;

pub use openbudget_reader_types::*;
use serde::de::DeserializeOwned;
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

#[derive(Clone, Copy)]
enum HttpMethod {
	Get,
	Post,
}

/// Connects to the Kit reader origin. Web clients use the app's own origin.
pub struct Client {
	origin: String,
	#[cfg(not(target_arch = "wasm32"))]
	http: reqwest::Client,
	#[cfg(all(target_arch = "wasm32", feature = "browser"))]
	http: Option<leptoskit_plugin_http::Client>,
	#[cfg(all(target_arch = "wasm32", feature = "leptoskit-guest"))]
	guest: Option<leptoskit_plugin_http::guest::HttpClient>,
}

impl Client {
	pub fn new(origin: &str) -> Result<Self, Error> {
		let origin = parse_origin(origin)?;
		#[cfg(not(target_arch = "wasm32"))]
		{
			let http = reqwest::Client::builder()
				.redirect(reqwest::redirect::Policy::none())
				.timeout(Duration::from_secs(25))
				.build()
				.map_err(|_| Error::Transport)?;
			Ok(Self { origin, http })
		}
		#[cfg(all(target_arch = "wasm32", feature = "browser"))]
		{
			let mut config = leptoskit_plugin_http::Config::new([origin.as_str()])
				.map_err(|_| Error::InvalidOrigin)?;
			config.max_body_bytes = MAX_REQUEST_BYTES;
			config.timeout = Duration::from_secs(25);
			let http = leptoskit_plugin_http::Client::new(config).map_err(|_| Error::Transport)?;
			Ok(Self {
				origin,
				http: Some(http),
				#[cfg(feature = "leptoskit-guest")]
				guest: None,
			})
		}
		#[cfg(all(target_arch = "wasm32", not(feature = "browser")))]
		{
			let _ = origin;
			Err(Error::Transport)
		}
	}

	/// Connects through a native host that has allowlisted the reader origin.
	#[cfg(all(target_arch = "wasm32", feature = "leptoskit-guest"))]
	pub fn new_guest(origin: &str) -> Result<Self, Error> {
		let origin = parse_origin(origin)?;
		let guest =
			leptoskit_plugin_http::guest::HttpClient::connect().map_err(|_| Error::Transport)?;
		Ok(Self {
			origin,
			#[cfg(feature = "browser")]
			http: None,
			guest: Some(guest),
		})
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
		self.request(HttpMethod::Post, entity, None, token, body, 202)
			.await
	}

	pub async fn poll(&self, token: &str, entity: Uuid, job: Uuid) -> Result<Progress, Error> {
		self.request(HttpMethod::Get, entity, Some(job), token, Vec::new(), 200)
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
		let path = format!("/api/views/v1/{view}/render");
		let (status, body) = self
			.send_request(HttpMethod::Post, &path, token, body)
			.await?;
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
		method: HttpMethod,
		entity: Uuid,
		job: Option<Uuid>,
		token: &str,
		body: Vec<u8>,
		expected: u16,
	) -> Result<T, Error> {
		let (status, body) = self
			.request_job_bytes(method, entity, job, token, body, expected)
			.await?;
		serde_json::from_slice(&body).map_err(|_| Error::InvalidResponse(status))
	}

	async fn request_job_bytes(
		&self,
		method: HttpMethod,
		entity: Uuid,
		job: Option<Uuid>,
		token: &str,
		body: Vec<u8>,
		expected: u16,
	) -> Result<(u16, Vec<u8>), Error> {
		let mut path = format!("/api/reader/v1/budgets/{entity}/jobs");
		if let Some(job) = job {
			path.push('/');
			path.push_str(&job.to_string());
		}
		let (status, body) = self.send_request(method, &path, token, body).await?;
		if status == expected {
			return Ok((status, body));
		}
		let problem: Problem =
			serde_json::from_slice(&body).map_err(|_| Error::InvalidResponse(status))?;
		Err(Error::Rejected { status, problem })
	}

	async fn send_request(
		&self,
		method: HttpMethod,
		path: &str,
		token: &str,
		body: Vec<u8>,
	) -> Result<(u16, Vec<u8>), Error> {
		if body.len() > MAX_REQUEST_BYTES {
			return Err(Error::InputTooLarge);
		}
		let url = format!("{}{path}", self.origin);

		#[cfg(not(target_arch = "wasm32"))]
		{
			let mut request = match method {
				HttpMethod::Get => self.http.get(url),
				HttpMethod::Post => self
					.http
					.post(url)
					.header("content-type", "application/json")
					.body(body),
			};
			request = request.bearer_auth(token);
			let mut response = request.send().await.map_err(|_| Error::Transport)?;
			let status = response.status().as_u16();
			let mut response_body = Vec::new();
			while let Some(chunk) = response.chunk().await.map_err(|_| Error::Transport)? {
				if chunk.len() > MAX_RESPONSE_BYTES - response_body.len() {
					return Err(Error::InvalidResponse(status));
				}
				response_body.extend_from_slice(&chunk);
			}
			Ok((status, response_body))
		}

		#[cfg(target_arch = "wasm32")]
		{
			use leptoskit_plugin_http::Header;
			use leptoskit_plugin_http::Method;
			use leptoskit_plugin_http::Request;

			let mut headers = vec![Header {
				name: "authorization".into(),
				value: format!("Bearer {token}").into_bytes(),
			}];
			let http_method = match method {
				HttpMethod::Get => Method::Get,
				HttpMethod::Post => {
					headers.push(Header {
						name: "content-type".into(),
						value: b"application/json".to_vec(),
					});
					Method::Post
				}
			};
			let request = Request {
				method: http_method,
				url,
				headers,
				body,
			};
			let response = self.execute_wasm(request).await?;
			if response.body.len() > MAX_RESPONSE_BYTES {
				return Err(Error::InvalidResponse(response.status));
			}
			Ok((response.status, response.body))
		}
	}

	#[cfg(target_arch = "wasm32")]
	async fn execute_wasm(
		&self,
		request: leptoskit_plugin_http::Request,
	) -> Result<leptoskit_plugin_http::Response, Error> {
		#[cfg(feature = "leptoskit-guest")]
		if let Some(guest) = &self.guest {
			return guest.execute(request).await.map_err(|_| Error::Transport);
		}
		#[cfg(feature = "browser")]
		if let Some(http) = &self.http {
			return http.execute(request).await.map_err(|_| Error::Transport);
		}
		#[cfg(not(any(feature = "leptoskit-guest", feature = "browser")))]
		let _ = request;
		Err(Error::Transport)
	}
}

/// Validates and canonicalizes an HTTP(S) origin with no credentials, subpath,
/// query, or fragment. Plain `http` is permitted only for loopback hosts.
fn parse_origin(raw: &str) -> Result<String, Error> {
	if raw
		.bytes()
		.any(|b| b <= 0x20 || b == 0x7F || b == b'\\')
	{
		return Err(Error::InvalidOrigin);
	}
	let (raw_scheme, after_scheme) = raw.split_once("://").ok_or(Error::InvalidOrigin)?;
	let scheme = if raw_scheme.eq_ignore_ascii_case("https") {
		"https"
	} else if raw_scheme.eq_ignore_ascii_case("http") {
		"http"
	} else {
		return Err(Error::InvalidOrigin);
	};

	let auth_end = after_scheme
		.find(['/', '?', '#'])
		.unwrap_or(after_scheme.len());
	let authority = &after_scheme[..auth_end];
	let rest = &after_scheme[auth_end..];
	if authority.is_empty() || authority.contains('@') || !(rest.is_empty() || rest == "/") {
		return Err(Error::InvalidOrigin);
	}

	let (host, is_loopback, port) = parse_authority(authority)?;
	if scheme == "http" && !is_loopback {
		return Err(Error::InvalidOrigin);
	}
	let port = match (scheme, port) {
		("http", Some(80)) | ("https", Some(443)) => None,
		(_, port) => port,
	};
	Ok(match port {
		Some(port) => format!("{scheme}://{host}:{port}"),
		None => format!("{scheme}://{host}"),
	})
}

fn parse_authority(authority: &str) -> Result<(String, bool, Option<u16>), Error> {
	if let Some(after_open) = authority.strip_prefix('[') {
		let close = after_open.find(']').ok_or(Error::InvalidOrigin)?;
		let ip: std::net::Ipv6Addr = after_open[..close]
			.parse()
			.map_err(|_| Error::InvalidOrigin)?;
		let rest = &after_open[close + 1..];
		let port = if rest.is_empty() {
			None
		} else if let Some(port_str) = rest.strip_prefix(':') {
			Some(parse_port(port_str)?)
		} else {
			return Err(Error::InvalidOrigin);
		};
		return Ok((format!("[{ip}]"), ip.is_loopback(), port));
	}

	if authority.contains(['[', ']']) {
		return Err(Error::InvalidOrigin);
	}
	let (raw_host, port) = match authority.split_once(':') {
		Some((host, port_str)) => (host, Some(parse_port(port_str)?)),
		None => (authority, None),
	};
	if raw_host.is_empty() {
		return Err(Error::InvalidOrigin);
	}
	if let Ok(ip) = raw_host.parse::<std::net::Ipv4Addr>() {
		return Ok((ip.to_string(), ip.is_loopback(), port));
	}
	validate_domain(raw_host)?;
	let host = raw_host.to_ascii_lowercase();
	let is_loopback = host == "localhost";
	Ok((host, is_loopback, port))
}

fn parse_port(raw: &str) -> Result<u16, Error> {
	if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
		return Err(Error::InvalidOrigin);
	}
	raw.parse::<u16>().map_err(|_| Error::InvalidOrigin)
}

fn validate_domain(raw: &str) -> Result<(), Error> {
	let trimmed = raw.strip_suffix('.').unwrap_or(raw);
	if trimmed.is_empty() || trimmed.starts_with('.') {
		return Err(Error::InvalidOrigin);
	}
	let mut last_label = "";
	for label in trimmed.split('.') {
		if label.is_empty()
			|| label.starts_with('-')
			|| label.ends_with('-')
			|| !label
				.bytes()
				.all(|b| b.is_ascii_alphanumeric() || b == b'-')
		{
			return Err(Error::InvalidOrigin);
		}
		last_label = label;
	}
	// Reject invalid/shorthand numeric IPv4 forms such as `127.1` or `999.999.999.999`.
	if last_label.bytes().all(|b| b.is_ascii_digit()) {
		return Err(Error::InvalidOrigin);
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::Error;
	use super::parse_origin;

	#[test]
	fn origin_validation_normalizes_safe_origins_and_rejects_unsafe_ones() {
		assert_eq!(
			parse_origin("https://App.OpenBudget.App:443/").unwrap(),
			"https://app.openbudget.app"
		);
		assert_eq!(
			parse_origin("http://LOCALHOST:80/").unwrap(),
			"http://localhost"
		);
		assert_eq!(
			parse_origin("http://127.0.0.1:8080").unwrap(),
			"http://127.0.0.1:8080"
		);
		assert_eq!(
			parse_origin("http://[0:0:0:0:0:0:0:1]:3000/").unwrap(),
			"http://[::1]:3000"
		);
		for bad in [
			"",
			"ftp://example.invalid",
			"http://192.0.2.1",
			"http://example.invalid",
			"http://[::2]:8080",
			"https://user@example.invalid",
			"https://user:pass@example.invalid",
			"https://example.invalid/subpath",
			"https://example.invalid//",
			"https://example.invalid/?x=1",
			"https://example.invalid/#x",
			"https://*.example.invalid",
			"https://example.invalid:",
			"https://example.invalid:99999",
			"http://127.1",
			"https://999.999.999.999",
			"https://example.invalid\n",
		] {
			assert!(
				matches!(parse_origin(bad), Err(Error::InvalidOrigin)),
				"expected InvalidOrigin for {bad:?}"
			);
		}
	}
}
