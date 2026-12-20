//! Where a laid-out email goes: a signed webhook in the same shape as
//! LeptosKit's `WebhookMailer`, so a receiver written for a LeptosKit app
//! works unchanged, SMTP, or a log line during development.
//!
//! `leptoskit_auth` only exports its mailers together with a sign-in
//! database, which this backend does not have, so the senders live here.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
#[cfg(test)]
use std::sync::Mutex;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::Hmac;
use hmac::Mac;
use lettre::AsyncSmtpTransport;
use lettre::AsyncTransport;
use lettre::Message;
use lettre::Tokio1Executor;
use lettre::message::Mailbox;
use lettre::message::MultiPart;
use sha2::Sha256;

const WEBHOOK_TIMEOUT: Duration = Duration::from_secs(15);

/// One email, ready to send.
#[derive(Clone, PartialEq, Eq)]
pub struct Mail {
	pub to: String,
	pub reply_to: Option<String>,
	pub subject: String,
	pub text: String,
	pub html: String,
}

impl fmt::Debug for Mail {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("Mail")
			.field("to", &"[redacted]")
			.field("reply_to", &self.reply_to.as_ref().map(|_| "[redacted]"))
			.field("subject", &self.subject)
			.field("text", &"[redacted]")
			.field("html", &"[redacted]")
			.finish()
	}
}

/// The email could not be sent. Never holds a URL, password, address or body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("mail delivery failed")]
pub struct SendError;

impl SendError {
	#[cfg(test)]
	pub(crate) fn new(_provider_error: impl Into<String>) -> Self {
		Self
	}
}

pub type SendFuture<'a> = Pin<Box<dyn Future<Output = Result<(), SendError>> + Send + 'a>>;

/// Sends an email somewhere.
pub trait Sender: Send + Sync + 'static {
	fn send(&self, mail: Mail) -> SendFuture<'_>;

	/// Sends `mail` so that sending it again with the same `key` is one
	/// email, where the provider can tell: a signed webhook carries the key
	/// as its `webhook-id`, which Standard Webhooks receivers deduplicate.
	/// SMTP has no such key, so there it is a plain send.
	fn send_once(&self, mail: Mail, key: &str) -> SendFuture<'_> {
		let _ = key;
		self.send(mail)
	}

	/// Whether this sender delivers real email rather than logging it.
	fn delivers_mail(&self) -> bool {
		true
	}
}

/// Posts each email as JSON to a URL, signed the Standard Webhooks way:
///
/// ```text
/// webhook-id: msg_…
/// webhook-timestamp: 1767225600
/// webhook-signature: v1,<base64 HMAC-SHA-256 of "{id}.{timestamp}.{body}">
///
/// {"type":"email","from":…,"to":…,"subject":…,"text":…,"html":…,"replyTo":…}
/// ```
///
/// The body is LeptosKit's `WebhookMailer` body plus `replyTo`, so the
/// customer's answer reaches the business rather than OpenBudget.
pub struct WebhookSender {
	client: reqwest::Client,
	url: String,
	key: Vec<u8>,
	from: Option<String>,
}

impl WebhookSender {
	/// `secret` is raw, or `whsec_` and its base64.
	pub fn new(url: String, secret: &str, from: Option<String>) -> Option<Self> {
		let key = match secret.strip_prefix("whsec_") {
			Some(encoded) => STANDARD.decode(encoded).ok()?,
			None => secret.as_bytes().to_vec(),
		};
		if key.is_empty() {
			return None;
		}
		let client = reqwest::Client::builder()
			.timeout(WEBHOOK_TIMEOUT)
			.redirect(reqwest::redirect::Policy::none())
			.build()
			.ok()?;
		Some(Self {
			client,
			url,
			key,
			from,
		})
	}

	pub(crate) fn payload(&self, mail: &Mail) -> String {
		serde_json::json!({
			"type": "email",
			"from": self.from,
			"to": mail.to,
			"replyTo": mail.reply_to,
			"subject": mail.subject,
			"text": mail.text,
			"html": mail.html,
		})
		.to_string()
	}

	pub(crate) fn signature(&self, id: &str, timestamp: u64, body: &str) -> String {
		let mut mac =
			<Hmac<Sha256> as Mac>::new_from_slice(&self.key).expect("HMAC takes any key length");
		mac.update(format!("{id}.{timestamp}.{body}").as_bytes());
		format!("v1,{}", STANDARD.encode(mac.finalize().into_bytes()))
	}

	/// The `webhook-id` for a keyed send: the same key always gives the
	/// same id, and the id does not reveal the key.
	pub(crate) fn keyed_id(&self, key: &str) -> String {
		let mut mac =
			<Hmac<Sha256> as Mac>::new_from_slice(&self.key).expect("HMAC takes any key length");
		mac.update(b"openbudget-idempotency.");
		mac.update(key.as_bytes());
		format!("msg_{}", URL_SAFE_NO_PAD.encode(&mac.finalize().into_bytes()[..18]))
	}

	async fn post_with<F: Future<Output = Result<reqwest::StatusCode, SendError>>>(
		&self,
		mail: Mail,
		send: impl FnOnce(reqwest::RequestBuilder) -> F,
	) -> Result<(), SendError> {
		let id = format!(
			"msg_{}",
			URL_SAFE_NO_PAD.encode(uuid::Uuid::new_v4().as_bytes())
		);
		self.post_as(id, mail, send).await
	}

	async fn post_as<F: Future<Output = Result<reqwest::StatusCode, SendError>>>(
		&self,
		id: String,
		mail: Mail,
		send: impl FnOnce(reqwest::RequestBuilder) -> F,
	) -> Result<(), SendError> {
		let timestamp = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.map_or(0, |elapsed| elapsed.as_secs());
		let body = self.payload(&mail);
		let request = self
			.client
			.post(&self.url)
			.header("content-type", "application/json")
			.header("webhook-id", &id)
			.header("webhook-timestamp", timestamp.to_string())
			.header("webhook-signature", self.signature(&id, timestamp, &body))
			.body(body);
		let status = send(request).await?;
		if status.is_success() {
			Ok(())
		} else {
			Err(SendError)
		}
	}
}

async fn transmit(request: reqwest::RequestBuilder) -> Result<reqwest::StatusCode, SendError> {
	// Only the status crosses the transport boundary. URLs and replies stay private.
	request
		.send()
		.await
		.map(|response| response.status())
		.map_err(|_| SendError)
}

impl Sender for WebhookSender {
	fn send(&self, mail: Mail) -> SendFuture<'_> {
		Box::pin(self.post_with(mail, transmit))
	}

	fn send_once(&self, mail: Mail, key: &str) -> SendFuture<'_> {
		let id = self.keyed_id(key);
		Box::pin(self.post_as(id, mail, transmit))
	}
}

/// Sends over SMTP, with TLS: `smtps://user:password@host` or
/// `smtp://user:password@host:587?tls=required`.
pub struct SmtpSender {
	transport: AsyncSmtpTransport<Tokio1Executor>,
	from: Mailbox,
}

impl SmtpSender {
	pub fn new(url: &str, from: &str) -> Option<Self> {
		let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(url)
			.ok()?
			.build();
		Some(Self {
			transport,
			from: from.parse().ok()?,
		})
	}

	pub(crate) fn message(&self, mail: Mail) -> Result<Message, SendError> {
		let to: Mailbox = mail.to.parse().map_err(|_| SendError)?;
		let mut builder = Message::builder()
			.from(self.from.clone())
			.to(to)
			.subject(mail.subject);
		if let Some(reply_to) = mail.reply_to {
			let reply_to: Mailbox = reply_to.parse().map_err(|_| SendError)?;
			builder = builder.reply_to(reply_to);
		}
		builder
			.multipart(MultiPart::alternative_plain_html(mail.text, mail.html))
			.map_err(|_| SendError)
	}

	async fn deliver(&self, mail: Mail) -> Result<(), SendError> {
		let message = self.message(mail)?;
		self.transport.send(message).await.map_err(|_| SendError)?;
		Ok(())
	}
}

impl Sender for SmtpSender {
	fn send(&self, mail: Mail) -> SendFuture<'_> {
		Box::pin(self.deliver(mail))
	}
}

/// Writes a line instead of sending, for development.
#[derive(Debug, Default)]
pub struct LogSender;

impl Sender for LogSender {
	fn delivers_mail(&self) -> bool {
		false
	}

	fn send(&self, mail: Mail) -> SendFuture<'_> {
		Box::pin(async move {
			eprintln!(
				"[invoice mail] would send {:?} to {}",
				mail.subject, mail.to
			);
			Ok(())
		})
	}
}

/// Keeps every email in memory, for tests.
#[cfg(test)]
#[derive(Debug, Default)]
pub struct Outbox(Mutex<Vec<Mail>>);

#[cfg(test)]
impl Outbox {
	pub fn messages(&self) -> Vec<Mail> {
		self.0.lock().expect("outbox lock").clone()
	}
}

#[cfg(test)]
impl Sender for Outbox {
	fn send(&self, mail: Mail) -> SendFuture<'_> {
		self.0.lock().expect("outbox lock").push(mail);
		Box::pin(async { Ok(()) })
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn mail() -> Mail {
		Mail {
			to: "accounts@customer.example".into(),
			reply_to: Some("hello@acme.example".into()),
			subject: "Invoice INV-0001 from Acme Studio".into(),
			text: "Plain".into(),
			html: "<p>Rich</p>".into(),
		}
	}

	#[test]
	fn webhook_body_matches_leptoskit_and_adds_reply_to() {
		let sender = WebhookSender::new(
			"https://mail.example/hook".into(),
			"whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw",
			Some("Acme <billing@acme.example>".into()),
		)
		.unwrap();
		let body: serde_json::Value = serde_json::from_str(&sender.payload(&mail())).unwrap();

		assert_eq!(body["type"], "email");
		assert_eq!(body["from"], "Acme <billing@acme.example>");
		assert_eq!(body["to"], "accounts@customer.example");
		assert_eq!(body["replyTo"], "hello@acme.example");
		assert_eq!(body["html"], "<p>Rich</p>");
		assert_eq!(
			sender.signature(
				"msg_p5jXN8AQM9LWM0D4loKWxJek",
				1_614_265_330,
				r#"{"test": 2432232314}"#
			),
			"v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE="
		);
	}

	#[tokio::test]
	async fn a_keyed_send_reuses_its_webhook_id() {
		let sender =
			WebhookSender::new("https://mail.example/hook".into(), "synthetic-secret", None)
				.unwrap();
		let first = sender.keyed_id("notice-reminder:1:2026-12-11");
		assert_eq!(first, sender.keyed_id("notice-reminder:1:2026-12-11"));
		assert_ne!(first, sender.keyed_id("notice-reminder:1:2026-12-12"));
		assert!(!first.contains("notice"));
		let seen = std::sync::Mutex::new(None);
		sender
			.post_as(first.clone(), mail(), |builder| {
				let request = builder.build().unwrap();
				*seen.lock().unwrap() = Some(request.headers()["webhook-id"].to_str().unwrap().to_owned());
				async { Ok(reqwest::StatusCode::ACCEPTED) }
			})
			.await
			.unwrap();
		assert_eq!(seen.lock().unwrap().as_deref(), Some(first.as_str()));
	}

	#[tokio::test]
	async fn webhook_refusal_discards_the_provider_response() {
		let sender =
			WebhookSender::new("https://mail.example/hook".into(), "synthetic-secret", None)
				.unwrap();
		let result = sender
			.post_with(mail(), |builder| async {
				let request = builder.build().unwrap();
				assert_eq!(request.method(), reqwest::Method::POST);
				let body =
					std::str::from_utf8(request.body().unwrap().as_bytes().unwrap()).unwrap();
				assert_eq!(body, sender.payload(&mail()));
				let headers = request.headers();
				assert_eq!(
					headers["webhook-signature"],
					sender.signature(
						headers["webhook-id"].to_str().unwrap(),
						headers["webhook-timestamp"]
							.to_str()
							.unwrap()
							.parse()
							.unwrap(),
						body
					)
				);
				Ok(reqwest::StatusCode::SERVICE_UNAVAILABLE)
			})
			.await;
		assert_eq!(result.unwrap_err().to_string(), "mail delivery failed");
	}
	// The SMTP pool needs a runtime, even to be dropped.
	#[tokio::test]
	async fn smtp_message_sets_reply_to_and_both_parts() {
		let sender =
			SmtpSender::new("smtp://localhost:2525", "Acme <billing@acme.example>").unwrap();
		let message = String::from_utf8(sender.message(mail()).unwrap().formatted()).unwrap();

		assert!(message.contains("Reply-To: hello@acme.example"));
		assert!(message.contains("multipart/alternative"));
		assert!(message.contains("text/html"));
	}

	#[tokio::test]
	async fn bad_settings_are_refused() {
		assert!(WebhookSender::new("https://x.example".into(), "whsec_!!", None).is_none());
		assert!(SmtpSender::new("not a url", "a@b.example").is_none());
		assert!(SmtpSender::new("smtp://localhost", "not an address").is_none());
	}

	#[tokio::test]
	async fn resend_smtp_url_parses_and_honors_configured_sender() {
		let url = "smtps://resend:re_dummy_key_for_tests@smtp.resend.com:465";
		let first_from = "billing@mail.openbudget.example";
		let second_from = "alerts@mail.openbudget.example";

		for (from, other) in [(first_from, second_from), (second_from, first_from)] {
			let sender = SmtpSender::new(url, from).expect("Resend SMTP URL parses");
			let message = String::from_utf8(sender.message(mail()).unwrap().formatted()).unwrap();
			assert!(message.contains(&format!("From: {from}")));
			assert!(!message.contains(other));
		}
	}
}
