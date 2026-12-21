//! What a deletion asks for before it runs, and what it says afterwards:
//! a recent sign-in, no subscription still renewing, no checkout that may
//! still complete, and a notice to the confirmed address.

use axum::http::StatusCode;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewStripeCheckout;
use openbudget_db::StripeCheckout;
use serde_json::Value;
use serde_json::json;

use super::*;
use crate::api::lifecycle::deletion::NOTICE_SUBJECT;
use crate::api::lifecycle::deletion::PAYMENT_IN_PROGRESS;
use crate::api::lifecycle::deletion::RENEWAL_GRACE_DAYS;
use crate::api::lifecycle::deletion::RENEWING_SUBSCRIPTION;
use crate::api::lifecycle::deletion::SIGN_IN_AGAIN;
use crate::billing::EntitlementSource;
use crate::billing::EntitlementStatus;
use crate::billing::SubscriptionUpdate;
use crate::mail::InvoiceMail;
use crate::mail::Outbox;

const REAUTHENTICATE: &str = "ReauthenticationRequiredException";
const PAYING: &str = "PaymentInProgressException";

async fn delete(state: &BackendState, person: &Person) -> Result<Value, Refusal> {
	rpc(state, Some(&person.token), "settings", "deleteAccount", json!({})).await
}

async fn budgets_of(state: &BackendState, user: Id<AuthAccount>) -> u64 {
	Entity::query()
		.filter(|e| e.owner_id.eq(user))
		.count(&state.db)
		.await
		.unwrap()
}

/// A state whose mail goes to `outbox`.
async fn mail_state(outbox: Arc<Outbox>) -> BackendState {
	let mail = InvoiceMail::new("a-test-secret-of-some-length", outbox).unwrap();
	BackendState::new_with_providers(
		openbudget_db::open_in_memory().await.unwrap(),
		"https://app.openbudget.test",
		b"account-lifecycle-test-key",
		Some(mail),
		super::with_self_serve(|_| None),
	)
	.unwrap()
}

// ---- a recent sign-in ----

#[tokio::test]
async fn a_sign_in_older_than_ten_minutes_is_asked_to_sign_in_again() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	create_book(&state, &leaver, "Mine", "individual").await;
	signed_in_minutes_ago(&state, &leaver, 11).await;

	let refused = delete(&state, &leaver).await.unwrap_err();
	assert_eq!(refused.code, REAUTHENTICATE);
	assert_eq!(refused.status, StatusCode::FORBIDDEN);
	assert_eq!(refused.message, SIGN_IN_AGAIN);
	assert!(account_exists(&state, leaver.user).await);
	assert_eq!(budgets_of(&state, leaver.user).await, 1);

	// The old session still works for everything else.
	ok(rpc(&state, Some(&leaver.token), "entity", "list", json!({})).await);

	// Signing in again gives a session that can delete.
	let again = ok(rpc(
		&state,
		None,
		"emailIdp",
		"login",
		json!({"email": leaver.email, "password": PASSWORD}),
	)
	.await);
	let fresh = Person {
		token: again["token"].as_str().unwrap().to_owned(),
		..leaver.clone()
	};
	ok(delete(&state, &fresh).await);
	assert!(!account_exists(&state, leaver.user).await);
	assert_eq!(budgets_of(&state, leaver.user).await, 0);
}

#[tokio::test]
async fn a_sign_in_nine_minutes_old_still_deletes() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	signed_in_minutes_ago(&state, &leaver, 9).await;

	ok(delete(&state, &leaver).await);
	assert!(!account_exists(&state, leaver.user).await);
}

#[tokio::test]
async fn a_direct_library_deletion_of_an_old_sign_in_still_erases_everything() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	let mine: Id<Entity> = id_of(&create_book(&state, &leaver, "Mine", "individual").await);
	signed_in_minutes_ago(&state, &leaver, 60).await;

	state
		.auth
		.delete_account(leaver.user, &leptoskit_auth::RequestInfo::default())
		.await
		.unwrap();
	assert!(!account_exists(&state, leaver.user).await);
	assert_eq!(
		Entity::query().filter(|e| e.id.eq(mine)).count(&state.db).await.unwrap(),
		0
	);
}

// ---- the notice ----

#[tokio::test]
async fn the_confirmed_address_is_told_once_the_account_is_deleted() {
	let outbox = Arc::new(Outbox::default());
	let state = mail_state(outbox.clone()).await;
	let leaver = sign_up(&state).await;
	let before = outbox.messages().len();

	ok(delete(&state, &leaver).await);

	let sent = outbox.messages();
	assert_eq!(sent.len(), before + 1);
	let notice = sent.last().unwrap();
	assert_eq!(notice.to, leaver.email);
	assert_eq!(notice.subject, NOTICE_SUBJECT);
	assert!(notice.text.contains("were deleted"));
	assert!(notice.html.contains("were deleted"));
}

#[tokio::test]
async fn a_refused_deletion_sends_no_notice() {
	let outbox = Arc::new(Outbox::default());
	let state = mail_state(outbox.clone()).await;
	let leaver = sign_up(&state).await;
	signed_in_minutes_ago(&state, &leaver, 30).await;
	let before = outbox.messages().len();

	delete(&state, &leaver).await.unwrap_err();
	record(&state, leaver.user, EntitlementStatus::Active, 29).await;
	signed_in_minutes_ago(&state, &leaver, 0).await;
	delete(&state, &leaver).await.unwrap_err();

	assert_eq!(outbox.messages().len(), before);
}

// ---- subscriptions ----

/// A Stripe subscription row whose period ends `ends_in_days` from now.
async fn record(state: &BackendState, user: Id<AuthAccount>, status: EntitlementStatus, ends_in_days: i64) {
	let now = Utc::now();
	crate::billing::record(
		&state.db,
		&SubscriptionUpdate {
			user_id: user,
			source: EntitlementSource::Stripe,
			external_id: format!("sub_{user}"),
			status,
			current_period_start: now + Duration::days(ends_in_days - 30),
			current_period_end: now + Duration::days(ends_in_days),
			plan_id: None,
		},
	)
	.await
	.unwrap();
}

#[tokio::test]
async fn a_renewing_row_whose_period_ended_past_the_grace_no_longer_blocks() {
	for status in [EntitlementStatus::Active, EntitlementStatus::PastDue] {
		let state = new_state().await;
		let leaver = sign_up(&state).await;
		record(&state, leaver.user, status, -(RENEWAL_GRACE_DAYS + 1)).await;

		ok(delete(&state, &leaver).await);
		assert!(!account_exists(&state, leaver.user).await);
	}
}

#[tokio::test]
async fn a_renewing_row_inside_the_grace_still_blocks() {
	for status in [EntitlementStatus::Active, EntitlementStatus::PastDue] {
		let state = new_state().await;
		let leaver = sign_up(&state).await;
		create_book(&state, &leaver, "Mine", "individual").await;
		record(&state, leaver.user, status, -(RENEWAL_GRACE_DAYS - 1)).await;

		let refused = delete(&state, &leaver).await.unwrap_err();
		assert_eq!(refused.code, VALIDATION);
		assert_eq!(refused.message, RENEWING_SUBSCRIPTION);
		assert_eq!(budgets_of(&state, leaver.user).await, 1);
	}
}

async fn start_checkout(state: &BackendState, user: Id<AuthAccount>, minutes_ago: i64) {
	let session = format!("cs_{}", uuid::Uuid::new_v4().simple());
	NewStripeCheckout {
		session_id: session.clone(),
		user_id: user,
		customer_id: format!("cus_{}", uuid::Uuid::new_v4().simple()),
		plan_id: crate::billing::PLUS_PLAN_ID.into(),
	}
	.insert(&state.db)
	.await
	.unwrap();
	StripeCheckout::update()
		.filter(|c| c.session_id.eq(session))
		.set(|c| c.created_at, Utc::now() - Duration::minutes(minutes_ago))
		.run(&state.db)
		.await
		.unwrap();
}

#[tokio::test]
async fn a_checkout_that_may_still_complete_blocks_until_it_has_an_outcome() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	create_book(&state, &leaver, "Mine", "individual").await;
	start_checkout(&state, leaver.user, 5).await;

	let refused = delete(&state, &leaver).await.unwrap_err();
	assert_eq!(refused.code, PAYING);
	assert_eq!(refused.status, StatusCode::CONFLICT);
	assert_eq!(refused.message, PAYMENT_IN_PROGRESS);
	assert!(account_exists(&state, leaver.user).await);
	assert_eq!(budgets_of(&state, leaver.user).await, 1);

	// The checkout ended: its subscription was written and then canceled.
	record(&state, leaver.user, EntitlementStatus::Canceled, 29).await;
	ok(delete(&state, &leaver).await);
	assert!(!account_exists(&state, leaver.user).await);
}

#[tokio::test]
async fn a_checkout_that_ended_with_a_renewing_plan_is_refused_as_renewing() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	start_checkout(&state, leaver.user, 5).await;
	record(&state, leaver.user, EntitlementStatus::Active, 30).await;

	let refused = delete(&state, &leaver).await.unwrap_err();
	assert_eq!(refused.code, VALIDATION);
	assert_eq!(refused.message, RENEWING_SUBSCRIPTION);
}

#[tokio::test]
async fn a_checkout_older_than_its_wait_no_longer_blocks() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	start_checkout(
		&state,
		leaver.user,
		crate::api::lifecycle::deletion::CHECKOUT_WAIT_MINUTES + 1,
	)
	.await;

	ok(delete(&state, &leaver).await);
	assert!(!account_exists(&state, leaver.user).await);
}

/// A Solana charge in flight may still take the person's money: deletion
/// waits until it settles.
#[tokio::test]
async fn an_unsettled_solana_charge_blocks_until_it_settles() {
	use crate::billing::solana::payments;

	let state = new_state().await;
	let leaver = sign_up(&state).await;
	let now = chrono::Utc::now();
	let charge = openbudget_db::NewSolanaBillingPayment {
		user_id: leaver.user,
		kind: payments::FIRST.to_owned(),
		subscription_address: "SubscriptionAddress1111111111111111111111111".into(),
		subscriber_address: "SubscriberAddress11111111111111111111111111".into(),
		period_start: now,
		period_end: now + chrono::Duration::days(30),
		status: payments::SUBMITTED.to_owned(),
		open_key: Some("SubscriptionAddress1111111111111111111111111".into()),
		signature: None,
		transaction_base64: None,
		last_valid_block_height: None,
		lease_holder: None,
		lease_until: None,
	}
	.insert(&state.db)
	.await
	.unwrap();

	let refused = delete(&state, &leaver).await.unwrap_err();
	assert_eq!(refused.code, PAYING);
	assert_eq!(refused.message, PAYMENT_IN_PROGRESS);
	assert!(account_exists(&state, leaver.user).await);

	openbudget_db::SolanaBillingPayment::update()
		.filter(|p| p.id.eq(charge.id))
		.set(|p| p.status, payments::FAILED.to_owned())
		.set(|p| p.open_key, None::<String>)
		.run(&state.db)
		.await
		.unwrap();
	ok(delete(&state, &leaver).await);
	assert!(!account_exists(&state, leaver.user).await);
}
