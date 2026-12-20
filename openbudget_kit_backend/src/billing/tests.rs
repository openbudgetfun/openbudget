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
use ed25519_dalek::Signer;
use ed25519_dalek::SigningKey;
use hmac::Hmac;
use hmac::Mac;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entitlement;
use openbudget_db::Id;
use openbudget_db::NewStripeCustomer;
use openbudget_db::SolanaBillingChallenge;
use openbudget_db::StripeCustomer;
use serde_json::Value;
use serde_json::json;
use sha2::Sha256;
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
	(status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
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

fn event_body(kind: &str, object: Value) -> String {
	json!({"id": "evt_1", "type": kind, "data": {"object": object}}).to_string()
}

fn subscription_object(user_id: Id<AuthAccount>, status: &str, id: &str) -> Value {
	let now = Utc::now();
	json!({
		"id": id,
		"status": status,
		"metadata": {"user_id": user_id.to_string()},
		"current_period_start": (now - Duration::days(1)).timestamp(),
		"current_period_end": (now + Duration::days(29)).timestamp(),
	})
}

async fn stripe_state() -> BackendState {
	state_with(&[(settings::STRIPE_WEBHOOK_SECRET, WEBHOOK_SECRET)]).await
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
	let body = event_body(
		"checkout.session.completed",
		json!({"client_reference_id": user_id.to_string(), "customer": "cus_integration"}),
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
	let body = event_body(
		"checkout.session.completed",
		json!({"client_reference_id": other.to_string(), "customer": "cus_shared"}),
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

fn revenuecat_event(user_id: &str, kind: &str, store: &str) -> String {
	let now = Utc::now();
	json!({"event": {
		"type": kind,
		"app_user_id": user_id,
		"original_transaction_id": "txn_integration",
		"store": store,
		"purchased_at_ms": (now - Duration::days(1)).timestamp_millis(),
		"expiration_at_ms": (now + Duration::days(29)).timestamp_millis(),
	}})
	.to_string()
}

async fn revenuecat_state() -> BackendState {
	state_with(&[(settings::REVENUECAT_WEBHOOK_AUTHORIZATION, REVENUECAT_SECRET)]).await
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
	key: SigningKey,
	address: String,
}

fn wallet(seed: u8) -> Wallet {
	let key = SigningKey::from_bytes(&[seed; 32]);
	let address = address::base58_encode(key.verifying_key().as_bytes());
	Wallet { key, address }
}

impl Wallet {
	fn sign(&self, message: &str) -> String {
		address::base58_encode(&self.key.sign(message.as_bytes()).to_bytes())
	}

	fn subscription(&self) -> String {
		let plan = address::Address::parse(PLAN_ADDRESS).unwrap();
		let me = address::Address::parse(&self.address).unwrap();
		address::subscription_delegation(&plan, &me).unwrap().to_string()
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
		amount_base_units: plan::solana::AMOUNT_BASE_UNITS,
		period_seconds: plan::solana::PERIOD_SECONDS,
	}
}

fn service(chain: &Arc<FakeChain>) -> SolanaBillingService {
	SolanaBillingService::new(chain.clone(), PLAN_ADDRESS, USDC_MINT).unwrap()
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
	let chain = Arc::new(FakeChain::default());
	let message = service(&chain)
		.create_challenge(&state.db, user_id, base_now())
		.await
		.unwrap();
	assert!(message.starts_with("OpenBudget Plus subscription "));
	assert!(message.ends_with(" 2026-11-04T12:00:00.000Z"));
	let challenge = challenge_row(&state, &message).await;
	assert_eq!(challenge.user_id, user_id);
	assert_eq!(challenge.expires_at, base_now() + Duration::minutes(10));
	assert!(challenge.used_at.is_none());
	let second = service(&chain)
		.create_challenge(&state.db, user_id, base_now())
		.await
		.unwrap();
	assert_ne!(second, message);
}

#[tokio::test]
async fn a_valid_signed_subscription_records_an_entitlement() {
	let state = state().await;
	let user_id = user(&state, "sol-valid").await;
	let wallet = wallet(21);
	let chain = Arc::new(FakeChain::with(wallet.snapshot()));
	let service = service(&chain);
	let message = service.create_challenge(&state.db, user_id, base_now()).await.unwrap();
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
		base_now() + Duration::seconds(plan::solana::PERIOD_SECONDS)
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
	let message = service.create_challenge(&state.db, user_id, base_now()).await.unwrap();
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
		let message = service.create_challenge(&state.db, user_id, base_now()).await.unwrap();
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
	let message = service.create_challenge(&state.db, user_id, base_now()).await.unwrap();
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
	let message = service.create_challenge(&state.db, user_id, base_now()).await.unwrap();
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
	let message = service.create_challenge(&state.db, owner, base_now()).await.unwrap();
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
	let message = service.create_challenge(&state.db, user_id, base_now()).await.unwrap();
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
	let message = service.create_challenge(&state.db, user_id, base_now()).await.unwrap();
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
	let message = service.create_challenge(&state.db, user_id, base_now()).await.unwrap();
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
	let message = service.create_challenge(&state.db, user_id, base_now()).await.unwrap();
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
	collector::run(&state.db, chain, PLAN_ADDRESS, USDC_MINT, base_now())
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

/// A local stand-in for Stripe's API answering every POST with `reply`.
async fn mock_stripe(status: StatusCode, reply: &'static str) -> (String, Captured) {
	let captured = Captured::default();
	let sink = captured.clone();
	let app = Router::new().route(
		"/{*path}",
		post(move |uri: axum::http::Uri, headers: HeaderMap, body: String| {
			let sink = sink.clone();
			async move {
				sink.requests
					.lock()
					.unwrap()
					.push((uri.path().to_owned(), headers, body));
				(status, reply)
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
	let (url, captured) = mock_stripe(StatusCode::OK, r#"{"url":"https://checkout.stripe.test/1"}"#).await;
	let session = stripe::StripeClient::new(&url)
		.create_checkout_session("sk_test", &checkout_request(None))
		.await
		.unwrap();
	assert_eq!(session, "https://checkout.stripe.test/1");
	let requests = captured.requests.lock().unwrap();
	let (path, headers, body) = &requests[0];
	assert_eq!(path, "/v1/checkout/sessions");
	assert_eq!(headers["authorization"], "Bearer sk_test");
	assert_eq!(headers["content-type"], "application/x-www-form-urlencoded");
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
	assert_eq!(form(body), expected);
}

#[tokio::test]
async fn checkout_reuses_a_stored_customer() {
	let (url, captured) = mock_stripe(StatusCode::OK, r#"{"url":"https://checkout.stripe.test/2"}"#).await;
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
async fn checkout_fails_closed_without_stripe_settings() {
	let state = state().await;
	let (_, token) = signed_in(&state, "checkout-unconfigured").await;
	let args = json!({"successUrl": "https://a.test/s", "cancelUrl": "https://a.test/c"});
	let (status, body) = rpc(&state, "createStripeCheckout", Some(&token), args.clone()).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(body["code"], "BillingRailUnavailableException");
	let (status, body) = rpc(&state, "createStripePortal", Some(&token), json!({"returnUrl": "https://a.test"})).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(body["code"], "BillingRailUnavailableException");
}

#[tokio::test]
async fn checkout_for_a_plan_sends_its_price_and_metadata_and_reuses_the_customer() {
	let (url, captured) = mock_stripe(StatusCode::OK, r#"{"url":"https://checkout.stripe.test/p"}"#).await;
	let state = state_with(&[
		(settings::STRIPE_SECRET_KEY, "sk_test"),
		(settings::STRIPE_PRICE_ID, "price_plus"),
		(settings::STRIPE_PRIVATE_PRICE_ID, "price_private"),
		(settings::STRIPE_API_URL, &url),
	])
	.await;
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
		"successUrl": "https://a.test/s",
		"cancelUrl": "https://a.test/c",
	});
	let (status, body) = rpc(&state, "createStripeCheckoutForPlan", Some(&token), args).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body, json!("https://checkout.stripe.test/p"));
	let plain = json!({"successUrl": "https://a.test/s", "cancelUrl": "https://a.test/c"});
	let (status, _) = rpc(&state, "createStripeCheckout", Some(&token), plain).await;
	assert_eq!(status, StatusCode::OK);

	let requests = captured.requests.lock().unwrap();
	let private = form(&requests[0].2);
	assert_eq!(private["line_items[0][price]"], "price_private");
	assert_eq!(private["subscription_data[metadata][plan]"], PRIVATE_PLAN_ID);
	assert_eq!(private["subscription_data[metadata][user_id]"], user_id.to_string());
	assert_eq!(private["client_reference_id"], user_id.to_string());
	assert_eq!(private["customer"], "cus_mine");
	let plus = form(&requests[1].2);
	assert_eq!(plus["line_items[0][price]"], "price_plus");
	assert!(!plus.contains_key("subscription_data[metadata][plan]"));
}

#[tokio::test]
async fn checkout_for_an_unknown_plan_is_rejected_before_stripe() {
	let (url, captured) = mock_stripe(StatusCode::OK, r#"{"url":"https://x.test"}"#).await;
	let state = state_with(&[
		(settings::STRIPE_SECRET_KEY, "sk_test"),
		(settings::STRIPE_PRICE_ID, "price_plus"),
		(settings::STRIPE_API_URL, &url),
	])
	.await;
	let (_, token) = signed_in(&state, "checkout-unknown").await;
	let args = json!({"planId": "openbudget_gold", "successUrl": "https://a.test/s", "cancelUrl": "https://a.test/c"});
	let (status, body) = rpc(&state, "createStripeCheckoutForPlan", Some(&token), args).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(body["code"], "ValidationException");
	assert!(captured.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_portal_needs_a_stored_customer_and_uses_only_the_callers() {
	let (url, captured) = mock_stripe(StatusCode::OK, r#"{"url":"https://portal.stripe.test/1"}"#).await;
	let state = state_with(&[
		(settings::STRIPE_SECRET_KEY, "sk_test"),
		(settings::STRIPE_API_URL, &url),
	])
	.await;
	let (_, stranger) = signed_in(&state, "portal-stranger").await;
	let (owner, token) = signed_in(&state, "portal-owner").await;
	NewStripeCustomer {
		user_id: owner,
		customer_id: "cus_owner".into(),
	}
	.insert(&state.db)
	.await
	.unwrap();
	let args = json!({"returnUrl": "https://a.test/plus?status=manage"});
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
	assert_eq!(sent["return_url"], "https://a.test/plus?status=manage");
}

// ── The Solana RPCs ─────────────────────────────────────────────────────────

#[tokio::test]
async fn the_solana_plan_fails_closed_until_configured() {
	let state = state().await;
	let (_, token) = signed_in(&state, "solana-unconfigured").await;
	for method in ["getSolanaPlan", "solanaSubscriptionChallenge"] {
		let (status, body) = rpc(&state, method, Some(&token), json!({})).await;
		assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method}");
		assert_eq!(body["code"], "BillingRailUnavailableException", "{method}");
	}
	assert!(SolanaBillingChallenge::query().all(&state.db).await.unwrap().is_empty());
}

#[tokio::test]
async fn the_solana_plan_view_names_the_program_and_terms() {
	let state = state_with(&[
		(settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS, PLAN_ADDRESS),
		(settings::SOLANA_USDC_MINT, USDC_MINT),
	])
	.await;
	let (_, token) = signed_in(&state, "solana-plan").await;
	let (status, body) = rpc(&state, "getSolanaPlan", Some(&token), json!({})).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(
		body,
		json!({
			"planAddress": PLAN_ADDRESS,
			"programAddress": "De1egAFMkMWZSN5rYXRj9CAdheBamobVNubTsi9avR44",
			"usdcMint": USDC_MINT,
			"amountBaseUnits": 20_000_000,
			"periodSeconds": 2_592_000,
		})
	);
	let parsed: openbudget_api::SolanaPlanView = serde_json::from_value(body).unwrap();
	assert_eq!(parsed.amount_base_units, 20_000_000);

	let bad = state_with(&[
		(settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS, "not-an-address"),
		(settings::SOLANA_USDC_MINT, USDC_MINT),
	])
	.await;
	let (_, token) = signed_in(&bad, "solana-bad").await;
	let (status, body) = rpc(&bad, "getSolanaPlan", Some(&token), json!({})).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(body["message"], "Invalid Solana plan address");
}

#[tokio::test]
async fn the_solana_challenge_rpc_stores_one_for_the_caller() {
	let collector = SigningKey::from_bytes(&[40; 32]);
	let state = state_with(&[
		(settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS, PLAN_ADDRESS),
		(settings::SOLANA_USDC_MINT, USDC_MINT),
		(settings::SOLANA_BILLING_RPC_URL, "http://127.0.0.1:9"),
		(
			settings::SOLANA_COLLECTOR_SECRET_KEY,
			&address::base58_encode(&collector.to_keypair_bytes()),
		),
	])
	.await;
	let (user_id, token) = signed_in(&state, "solana-challenge").await;
	let (status, body) = rpc(&state, "solanaSubscriptionChallenge", Some(&token), json!({})).await;
	assert_eq!(status, StatusCode::OK);
	let message = body.as_str().unwrap();
	assert!(message.starts_with("OpenBudget Plus subscription "));
	assert_eq!(challenge_row(&state, message).await.user_id, user_id);

	// A forged signature is refused before the chain is read.
	let wallet = wallet(41);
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
async fn the_collector_does_not_start_without_its_settings() {
	// Only a fully configured deployment starts a timer; this must return
	// without spawning (and without a runtime panic).
	let state = state_with(&[(settings::SOLANA_BILLING_RPC_URL, "http://127.0.0.1:9")]).await;
	spawn_background(&state);
}
