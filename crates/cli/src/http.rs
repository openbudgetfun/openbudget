//! The server's address and the only HTTP client that talks to it.
//!
//! A token goes to the origin that issued it and nowhere else: every request
//! is built from a [`Server`], redirects are never followed, and plain `http`
//! works only on this computer, where it never goes through a proxy.

use std::io::ErrorKind;
use std::time::Duration;

use serde_json::Value;
use ureq::Agent;
use url::Host;
use url::Url;

use crate::error::Error;
use crate::error::Kind;
use crate::error::Result;

pub const DEFAULT_SERVER: &str = "https://openbudget.fun";

/// The largest answer read, well above any tool's.
const MAX_BODY_BYTES: u64 = 32 * 1024 * 1024;

/// An OpenBudget server, by its origin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
	origin: String,
	loopback: bool,
}

impl Server {
	/// Reads an address as typed: `openbudget.fun`, its origin or its `/mcp`
	/// address.
	pub fn parse(text: &str) -> Result<Self> {
		let text = text.trim();
		let invalid = || {
			Error::usage(format!("`{text}` is not a server address."))
				.next(format!("Write it like {DEFAULT_SERVER}."))
		};
		let url = if text.contains("://") {
			Url::parse(text)
		} else {
			Url::parse(&format!("https://{text}"))
		}
		.map_err(|_| invalid())?;
		let loopback = match url.host() {
			Some(Host::Domain(name)) => name == "localhost",
			Some(Host::Ipv4(ip)) => ip.is_loopback(),
			Some(Host::Ipv6(ip)) => ip.is_loopback(),
			None => return Err(invalid()),
		};
		match url.scheme() {
			"https" => {}
			"http" if loopback => {}
			"http" => {
				return Err(Error::usage(
					"A sign-in is never sent over plain http, because anyone on the way could read it.",
				)
				.next(
					"Use the server's https address. Only a server on this computer may use http.",
				));
			}
			_ => return Err(invalid()),
		}
		let plain = url.username().is_empty()
			&& url.password().is_none()
			&& url.query().is_none()
			&& url.fragment().is_none()
			&& matches!(url.path().trim_end_matches('/'), "" | "/mcp");
		if !plain {
			return Err(invalid());
		}
		Ok(Self {
			origin: url.origin().ascii_serialization(),
			loopback,
		})
	}

	pub fn origin(&self) -> &str {
		&self.origin
	}

	/// The origin without its scheme, for sentences.
	pub fn name(&self) -> &str {
		self.origin
			.split_once("://")
			.map_or(&self.origin, |(_, name)| name)
	}

	pub fn mcp_url(&self) -> String {
		self.url("/mcp")
	}

	pub fn url(&self, path: &str) -> String {
		format!("{}{path}", self.origin)
	}

	/// Whether `address` is on this server.
	pub fn owns(&self, address: &str) -> bool {
		Url::parse(address).is_ok_and(|url| {
			url.origin().ascii_serialization() == self.origin
				&& url.username().is_empty()
				&& url.password().is_none()
		})
	}
}

/// An answer, whatever its status.
pub struct Answer {
	pub status: u16,
	pub retry_after: Option<String>,
	pub body: String,
}

impl Answer {
	pub fn json(&self) -> Option<Value> {
		serde_json::from_str(&self.body).ok()
	}
}

/// The client for one server.
pub struct Http {
	server: Server,
	agent: Agent,
}

impl Http {
	pub fn new(server: Server) -> Self {
		let mut config = Agent::config_builder()
			.http_status_as_error(false)
			.max_redirects(0)
			.max_redirects_will_error(false)
			.https_only(!server.loopback)
			.timeout_connect(Some(Duration::from_secs(10)))
			.timeout_global(Some(Duration::from_secs(60)))
			.user_agent(concat!("openbudget-cli/", env!("OPENBUDGET_RELEASE")));
		if server.loopback {
			// A proxy from the environment would see the token in the clear.
			config = config.proxy(None);
		}
		Self {
			agent: config.build().into(),
			server,
		}
	}

	pub fn server(&self) -> &Server {
		&self.server
	}

	pub fn get(&self, address: &str) -> Result<Answer> {
		self.check(address)?;
		self.read(
			self.agent
				.get(address)
				.header("Accept", "application/json")
				.call(),
		)
	}

	/// Posts JSON, with a bearer token when there is one.
	pub fn post_json(
		&self,
		address: &str,
		token: Option<&str>,
		headers: &[(&str, &str)],
		body: &str,
	) -> Result<Answer> {
		self.check(address)?;
		let mut request = self
			.agent
			.post(address)
			.header("Content-Type", "application/json")
			.header("Accept", "application/json, text/event-stream");
		if let Some(token) = token {
			request = request.header("Authorization", format!("Bearer {token}"));
		}
		for (name, value) in headers {
			request = request.header(*name, *value);
		}
		self.read(request.send(body))
	}

	pub fn post_form(&self, address: &str, fields: &[(&str, &str)]) -> Result<Answer> {
		self.check(address)?;
		let body = url::form_urlencoded::Serializer::new(String::new())
			.extend_pairs(fields)
			.finish();
		self.read(
			self.agent
				.post(address)
				.header("Content-Type", "application/x-www-form-urlencoded")
				.header("Accept", "application/json")
				.send(&body),
		)
	}

	pub fn delete(&self, address: &str, token: &str) -> Result<Answer> {
		self.check(address)?;
		self.read(
			self.agent
				.delete(address)
				.header("Authorization", format!("Bearer {token}"))
				.call(),
		)
	}

	/// Refuses any address off this server, whoever named it.
	fn check(&self, address: &str) -> Result<()> {
		if self.server.owns(address) {
			Ok(())
		} else {
			Err(Error::failed(format!(
				"{} pointed to an address on another server, so nothing was sent.",
				self.server.name()
			)))
		}
	}

	fn read(
		&self,
		response: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
	) -> Result<Answer> {
		let unreachable = |error: ureq::Error| {
			let sent = may_have_arrived(&error);
			let what = if sent {
				"Lost the connection to"
			} else {
				"Could not reach"
			};
			Error::new(
				Kind::Unreachable,
				format!("{what} {}: {error}.", self.server.name()),
			)
			.next("Check your connection and the server address, then try again.")
			.lost(sent)
		};
		let mut response = response.map_err(unreachable)?;
		let status = response.status().as_u16();
		if (300..400).contains(&status) {
			return Err(Error::failed(format!(
				"{} tried to send this request to another address, so it was stopped.",
				self.server.name()
			))
			.next("Check the server address."));
		}
		let retry_after = response
			.headers()
			.get("retry-after")
			.and_then(|value| value.to_str().ok())
			.map(str::to_owned);
		let body = response
			.body_mut()
			.with_config()
			.limit(MAX_BODY_BYTES)
			.read_to_string()
			.map_err(unreachable)?;
		Ok(Answer {
			status,
			retry_after,
			body,
		})
	}
}

/// Whether a request that ended with `error` may have reached the server.
/// Only the failures that come before anything is sent say that it did not.
fn may_have_arrived(error: &ureq::Error) -> bool {
	match error {
		ureq::Error::HostNotFound
		| ureq::Error::ConnectionFailed
		| ureq::Error::BadUri(_)
		| ureq::Error::InvalidProxyUrl
		| ureq::Error::RequireHttpsOnly(_)
		| ureq::Error::Timeout(ureq::Timeout::Resolve | ureq::Timeout::Connect) => false,
		ureq::Error::Io(error) => !matches!(
			error.kind(),
			ErrorKind::ConnectionRefused
				| ErrorKind::HostUnreachable
				| ErrorKind::NetworkUnreachable
		),
		_ => true,
	}
}

/// The error for a status no caller expected.
pub fn unexpected(server: &Server, answer: &Answer) -> Error {
	match answer.status {
		429 => Error::failed(format!(
			"{} is receiving too many requests from here.",
			server.name()
		))
		.next(match &answer.retry_after {
			Some(seconds) => format!("Try again in {seconds} seconds."),
			None => "Try again in a minute.".to_owned(),
		}),
		500.. => Error::new(
			Kind::Unreachable,
			format!(
				"{} had a problem (status {}).",
				server.name(),
				answer.status
			),
		)
		.next("Try again in a few minutes.")
		.lost(true),
		status => Error::failed(format!(
			"{} gave an answer this command does not understand (status {status}).",
			server.name()
		))
		.next("Check that the address is an OpenBudget server.")
		.lost(status < 300),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn addresses_become_origins() {
		for text in [
			"openbudget.fun",
			"https://openbudget.fun",
			"https://openbudget.fun/",
			" https://OpenBudget.fun/mcp ",
		] {
			let server = Server::parse(text).unwrap();
			assert_eq!(server.origin(), "https://openbudget.fun", "{text}");
			assert_eq!(server.mcp_url(), "https://openbudget.fun/mcp");
			assert_eq!(server.name(), "openbudget.fun");
		}
		assert_eq!(
			Server::parse("http://127.0.0.1:3000").unwrap().origin(),
			"http://127.0.0.1:3000"
		);
	}

	#[test]
	fn plain_http_works_only_on_this_computer() {
		for text in [
			"http://localhost:3000",
			"http://127.0.0.1",
			"http://[::1]:8080",
		] {
			assert!(Server::parse(text).is_ok(), "{text}");
		}
		for text in [
			"http://openbudget.fun",
			"http://192.168.1.4:3000",
			"http://localhost.example.com",
			"http://127.0.0.1.example.com",
			"http://0.0.0.0",
		] {
			let error = Server::parse(text).unwrap_err();
			assert_eq!(error.kind, Kind::Usage, "{text}");
			assert!(error.message.contains("plain http"), "{text}");
		}
	}

	#[test]
	fn other_addresses_are_refused() {
		for text in [
			"",
			"ftp://openbudget.fun",
			"https://user:secret@openbudget.fun",
			"https://openbudget.fun/other",
			"https://openbudget.fun?x=1",
			"file:///etc/passwd",
		] {
			assert!(Server::parse(text).is_err(), "{text}");
		}
	}

	#[test]
	fn a_server_owns_only_its_own_origin() {
		let server = Server::parse("openbudget.fun").unwrap();
		assert!(server.owns("https://openbudget.fun/oauth/token"));
		for address in [
			"http://openbudget.fun/oauth/token",
			"https://openbudget.fun:8443/oauth/token",
			"https://openbudget.fun.example.com/oauth/token",
			"https://openbudget.fun@example.com/oauth/token",
			"https://example.com/oauth/token",
			"/oauth/token",
		] {
			assert!(!server.owns(address), "{address}");
		}
	}
}
