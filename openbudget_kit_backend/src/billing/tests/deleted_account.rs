//! Webhook events that reach an account after it was deleted here: nothing
//! is recorded for it, a Stripe subscription that still renews is cancelled
//! at once and its payment refunded, and an account this server never
//! deleted is left alone.

use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use axum::extract::Path;
use axum::extract::Query;
use axum::routing::get;
use openbudget_db::BillingEvent;

use super::*;

/// A local Stripe stand-in: subscriptions, invoices and refunds.
#[derive(Clone, Default)]
struct Stripe {
	cancelled: Arc<Mutex<Vec<(String, String)>>>,
	refunded: Arc<Mutex<Vec<(String, String)>>>,
	ended: Arc<Mutex<Vec<String>>>,
	failing: Arc<AtomicBool>,
	requests: Arc<Mutex<usize>>,
}

impl Stripe {
	fn cancelled(&self) -> Vec<(String, String)> {
		self.cancelled.lock().unwrap().clone()
	}

	fn refunded(&self) -> Vec<(String, String)> {
		self.refunded.lock().unwrap().clone()
	}

	fn requests(&self) -> usize {
		*self.requests.lock().unwrap()
	}

	fn count(&self) {
		*self.requests.lock().unwrap() += 1;
	}
}

fn key(headers: &HeaderMap) -> String {
	headers
		.get("idempotency-key")
		.and_then(|v| v.to_str().ok())
		.unwrap_or_default()
		.to_owned()
}

async fn mock_stripe_api() -> (String, Stripe) {
	let stripe = Stripe::default();
	let (subscriptions, cancel, invoices, refunds, refund) =
		(stripe.clone(), stripe.clone(), stripe.clone(), stripe.clone(), stripe.clone());
	let app = Router::new()
		.route(
			"/v1/subscriptions/{id}",
			get(move |Path(id): Path<String>| {
				let stripe = subscriptions.clone();
				async move {
					stripe.count();
					let status = if stripe.ended.lock().unwrap().contains(&id) { "canceled" } else { "active" };
					axum::Json(json!({"id": id, "status": status}))
				}
			})
			.delete(move |Path(id): Path<String>, headers: HeaderMap| {
				let stripe = cancel.clone();
				async move {
					stripe.count();
					if stripe.failing.load(Ordering::SeqCst) {
						return (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(json!({})));
					}
					stripe.cancelled.lock().unwrap().push((id.clone(), key(&headers)));
					stripe.ended.lock().unwrap().push(id.clone());
					(StatusCode::OK, axum::Json(json!({"id": id, "status": "canceled"})))
				}
			}),
		)
		.route(
			"/v1/invoices/{id}",
			get(move |Path(id): Path<String>| {
				let stripe = invoices.clone();
				async move {
					stripe.count();
					axum::Json(json!({"id": id, "status": "paid", "amount_paid": 499, "payment_intent": format!("pi_{id}")}))
				}
			}),
		)
		.route(
			"/v1/refunds",
			get(move |Query(query): Query<HashMap<String, String>>| {
				let stripe = refunds.clone();
				async move {
					stripe.count();
					let intent = query.get("payment_intent").cloned().unwrap_or_default();
					let data: Vec<Value> = stripe
						.refunded
						.lock()
						.unwrap()
						.iter()
						.filter(|(pi, _)| *pi == intent)
						.map(|(pi, _)| json!({"id": "re_1", "payment_intent": pi}))
						.collect();
					axum::Json(json!({"data": data}))
				}
			})
			.post(move |headers: HeaderMap, body: String| {
				let stripe = refund.clone();
				async move {
					stripe.count();
					let intent = form(&body).remove("payment_intent").unwrap_or_default();
					stripe.refunded.lock().unwrap().push((intent, key(&headers)));
					axum::Json(json!({"id": "re_1"}))
				}
			}),
		);
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let url = format!("http://{}", listener.local_addr().unwrap());
	tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
	(url, stripe)
}

async fn stripe_state_with(url: &str) -> BackendState {
	state_with(&[
		(settings::STRIPE_WEBHOOK_SECRET, WEBHOOK_SECRET),
		(settings::STRIPE_PRICE_ID, PLUS_PRICE),
		(settings::STRIPE_PRIVATE_PRICE_ID, PRIVATE_PRICE),
		(settings::STRIPE_SECRET_KEY, "sk_test_synthetic"),
		(settings::STRIPE_API_URL, url),
	])
	.await
}

/// An account that started paying, then was deleted here before Stripe's
/// events arrived; its customer and checkout bindings went with it.
async fn deleted_account(state: &BackendState, name: &str) -> Id<AuthAccount> {
	let user_id = user(state, name).await;
	bind_customer(state, user_id).await;
	let session = format!("cs_{name}");
	checkout_binding(state, &session, user_id, &customer_for(user_id)).await;
	// The webhook is late enough that the checkout no longer blocks deletion.
	// A fresh checkout must still block it (covered by lifecycle::tests::guards).
	StripeCheckout::update()
		.filter(|c| c.session_id.eq(session))
		.set(|c| c.created_at, Utc::now() - Duration::days(1))
		.run(&state.db)
		.await
		.unwrap();
	state
		.auth
		.delete_account(user_id, &leptoskit_auth::RequestInfo::default())
		.await
		.unwrap();
	assert!(StripeCustomer::query().all(&state.db).await.unwrap().is_empty());
	user_id
}

fn renewing(user_id: Id<AuthAccount>) -> Value {
	let mut object = subscription_object(user_id, "active", "sub_gone");
	object["latest_invoice"] = json!("in_gone");
	object
}

async fn events(state: &BackendState) -> usize {
	BillingEvent::query().all(&state.db).await.unwrap().len()
}

fn once(id: &str, kind: &str) -> Vec<(String, String)> {
	vec![(id.to_owned(), format!("openbudget-{kind}-{}", if kind == "cancel" { "sub_gone" } else { "in_gone" }))]
}

#[tokio::test]
async fn a_subscription_for_a_deleted_account_is_cancelled_and_refunded_once() {
	let (url, stripe) = mock_stripe_api().await;
	let state = stripe_state_with(&url).await;
	let gone = deleted_account(&state, "stripe-gone").await;
	let body = event_body_at("evt_gone_created", Utc::now(), "customer.subscription.created", renewing(gone));

	assert_eq!(deliver_stripe_event(&state, &body).await, StatusCode::OK);
	assert_eq!(stripe.cancelled(), once("sub_gone", "cancel"));
	assert_eq!(stripe.refunded(), once("pi_in_gone", "refund"));
	assert!(rows(&state).await.is_empty());
	assert_eq!(events(&state).await, 1);

	// Stripe delivers the same event again: nothing more is asked of it.
	let asked = stripe.requests();
	assert_eq!(deliver_stripe_event(&state, &body).await, StatusCode::OK);
	assert_eq!(stripe.requests(), asked);
	assert!(rows(&state).await.is_empty());
}

#[tokio::test]
async fn a_completed_checkout_then_its_subscription_undo_the_payment_once() {
	let (url, stripe) = mock_stripe_api().await;
	let state = stripe_state_with(&url).await;
	let gone = deleted_account(&state, "stripe-gone-checkout").await;
	let checkout = event_body_at(
		"evt_gone_checkout",
		Utc::now(),
		"checkout.session.completed",
		json!({"id": "cs_stripe-gone-checkout", "client_reference_id": gone.to_string(),
			"customer": customer_for(gone), "subscription": "sub_gone", "invoice": "in_gone"}),
	);
	let created = event_body_at("evt_gone_sub", Utc::now(), "customer.subscription.created", renewing(gone));

	assert_eq!(deliver_stripe_event(&state, &checkout).await, StatusCode::OK);
	assert_eq!(deliver_stripe_event(&state, &created).await, StatusCode::OK);
	assert_eq!(stripe.cancelled(), once("sub_gone", "cancel"));
	assert_eq!(stripe.refunded(), once("pi_in_gone", "refund"));
	assert!(rows(&state).await.is_empty());
	assert!(StripeCustomer::query().all(&state.db).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_account_this_server_never_deleted_is_left_alone() {
	let (url, stripe) = mock_stripe_api().await;
	let state = stripe_state_with(&url).await;
	// Another deployment sharing the Stripe account: no such account here,
	// and no record of deleting one.
	let stranger: Id<AuthAccount> = Id::from_uuid(uuid::Uuid::new_v4());
	let created = event_body("customer.subscription.created", renewing(stranger));
	let checkout = event_body_at(
		"evt_stranger_checkout",
		Utc::now(),
		"checkout.session.completed",
		json!({"id": "cs_elsewhere", "client_reference_id": stranger.to_string(),
			"customer": customer_for(stranger), "subscription": "sub_gone", "invoice": "in_gone"}),
	);

	assert_eq!(deliver_stripe_event(&state, &created).await, StatusCode::OK);
	assert_eq!(deliver_stripe_event(&state, &checkout).await, StatusCode::OK);
	assert_eq!(stripe.requests(), 0);
	assert!(rows(&state).await.is_empty());
	assert_eq!(events(&state).await, 0);
}

#[tokio::test]
async fn a_failed_cancel_is_retried_by_stripe_and_then_succeeds() {
	let (url, stripe) = mock_stripe_api().await;
	let state = stripe_state_with(&url).await;
	let gone = deleted_account(&state, "stripe-gone-retry").await;
	let body = event_body_at("evt_gone_retry", Utc::now(), "customer.subscription.updated", renewing(gone));

	stripe.failing.store(true, Ordering::SeqCst);
	let status = deliver_stripe_event(&state, &body).await;
	assert!(status.is_server_error(), "Stripe retries a {status}");
	assert!(stripe.cancelled().is_empty());
	assert!(stripe.refunded().is_empty(), "no refund before the cancel succeeds");
	assert_eq!(events(&state).await, 0, "the event stays unapplied");

	stripe.failing.store(false, Ordering::SeqCst);
	assert_eq!(deliver_stripe_event(&state, &body).await, StatusCode::OK);
	assert_eq!(stripe.cancelled(), once("sub_gone", "cancel"));
	assert_eq!(stripe.refunded(), once("pi_in_gone", "refund"));
	assert_eq!(events(&state).await, 1);
	assert!(rows(&state).await.is_empty());
}

#[tokio::test]
async fn a_subscription_that_no_longer_renews_needs_nothing() {
	let (url, stripe) = mock_stripe_api().await;
	let state = stripe_state_with(&url).await;
	let gone = deleted_account(&state, "stripe-gone-ended").await;
	let mut object = renewing(gone);
	object["status"] = json!("canceled");
	object["current_period_start"] = json!((Utc::now() - Duration::days(31)).timestamp());
	object["current_period_end"] = json!((Utc::now() - Duration::days(1)).timestamp());
	let body = event_body("customer.subscription.deleted", object);

	assert_eq!(deliver_stripe_event(&state, &body).await, StatusCode::OK);
	assert_eq!(stripe.requests(), 0);
	assert!(rows(&state).await.is_empty());
}

#[tokio::test]
async fn without_the_secret_key_the_event_waits_for_configuration() {
	let state = stripe_state().await;
	let gone = deleted_account(&state, "stripe-gone-unconfigured").await;
	let body = event_body("customer.subscription.created", renewing(gone));

	assert_eq!(
		deliver_stripe_event(&state, &body).await,
		StatusCode::SERVICE_UNAVAILABLE
	);
	assert!(rows(&state).await.is_empty());
	assert_eq!(events(&state).await, 0);
}

#[tokio::test]
async fn a_store_purchase_for_a_deleted_account_is_acknowledged_and_records_nothing() {
	let state = revenuecat_state().await;
	let gone = user(&state, "rc-gone").await;
	state
		.auth
		.delete_account(gone, &leptoskit_auth::RequestInfo::default())
		.await
		.unwrap();
	let body = revenuecat_event(&gone.to_string(), "INITIAL_PURCHASE", "APP_STORE");

	assert_eq!(deliver_revenuecat(&state, body.clone(), REVENUECAT_SECRET).await, StatusCode::OK);
	assert_eq!(deliver_revenuecat(&state, body, REVENUECAT_SECRET).await, StatusCode::OK);
	assert!(rows(&state).await.is_empty());
}
