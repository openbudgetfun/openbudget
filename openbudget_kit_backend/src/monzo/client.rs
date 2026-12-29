//! Monzo over HTTP. A reply can hold a token even when it is an error, so
//! nothing Monzo says is kept in a [`Fault`], logged or shown.

use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::value::RawValue;

use super::*;

/// The most transactions Monzo lists at once.
pub(super) const PAGE: usize = 100;

const TRIES: u32 = 4;
/// The longest a busy Monzo is waited for between tries.
const LONGEST_PAUSE: Duration = Duration::from_secs(10);

/// Why Monzo gave no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fault {
	/// The token, or the code or client it was asked for with, is no good.
	Unauthorized,
	/// The token is good but may not do this: the person has not approved it
	/// yet, or it asks for transactions an older approval no longer covers.
	Forbidden,
	/// Monzo did not take the request.
	Refused,
	/// Monzo, or the way to it, is not working now.
	Down,
}

/// What Monzo gives for a sign-in or a refresh.
#[derive(Deserialize)]
pub(super) struct Granted {
	pub(super) access_token: String,
	/// Only a confidential client is given one.
	pub(super) refresh_token: Option<String>,
	pub(super) expires_in: i64,
}

#[derive(Deserialize)]
pub(super) struct Accounts {
	pub(super) accounts: Vec<RemoteAccount>,
}

#[derive(Clone, Deserialize)]
pub(super) struct RemoteAccount {
	pub(super) id: String,
	#[serde(default)]
	pub(super) closed: bool,
	#[serde(rename = "type", default)]
	pub(super) kind: String,
	pub(super) created: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
pub(super) struct Balance {
	/// What the account holds outside its pots, pending payments taken off.
	pub(super) balance: i64,
	/// The same with pots, which can be those of the person's other
	/// accounts too.
	pub(super) total_balance: i64,
	pub(super) currency: String,
}

#[derive(Deserialize)]
pub(super) struct Pots {
	pub(super) pots: Vec<Pot>,
}

#[derive(Deserialize)]
pub(super) struct Pot {
	pub(super) balance: i64,
	pub(super) currency: String,
	#[serde(default)]
	pub(super) deleted: bool,
}

/// One page of transactions, each read on its own so that one Monzo writes
/// in a way not known here does not lose the rest.
#[derive(Deserialize)]
pub(super) struct Page {
	pub(super) transactions: Vec<Box<RawValue>>,
}

#[derive(Deserialize)]
pub(super) struct Hooks {
	pub(super) webhooks: Vec<Hook>,
}

#[derive(Deserialize)]
pub(super) struct Hook {
	pub(super) id: String,
	pub(super) url: String,
}

/// The server's Monzo settings and the way to it.
pub(crate) struct Config {
	pub(super) key: String,
	allowed: Vec<String>,
	api: String,
	auth: String,
	/// Where Monzo can tell this server to look, when it can be reached.
	pub(super) hooks: Option<String>,
	http: reqwest::Client,
}

/// A setting that must be an HTTPS address, or a local one in tests.
fn address(state: &BackendState, name: &str, default: &str) -> Result<String> {
	let raw = state.secret(name).unwrap_or_else(|| default.into());
	let wrong = || invalid(format!("Invalid {name}."));
	let url = url::Url::parse(&raw).map_err(|_| wrong())?;
	let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
	if !(url.scheme() == "https" || (local && url.scheme() == "http"))
		|| url.query().is_some()
		|| url.fragment().is_some()
		|| !url.username().is_empty()
		|| url.password().is_some()
	{
		return Err(wrong());
	}
	Ok(raw.trim_end_matches('/').to_owned())
}

impl Config {
	/// # Errors
	///
	/// `ValidationException` when the server has no Monzo settings, or one
	/// is wrong.
	pub(super) fn load(state: &BackendState) -> Result<Self> {
		let allowed: Vec<String> = state
			.secret("MONZO_ALLOWED_EMAILS")
			.unwrap_or_default()
			.split(',')
			.map(|email| email.trim().to_lowercase())
			.filter(|email| !email.is_empty())
			.collect();
		let (false, Some(key)) = (
			allowed.is_empty(),
			state.secret("MONZO_TOKEN_ENCRYPTION_KEY"),
		) else {
			return Err(unavailable());
		};
		secret_box::seal("check", &key)
			.map_err(|_| invalid("Invalid MONZO_TOKEN_ENCRYPTION_KEY."))?;
		let origin = url::Url::parse(&state.public_origin).ok();
		let reachable = origin.is_some_and(|url| {
			url.scheme() == "https"
				&& !matches!(
					url.host_str(),
					Some("localhost" | "127.0.0.1" | "[::1]") | None
				)
		});
		Ok(Self {
			key,
			allowed,
			api: address(state, "MONZO_BASE_URL", "https://api.monzo.com")?,
			auth: address(state, "MONZO_AUTH_URL", "https://auth.monzo.com")?,
			hooks: reachable.then(|| format!("{}{HOOK_PATH}/", state.public_origin)),
			http: reqwest::Client::builder()
				.timeout(Duration::from_secs(20))
				.redirect(reqwest::redirect::Policy::none())
				.build()
				.map_err(|_| ApiError::internal("Monzo transport unavailable."))?,
		})
	}

	/// Whether the server lets `user` link Monzo: the address they confirmed
	/// is on its list.
	pub(super) async fn allows(&self, state: &BackendState, user: User) -> bool {
		crate::mail::reminders::recipient(&state.db, user)
			.await
			.is_some_and(|email| self.allowed.contains(&email.to_lowercase()))
	}

	/// Where the person signs in to Monzo and says this client may reach it.
	pub(super) fn sign_in(&self, client: &str, back: &str, state: &str) -> Result<String> {
		url::Url::parse_with_params(
			&format!("{}/", self.auth),
			[
				("client_id", client),
				("redirect_uri", back),
				("response_type", "code"),
				("state", state),
			],
		)
		.map(String::from)
		.map_err(|_| ApiError::internal("Monzo transport unavailable."))
	}

	/// Trades a sign-in's code, or a refresh token, for new tokens. Never
	/// tried twice here: both can be spent only once.
	pub(super) async fn grant(&self, form: &[(&str, &str)]) -> std::result::Result<Granted, Fault> {
		let sent = self
			.http
			.post(format!("{}/oauth2/token", self.api))
			.form(form)
			.send()
			.await;
		read(sent.map_err(|_| Fault::Down)?).await
	}

	pub(super) async fn get<T: DeserializeOwned>(
		&self,
		access: &str,
		path: &str,
		query: &[(&str, String)],
	) -> std::result::Result<T, Fault> {
		self.patiently(|| {
			self.http
				.get(format!("{}{path}", self.api))
				.query(query)
				.bearer_auth(access)
		})
		.await
	}

	/// Ends the access token, and the refresh token with it.
	pub(super) async fn log_out(&self, access: &str) -> std::result::Result<(), Fault> {
		let _: serde::de::IgnoredAny = self
			.patiently(|| {
				self.http
					.post(format!("{}/oauth2/logout", self.api))
					.bearer_auth(access)
			})
			.await?;
		Ok(())
	}

	/// Asks Monzo to call `url` when `account` has a new transaction.
	pub(super) async fn hook(
		&self,
		access: &str,
		account: &str,
		url: &str,
	) -> std::result::Result<(), Fault> {
		let _: serde::de::IgnoredAny = self
			.patiently(|| {
				self.http
					.post(format!("{}/webhooks", self.api))
					.bearer_auth(access)
					.form(&[("account_id", account), ("url", url)])
			})
			.await?;
		Ok(())
	}

	/// Takes back every call this server asked for about `account`.
	pub(super) async fn unhook(
		&self,
		access: &str,
		account: &str,
	) -> std::result::Result<(), Fault> {
		let Some(ours) = &self.hooks else {
			return Ok(());
		};
		let hooks: Hooks = self
			.get(access, "/webhooks", &[("account_id", account.to_owned())])
			.await?;
		for hook in hooks
			.webhooks
			.iter()
			.filter(|hook| hook.url.starts_with(ours.as_str()))
		{
			let mut url =
				url::Url::parse(&format!("{}/webhooks", self.api)).map_err(|_| Fault::Refused)?;
			url.path_segments_mut()
				.map_err(|()| Fault::Refused)?
				.push(&hook.id);
			let _: serde::de::IgnoredAny = self
				.patiently(|| self.http.delete(url.clone()).bearer_auth(access))
				.await?;
		}
		Ok(())
	}

	/// Sends a request that is safe to send again, waiting when Monzo says
	/// it is busy.
	async fn patiently<T: DeserializeOwned>(
		&self,
		request: impl Fn() -> reqwest::RequestBuilder,
	) -> std::result::Result<T, Fault> {
		let mut tries = 1;
		loop {
			let sent = request().send().await;
			let busy = match &sent {
				Ok(response) => {
					response.status().as_u16() == 429 || response.status().is_server_error()
				}
				Err(_) => true,
			};
			if !busy || tries == TRIES {
				return read(sent.map_err(|_| Fault::Down)?).await;
			}
			let asked = sent
				.ok()
				.and_then(|response| {
					response
						.headers()
						.get("retry-after")?
						.to_str()
						.ok()?
						.trim()
						.parse()
						.ok()
				})
				.map(Duration::from_secs);
			tokio::time::sleep(asked.unwrap_or(PAUSE * tries).min(LONGEST_PAUSE)).await;
			tries += 1;
		}
	}
}

async fn read<T: DeserializeOwned>(response: reqwest::Response) -> std::result::Result<T, Fault> {
	match response.status().as_u16() {
		200..=299 => {}
		401 => return Err(Fault::Unauthorized),
		403 => return Err(Fault::Forbidden),
		408 | 429 | 500.. => return Err(Fault::Down),
		_ => return Err(Fault::Refused),
	}
	let bytes = crate::provider_body::read(response)
		.await
		.map_err(|()| Fault::Down)?;
	// Some answers, such as the one to a logout, have nothing in them.
	let bytes = if bytes.iter().all(u8::is_ascii_whitespace) {
		b"null".as_slice()
	} else {
		&bytes
	};
	serde_json::from_slice(bytes).map_err(|_| Fault::Down)
}
