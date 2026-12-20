//! RevenueCat: App Store and Google Play subscriptions reach the server as
//! RevenueCat webhooks. This parses their events and records entitlements.

use openbudget_db::Db;
use openbudget_db::Id;
use serde_json::Value;

use super::entitlements;
use super::entitlements::EntitlementSource;
use super::entitlements::EntitlementStatus;
use super::entitlements::SubscriptionUpdate;
use super::json;
use super::plan;
use super::stripe::WebhookResult;
use super::stripe::constant_time_str_eq;
use crate::api::codec::ApiError;

/// Returns the update `event` encodes, or `None` when it does not grant or
/// change an OpenBudget entitlement.
#[must_use]
pub fn parse_event(event: &Value) -> Option<SubscriptionUpdate> {
	let kind = json::string(event.get("type"))?;
	let store = json::string(event.get("store"))?;
	if kind == "TEST" {
		return None;
	}
	let source = source_for_store(store)?;
	let status = status_for_type(kind)?;
	let user_id = json::uuid(json::string(event.get("app_user_id")))?;
	let external_id = json::string(event.get("original_transaction_id"))?;
	let start = json::unix_millis(event.get("purchased_at_ms"))?;
	let end = json::unix_millis(event.get("expiration_at_ms"))?;
	if end <= start {
		return None;
	}
	Some(SubscriptionUpdate {
		user_id: Id::from_uuid(user_id),
		source,
		external_id: external_id.to_owned(),
		status,
		current_period_start: start,
		current_period_end: end,
		plan_id: plan_for_product(json::string(event.get("product_id"))).map(str::to_owned),
	})
}

/// The plan a store product id stands for. Store products for Private use
/// the Private plan id as their id; anything else is Plus.
#[must_use]
pub fn plan_for_product(product_id: Option<&str>) -> Option<&'static str> {
	(product_id == Some(plan::PRIVATE_PLAN_ID)).then_some(plan::PRIVATE_PLAN_ID)
}

/// Maps a RevenueCat store to the entitlement source, or `None` when the
/// store is billed by another rail.
#[must_use]
pub fn source_for_store(store: &str) -> Option<EntitlementSource> {
	match store {
		"APP_STORE" => Some(EntitlementSource::AppStore),
		"PLAY_STORE" => Some(EntitlementSource::PlayStore),
		_ => None,
	}
}

/// Maps a RevenueCat event type to an entitlement status.
#[must_use]
pub fn status_for_type(kind: &str) -> Option<EntitlementStatus> {
	match kind {
		"INITIAL_PURCHASE" | "RENEWAL" | "UNCANCELLATION" | "PRODUCT_CHANGE" => {
			Some(EntitlementStatus::Active)
		}
		"CANCELLATION" => Some(EntitlementStatus::Canceled),
		"BILLING_ISSUE" => Some(EntitlementStatus::PastDue),
		"EXPIRATION" => Some(EntitlementStatus::Expired),
		_ => None,
	}
}

/// Verifies and processes one RevenueCat webhook delivery.
///
/// RevenueCat sends the configured `Authorization` header verbatim; it is
/// compared in constant time. A missing configuration answers 503, a wrong
/// header 401 and a malformed body 400. Events that change nothing answer
/// 200 so RevenueCat stops resending them.
pub async fn handle_webhook(
	db: &Db,
	expected_authorization: Option<&str>,
	raw_body: &str,
	authorization: Option<&str>,
) -> Result<WebhookResult, ApiError> {
	let Some(expected) = expected_authorization else {
		return Ok((503, "revenuecat webhook unavailable"));
	};
	match authorization {
		Some(provided) if constant_time_str_eq(provided, expected) => {}
		_ => return Ok((401, "invalid authorization")),
	}
	let Ok(body) = serde_json::from_str::<Value>(raw_body) else {
		return Ok((400, "invalid payload"));
	};
	let Some(event) = body.get("event").filter(|event| event.is_object()) else {
		return Ok((400, "invalid payload"));
	};
	if json::string(event.get("type")).is_none() {
		return Ok((400, "invalid payload"));
	}
	let Some(update) = parse_event(event) else {
		return Ok((200, "ok"));
	};
	match entitlements::record(db, &update).await {
		Ok(_) => Ok((200, "ok")),
		Err(error) if error.code == "ValidationException" => Ok((200, "ok")),
		Err(error) => Err(error),
	}
}

#[cfg(test)]
mod tests {
	use chrono::DateTime;
	use chrono::TimeZone;
	use chrono::Utc;
	use serde_json::json;

	use super::*;

	// revenuecat_event_parser_test.dart
	const USER_ID: &str = "20000000-0000-4000-a000-000000000020";

	fn purchased_at() -> DateTime<Utc> {
		Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap()
	}

	fn expiration_at() -> DateTime<Utc> {
		Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap()
	}

	fn event(kind: &str, store: &str, app_user_id: &str, transaction_id: Option<&str>) -> Value {
		json!({
			"type": kind,
			"app_user_id": app_user_id,
			"original_transaction_id": transaction_id,
			"store": store,
			"purchased_at_ms": purchased_at().timestamp_millis(),
			"expiration_at_ms": expiration_at().timestamp_millis(),
		})
	}

	fn default_event() -> Value {
		event("INITIAL_PURCHASE", "APP_STORE", USER_ID, Some("txn_1"))
	}

	#[test]
	fn an_app_store_purchase_becomes_an_app_store_entitlement() {
		let update = parse_event(&default_event()).unwrap();
		assert_eq!(update.source, EntitlementSource::AppStore);
		assert_eq!(update.status, EntitlementStatus::Active);
		assert_eq!(update.external_id, "txn_1");
		assert_eq!(update.current_period_start, purchased_at());
		assert_eq!(update.current_period_end, expiration_at());
	}

	#[test]
	fn a_play_store_purchase_becomes_a_play_store_entitlement() {
		let update =
			parse_event(&event("INITIAL_PURCHASE", "PLAY_STORE", USER_ID, Some("txn_1"))).unwrap();
		assert_eq!(update.source, EntitlementSource::PlayStore);
	}

	#[test]
	fn another_store_is_ignored() {
		assert!(parse_event(&event("INITIAL_PURCHASE", "STRIPE", USER_ID, Some("txn_1"))).is_none());
	}

	#[test]
	fn a_non_uuid_app_user_is_ignored() {
		let anonymous = event("INITIAL_PURCHASE", "APP_STORE", "$RCAnonymousID:abc", Some("txn_1"));
		assert!(parse_event(&anonymous).is_none());
	}

	#[test]
	fn a_missing_transaction_id_is_ignored() {
		assert!(parse_event(&event("INITIAL_PURCHASE", "APP_STORE", USER_ID, None)).is_none());
	}

	#[test]
	fn purchases_and_renewals_are_active() {
		for kind in ["INITIAL_PURCHASE", "RENEWAL", "UNCANCELLATION", "PRODUCT_CHANGE"] {
			assert_eq!(status_for_type(kind), Some(EntitlementStatus::Active), "{kind}");
		}
	}

	#[test]
	fn cancellation_keeps_access_until_expiration() {
		assert_eq!(status_for_type("CANCELLATION"), Some(EntitlementStatus::Canceled));
	}

	#[test]
	fn billing_issues_are_past_due() {
		assert_eq!(status_for_type("BILLING_ISSUE"), Some(EntitlementStatus::PastDue));
	}

	#[test]
	fn expiration_is_expired() {
		assert_eq!(status_for_type("EXPIRATION"), Some(EntitlementStatus::Expired));
	}

	#[test]
	fn test_and_unknown_events_are_ignored() {
		assert_eq!(status_for_type("TEST"), None);
		assert_eq!(status_for_type("SOMETHING_ELSE"), None);
		assert!(parse_event(&event("TEST", "APP_STORE", USER_ID, Some("txn_1"))).is_none());
	}

	#[test]
	fn the_private_product_records_the_private_plan() {
		let mut private = default_event();
		private["product_id"] = json!(plan::PRIVATE_PLAN_ID);
		assert_eq!(
			parse_event(&private).unwrap().plan_id.as_deref(),
			Some(plan::PRIVATE_PLAN_ID)
		);
		let mut plus = default_event();
		plus["product_id"] = json!("openbudget_plus_monthly_ios");
		assert_eq!(parse_event(&plus).unwrap().plan_id, None);
	}
}
