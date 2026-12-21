//! What this server can sell, read by the app's plan page.
//!
//! The page shows a plan's price and a way to pay only when this answer says
//! the server can take that payment and record it. Every flag here follows
//! the same settings the rail itself refuses without, so the page never
//! offers a button that would end in `BillingRailUnavailableException`.
//!
//! The store keys are RevenueCat's public app keys: they are made to ship
//! inside an app and identify the app, not the account. The secret webhook
//! authorization never leaves the server.

use serde::Serialize;

use super::plan;
use super::revenuecat::RevenueCatConfig;
use super::settings;
use crate::BackendState;

/// RevenueCat's public app key for the App Store app. Public: it ships in
/// the iOS app. Without it iOS offers no store purchase.
pub const REVENUECAT_APPLE_API_KEY: &str = "REVENUECAT_APPLE_API_KEY";

/// RevenueCat's public app key for the Google Play app. Public: it ships in
/// the Android app. Without it Android offers no store purchase.
pub const REVENUECAT_GOOGLE_API_KEY: &str = "REVENUECAT_GOOGLE_API_KEY";

/// One plan and every way this server can take payment for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanOffer {
	pub plan_id: &'static str,
	/// The price in minor units of `currency_code`, every `interval`.
	pub price_minor: i64,
	pub currency_code: &'static str,
	pub interval: &'static str,
	/// Money guide usage included each period, in minor units of
	/// `currency_code`.
	pub included_guide_usage_minor: i64,
	pub includes_privacy: bool,
	/// Card checkout through Stripe can be started and recorded.
	pub card: bool,
	/// The Solana USDC subscription can be confirmed and collected.
	pub usdc: bool,
	/// Store product ids that grant this plan, in the order configured. Empty
	/// when store purchases would not be recorded.
	pub store_products: Vec<String>,
}

/// The public keys an app needs to open its store's purchase sheet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreKeys {
	pub apple_api_key: Option<String>,
	pub google_api_key: Option<String>,
}

/// Every plan and the store keys.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
	pub plans: Vec<PlanOffer>,
	pub store: StoreKeys,
}

fn present(state: &BackendState, name: &str) -> bool {
	state.secret(name).is_some_and(|value| !value.trim().is_empty())
}

/// Whether a card checkout for `plan_id` would reach Stripe and be recorded:
/// the same settings `createStripeCheckoutForPlan` refuses without.
fn card(state: &BackendState, plan_id: &str) -> bool {
	let price = if plan_id == plan::PRIVATE_PLAN_ID {
		settings::STRIPE_PRIVATE_PRICE_ID
	} else {
		settings::STRIPE_PRICE_ID
	};
	present(state, settings::STRIPE_SECRET_KEY)
		&& present(state, settings::STRIPE_WEBHOOK_SECRET)
		&& present(state, price)
		&& super::stripe_client(state).is_ok()
}

/// The store products that grant `plan_id`, when the RevenueCat webhook
/// would record their purchases.
fn store_products(config: Option<&RevenueCatConfig>, plan_id: &str) -> Vec<String> {
	config
		.map(|config| {
			config
				.product_plans
				.iter()
				.filter(|(_, plan)| *plan == plan_id)
				.map(|(product, _)| product.clone())
				.collect()
		})
		.unwrap_or_default()
}

fn key(state: &BackendState, name: &str) -> Option<String> {
	state
		.secret(name)
		.map(|value| value.trim().to_owned())
		.filter(|value| !value.is_empty())
}

/// What this server can sell now.
#[must_use]
pub fn offer(state: &BackendState) -> Offer {
	let store = present(state, settings::REVENUECAT_WEBHOOK_AUTHORIZATION)
		.then(|| {
			RevenueCatConfig::from_settings(
				state.secret(settings::REVENUECAT_PRODUCT_PLANS).as_deref(),
				state.secret(settings::REVENUECAT_ALLOW_SANDBOX).as_deref(),
			)
		})
		.flatten();
	// The Solana plan on chain sells Plus only.
	let usdc = super::solana::plan_view(state).is_ok();
	let included = plan::INCLUDED_AGENT_USAGE_MICRO_USD / 10_000;
	let plans = [
		(plan::PLUS_PLAN_ID, plan::PLUS_MONTHLY_PRICE_USD_CENTS, usdc),
		(plan::PRIVATE_PLAN_ID, plan::PRIVATE_MONTHLY_PRICE_USD_CENTS, false),
	]
	.into_iter()
	.map(|(plan_id, price_minor, usdc)| PlanOffer {
		plan_id,
		price_minor,
		currency_code: "USD",
		interval: "month",
		included_guide_usage_minor: included,
		includes_privacy: plan::plan_includes_privacy(Some(plan_id)),
		card: card(state, plan_id),
		usdc,
		store_products: store_products(store.as_ref(), plan_id),
	})
	.collect();
	let has_store = store.is_some();
	Offer {
		plans,
		store: StoreKeys {
			apple_api_key: has_store
				.then(|| key(state, REVENUECAT_APPLE_API_KEY))
				.flatten(),
			google_api_key: has_store
				.then(|| key(state, REVENUECAT_GOOGLE_API_KEY))
				.flatten(),
		},
	}
}
