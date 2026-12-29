//! Talks to a SimpleFIN provider: claim a token once, then read accounts.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::Method;
use reqwest::header::ACCEPT;
use reqwest::header::CONTENT_LENGTH;
use reqwest::redirect::Policy;
use url::Url;

use super::SimplefinError;
use super::accounts;
use super::accounts::Snapshot;
use super::address::AccessAddress;
use super::address::AllowedHosts;
use super::address::MAX_ADDRESS_BYTES;
use super::address::claim_address;
use super::history::Window;
use crate::BackendState;
use crate::provider_body;

/// The setting that turns this on and names every host it may call.
pub const ALLOWED_HOSTS: &str = "SIMPLEFIN_ALLOWED_HOSTS";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Covers the whole exchange, body included. One request reads every bank a
/// person has, so it gets longer than a Plaid call.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// One call to an address that already passed the host check.
///
/// It has no `Debug`: a claim address contains the token.
pub(super) struct Request<'a> {
	pub method: Method,
	pub url: Url,
	pub access: Option<&'a AccessAddress>,
	pub max_bytes: usize,
}

/// A status, and the body when the status is a success. An error body can
/// repeat credentials, so it is never read.
pub(super) struct Reply {
	pub status: u16,
	pub body: Vec<u8>,
}

#[async_trait]
pub(super) trait Transport: Send + Sync {
	async fn send(&self, request: Request<'_>) -> Result<Reply, SimplefinError>;
}

pub(super) struct Http(reqwest::Client);

impl Http {
	pub(super) fn new() -> Result<Self, SimplefinError> {
		let client = Self::builder(REQUEST_TIMEOUT)
			.https_only(true)
			.build()
			.map_err(|_| SimplefinError::Unreachable)?;

		Ok(Self(client))
	}

	fn builder(timeout: Duration) -> reqwest::ClientBuilder {
		// Security: a redirect would leave the host that was checked.
		reqwest::Client::builder()
			.redirect(Policy::none())
			.no_proxy()
			.user_agent("OpenBudgetServer")
			.connect_timeout(CONNECT_TIMEOUT)
			.timeout(timeout)
	}

	#[cfg(test)]
	pub(super) fn plain(timeout: Duration) -> Self {
		Self(Self::builder(timeout).build().unwrap())
	}
}

#[async_trait]
impl Transport for Http {
	async fn send(&self, request: Request<'_>) -> Result<Reply, SimplefinError> {
		let is_post = request.method == Method::POST;
		let mut call = self.0.request(request.method, request.url);

		if is_post {
			// Providers ask for the header even though nothing is sent.
			call = call.header(CONTENT_LENGTH, "0");
		}

		if let Some(access) = request.access {
			call = call
				.basic_auth(&access.username, Some(&access.password))
				.header(ACCEPT, "application/json");
		}

		// Security: a reqwest error prints the address, so it stops here.
		let response = call.send().await.map_err(|_| SimplefinError::Unreachable)?;
		let status = response.status();

		if !status.is_success() {
			return Ok(Reply {
				status: status.as_u16(),
				body: Vec::new(),
			});
		}

		let body = provider_body::read_at_most(response, request.max_bytes)
			.await
			.map_err(|()| SimplefinError::Unreadable)?;

		Ok(Reply {
			status: status.as_u16(),
			body,
		})
	}
}

/// Reads banks through the providers this server allows.
#[derive(Clone)]
pub struct Client {
	hosts: AllowedHosts,
	transport: Arc<dyn Transport>,
}

impl Client {
	/// # Errors
	///
	/// `Off` when the server names no hosts, and `InvalidSetting` when the
	/// list is malformed.
	pub fn load(state: &BackendState) -> Result<Self, SimplefinError> {
		let setting = state.secret(ALLOWED_HOSTS).unwrap_or_default();
		let hosts = AllowedHosts::parse(&setting)?;

		Ok(Self::over(hosts, Arc::new(Http::new()?)))
	}

	pub(super) fn over(hosts: AllowedHosts, transport: Arc<dyn Transport>) -> Self {
		Self { hosts, transport }
	}

	/// The hosts whose tokens are accepted.
	pub(super) fn hosts(&self) -> &[String] {
		self.hosts.names()
	}

	/// What tells one setup token from another, however it was wrapped or
	/// padded when it was copied. The token cannot be worked out from it.
	///
	/// # Errors
	///
	/// `InvalidToken` and `UnsupportedProvider`, as [`Client::claim`] would.
	pub(super) fn token_hash(&self, pasted: &str) -> Result<String, SimplefinError> {
		let address = claim_address(pasted, &self.hosts)?;

		Ok(BackendState::sha256_hex(address.as_str().as_bytes()))
	}

	/// Exchanges a pasted setup token for the address that reads the banks.
	///
	/// This works once for each token and is never repeated here. Keep the
	/// result before doing anything else: a lost one cannot be fetched again.
	///
	/// # Errors
	///
	/// `InvalidToken` and `UnsupportedProvider` come back before any call.
	/// `TokenUsed` can mean someone else claimed it. After `ClaimInterrupted`
	/// or `RefusedAddress` the token may be, or is, used up.
	pub async fn claim(&self, pasted: &str) -> Result<AccessAddress, SimplefinError> {
		let url = claim_address(pasted, &self.hosts)?;
		let reply = self
			.transport
			.send(Request {
				method: Method::POST,
				url,
				access: None,
				max_bytes: MAX_ADDRESS_BYTES,
			})
			.await
			.map_err(|_| SimplefinError::ClaimInterrupted)?;

		match reply.status {
			200..=299 => {}
			403 => return Err(SimplefinError::TokenUsed),
			status => return Err(SimplefinError::Status(status)),
		}

		std::str::from_utf8(&reply.body)
			.ok()
			.and_then(|address| AccessAddress::parse(address, &self.hosts))
			.ok_or(SimplefinError::RefusedAddress)
	}

	/// Reads back an address kept with [`AccessAddress::expose_for_sealing`].
	///
	/// # Errors
	///
	/// `UnsupportedProvider` when the server no longer allows its host.
	pub fn reopen(&self, stored: &str) -> Result<AccessAddress, SimplefinError> {
		AccessAddress::parse(stored, &self.hosts).ok_or(SimplefinError::UnsupportedProvider)
	}

	/// Reads every account, and the payments that posted within `window`.
	///
	/// # Errors
	///
	/// `Reconnect` and `SubscriptionLapsed` need the person to act. A bank
	/// that failed on its own is not an error: see [`Snapshot::problems`].
	pub async fn accounts(
		&self,
		access: &AccessAddress,
		window: Window,
	) -> Result<Snapshot, SimplefinError> {
		if !self.hosts.allow(&access.accounts) {
			return Err(SimplefinError::UnsupportedProvider);
		}

		let mut url = access.accounts.clone();
		url.query_pairs_mut()
			.append_pair("version", "2")
			.append_pair("start-date", &window.start().timestamp().to_string())
			.append_pair("end-date", &window.end().timestamp().to_string());

		let reply = self
			.transport
			.send(Request {
				method: Method::GET,
				url,
				access: Some(access),
				max_bytes: provider_body::MAX_BYTES,
			})
			.await?;

		match reply.status {
			200..=299 => {}
			401 | 403 => return Err(SimplefinError::Reconnect),
			402 => return Err(SimplefinError::SubscriptionLapsed),
			status => return Err(SimplefinError::Status(status)),
		}

		accounts::read(&reply.body, [&access.username, &access.password])
	}
}
