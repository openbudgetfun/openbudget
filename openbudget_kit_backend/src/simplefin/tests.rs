//! The client against a real HTTP server on loopback.
//!
//! [`Loopback`] swaps the address only after the client has checked it, and
//! then sends with the production transport's own settings.

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::extract::Request as Incoming;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::Response;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::DateTime;
use serde_json::json;
use url::Position;
use url::Url;

use super::SimplefinError;
use super::address::AccessAddress;
use super::address::AllowedHosts;
use super::client::ALLOWED_HOSTS;
use super::client::Client;
use super::client::Http;
use super::client::Reply;
use super::client::Request;
use super::client::Transport;
use super::history::Window;
use crate::BackendState;

const HOST: &str = "bridge.example.org";
const CLAIM_CODE: &str = "claimcodecanary";
const USER: &str = "usercanary";
/// `pass:canary/1` once decoded.
const ACCESS: &str = "https://usercanary:pass%3Acanary%2F1@bridge.example.org/simplefin";
const PASSWORD: &str = "pass:canary/1";

#[derive(Clone, Debug)]
struct Seen {
	line: String,
	headers: Vec<(String, String)>,
	body_bytes: usize,
}

impl Seen {
	fn header(&self, name: &str) -> Vec<&str> {
		self.headers
			.iter()
			.filter(|(key, _)| key == name)
			.map(|(_, value)| value.as_str())
			.collect()
	}
}

/// A scripted provider. A request with no reply left hangs, like a server
/// that never answers.
#[derive(Clone, Default)]
struct Provider {
	replies: Arc<Mutex<VecDeque<Response>>>,
	seen: Arc<Mutex<Vec<Seen>>>,
}

impl Provider {
	fn queue(&self, reply: impl IntoResponse) {
		self.replies
			.lock()
			.unwrap()
			.push_back(reply.into_response());
	}

	fn seen(&self) -> Vec<Seen> {
		self.seen.lock().unwrap().clone()
	}

	async fn answer(State(provider): State<Self>, request: Incoming) -> Response {
		let (parts, body) = request.into_parts();
		let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
		provider.seen.lock().unwrap().push(Seen {
			line: format!("{} {}", parts.method, parts.uri),
			headers: parts
				.headers
				.iter()
				.map(|(name, value)| (name.to_string(), value.to_str().unwrap().to_owned()))
				.collect(),
			body_bytes: body.len(),
		});
		let reply = provider.replies.lock().unwrap().pop_front();

		match reply {
			Some(reply) => reply,
			None => std::future::pending().await,
		}
	}
}

struct Loopback {
	http: Http,
	port: u16,
}

#[async_trait]
impl Transport for Loopback {
	async fn send(&self, mut request: Request<'_>) -> Result<Reply, SimplefinError> {
		assert_eq!(request.url.scheme(), "https");
		assert_eq!(request.url.host_str(), Some(HOST));
		assert!(request.url.username().is_empty() && request.url.password().is_none());

		let path = &request.url[Position::BeforePath..];
		request.url = Url::parse(&format!("http://127.0.0.1:{}{path}", self.port)).unwrap();
		self.http.send(request).await
	}
}

async fn start(timeout: Duration) -> (Provider, Client) {
	let provider = Provider::default();
	let app = Router::new()
		.fallback(Provider::answer)
		.with_state(provider.clone());
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let port = listener.local_addr().unwrap().port();
	tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
	let transport = Loopback {
		http: Http::plain(timeout),
		port,
	};

	(provider, Client::over(hosts(), Arc::new(transport)))
}

/// Long enough for a loaded build machine.
async fn started() -> (Provider, Client) {
	start(Duration::from_secs(60)).await
}

fn hosts() -> AllowedHosts {
	AllowedHosts::parse(HOST).unwrap()
}

fn token() -> String {
	STANDARD.encode(format!("https://{HOST}/simplefin/claim/{CLAIM_CODE}"))
}

fn window() -> Window {
	let at = |seconds| DateTime::from_timestamp(seconds, 0).unwrap();

	Window::new(at(1_795_943_152), at(1_798_535_152)).unwrap()
}

#[tokio::test]
async fn a_token_is_claimed_once_and_its_credentials_travel_only_as_basic_auth() {
	let (provider, client) = started().await;
	provider.queue(format!("{ACCESS}\n"));
	provider.queue(r#"{"errlist":[],"connections":[],"accounts":[]}"#);

	let access = client.claim(&token()).await.unwrap();
	let snapshot = client.accounts(&access, window()).await.unwrap();
	let seen = provider.seen();

	assert!(snapshot.accounts.is_empty() && snapshot.is_complete());
	assert_eq!(seen.len(), 2);
	assert_eq!(seen[0].line, format!("POST /simplefin/claim/{CLAIM_CODE}"));
	assert_eq!(seen[0].header("content-length"), ["0"]);
	assert_eq!(seen[0].body_bytes, 0);
	assert!(seen[0].header("authorization").is_empty());
	assert_eq!(
		seen[1].line,
		"GET /simplefin/accounts?version=2&start-date=1795943152&end-date=1798535152"
	);
	assert_eq!(
		seen[1].header("authorization"),
		[format!(
			"Basic {}",
			STANDARD.encode(format!("{USER}:{PASSWORD}"))
		)]
	);
}

#[tokio::test]
async fn an_address_that_is_not_allowed_is_never_called() {
	let (provider, client) = started().await;

	for address in [
		"https://evil.test/claim/a",
		"http://bridge.example.org/claim/a",
		"https://bridge.example.org:8443/claim/a",
		"https://user:pass@bridge.example.org/claim/a",
		"https://127.0.0.1/claim/a",
	] {
		assert_eq!(
			client.claim(&STANDARD.encode(address)).await.unwrap_err(),
			SimplefinError::UnsupportedProvider,
			"{address}"
		);
	}

	// A stored address stops working when its host leaves the list, whether
	// it is read back or was already in memory.
	let elsewhere = "https://u:p@old.example.net/simplefin";
	let old_hosts = AllowedHosts::parse("old.example.net").unwrap();
	let held = AccessAddress::parse(elsewhere, &old_hosts).unwrap();

	assert_eq!(
		client.reopen(elsewhere).unwrap_err(),
		SimplefinError::UnsupportedProvider
	);
	assert_eq!(
		client.accounts(&held, window()).await.unwrap_err(),
		SimplefinError::UnsupportedProvider
	);
	assert!(client.reopen(ACCESS).is_ok());
	assert!(provider.seen().is_empty());
}

#[tokio::test]
async fn a_claim_that_returns_an_address_elsewhere_is_refused() {
	let (provider, client) = started().await;
	let replies = [
		"https://u:p@evil.test/simplefin",
		"http://u:p@bridge.example.org/simplefin",
		"https://u:p@bridge.example.org:8443/simplefin",
		"https://bridge.example.org/simplefin",
		"https://u:p@169.254.169.254/simplefin",
		"<html>Thanks</html>",
		"",
	];

	for reply in replies {
		provider.queue(reply);
		assert_eq!(
			client.claim(&token()).await.unwrap_err(),
			SimplefinError::RefusedAddress,
			"{reply}"
		);
	}

	assert_eq!(provider.seen().len(), replies.len());
}

#[tokio::test]
async fn redirects_are_reported_and_not_followed() {
	let (provider, client) = started().await;
	let access = client.reopen(ACCESS).unwrap();

	for status in [301_u16, 302, 303, 307, 308] {
		let redirect = || {
			(
				StatusCode::from_u16(status).unwrap(),
				[("location", "/elsewhere")],
				"",
			)
		};

		provider.queue(redirect());
		assert_eq!(
			client.claim(&token()).await.unwrap_err(),
			SimplefinError::Status(status)
		);

		provider.queue(redirect());
		assert_eq!(
			client.accounts(&access, window()).await.unwrap_err(),
			SimplefinError::Status(status)
		);
	}

	let seen = provider.seen();
	assert_eq!(seen.len(), 10);
	assert!(
		seen.iter()
			.all(|request| !request.line.contains("elsewhere"))
	);
}

#[tokio::test]
async fn each_refusal_says_what_the_person_has_to_do() {
	let (provider, client) = started().await;
	let access = client.reopen(ACCESS).unwrap();

	for (status, claim, fetch) in [
		(403, SimplefinError::TokenUsed, SimplefinError::Reconnect),
		(
			402,
			SimplefinError::Status(402),
			SimplefinError::SubscriptionLapsed,
		),
		(401, SimplefinError::Status(401), SimplefinError::Reconnect),
		(
			429,
			SimplefinError::Status(429),
			SimplefinError::Status(429),
		),
		(
			500,
			SimplefinError::Status(500),
			SimplefinError::Status(500),
		),
	] {
		// Error bodies can repeat what was sent.
		let reply = || {
			(
				StatusCode::from_u16(status).unwrap(),
				format!("bad login for {ACCESS}"),
			)
		};

		provider.queue(reply());
		assert_eq!(client.claim(&token()).await.unwrap_err(), claim);

		provider.queue(reply());
		assert_eq!(client.accounts(&access, window()).await.unwrap_err(), fetch);
	}

	let used = SimplefinError::TokenUsed.to_string();
	assert!(used.contains("someone else") && used.contains("switch it off at the provider"));
}

#[tokio::test]
async fn a_provider_that_stalls_is_given_up_on() {
	let (provider, client) = start(Duration::from_secs(1)).await;
	let access = client.reopen(ACCESS).unwrap();

	// No answer at all.
	assert_eq!(
		client.claim(&token()).await.unwrap_err(),
		SimplefinError::ClaimInterrupted
	);
	assert_eq!(
		client.accounts(&access, window()).await.unwrap_err(),
		SimplefinError::Unreachable
	);

	// Headers, one piece of the body, and then nothing.
	let started = futures_util::stream::iter([Ok::<_, io::Error>("{")]);
	let body = futures_util::StreamExt::chain(started, futures_util::stream::pending());
	provider.queue(Body::from_stream(body));
	assert!(client.accounts(&access, window()).await.is_err());
	// A loaded machine may give up before the request arrives.
	assert!(provider.seen().len() <= 3, "nothing is sent twice");
}

#[tokio::test]
async fn an_oversized_answer_is_refused() {
	let (provider, client) = started().await;
	let access = client.reopen(ACCESS).unwrap();
	let padded = |bytes: usize| format!(r#"{{"accounts":[]{}}}"#, " ".repeat(bytes - 15));
	let limit = crate::provider_body::MAX_BYTES;

	provider.queue(padded(limit));
	assert!(client.accounts(&access, window()).await.is_ok());

	provider.queue(padded(limit + 1));
	assert_eq!(
		client.accounts(&access, window()).await.unwrap_err(),
		SimplefinError::Unreadable
	);

	provider.queue(format!("{ACCESS}{}", " ".repeat(4096)));
	assert_eq!(
		client.claim(&token()).await.unwrap_err(),
		SimplefinError::ClaimInterrupted
	);
}

#[tokio::test]
async fn a_failed_bank_leaves_the_others_and_quotes_no_credentials() {
	let (provider, client) = started().await;
	let access = client.reopen(ACCESS).unwrap();
	provider.queue(
		json!({
			"errlist": [{
				"code": "con.auth", "conn_id": "CON-1",
				"msg": format!("Login {USER} / {PASSWORD} failed at {ACCESS}"),
			}],
			"connections": [{"conn_id": "CON-1", "name": "One"}, {"conn_id": "CON-2", "name": "Two"}],
			"accounts": [{"id": "1", "conn_id": "CON-2", "name": "Current", "currency": "GBP",
				"balance": "5.00", "balance-date": 1_798_535_152}],
		})
		.to_string(),
	);

	let snapshot = client.accounts(&access, window()).await.unwrap();

	assert_eq!(snapshot.accounts.len(), 1);
	assert_eq!(
		snapshot.problems[0].message,
		"Login [removed] / [removed] failed at [link removed]"
	);
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl io::Write for Log {
	fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
		self.0.lock().unwrap().extend_from_slice(bytes);
		Ok(bytes.len())
	}

	fn flush(&mut self) -> io::Result<()> {
		Ok(())
	}
}

#[tokio::test]
async fn no_log_error_or_debug_output_shows_the_token_or_credentials() {
	let log = Log::default();
	let writer = log.clone();
	let subscriber = tracing_subscriber::fmt()
		.with_max_level(tracing::Level::TRACE)
		.with_writer(move || writer.clone())
		.finish();
	let _guard = tracing::subscriber::set_default(subscriber);
	tracing::info!("simplefin log capture active");

	let (provider, client) = start(Duration::from_secs(5)).await;
	let mut shown = String::new();
	provider.queue(ACCESS);
	let access = client.claim(&token()).await.unwrap();
	shown += &format!("{access:?}");
	provider.queue(r#"{"accounts":[]}"#);
	shown += &format!("{:?}", client.accounts(&access, window()).await.unwrap());

	for reply in [
		(StatusCode::FORBIDDEN, ACCESS),
		(StatusCode::FOUND, ACCESS),
		(StatusCode::OK, "https://usercanary:pass@evil.test/"),
	] {
		provider.queue(reply);
		let error = client.claim(&token()).await.unwrap_err();
		shown += &format!("{error} {error:?}");

		provider.queue(reply);
		let error = client.accounts(&access, window()).await.unwrap_err();
		shown += &format!("{error} {error:?}");
	}

	// A closed port fails inside reqwest, whose own error prints the address.
	let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
	let port = closed.local_addr().unwrap().port();
	drop(closed);
	let transport = Loopback {
		http: Http::plain(Duration::from_secs(5)),
		port,
	};
	let unreachable = Client::over(hosts(), Arc::new(transport));
	let claim = unreachable.claim(&token()).await.unwrap_err();
	let fetch = unreachable.accounts(&access, window()).await.unwrap_err();
	assert_eq!(claim, SimplefinError::ClaimInterrupted);
	assert_eq!(fetch, SimplefinError::Unreachable);
	shown += &format!("{claim} {claim:?} {fetch} {fetch:?}");

	let logged = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
	assert!(logged.contains("simplefin log capture active"));
	let basic = STANDARD.encode(format!("{USER}:{PASSWORD}"));

	for secret in [
		CLAIM_CODE,
		USER,
		PASSWORD,
		"pass%3Acanary",
		&token(),
		&basic,
	] {
		assert!(!shown.contains(secret), "{secret} in {shown}");
		assert!(!logged.contains(secret), "{secret} was logged");
	}
}

#[tokio::test]
async fn the_server_setting_turns_it_on() {
	for (setting, want) in [
		(None, Some(SimplefinError::Off)),
		(Some(" "), Some(SimplefinError::Off)),
		(
			Some("https://bridge.example.org"),
			Some(SimplefinError::InvalidSetting),
		),
		(Some("bridge.example.org"), None),
	] {
		let state = BackendState::new_with_providers(
			openbudget_db::open_in_memory().await.unwrap(),
			"https://app.openbudget.test",
			b"synthetic-simplefin-test-signing-key",
			None,
			move |name| {
				(name == ALLOWED_HOSTS)
					.then(|| setting.map(str::to_owned))
					.flatten()
			},
		)
		.unwrap();

		assert_eq!(Client::load(&state).err(), want, "{setting:?}");
	}
}

/// The production transport refuses plain HTTP even if a check were missed.
#[tokio::test]
async fn the_production_transport_never_connects_over_plain_http() {
	let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
	listener.set_nonblocking(true).unwrap();
	let address = format!("http://{}/", listener.local_addr().unwrap());
	let sent = Http::new()
		.unwrap()
		.send(Request {
			method: reqwest::Method::GET,
			url: Url::parse(&address).unwrap(),
			access: None,
			max_bytes: 1,
		})
		.await;

	assert_eq!(sent.err(), Some(SimplefinError::Unreachable));
	assert_eq!(
		listener.accept().unwrap_err().kind(),
		io::ErrorKind::WouldBlock
	);
}
