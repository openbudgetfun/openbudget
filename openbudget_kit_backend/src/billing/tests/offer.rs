//! `billing/getOffer`: the plan page offers only what the server can take
//! and record.

use super::*;

const PRODUCTS: &str = "ob_plus_monthly=openbudget_plus_monthly,ob_private_monthly=openbudget_private_monthly";

fn plan<'a>(body: &'a Value, plan_id: &str) -> &'a Value {
	body["plans"]
		.as_array()
		.unwrap()
		.iter()
		.find(|plan| plan["planId"] == plan_id)
		.unwrap_or_else(|| panic!("{plan_id} is offered"))
}

#[tokio::test]
async fn the_offer_needs_a_session() {
	let state = state().await;
	let (status, body) = rpc(&state, "getOffer", None, json!({})).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	assert_eq!(body["code"], "AuthenticationRequiredException");
}

#[tokio::test]
async fn an_unconfigured_server_offers_prices_but_no_way_to_pay() {
	let state = state().await;
	let (_, token) = signed_in(&state, "offer-empty").await;
	let (status, body) = rpc(&state, "getOffer", Some(&token), json!({})).await;
	assert_eq!(status, StatusCode::OK);
	let plus = plan(&body, PLUS_PLAN_ID);
	assert_eq!(plus["priceMinor"], 2000);
	assert_eq!(plus["currencyCode"], "USD");
	assert_eq!(plus["interval"], "month");
	assert_eq!(plus["includedGuideUsageMinor"], 500);
	assert_eq!(plus["includesPrivacy"], false);
	let private = plan(&body, PRIVATE_PLAN_ID);
	assert_eq!(private["priceMinor"], 3000);
	assert_eq!(private["includesPrivacy"], true);
	for plan in [plus, private] {
		assert_eq!(plan["card"], false);
		assert_eq!(plan["usdc"], false);
		assert_eq!(plan["storeProducts"], json!([]));
	}
	assert_eq!(body["store"], json!({"appleApiKey": null, "googleApiKey": null}));
}

#[tokio::test]
async fn card_is_offered_per_plan_only_with_every_setting_checkout_needs() {
	// Without the webhook secret a payment could be taken and never recorded.
	let no_webhook = state_with(&[
		(settings::STRIPE_SECRET_KEY, "sk_test"),
		(settings::STRIPE_PRICE_ID, "price_plus"),
		(settings::STRIPE_PRIVATE_PRICE_ID, "price_private"),
	])
	.await;
	let (_, token) = signed_in(&no_webhook, "offer-card-partial").await;
	let (_, body) = rpc(&no_webhook, "getOffer", Some(&token), json!({})).await;
	assert_eq!(plan(&body, PLUS_PLAN_ID)["card"], false);

	let plus_only = state_with(&[
		(settings::STRIPE_SECRET_KEY, "sk_test"),
		(settings::STRIPE_WEBHOOK_SECRET, "whsec_test"),
		(settings::STRIPE_PRICE_ID, "price_plus"),
	])
	.await;
	let (_, token) = signed_in(&plus_only, "offer-card").await;
	let (_, body) = rpc(&plus_only, "getOffer", Some(&token), json!({})).await;
	assert_eq!(plan(&body, PLUS_PLAN_ID)["card"], true);
	assert_eq!(plan(&body, PRIVATE_PLAN_ID)["card"], false);

	// A plain-HTTP Stripe API off this machine is refused by checkout too.
	let insecure = state_with(&[
		(settings::STRIPE_SECRET_KEY, "sk_test"),
		(settings::STRIPE_WEBHOOK_SECRET, "whsec_test"),
		(settings::STRIPE_PRICE_ID, "price_plus"),
		(settings::STRIPE_API_URL, "http://stripe.example.test"),
	])
	.await;
	let (_, token) = signed_in(&insecure, "offer-card-insecure").await;
	let (_, body) = rpc(&insecure, "getOffer", Some(&token), json!({})).await;
	assert_eq!(plan(&body, PLUS_PLAN_ID)["card"], false);
}

#[tokio::test]
async fn store_products_and_keys_are_offered_only_when_the_webhook_records_them() {
	// Keys without the webhook: a purchase would never reach the account.
	let keys_only = state_with(&[
		(crate::billing::offer::REVENUECAT_APPLE_API_KEY, "appl_public"),
		(crate::billing::offer::REVENUECAT_GOOGLE_API_KEY, "goog_public"),
		(settings::REVENUECAT_PRODUCT_PLANS, PRODUCTS),
	])
	.await;
	let (_, token) = signed_in(&keys_only, "offer-store-partial").await;
	let (_, body) = rpc(&keys_only, "getOffer", Some(&token), json!({})).await;
	assert_eq!(body["store"], json!({"appleApiKey": null, "googleApiKey": null}));
	assert_eq!(plan(&body, PLUS_PLAN_ID)["storeProducts"], json!([]));

	let configured = state_with(&[
		(crate::billing::offer::REVENUECAT_APPLE_API_KEY, "appl_public"),
		(crate::billing::offer::REVENUECAT_GOOGLE_API_KEY, " "),
		(settings::REVENUECAT_PRODUCT_PLANS, PRODUCTS),
		(settings::REVENUECAT_WEBHOOK_AUTHORIZATION, "Bearer secret-webhook"),
	])
	.await;
	let (_, token) = signed_in(&configured, "offer-store").await;
	let (_, body) = rpc(&configured, "getOffer", Some(&token), json!({})).await;
	assert_eq!(
		body["store"],
		json!({"appleApiKey": "appl_public", "googleApiKey": null})
	);
	assert_eq!(plan(&body, PLUS_PLAN_ID)["storeProducts"], json!(["ob_plus_monthly"]));
	assert_eq!(
		plan(&body, PRIVATE_PLAN_ID)["storeProducts"],
		json!(["ob_private_monthly"])
	);
	// The webhook's own secret is never part of the answer.
	assert!(!body.to_string().contains("secret-webhook"));
}

#[tokio::test]
async fn usdc_is_offered_for_plus_only_when_the_whole_solana_rail_is_configured() {
	let partial = state_with(&[
		(settings::SOLANA_SUBSCRIPTION_PLAN_ADDRESS, PLAN_ADDRESS),
		(settings::SOLANA_USDC_MINT, USDC_MINT),
	])
	.await;
	let (_, token) = signed_in(&partial, "offer-usdc-partial").await;
	let (_, body) = rpc(&partial, "getOffer", Some(&token), json!({})).await;
	assert_eq!(plan(&body, PLUS_PLAN_ID)["usdc"], false);

	let configured = solana_state("https://rpc.example.test").await;
	let (_, token) = signed_in(&configured, "offer-usdc").await;
	let (_, body) = rpc(&configured, "getOffer", Some(&token), json!({})).await;
	assert_eq!(plan(&body, PLUS_PLAN_ID)["usdc"], true);
	assert_eq!(plan(&body, PRIVATE_PLAN_ID)["usdc"], false);
	assert!(!body.to_string().contains(&collector_secret()));
}
