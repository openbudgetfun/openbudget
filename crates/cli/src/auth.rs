//! Signing in and out, and keeping the sign-in fresh.

use std::io::IsTerminal;
use std::io::Read;
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;
use serde_json::json;
use sha2::Digest;
use sha2::Sha256;
use url::Url;

use crate::callback::Listener;
use crate::callback::Return;
use crate::error::Error;
use crate::error::Kind;
use crate::error::Result;
use crate::http::Answer;
use crate::http::Http;
use crate::http::Server;
use crate::http::unexpected;
use crate::store::Credential;
use crate::store::Level;
use crate::store::Place;
use crate::store::Store;

const CLIENT_NAME: &str = "OpenBudget command line";
/// How the server starts the access tokens people make in the app.
const TOKEN_PREFIX: &str = "obk_";
/// The server keeps a connect request this long.
const PATIENCE: Duration = Duration::from_mins(10);
/// An access token this close to its end is refreshed first.
const FRESH_SECONDS: i64 = 60;

/// The server's OAuth addresses, each checked to be on the server itself.
struct Endpoints {
	authorize: String,
	token: String,
	revoke: String,
	register: String,
}

fn discover(http: &Http) -> Result<Endpoints> {
	let server = http.server();
	let read = |path: &str| -> Result<Value> {
		let answer = http.get(&server.url(path))?;
		match answer.json() {
			Some(document) if answer.status == 200 => Ok(document),
			_ => Err(unexpected(server, &answer)),
		}
	};
	let wrong = |what: &str| {
		Error::failed(format!(
			"{} describes its sign-in for {what}, so it was not used.",
			server.name()
		))
		.next("Check the server address.")
	};
	let resource = read("/.well-known/oauth-protected-resource/mcp")?;
	let here = resource["authorization_servers"]
		.as_array()
		.is_some_and(|servers| servers.iter().any(|named| named == server.origin()));
	if resource["resource"] != server.mcp_url() || !here {
		return Err(wrong("another address"));
	}
	let document = read("/.well-known/oauth-authorization-server")?;
	if document["issuer"] != server.origin() {
		return Err(wrong("another address"));
	}
	let pkce = document["code_challenge_methods_supported"]
		.as_array()
		.is_some_and(|methods| methods.iter().any(|method| method == "S256"));
	if !pkce {
		return Err(wrong("an older kind of app"));
	}
	let endpoint = |name: &str| {
		document[name]
			.as_str()
			.filter(|address| server.owns(address))
			.map(str::to_owned)
			.ok_or_else(|| wrong("another address"))
	};
	Ok(Endpoints {
		authorize: endpoint("authorization_endpoint")?,
		token: endpoint("token_endpoint")?,
		revoke: endpoint("revocation_endpoint")?,
		register: endpoint("registration_endpoint")?,
	})
}

/// 256 random bits, for the verifier, the state and the nonce.
fn random() -> Result<String> {
	let mut bytes = [0; 32];
	getrandom::fill(&mut bytes)
		.map_err(|_| Error::failed("This computer could not make a random number."))?;
	Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn now() -> i64 {
	chrono::Utc::now().timestamp()
}

/// The highest level among an answer's scopes.
fn level_of(scope: &str) -> Option<Level> {
	let has = |name: &str| scope.split(' ').any(|scope| scope == name);
	if has("openbudget.write") {
		Some(Level::Write)
	} else if has("openbudget.propose") {
		Some(Level::Propose)
	} else if has("openbudget.read") {
		Some(Level::Read)
	} else {
		None
	}
}

fn scopes(level: Level) -> &'static str {
	match level {
		Level::Read => "openid email openbudget.read",
		Level::Propose => "openid email openbudget.read openbudget.propose",
		Level::Write => "openid email openbudget.read openbudget.propose openbudget.write",
	}
}

/// This computer as an app the server knows, until it signs out.
struct Client {
	id: String,
	registration_token: Option<String>,
}

fn register(http: &Http, endpoints: &Endpoints) -> Result<Client> {
	let metadata = json!({
		"client_name": CLIENT_NAME,
		"application_type": "native",
		"redirect_uris": [Listener::registered_uri()],
		"grant_types": ["authorization_code", "refresh_token"],
		"response_types": ["code"],
		"token_endpoint_auth_method": "none",
		// Every level, so the connect screen can offer them all.
		"scope": scopes(Level::Write),
	});
	let answer = http.post_json(&endpoints.register, None, &[], &metadata.to_string())?;
	let document = answer.json().unwrap_or_default();
	match document["client_id"].as_str() {
		Some(id) if matches!(answer.status, 200 | 201) => Ok(Client {
			id: id.to_owned(),
			registration_token: document["registration_access_token"]
				.as_str()
				.map(str::to_owned),
		}),
		_ => Err(unexpected(http.server(), &answer)),
	}
}

/// Removes the app from the server, which ends every token it holds. An app
/// already gone counts as removed.
fn unregister(http: &Http, endpoints: &Endpoints, id: &str, token: &str) -> Result<()> {
	let mut address = Url::parse(&endpoints.register)
		.map_err(|_| Error::failed("The server address is damaged."))?;
	if let Ok(mut path) = address.path_segments_mut() {
		path.push(id);
	}
	let answer = http.delete(address.as_str(), token)?;
	match answer.status {
		200..=299 | 401 | 404 => Ok(()),
		_ => Err(unexpected(http.server(), &answer)),
	}
}

/// Signs in with the browser.
fn browser_sign_in(
	http: &Http,
	endpoints: &Endpoints,
	client: &Client,
	level: Level,
	open: bool,
) -> Result<Credential> {
	let server = http.server();
	let listener = Listener::open().map_err(|error| {
		Error::failed(format!(
			"Could not listen for your browser on this computer: {error}."
		))
		.next("Sign in with an access token instead: `openbudget login --token-stdin`.")
	})?;
	let redirect_uri = listener.redirect_uri();
	let (verifier, state, nonce) = (random()?, random()?, random()?);
	let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
	let mut address = Url::parse(&endpoints.authorize)
		.map_err(|_| Error::failed("The server address is damaged."))?;
	address.query_pairs_mut().extend_pairs([
		("response_type", "code"),
		("client_id", &client.id),
		("redirect_uri", &redirect_uri),
		("scope", scopes(level)),
		("resource", &server.mcp_url()),
		("state", &state),
		("nonce", &nonce),
		// The `email` scope alone leaves the address out of the ID token.
		("claims", r#"{"id_token":{"email":null}}"#),
		("code_challenge", &challenge),
		("code_challenge_method", "S256"),
	]);

	let opened = open && open::that_detached(address.as_str()).is_ok();
	if opened {
		eprintln!(
			"Your browser is opening {}. If it does not, use this link:",
			server.name()
		);
	} else {
		eprintln!(
			"Open this link on this computer to sign in to {}:",
			server.name()
		);
	}
	eprintln!("\n  {address}\n");
	eprintln!("Waiting for you to choose what this computer may do. Press Ctrl+C to stop.");

	let code = match listener.wait(&state, server.origin(), PATIENCE) {
		Some(Return::Code(code)) => code,
		Some(Return::Refused(error)) if error == "access_denied" => {
			return Err(Error::new(
				Kind::SignIn,
				"You chose not to connect, so nothing changed.",
			));
		}
		Some(Return::Refused(_)) => {
			return Err(Error::sign_in(format!(
				"{} could not finish the sign-in.",
				server.name()
			)));
		}
		None => {
			return Err(Error::sign_in(
				"The sign-in link ran out after ten minutes.",
			));
		}
	};

	let answer = http.post_form(
		&endpoints.token,
		&[
			("grant_type", "authorization_code"),
			("code", &code),
			("redirect_uri", &redirect_uri),
			("code_verifier", &verifier),
			("client_id", &client.id),
			("resource", &server.mcp_url()),
		],
	)?;
	let tokens = Tokens::read(server, &answer)?;
	Ok(Credential::OAuth {
		client_id: client.id.clone(),
		registration_token: client.registration_token.clone(),
		email: tokens
			.id_token
			.as_deref()
			.and_then(|token| email_in(token, server.origin(), &client.id, &nonce)),
		access_token: tokens.access,
		refresh_token: tokens.refresh,
		expires_at: tokens.expires_at,
		level: tokens.level,
	})
}

/// What the token endpoint gave.
struct Tokens {
	access: String,
	refresh: String,
	id_token: Option<String>,
	expires_at: i64,
	level: Level,
}

impl Tokens {
	fn read(server: &Server, answer: &Answer) -> Result<Self> {
		let document = answer.json().unwrap_or_default();
		if answer.status == 400 || answer.status == 401 {
			return Err(match document["error"].as_str() {
				Some("invalid_grant" | "invalid_client") => {
					Error::sign_in(format!("Your sign-in to {} has ended.", server.name()))
				}
				_ => unexpected(server, answer),
			});
		}
		let text = |name: &str| {
			document[name]
				.as_str()
				.filter(|text| !text.is_empty())
				.map(str::to_owned)
		};
		let bearer = document["token_type"]
			.as_str()
			.is_some_and(|kind| kind.eq_ignore_ascii_case("bearer"));
		let level = document["scope"].as_str().and_then(level_of);
		match (text("access_token"), text("refresh_token"), level) {
			(Some(access), Some(refresh), Some(level)) if answer.status == 200 && bearer => {
				Ok(Self {
					access,
					refresh,
					id_token: text("id_token"),
					expires_at: now().saturating_add(document["expires_in"].as_i64().unwrap_or(0)),
					level,
				})
			}
			_ => Err(unexpected(server, answer)),
		}
	}
}

/// The email in an ID token, to show who is signed in. The token came
/// straight from the server's own token endpoint, so its signature adds
/// nothing (OpenID Connect Core 3.1.3.7), but it must be for this sign-in.
fn email_in(id_token: &str, issuer: &str, client_id: &str, nonce: &str) -> Option<String> {
	let payload = URL_SAFE_NO_PAD.decode(id_token.split('.').nth(1)?).ok()?;
	let claims: Value = serde_json::from_slice(&payload).ok()?;
	let ours = claims["iss"] == issuer && claims["aud"] == client_id && claims["nonce"] == nonce;
	claims["email"].as_str().filter(|_| ours).map(str::to_owned)
}

/// An access token from standard input. Never an argument, which other
/// programs and the shell's history can read.
fn token_from_stdin() -> Result<String> {
	let stdin = std::io::stdin();
	if stdin.is_terminal() {
		return Err(
			Error::usage("There is no access token on standard input.").next(
				"Send it from a file or a password manager: `openbudget login --token-stdin < token.txt`.",
			),
		);
	}
	let mut text = String::new();
	stdin
		.lock()
		.take(4096)
		.read_to_string(&mut text)
		.map_err(|_| Error::usage("Standard input is not an access token."))?;
	let token = text.trim();
	if !token.starts_with(TOKEN_PREFIX) || !token.bytes().all(|b| b.is_ascii_graphic()) {
		return Err(Error::usage(format!(
			"That is not an OpenBudget access token. They start with `{TOKEN_PREFIX}`."
		))
		.next("Make one in OpenBudget under More → Connected AI apps."));
	}
	Ok(token.to_owned())
}

/// How to sign in.
pub enum Way {
	Browser { level: Level, open: bool },
	TokenStdin,
}

/// Signs in, keeps the sign-in, and retires the one it replaces.
pub fn login(
	store: &Store,
	http: &Http,
	way: &Way,
	check: impl Fn(&str) -> Result<Level>,
) -> Result<(Credential, Place)> {
	let server = http.server();
	let (credential, endpoints) = match way {
		Way::TokenStdin => {
			let token = token_from_stdin()?;
			let level = check(&token)?;
			(Credential::Token { token, level }, None)
		}
		Way::Browser { level, open } => {
			let endpoints = discover(http)?;
			let client = register(http, &endpoints)?;
			let credential = browser_sign_in(http, &endpoints, &client, *level, *open)
				.inspect_err(|_| {
					if let Some(token) = &client.registration_token {
						let _ = unregister(http, &endpoints, &client.id, token);
					}
				})?;
			(credential, Some(endpoints))
		}
	};

	let lock = store.lock()?;
	// A keychain that cannot be read cannot stop a new sign-in.
	let old = store.load(server).ok().flatten().map(|(old, _)| old);
	let place = match store.save(&lock, server, &credential) {
		Ok(place) => place,
		Err(error) => {
			let _ = end(http, endpoints, &credential);
			return Err(error);
		}
	};
	let same_person = old
		.as_ref()
		.is_some_and(|old| old.email().is_some() && old.email() == credential.email());
	store.change_settings(&lock, |settings| {
		settings.server = Some(server.origin().to_owned());
		if !same_person && let Some(known) = settings.servers.get_mut(server.origin()) {
			known.budget = None;
		}
	})?;
	drop(lock);
	if let Some(old) = old {
		// The new sign-in works whether or not the old one could be ended.
		if let Err(error) = end(http, endpoints, &old) {
			eprintln!(
				"Your earlier sign-in on this computer could not be ended. {}\nDisconnect the older \
				 \"{CLIENT_NAME}\" in OpenBudget under More → Connected AI apps.",
				error.message
			);
		}
	}
	Ok((credential, place))
}

/// Ends a sign-in on the server. An access token made in the app can only be
/// revoked there.
fn end(http: &Http, endpoints: Option<Endpoints>, credential: &Credential) -> Result<()> {
	let Credential::OAuth {
		client_id,
		registration_token,
		refresh_token,
		..
	} = credential
	else {
		return Ok(());
	};
	let endpoints = match endpoints {
		Some(endpoints) => endpoints,
		None => discover(http)?,
	};
	let answer = http.post_form(
		&endpoints.revoke,
		&[
			("token", refresh_token),
			("token_type_hint", "refresh_token"),
			("client_id", client_id),
		],
	)?;
	// An app the person already disconnected is unknown to the server.
	if !matches!(answer.status, 200 | 401) {
		return Err(unexpected(http.server(), &answer));
	}
	match registration_token {
		Some(token) => unregister(http, &endpoints, client_id, token),
		None => Ok(()),
	}
}

/// What signing out did.
pub enum SignedOut {
	Ended,
	/// Forgotten here; the token itself works until it is revoked in the app.
	TokenForgotten,
	/// Forgotten here, but the server could not be told.
	OnlyHere(Error),
}

pub fn logout(store: &Store, http: &Http) -> Result<SignedOut> {
	let server = http.server();
	let lock = store.lock()?;
	let Some((credential, _)) = store.load(server)? else {
		return Err(Error::new(
			Kind::SignIn,
			format!("You are not signed in to {}.", server.name()),
		));
	};
	store.forget(&lock, server)?;
	drop(lock);
	if matches!(credential, Credential::Token { .. }) {
		return Ok(SignedOut::TokenForgotten);
	}
	Ok(match end(http, None, &credential) {
		Ok(()) => SignedOut::Ended,
		Err(error) => SignedOut::OnlyHere(error),
	})
}

/// The sign-in a command uses, refreshed when it needs to be.
pub struct Session {
	store: Store,
	http: Http,
	current: Mutex<Credential>,
	place: Place,
}

impl Session {
	pub fn open(store: Store, http: Http) -> Result<Self> {
		let server = http.server();
		let (credential, place) = store.load(server)?.ok_or_else(|| {
			Error::sign_in(format!("You are not signed in to {}.", server.name()))
		})?;
		Ok(Self {
			store,
			http,
			current: Mutex::new(credential),
			place,
		})
	}

	pub fn http(&self) -> &Http {
		&self.http
	}

	pub fn store(&self) -> &Store {
		&self.store
	}

	pub fn place(&self) -> Place {
		self.place
	}

	pub fn credential(&self) -> Credential {
		self.current
			.lock()
			.unwrap_or_else(std::sync::PoisonError::into_inner)
			.clone()
	}

	/// A token to send now.
	pub fn bearer(&self) -> Result<String> {
		match self.credential() {
			Credential::OAuth {
				access_token,
				expires_at,
				..
			} if expires_at - now() < FRESH_SECONDS => self.refresh(&access_token),
			credential => Ok(credential.bearer().to_owned()),
		}
	}

	/// A new token in place of `stale`, which the server refused or which is
	/// about to end.
	///
	/// A refresh token works once, and the server ends the whole sign-in when
	/// it sees one again. So this holds the lock, and first looks whether
	/// another command has already done it.
	pub fn refresh(&self, stale: &str) -> Result<String> {
		let server = self.http.server();
		let lock = self.store.lock()?;
		let (kept, _) = self
			.store
			.load(server)?
			.ok_or_else(|| Error::sign_in(format!("You have signed out of {}.", server.name())))?;
		let fresh = match kept {
			Credential::Token { .. } => {
				return Err(Error::sign_in(format!(
					"{} no longer accepts your access token.",
					server.name()
				))
				.next(
					"It may have been revoked. Make a new one in OpenBudget, or run `openbudget login`.",
				));
			}
			Credential::OAuth {
				ref access_token,
				expires_at,
				..
			} if access_token != stale && expires_at - now() >= FRESH_SECONDS => kept,
			Credential::OAuth {
				client_id,
				registration_token,
				refresh_token,
				email,
				..
			} => {
				let answer = self.http.post_form(
					&server.url("/oauth/token"),
					&[
						("grant_type", "refresh_token"),
						("refresh_token", &refresh_token),
						("client_id", &client_id),
						("resource", &server.mcp_url()),
					],
				)?;
				let tokens = Tokens::read(server, &answer)?;
				let fresh = Credential::OAuth {
					client_id,
					registration_token,
					access_token: tokens.access,
					refresh_token: tokens.refresh,
					expires_at: tokens.expires_at,
					level: tokens.level,
					email,
				};
				self.store.save(&lock, server, &fresh)?;
				fresh
			}
		};
		drop(lock);
		let bearer = fresh.bearer().to_owned();
		*self
			.current
			.lock()
			.unwrap_or_else(std::sync::PoisonError::into_inner) = fresh;
		Ok(bearer)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_level_is_the_highest_scope() {
		assert_eq!(level_of("openid email openbudget.read"), Some(Level::Read));
		assert_eq!(
			level_of("openbudget.propose openbudget.read"),
			Some(Level::Propose)
		);
		assert_eq!(level_of(scopes(Level::Write)), Some(Level::Write));
		assert_eq!(level_of("openid openbudget.writer"), None);
	}

	#[test]
	fn an_email_counts_only_for_this_sign_in() {
		let token =
			|claims: Value| format!("e30.{}.sig", URL_SAFE_NO_PAD.encode(claims.to_string()));
		let good = json!({"iss": "https://a", "aud": "c", "nonce": "n", "email": "me@example.com"});
		assert_eq!(
			email_in(&token(good.clone()), "https://a", "c", "n").as_deref(),
			Some("me@example.com")
		);
		for (name, value) in [("iss", "https://b"), ("aud", "d"), ("nonce", "m")] {
			let mut other = good.clone();
			other[name] = json!(value);
			assert_eq!(
				email_in(&token(other), "https://a", "c", "n"),
				None,
				"{name}"
			);
		}
		assert_eq!(email_in("nonsense", "https://a", "c", "n"), None);
	}

	#[test]
	fn random_values_are_long_and_differ() {
		let (one, two) = (random().unwrap(), random().unwrap());
		assert_eq!(one.len(), 43);
		assert_ne!(one, two);
	}
}
