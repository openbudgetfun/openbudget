//! Ports of the old server's billing integration tests:
//! `entitlement_service_test.dart`, `webhook_handlers_test.dart`,
//! `solana_billing_test.dart` and `stripe_client_test.dart`, plus the RPC
//! surface (`billing/*`) and its fail-closed settings.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;

use axum::Router;
use axum::body::Body;
use axum::body::Bytes;
use axum::body::to_bytes;
use axum::http::HeaderMap;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use axum::routing::post;
use chrono::DateTime;
use chrono::Duration;
use chrono::TimeZone;
use chrono::Utc;
use hmac::Hmac;
use hmac::Mac;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entitlement;
use openbudget_db::Id;
use openbudget_db::NewStripeCheckout;
use openbudget_db::NewStripeCustomer;
use openbudget_db::SolanaBillingPayment;
use openbudget_db::StripeCheckout;
use openbudget_db::SolanaBillingChallenge;
use openbudget_db::StripeCustomer;
use serde_json::Value;
use serde_json::json;
use sha2::Sha256;
use solana_kit_core::Signature;
use solana_kit_core::crypto::Keypair;
use tower::ServiceExt;

use super::entitlements::EntitlementSource;
use super::entitlements::EntitlementStatus;
use super::entitlements::SubscriptionUpdate;
use super::solana::address;
use super::solana::chain::SubscriptionSnapshot;
use super::solana::chain::fake::FakeChain;
use super::solana::collector;
use super::solana::service::SolanaBillingService;
use super::*;
use crate::api::state::BackendState;

mod approvals;
mod deleted_account;
mod offer;
#[cfg(feature = "history-rehearsal")]
mod postgres;

// ── Fixtures ────────────────────────────────────────────────────────────────

async fn state_with(settings: &[(&str, &str)]) -> BackendState {
	let db = openbudget_db::open_in_memory().await.unwrap();
	let map: HashMap<String, String> = settings
		.iter()
		.map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
		.collect();
	BackendState::new_with_providers(
		db,
		"https://app.openbudget.test",
		b"synthetic-signing-key-for-billing-tests",
		None,
		move |name| map.get(name).cloned(),
	)
	.unwrap()
}

async fn state() -> BackendState {
	state_with(&[]).await
}

/// A verified account, standing in for `ensureAuthUsers`.
async fn user(state: &BackendState, name: &str) -> Id<AuthAccount> {
	let email = leptoskit_db::Email::parse(&format!("{name}@billing.openbudget.test")).unwrap();
	leptoskit_auth::ensure_verified_email_account(&state.db.system("openbudget-auth"), &email)
		.await
		.unwrap()
}

/// A signed-in account and its bearer token.
async fn signed_in(state: &BackendState, name: &str) -> (Id<AuthAccount>, String) {
	let auth = crate::api::auth::register_email_password(
		state,
		&format!("{name}@billing.openbudget.test"),
		"SyntheticPassphrase1!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.unwrap();
	(auth.auth_user_id.parse().unwrap(), auth.token)
}

fn at(y: i32, m: u32, d: u32) -> DateTime<Utc> {
	Utc.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap()
}

fn period_start() -> DateTime<Utc> {
	at(2026, 11, 1)
}

fn period_end() -> DateTime<Utc> {
	at(2026, 12, 1)
}

fn mid_period() -> DateTime<Utc> {
	at(2026, 11, 15)
}

fn update(user_id: Id<AuthAccount>) -> SubscriptionUpdate {
	SubscriptionUpdate {
		user_id,
		source: EntitlementSource::Stripe,
		external_id: "sub_1".into(),
		status: EntitlementStatus::Active,
		current_period_start: period_start(),
		current_period_end: period_end(),
		plan_id: None,
	}
}

async fn rows(state: &BackendState) -> Vec<Entitlement> {
	Entitlement::query().all(&state.db).await.unwrap()
}

async fn rows_for(state: &BackendState, user_id: Id<AuthAccount>) -> Vec<Entitlement> {
	Entitlement::query()
		.filter(|t| t.user_id.eq(user_id))
		.all(&state.db)
		.await
		.unwrap()
}

/// Sends one request through the full API router.
async fn send(
	state: &BackendState,
	path: &str,
	token: Option<&str>,
	extra: &[(&str, &str)],
	body: String,
) -> (StatusCode, Bytes) {
	let mut request = Request::post(path)
		.header(header::CONTENT_TYPE, "application/json")
		.header(header::ACCEPT, "application/json");
	if let Some(token) = token {
		request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
	}
	for (name, value) in extra {
		request = request.header(*name, *value);
	}
	let response = crate::api::router::<()>(state.clone())
		.oneshot(request.body(Body::from(body)).unwrap())
		.await
		.unwrap();
	let status = response.status();
	(status, to_bytes(response.into_body(), usize::MAX).await.unwrap())
}

async fn rpc(state: &BackendState, method: &str, token: Option<&str>, args: Value) -> (StatusCode, Value) {
	let (status, bytes) = send(state, &format!("/billing/{method}"), token, &[], args.to_string()).await;
	let body = serde_json::from_slice(&bytes)
		.unwrap_or_else(|_| panic!("{method} answered a body that is not JSON: {bytes:?}"));
	(status, body)
}

// ── entitlement_service_test.dart: when recording ───────────────────────────

#[tokio::test]
async fn the_first_event_inserts_a_row() {
	let state = state().await;
	let user_id = user(&state, "first").await;
	let entitlement = record(&state.db, &update(user_id)).await.unwrap();
	assert_eq!(entitlement.status, "active");
	assert_eq!(entitlement.current_period_end, period_end());
	assert_eq!(rows(&state).await.len(), 1);
}

#[tokio::test]
async fn replaying_the_same_subscription_updates_it_in_place() {
	let state = state().await;
	let user_id = user(&state, "replay").await;
	let first = record(&state.db, &update(user_id)).await.unwrap();
	let renewed = record(
		&state.db,
		&SubscriptionUpdate {
			current_period_start: period_end(),
			current_period_end: at(2027, 1, 1),
			..update(user_id)
		},
	)
	.await
	.unwrap();
	assert_eq!(renewed.id, first.id);
	assert_eq!(renewed.current_period_end, at(2027, 1, 1));
	assert_eq!(rows(&state).await.len(), 1);
}

#[tokio::test]
async fn the_same_id_on_another_rail_is_a_separate_row() {
	let state = state().await;
	let user_id = user(&state, "rails").await;
	record(&state.db, &update(user_id)).await.unwrap();
	record(
		&state.db,
		&SubscriptionUpdate {
			source: EntitlementSource::Solana,
			..update(user_id)
		},
	)
	.await
	.unwrap();
	assert_eq!(rows(&state).await.len(), 2);
}

#[tokio::test]
async fn a_subscription_cannot_move_to_another_user() {
	let state = state().await;
	let owner = user(&state, "owner").await;
	let other = user(&state, "other").await;
	record(&state.db, &update(owner)).await.unwrap();
	let error = record(&state.db, &update(other)).await.unwrap_err();
	assert_eq!(error.code, "ForbiddenException");
	assert_eq!(rows(&state).await[0].user_id, owner);
}

#[tokio::test]
async fn an_empty_external_id_is_rejected() {
	let state = state().await;
	let user_id = user(&state, "empty").await;
	let error = record(
		&state.db,
		&SubscriptionUpdate {
			external_id: String::new(),
			..update(user_id)
		},
	)
	.await
	.unwrap_err();
	assert_eq!(error.code, "ValidationException");
}

#[tokio::test]
async fn a_period_that_ends_before_it_starts_is_rejected() {
	let state = state().await;
	let user_id = user(&state, "backwards").await;
	let error = record(
		&state.db,
		&SubscriptionUpdate {
			current_period_start: period_end(),
			current_period_end: period_start(),
			..update(user_id)
		},
	)
	.await
	.unwrap_err();
	assert_eq!(error.code, "ValidationException");
	assert!(rows(&state).await.is_empty());
}

#[tokio::test]
async fn an_update_without_a_plan_moves_private_back_to_plus() {
	let state = state().await;
	let user_id = user(&state, "downgrade").await;
	record(
		&state.db,
		&SubscriptionUpdate {
			plan_id: Some(PRIVATE_PLAN_ID.into()),
			..update(user_id)
		},
	)
	.await
	.unwrap();
	assert!(includes_privacy(&state.db, user_id, mid_period()).await.unwrap());
	record(&state.db, &update(user_id)).await.unwrap();
	assert!(!includes_privacy(&state.db, user_id, mid_period()).await.unwrap());
}

// ── entitlement_service_test.dart: when checking access ─────────────────────

async fn recorded(state: &BackendState, name: &str, status: EntitlementStatus) -> Id<AuthAccount> {
	let user_id = user(state, name).await;
	record(
		&state.db,
		&SubscriptionUpdate {
			status,
			external_id: format!("sub_{name}"),
			..update(user_id)
		},
	)
	.await
	.unwrap();
	user_id
}

#[tokio::test]
async fn an_active_period_grants_access() {
	let state = state().await;
	let user_id = recorded(&state, "active", EntitlementStatus::Active).await;
	assert!(active_for(&state.db, user_id, mid_period()).await.unwrap().is_some());
}

#[tokio::test]
async fn a_past_due_period_still_grants_access() {
	let state = state().await;
	let user_id = recorded(&state, "pastdue", EntitlementStatus::PastDue).await;
	assert!(active_for(&state.db, user_id, mid_period()).await.unwrap().is_some());
}

#[tokio::test]
async fn a_cancelled_period_grants_access_until_it_ends() {
	let state = state().await;
	let user_id = recorded(&state, "cancelled", EntitlementStatus::Canceled).await;
	assert!(active_for(&state.db, user_id, mid_period()).await.unwrap().is_some());
	assert!(active_for(&state.db, user_id, period_end()).await.unwrap().is_none());
}

#[tokio::test]
async fn an_expired_subscription_grants_nothing() {
	let state = state().await;
	let user_id = recorded(&state, "expired", EntitlementStatus::Expired).await;
	assert!(active_for(&state.db, user_id, mid_period()).await.unwrap().is_none());
}

#[tokio::test]
async fn the_period_ending_last_wins() {
	let state = state().await;
	let user_id = recorded(&state, "twice", EntitlementStatus::Active).await;
	record(
		&state.db,
		&SubscriptionUpdate {
			source: EntitlementSource::AppStore,
			external_id: "rc_1".into(),
			current_period_end: at(2027, 1, 1),
			..update(user_id)
		},
	)
	.await
	.unwrap();
	let entitlement = active_for(&state.db, user_id, mid_period()).await.unwrap().unwrap();
	assert_eq!(entitlement.source, "appStore");
}

#[tokio::test]
async fn another_user_gets_nothing() {
	let state = state().await;
	recorded(&state, "payer", EntitlementStatus::Active).await;
	let other = user(&state, "freeloader").await;
	assert!(active_for(&state.db, other, mid_period()).await.unwrap().is_none());
	assert!(!includes_privacy(&state.db, other, mid_period()).await.unwrap());
}

#[tokio::test]
async fn require_active_throws_without_a_subscription() {
	let state = state().await;
	let user_id = user(&state, "free").await;
	let error = require_active(&state.db, user_id, mid_period()).await.unwrap_err();
	assert_eq!(error.code, "EntitlementRequiredException");
	assert_eq!(error.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn only_an_active_private_plan_includes_privacy() {
	let state = state().await;
	let user_id = user(&state, "private").await;
	assert!(!includes_privacy(&state.db, user_id, mid_period()).await.unwrap());
	record(
		&state.db,
		&SubscriptionUpdate {
			plan_id: Some(PRIVATE_PLAN_ID.into()),
			..update(user_id)
		},
	)
	.await
	.unwrap();
	assert!(includes_privacy(&state.db, user_id, mid_period()).await.unwrap());
	assert!(!includes_privacy(&state.db, user_id, period_end()).await.unwrap());
}

#[tokio::test]
async fn only_active_or_past_due_subscriptions_are_renewing() {
	let state = state().await;
	let cancelled = recorded(&state, "renew-cancelled", EntitlementStatus::Canceled).await;
	let past_due = recorded(&state, "renew-pastdue", EntitlementStatus::PastDue).await;
	let free = user(&state, "renew-free").await;
	assert!(!has_renewing_subscription(&state.db, cancelled).await.unwrap());
	assert!(has_renewing_subscription(&state.db, past_due).await.unwrap());
	assert!(!has_renewing_subscription(&state.db, free).await.unwrap());
}

// ── entitlement_service_test.dart: when calling the billing endpoint ────────

#[tokio::test]
async fn a_free_user_has_no_entitlement() {
	let state = state().await;
	let (_, token) = signed_in(&state, "endpoint-free").await;
	let (status, body) = rpc(&state, "getEntitlement", Some(&token), json!({})).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body, Value::Null);
}

#[tokio::test]
async fn a_paying_user_sees_their_subscription() {
	let state = state().await;
	let (user_id, token) = signed_in(&state, "endpoint-paying").await;
	let now = Utc::now();
	record(
		&state.db,
		&SubscriptionUpdate {
			current_period_start: now - Duration::days(1),
			current_period_end: now + Duration::days(29),
			plan_id: Some(PRIVATE_PLAN_ID.into()),
			..update(user_id)
		},
	)
	.await
	.unwrap();
	let (status, body) = rpc(&state, "getEntitlement", Some(&token), json!({})).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body["externalId"], "sub_1");
	assert_eq!(body["source"], "stripe");
	assert_eq!(body["status"], "active");
	assert_eq!(body["planId"], PRIVATE_PLAN_ID);
	assert_eq!(body["userId"], user_id.to_string());
	let parsed: openbudget_api::Entitlement = serde_json::from_value(body).unwrap();
	assert_eq!(parsed.plan(), openbudget_api::Plan::Private);
}

#[tokio::test]
async fn an_anonymous_caller_is_rejected_by_every_method() {
	let state = state().await;
	for method in [
		"getEntitlement",
		"createStripeCheckout",
		"createStripeCheckoutForPlan",
		"createStripePortal",
		"getSolanaPlan",
		"prepareSolanaSubscription",
		"prepareSolanaCancellation",
		"submitSolanaTransaction",
		"confirmSolanaCancellation",
		"solanaSubscriptionChallenge",
		"confirmSolanaSubscription",
	] {
		let (status, body) = rpc(&state, method, None, json!({})).await;
		assert_eq!(status, StatusCode::UNAUTHORIZED, "{method}");
		assert_eq!(body["code"], "AuthenticationRequiredException", "{method}");
	}
	let (status, _) = rpc(&state, "noSuchMethod", None, json!({})).await;
	assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn entitlements_are_readable_over_lkw_too() {
	let state = state().await;
	let (user_id, token) = signed_in(&state, "endpoint-lkw").await;
	let now = Utc::now();
	record(
		&state.db,
		&SubscriptionUpdate {
			current_period_start: now - Duration::days(1),
			current_period_end: now + Duration::days(29),
			..update(user_id)
		},
	)
	.await
	.unwrap();
	let response = crate::api::router::<()>(state.clone())
		.oneshot(
			Request::post("/billing/getEntitlement")
				.header(header::AUTHORIZATION, format!("Bearer {token}"))
				.header(header::CONTENT_TYPE, "application/json")
				.header(header::ACCEPT, crate::api::codec::LKW_CONTENT_TYPE)
				.body(Body::from("{}"))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(response.status(), StatusCode::OK);
	let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
	let parsed: Option<openbudget_api::Entitlement> =
		leptoskit_wire::from_bytes_with(&bytes, None, &leptoskit_wire::Limits::default(), true)
			.unwrap();
	assert_eq!(parsed.unwrap().external_id, "sub_1");
}

// ── webhook_handlers_test.dart: Stripe ──────────────────────────────────────

const WEBHOOK_SECRET: &str = "whsec_test_secret";
const REVENUECAT_SECRET: &str = "rc_test_secret";

fn stripe_header(payload: &str, at: DateTime<Utc>) -> String {
	let seconds = at.timestamp();
	let mut mac = Hmac::<Sha256>::new_from_slice(WEBHOOK_SECRET.as_bytes()).unwrap();
	mac.update(format!("{seconds}.{payload}").as_bytes());
	let digest: String = mac
		.finalize()
		.into_bytes()
		.iter()
		.map(|b| format!("{b:02x}"))
		.collect();
	format!("t={seconds},v1={digest}")
}

const PLUS_PRICE: &str = "price_plus";
const PRIVATE_PRICE: &str = "price_private";

fn event_body(kind: &str, object: Value) -> String {
	event_body_at("evt_1", Utc::now(), kind, object)
}

fn event_body_at(id: &str, created: DateTime<Utc>, kind: &str, object: Value) -> String {
	json!({"id": id, "created": created.timestamp(), "type": kind, "data": {"object": object}}).to_string()
}

fn customer_for(user_id: Id<AuthAccount>) -> String {
	format!("cus_{}", user_id.to_string().replace('-', ""))
}

fn subscription_object(user_id: Id<AuthAccount>, status: &str, id: &str) -> Value {
	let now = Utc::now();
	json!({
		"id": id,
		"status": status,
		"customer": customer_for(user_id),
		"metadata": {"user_id": user_id.to_string()},
		"items": {"data": [{"price": {"id": PLUS_PRICE}}]},
		"current_period_start": (now - Duration::days(1)).timestamp(),
		"current_period_end": (now + Duration::days(29)).timestamp(),
	})
}

/// Binds the account's Stripe customer, as checkout does before payment.
async fn bind_customer(state: &BackendState, user_id: Id<AuthAccount>) {
	NewStripeCustomer {
		user_id,
		customer_id: customer_for(user_id),
	}
	.insert(&state.db)
	.await
	.unwrap();
}

/// The binding checkout stores when it creates a session.
async fn checkout_binding(state: &BackendState, session: &str, user_id: Id<AuthAccount>, customer: &str) {
	NewStripeCheckout {
		session_id: session.into(),
		user_id,
		customer_id: customer.into(),
		plan_id: PLUS_PLAN_ID.into(),
	}
	.insert(&state.db)
	.await
	.unwrap();
}

async fn stripe_state() -> BackendState {
	state_with(&[
		(settings::STRIPE_WEBHOOK_SECRET, WEBHOOK_SECRET),
		(settings::STRIPE_PRICE_ID, PLUS_PRICE),
		(settings::STRIPE_PRIVATE_PRICE_ID, PRIVATE_PRICE),
	])
	.await
}

async fn deliver_stripe(state: &BackendState, body: &str, signature: &str) -> (StatusCode, Bytes) {
	send(
		state,
		STRIPE_WEBHOOK_PATH,
		None,
		&[("stripe-signature", signature)],
		body.to_owned(),
	)
	.await
}

#[tokio::test]
async fn a_valid_subscription_event_records_an_entitlement() {
	let state = stripe_state().await;
	let user_id = user(&state, "stripe-valid").await;
	bind_customer(&state, user_id).await;
	let body = event_body(
		"customer.subscription.created",
		subscription_object(user_id, "active", "sub_integration"),
	);
	let (status, _) = deliver_stripe(&state, &body, &stripe_header(&body, Utc::now())).await;
	assert_eq!(status, StatusCode::OK);
	let rows = rows_for(&state, user_id).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].source, "stripe");
	assert_eq!(rows[0].external_id, "sub_integration");
	assert_eq!(rows[0].status, "active");
	assert_eq!(rows[0].plan_id.as_deref(), Some(PLUS_PLAN_ID));
}

#[tokio::test]
async fn an_invalid_signature_is_rejected() {
	let state = stripe_state().await;
	let user_id = user(&state, "stripe-invalid").await;
	let body = event_body(
		"customer.subscription.created",
		subscription_object(user_id, "active", "sub_integration"),
	);
	let (status, text) = deliver_stripe(&state, &body, "t=1,v1=deadbeef").await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(&text[..], b"invalid signature");
	assert!(rows_for(&state, user_id).await.is_empty());
}

#[tokio::test]
async fn a_checkout_session_links_the_stripe_customer() {
	let state = stripe_state().await;
	let user_id = user(&state, "stripe-checkout").await;
	checkout_binding(&state, "cs_integration", user_id, "cus_integration").await;
	let body = event_body(
		"checkout.session.completed",
		json!({"id": "cs_integration", "client_reference_id": user_id.to_string(), "customer": "cus_integration"}),
	);
	for _ in 0..2 {
		let (status, _) = deliver_stripe(&state, &body, &stripe_header(&body, Utc::now())).await;
		assert_eq!(status, StatusCode::OK);
	}
	let rows = StripeCustomer::query()
		.filter(|t| t.user_id.eq(user_id))
		.all(&state.db)
		.await
		.unwrap();
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].customer_id, "cus_integration");
}

#[tokio::test]
async fn a_stripe_customer_linked_to_someone_else_is_never_moved() {
	let state = stripe_state().await;
	let owner = user(&state, "stripe-owner").await;
	let other = user(&state, "stripe-other").await;
	NewStripeCustomer {
		user_id: owner,
		customer_id: "cus_shared".into(),
	}
	.insert(&state.db)
	.await
	.unwrap();
	checkout_binding(&state, "cs_shared", other, "cus_shared").await;
	let body = event_body(
		"checkout.session.completed",
		json!({"id": "cs_shared", "client_reference_id": other.to_string(), "customer": "cus_shared"}),
	);
	let (status, _) = deliver_stripe(&state, &body, &stripe_header(&body, Utc::now())).await;
	assert_eq!(status, StatusCode::OK);
	let rows = StripeCustomer::query().all(&state.db).await.unwrap();
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].user_id, owner);
}

#[tokio::test]
async fn a_missing_webhook_secret_returns_503() {
	let state = state().await;
	let user_id = user(&state, "stripe-unconfigured").await;
	let body = event_body(
		"customer.subscription.created",
		subscription_object(user_id, "active", "sub_integration"),
	);
	let (status, _) = deliver_stripe(&state, &body, &stripe_header(&body, Utc::now())).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(rows_for(&state, user_id).await.is_empty());
}

#[tokio::test]
async fn a_cancelled_subscription_keeps_access_until_its_end() {
	let state = stripe_state().await;
	let user_id = user(&state, "stripe-cancelled").await;
	bind_customer(&state, user_id).await;
	let body = event_body(
		"customer.subscription.deleted",
		subscription_object(user_id, "canceled", "sub_canceled"),
	);
	let (status, _) = deliver_stripe(&state, &body, &stripe_header(&body, Utc::now())).await;
	assert_eq!(status, StatusCode::OK);
	let row = rows_for(&state, user_id).await;
	assert_eq!(row[0].external_id, "sub_canceled");
	assert_eq!(row[0].status, "canceled");
	assert!(active_for(&state.db, user_id, Utc::now()).await.unwrap().is_some());
}

#[tokio::test]
async fn a_malformed_or_unrecorded_stripe_event_is_handled_safely() {
	let state = stripe_state().await;
	let body = "not json";
	let (status, _) = deliver_stripe(&state, body, &stripe_header(body, Utc::now())).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	let body = event_body("invoice.paid", json!({"id": "in_1"}));
	let (status, _) = deliver_stripe(&state, &body, &stripe_header(&body, Utc::now())).await;
	assert_eq!(status, StatusCode::OK);
	assert!(rows(&state).await.is_empty());
}

// ── webhook_handlers_test.dart: RevenueCat ──────────────────────────────────

const STORE_PLUS: &str = "openbudget_plus_monthly_ios";

fn revenuecat_event(user_id: &str, kind: &str, store: &str) -> String {
	revenuecat_event_with(user_id, kind, store, "evt_rc_1", Utc::now(), |_| {})
}

fn revenuecat_event_with(
	user_id: &str,
	kind: &str,
	store: &str,
	id: &str,
	at: DateTime<Utc>,
	adjust: impl FnOnce(&mut Value),
) -> String {
	let now = Utc::now();
	let mut event = json!({
		"id": id,
		"type": kind,
		"app_user_id": user_id,
		"original_transaction_id": "txn_integration",
		"store": store,
		"environment": "PRODUCTION",
		"product_id": STORE_PLUS,
		"event_timestamp_ms": at.timestamp_millis(),
		"purchased_at_ms": (now - Duration::days(1)).timestamp_millis(),
		"expiration_at_ms": (now + Duration::days(29)).timestamp_millis(),
	});
	adjust(&mut event);
	json!({"event": event}).to_string()
}

fn product_plans() -> String {
	format!("{STORE_PLUS}={PLUS_PLAN_ID},{PRIVATE_PLAN_ID}={PRIVATE_PLAN_ID}")
}

async fn revenuecat_state() -> BackendState {
	let plans = product_plans();
	state_with(&[
		(settings::REVENUECAT_WEBHOOK_AUTHORIZATION, REVENUECAT_SECRET),
		(settings::REVENUECAT_PRODUCT_PLANS, &plans),
	])
	.await
}

async fn deliver_revenuecat(state: &BackendState, body: String, authorization: &str) -> StatusCode {
	send(
		state,
		REVENUECAT_WEBHOOK_PATH,
		None,
		&[("authorization", authorization)],
		body,
	)
	.await
	.0
}

#[tokio::test]
async fn a_valid_app_store_event_records_an_entitlement() {
	let state = revenuecat_state().await;
	let user_id = user(&state, "rc-valid").await;
	let body = revenuecat_event(&user_id.to_string(), "INITIAL_PURCHASE", "APP_STORE");
	assert_eq!(deliver_revenuecat(&state, body, REVENUECAT_SECRET).await, StatusCode::OK);
	let rows = rows_for(&state, user_id).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].source, "appStore");
	assert_eq!(rows[0].external_id, "txn_integration");
}

#[tokio::test]
async fn a_wrong_authorization_is_rejected() {
	let state = revenuecat_state().await;
	let user_id = user(&state, "rc-wrong").await;
	let body = revenuecat_event(&user_id.to_string(), "INITIAL_PURCHASE", "APP_STORE");
	assert_eq!(deliver_revenuecat(&state, body, "wrong").await, StatusCode::UNAUTHORIZED);
	assert!(rows_for(&state, user_id).await.is_empty());
}

#[tokio::test]
async fn another_store_is_a_no_op() {
	let state = revenuecat_state().await;
	let user_id = user(&state, "rc-stripe").await;
	let body = revenuecat_event(&user_id.to_string(), "INITIAL_PURCHASE", "STRIPE");
	assert_eq!(deliver_revenuecat(&state, body, REVENUECAT_SECRET).await, StatusCode::OK);
	assert!(rows_for(&state, user_id).await.is_empty());
}

#[tokio::test]
async fn a_missing_authorization_configuration_returns_503() {
	let state = state().await;
	let user_id = user(&state, "rc-unconfigured").await;
	let body = revenuecat_event(&user_id.to_string(), "INITIAL_PURCHASE", "APP_STORE");
	assert_eq!(
		deliver_revenuecat(&state, body, REVENUECAT_SECRET).await,
		StatusCode::SERVICE_UNAVAILABLE
	);
	assert!(rows_for(&state, user_id).await.is_empty());
}

#[tokio::test]
async fn an_anonymous_app_user_is_a_no_op() {
	// The old test sent a TEST event for a real user; both are ignored.
	let state = revenuecat_state().await;
	let user_id = user(&state, "rc-test").await;
	let body = revenuecat_event(&user_id.to_string(), "TEST", "APP_STORE");
	assert_eq!(deliver_revenuecat(&state, body, REVENUECAT_SECRET).await, StatusCode::OK);
	let anonymous = revenuecat_event("$RCAnonymousID:abc", "INITIAL_PURCHASE", "APP_STORE");
	assert_eq!(deliver_revenuecat(&state, anonymous, REVENUECAT_SECRET).await, StatusCode::OK);
	assert!(rows(&state).await.is_empty());
}

#[tokio::test]
async fn a_revenuecat_body_without_an_event_is_invalid() {
	let state = revenuecat_state().await;
	for body in ["not json", "{}", r#"{"event":{}}"#] {
		assert_eq!(
			deliver_revenuecat(&state, body.to_owned(), REVENUECAT_SECRET).await,
			StatusCode::BAD_REQUEST,
			"{body}"
		);
	}
}

// ── solana_billing_test.dart: SolanaBillingService ──────────────────────────

const PLAN_ADDRESS: &str = "11111111111111111111111111111111";
const USDC_MINT: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";

fn base_now() -> DateTime<Utc> {
	Utc.with_ymd_and_hms(2026, 11, 4, 12, 0, 0).unwrap()
}

struct Wallet {
	key: Keypair,
	address: String,
}

fn wallet(seed: u8) -> Wallet {
	let key = Keypair::from_seed(&[seed; 32]);
	let address = key.address().to_string();
	Wallet { key, address }
}

impl Wallet {
	fn sign(&self, message: &str) -> String {
		self.key.sign(message.as_bytes()).to_string()
	}

	fn subscription(&self) -> String {
		let plan = address::parse(PLAN_ADDRESS).unwrap();
		address::subscription(&plan, &self.key.address()).unwrap().to_string()
	}

	fn snapshot(&self) -> SubscriptionSnapshot {
		snapshot_for(&self.subscription(), &self.address)
	}
}

fn snapshot_for(subscription: &str, subscriber: &str) -> SubscriptionSnapshot {
	SubscriptionSnapshot {
		subscription_address: subscription.to_owned(),
		plan_address: PLAN_ADDRESS.to_owned(),
		subscriber_address: subscriber.to_owned(),
		plan_active: true,
		subscription_active: true,
		period_open: true,
		amount_base_units: plan::solana::AMOUNT_BASE_UNITS,
		period_seconds: plan::solana::PERIOD_SECONDS,
	}
}

const ORIGIN: &str = "https://app.openbudget.test";

fn service(chain: &Arc<FakeChain>) -> SolanaBillingService {
	SolanaBillingService::new(chain.clone(), PLAN_ADDRESS, USDC_MINT, ORIGIN).unwrap()
}

async fn challenge_row(state: &BackendState, message: &str) -> SolanaBillingChallenge {
	let message = message.to_owned();
	SolanaBillingChallenge::query()
		.filter(|t| t.message.eq(message))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap()
}

#[tokio::test]
async fn a_challenge_is_stored_with_a_ten_minute_lifetime() {
	let state = state().await;
	let user_id = user(&state, "sol-challenge").await;
	let wallet = wallet(20);
	let chain = Arc::new(FakeChain::default());
	let message = service(&chain)
		.create_challenge(&state.db, user_id, &wallet.address, base_now())
		.await
		.unwrap();
	assert!(message.starts_with("OpenBudget Plus subscription\n"));
	assert!(message.ends_with("\nExpires: 2026-11-04T12:10:00.000Z"));
	let challenge = challenge_row(&state, &message).await;
	assert_eq!(challenge.user_id, user_id);
	assert_eq!(challenge.expires_at, base_now() + Duration::minutes(10));
	assert!(challenge.used_at.is_none());
	let second = service(&chain)
		.create_challenge(&state.db, user_id, &wallet.address, base_now())
		.await
		.unwrap();
	assert_ne!(second, message);
}

#[tokio::test]
async fn the_challenge_names_the_account_wallet_origin_and_every_term() {
	let state = state().await;
	let user_id = user(&state, "sol-terms").await;
	let wallet = wallet(19);
	let chain = Arc::new(FakeChain::default());
	let message = service(&chain)
		.create_challenge(&state.db, user_id, &wallet.address, base_now())
		.await
		.unwrap();
	let lines: Vec<&str> = message.lines().collect();
	assert_eq!(lines[0], "OpenBudget Plus subscription");
	assert_eq!(lines[1], format!("Account: {user_id}"));
	assert_eq!(lines[2], format!("Wallet: {}", wallet.address));
	assert_eq!(lines[3], format!("Origin: {ORIGIN}"));
	assert_eq!(lines[4], format!("Plan: {PLAN_ADDRESS}"));
	assert_eq!(lines[5], format!("Mint: {USDC_MINT}"));
	assert_eq!(lines[6], "Amount: 20000000 base units (20 USDC) every 30 days");
	assert_eq!(lines[7], format!("Recipient: {}", super::solana::chain::fake::COLLECTOR));
	assert!(lines[8].starts_with("Nonce: "));
	assert_eq!(lines[9], "Issued: 2026-11-04T12:00:00.000Z");
	assert_eq!(lines[10], "Expires: 2026-11-04T12:10:00.000Z");
	assert_eq!(lines.len(), 11);
	// A wallet address that is not one is refused before anything is stored.
	let error = service(&chain)
		.create_challenge(&state.db, user_id, "not-an-address-0OIl", base_now())
		.await
		.unwrap_err();
	assert_eq!(error.code, "ValidationException");
}

#[tokio::test]
async fn a_challenge_issued_for_another_wallet_is_refused() {
	let state = state().await;
	let user_id = user(&state, "sol-other-wallet").await;
	let issued_for = wallet(18);
	let presenting = wallet(17);
	let chain = Arc::new(FakeChain::with(presenting.snapshot()));
	let service = service(&chain);
	let message = service
		.create_challenge(&state.db, user_id, &issued_for.address, base_now())
		.await
		.unwrap();
	let error = service
		.confirm_subscription(
			&state.db,
			user_id,
			&presenting.address,
			&message,
			&presenting.sign(&message),
			base_now(),
		)
		.await
		.unwrap_err();
	assert_eq!(error.code, "ValidationException");
	assert!(chain.transfers().is_empty());
}

#[tokio::test]
async fn a_valid_signed_subscription_records_an_entitlement() {
	let state = state().await;
	let user_id = user(&state, "sol-valid").await;
	let wallet = wallet(21);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);
	let message = service.create_challenge(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
	let entitlement = service
		.confirm_subscription(
			&state.db,
			user_id,
			&wallet.address,
			&message,
			&wallet.sign(&message),
			base_now(),
		)
		.await
		.unwrap();
	let transfers = chain.transfers();
	assert_eq!(transfers.len(), 1);
	assert_eq!(transfers[0].subscription_address, wallet.subscription());
	assert_eq!(transfers[0].amount_base_units, 20_000_000);
	assert_eq!(transfers[0].mint_address, USDC_MINT);
	assert_eq!(entitlement.source, "solana");
	assert_eq!(entitlement.external_id, wallet.subscription());
	assert_eq!(entitlement.status, "active");
	assert_eq!(entitlement.current_period_start, base_now());
	assert_eq!(
		entitlement.current_period_end,
		base_now() + Duration::days(31),
		"the paid month, and a day to collect the next one"
	);
	assert!(challenge_row(&state, &message).await.used_at.is_some());
}

#[tokio::test]
async fn a_failed_first_payment_grants_nothing() {
	let state = state().await;
	let user_id = user(&state, "sol-failed").await;
	let wallet = wallet(22);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()).failing("insufficient funds"));
	let service = service(&chain);
	let message = service.create_challenge(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
	let error = service
		.confirm_subscription(
			&state.db,
			user_id,
			&wallet.address,
			&message,
			&wallet.sign(&message),
			base_now(),
		)
		.await
		.unwrap_err();
	assert_eq!(error.code, "BillingProviderException");
	assert!(!error.message.contains("insufficient funds"));
	assert!(active_for(&state.db, user_id, base_now()).await.unwrap().is_none());
	assert!(challenge_row(&state, &message).await.used_at.is_none());
}

#[tokio::test]
async fn confirming_again_does_not_charge_twice() {
	let state = state().await;
	let user_id = user(&state, "sol-twice").await;
	let wallet = wallet(23);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);
	let mut confirmed = Vec::new();
	for _ in 0..2 {
		let message = service.create_challenge(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
		confirmed.push(
			service
				.confirm_subscription(
					&state.db,
					user_id,
					&wallet.address,
					&message,
					&wallet.sign(&message),
					base_now(),
				)
				.await
				.unwrap(),
		);
	}
	assert_eq!(confirmed[1].id, confirmed[0].id);
	assert_eq!(confirmed[1].current_period_end, confirmed[0].current_period_end);
	assert_eq!(chain.transfers().len(), 1);
}

async fn confirm_error(
	state: &BackendState,
	service: &SolanaBillingService,
	user_id: Id<AuthAccount>,
	wallet: &Wallet,
	message: &str,
	signature: &str,
	now: DateTime<Utc>,
) -> &'static str {
	service
		.confirm_subscription(&state.db, user_id, &wallet.address, message, signature, now)
		.await
		.unwrap_err()
		.code
}

#[tokio::test]
async fn an_expired_challenge_is_rejected() {
	let state = state().await;
	let user_id = user(&state, "sol-expired").await;
	let wallet = wallet(24);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);
	let message = service.create_challenge(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
	let later = base_now() + Duration::minutes(11);
	let code = confirm_error(&state, &service, user_id, &wallet, &message, &wallet.sign(&message), later).await;
	assert_eq!(code, "ValidationException");
	assert!(chain.transfers().is_empty());
}

#[tokio::test]
async fn a_challenge_cannot_be_reused() {
	let state = state().await;
	let user_id = user(&state, "sol-reuse").await;
	let wallet = wallet(25);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);
	let message = service.create_challenge(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
	let signature = wallet.sign(&message);
	service
		.confirm_subscription(&state.db, user_id, &wallet.address, &message, &signature, base_now())
		.await
		.unwrap();
	let code = confirm_error(&state, &service, user_id, &wallet, &message, &signature, base_now()).await;
	assert_eq!(code, "ValidationException");
	assert_eq!(chain.transfers().len(), 1);
}

#[tokio::test]
async fn another_user_cannot_use_the_challenge() {
	let state = state().await;
	let owner = user(&state, "sol-owner").await;
	let other = user(&state, "sol-other").await;
	let wallet = wallet(26);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);
	let message = service.create_challenge(&state.db, owner, &wallet.address, base_now()).await.unwrap();
	let code = confirm_error(&state, &service, other, &wallet, &message, &wallet.sign(&message), base_now()).await;
	assert_eq!(code, "NotFoundException");
	assert!(chain.transfers().is_empty());
}

#[tokio::test]
async fn a_signature_over_another_message_is_rejected() {
	let state = state().await;
	let user_id = user(&state, "sol-other-message").await;
	let wallet = wallet(27);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);
	let message = service.create_challenge(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
	let code = confirm_error(
		&state,
		&service,
		user_id,
		&wallet,
		&message,
		&wallet.sign("another message"),
		base_now(),
	)
	.await;
	assert_eq!(code, "ValidationException");
	// Another wallet's signature and garbage are refused the same way.
	let code = confirm_error(&state, &service, user_id, &wallet, &message, &self::wallet(99).sign(&message), base_now()).await;
	assert_eq!(code, "ValidationException");
	let code = confirm_error(&state, &service, user_id, &wallet, &message, "not-base58-0OIl", base_now()).await;
	assert_eq!(code, "ValidationException");
	assert!(chain.transfers().is_empty());
}

#[tokio::test]
async fn a_subscription_for_another_plan_is_rejected() {
	let state = state().await;
	let user_id = user(&state, "sol-other-plan").await;
	let wallet = wallet(28);
	let mut snapshot = wallet.snapshot();
	snapshot.plan_address = USDC_MINT.to_owned();
	let chain = Arc::new(FakeChain::with(snapshot));
	let service = service(&chain);
	let message = service.create_challenge(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
	let code = confirm_error(&state, &service, user_id, &wallet, &message, &wallet.sign(&message), base_now()).await;
	assert_eq!(code, "ValidationException");
	assert!(rows_for(&state, user_id).await.is_empty());
	assert!(challenge_row(&state, &message).await.used_at.is_none());
}

#[tokio::test]
async fn an_inactive_subscription_is_rejected() {
	let state = state().await;
	let user_id = user(&state, "sol-inactive").await;
	let wallet = wallet(29);
	let mut snapshot = wallet.snapshot();
	snapshot.subscription_active = false;
	let chain = Arc::new(FakeChain::with(snapshot));
	let service = service(&chain);
	let message = service.create_challenge(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
	let code = confirm_error(&state, &service, user_id, &wallet, &message, &wallet.sign(&message), base_now()).await;
	assert_eq!(code, "ValidationException");
}

#[tokio::test]
async fn a_missing_delegation_is_rejected() {
	let state = state().await;
	let user_id = user(&state, "sol-missing").await;
	let wallet = wallet(30);
	let chain = Arc::new(FakeChain::default());
	let service = service(&chain);
	let message = service.create_challenge(&state.db, user_id, &wallet.address, base_now()).await.unwrap();
	let code = confirm_error(&state, &service, user_id, &wallet, &message, &wallet.sign(&message), base_now()).await;
	assert_eq!(code, "ValidationException");
	assert_eq!(*chain.fetch_count.lock().unwrap(), 1);
}

// ── solana_billing_test.dart: SolanaBillingCollector ────────────────────────

async fn seed(
	state: &BackendState,
	name: &str,
	external_id: &str,
	start: DateTime<Utc>,
	end: DateTime<Utc>,
) -> Id<AuthAccount> {
	let user_id = user(state, name).await;
	record(
		&state.db,
		&SubscriptionUpdate {
			user_id,
			source: EntitlementSource::Solana,
			external_id: external_id.to_owned(),
			status: EntitlementStatus::Active,
			current_period_start: start,
			current_period_end: end,
			plan_id: None,
		},
	)
	.await
	.unwrap();
	user_id
}

async fn row(state: &BackendState, external_id: &str) -> Entitlement {
	let external_id = external_id.to_owned();
	Entitlement::query()
		.filter(|t| t.external_id.eq(external_id))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap()
}

async fn collect(state: &BackendState, chain: &FakeChain) -> collector::CollectionReport {
	collect_at(&state.db, chain, "instance-a", base_now()).await
}

async fn collect_at(
	db: &openbudget_db::Db,
	chain: &FakeChain,
	holder: &str,
	now: DateTime<Utc>,
) -> collector::CollectionReport {
	collector::run(db, chain, PLAN_ADDRESS, USDC_MINT, holder, now)
		.await
		.unwrap()
}

#[tokio::test]
async fn a_due_subscription_is_collected_and_extended() {
	let state = state().await;
	let id = "solana_collect_success";
	let end = base_now() + Duration::hours(12);
	seed(&state, "collect-success", id, end - Duration::days(30), end).await;
	let chain = FakeChain::with(snapshot_for(id, "subscriber_success"));
	let report = collect(&state, &chain).await;
	assert_eq!(report.processed, 1);
	assert_eq!(report.collected, 1);
	let transfers = chain.transfers();
	assert_eq!(transfers.len(), 1);
	assert_eq!(transfers[0].amount_base_units, 20_000_000);
	assert_eq!(transfers[0].subscriber_address, "subscriber_success");
	let row = row(&state, id).await;
	assert_eq!(row.status, "active");
	assert_eq!(row.current_period_end, end + Duration::days(30));
}

#[tokio::test]
async fn a_failed_transfer_marks_the_subscription_past_due() {
	let state = state().await;
	let id = "solana_collect_failure";
	let end = base_now() + Duration::hours(12);
	seed(&state, "collect-failure", id, end - Duration::days(30), end).await;
	let chain = FakeChain::with(snapshot_for(id, "subscriber_failure")).failing("rpc failed");
	let report = collect(&state, &chain).await;
	assert_eq!(report.failed, 1);
	let row = row(&state, id).await;
	assert_eq!(row.status, "pastDue");
	assert_eq!(row.current_period_end, end);
}

#[tokio::test]
async fn a_failure_past_the_grace_period_expires_it() {
	let state = state().await;
	let id = "solana_collect_expired";
	let end = base_now() - Duration::days(4);
	seed(&state, "collect-expired", id, end - Duration::days(30), end).await;
	let chain = FakeChain::with(snapshot_for(id, "subscriber_expired")).failing("rpc failed");
	collect(&state, &chain).await;
	assert_eq!(row(&state, id).await.status, "expired");
}

#[tokio::test]
async fn a_subscription_outside_the_window_is_untouched() {
	let state = state().await;
	let id = "solana_collect_later";
	seed(&state, "collect-later", id, base_now(), base_now() + Duration::days(10)).await;
	let chain = FakeChain::with(snapshot_for(id, "subscriber_later"));
	let report = collect(&state, &chain).await;
	assert_eq!(report.processed, 0);
	assert!(chain.transfers().is_empty());
}

#[tokio::test]
async fn a_missing_on_chain_subscription_fails_safely() {
	let state = state().await;
	let id = "solana_collect_missing";
	let end = base_now() + Duration::hours(2);
	seed(&state, "collect-missing", id, end - Duration::days(30), end).await;
	let chain = FakeChain::default();
	let report = collect(&state, &chain).await;
	assert_eq!(report.failed, 1);
	assert_eq!(row(&state, id).await.status, "pastDue");
	assert!(chain.transfers().is_empty());
}

#[tokio::test]
async fn the_collector_ignores_other_rails() {
	let state = state().await;
	let user_id = user(&state, "collect-stripe").await;
	record(
		&state.db,
		&SubscriptionUpdate {
			current_period_start: base_now() - Duration::days(29),
			current_period_end: base_now() + Duration::hours(1),
			..update(user_id)
		},
	)
	.await
	.unwrap();
	let report = collect(&state, &FakeChain::default()).await;
	assert_eq!(report.processed, 0);
}

// ── stripe_client_test.dart, and the RPCs that call Stripe ──────────────────

#[derive(Clone, Default)]
struct Captured {
	requests: Arc<Mutex<Vec<(String, HeaderMap, String)>>>,
}

impl Captured {
	fn to(&self, path: &str) -> Vec<(String, HeaderMap, String)> {
		self.requests
			.lock()
			.unwrap()
			.iter()
			.filter(|(p, _, _)| p == path)
			.cloned()
			.collect()
	}
}

/// A local stand-in for Stripe's API. Customer creation answers a customer;
/// every other POST answers `reply` with `status`, with `{n}` replaced by
/// the request's number so session ids differ.
async fn mock_stripe(status: StatusCode, reply: &'static str) -> (String, Captured) {
	let captured = Captured::default();
	let sink = captured.clone();
	let app = Router::new().route(
		"/{*path}",
		post(move |uri: axum::http::Uri, headers: HeaderMap, body: String| {
			let sink = sink.clone();
			async move {
				let path = uri.path().to_owned();
				let count = {
					let mut requests = sink.requests.lock().unwrap();
					requests.push((path.clone(), headers, body));
					requests.len()
				};
				if path == "/v1/customers" {
					return (StatusCode::OK, r#"{"id":"cus_created"}"#.to_owned());
				}
				(status, reply.replace("{n}", &count.to_string()))
			}
		}),
	);
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let url = format!("http://{}", listener.local_addr().unwrap());
	tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
	(url, captured)
}

fn form(body: &str) -> HashMap<String, String> {
	serde_urlencoded::from_str(body).unwrap()
}

const CLIENT_USER: &str = "20000000-0000-4000-a000-000000000001";
const APP: &str = "https://app.openbudget.test";

fn checkout_request<'a>(customer: Option<&'a str>) -> stripe::CheckoutRequest<'a> {
	stripe::CheckoutRequest {
		price_id: "price_123",
		user_id: CLIENT_USER,
		success_url: "https://openbudget.test/plus/success",
		cancel_url: "https://openbudget.test/plus/cancel",
		customer_id: customer,
		plan_id: None,
	}
}

#[tokio::test]
async fn checkout_sends_only_the_required_fields() {
	let (url, captured) =
		mock_stripe(StatusCode::OK, r#"{"id":"cs_1","url":"https://checkout.stripe.test/1"}"#).await;
	let session = stripe::StripeClient::new(&url)
		.create_checkout_session("sk_test", &checkout_request(None))
		.await
		.unwrap();
	assert_eq!(session.url, "https://checkout.stripe.test/1");
	assert_eq!(session.id, "cs_1");
	let requests = captured.requests.lock().unwrap();
	let (path, headers, body) = &requests[0];
	assert_eq!(path, "/v1/checkout/sessions");
	assert_eq!(headers["authorization"], "Bearer sk_test");
	assert_eq!(headers["content-type"], "application/x-www-form-urlencoded");
	let mut sent = form(body);
	let expires_at: i64 = sent
		.remove("expires_at")
		.expect("a checkout closes on its own")
		.parse()
		.unwrap();
	let open_for = expires_at - chrono::Utc::now().timestamp();
	assert!(
		(55 * 60..=60 * 60).contains(&open_for),
		"open for {open_for} seconds"
	);
	let expected: HashMap<String, String> = [
		("mode", "subscription"),
		("line_items[0][price]", "price_123"),
		("line_items[0][quantity]", "1"),
		("client_reference_id", CLIENT_USER),
		("subscription_data[metadata][user_id]", CLIENT_USER),
		("success_url", "https://openbudget.test/plus/success"),
		("cancel_url", "https://openbudget.test/plus/cancel"),
	]
	.into_iter()
	.map(|(k, v)| (k.to_owned(), v.to_owned()))
	.collect();
	assert_eq!(sent, expected);
}

#[tokio::test]
async fn checkout_reuses_a_stored_customer() {
	let (url, captured) =
		mock_stripe(StatusCode::OK, r#"{"id":"cs_2","url":"https://checkout.stripe.test/2"}"#).await;
	stripe::StripeClient::new(&url)
		.create_checkout_session("sk_test", &checkout_request(Some("cus_123")))
		.await
		.unwrap();
	let requests = captured.requests.lock().unwrap();
	assert_eq!(form(&requests[0].2)["customer"], "cus_123");
}

#[tokio::test]
async fn a_provider_error_does_not_leak_the_response_body() {
	let (url, _) = mock_stripe(StatusCode::INTERNAL_SERVER_ERROR, "secret detail").await;
	let error = stripe::StripeClient::new(&url)
		.create_checkout_session("sk_test", &checkout_request(None))
		.await
		.unwrap_err();
	assert_eq!(error.code, "BillingProviderException");
	assert!(error.message.contains("status 500"));
	assert!(!error.message.contains("secret detail"));
}

#[tokio::test]
async fn a_reply_without_a_url_is_a_provider_error() {
	let (url, _) = mock_stripe(StatusCode::OK, r#"{"id":"cs_1"}"#).await;
	let error = stripe::StripeClient::new(&url)
		.create_portal_session("sk_test", "cus_1", "https://openbudget.test")
		.await
		.unwrap_err();
	assert_eq!(error.code, "BillingProviderException");
	assert!(error.message.contains("missing portal url"));
}

#[tokio::test]
async fn a_stripe_reply_larger_than_the_provider_cap_is_refused() {
	// The same valid portal reply, padded to just under and just over 8 MiB.
	for (padding, accepted) in [(8 * 1024 * 1024 - 100, true), (8 * 1024 * 1024, false)] {
		let reply = format!(r#"{{"url":"https://portal.stripe.test","pad":"{}"}}"#, "x".repeat(padding));
		let (url, _) = mock_stripe(StatusCode::OK, Box::leak(reply.into_boxed_str())).await;
		let result = stripe::StripeClient::new(&url)
			.create_portal_session("sk_test", "cus_1", "https://openbudget.test")
			.await;
		assert_eq!(result.is_ok(), accepted, "padding {padding}");
	}
}

#[tokio::test]
async fn customers_are_created_idempotently_per_account() {
	let (url, captured) = mock_stripe(StatusCode::OK, "{}").await;
	let customer = stripe::StripeClient::new(&url)
		.create_customer("sk_test", CLIENT_USER)
		.await
		.unwrap();
	assert_eq!(customer, "cus_created");
	let requests = captured.to("/v1/customers");
	assert_eq!(
		requests[0].1["idempotency-key"],
		format!("openbudget-customer-{CLIENT_USER}")
	);
	assert_eq!(form(&requests[0].2)["metadata[user_id]"], CLIENT_USER);
}

#[tokio::test]
async fn checkout_fails_closed_without_stripe_settings() {
	let state = state().await;
	let (_, token) = signed_in(&state, "checkout-unconfigured").await;
	let args = json!({"successUrl": format!("{APP}/s"), "cancelUrl": format!("{APP}/c")});
	let (status, body) = rpc(&state, "createStripeCheckout", Some(&token), args.clone()).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(body["code"], "BillingRailUnavailableException");
	let (status, body) = rpc(&state, "createStripePortal", Some(&token), json!({"returnUrl": APP})).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(body["code"], "BillingRailUnavailableException");
}

#[tokio::test]
async fn checkout_refuses_without_the_webhook_secret_before_contacting_stripe() {
	let (url, captured) = mock_stripe(StatusCode::OK, r#"{"id":"cs_x","url":"https://x.test"}"#).await;
	let state = state_with(&[
		(settings::STRIPE_SECRET_KEY, "sk_test"),
		(settings::STRIPE_PRICE_ID, PLUS_PRICE),
		(settings::STRIPE_API_URL, &url),
	])
	.await;
	let (_, token) = signed_in(&state, "checkout-no-webhook").await;
	let args = json!({"successUrl": format!("{APP}/s"), "cancelUrl": format!("{APP}/c")});
	let (status, body) = rpc(&state, "createStripeCheckout", Some(&token), args).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(body["code"], "BillingRailUnavailableException");
	assert!(body["message"].as_str().unwrap().contains("STRIPE_WEBHOOK_SECRET"));
	assert!(captured.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_plain_http_stripe_api_url_is_refused_unless_loopback() {
	let state = state_with(&[
		(settings::STRIPE_SECRET_KEY, "sk_test"),
		(settings::STRIPE_WEBHOOK_SECRET, WEBHOOK_SECRET),
		(settings::STRIPE_PRICE_ID, PLUS_PRICE),
		(settings::STRIPE_API_URL, "http://stripe-mock.internal.test"),
	])
	.await;
	let (_, token) = signed_in(&state, "checkout-plain-http").await;
	let args = json!({"successUrl": format!("{APP}/s"), "cancelUrl": format!("{APP}/c")});
	let (status, body) = rpc(&state, "createStripeCheckout", Some(&token), args).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(body["message"].as_str().unwrap().contains("STRIPE_API_URL"));
}

async fn configured_stripe(url: &str) -> BackendState {
	state_with(&[
		(settings::STRIPE_SECRET_KEY, "sk_test"),
		(settings::STRIPE_WEBHOOK_SECRET, WEBHOOK_SECRET),
		(settings::STRIPE_PRICE_ID, PLUS_PRICE),
		(settings::STRIPE_PRIVATE_PRICE_ID, PRIVATE_PRICE),
		(settings::STRIPE_API_URL, url),
	])
	.await
}

#[tokio::test]
async fn checkout_for_a_plan_sends_its_price_and_metadata_and_reuses_the_customer() {
	let (url, captured) =
		mock_stripe(StatusCode::OK, r#"{"id":"cs_plan_{n}","url":"https://checkout.stripe.test/p"}"#).await;
	let state = configured_stripe(&url).await;
	let (user_id, token) = signed_in(&state, "checkout-plan").await;
	NewStripeCustomer {
		user_id,
		customer_id: "cus_mine".into(),
	}
	.insert(&state.db)
	.await
	.unwrap();

	let args = json!({
		"planId": PRIVATE_PLAN_ID,
		"successUrl": format!("{APP}/s"),
		"cancelUrl": format!("{APP}/c"),
	});
	let (status, body) = rpc(&state, "createStripeCheckoutForPlan", Some(&token), args).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body, json!("https://checkout.stripe.test/p"));
	let plain = json!({"successUrl": format!("{APP}/s"), "cancelUrl": format!("{APP}/c")});
	let (status, _) = rpc(&state, "createStripeCheckout", Some(&token), plain).await;
	assert_eq!(status, StatusCode::OK);

	let requests = captured.to("/v1/checkout/sessions");
	let private = form(&requests[0].2);
	assert_eq!(private["line_items[0][price]"], "price_private");
	assert_eq!(private["subscription_data[metadata][plan]"], PRIVATE_PLAN_ID);
	assert_eq!(private["subscription_data[metadata][user_id]"], user_id.to_string());
	assert_eq!(private["client_reference_id"], user_id.to_string());
	assert_eq!(private["customer"], "cus_mine");
	let plus = form(&requests[1].2);
	assert_eq!(plus["line_items[0][price]"], "price_plus");
	assert!(!plus.contains_key("subscription_data[metadata][plan]"));
	assert!(captured.to("/v1/customers").is_empty());
	let binding = StripeCheckout::query()
		.order_by(|t| t.session_id.asc())
		.all(&state.db)
		.await
		.unwrap();
	assert_eq!(binding.len(), 2);
	assert_eq!(binding[0].session_id, "cs_plan_1");
	assert_eq!(binding[0].user_id, user_id);
	assert_eq!(binding[0].customer_id, "cus_mine");
	assert_eq!(binding[0].plan_id, PRIVATE_PLAN_ID);
	assert_eq!(binding[1].plan_id, PLUS_PLAN_ID);
}

#[tokio::test]
async fn a_first_checkout_binds_a_new_customer_to_the_account_before_paying() {
	let (url, captured) =
		mock_stripe(StatusCode::OK, r#"{"id":"cs_new","url":"https://checkout.stripe.test/n"}"#).await;
	let state = configured_stripe(&url).await;
	let (user_id, token) = signed_in(&state, "checkout-new-customer").await;
	let args = json!({"successUrl": format!("{APP}/s"), "cancelUrl": format!("{APP}/c")});
	let (status, _) = rpc(&state, "createStripeCheckout", Some(&token), args).await;
	assert_eq!(status, StatusCode::OK);
	let sent = form(&captured.to("/v1/checkout/sessions")[0].2);
	assert_eq!(sent["customer"], "cus_created");
	let customer = StripeCustomer::query()
		.filter(|t| t.user_id.eq(user_id))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap();
	assert_eq!(customer.customer_id, "cus_created");
}

#[tokio::test]
async fn checkout_and_the_portal_refuse_a_return_url_on_another_origin() {
	let (url, captured) =
		mock_stripe(StatusCode::OK, r#"{"id":"cs_o","url":"https://checkout.stripe.test/o"}"#).await;
	let state = configured_stripe(&url).await;
	let (user_id, token) = signed_in(&state, "checkout-origin").await;
	bind_customer(&state, user_id).await;
	for (success, cancel) in [
		("https://evil.test/s", format!("{APP}/c")),
		(&format!("{APP}/s")[..], "https://evil.test/c".to_owned()),
		("http://app.openbudget.test/s", format!("{APP}/c")),
		("https://app.openbudget.test.evil.test/s", format!("{APP}/c")),
	] {
		let args = json!({"successUrl": success, "cancelUrl": cancel});
		let (status, body) = rpc(&state, "createStripeCheckout", Some(&token), args).await;
		assert_eq!(status, StatusCode::BAD_REQUEST, "{success} {cancel}");
		assert_eq!(body["code"], "ValidationException");
	}
	let (status, _) = rpc(
		&state,
		"createStripePortal",
		Some(&token),
		json!({"returnUrl": "https://evil.test/plus?status=manage"}),
	)
	.await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert!(captured.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn checkout_for_an_unknown_plan_is_rejected_before_stripe() {
	let (url, captured) = mock_stripe(StatusCode::OK, r#"{"id":"cs","url":"https://x.test"}"#).await;
	let state = configured_stripe(&url).await;
	let (_, token) = signed_in(&state, "checkout-unknown").await;
	let args = json!({"planId": "openbudget_gold", "successUrl": format!("{APP}/s"), "cancelUrl": format!("{APP}/c")});
	let (status, body) = rpc(&state, "createStripeCheckoutForPlan", Some(&token), args).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(body["code"], "ValidationException");
	assert!(captured.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_portal_needs_a_stored_customer_and_uses_only_the_callers() {
	let (url, captured) = mock_stripe(StatusCode::OK, r#"{"url":"https://portal.stripe.test/1"}"#).await;
	let state = configured_stripe(&url).await;
	let (_, stranger) = signed_in(&state, "portal-stranger").await;
	let (owner, token) = signed_in(&state, "portal-owner").await;
	NewStripeCustomer {
		user_id: owner,
		customer_id: "cus_owner".into(),
	}
	.insert(&state.db)
	.await
	.unwrap();
	let args = json!({"returnUrl": format!("{APP}/plus?status=manage")});
	let (status, body) = rpc(&state, "createStripePortal", Some(&stranger), args.clone()).await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	assert_eq!(body["code"], "NotFoundException");
	let (status, body) = rpc(&state, "createStripePortal", Some(&token), args).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body, json!("https://portal.stripe.test/1"));
	let requests = captured.requests.lock().unwrap();
	assert_eq!(requests.len(), 1);
	assert_eq!(requests[0].0, "/v1/billing_portal/sessions");
	let sent = form(&requests[0].2);
	assert_eq!(sent["customer"], "cus_owner");
	assert_eq!(sent["return_url"], format!("{APP}/plus?status=manage"));
}

// ── The Solana RPCs ─────────────────────────────────────────────────────────

fn collector_secret() -> String {
	let seed = [40; 32];
	let mut bytes = [0; 64];
	bytes[..32].copy_from_slice(&seed);
	bytes[32..].copy_from_slice(Keypair::from_seed(&seed).address().as_bytes());
	Signature::from_bytes(bytes).to_string()
}

async fn solana_state(rpc_url: &str) -> BackendState {
	let secret = collector_secret();
	state_with(&[
		(settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS, PLAN_ADDRESS),
		(settings::SOLANA_USDC_MINT, USDC_MINT),
		(settings::SOLANA_BILLING_RPC_URL, rpc_url),
		(settings::SOLANA_COLLECTOR_SECRET_KEY, &secret),
	])
	.await
}

#[tokio::test]
async fn the_solana_plan_fails_closed_until_configured() {
	let state = state().await;
	let (_, token) = signed_in(&state, "solana-unconfigured").await;
	for method in ["getSolanaPlan", "solanaSubscriptionChallenge"] {
		let (status, body) = rpc(&state, method, Some(&token), json!({"subscriberAddress": PLAN_ADDRESS})).await;
		assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method}");
		assert_eq!(body["code"], "BillingRailUnavailableException", "{method}");
	}
	// The plan alone is not offered: nothing could collect or record it.
	let partial = state_with(&[
		(settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS, PLAN_ADDRESS),
		(settings::SOLANA_USDC_MINT, USDC_MINT),
	])
	.await;
	let (_, token) = signed_in(&partial, "solana-partial").await;
	let (status, body) = rpc(&partial, "getSolanaPlan", Some(&token), json!({})).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(body["code"], "BillingRailUnavailableException");
	// A plain-HTTP RPC endpoint off this machine is refused.
	let insecure = solana_state("http://rpc.example.test").await;
	let (_, token) = signed_in(&insecure, "solana-insecure").await;
	let (status, body) = rpc(&insecure, "getSolanaPlan", Some(&token), json!({})).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(body["message"].as_str().unwrap().contains("SOLANA_BILLING_RPC_URL"));
	assert!(SolanaBillingChallenge::query().all(&state.db).await.unwrap().is_empty());
}

#[tokio::test]
async fn the_solana_plan_view_names_the_program_and_terms() {
	let state = solana_state("http://127.0.0.1:9").await;
	let (_, token) = signed_in(&state, "solana-plan").await;
	let (status, body) = rpc(&state, "getSolanaPlan", Some(&token), json!({})).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(
		body,
		json!({
			"chain": "solana:mainnet",
			"planAddress": PLAN_ADDRESS,
			"programAddress": "De1egAFMkMWZSN5rYXRj9CAdheBamobVNubTsi9avR44",
			"usdcMint": USDC_MINT,
			"amountBaseUnits": 20_000_000,
			"periodSeconds": 2_592_000,
		})
	);
	let parsed: openbudget_api::SolanaPlanView = serde_json::from_value(body).unwrap();
	assert_eq!(parsed.amount_base_units, 20_000_000);

	let secret = collector_secret();
	let bad = state_with(&[
		(settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS, "not-an-address"),
		(settings::SOLANA_USDC_MINT, USDC_MINT),
		(settings::SOLANA_BILLING_RPC_URL, "http://127.0.0.1:9"),
		(settings::SOLANA_COLLECTOR_SECRET_KEY, &secret),
	])
	.await;
	let (_, token) = signed_in(&bad, "solana-bad").await;
	let (status, body) = rpc(&bad, "getSolanaPlan", Some(&token), json!({})).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(body["message"], "Invalid Solana plan address");
}

#[tokio::test]
async fn the_solana_challenge_rpc_stores_one_for_the_caller() {
	let state = solana_state("http://127.0.0.1:9").await;
	let (user_id, token) = signed_in(&state, "solana-challenge").await;
	let wallet = wallet(41);
	let (status, body) = rpc(
		&state,
		"solanaSubscriptionChallenge",
		Some(&token),
		json!({"subscriberAddress": wallet.address}),
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	let message = body.as_str().unwrap();
	assert!(message.starts_with("OpenBudget Plus subscription\n"));
	assert!(message.contains(&format!("\nWallet: {}\n", wallet.address)));
	assert!(message.contains(&format!("\nOrigin: {APP}\n")));
	let collector = Keypair::from_seed(&[40; 32]).address();
	assert!(message.contains(&format!("\nRecipient: {collector}\n")));
	assert_eq!(challenge_row(&state, message).await.user_id, user_id);

	// A forged signature is refused before the chain is read.
	let (status, body) = rpc(
		&state,
		"confirmSolanaSubscription",
		Some(&token),
		json!({
			"subscriberAddress": wallet.address,
			"message": message,
			"signatureBase58": wallet.sign("something else"),
		}),
	)
	.await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(body["message"], "Invalid wallet signature");
}

#[tokio::test]
async fn oversized_base58_input_is_refused_without_decoding() {
	let state = solana_state("http://127.0.0.1:9").await;
	let (_, token) = signed_in(&state, "solana-oversized").await;
	let huge = "2".repeat(200_000);
	let (status, body) = rpc(
		&state,
		"solanaSubscriptionChallenge",
		Some(&token),
		json!({"subscriberAddress": huge}),
	)
	.await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(body["code"], "ValidationException");
	let wallet = wallet(42);
	let (_, body) = rpc(
		&state,
		"solanaSubscriptionChallenge",
		Some(&token),
		json!({"subscriberAddress": wallet.address}),
	)
	.await;
	let message = body.as_str().unwrap().to_owned();
	let (status, body) = rpc(
		&state,
		"confirmSolanaSubscription",
		Some(&token),
		json!({"subscriberAddress": wallet.address, "message": message, "signatureBase58": huge}),
	)
	.await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(body["message"], "Invalid wallet signature");
	let (status, _) = rpc(
		&state,
		"confirmSolanaSubscription",
		Some(&token),
		json!({"subscriberAddress": huge, "message": message, "signatureBase58": "1"}),
	)
	.await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_collector_does_not_start_without_complete_secure_settings() {
	// Only a fully configured deployment starts a timer. These must return
	// without spawning anything.
	let partial = state_with(&[(settings::SOLANA_BILLING_RPC_URL, "http://127.0.0.1:9")]).await;
	assert!(!spawn_background(&partial));
	let insecure = solana_state("http://rpc.example.test").await;
	assert!(!spawn_background(&insecure));
	let secret = collector_secret();
	let bad_key = state_with(&[
		(settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS, PLAN_ADDRESS),
		(settings::SOLANA_USDC_MINT, USDC_MINT),
		(settings::SOLANA_BILLING_RPC_URL, "https://rpc.example.test"),
		(settings::SOLANA_COLLECTOR_SECRET_KEY, &secret[..20]),
	])
	.await;
	assert!(!spawn_background(&bad_key));
}

// ── Hardening: one transfer per period, uncertain outcomes, ownership ───────

use super::solana::chain::fake::SendMode;

async fn confirm(
	state: &BackendState,
	service: &SolanaBillingService,
	user_id: Id<AuthAccount>,
	wallet: &Wallet,
	now: DateTime<Utc>,
) -> Result<Entitlement, crate::api::codec::ApiError> {
	confirm_on(&state.db, service, user_id, wallet, now).await
}

async fn confirm_on(
	db: &openbudget_db::Db,
	service: &SolanaBillingService,
	user_id: Id<AuthAccount>,
	wallet: &Wallet,
	now: DateTime<Utc>,
) -> Result<Entitlement, crate::api::codec::ApiError> {
	let message = service
		.create_challenge(db, user_id, &wallet.address, now)
		.await
		.unwrap();
	service
		.confirm_subscription(db, user_id, &wallet.address, &message, &wallet.sign(&message), now)
		.await
}

async fn payments(state: &BackendState) -> Vec<SolanaBillingPayment> {
	SolanaBillingPayment::query().all(&state.db).await.unwrap()
}

#[tokio::test]
async fn an_uncertain_first_payment_is_looked_up_and_never_sent_again() {
	let state = state().await;
	let user_id = user(&state, "sol-uncertain").await;
	let wallet = wallet(50);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	chain.set_mode(SendMode::LandThenTimeout);
	let service = service(&chain);
	let error = confirm(&state, &service, user_id, &wallet, base_now()).await.unwrap_err();
	assert_eq!(error.code, "BillingPaymentPendingException");
	assert!(active_for(&state.db, user_id, base_now()).await.unwrap().is_none());
	let stored = payments(&state).await;
	assert_eq!(stored.len(), 1);
	assert_eq!(stored[0].status, "submitted");
	assert_eq!(stored[0].signature.as_deref(), Some("sig1"));
	assert!(stored[0].lease_until.is_none());

	// The person tries again with a new challenge: the stored signature is
	// looked up and found; nothing new is signed or sent.
	chain.set_mode(SendMode::Confirm);
	let entitlement = confirm(&state, &service, user_id, &wallet, base_now()).await.unwrap();
	assert_eq!(entitlement.status, "active");
	assert_eq!(entitlement.external_id, wallet.subscription());
	assert_eq!(chain.prepared_count(), 1);
	assert_eq!(*chain.send_count.lock().unwrap(), 1);
	assert_eq!(chain.transfers().len(), 1);
	assert_eq!(payments(&state).await[0].status, "confirmed");
	assert!(payments(&state).await[0].open_key.is_none());
}

#[tokio::test]
async fn a_submission_lost_before_landing_resends_only_the_stored_bytes() {
	let state = state().await;
	let user_id = user(&state, "sol-lost").await;
	let wallet = wallet(51);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	chain.set_mode(SendMode::TimeoutBeforeLanding);
	let service = service(&chain);
	let error = confirm(&state, &service, user_id, &wallet, base_now()).await.unwrap_err();
	assert_eq!(error.code, "BillingPaymentPendingException");
	assert!(chain.transfers().is_empty());

	chain.set_mode(SendMode::Confirm);
	confirm(&state, &service, user_id, &wallet, base_now()).await.unwrap();
	// Looked up first, then the same signed transaction was resubmitted.
	assert_eq!(*chain.status_count.lock().unwrap(), 1);
	assert_eq!(*chain.send_count.lock().unwrap(), 2);
	assert_eq!(chain.prepared_count(), 1);
	assert_eq!(chain.transfers().len(), 1);
}

#[tokio::test]
async fn an_unreachable_rpc_after_submission_never_leads_to_a_fresh_transfer() {
	let state = state().await;
	let user_id = user(&state, "sol-unreachable").await;
	let wallet = wallet(52);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	chain.set_mode(SendMode::LandThenTimeout);
	let service = service(&chain);
	confirm(&state, &service, user_id, &wallet, base_now()).await.unwrap_err();
	*chain.status_error.lock().unwrap() = Some("unreachable".into());
	chain.set_mode(SendMode::Confirm);
	for _ in 0..3 {
		let error = confirm(&state, &service, user_id, &wallet, base_now()).await.unwrap_err();
		assert_eq!(error.code, "BillingPaymentPendingException");
	}
	assert_eq!(chain.prepared_count(), 1);
	assert_eq!(*chain.send_count.lock().unwrap(), 1);
	assert_eq!(chain.transfers().len(), 1);
}

#[tokio::test]
async fn only_a_definite_failure_frees_the_period_for_a_new_transfer() {
	let state = state().await;
	let user_id = user(&state, "sol-expired-transfer").await;
	let wallet = wallet(53);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	chain.set_mode(SendMode::TimeoutBeforeLanding);
	let service = service(&chain);
	confirm(&state, &service, user_id, &wallet, base_now()).await.unwrap_err();
	// The blockhash expired without the transfer landing: it never can.
	*chain.expire_pending.lock().unwrap() = true;
	let error = confirm(&state, &service, user_id, &wallet, base_now()).await.unwrap_err();
	assert_eq!(error.code, "BillingProviderException");
	assert_eq!(payments(&state).await[0].status, "failed");
	assert_eq!(chain.prepared_count(), 1);

	*chain.expire_pending.lock().unwrap() = false;
	chain.set_mode(SendMode::Confirm);
	let later = base_now() + Duration::minutes(2);
	confirm(&state, &service, user_id, &wallet, later).await.unwrap();
	assert_eq!(chain.prepared_count(), 2);
	assert_eq!(chain.transfers().len(), 1);
}

#[tokio::test]
async fn a_definitely_failed_first_payment_can_be_retried_in_the_same_instant() {
	let state = state().await;
	let user_id = user(&state, "sol-same-instant").await;
	let wallet = wallet(58);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()).failing("insufficient funds"));
	let service = service(&chain);
	let error = confirm(&state, &service, user_id, &wallet, base_now()).await.unwrap_err();
	assert_eq!(error.code, "BillingProviderException");
	assert!(chain.transfers().is_empty());
	// The retry carries the same clock reading as the failed attempt.
	chain.set_mode(SendMode::Confirm);
	let entitlement = confirm(&state, &service, user_id, &wallet, base_now()).await.unwrap();
	assert_eq!(entitlement.current_period_start, base_now());
	assert_eq!(chain.prepared_count(), 2);
	assert_eq!(chain.transfers().len(), 1);
	let rows = payments(&state).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].status, "confirmed");
}

#[tokio::test]
async fn a_second_account_presenting_the_same_wallet_is_refused_before_any_transfer() {
	let state = state().await;
	let owner = user(&state, "sol-wallet-owner").await;
	let second = user(&state, "sol-wallet-second").await;
	let wallet = wallet(54);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);

	// While the owner's first charge is unresolved...
	chain.set_mode(SendMode::LandThenTimeout);
	confirm(&state, &service, owner, &wallet, base_now()).await.unwrap_err();
	chain.set_mode(SendMode::Confirm);
	let error = confirm(&state, &service, second, &wallet, base_now()).await.unwrap_err();
	assert_eq!(error.code, "ForbiddenException");
	assert_eq!(chain.prepared_count(), 1);

	// ...and once it is paid.
	confirm(&state, &service, owner, &wallet, base_now()).await.unwrap();
	let error = confirm(&state, &service, second, &wallet, base_now()).await.unwrap_err();
	assert_eq!(error.code, "ForbiddenException");
	assert_eq!(chain.prepared_count(), 1);
	assert_eq!(chain.transfers().len(), 1);
	assert!(rows_for(&state, second).await.is_empty());
}

#[tokio::test]
async fn a_challenge_is_refused_from_its_expiry_instant() {
	let state = state().await;
	let user_id = user(&state, "sol-claim-expired").await;
	let wallet = wallet(55);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);
	let message = service
		.create_challenge(&state.db, user_id, &wallet.address, base_now())
		.await
		.unwrap();
	let at_expiry = base_now() + Duration::minutes(CHALLENGE_MINUTES);
	let code = confirm_error(&state, &service, user_id, &wallet, &message, &wallet.sign(&message), at_expiry).await;
	assert_eq!(code, "ValidationException");
	assert!(challenge_row(&state, &message).await.used_at.is_none());
	assert!(chain.transfers().is_empty());
}

const CHALLENGE_MINUTES: i64 = super::solana::service::CHALLENGE_LIFETIME_MINUTES;

#[tokio::test]
async fn the_collector_deletes_expired_challenges() {
	let state = state().await;
	let user_id = user(&state, "sol-challenge-cleanup").await;
	let wallet = wallet(56);
	let chain = FakeChain::default();
	let service = service(&Arc::new(FakeChain::default()));
	service
		.create_challenge(&state.db, user_id, &wallet.address, base_now())
		.await
		.unwrap();
	let fresh = service
		.create_challenge(&state.db, user_id, &wallet.address, base_now() + Duration::minutes(5))
		.await
		.unwrap();
	let report = collect_at(&state.db, &chain, "instance-a", base_now() + Duration::minutes(11)).await;
	assert_eq!(report.challenges_deleted, 1);
	let left = SolanaBillingChallenge::query().all(&state.db).await.unwrap();
	assert_eq!(left.len(), 1);
	assert_eq!(left[0].message, fresh);
}

#[tokio::test]
async fn an_uncertain_renewal_is_not_marked_past_due_and_is_collected_once() {
	let state = state().await;
	let id = "solana_collect_uncertain";
	let end = base_now() + Duration::hours(12);
	seed(&state, "collect-uncertain", id, end - Duration::days(30), end).await;
	let chain = FakeChain::with(snapshot_for(id, "subscriber_uncertain"));
	chain.set_mode(SendMode::LandThenTimeout);
	let report = collect(&state, &chain).await;
	assert_eq!(report.deferred, 1);
	assert_eq!(report.failed, 0);
	let unchanged = row(&state, id).await;
	assert_eq!(unchanged.status, "active");
	assert_eq!(unchanged.current_period_end, end);

	// The next sweep finds the stored signature landed and extends once.
	chain.set_mode(SendMode::Confirm);
	let report = collect_at(&state.db, &chain, "instance-a", base_now() + Duration::hours(1)).await;
	assert_eq!(report.collected, 1);
	assert_eq!(row(&state, id).await.current_period_end, end + Duration::days(30));
	assert_eq!(chain.prepared_count(), 1);
	assert_eq!(chain.transfers().len(), 1);
	// And a third sweep has nothing left to charge for that period.
	collect_at(&state.db, &chain, "instance-a", base_now() + Duration::hours(2)).await;
	assert_eq!(chain.transfers().len(), 1);
}

#[tokio::test]
async fn an_unreachable_rpc_or_malformed_reply_does_not_mark_past_due() {
	let state = state().await;
	let id = "solana_collect_rpc_down";
	let end = base_now() + Duration::hours(3);
	seed(&state, "collect-rpc-down", id, end - Duration::days(30), end).await;
	let chain = FakeChain::with(snapshot_for(id, "subscriber_down"));
	*chain.fetch_error.lock().unwrap() = Some("getAccountInfo malformed reply".into());
	let report = collect(&state, &chain).await;
	assert_eq!(report.deferred, 1);
	assert_eq!(row(&state, id).await.status, "active");
	*chain.fetch_error.lock().unwrap() = None;
	*chain.prepare_error.lock().unwrap() = Some("getLatestBlockhash unreachable".into());
	let report = collect(&state, &chain).await;
	assert_eq!(report.deferred, 1);
	assert_eq!(row(&state, id).await.status, "active");
	assert!(chain.transfers().is_empty());
	// The reservation is reused once the RPC answers.
	*chain.prepare_error.lock().unwrap() = None;
	let report = collect(&state, &chain).await;
	assert_eq!(report.collected, 1);
	assert_eq!(payments(&state).await.len(), 1);
}

#[tokio::test]
async fn a_stale_failure_cannot_overwrite_a_renewal() {
	let state = state().await;
	let id = "solana_stale_failure";
	let end = base_now() + Duration::hours(12);
	seed(&state, "collect-stale", id, end - Duration::days(30), end).await;
	let chain = FakeChain::with(snapshot_for(id, "subscriber_stale"));
	collect(&state, &chain).await;
	assert_eq!(row(&state, id).await.current_period_end, end + Duration::days(30));
	// A failure computed for the period that has since been renewed.
	let changed = super::entitlements::set_status_for_period(
		&state.db,
		EntitlementSource::Solana,
		id,
		end,
		EntitlementStatus::PastDue,
	)
	.await
	.unwrap();
	assert!(!changed);
	assert_eq!(row(&state, id).await.status, "active");
}

#[tokio::test]
async fn a_lease_held_by_another_instance_is_left_alone_until_it_expires() {
	let state = state().await;
	let id = "solana_leased";
	let end = base_now() + Duration::hours(12);
	let user_id = seed(&state, "collect-leased", id, end - Duration::days(30), end).await;
	let entitlement = row(&state, id).await;
	let payment = super::solana::payments::reserve_renewal(&state.db, &entitlement, "subscriber_leased")
		.await
		.unwrap()
		.unwrap();
	assert_eq!(payment.user_id, user_id);
	assert!(
		super::solana::payments::take_lease(&state.db, payment.id, "instance-b", base_now())
			.await
			.unwrap()
	);
	let chain = FakeChain::with(snapshot_for(id, "subscriber_leased"));
	let report = collect(&state, &chain).await;
	assert_eq!(report.deferred, 1);
	assert!(chain.transfers().is_empty());
	let later = base_now() + Duration::minutes(super::solana::payments::LEASE_MINUTES + 1);
	let report = collect_at(&state.db, &chain, "instance-a", later).await;
	assert_eq!(report.collected, 1);
	assert_eq!(chain.transfers().len(), 1);
}

// Two server instances against one file-backed SQLite database, through two
// independent pools. SQLite serialises writers (`BEGIN IMMEDIATE`), so these
// prove that interleaved instances charge once (sequential idempotence of the
// reservations and leases); they cannot prove two writers overlapping. The
// overlapping races run on PostgreSQL in `tests/postgres.rs`.

async fn two_instances() -> (tempfile::TempDir, openbudget_db::Db, openbudget_db::Db) {
	let dir = tempfile::tempdir().unwrap();
	let url = format!("sqlite://{}", dir.path().join("billing.db").display());
	let first = openbudget_db::connect_and_migrate(&url, 4).await.unwrap();
	let second = openbudget_db::connect_and_migrate(&url, 4).await.unwrap();
	(dir, first, second)
}

async fn account_on(db: &openbudget_db::Db, name: &str) -> Id<AuthAccount> {
	let email = leptoskit_db::Email::parse(&format!("{name}@billing.openbudget.test")).unwrap();
	leptoskit_auth::ensure_verified_email_account(&db.system("openbudget-auth"), &email)
		.await
		.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_instances_interleaving_on_sqlite_charge_each_period_once() {
	let (_dir, first, second) = two_instances().await;
	let chain = FakeChain::default();
	let end = base_now() + Duration::hours(6);
	for index in 0..8 {
		let user_id = account_on(&first, &format!("race-collect-{index}")).await;
		let id = format!("solana_race_{index}");
		record(
			&first,
			&SubscriptionUpdate {
				user_id,
				source: EntitlementSource::Solana,
				external_id: id.clone(),
				status: EntitlementStatus::Active,
				current_period_start: end - Duration::days(30),
				current_period_end: end,
				plan_id: None,
			},
		)
		.await
		.unwrap();
		chain.add(snapshot_for(&id, &format!("subscriber_{index}")));
	}
	let (a, b) = tokio::join!(
		collector::run(&first, &chain, PLAN_ADDRESS, USDC_MINT, "instance-a", base_now()),
		collector::run(&second, &chain, PLAN_ADDRESS, USDC_MINT, "instance-b", base_now()),
	);
	let (a, b) = (a.unwrap(), b.unwrap());
	assert_eq!(a.collected + b.collected, 8, "{a:?} {b:?}");
	assert_eq!(chain.transfers().len(), 8);
	assert_eq!(chain.prepared_count(), 8);
	let charged: std::collections::HashSet<String> =
		chain.transfers().into_iter().map(|t| t.subscription_address).collect();
	assert_eq!(charged.len(), 8);
	for entitlement in Entitlement::query().all(&first).await.unwrap() {
		assert_eq!(entitlement.current_period_end, end + Duration::days(30));
	}
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_confirmations_interleaving_on_sqlite_transfer_once() {
	let (_dir, first, second) = two_instances().await;
	let user_id = account_on(&first, "race-confirm").await;
	let wallet = wallet(60);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);
	let (a, b) = tokio::join!(
		confirm_on(&first, &service, user_id, &wallet, base_now()),
		confirm_on(&second, &service, user_id, &wallet, base_now()),
	);
	assert!(a.is_ok() || b.is_ok(), "{:?} {:?}", a.as_ref().err(), b.as_ref().err());
	for outcome in [&a, &b] {
		if let Err(error) = outcome {
			assert_eq!(error.code, "BillingPaymentInProgressException");
		}
	}
	assert_eq!(chain.transfers().len(), 1);
	assert_eq!(chain.prepared_count(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_accounts_interleaving_on_sqlite_for_one_wallet_charge_once() {
	let (_dir, first, second) = two_instances().await;
	let owner = account_on(&first, "race-owner").await;
	let other = account_on(&first, "race-other").await;
	let wallet = wallet(61);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);
	let (a, b) = tokio::join!(
		confirm_on(&first, &service, owner, &wallet, base_now()),
		confirm_on(&second, &service, other, &wallet, base_now()),
	);
	assert_eq!(chain.transfers().len(), 1);
	assert_eq!(chain.prepared_count(), 1);
	let winners = [&a, &b].iter().filter(|outcome| outcome.is_ok()).count();
	assert_eq!(winners, 1);
	for outcome in [&a, &b] {
		if let Err(error) = outcome {
			assert!(
				matches!(error.code, "ForbiddenException" | "BillingPaymentInProgressException"),
				"{}",
				error.code
			);
		}
	}
	let rows = Entitlement::query().all(&first).await.unwrap();
	assert_eq!(rows.len(), 1);
}

// ── Hardening: webhook ordering, provider allow-lists, bindings ─────────────

async fn deliver_stripe_event(state: &BackendState, body: &str) -> StatusCode {
	deliver_stripe(state, body, &stripe_header(body, Utc::now())).await.0
}

fn subscription_with(user_id: Id<AuthAccount>, status: &str, end: DateTime<Utc>) -> Value {
	let mut object = subscription_object(user_id, status, "sub_order");
	object["current_period_start"] = json!((end - Duration::days(30)).timestamp());
	object["current_period_end"] = json!(end.timestamp());
	object
}

#[tokio::test]
async fn a_late_stripe_cancellation_cannot_undo_a_renewal() {
	let state = stripe_state().await;
	let user_id = user(&state, "stripe-order-cancel").await;
	bind_customer(&state, user_id).await;
	let now = Utc::now();
	let renewed = event_body_at(
		"evt_renewal",
		now,
		"customer.subscription.updated",
		subscription_with(user_id, "active", now + Duration::days(59)),
	);
	let cancelled = event_body_at(
		"evt_old_cancel",
		now - Duration::minutes(10),
		"customer.subscription.deleted",
		subscription_with(user_id, "canceled", now - Duration::seconds(1)),
	);
	assert_eq!(deliver_stripe_event(&state, &renewed).await, StatusCode::OK);
	assert_eq!(deliver_stripe_event(&state, &cancelled).await, StatusCode::OK);
	let row = &rows_for(&state, user_id).await[0];
	assert_eq!(row.status, "active");
	assert_eq!(row.current_period_end.timestamp(), (now + Duration::days(59)).timestamp());
}

#[tokio::test]
async fn a_late_stripe_activation_cannot_restore_access() {
	let state = stripe_state().await;
	let user_id = user(&state, "stripe-order-active").await;
	bind_customer(&state, user_id).await;
	let now = Utc::now();
	let ended = event_body_at(
		"evt_ended",
		now,
		"customer.subscription.deleted",
		subscription_with(user_id, "canceled", now - Duration::seconds(1)),
	);
	let old_active = event_body_at(
		"evt_old_active",
		now - Duration::days(1),
		"customer.subscription.updated",
		subscription_with(user_id, "active", now + Duration::days(29)),
	);
	assert_eq!(deliver_stripe_event(&state, &ended).await, StatusCode::OK);
	assert_eq!(deliver_stripe_event(&state, &old_active).await, StatusCode::OK);
	assert_eq!(rows_for(&state, user_id).await[0].status, "expired");
	assert!(active_for(&state.db, user_id, now).await.unwrap().is_none());
}

#[tokio::test]
async fn a_redelivered_stripe_event_is_acknowledged_and_applied_once() {
	let state = stripe_state().await;
	let user_id = user(&state, "stripe-redelivered").await;
	bind_customer(&state, user_id).await;
	let now = Utc::now();
	let body = event_body_at(
		"evt_same",
		now,
		"customer.subscription.created",
		subscription_with(user_id, "active", now + Duration::days(29)),
	);
	assert_eq!(deliver_stripe_event(&state, &body).await, StatusCode::OK);
	// An operator changes the row; a redelivery of the same event must not
	// apply it again.
	let mut row = rows_for(&state, user_id).await.remove(0);
	row.status = "pastDue".into();
	row.save(&state.db).await.unwrap();
	assert_eq!(deliver_stripe_event(&state, &body).await, StatusCode::OK);
	assert_eq!(rows_for(&state, user_id).await[0].status, "pastDue");
	assert_eq!(openbudget_db::BillingEvent::query().count(&state.db).await.unwrap(), 1);
}

#[tokio::test]
async fn a_stripe_price_this_server_does_not_sell_grants_nothing() {
	let state = stripe_state().await;
	let user_id = user(&state, "stripe-price").await;
	bind_customer(&state, user_id).await;
	let mut object = subscription_object(user_id, "active", "sub_price");
	object["items"]["data"][0]["price"]["id"] = json!("price_someone_elses");
	object["metadata"]["plan"] = json!(PRIVATE_PLAN_ID);
	let body = event_body("customer.subscription.created", object);
	assert_eq!(deliver_stripe_event(&state, &body).await, StatusCode::OK);
	assert!(rows_for(&state, user_id).await.is_empty());

	let mut private = subscription_object(user_id, "active", "sub_private");
	private["items"]["data"][0]["price"]["id"] = json!(PRIVATE_PRICE);
	let body = event_body_at("evt_private", Utc::now(), "customer.subscription.created", private);
	assert_eq!(deliver_stripe_event(&state, &body).await, StatusCode::OK);
	assert!(includes_privacy(&state.db, user_id, Utc::now()).await.unwrap());
}

#[tokio::test]
async fn a_stripe_subscription_for_an_unbound_customer_grants_nothing() {
	let state = stripe_state().await;
	let payer = user(&state, "stripe-payer").await;
	let claimant = user(&state, "stripe-claimant").await;
	bind_customer(&state, payer).await;
	bind_customer(&state, claimant).await;
	// The payer's customer, with metadata naming another account.
	let mut object = subscription_object(claimant, "active", "sub_claimed");
	object["customer"] = json!(customer_for(payer));
	let body = event_body("customer.subscription.created", object);
	assert_eq!(deliver_stripe_event(&state, &body).await, StatusCode::OK);
	assert!(rows(&state).await.is_empty());
	// An account with no bound customer at all.
	let unbound = user(&state, "stripe-unbound").await;
	let body = event_body_at(
		"evt_unbound",
		Utc::now(),
		"customer.subscription.created",
		subscription_object(unbound, "active", "sub_unbound"),
	);
	assert_eq!(deliver_stripe_event(&state, &body).await, StatusCode::OK);
	assert!(rows(&state).await.is_empty());
}

#[tokio::test]
async fn a_checkout_completion_must_match_its_binding_and_never_replaces_a_customer() {
	let state = stripe_state().await;
	let user_id = user(&state, "stripe-binding").await;
	let other = user(&state, "stripe-binding-other").await;
	// A session this server never created.
	let unknown = event_body(
		"checkout.session.completed",
		json!({"id": "cs_unknown", "client_reference_id": user_id.to_string(), "customer": "cus_x"}),
	);
	assert_eq!(deliver_stripe_event(&state, &unknown).await, StatusCode::OK);
	// A session bound to another account.
	checkout_binding(&state, "cs_other", other, "cus_other").await;
	let mismatched = event_body_at(
		"evt_mismatch",
		Utc::now(),
		"checkout.session.completed",
		json!({"id": "cs_other", "client_reference_id": user_id.to_string(), "customer": "cus_other"}),
	);
	assert_eq!(deliver_stripe_event(&state, &mismatched).await, StatusCode::OK);
	assert!(StripeCustomer::query().all(&state.db).await.unwrap().is_empty());
	// The account already has a customer: a completion naming another one
	// changes nothing.
	NewStripeCustomer {
		user_id,
		customer_id: "cus_first".into(),
	}
	.insert(&state.db)
	.await
	.unwrap();
	checkout_binding(&state, "cs_second", user_id, "cus_second").await;
	let replacing = event_body_at(
		"evt_replace",
		Utc::now(),
		"checkout.session.completed",
		json!({"id": "cs_second", "client_reference_id": user_id.to_string(), "customer": "cus_second"}),
	);
	assert_eq!(deliver_stripe_event(&state, &replacing).await, StatusCode::OK);
	let customers = StripeCustomer::query().all(&state.db).await.unwrap();
	assert_eq!(customers.len(), 1);
	assert_eq!(customers[0].customer_id, "cus_first");
}

#[tokio::test]
async fn a_sandbox_or_unknown_product_revenuecat_event_grants_nothing() {
	let state = revenuecat_state().await;
	let user_id = user(&state, "rc-sandbox").await;
	let sandbox = revenuecat_event_with(&user_id.to_string(), "INITIAL_PURCHASE", "APP_STORE", "evt_sb", Utc::now(), |e| {
		e["environment"] = json!("SANDBOX");
	});
	assert_eq!(deliver_revenuecat(&state, sandbox, REVENUECAT_SECRET).await, StatusCode::OK);
	let unknown = revenuecat_event_with(&user_id.to_string(), "INITIAL_PURCHASE", "APP_STORE", "evt_unk", Utc::now(), |e| {
		e["product_id"] = json!("openbudget_lifetime");
	});
	assert_eq!(deliver_revenuecat(&state, unknown, REVENUECAT_SECRET).await, StatusCode::OK);
	let missing = revenuecat_event_with(&user_id.to_string(), "INITIAL_PURCHASE", "APP_STORE", "evt_none", Utc::now(), |e| {
		e.as_object_mut().unwrap().remove("product_id");
	});
	assert_eq!(deliver_revenuecat(&state, missing, REVENUECAT_SECRET).await, StatusCode::OK);
	assert!(rows_for(&state, user_id).await.is_empty());
}

#[tokio::test]
async fn sandbox_revenuecat_events_grant_only_when_allowed() {
	let plans = product_plans();
	let state = state_with(&[
		(settings::REVENUECAT_WEBHOOK_AUTHORIZATION, REVENUECAT_SECRET),
		(settings::REVENUECAT_PRODUCT_PLANS, &plans),
		(settings::REVENUECAT_ALLOW_SANDBOX, "true"),
	])
	.await;
	let user_id = user(&state, "rc-sandbox-allowed").await;
	let sandbox = revenuecat_event_with(&user_id.to_string(), "INITIAL_PURCHASE", "APP_STORE", "evt_sb", Utc::now(), |e| {
		e["environment"] = json!("SANDBOX");
	});
	assert_eq!(deliver_revenuecat(&state, sandbox, REVENUECAT_SECRET).await, StatusCode::OK);
	assert_eq!(rows_for(&state, user_id).await.len(), 1);
}

#[tokio::test]
async fn the_revenuecat_webhook_is_unavailable_without_its_product_list() {
	let state = state_with(&[(settings::REVENUECAT_WEBHOOK_AUTHORIZATION, REVENUECAT_SECRET)]).await;
	let user_id = user(&state, "rc-no-products").await;
	let body = revenuecat_event(&user_id.to_string(), "INITIAL_PURCHASE", "APP_STORE");
	assert_eq!(
		deliver_revenuecat(&state, body, REVENUECAT_SECRET).await,
		StatusCode::SERVICE_UNAVAILABLE
	);
	assert!(rows_for(&state, user_id).await.is_empty());
}

#[tokio::test]
async fn a_late_revenuecat_event_changes_nothing_and_a_redelivery_applies_once() {
	let state = revenuecat_state().await;
	let user_id = user(&state, "rc-order").await;
	let now = Utc::now();
	let renewal = revenuecat_event_with(&user_id.to_string(), "RENEWAL", "APP_STORE", "evt_new", now, |_| {});
	let old_expiry =
		revenuecat_event_with(&user_id.to_string(), "EXPIRATION", "APP_STORE", "evt_old", now - Duration::hours(1), |_| {});
	assert_eq!(deliver_revenuecat(&state, renewal.clone(), REVENUECAT_SECRET).await, StatusCode::OK);
	assert_eq!(deliver_revenuecat(&state, old_expiry, REVENUECAT_SECRET).await, StatusCode::OK);
	assert_eq!(rows_for(&state, user_id).await[0].status, "active");
	assert_eq!(deliver_revenuecat(&state, renewal, REVENUECAT_SECRET).await, StatusCode::OK);
	assert_eq!(openbudget_db::BillingEvent::query().count(&state.db).await.unwrap(), 2);
}
