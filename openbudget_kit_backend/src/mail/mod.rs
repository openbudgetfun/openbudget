//! Email delivery. `openbudget_mail` lays out every email; this sends invoices
//! and payment reminders directly
//! in-process (or via the optional signed Standard Webhooks route) through
//! LeptosKit's `WebhookMailer` shape or SMTP.
//!
//! When the optional HTTP route is mounted, the shared secret is its only
//! authority, so a request without a fresh, valid signature is refused before
//! its body is read as JSON.

pub(crate) mod reminders;
mod senders;

use std::sync::Arc;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::routing::post;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::Hmac;
use hmac::Mac;
use hmac::digest::CtOutput;
use openbudget_mail::Message;
pub(crate) use openbudget_mail::address::valid_recipient;
pub(crate) use openbudget_mail::invoice as template;
use senders::LogSender;
pub(crate) use senders::Mail;
#[cfg(test)]
pub(crate) use senders::Outbox;
#[cfg(test)]
pub(crate) use senders::SendError;
#[cfg(test)]
pub(crate) use senders::SendFuture;
pub(crate) use senders::Sender;
use senders::SmtpSender;
use senders::WebhookSender;
use sha2::Sha256;
use template::InvoiceEmail;

impl Mail {
	/// `message`, addressed to `to`.
	pub(crate) fn new(to: String, message: Message) -> Self {
		let Message {
			subject,
			text,
			html,
		} = message;
		Self {
			to,
			reply_to: None,
			subject,
			text,
			html,
		}
	}

	/// A checked invoice email, answered to the business that sent it.
	pub(crate) fn invoice(email: &InvoiceEmail) -> Self {
		Self {
			reply_to: email
				.reply_to
				.as_deref()
				.map(str::trim)
				.filter(|it| !it.is_empty())
				.map(str::to_owned),
			..Self::new(email.to.trim().to_owned(), template::render(email))
		}
	}
}

/// Optional webhook endpoint for posting invoice emails.
pub const INVOICE_MAIL_PATH: &str = "/api/mail/v1/invoices";

const SECRET: &str = "OPENBUDGET_MAIL_SECRET";
const WEBHOOK_URL: &str = "OPENBUDGET_MAIL_WEBHOOK_URL";
const WEBHOOK_SECRET: &str = "OPENBUDGET_MAIL_WEBHOOK_SECRET";
const SMTP_URL: &str = "OPENBUDGET_SMTP_URL";
const FROM: &str = "OPENBUDGET_MAIL_FROM";
const MAX_BODY: usize = 64 * 1024;
/// How far a request's timestamp may be from now, as Standard Webhooks
/// suggests, so a captured request cannot be replayed later.
const TOLERANCE: Duration = Duration::from_secs(5 * 60);

/// The mail route could not be set up. Never repeats a secret or a URL.
#[derive(Debug, thiserror::Error)]
pub enum MailStartupError {
	#[error("invalid mail configuration {0}")]
	InvalidConfiguration(&'static str),
}

/// Renders and delivers OpenBudget invoice and reminder emails.
#[derive(Clone)]
pub struct InvoiceMail(Arc<Service>);

struct Service {
	key: Vec<u8>,
	mailer: Arc<dyn Sender>,
	/// Set only for a real configured sender or an injected sender, never `LogSender`.
	auth_mailer: Option<Arc<dyn Sender>>,
	clock: fn() -> SystemTime,
}

impl InvoiceMail {
	fn build_mailer() -> Result<Arc<dyn Sender>, MailStartupError> {
		Ok(match (env(WEBHOOK_URL)?, env(WEBHOOK_SECRET)?) {
			(Some(url), Some(webhook_secret)) => Arc::new(
				WebhookSender::new(url, &webhook_secret, env(FROM)?)
					.ok_or(MailStartupError::InvalidConfiguration(WEBHOOK_SECRET))?,
			),
			(Some(_), None) | (None, Some(_)) => {
				return Err(MailStartupError::InvalidConfiguration(WEBHOOK_URL));
			}
			(None, None) => match (env(SMTP_URL)?, env(FROM)?) {
				(Some(url), Some(from)) => Arc::new(
					SmtpSender::new(&url, &from)
						.ok_or(MailStartupError::InvalidConfiguration(SMTP_URL))?,
				),
				(Some(_), None) => return Err(MailStartupError::InvalidConfiguration(FROM)),
				_ => Arc::new(LogSender),
			},
		})
	}

	fn from_parts(
		key: Vec<u8>,
		mailer: Arc<dyn Sender>,
		auth_mailer: Option<Arc<dyn Sender>>,
	) -> Self {
		Self(Arc::new(Service {
			key,
			mailer,
			auth_mailer,
			clock: SystemTime::now,
		}))
	}

	/// Creates an in-process invoice mailer from environment (defaults to `LogSender` in dev).
	pub fn from_env_direct() -> Result<Self, MailStartupError> {
		let mailer = Self::build_mailer()?;
		let auth_mailer = mailer.delivers_mail().then(|| Arc::clone(&mailer));
		Ok(Self::from_parts(Vec::new(), mailer, auth_mailer))
	}

	/// Reads the deployment's signed-webhook mail settings.
	///
	/// Without `OPENBUDGET_MAIL_SECRET` the HTTP route is not mounted. The mailer
	/// is a signed webhook when `OPENBUDGET_MAIL_WEBHOOK_URL` and
	/// `OPENBUDGET_MAIL_WEBHOOK_SECRET` are set, SMTP when
	/// `OPENBUDGET_SMTP_URL` and `OPENBUDGET_MAIL_FROM` are, and otherwise a
	/// log line, for development.
	pub fn from_env() -> Result<Option<Self>, MailStartupError> {
		let Some(secret) = env(SECRET)? else {
			return Ok(None);
		};
		let mailer = Self::build_mailer()?;
		let key = decode_secret(&secret)?;
		let auth_mailer = mailer.delivers_mail().then(|| Arc::clone(&mailer));
		Ok(Some(Self::from_parts(key, mailer, auth_mailer)))
	}

	/// A service signing with `secret` (raw, or `whsec_` and its base64) that
	/// sends through `mailer`.
	pub fn new(secret: &str, mailer: Arc<dyn Sender>) -> Result<Self, MailStartupError> {
		let key = decode_secret(secret)?;
		let auth_mailer = mailer.delivers_mail().then(|| Arc::clone(&mailer));
		Ok(Self::from_parts(key, mailer, auth_mailer))
	}

	/// The configured real or injected sender for authentication codes.
	///
	/// `None` when the mailer fell back to the development `LogSender`.
	pub(crate) fn auth_sender(&self) -> Option<Arc<dyn Sender>> {
		self.0.auth_mailer.clone()
	}

	/// Renders and sends an invoice email directly in-process (zero HTTP hop).
	pub(crate) async fn send_direct(&self, email: &InvoiceEmail) -> Result<(), String> {
		email.validate().map_err(|e| e.to_string())?;
		self.0
			.mailer
			.send(Mail::invoice(email))
			.await
			.map_err(|_| "Mail delivery failed.".to_owned())
	}

	/// The optional HTTP route, at [`INVOICE_MAIL_PATH`].
	pub fn router<S: Clone + Send + Sync + 'static>(self) -> Router<S> {
		Router::new()
			.route(INVOICE_MAIL_PATH, post(deliver))
			.with_state(self)
	}
}

fn env(name: &'static str) -> Result<Option<String>, MailStartupError> {
	match std::env::var(name) {
		Ok(value) if value.trim().is_empty() => Ok(None),
		Ok(value) => Ok(Some(value.trim().to_owned())),
		Err(std::env::VarError::NotPresent) => Ok(None),
		Err(std::env::VarError::NotUnicode(_)) => Err(MailStartupError::InvalidConfiguration(name)),
	}
}

fn decode_secret(secret: &str) -> Result<Vec<u8>, MailStartupError> {
	let key = match secret.strip_prefix("whsec_") {
		Some(encoded) => STANDARD
			.decode(encoded)
			.map_err(|_| MailStartupError::InvalidConfiguration(SECRET))?,
		None => secret.as_bytes().to_vec(),
	};
	if key.len() < 16 {
		return Err(MailStartupError::InvalidConfiguration(SECRET));
	}
	Ok(key)
}

/// Checks the Standard Webhooks headers against `body`.
fn verified(key: &[u8], headers: &HeaderMap, body: &[u8], now: SystemTime) -> bool {
	let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
	let (Some(id), Some(timestamp), Some(signatures)) = (
		header("webhook-id"),
		header("webhook-timestamp"),
		header("webhook-signature"),
	) else {
		return false;
	};
	let Ok(seconds) = timestamp.parse::<u64>() else {
		return false;
	};
	let Ok(now) = now.duration_since(UNIX_EPOCH) else {
		return false;
	};
	if now.as_secs().abs_diff(seconds) > TOLERANCE.as_secs() || id.len() > 256 {
		return false;
	}
	let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes any key length");
	mac.update(id.as_bytes());
	mac.update(b".");
	mac.update(timestamp.as_bytes());
	mac.update(b".");
	mac.update(body);
	let expected = mac.finalize();

	signatures.split(' ').any(|signature| {
		let Some(encoded) = signature.strip_prefix("v1,") else {
			return false;
		};
		let Ok(decoded) = STANDARD.decode(encoded) else {
			return false;
		};
		let Ok(tag): Result<[u8; 32], _> = decoded.try_into() else {
			return false;
		};
		// Constant time, so the signature cannot be guessed byte by byte.
		expected == CtOutput::<Hmac<Sha256>>::new(tag.into())
	})
}

async fn deliver(State(mail): State<InvoiceMail>, headers: HeaderMap, body: Bytes) -> StatusCode {
	if body.len() > MAX_BODY {
		return StatusCode::PAYLOAD_TOO_LARGE;
	}
	if !verified(&mail.0.key, &headers, &body, (mail.0.clock)()) {
		return StatusCode::UNAUTHORIZED;
	}
	let Ok(email) = serde_json::from_slice::<InvoiceEmail>(&body) else {
		return StatusCode::UNPROCESSABLE_ENTITY;
	};
	if email.validate().is_err() {
		return StatusCode::UNPROCESSABLE_ENTITY;
	}
	match mail.0.mailer.send(Mail::invoice(&email)).await {
		Ok(()) => StatusCode::ACCEPTED,
		// The provider's reason may hold addresses; the backend only needs to
		// know the send failed, so it can record it and tell the owner.
		Err(_) => StatusCode::BAD_GATEWAY,
	}
}

#[cfg(test)]
mod tests {
	use axum::body::Body;
	use axum::http::Request;
	use tower::ServiceExt;

	use super::senders::Outbox;

	use super::*;

	const KEY: &str = "a-test-secret-of-some-length";

	fn sign(body: &str, timestamp: u64) -> String {
		let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(KEY.as_bytes()).unwrap();
		mac.update(format!("msg_1.{timestamp}.{body}").as_bytes());
		format!("v1,{}", STANDARD.encode(mac.finalize().into_bytes()))
	}

	fn now() -> u64 {
		SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.unwrap()
			.as_secs()
	}

	fn body() -> String {
		serde_json::json!({
			"type": "invoice_email",
			"kind": "invoice",
			"to": "accounts@customer.example",
			"replyTo": "hello@acme.example",
			"subject": "Invoice INV-0001 from Acme Studio",
			"preview": "£1,440.00 due on 31 Dec 2026.",
			"brand": {"name": "Acme Studio", "accent": "#7C3AED", "logoUrl": null},
			"invoice": {
				"number": "INV-0001",
				"customerName": "Customer Co",
				"total": "£1,440.00",
				"amountDue": "£1,440.00",
				"dueDate": "31 Dec 2026",
				"late": false,
				"viewUrl": "https://api.example/invoices/token.pdf"
			},
			"message": null,
			"paymentDetails": "Sort code 00-00-00",
			"footer": null
		})
		.to_string()
	}

	async fn post(
		mailbox: &Arc<Outbox>,
		body: String,
		signature: String,
		timestamp: u64,
	) -> StatusCode {
		let route = InvoiceMail::new(KEY, mailbox.clone())
			.unwrap()
			.router::<()>();
		let request = Request::post(INVOICE_MAIL_PATH)
			.header("content-type", "application/json")
			.header("webhook-id", "msg_1")
			.header("webhook-timestamp", timestamp.to_string())
			.header("webhook-signature", signature)
			.body(Body::from(body))
			.unwrap();
		route.oneshot(request).await.unwrap().status()
	}

	#[tokio::test]
	async fn sends_a_signed_invoice_email() {
		let mailbox = Arc::new(Outbox::default());
		let timestamp = now();
		let body = body();

		let status = post(&mailbox, body.clone(), sign(&body, timestamp), timestamp).await;

		assert_eq!(status, StatusCode::ACCEPTED);
		let sent = mailbox.messages();
		assert_eq!(sent.len(), 1);
		assert_eq!(sent[0].to, "accounts@customer.example");
		assert_eq!(sent[0].subject, "Invoice INV-0001 from Acme Studio");
		assert!(sent[0].html.contains("#7C3AED"));
		assert_eq!(sent[0].reply_to.as_deref(), Some("hello@acme.example"));
		assert!(
			sent[0]
				.text
				.contains("https://api.example/invoices/token.pdf")
		);
	}

	#[tokio::test]
	async fn refuses_a_bad_or_stale_signature() {
		let mailbox = Arc::new(Outbox::default());
		let body = body();
		let stale = now() - 10 * 60;

		assert_eq!(
			post(&mailbox, body.clone(), sign("{}", now()), now()).await,
			StatusCode::UNAUTHORIZED
		);
		assert_eq!(
			post(&mailbox, body.clone(), sign(&body, stale), stale).await,
			StatusCode::UNAUTHORIZED
		);
		assert_eq!(
			post(&mailbox, body.clone(), "v1,not-base64!".into(), now()).await,
			StatusCode::UNAUTHORIZED
		);
		assert!(mailbox.messages().is_empty());
	}

	#[tokio::test]
	async fn refuses_a_signed_request_it_cannot_send() {
		let mailbox = Arc::new(Outbox::default());
		let timestamp = now();
		let body = body().replace("accounts@customer.example", "not an address");

		let status = post(&mailbox, body.clone(), sign(&body, timestamp), timestamp).await;

		assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
		assert!(mailbox.messages().is_empty());
	}

	#[test]
	fn verifies_the_standard_webhooks_example() {
		// The example from the Standard Webhooks specification.
		let key = decode_secret("whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw").unwrap();
		let mut headers = HeaderMap::new();
		headers.insert(
			"webhook-id",
			"msg_p5jXN8AQM9LWM0D4loKWxJek".parse().unwrap(),
		);
		headers.insert("webhook-timestamp", "1614265330".parse().unwrap());
		headers.insert(
			"webhook-signature",
			"v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE="
				.parse()
				.unwrap(),
		);
		let at = UNIX_EPOCH + Duration::from_secs(1_614_265_330);

		assert!(verified(&key, &headers, br#"{"test": 2432232314}"#, at));
		assert!(!verified(&key, &headers, br#"{"test": 2432232315}"#, at));

		// Multiple signatures (e.g. during secret rotation) and malformed tags.
		headers.insert(
			"webhook-signature",
			"v1,AAAA v2,ignored v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE="
				.parse()
				.unwrap(),
		);
		assert!(verified(&key, &headers, br#"{"test": 2432232314}"#, at));
		headers.insert("webhook-signature", "v1,AAAA".parse().unwrap());
		assert!(!verified(&key, &headers, br#"{"test": 2432232314}"#, at));
	}

	#[test]
	fn refuses_short_secrets() {
		assert!(decode_secret("short").is_err());
		assert!(decode_secret("whsec_!!").is_err());
	}

	#[test]
	fn log_sender_is_never_exposed_for_auth() {
		let logged = InvoiceMail::new(KEY, Arc::new(LogSender)).unwrap();
		assert!(logged.auth_sender().is_none());

		let outbox = Arc::new(Outbox::default());
		let injected = InvoiceMail::new(KEY, outbox).unwrap();
		assert!(injected.auth_sender().is_some());
	}
}
