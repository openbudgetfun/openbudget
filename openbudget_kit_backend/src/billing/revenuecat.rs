//! RevenueCat: App Store and Google Play subscriptions reach the server as
//! RevenueCat webhooks. This parses their events and records entitlements.
//!
//! Only production purchases of configured products grant a plan:
//! `REVENUECAT_PRODUCT_PLANS` maps each store product id to the plan it
//! sells, and sandbox purchases are refused unless
//! `REVENUECAT_ALLOW_SANDBOX` is `true`.

use chrono::DateTime;
use chrono::Utc;
use openbudget_db::Db;
use openbudget_db::Id;
use serde_json::Value;

use super::entitlements;
use super::entitlements::EntitlementSource;
use super::entitlements::EntitlementStatus;
use super::entitlements::ProviderEvent;
use super::entitlements::SubscriptionUpdate;
use super::json;
use super::plan;
use super::stripe::WebhookResult;
use super::stripe::constant_time_str_eq;
use crate::api::codec::ApiError;

/// The provider name stored with each applied event id.
pub const PROVIDER: &str = "revenuecat";

/// Which RevenueCat events may grant a plan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RevenueCatConfig {
	/// Store product id to plan id. A product not listed grants nothing.
	pub product_plans: Vec<(String, &'static str)>,
	/// Whether sandbox purchases grant a plan; for testing deployments only.
	pub allow_sandbox: bool,
}

impl RevenueCatConfig {
	/// Reads `REVENUECAT_PRODUCT_PLANS` (`product=plan` pairs separated by
	/// commas) and `REVENUECAT_ALLOW_SANDBOX`. `None` when the product list is
	/// missing, empty, or names a plan OpenBudget does not sell, so the
	/// webhook fails closed instead of guessing.
	#[must_use]
	pub fn from_settings(product_plans: Option<&str>, allow_sandbox: Option<&str>) -> Option<Self> {
		let mut pairs = Vec::new();
		for entry in product_plans?.split(',') {
			let entry = entry.trim();
			if entry.is_empty() {
				continue;
			}
			let (product, plan_id) = entry.split_once('=')?;
			let (product, plan_id) = (product.trim(), plan_id.trim());
			let plan_id = plan::PLAN_IDS.into_iter().find(|known| *known == plan_id)?;
			if product.is_empty() {
				return None;
			}
			pairs.push((product.to_owned(), plan_id));
		}
		if pairs.is_empty() {
			return None;
		}
		Some(Self {
			product_plans: pairs,
			allow_sandbox: allow_sandbox.is_some_and(|value| value.trim().eq_ignore_ascii_case("true")),
		})
	}

	/// The plan a store product id sells, when it is configured.
	#[must_use]
	pub fn plan_for_product(&self, product_id: Option<&str>) -> Option<&'static str> {
		let product_id = product_id?;
		self.product_plans
			.iter()
			.find(|(product, _)| product == product_id)
			.map(|(_, plan_id)| *plan_id)
	}

	fn accepts_environment(&self, environment: Option<&str>) -> bool {
		match environment {
			Some("PRODUCTION") => true,
			Some("SANDBOX") => self.allow_sandbox,
			_ => false,
		}
	}
}

/// Returns the update `event` encodes, or `None` when it does not grant or
/// change an OpenBudget entitlement: a test event, another store, a sandbox
/// purchase (unless allowed), or a product that is not configured.
#[must_use]
pub fn parse_event(event: &Value, config: &RevenueCatConfig) -> Option<SubscriptionUpdate> {
	let kind = json::string(event.get("type"))?;
	let store = json::string(event.get("store"))?;
	if kind == "TEST" {
		return None;
	}
	if !config.accepts_environment(json::string(event.get("environment"))) {
		return None;
	}
	let source = source_for_store(store)?;
	let status = status_for_type(kind)?;
	let plan_id = config.plan_for_product(json::string(event.get("product_id")))?;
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
		plan_id: Some(plan_id.to_owned()),
	})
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

fn event_time(event: &Value) -> Option<DateTime<Utc>> {
	json::unix_millis(event.get("event_timestamp_ms"))
}

/// Verifies and processes one RevenueCat webhook delivery.
///
/// RevenueCat sends the configured `Authorization` header verbatim; it is
/// compared in constant time. A missing configuration (the authorization or
/// the product list) answers 503 so RevenueCat retries once the server is
/// configured, a wrong header 401 and a malformed body 400. Events that
/// change nothing, redeliveries and events older than the one already
/// applied answer 200 so RevenueCat stops resending them.
pub async fn handle_webhook(
	db: &Db,
	expected_authorization: Option<&str>,
	config: Option<&RevenueCatConfig>,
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
	let Some(config) = config else {
		return Ok((503, "revenuecat webhook unavailable"));
	};
	let Ok(body) = serde_json::from_str::<Value>(raw_body) else {
		return Ok((400, "invalid payload"));
	};
	let Some(event) = body.get("event").filter(|event| event.is_object()) else {
		return Ok((400, "invalid payload"));
	};
	if json::string(event.get("type")).is_none() {
		return Ok((400, "invalid payload"));
	}
	let Some(update) = parse_event(event, config) else {
		return Ok((200, "ok"));
	};
	let (Some(id), Some(created_at)) = (json::string(event.get("id")), event_time(event)) else {
		return Ok((400, "invalid payload"));
	};
	let provider_event = ProviderEvent {
		provider: PROVIDER,
		id: id.to_owned(),
		created_at,
	};
	// An account that is gone gets nothing recorded, and the event is
	// acknowledged so it is not resent. A store subscription can only be
	// cancelled by the person, in the App Store or Google Play.
	if !account_exists(db, update.user_id).await? {
		if super::stripe::deleted_here(db, update.user_id).await? {
			eprintln!("billing: store purchase event for a deleted account acknowledged");
		}
		return Ok((200, "ok"));
	}
	match entitlements::record_event(db, &update, &provider_event).await {
		Ok(_) => Ok((200, "ok")),
		Err(error) if error.code == "ValidationException" => Ok((200, "ok")),
		Err(error) => Err(error),
	}
}

async fn account_exists(db: &Db, user_id: openbudget_db::Id<leptoskit_auth::Account>) -> Result<bool, ApiError> {
	Ok(leptoskit_auth::Account::query()
		.filter(|a| a.id.eq(user_id))
		.count(&db.system("billing-webhook-account"))
		.await?
		> 0)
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
			"environment": "PRODUCTION",
			"product_id": PLUS_PRODUCT,
		})
	}

	const PLUS_PRODUCT: &str = "openbudget_plus_monthly_ios";

	fn config() -> RevenueCatConfig {
		RevenueCatConfig::from_settings(
			Some(&format!(
				"{PLUS_PRODUCT}={}, {}={}",
				plan::PLUS_PLAN_ID,
				plan::PRIVATE_PLAN_ID,
				plan::PRIVATE_PLAN_ID
			)),
			None,
		)
		.unwrap()
	}

	fn parse(event: &Value) -> Option<SubscriptionUpdate> {
		parse_event(event, &config())
	}

	fn default_event() -> Value {
		event("INITIAL_PURCHASE", "APP_STORE", USER_ID, Some("txn_1"))
	}

	#[test]
	fn an_app_store_purchase_becomes_an_app_store_entitlement() {
		let update = parse(&default_event()).unwrap();
		assert_eq!(update.source, EntitlementSource::AppStore);
		assert_eq!(update.status, EntitlementStatus::Active);
		assert_eq!(update.external_id, "txn_1");
		assert_eq!(update.current_period_start, purchased_at());
		assert_eq!(update.current_period_end, expiration_at());
	}

	#[test]
	fn a_play_store_purchase_becomes_a_play_store_entitlement() {
		let update =
			parse(&event("INITIAL_PURCHASE", "PLAY_STORE", USER_ID, Some("txn_1"))).unwrap();
		assert_eq!(update.source, EntitlementSource::PlayStore);
	}

	#[test]
	fn another_store_is_ignored() {
		assert!(parse(&event("INITIAL_PURCHASE", "STRIPE", USER_ID, Some("txn_1"))).is_none());
	}

	#[test]
	fn a_non_uuid_app_user_is_ignored() {
		let anonymous = event("INITIAL_PURCHASE", "APP_STORE", "$RCAnonymousID:abc", Some("txn_1"));
		assert!(parse(&anonymous).is_none());
	}

	#[test]
	fn a_missing_transaction_id_is_ignored() {
		assert!(parse(&event("INITIAL_PURCHASE", "APP_STORE", USER_ID, None)).is_none());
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
		assert!(parse(&event("TEST", "APP_STORE", USER_ID, Some("txn_1"))).is_none());
	}

	#[test]
	fn the_private_product_records_the_private_plan() {
		let mut private = default_event();
		private["product_id"] = json!(plan::PRIVATE_PLAN_ID);
		assert_eq!(
			parse(&private).unwrap().plan_id.as_deref(),
			Some(plan::PRIVATE_PLAN_ID)
		);
		let plus = default_event();
		assert_eq!(parse(&plus).unwrap().plan_id.as_deref(), Some(plan::PLUS_PLAN_ID));
	}

	#[test]
	fn an_unknown_or_missing_product_grants_nothing() {
		let mut unknown = default_event();
		unknown["product_id"] = json!("openbudget_gold_yearly");
		assert!(parse(&unknown).is_none());
		let mut missing = default_event();
		missing.as_object_mut().unwrap().remove("product_id");
		assert!(parse(&missing).is_none());
	}

	#[test]
	fn sandbox_purchases_grant_nothing_unless_allowed() {
		let mut sandbox = default_event();
		sandbox["environment"] = json!("SANDBOX");
		assert!(parse(&sandbox).is_none());
		let mut unlabelled = default_event();
		unlabelled.as_object_mut().unwrap().remove("environment");
		assert!(parse(&unlabelled).is_none());
		let allowing = RevenueCatConfig {
			allow_sandbox: true,
			..config()
		};
		assert!(parse_event(&sandbox, &allowing).is_some());
		let mut test = sandbox.clone();
		test["type"] = json!("TEST");
		assert!(parse_event(&test, &allowing).is_none());
	}

	#[test]
	fn the_product_setting_must_name_known_plans() {
		assert!(RevenueCatConfig::from_settings(None, None).is_none());
		assert!(RevenueCatConfig::from_settings(Some(""), None).is_none());
		assert!(RevenueCatConfig::from_settings(Some("ios_gold=openbudget_gold"), None).is_none());
		assert!(RevenueCatConfig::from_settings(Some("no-separator"), None).is_none());
		let parsed = RevenueCatConfig::from_settings(
			Some(&format!("ios_plus={}", plan::PLUS_PLAN_ID)),
			Some("TRUE"),
		)
		.unwrap();
		assert!(parsed.allow_sandbox);
		assert_eq!(parsed.plan_for_product(Some("ios_plus")), Some(plan::PLUS_PLAN_ID));
		assert_eq!(parsed.plan_for_product(Some("android_plus")), None);
	}
}
