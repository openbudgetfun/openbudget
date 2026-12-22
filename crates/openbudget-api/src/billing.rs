//! Paid plans: the plan a person holds, card checkout and the billing portal
//! through Stripe, and the Solana USDC subscription.
//!
//! Checkout and the portal answer a hosted Stripe URL for the app to open in
//! the browser. App Store and Google Play subscriptions are bought in the
//! store and reach the server through RevenueCat, never through this client.

use serde::Deserialize;

use crate::Client;
use crate::Error;

/// OpenBudget Plus.
pub const PLUS_PLAN_ID: &str = "openbudget_plus_monthly";
/// OpenBudget Private: Plus with privacy mode.
pub const PRIVATE_PLAN_ID: &str = "openbudget_private_monthly";

/// The payment rail that granted an entitlement. A rail added on the server
/// after this client was built reads as [`EntitlementSource::Unknown`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntitlementSource {
	/// Card checkout through Stripe.
	Stripe,
	AppStore,
	PlayStore,
	/// A USDC subscription on Solana.
	Solana,
	#[serde(other)]
	Unknown,
}

/// Where a subscription is in its lifecycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntitlementStatus {
	/// Paid through the end of the period; renews then.
	Active,
	/// A renewal failed and is being retried; access continues meanwhile.
	PastDue,
	/// Cancelled; access continues until the period ends.
	Canceled,
	/// Ended.
	Expired,
	#[serde(other)]
	Unknown,
}

/// The plans OpenBudget sells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
	Plus,
	Private,
}

impl Plan {
	/// The id every rail uses for the plan.
	#[must_use]
	pub fn id(self) -> &'static str {
		match self {
			Self::Plus => PLUS_PLAN_ID,
			Self::Private => PRIVATE_PLAN_ID,
		}
	}

	/// The monthly price in US cents.
	#[must_use]
	pub fn monthly_price_usd_cents(self) -> i64 {
		match self {
			Self::Plus => 2000,
			Self::Private => 3000,
		}
	}
}

/// The subscription that currently grants a paid plan.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entitlement {
	pub id: String,
	pub source: EntitlementSource,
	/// The rail's subscription id.
	pub external_id: String,
	pub status: EntitlementStatus,
	/// `None` for Plus rows written before plans had ids.
	#[serde(default)]
	pub plan_id: Option<String>,
	/// RFC 3339.
	pub current_period_start: String,
	/// RFC 3339: when the plan renews, or ends if cancelled.
	pub current_period_end: String,
}

impl Entitlement {
	/// The plan held. Anything but Private is Plus.
	#[must_use]
	pub fn plan(&self) -> Plan {
		if self.plan_id.as_deref() == Some(PRIVATE_PLAN_ID) {
			Plan::Private
		} else {
			Plan::Plus
		}
	}
}

/// One plan and the ways this server can take payment for it, as
/// `billing/getOffer` answers. Prices come from the server, never the app.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanOffer {
	pub plan_id: String,
	/// The price in minor units of `currency_code`, every `interval`.
	pub price_minor: i64,
	pub currency_code: String,
	/// `month` for every plan sold today.
	pub interval: String,
	/// Money guide usage included each period, in minor units of
	/// `currency_code`.
	#[serde(default)]
	pub included_guide_usage_minor: i64,
	#[serde(default)]
	pub includes_privacy: bool,
	/// Card checkout can be started and recorded.
	#[serde(default)]
	pub card: bool,
	/// The Solana USDC subscription can be confirmed and collected.
	#[serde(default)]
	pub usdc: bool,
	/// Store products that grant this plan; empty when a store purchase would
	/// not be recorded.
	#[serde(default)]
	pub store_products: Vec<String>,
}

impl PlanOffer {
	/// The plan this offer sells, or `None` for one this app does not know.
	#[must_use]
	pub fn plan(&self) -> Option<Plan> {
		match self.plan_id.as_str() {
			PLUS_PLAN_ID => Some(Plan::Plus),
			PRIVATE_PLAN_ID => Some(Plan::Private),
			_ => None,
		}
	}
}

/// The store's public app keys. They identify the app to RevenueCat and are
/// made to ship inside an app; `None` when this server would not record a
/// purchase from that store.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreKeys {
	#[serde(default)]
	pub apple_api_key: Option<String>,
	#[serde(default)]
	pub google_api_key: Option<String>,
}

/// What this server can sell.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
	pub plans: Vec<PlanOffer>,
	#[serde(default)]
	pub store: StoreKeys,
}

impl Offer {
	/// The offer for `plan`, when the server sells it.
	#[must_use]
	pub fn plan(&self, plan: Plan) -> Option<&PlanOffer> {
		self.plans.iter().find(|offer| offer.plan() == Some(plan))
	}
}

/// The USDC plan's terms and addresses, and the network its wallets use.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SolanaPlanView {
	/// The network as wallets name it, such as `solana:mainnet`.
	pub chain: String,
	pub plan_address: String,
	pub program_address: String,
	pub usdc_mint: String,
	/// Six-decimal USDC base units charged each period.
	pub amount_base_units: u64,
	pub period_seconds: i64,
}

/// What a wallet has to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SolanaApprovalStatus {
	/// Sign the transaction.
	Approve,
	/// Nothing: the chain is already as wanted.
	Ready,
	/// Hold enough USDC for one period.
	NeedsUsdc,
	/// Hold enough SOL for the one-time deposits and the network fee.
	NeedsSol,
	/// Another wallet is needed: this one reset an earlier subscription.
	Reset,
	/// A step this version of the app does not know.
	#[serde(other)]
	Unknown,
}

/// The next step for a wallet that starts or cancels a USDC plan.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SolanaApproval {
	pub status: SolanaApprovalStatus,
	/// The wallet that has to sign.
	pub subscriber_address: String,
	/// The unsigned transaction, only when `status` is `Approve`.
	#[serde(default)]
	pub transaction_base64: Option<String>,
}

impl Client {
	/// The plans this server sells, their prices and the ways to pay it can
	/// take and record.
	pub async fn billing_offer(&self, token: &str) -> Result<Offer, Error> {
		self.call("billing", "getOffer", &serde_json::json!({}), Some(token))
			.await
	}

	/// The entitlement granting a paid plan now, or `None` on the free plan.
	pub async fn entitlement(&self, token: &str) -> Result<Option<Entitlement>, Error> {
		self.call("billing", "getEntitlement", &serde_json::json!({}), Some(token))
			.await
	}

	/// A Stripe Checkout URL for Plus. Stripe returns to `success_url` or
	/// `cancel_url`.
	pub async fn create_stripe_checkout(
		&self,
		token: &str,
		success_url: &str,
		cancel_url: &str,
	) -> Result<String, Error> {
		self.call(
			"billing",
			"createStripeCheckout",
			&serde_json::json!({"successUrl": success_url, "cancelUrl": cancel_url}),
			Some(token),
		)
		.await
	}

	/// A Stripe Checkout URL for `plan`.
	pub async fn create_stripe_checkout_for_plan(
		&self,
		token: &str,
		plan: Plan,
		success_url: &str,
		cancel_url: &str,
	) -> Result<String, Error> {
		self.call(
			"billing",
			"createStripeCheckoutForPlan",
			&serde_json::json!({
				"planId": plan.id(),
				"successUrl": success_url,
				"cancelUrl": cancel_url,
			}),
			Some(token),
		)
		.await
	}

	/// A Stripe billing portal URL, to change or cancel a card subscription.
	pub async fn create_stripe_portal(&self, token: &str, return_url: &str) -> Result<String, Error> {
		self.call(
			"billing",
			"createStripePortal",
			&serde_json::json!({"returnUrl": return_url}),
			Some(token),
		)
		.await
	}

	/// The Solana plan's terms and addresses.
	pub async fn solana_plan(&self, token: &str) -> Result<SolanaPlanView, Error> {
		self.call("billing", "getSolanaPlan", &serde_json::json!({}), Some(token))
			.await
	}

	/// What the wallet at `subscriber_address` has to approve to start the
	/// USDC plan, or to start it again.
	pub async fn prepare_solana_subscription(
		&self,
		token: &str,
		subscriber_address: &str,
	) -> Result<SolanaApproval, Error> {
		self.call(
			"billing",
			"prepareSolanaSubscription",
			&serde_json::json!({"subscriberAddress": subscriber_address}),
			Some(token),
		)
		.await
	}

	/// What the paying wallet has to approve to stop the USDC plan renewing.
	pub async fn prepare_solana_cancellation(&self, token: &str) -> Result<SolanaApproval, Error> {
		self.call(
			"billing",
			"prepareSolanaCancellation",
			&serde_json::json!({}),
			Some(token),
		)
		.await
	}

	/// Sends a transaction the wallet signed and waits until the network has
	/// confirmed it.
	pub async fn submit_solana_transaction(
		&self,
		token: &str,
		transaction_base64: &str,
	) -> Result<(), Error> {
		self.call(
			"billing",
			"submitSolanaTransaction",
			&serde_json::json!({"transactionBase64": transaction_base64}),
			Some(token),
		)
		.await
	}

	/// Records that the USDC plan no longer renews, once the chain says so.
	pub async fn confirm_solana_cancellation(&self, token: &str) -> Result<Entitlement, Error> {
		self.call(
			"billing",
			"confirmSolanaCancellation",
			&serde_json::json!({}),
			Some(token),
		)
		.await
	}

	/// A one-time message for the wallet at `subscriber_address` to sign. It
	/// names the account, the wallet, the app and the charge's terms, and
	/// expires in ten minutes.
	pub async fn solana_subscription_challenge(
		&self,
		token: &str,
		subscriber_address: &str,
	) -> Result<String, Error> {
		self.call(
			"billing",
			"solanaSubscriptionChallenge",
			&serde_json::json!({"subscriberAddress": subscriber_address}),
			Some(token),
		)
		.await
	}

	/// Proves the wallet signed the challenge; the server checks the
	/// on-chain subscription, collects the first period and records the
	/// plan.
	pub async fn confirm_solana_subscription(
		&self,
		token: &str,
		subscriber_address: &str,
		message: &str,
		signature_base58: &str,
	) -> Result<Entitlement, Error> {
		self.call(
			"billing",
			"confirmSolanaSubscription",
			&serde_json::json!({
				"subscriberAddress": subscriber_address,
				"message": message,
				"signatureBase58": signature_base58,
			}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_entitlement_reads_the_server_shape() {
		let entitlement: Entitlement = serde_json::from_value(serde_json::json!({
			"id": "0193",
			"userId": "u1",
			"source": "appStore",
			"externalId": "txn_1",
			"status": "pastDue",
			"planId": null,
			"currentPeriodStart": "2026-11-01T00:00:00Z",
			"currentPeriodEnd": "2026-12-01T00:00:00Z",
			"createdAt": "2026-11-01T00:00:00Z",
			"updatedAt": "2026-11-01T00:00:00Z"
		}))
		.unwrap();
		assert_eq!(entitlement.source, EntitlementSource::AppStore);
		assert_eq!(entitlement.status, EntitlementStatus::PastDue);
		assert_eq!(entitlement.plan(), Plan::Plus);
	}

	#[test]
	fn unknown_rails_and_statuses_do_not_fail_the_payload() {
		let entitlement: Entitlement = serde_json::from_value(serde_json::json!({
			"id": "1", "source": "paypal", "externalId": "x", "status": "paused",
			"planId": PRIVATE_PLAN_ID,
			"currentPeriodStart": "2026-11-01T00:00:00Z",
			"currentPeriodEnd": "2026-12-01T00:00:00Z"
		}))
		.unwrap();
		assert_eq!(entitlement.source, EntitlementSource::Unknown);
		assert_eq!(entitlement.status, EntitlementStatus::Unknown);
		assert_eq!(entitlement.plan(), Plan::Private);
	}

	#[test]
	fn plans_name_their_ids_and_prices() {
		assert_eq!(Plan::Plus.id(), "openbudget_plus_monthly");
		assert_eq!(Plan::Private.id(), "openbudget_private_monthly");
		assert_eq!(Plan::Plus.monthly_price_usd_cents(), 2000);
		assert_eq!(Plan::Private.monthly_price_usd_cents(), 3000);
	}

	#[test]
	fn an_offer_reads_the_server_shape() {
		let offer: Offer = serde_json::from_value(serde_json::json!({
			"plans": [
				{"planId": PLUS_PLAN_ID, "priceMinor": 2000, "currencyCode": "USD",
				 "interval": "month", "includedGuideUsageMinor": 500, "includesPrivacy": false,
				 "card": true, "usdc": false, "storeProducts": ["ob_plus"]},
				{"planId": "openbudget_gold", "priceMinor": 9900, "currencyCode": "USD",
				 "interval": "month"}
			],
			"store": {"appleApiKey": "appl_x", "googleApiKey": null}
		}))
		.unwrap();
		let plus = offer.plan(Plan::Plus).unwrap();
		assert_eq!(plus.price_minor, 2000);
		assert!(plus.card && !plus.usdc);
		assert_eq!(plus.store_products, ["ob_plus"]);
		assert!(offer.plan(Plan::Private).is_none());
		// A plan added on the server later reads, and offers nothing it lacks.
		assert_eq!(offer.plans[1].plan(), None);
		assert!(!offer.plans[1].card);
		assert_eq!(offer.store.apple_api_key.as_deref(), Some("appl_x"));
		assert_eq!(offer.store.google_api_key, None);
	}
}
