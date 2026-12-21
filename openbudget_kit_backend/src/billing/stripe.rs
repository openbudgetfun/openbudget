//! Stripe: Checkout and the billing portal over raw HTTPS, webhook signature
//! verification, subscription parsing and the webhook handler.
//!
//! The client calls only the two endpoints it needs, with the secret key as a
//! bearer token. Provider errors never carry a response body.

use std::time::Duration;

use chrono::DateTime;
use chrono::Utc;
use hmac::Hmac;
use hmac::Mac;
use leptoskit_auth::Account as AuthAccount;
use leptoskit_auth::Event as AuthEvent;
use leptoskit_auth::EventKind as AuthEventKind;
use openbudget_db::BillingEvent;
use openbudget_db::Db;
use openbudget_db::Id;
use openbudget_db::NewBillingEvent;
use openbudget_db::NewStripeCustomer;
use openbudget_db::StripeCheckout;
use openbudget_db::StripeCustomer;
use serde_json::Value;
use sha2::Sha256;

use super::entitlements;
use super::entitlements::EntitlementSource;
use super::entitlements::EntitlementStatus;
use super::entitlements::ProviderEvent;
use super::entitlements::SubscriptionUpdate;
use super::errors;
use super::json;
use super::plan;
use crate::api::codec::ApiError;

/// How long a Checkout session stays open (Stripe allows 30 minutes to 24
/// hours). Account deletion waits this long, plus a margin, for its outcome.
pub(crate) const CHECKOUT_OPEN_MINUTES: i64 = 60;

/// Where the client sends requests unless a test points it elsewhere.
pub const STRIPE_API_URL: &str = "https://api.stripe.com";

/// The maximum accepted age of a webhook signature timestamp: five minutes.
pub const SIGNATURE_TOLERANCE_SECONDS: i64 = 300;

const PROVIDER: &str = "stripe";

/// What a subscription checkout needs.
#[derive(Clone, Debug)]
pub struct CheckoutRequest<'a> {
	pub price_id: &'a str,
	pub user_id: &'a str,
	pub success_url: &'a str,
	pub cancel_url: &'a str,
	/// The person's Stripe customer, bound to their account before checkout.
	pub customer_id: Option<&'a str>,
	/// Sent as `plan` subscription metadata, for people reading the
	/// subscription in Stripe. The webhook grants by price, not by this.
	pub plan_id: Option<&'a str>,
}

/// A created Checkout session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckoutSession {
	pub id: String,
	pub url: String,
}

/// Minimal Stripe API client for the checkout and billing portal flows.
#[derive(Clone, Debug)]
pub struct StripeClient {
	http: reqwest::Client,
	base_url: String,
}

impl StripeClient {
	/// A client for `base_url`, normally [`STRIPE_API_URL`].
	#[must_use]
	pub fn new(base_url: &str) -> Self {
		let http = reqwest::Client::builder()
			.timeout(Duration::from_secs(30))
			.build()
			.unwrap_or_default();
		Self {
			http,
			base_url: base_url.trim_end_matches('/').to_owned(),
		}
	}

	/// Creates the Stripe customer for an account. The idempotency key makes
	/// a repeated request for the same account return the same customer.
	///
	/// # Errors
	///
	/// `BillingProviderException` when Stripe refuses or answers without an id.
	pub async fn create_customer(&self, secret_key: &str, user_id: &str) -> Result<String, ApiError> {
		let response = self
			.post(
				"/v1/customers",
				secret_key,
				&[("metadata[user_id]", user_id)],
				Some(&format!("openbudget-customer-{user_id}")),
			)
			.await?;
		json::string(response.get("id"))
			.filter(|id| id.starts_with("cus_"))
			.map(str::to_owned)
			.ok_or_else(|| errors::provider_failed(PROVIDER, "missing customer id"))
	}

	/// Creates a subscription Checkout session, open for
	/// [`CHECKOUT_OPEN_MINUTES`], and returns its id and hosted URL.
	///
	/// # Errors
	///
	/// `BillingProviderException` when Stripe refuses or answers without a URL
	/// or an id.
	pub async fn create_checkout_session(
		&self,
		secret_key: &str,
		request: &CheckoutRequest<'_>,
	) -> Result<CheckoutSession, ApiError> {
		let mut fields = vec![
			("mode", "subscription"),
			("line_items[0][price]", request.price_id),
			("line_items[0][quantity]", "1"),
			("client_reference_id", request.user_id),
			("subscription_data[metadata][user_id]", request.user_id),
		];
		if let Some(plan_id) = request.plan_id {
			fields.push(("subscription_data[metadata][plan]", plan_id));
		}
		let expires_at = (Utc::now() + chrono::Duration::minutes(CHECKOUT_OPEN_MINUTES))
			.timestamp()
			.to_string();
		fields.push(("expires_at", &expires_at));
		fields.push(("success_url", request.success_url));
		fields.push(("cancel_url", request.cancel_url));
		if let Some(customer_id) = request.customer_id {
			fields.push(("customer", customer_id));
		}
		let response = self
			.post_form("/v1/checkout/sessions", secret_key, &fields)
			.await?;
		let url = url_from(&response, "missing checkout url")?;
		let id = json::string(response.get("id"))
			.map(str::to_owned)
			.ok_or_else(|| errors::provider_failed(PROVIDER, "missing checkout id"))?;
		Ok(CheckoutSession { id, url })
	}

	/// Creates a billing portal session and returns its hosted URL.
	///
	/// # Errors
	///
	/// `BillingProviderException` when Stripe refuses or answers without a URL.
	pub async fn create_portal_session(
		&self,
		secret_key: &str,
		customer_id: &str,
		return_url: &str,
	) -> Result<String, ApiError> {
		let response = self
			.post_form(
				"/v1/billing_portal/sessions",
				secret_key,
				&[("customer", customer_id), ("return_url", return_url)],
			)
			.await?;
		url_from(&response, "missing portal url")
	}

	/// Cancels a subscription at once, not at its period end. A
	/// subscription that has already ended is left as it is, and the
	/// idempotency key makes a repeated request return the first answer.
	///
	/// # Errors
	///
	/// `BillingProviderException` when Stripe is unreachable or refuses.
	pub async fn cancel_subscription(&self, secret_key: &str, subscription_id: &str) -> Result<(), ApiError> {
		let path = format!("/v1/subscriptions/{}", stripe_id(subscription_id)?);
		let subscription = self.get(&path, secret_key, &[]).await?;
		if matches!(
			json::string(subscription.get("status")),
			Some("canceled" | "incomplete_expired")
		) {
			return Ok(());
		}
		let request = self
			.http
			.delete(format!("{}{path}", self.base_url))
			.bearer_auth(secret_key)
			.header("Accept", "application/json")
			.header("Idempotency-Key", format!("openbudget-cancel-{subscription_id}"));
		Self::decode(request.send().await).await?;
		Ok(())
	}

	/// Refunds what an invoice took, in full. An invoice that took nothing,
	/// or whose payment was already refunded, is left as it is.
	///
	/// # Errors
	///
	/// `BillingProviderException` when Stripe is unreachable or refuses, or
	/// a paid invoice names no payment.
	pub async fn refund_invoice(&self, secret_key: &str, invoice_id: &str) -> Result<(), ApiError> {
		let path = format!("/v1/invoices/{}", stripe_id(invoice_id)?);
		let invoice = self.get(&path, secret_key, &[]).await?;
		let paid = json::string(invoice.get("status")) == Some("paid")
			&& invoice.get("amount_paid").and_then(Value::as_i64).unwrap_or(0) > 0;
		if !paid {
			return Ok(());
		}
		let payment = invoice
			.get("payments")
			.and_then(|p| p.get("data"))
			.and_then(Value::as_array)
			.and_then(|data| data.first())
			.and_then(|first| first.get("payment"));
		let target = object_id(invoice.get("payment_intent"))
			.map(|id| ("payment_intent", id))
			.or_else(|| object_id(invoice.get("charge")).map(|id| ("charge", id)))
			.or_else(|| {
				object_id(payment.and_then(|p| p.get("payment_intent"))).map(|id| ("payment_intent", id))
			})
			.ok_or_else(|| errors::provider_failed(PROVIDER, "paid invoice names no payment"))?;
		let (field, id) = (target.0, stripe_id(target.1)?);
		let refunds = self
			.get("/v1/refunds", secret_key, &[(field, id), ("limit", "1")])
			.await?;
		let refunded = refunds
			.get("data")
			.and_then(Value::as_array)
			.is_some_and(|data| !data.is_empty());
		if refunded {
			return Ok(());
		}
		self.post(
			"/v1/refunds",
			secret_key,
			&[(field, id)],
			Some(&format!("openbudget-refund-{invoice_id}")),
		)
		.await?;
		Ok(())
	}

	async fn get(&self, path: &str, secret_key: &str, query: &[(&str, &str)]) -> Result<Value, ApiError> {
		let request = self
			.http
			.get(format!("{}{path}", self.base_url))
			.query(query)
			.bearer_auth(secret_key)
			.header("Accept", "application/json");
		Self::decode(request.send().await).await
	}

	async fn decode(sent: Result<reqwest::Response, reqwest::Error>) -> Result<Value, ApiError> {
		let response = sent.map_err(|_| errors::provider_failed(PROVIDER, "unreachable"))?;
		let status = response.status();
		if !status.is_success() {
			return Err(errors::provider_failed(
				PROVIDER,
				&format!("status {}", status.as_u16()),
			));
		}
		let bytes = crate::provider_body::read(response)
			.await
			.map_err(|()| errors::provider_failed(PROVIDER, "invalid response"))?;
		let decoded: Value = serde_json::from_slice(&bytes)
			.map_err(|_| errors::provider_failed(PROVIDER, "invalid response"))?;
		if !decoded.is_object() {
			return Err(errors::provider_failed(PROVIDER, "invalid response"));
		}
		Ok(decoded)
	}

	async fn post_form(
		&self,
		path: &str,
		secret_key: &str,
		fields: &[(&str, &str)],
	) -> Result<Value, ApiError> {
		self.post(path, secret_key, fields, None).await
	}

	async fn post(
		&self,
		path: &str,
		secret_key: &str,
		fields: &[(&str, &str)],
		idempotency_key: Option<&str>,
	) -> Result<Value, ApiError> {
		let body = serde_urlencoded::to_string(fields)
			.map_err(|_| errors::provider_failed(PROVIDER, "invalid request"))?;
		let mut request = self
			.http
			.post(format!("{}{path}", self.base_url))
			.bearer_auth(secret_key)
			.header("Content-Type", "application/x-www-form-urlencoded")
			.header("Accept", "application/json");
		if let Some(key) = idempotency_key {
			request = request.header("Idempotency-Key", key);
		}
		Self::decode(request.body(body).send().await).await
	}
}

/// A Stripe object id, checked before it goes into a URL path.
fn stripe_id(id: &str) -> Result<&str, ApiError> {
	if !id.is_empty() && id.len() <= 255 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
		Ok(id)
	} else {
		Err(errors::provider_failed(PROVIDER, "invalid object id"))
	}
}

/// An object reference Stripe sends either as its id or expanded.
fn object_id(value: Option<&Value>) -> Option<&str> {
	let value = value?;
	json::string(Some(value)).or_else(|| json::string(value.get("id")))
}

fn url_from(response: &Value, missing: &str) -> Result<String, ApiError> {
	json::string(response.get("url"))
		.map(str::to_owned)
		.ok_or_else(|| errors::provider_failed(PROVIDER, missing))
}

/// Verifies a `Stripe-Signature` header.
///
/// Stripe sends `t=<unix seconds>,v1=<hex digest>` and may include several
/// `v1` entries while a signing secret is being rotated. The digest is
/// HMAC-SHA256 over `<t>.<raw body>`, and the timestamp must be within the
/// tolerance of `now` on either side.
#[must_use]
pub fn verify_signature(
	payload: &str,
	signature_header: &str,
	secret: &str,
	now: DateTime<Utc>,
	tolerance_seconds: i64,
) -> bool {
	if secret.is_empty() {
		return false;
	}
	let mut timestamp: Option<i64> = None;
	let mut candidates: Vec<Vec<u8>> = Vec::new();
	for part in signature_header.split(',') {
		let trimmed = part.trim();
		let Some(separator) = trimmed.find('=').filter(|&at| at > 0) else {
			continue;
		};
		let key = trimmed[..separator].trim();
		let value = trimmed[separator + 1..].trim();
		if key == "t" {
			if timestamp.is_none() {
				timestamp = value.parse().ok();
			}
		} else if key == "v1"
			&& let Some(bytes) = decode_hex(value)
		{
			candidates.push(bytes);
		}
	}
	let Some(timestamp) = timestamp else {
		return false;
	};
	if candidates.is_empty() {
		return false;
	}
	let tolerance = u64::try_from(tolerance_seconds).unwrap_or(0);
	if now.timestamp().abs_diff(timestamp) > tolerance {
		return false;
	}
	let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
		return false;
	};
	mac.update(format!("{timestamp}.{payload}").as_bytes());
	let digest = mac.finalize().into_bytes();
	let mut matched = false;
	for candidate in &candidates {
		matched |= constant_time_eq(candidate, &digest);
	}
	matched
}

fn decode_hex(value: &str) -> Option<Vec<u8>> {
	if value.is_empty() || value.len() % 2 == 1 || !value.is_ascii() {
		return None;
	}
	(0..value.len())
		.step_by(2)
		.map(|at| u8::from_str_radix(&value[at..at + 2], 16).ok())
		.collect()
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
	if left.len() != right.len() {
		return false;
	}
	left.iter()
		.zip(right)
		.fold(0u8, |difference, (a, b)| difference | (a ^ b))
		== 0
}

/// Compares two strings without leaking their contents through timing.
#[must_use]
pub fn constant_time_str_eq(left: &str, right: &str) -> bool {
	constant_time_eq(left.as_bytes(), right.as_bytes())
}

/// Maps a Stripe subscription status to an entitlement status, or `None`
/// for one OpenBudget does not record.
///
/// Stripe reports `canceled` immediately in some flows, so access is kept
/// until the paid period actually ends.
#[must_use]
pub fn map_status(
	stripe_status: &str,
	period_end: DateTime<Utc>,
	now: DateTime<Utc>,
) -> Option<EntitlementStatus> {
	match stripe_status {
		"active" | "trialing" => Some(EntitlementStatus::Active),
		"past_due" | "unpaid" => Some(EntitlementStatus::PastDue),
		"canceled" => Some(if period_end > now {
			EntitlementStatus::Canceled
		} else {
			EntitlementStatus::Expired
		}),
		"incomplete_expired" => Some(EntitlementStatus::Expired),
		_ => None,
	}
}

/// The prices this server sells, from `STRIPE_PRICE_ID` and
/// `STRIPE_PRIVATE_PRICE_ID`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prices {
	pub plus: Option<String>,
	pub private: Option<String>,
}

impl Prices {
	/// The plan a Stripe price sells, or `None` for a price this server does
	/// not sell.
	#[must_use]
	pub fn plan_for(&self, price_id: &str) -> Option<&'static str> {
		if self.private.as_deref() == Some(price_id) {
			Some(plan::PRIVATE_PLAN_ID)
		} else if self.plus.as_deref() == Some(price_id) {
			Some(plan::PLUS_PLAN_ID)
		} else {
			None
		}
	}
}

/// The price ids of a subscription's items.
fn price_ids(subscription: &Value) -> Vec<&str> {
	subscription
		.get("items")
		.and_then(|items| items.get("data"))
		.and_then(Value::as_array)
		.map(|items| {
			items
				.iter()
				.filter_map(|item| {
					let price = item.get("price")?;
					json::string(price.get("id")).or_else(|| json::string(Some(price)))
				})
				.collect()
		})
		.unwrap_or_default()
}

/// Returns the update a subscription object encodes, or `None` when it is
/// not one OpenBudget records. The plan comes from the subscription's price,
/// which must be one this server sells; metadata never grants a plan.
#[must_use]
pub fn parse_subscription(
	subscription: &Value,
	now: DateTime<Utc>,
	prices: &Prices,
) -> Option<SubscriptionUpdate> {
	let metadata = subscription.get("metadata");
	let user_id = json::uuid(json::string(metadata.and_then(|m| m.get("user_id"))))?;
	let external_id = json::string(subscription.get("id"))?;
	let stripe_status = json::string(subscription.get("status"))?;
	let (start, end) = period(subscription);
	let (start, end) = (start?, end?);
	if end <= start {
		return None;
	}
	let status = map_status(stripe_status, end, now)?;
	let [price_id] = price_ids(subscription)[..] else {
		return None;
	};
	let plan_id = prices.plan_for(price_id)?;
	Some(SubscriptionUpdate {
		user_id: Id::from_uuid(user_id),
		source: EntitlementSource::Stripe,
		external_id: external_id.to_owned(),
		status,
		current_period_start: start,
		current_period_end: end,
		plan_id: Some(plan_id.to_owned()),
	})
}

/// The period from the top-level fields, or from the first item when
/// Stripe moved them there.
fn period(subscription: &Value) -> (Option<DateTime<Utc>>, Option<DateTime<Utc>>) {
	let mut start = json::unix_seconds(subscription.get("current_period_start"));
	let mut end = json::unix_seconds(subscription.get("current_period_end"));
	if start.is_some() && end.is_some() {
		return (start, end);
	}
	if let Some(first) = subscription
		.get("items")
		.and_then(|items| items.get("data"))
		.and_then(Value::as_array)
		.and_then(|data| data.first())
	{
		start = start.or_else(|| json::unix_seconds(first.get("current_period_start")));
		end = end.or_else(|| json::unix_seconds(first.get("current_period_end")));
	}
	(start, end)
}

/// The HTTP outcome of one webhook delivery.
pub type WebhookResult = (u16, &'static str);

/// The provider name stored with each applied event id.
pub const EVENT_PROVIDER: &str = "stripe";

/// What the Stripe webhook needs from the server's settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebhookConfig {
	pub secret: Option<String>,
	pub prices: Prices,
	/// The secret key and API URL, used only to cancel a subscription whose
	/// account no longer exists. Either missing answers 503 for such an
	/// event, so Stripe retries once the server is configured.
	pub secret_key: Option<String>,
	pub api_url: Option<String>,
}

/// Verifies and processes one Stripe webhook delivery.
///
/// A missing secret answers 503 so Stripe retries once the server is
/// configured; a bad signature or body answers 400. Events OpenBudget does
/// not record, events that fail validation or do not match the checkout
/// binding, redeliveries, and events older than the one already applied
/// still answer 200 so Stripe stops resending them.
pub async fn handle_webhook(
	db: &Db,
	config: &WebhookConfig,
	raw_body: &str,
	signature: Option<&str>,
	now: DateTime<Utc>,
) -> Result<WebhookResult, ApiError> {
	let Some(secret) = config.secret.as_deref() else {
		return Ok((503, "stripe webhook unavailable"));
	};
	let Some(signature) = signature else {
		return Ok((400, "invalid signature"));
	};
	if !verify_signature(raw_body, signature, secret, now, SIGNATURE_TOLERANCE_SECONDS) {
		return Ok((400, "invalid signature"));
	}
	let Ok(event) = serde_json::from_str::<Value>(raw_body) else {
		return Ok((400, "invalid payload"));
	};
	let kind = json::string(event.get("type"));
	let object = event
		.get("data")
		.and_then(|data| data.get("object"))
		.filter(|object| object.is_object());
	let (Some(kind), Some(object)) = (kind, object) else {
		return Ok((400, "invalid payload"));
	};
	let outcome = match kind {
		"checkout.session.completed" => {
			verify_checkout(db, config, object, json::string(event.get("id"))).await
		}
		"customer.subscription.created"
		| "customer.subscription.updated"
		| "customer.subscription.deleted" => {
			let (Some(id), Some(created_at)) = (
				json::string(event.get("id")),
				json::unix_seconds(event.get("created")),
			) else {
				return Ok((400, "invalid payload"));
			};
			let event = ProviderEvent {
				provider: EVENT_PROVIDER,
				id: id.to_owned(),
				created_at,
			};
			record_subscription(db, config, object, &event, now).await
		}
		_ => Ok(()),
	};
	match outcome {
		Ok(()) => Ok((200, "ok")),
		// The old handler logged and acknowledged events it could not use.
		Err(error) if matches!(error.code, "ValidationException" | "ForbiddenException") => {
			eprintln!("billing: stripe {kind} event ignored: {}", error.code);
			Ok((200, "ok"))
		}
		Err(error) => Err(error),
	}
}

/// Checks a completed checkout against the binding stored when the session
/// was created: the session must be one this server made, for the account
/// it names and that account's customer. A missing customer link is
/// restored from the binding; an account's customer is never replaced.
async fn verify_checkout(
	db: &Db,
	config: &WebhookConfig,
	checkout: &Value,
	event_id: Option<&str>,
) -> Result<(), ApiError> {
	let (Some(session_id), Some(user_id), Some(customer_id)) = (
		json::string(checkout.get("id")),
		json::uuid(json::string(checkout.get("client_reference_id"))),
		json::string(checkout.get("customer")),
	) else {
		return Err(ApiError::validation("checkout session is incomplete"));
	};
	let user_id: Id<AuthAccount> = Id::from_uuid(user_id);
	let session = session_id.to_owned();
	let Some(binding) = StripeCheckout::query()
		.filter(|t| t.session_id.eq(session))
		.first(db)
		.await?
	else {
		// The binding goes with a deleted account: its payment is undone.
		if let Some(event_id) = event_id
			&& deleted_here(db, user_id).await?
		{
			return settle_for_deleted_account(
				db,
				config,
				event_id,
				object_id(checkout.get("subscription")),
				object_id(checkout.get("invoice")),
			)
			.await;
		}
		return Err(ApiError::validation("checkout session was not created here"));
	};
	if binding.user_id != user_id || binding.customer_id != customer_id {
		return Err(ApiError::forbidden(
			"checkout session does not match its binding",
		));
	}
	if let Some(by_user) = StripeCustomer::query()
		.filter(|t| t.user_id.eq(user_id))
		.first(db)
		.await?
	{
		if by_user.customer_id != customer_id {
			return Err(ApiError::forbidden(
				"the account already has another Stripe customer",
			));
		}
		return Ok(());
	}
	let customer = customer_id.to_owned();
	if StripeCustomer::query()
		.filter(|t| t.customer_id.eq(customer))
		.first(db)
		.await?
		.is_some()
	{
		// Already linked to another person; never move it.
		return Err(ApiError::forbidden(
			"the Stripe customer belongs to another account",
		));
	}
	NewStripeCustomer {
		user_id,
		customer_id: customer_id.to_owned(),
	}
	.insert(db)
	.await?;
	Ok(())
}

/// Records a subscription event, only for the customer bound to the account
/// its metadata names, and only in event order. A subscription that still
/// renews for an account deleted here is cancelled and its payment refunded.
async fn record_subscription(
	db: &Db,
	config: &WebhookConfig,
	subscription: &Value,
	event: &ProviderEvent,
	now: DateTime<Utc>,
) -> Result<(), ApiError> {
	let Some(update) = parse_subscription(subscription, now, &config.prices) else {
		return Ok(());
	};
	let Some(customer_id) = json::string(subscription.get("customer")) else {
		return Err(ApiError::validation("subscription has no customer"));
	};
	let user_id = update.user_id;
	let bound = StripeCustomer::query()
		.filter(|t| t.user_id.eq(user_id))
		.first(db)
		.await?;
	let Some(bound) = bound else {
		let renews = matches!(update.status, EntitlementStatus::Active | EntitlementStatus::PastDue);
		if renews && deleted_here(db, user_id).await? {
			return settle_for_deleted_account(
				db,
				config,
				&event.id,
				Some(&update.external_id),
				object_id(subscription.get("latest_invoice")),
			)
			.await;
		}
		return Err(ApiError::forbidden(
			"subscription customer is not bound to the account",
		));
	};
	if bound.customer_id != customer_id {
		return Err(ApiError::forbidden(
			"subscription customer is not bound to the account",
		));
	}
	entitlements::record_event(db, &update, event).await?;
	Ok(())
}

/// Whether this server deleted the account: the sign-in library keeps one
/// entry naming a deleted account's id. An id this server never knew, such
/// as one from another deployment sharing the Stripe account, is not.
pub(super) async fn deleted_here(db: &Db, user_id: Id<AuthAccount>) -> Result<bool, ApiError> {
	let id = user_id.to_string();
	Ok(AuthEvent::query()
		.filter(|e| e.kind.eq(AuthEventKind::AccountDeleted) & e.detail.eq(Some(id)))
		.count(&db.system("billing-webhook-deleted-account"))
		.await?
		> 0)
}

/// Undoes a payment that reached a deleted account: cancels its
/// subscription at once and refunds the invoice it paid, then stores the
/// event id, so a redelivery changes nothing. Any failure answers non-2xx
/// so Stripe retries; nothing is recorded against the deleted account.
async fn settle_for_deleted_account(
	db: &Db,
	config: &WebhookConfig,
	event_id: &str,
	subscription: Option<&str>,
	invoice: Option<&str>,
) -> Result<(), ApiError> {
	let seen = BillingEvent::query()
		.filter(|t| t.provider.eq(EVENT_PROVIDER.to_owned()) & t.event_id.eq(event_id.to_owned()))
		.count(db)
		.await?;
	if seen > 0 {
		return Ok(());
	}
	let (Some(secret_key), Some(api_url)) = (config.secret_key.as_deref(), config.api_url.as_deref()) else {
		return Err(errors::rail_unavailable("stripe cancellation is not configured"));
	};
	let client = StripeClient::new(api_url);
	if let Some(subscription) = subscription {
		client.cancel_subscription(secret_key, subscription).await?;
	}
	if let Some(invoice) = invoice {
		client.refund_invoice(secret_key, invoice).await?;
	}
	eprintln!("billing: stripe payment for a deleted account cancelled and refunded");
	match (NewBillingEvent {
		provider: EVENT_PROVIDER.to_owned(),
		event_id: event_id.to_owned(),
	})
	.insert(db)
	.await
	{
		Ok(_) | Err(openbudget_db::DbError::Conflict { .. }) => Ok(()),
		Err(error) => Err(error.into()),
	}
}

#[cfg(test)]
mod tests {
	use chrono::TimeZone;
	use serde_json::json;

	use super::*;

	fn hmac_hex(secret: &str, message: &str) -> String {
		let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
		mac.update(message.as_bytes());
		mac.finalize()
			.into_bytes()
			.iter()
			.map(|b| format!("{b:02x}"))
			.collect()
	}

	// stripe_signature_test.dart
	const SECRET: &str = "whsec_test_secret";

	fn now() -> DateTime<Utc> {
		Utc.with_ymd_and_hms(2026, 11, 4, 12, 0, 0).unwrap()
	}

	fn header_for(
		payload: &str,
		signing_secret: &str,
		at: DateTime<Utc>,
		extra: &[&str],
	) -> String {
		let seconds = at.timestamp();
		let digest = hmac_hex(signing_secret, &format!("{seconds}.{payload}"));
		let mut parts = vec![format!("t={seconds}")];
		parts.extend(extra.iter().map(|s| format!("v1={s}")));
		parts.push(format!("v1={digest}"));
		parts.join(",")
	}

	fn verify(payload: &str, header: &str) -> bool {
		verify_signature(payload, header, SECRET, now(), SIGNATURE_TOLERANCE_SECONDS)
	}

	#[test]
	fn a_correctly_signed_payload_is_accepted() {
		let payload = r#"{"id":"evt_1"}"#;
		assert!(verify(payload, &header_for(payload, SECRET, now(), &[])));
	}

	#[test]
	fn a_signature_from_another_secret_is_rejected() {
		let payload = r#"{"id":"evt_1"}"#;
		assert!(!verify(payload, &header_for(payload, "other", now(), &[])));
	}

	#[test]
	fn a_timestamp_older_than_five_minutes_is_rejected() {
		let payload = r#"{"id":"evt_1"}"#;
		let at = now() - chrono::Duration::minutes(6);
		assert!(!verify(payload, &header_for(payload, SECRET, at, &[])));
	}

	#[test]
	fn a_timestamp_in_the_future_is_rejected() {
		let payload = r#"{"id":"evt_1"}"#;
		let at = now() + chrono::Duration::minutes(6);
		assert!(!verify(payload, &header_for(payload, SECRET, at, &[])));
	}

	#[test]
	fn any_matching_v1_entry_is_accepted() {
		let payload = r#"{"id":"evt_1"}"#;
		let correct = header_for(payload, SECRET, now(), &[]);
		let correct = correct.rsplit("v1=").next().unwrap().to_owned();
		assert!(verify(
			payload,
			&header_for(payload, SECRET, now(), &["deadbeef", &correct])
		));
	}

	#[test]
	fn a_tampered_payload_is_rejected() {
		let header = header_for(r#"{"id":"evt_1"}"#, SECRET, now(), &[]);
		assert!(!verify(r#"{"id":"evt_2"}"#, &header));
	}

	#[test]
	fn a_header_without_v1_entries_is_rejected() {
		assert!(!verify("{}", "t=1234"));
	}

	#[test]
	fn constant_time_equal_values_match() {
		assert!(constant_time_str_eq("abc", "abc"));
	}

	#[test]
	fn constant_time_different_values_do_not_match() {
		assert!(!constant_time_str_eq("abc", "abd"));
		assert!(!constant_time_str_eq("abc", "ab"));
	}

	#[test]
	fn an_empty_secret_never_verifies() {
		let payload = "{}";
		let header = header_for(payload, "", now(), &[]);
		assert!(!verify_signature(payload, &header, "", now(), 300));
	}

	// stripe_subscription_parser_test.dart
	const USER_ID: &str = "20000000-0000-4000-a000-000000000010";

	fn parser_now() -> DateTime<Utc> {
		Utc.with_ymd_and_hms(2026, 11, 15, 0, 0, 0).unwrap()
	}

	fn period_start() -> DateTime<Utc> {
		Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap()
	}

	fn period_end() -> DateTime<Utc> {
		Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap()
	}

	const PLUS_PRICE: &str = "price_plus";
	const PRIVATE_PRICE: &str = "price_private";

	fn prices() -> Prices {
		Prices {
			plus: Some(PLUS_PRICE.into()),
			private: Some(PRIVATE_PRICE.into()),
		}
	}

	fn parse(subscription: &Value, now: DateTime<Utc>) -> Option<SubscriptionUpdate> {
		parse_subscription(subscription, now, &prices())
	}

	fn subscription(metadata: Option<Value>, top_level: bool, item: bool) -> Value {
		let mut value = json!({
			"id": "sub_123",
			"status": "active",
			"customer": "cus_123",
			"metadata": metadata.unwrap_or_else(|| json!({"user_id": USER_ID})),
			"items": {"data": [{"price": {"id": PLUS_PRICE}}]},
		});
		if top_level {
			value["current_period_start"] = json!(period_start().timestamp());
			value["current_period_end"] = json!(period_end().timestamp());
		}
		if item {
			value["items"]["data"][0]["current_period_start"] = json!(period_start().timestamp());
			value["items"]["data"][0]["current_period_end"] = json!(period_end().timestamp());
		}
		value
	}

	#[test]
	fn the_top_level_period_fields_are_used() {
		let update = parse(&subscription(None, true, false), parser_now()).unwrap();
		assert_eq!(update.user_id.to_string(), USER_ID);
		assert_eq!(update.external_id, "sub_123");
		assert_eq!(update.source, EntitlementSource::Stripe);
		assert_eq!(update.current_period_start, period_start());
		assert_eq!(update.current_period_end, period_end());
		assert_eq!(update.plan_id.as_deref(), Some(plan::PLUS_PLAN_ID));
	}

	#[test]
	fn the_item_period_fields_are_used_when_top_level_is_absent() {
		let update = parse(&subscription(None, false, true), parser_now()).unwrap();
		assert_eq!(update.current_period_start, period_start());
		assert_eq!(update.current_period_end, period_end());
	}

	#[test]
	fn missing_metadata_is_skipped() {
		assert!(parse(&subscription(Some(json!({})), true, true), parser_now()).is_none());
	}

	#[test]
	fn a_non_uuid_metadata_user_is_skipped() {
		let metadata = json!({"user_id": "not-a-uuid"});
		assert!(parse(&subscription(Some(metadata), true, true), parser_now()).is_none());
	}

	#[test]
	fn the_plan_comes_from_the_price_and_metadata_grants_nothing() {
		let mut private = subscription(None, true, true);
		private["items"]["data"][0]["price"]["id"] = json!(PRIVATE_PRICE);
		assert_eq!(
			parse(&private, parser_now()).unwrap().plan_id.as_deref(),
			Some(plan::PRIVATE_PLAN_ID)
		);
		// Private metadata on a Plus price is still Plus.
		let metadata = json!({"user_id": USER_ID, "plan": plan::PRIVATE_PLAN_ID});
		let update = parse(&subscription(Some(metadata), true, true), parser_now()).unwrap();
		assert_eq!(update.plan_id.as_deref(), Some(plan::PLUS_PLAN_ID));
	}

	#[test]
	fn a_price_this_server_does_not_sell_grants_nothing() {
		let mut other = subscription(None, true, true);
		other["items"]["data"][0]["price"]["id"] = json!("price_someone_else");
		assert!(parse(&other, parser_now()).is_none());
		let mut none = subscription(None, true, true);
		none["items"]["data"][0].as_object_mut().unwrap().remove("price");
		assert!(parse(&none, parser_now()).is_none());
		let mut two = subscription(None, true, true);
		two["items"]["data"] = json!([{"price": {"id": PLUS_PRICE}}, {"price": {"id": PRIVATE_PRICE}}]);
		assert!(parse(&two, parser_now()).is_none());
		// Nothing is sold while no price is configured.
		let unconfigured = parse_subscription(&subscription(None, true, true), parser_now(), &Prices::default());
		assert!(unconfigured.is_none());
	}

	#[test]
	fn an_extreme_signature_timestamp_is_rejected_without_overflow() {
		let payload = "{}";
		for header in ["t=-9223372036854775808,v1=00", "t=9223372036854775807,v1=00"] {
			assert!(!verify(payload, header));
		}
	}

	fn status(value: &str, end: Option<DateTime<Utc>>) -> Option<EntitlementStatus> {
		map_status(value, end.unwrap_or_else(period_end), parser_now())
	}

	#[test]
	fn active_and_trialing_grant_access() {
		assert_eq!(status("active", None), Some(EntitlementStatus::Active));
		assert_eq!(status("trialing", None), Some(EntitlementStatus::Active));
	}

	#[test]
	fn past_due_and_unpaid_are_past_due() {
		assert_eq!(status("past_due", None), Some(EntitlementStatus::PastDue));
		assert_eq!(status("unpaid", None), Some(EntitlementStatus::PastDue));
	}

	#[test]
	fn canceled_keeps_access_until_the_period_ends() {
		assert_eq!(status("canceled", None), Some(EntitlementStatus::Canceled));
		assert_eq!(
			status("canceled", Some(parser_now() - chrono::Duration::seconds(1))),
			Some(EntitlementStatus::Expired)
		);
	}

	#[test]
	fn incomplete_expired_is_expired() {
		assert_eq!(status("incomplete_expired", None), Some(EntitlementStatus::Expired));
	}

	#[test]
	fn incomplete_and_paused_are_ignored() {
		assert_eq!(status("incomplete", None), None);
		assert_eq!(status("paused", None), None);
	}

	#[test]
	fn unknown_statuses_are_ignored() {
		assert_eq!(status("mystery", None), None);
	}
}
