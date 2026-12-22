//! The plan page against a stub server and a stub store: what the server
//! sells and how each platform may pay for it, card checkout and its return,
//! the phone stores, paying and cancelling with a Solana wallet, and every
//! state a held plan can be in.

use leptoskit_testing::Finder;
use leptoskit_testing::WidgetTester;
use openbudget_plugin_purchases::Customer;
use openbudget_plugin_purchases::Error as StoreError;
use openbudget_plugin_purchases::Outcome;
use openbudget_plugin_purchases::Product;
use openbudget_plugin_purchases::Purchase;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::plans::Platform;
use crate::components::plans::Stub;
use crate::components::plans::TEST_CALLBACK;
use crate::components::plans::TEST_PLATFORM;
use crate::components::plans::TEST_STORE;
use crate::components::plans::wallet::fake::ADDRESS;
use crate::components::plans::wallet::fake::Fake;
use crate::components::plans::wallet::fake::TEST_WALLETS;
use crate::routes::More;
use crate::routes::Plans;
use crate::test_api::*;

mod native_admission;

const PAGE: &str = "https://app.openbudget.test/budgets/home/more/plans";
const PLUS: &str = "openbudget_plus_monthly";
const PRIVATE: &str = "openbudget_private_monthly";

fn household() -> Value {
	json!({
		"id": "home", "name": "Household", "ownerId": "test-user", "kind": "individual",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

fn entitlement(source: &str, status: &str, plan: &str) -> Value {
	json!({
		"id": "e-1", "userId": "test-user", "source": source, "externalId": "sub_1",
		"status": status, "planId": plan,
		"currentPeriodStart": "2026-12-20T00:00:00.000Z",
		"currentPeriodEnd": "2027-01-20T00:00:00.000Z",
		"createdAt": "2026-12-20T00:00:00.000Z", "updatedAt": "2026-12-20T00:00:00.000Z"
	})
}

/// How a test server is set up to take payment.
#[derive(Clone, Copy, Default)]
struct Rails {
	card: bool,
	usdc: bool,
	store: bool,
}

const EVERY_RAIL: Rails = Rails {
	card: true,
	usdc: true,
	store: true,
};

fn plan_offer(plan_id: &str, price_minor: i64, rails: Rails, product: &str) -> Value {
	json!({
		"planId": plan_id, "priceMinor": price_minor, "currencyCode": "USD",
		"interval": "month", "includedGuideUsageMinor": 500,
		"includesPrivacy": plan_id == PRIVATE,
		"card": rails.card, "usdc": rails.usdc && plan_id == PLUS,
		"storeProducts": if rails.store { json!([product]) } else { json!([]) },
	})
}

fn offer(rails: Rails) -> Value {
	json!({
		"plans": [
			plan_offer(PLUS, 2000, rails, "ob_plus_monthly"),
			plan_offer(PRIVATE, 3000, rails, "ob_private_monthly"),
		],
		"store": if rails.store {
			json!({"appleApiKey": "appl_public", "googleApiKey": "goog_public"})
		} else {
			json!({})
		},
	})
}

fn privacy(available: bool) -> Value {
	json!({
		"available": available, "entitled": false, "enabled": false, "models": [],
		"maxOutputTokens": 0, "relayPath": "/private-ai"
	})
}

fn product(id: &str, price_micros: i64, currency_code: &str) -> Product {
	Product {
		id: id.into(),
		price_micros,
		currency_code: currency_code.into(),
		price_text: String::new(),
		period: Some("P1M".into()),
	}
}

/// A store account that may pay, selling both plans in pounds.
fn store() -> Stub {
	Stub {
		products: vec![
			product("ob_plus_monthly", 19_990_000, "GBP"),
			product("ob_private_monthly:monthly", 29_990_000, "GBP"),
		],
		..Stub::default()
	}
}

fn store_calls() -> Vec<String> {
	TEST_STORE.with_borrow(|store| store.as_ref().map(|store| store.calls.clone()).unwrap_or_default())
}

/// The next request that is not the budget's own read, which is answered.
async fn next(api: &mut Fixture) -> Request {
	loop {
		let request = api.next().await;
		if request.path == "entity/get" {
			request.reply(household());
			continue;
		}
		return request;
	}
}

async fn expect(api: &mut Fixture, path: &str, body: Value) -> Request {
	let request = next(api).await;
	assert_eq!(request.path, path);
	assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
	assert_eq!(request.body, body, "body of {path}");
	request
}

/// Opens the plan page on this platform, coming back from checkout when
/// `checkout` says so, and answers its plan read.
async fn opened_with(
	api: &mut Fixture,
	platform: Platform,
	checkout: Option<&str>,
	held: Value,
) -> WidgetTester {
	TEST_PLATFORM.set(platform);
	let (mut tester, _) = mount(
		api.session.clone(),
		Plans {
			entity_id: "home".into(),
			checkout: checkout.map(str::to_owned),
		},
	);
	resize(&mut tester, 390.0, 3200.0);
	expect(api, "billing/getEntitlement", json!({})).await.reply(held);
	tester
}

/// Opens the page without a plan and answers what the server sells.
async fn offered(api: &mut Fixture, platform: Platform, rails: Rails, private: bool) -> WidgetTester {
	let tester = opened_with(api, platform, None, Value::Null).await;
	answer_offer(api, rails, private).await;
	tester
}

async fn answer_offer(api: &mut Fixture, rails: Rails, private: bool) {
	expect(api, "billing/getOffer", json!({})).await.reply(offer(rails));
	expect(api, "privateAi/status", json!({}))
		.await
		.reply(privacy(private));
}

async fn opened(api: &mut Fixture, platform: Platform, held: Value) -> WidgetTester {
	opened_with(api, platform, None, held).await
}

/// Waits for the browser to be asked to open a page, and returns the pages.
async fn opened_pages(tester: &mut WidgetTester) -> Vec<String> {
	tokio::time::timeout(WAIT, async {
		while crate::receipt_entry::TEST_OPENED
			.with_borrow(|opened| opened.as_ref().is_none_or(Vec::is_empty))
		{
			tester.pump();
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("a page should open");
	crate::receipt_entry::TEST_OPENED.take().unwrap()
}

fn off(tester: &WidgetTester, name: &str) {
	let control = tester.find(&button(name)).unwrap();
	assert_eq!(control.props.enabled, Some(false), "{name} should be off");
}

fn on(tester: &WidgetTester, name: &str) {
	let control = tester.find(&button(name)).unwrap();
	assert_ne!(control.props.enabled, Some(false), "{name} should be on");
}

/// More's plan section opens the page, which reads the plan.
#[tokio::test]
async fn more_opens_the_plan_page() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(
				api.session.clone(),
				More {
					entity_id: "home".into(),
				},
			);
			resize(&mut tester, 390.0, 3200.0);
			wait_for(&mut tester, "Your plan").await;
			press(&mut tester, &button("OpenBudget Plus")).await;
			expect(&mut api, "billing/getEntitlement", json!({}))
				.await
				.reply(Value::Null);
			answer_offer(&mut api, Rails::default(), false).await;
			wait_for(&mut tester, "Get more from every envelope").await;
			assert_eq!(navigation.current(), Plans::new("home").into());
			press(&mut tester, &button("Back to More")).await;
			wait_gone(&mut tester, &Finder::text("Get more from every envelope")).await;
		})
		.await;
}

/// The web shows the server's prices and benefits, and both plans when
/// privacy mode is available. Choosing Private checks out that plan, and
/// checkout comes back to this page.
#[tokio::test]
async fn the_web_sells_the_servers_plans_and_checks_out_the_chosen_one() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, EVERY_RAIL, true).await;
			wait_for(&mut tester, "$20.00 a month").await;
			tester
				.find(&Finder::text("$5.00 of Money Guide usage included every month"))
				.unwrap();
			tester
				.find(&Finder::text(
					"Ask about your money, with $5.00 of usage included each month.",
				))
				.unwrap();
			tester.find(&Finder::text("Billed in USD.")).unwrap();
			absent(&tester, &Finder::text("Privacy mode, with Private"));
			on(&tester, "Pay with card");
			// This browser has no wallet.
			off(&tester, "Pay with USDC");
			crate::components::calm::assert_disabled_controls_say_why(&tester);

			press(&mut tester, &button("Private")).await;
			wait_for(&mut tester, "$30.00 a month").await;
			tester
				.find(&Finder::text("Privacy mode, with Private"))
				.unwrap();

			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(&mut tester, &button("Pay with card")).await;
			expect(
				&mut api,
				"billing/createStripeCheckoutForPlan",
				json!({
					"planId": PRIVATE,
					"successUrl": format!("{PAGE}?checkout=success"),
					"cancelUrl": format!("{PAGE}?checkout=cancelled"),
				}),
			)
			.await
			.reply(json!("https://checkout.stripe.test/c/1"));
			assert_eq!(
				opened_pages(&mut tester).await,
				["https://checkout.stripe.test/c/1"]
			);
			api.quiet().await;
		})
		.await;
}

/// Private is not sold until the server reports privacy mode available.
#[tokio::test]
async fn private_waits_for_privacy_mode() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, EVERY_RAIL, false).await;
			wait_for(&mut tester, "$20.00 a month").await;
			press(&mut tester, &button("Private")).await;
			wait_for(
				&mut tester,
				"Privacy mode isn't available on this server yet, so Private can't be bought here \
				 yet.",
			)
			.await;
			off(&tester, "Pay with card");
			crate::components::calm::assert_disabled_controls_say_why(&tester);
			api.quiet().await;
		})
		.await;
}

/// A server with no way to take payment says so, and nothing can be pressed
/// to buy.
#[tokio::test]
async fn a_server_without_payments_sells_nothing() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, Rails::default(), true).await;
			wait_for(&mut tester, "Purchases are not available on this server.").await;
			tester.find(&Finder::text("$20.00 a month")).unwrap();
			tester.find(&Finder::text("Not on sale here yet")).unwrap();
			absent(&tester, &button("Pay with card"));
			absent(&tester, &button("Pay with USDC"));
			absent(&tester, &button("I've paid, refresh"));
			// The one line above says why; each button doesn't repeat it.
			absent(&tester, &Finder::text("Paying by card is not set up on this server."));
			crate::components::calm::assert_disabled_controls_say_why(&tester);
			api.quiet().await;
		})
		.await;
}

/// A failed read of the offer sells nothing and offers a retry.
#[tokio::test]
async fn a_failed_offer_sells_nothing_until_it_answers() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened(&mut api, Platform::Web, Value::Null).await;
			next(&mut api).await.fail(500, json!({}));
			wait_for(
				&mut tester,
				"Could not check how this server takes payment. Nothing can be bought until it \
				 answers.",
			)
			.await;
			absent(&tester, &button("Pay with card"));
			press(&mut tester, &button("Retry")).await;
			answer_offer(&mut api, EVERY_RAIL, false).await;
			wait_enabled(&mut tester, &button("Pay with card")).await;
			api.quiet().await;
		})
		.await;
}

/// A rail the server turns down at checkout says so, and nothing opens.
#[tokio::test]
async fn a_rail_the_server_cannot_use_says_so() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, EVERY_RAIL, false).await;
			wait_for(&mut tester, "$20.00 a month").await;

			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(&mut tester, &button("Pay with card")).await;
			next(&mut api).await.fail(
				503,
				json!({
					"code": "BillingRailUnavailableException",
					"message": "STRIPE_SECRET_KEY is not configured"
				}),
			);
			wait_for(&mut tester, "That payment method is not available right now.").await;
			absent(&tester, &Finder::text("STRIPE_SECRET_KEY is not configured"));
			assert_eq!(
				crate::receipt_entry::TEST_OPENED.take().unwrap(),
				Vec::<String>::new()
			);
			// The step is over, so the card button can be pressed again.
			wait_enabled(&mut tester, &button("Pay with card")).await;
			api.quiet().await;
		})
		.await;
}

const NO_WALLET: &str = "No Solana wallet was found in this browser. On a phone, open OpenBudget in \
                         your wallet app's browser.";

fn solana_plan() -> Value {
	json!({
		"chain": "solana:mainnet",
		"planAddress": "P1an", "programAddress": "Pr0gram", "usdcMint": "Mint",
		"amountBaseUnits": 20_000_000, "periodSeconds": 2_592_000
	})
}

fn wallet_step(status: &str, transaction: Option<&str>) -> Value {
	json!({"status": status, "subscriberAddress": ADDRESS, "transactionBase64": transaction})
}

/// Answers the wallet steps up to the plan being recorded.
async fn answer_subscribing(api: &mut Fixture) {
	expect(api, "billing/getSolanaPlan", json!({})).await.reply(solana_plan());
	expect(api, "billing/prepareSolanaSubscription", json!({"subscriberAddress": ADDRESS}))
		.await
		.reply(wallet_step("approve", Some("dHg=")));
	expect(api, "billing/submitSolanaTransaction", json!({"transactionBase64": "signed-dHg="}))
		.await
		.reply(Value::Null);
	expect(api, "billing/solanaSubscriptionChallenge", json!({"subscriberAddress": ADDRESS}))
		.await
		.reply(json!("message"));
	expect(
		api,
		"billing/confirmSolanaSubscription",
		json!({"subscriberAddress": ADDRESS, "message": "message", "signatureBase58": "5ignature"}),
	)
	.await
	.reply(entitlement("solana", "active", PLUS));
	expect(api, "billing/getEntitlement", json!({}))
		.await
		.reply(entitlement("solana", "active", PLUS));
}

/// Without a wallet the button stays off and says what would help. With one,
/// it says what the wallet will ask.
#[tokio::test]
async fn paying_with_usdc_needs_a_wallet() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, EVERY_RAIL, false).await;
			wait_for(&mut tester, NO_WALLET).await;
			off(&tester, "Pay with USDC");
			crate::components::calm::assert_disabled_controls_say_why(&tester);
			drop(tester);

			TEST_WALLETS.set(vec![Fake::default()]);
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, EVERY_RAIL, false).await;
			wait_for(
				&mut tester,
				"Your wallet asks twice: to approve the plan, then to prove it's yours. It may \
				 show the approval as unlimited, but the plan only lets OpenBudget take $20.00 in \
				 USDC every 30 days, starting now.",
			)
			.await;
			on(&tester, "Pay with USDC");
			absent(&tester, &Finder::text("Which wallet?"));
			assert_accessible(&tester, "plans with a wallet");
			api.quiet().await;
		})
		.await;
}

/// The only wallet in the browser is used straight away, and the page shows
/// the plan it paid for.
#[tokio::test]
async fn a_wallet_pays_for_the_plan() {
	LocalSet::new()
		.run_until(async {
			let wallet = Fake::default();
			TEST_WALLETS.set(vec![wallet.clone()]);
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, EVERY_RAIL, false).await;
			wait_enabled(&mut tester, &button("Pay with USDC")).await;
			press(&mut tester, &button("Pay with USDC")).await;
			wait_for(&mut tester, "Waiting for your wallet…").await;
			answer_subscribing(&mut api).await;
			wait_for(&mut tester, "Your plan is active.").await;
			tester.find(&Finder::text("Your OpenBudget Plus plan")).unwrap();
			tester.find(&Finder::text("Paid with Solana")).unwrap();
			assert_eq!(
				*wallet.asked.borrow(),
				["connect solana:mainnet", "approve dHg=", "sign message"]
			);
			api.quiet().await;
		})
		.await;
}

/// With several wallets the person chooses, and only that one is opened.
#[tokio::test]
async fn several_wallets_are_offered_by_name() {
	LocalSet::new()
		.run_until(async {
			let (first, second) = (Fake::called("Phantom"), Fake::called("Solflare"));
			TEST_WALLETS.set(vec![first.clone(), second.clone()]);
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, EVERY_RAIL, false).await;
			wait_enabled(&mut tester, &button("Pay with USDC")).await;
			press(&mut tester, &button("Pay with USDC")).await;
			wait_for(&mut tester, "Which wallet?").await;
			on(&tester, "Phantom");
			assert_accessible(&tester, "choosing a wallet");
			api.quiet().await;
			press(&mut tester, &button("Solflare")).await;
			answer_subscribing(&mut api).await;
			wait_for(&mut tester, "Your plan is active.").await;
			assert!(first.asked.borrow().is_empty());
			assert_eq!(second.asked.borrow().len(), 3);
			absent(&tester, &Finder::text("Which wallet?"));
			api.quiet().await;
		})
		.await;
}

/// A wallet that cannot pay is told what is missing, in words a person can
/// act on, and can try again.
#[tokio::test]
async fn a_wallet_that_cannot_pay_says_what_is_missing() {
	LocalSet::new()
		.run_until(async {
			TEST_WALLETS.set(vec![Fake::default()]);
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, EVERY_RAIL, false).await;
			for (status, said) in [
				(
					"needsUsdc",
					"That wallet doesn't hold enough USDC on Solana for the first month. Add some, \
					 then try again.",
				),
				(
					"needsSol",
					"That wallet needs about 0.005 SOL for Solana's deposits and fee. Add some, \
					 then try again.",
				),
				(
					"reset",
					"That wallet reset an earlier OpenBudget subscription, which has to be \
					 cancelled and end first. Try another wallet.",
				),
			] {
				wait_enabled(&mut tester, &button("Pay with USDC")).await;
				press(&mut tester, &button("Pay with USDC")).await;
				expect(&mut api, "billing/getSolanaPlan", json!({})).await.reply(solana_plan());
				next(&mut api).await.reply(wallet_step(status, None));
				wait_for(&mut tester, said).await;
			}
			wait_enabled(&mut tester, &button("Pay with USDC")).await;
			press(&mut tester, &button("Pay with USDC")).await;
			expect(&mut api, "billing/getSolanaPlan", json!({})).await.reply(solana_plan());
			next(&mut api).await.fail(
				403,
				json!({"code": "ForbiddenException", "message": "No."}),
			);
			wait_for(
				&mut tester,
				"That wallet already pays for another OpenBudget account. Try another wallet.",
			)
			.await;
			api.quiet().await;
		})
		.await;
}

/// A wallet plan is cancelled here, stays until its paid month ends, and can
/// be kept before then.
#[tokio::test]
async fn a_wallet_plan_is_cancelled_and_kept_from_the_page() {
	LocalSet::new()
		.run_until(async {
			TEST_WALLETS.set(vec![Fake::default()]);
			let mut api = Fixture::new().await;
			let mut tester = opened(&mut api, Platform::Web, entitlement("solana", "active", PLUS)).await;
			wait_for(
				&mut tester,
				"Cancel here with the wallet that pays, or in that wallet's own app. The plan \
				 stays until the date above.",
			)
			.await;
			press(&mut tester, &button("Cancel plan")).await;
			expect(&mut api, "billing/getSolanaPlan", json!({})).await.reply(solana_plan());
			expect(&mut api, "billing/prepareSolanaCancellation", json!({}))
				.await
				.reply(wallet_step("approve", Some("Y2FuY2Vs")));
			expect(
				&mut api,
				"billing/submitSolanaTransaction",
				json!({"transactionBase64": "signed-Y2FuY2Vs"}),
			)
			.await
			.reply(Value::Null);
			expect(&mut api, "billing/confirmSolanaCancellation", json!({}))
				.await
				.reply(entitlement("solana", "canceled", PLUS));
			expect(&mut api, "billing/getEntitlement", json!({}))
				.await
				.reply(entitlement("solana", "canceled", PLUS));
			wait_for(
				&mut tester,
				"Cancelled. Nothing more is charged, and the plan stays until the date below.",
			)
			.await;
			tester.find(&Finder::text("Ends on 20 January 2027")).unwrap();
			absent(&tester, &button("Cancel plan"));
			assert_accessible(&tester, "a cancelled wallet plan");

			press(&mut tester, &button("Keep the plan")).await;
			answer_subscribing(&mut api).await;
			wait_for(&mut tester, "Your plan is active.").await;
			tester.find(&Finder::text("Renews on 20 January 2027")).unwrap();
			api.quiet().await;
		})
		.await;
}

/// Cancelling with a wallet that does not pay names the one that does.
#[tokio::test]
async fn another_wallet_cannot_cancel_the_plan() {
	LocalSet::new()
		.run_until(async {
			TEST_WALLETS.set(vec![Fake::default()]);
			let mut api = Fixture::new().await;
			let mut tester = opened(&mut api, Platform::Web, entitlement("solana", "active", PLUS)).await;
			wait_enabled(&mut tester, &button("Cancel plan")).await;
			press(&mut tester, &button("Cancel plan")).await;
			expect(&mut api, "billing/getSolanaPlan", json!({})).await.reply(solana_plan());
			let mut step = wallet_step("approve", Some("Y2FuY2Vs"));
			step["subscriberAddress"] = json!("PayerAddress");
			next(&mut api).await.reply(step);
			wait_for(
				&mut tester,
				"Another wallet pays for this plan. Switch to PayerAddress, then try again.",
			)
			.await;
			api.quiet().await;
		})
		.await;
}

/// Coming back paid reads the plan again until it arrives.
#[tokio::test]
async fn a_paid_checkout_return_waits_for_the_plan() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened_with(&mut api, Platform::Web, Some("success"), Value::Null).await;
			answer_offer(&mut api, EVERY_RAIL, false).await;
			wait_for(&mut tester, "Payment received. Checking your plan…").await;
			expect(&mut api, "billing/getEntitlement", json!({}))
				.await
				.reply(Value::Null);
			expect(&mut api, "billing/getEntitlement", json!({}))
				.await
				.reply(entitlement("stripe", "active", PLUS));
			wait_for(&mut tester, "Your plan is active.").await;
			tester.find(&Finder::text("Your OpenBudget Plus plan")).unwrap();
			api.quiet().await;
		})
		.await;
}

/// A plan that has not arrived after a few reads says so and stops reading.
#[tokio::test]
async fn a_paid_checkout_return_stops_waiting_and_says_so() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened_with(&mut api, Platform::Web, Some("success"), Value::Null).await;
			answer_offer(&mut api, EVERY_RAIL, false).await;
			for _ in 0..5 {
				expect(&mut api, "billing/getEntitlement", json!({}))
					.await
					.reply(Value::Null);
			}
			wait_for(
				&mut tester,
				"Your plan hasn't arrived yet. The payment can take a minute to reach it; use I've \
				 paid, refresh.",
			)
			.await;
			api.quiet().await;
		})
		.await;
}

/// A cancelled checkout says nothing was charged and reads nothing more; a
/// word the page does not know is ignored.
#[tokio::test]
async fn a_cancelled_checkout_says_nothing_was_charged() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester =
				opened_with(&mut api, Platform::Web, Some("cancelled"), Value::Null).await;
			answer_offer(&mut api, EVERY_RAIL, false).await;
			wait_for(&mut tester, "Checkout cancelled. Nothing was charged.").await;
			api.quiet().await;
			drop(tester);

			let mut api = Fixture::new().await;
			let mut tester = opened_with(&mut api, Platform::Web, Some("paid"), Value::Null).await;
			answer_offer(&mut api, EVERY_RAIL, false).await;
			wait_for(&mut tester, "$20.00 a month").await;
			absent(&tester, &Finder::test_id("plan-notice"));
			api.quiet().await;
		})
		.await;
}

/// A desktop app offers a card and, after checkout in the browser, reads
/// the plan again when asked.
#[tokio::test]
async fn a_desktop_app_offers_a_card_and_refreshes_after_paying() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Desktop, EVERY_RAIL, false).await;
			wait_for(&mut tester, "$20.00 a month").await;
			on(&tester, "Pay with card");
			absent(&tester, &button("Pay with USDC"));

			press(&mut tester, &button("I've paid, refresh")).await;
			expect(&mut api, "billing/getEntitlement", json!({}))
				.await
				.reply(entitlement("stripe", "active", PLUS));
			wait_for(&mut tester, "Your OpenBudget Plus plan").await;
			absent(&tester, &button("Pay with card"));
			api.quiet().await;
		})
		.await;
}

/// A phone offers only its own store, priced by the store, for the signed-in
/// account; never a card, USDC or a link out to them.
#[tokio::test]
async fn a_phone_offers_only_its_store_at_the_stores_price() {
	LocalSet::new()
		.run_until(async {
			TEST_STORE.set(Some(store()));
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Ios, EVERY_RAIL, true).await;
			wait_for(&mut tester, "£19.99 a month").await;
			assert_eq!(
				store_calls(),
				[
					"configure appl_public test-user",
					"peek",
					"status",
					"products ob_plus_monthly,ob_private_monthly"
				]
			);
			on(&tester, "Subscribe in the App Store");
			absent(&tester, &button("Pay with card"));
			absent(&tester, &button("Pay with USDC"));
			absent(&tester, &button("Subscribe on Google Play"));
			absent(&tester, &button("I've paid, refresh"));
			absent(&tester, &Finder::text("Billed in USD."));
			tester
				.find(&Finder::text("Charged by App Store in your store account's currency."))
				.unwrap();
			// Google Play's base plan form still matches its product.
			press(&mut tester, &button("Private")).await;
			wait_for(&mut tester, "£29.99 a month").await;
			api.quiet().await;
		})
		.await;
}

/// Android uses its own key and button.
#[tokio::test]
async fn android_uses_google_play() {
	LocalSet::new()
		.run_until(async {
			TEST_STORE.set(Some(store()));
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Android, EVERY_RAIL, false).await;
			wait_enabled(&mut tester, &button("Subscribe on Google Play")).await;
			assert_eq!(store_calls()[0], "configure goog_public test-user");
			absent(&tester, &button("Subscribe in the App Store"));
			api.quiet().await;
		})
		.await;
}

/// A server that would not record a store purchase, a build without the
/// store and an account that may not pay each keep the button off and say
/// why.
#[tokio::test]
async fn a_store_that_cannot_sell_says_why() {
	LocalSet::new()
		.run_until(async {
			TEST_STORE.set(Some(store()));
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Ios, Rails::default(), false).await;
			wait_for(&mut tester, "Store purchases are not set up on this server.").await;
			off(&tester, "Subscribe in the App Store");
			absent(&tester, &button("Restore purchases"));
			assert!(store_calls().is_empty(), "the store is not started");
			crate::components::calm::assert_disabled_controls_say_why(&tester);
			drop(tester);

			TEST_STORE.set(None);
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Ios, EVERY_RAIL, false).await;
			wait_for(&mut tester, "Store purchases are not set up on this server.").await;
			off(&tester, "Subscribe in the App Store");
			press(&mut tester, &button("Check plan status")).await;
			expect(&mut api, "billing/getEntitlement", json!({}))
				.await
				.reply(entitlement("appStore", "active", PLUS));
			wait_for(&mut tester, "Paid with App Store").await;
			drop(tester);

			TEST_STORE.set(Some(Stub {
				can_pay: false,
				..store()
			}));
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Ios, EVERY_RAIL, false).await;
			wait_for(
				&mut tester,
				"This store account can't make purchases. Check the store's settings and \
				 restrictions.",
			)
			.await;
			off(&tester, "Subscribe in the App Store");
			drop(tester);

			TEST_STORE.set(Some(Stub {
				products: vec![product("ob_private_monthly", 29_990_000, "GBP")],
				..store()
			}));
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Ios, EVERY_RAIL, false).await;
			wait_for(&mut tester, "The store doesn't offer this plan here.").await;
			off(&tester, "Subscribe in the App Store");
			// The server's price stands in for the one the store did not give.
			tester.find(&Finder::text("$20.00 a month")).unwrap();
			on(&tester, "Restore purchases");
			api.quiet().await;
		})
		.await;
}

/// Buying in the store reads the plan until the server records it.
#[tokio::test]
async fn a_store_purchase_waits_for_the_plan() {
	LocalSet::new()
		.run_until(async {
			TEST_STORE.set(Some(Stub {
				purchase: Ok(Purchase {
					outcome: Outcome::Purchased,
					customer: Customer {
						active_products: vec!["ob_plus_monthly".into()],
						management_url: None,
					},
				}),
				..store()
			}));
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Ios, EVERY_RAIL, false).await;
			wait_enabled(&mut tester, &button("Subscribe in the App Store")).await;
			crate::admission::next(async { Ok(crate::admission::Permit::disabled()) });
			press(&mut tester, &button("Subscribe in the App Store")).await;
			wait_for(&mut tester, "Purchase complete. Checking your plan…").await;
			assert!(store_calls().ends_with(&["purchase ob_plus_monthly".into(), "peek".into()]));
			expect(&mut api, "billing/getEntitlement", json!({}))
				.await
				.reply(entitlement("appStore", "active", PLUS));
			wait_for(&mut tester, "Your plan is active.").await;
			tester.find(&Finder::text("Paid with App Store")).unwrap();
			api.quiet().await;
		})
		.await;
}

/// A cancelled, refused or pending store purchase says so and reads nothing.
#[tokio::test]
async fn a_store_purchase_that_does_not_finish_says_why() {
	let cases = [
		(
			Err(StoreError::Cancelled),
			"The purchase was cancelled. Nothing was charged.",
		),
		(
			Err(StoreError::NotAllowed),
			"This store account can't make purchases. Check the store's settings and \
			 restrictions.",
		),
		(
			Err(StoreError::Store),
			"Store result unconfirmed. Check your subscriptions and plan status before making another purchase.",
		),
		(
			Ok(Purchase {
				outcome: Outcome::Pending,
				customer: Customer::default(),
			}),
			"The store is waiting for approval. The plan starts once it's approved.",
		),
	];
	for (purchase, said) in cases {
		LocalSet::new()
			.run_until(async {
				let refused = matches!(
					purchase,
					Err(StoreError::Cancelled | StoreError::NotAllowed)
				);
				TEST_STORE.set(Some(Stub {
					purchase,
					..store()
				}));
				let mut api = Fixture::new().await;
				let mut tester = offered(&mut api, Platform::Ios, EVERY_RAIL, false).await;
				wait_enabled(&mut tester, &button("Subscribe in the App Store")).await;
				press(&mut tester, &button("Subscribe in the App Store")).await;
				wait_for(&mut tester, said).await;
				if refused {
					wait_enabled(&mut tester, &button("Subscribe in the App Store")).await;
				} else {
					off(&tester, "Subscribe in the App Store");
					on(&tester, "Restore purchases");
					on(&tester, "Check plan status");
				}
				api.quiet().await;
			})
			.await;
	}
}

/// Restoring with nothing to restore says so; restoring a plan reads it.
#[tokio::test]
async fn restoring_reads_the_plan_only_when_something_came_back() {
	LocalSet::new()
		.run_until(async {
			TEST_STORE.set(Some(store()));
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Android, EVERY_RAIL, false).await;
			wait_enabled(&mut tester, &button("Restore purchases")).await;
			press(&mut tester, &button("Restore purchases")).await;
			wait_for(&mut tester, "No purchases to restore on this store account.").await;
			api.quiet().await;

			TEST_STORE.with_borrow_mut(|store| {
				store.as_mut().unwrap().restore = Ok(Customer {
					active_products: vec!["ob_plus_monthly:monthly".into()],
					management_url: None,
				});
			});
			wait_enabled(&mut tester, &button("Restore purchases")).await;
			press(&mut tester, &button("Restore purchases")).await;
			wait_for(&mut tester, "Purchases restored. Checking your plan…").await;
			expect(&mut api, "billing/getEntitlement", json!({}))
				.await
				.reply(entitlement("playStore", "active", PLUS));
			wait_for(&mut tester, "Paid with Google Play").await;
			api.quiet().await;
		})
		.await;
}

/// Hidden amounts mask the price without closing the page.
#[tokio::test]
async fn hidden_amounts_mask_the_price() {
	LocalSet::new()
		.run_until(async {
			crate::services::display::hide_amounts_for_test(true);
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, EVERY_RAIL, false).await;
			wait_for(&mut tester, "•••• a month").await;
			absent(&tester, &Finder::text("$20.00 a month"));
			on(&tester, "Pay with card");
			api.quiet().await;
		})
		.await;
}

/// A card plan says when it renews and opens the Stripe billing portal,
/// which comes back to this page.
#[tokio::test]
async fn a_card_plan_says_when_it_renews_and_opens_the_billing_portal() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened(&mut api, Platform::Web, entitlement("stripe", "active", PLUS)).await;
			wait_for(&mut tester, "Your OpenBudget Plus plan").await;
			tester.find(&Finder::text("Active")).unwrap();
			tester.find(&Finder::text("Paid with card")).unwrap();
			tester
				.find(&Finder::text("Renews on 20 January 2027"))
				.unwrap();
			absent(&tester, &button("Pay with card"));

			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(&mut tester, &button("Manage")).await;
			expect(
				&mut api,
				"billing/createStripePortal",
				json!({"returnUrl": PAGE}),
			)
			.await
			.reply(json!("https://billing.stripe.test/p/1"));
			assert_eq!(
				opened_pages(&mut tester).await,
				["https://billing.stripe.test/p/1"]
			);
			api.quiet().await;
		})
		.await;
}

/// On a phone a card plan is managed on the web, never by a link out.
#[tokio::test]
async fn a_card_plan_on_a_phone_is_managed_on_the_web() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester =
				opened(&mut api, Platform::Android, entitlement("stripe", "active", PLUS)).await;
			wait_for(
				&mut tester,
				"Change or cancel this plan from OpenBudget on the web.",
			)
			.await;
			absent(&tester, &button("Manage"));
			api.quiet().await;
		})
		.await;
}

/// A cancelled store plan says when it ends and is managed in the store,
/// without asking OpenBudget for anything; the store's own page wins when
/// it names one.
#[tokio::test]
async fn a_cancelled_store_plan_is_managed_in_its_store() {
	LocalSet::new()
		.run_until(async {
			TEST_STORE.set(Some(store()));
			let mut api = Fixture::new().await;
			let mut tester = opened(
				&mut api,
				Platform::Ios,
				entitlement("appStore", "canceled", PRIVATE),
			)
			.await;
			wait_for(&mut tester, "Your OpenBudget Private plan").await;
			tester.find(&Finder::text("Cancelled")).unwrap();
			tester.find(&Finder::text("Paid with App Store")).unwrap();
			tester.find(&Finder::text("Ends on 20 January 2027")).unwrap();
			tester
				.find(&Finder::text("Privacy mode, with Private"))
				.unwrap();

			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(&mut tester, &button("Manage")).await;
			assert_eq!(
				opened_pages(&mut tester).await,
				["https://apps.apple.com/account/subscriptions"]
			);

			TEST_STORE.with_borrow_mut(|store| {
				store.as_mut().unwrap().customer.management_url =
					Some("https://apps.apple.com/account/subscriptions?id=1".into());
			});
			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			wait_enabled(&mut tester, &button("Manage")).await;
			press(&mut tester, &button("Manage")).await;
			assert_eq!(
				opened_pages(&mut tester).await,
				["https://apps.apple.com/account/subscriptions?id=1"]
			);
			api.quiet().await;
		})
		.await;
}

/// A Solana plan whose last payment failed says so. It is cancelled with the
/// wallet that pays, which this browser does not have.
#[tokio::test]
async fn a_past_due_wallet_plan_says_what_happens_next() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened(&mut api, Platform::Web, entitlement("solana", "pastDue", PLUS)).await;
			wait_for(&mut tester, "Past due").await;
			tester.find(&Finder::text("Paid with Solana")).unwrap();
			tester
				.find(&Finder::text(
					"The last payment didn't go through. The payment method is being tried \
					 again, and the plan stays on meanwhile.",
				))
				.unwrap();
			tester.find(&Finder::text(NO_WALLET)).unwrap();
			off(&tester, "Cancel plan");
			absent(&tester, &button("Manage"));
			crate::components::calm::assert_disabled_controls_say_why(&tester);
			api.quiet().await;
			drop(tester);

			// A phone's app never leads to a wallet payment.
			let mut api = Fixture::new().await;
			let mut tester = opened(&mut api, Platform::Android, entitlement("solana", "active", PLUS)).await;
			wait_for(&mut tester, "Change or cancel this plan from OpenBudget on the web.").await;
			absent(&tester, &button("Cancel plan"));
			api.quiet().await;
		})
		.await;
}

/// An expired plan says when it ended.
#[tokio::test]
async fn an_expired_plan_says_when_it_ended() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened(&mut api, Platform::Web, entitlement("stripe", "expired", PLUS)).await;
			wait_for(&mut tester, "Ended on 20 January 2027").await;
			tester.find(&Finder::text("Expired")).unwrap();
			api.quiet().await;
		})
		.await;
}

/// A failed read offers one retry, which reads the plan again.
#[tokio::test]
async fn a_failed_read_offers_a_retry() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			TEST_PLATFORM.set(Platform::Web);
			let (mut tester, _) = mount(api.session.clone(), Plans::new("home"));
			resize(&mut tester, 390.0, 3200.0);
			next(&mut api).await.fail(500, json!({}));
			wait_for(
				&mut tester,
				"Could not load your plan. Check your connection, then try again.",
			)
			.await;

			press(&mut tester, &button("Retry")).await;
			expect(&mut api, "billing/getEntitlement", json!({}))
				.await
				.reply(Value::Null);
			answer_offer(&mut api, EVERY_RAIL, false).await;
			wait_for(&mut tester, "Get more from every envelope").await;
			api.quiet().await;
		})
		.await;
}

/// The page passes the screen checks every screen does.
#[tokio::test]
async fn the_plan_page_is_accessible() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, EVERY_RAIL, true).await;
			wait_for(&mut tester, "$20.00 a month").await;
			assert_accessible(&tester, "plans");
			api.quiet().await;
		})
		.await;
}

/// A browser that will not open says so, and the step can be tried again.
#[tokio::test]
async fn a_page_that_will_not_open_says_so() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Web, EVERY_RAIL, false).await;
			wait_for(&mut tester, "$20.00 a month").await;
			// No browser in this test, so opening fails.
			crate::receipt_entry::TEST_OPENED.set(None);
			press(&mut tester, &button("Pay with card")).await;
			expect(
				&mut api,
				"billing/createStripeCheckoutForPlan",
				json!({
					"planId": PLUS,
					"successUrl": format!("{PAGE}?checkout=success"),
					"cancelUrl": format!("{PAGE}?checkout=cancelled"),
				}),
			)
			.await
			.reply(json!("https://checkout.stripe.test/c/1"));
			wait_for(&mut tester, "That did not work. Try again.").await;
			wait_enabled(&mut tester, &button("Pay with card")).await;
			api.quiet().await;
		})
		.await;
}

/// The page says it is loading first; a failed refresh keeps the plan on
/// screen and says the read failed.
#[tokio::test]
async fn loading_comes_first_and_a_failed_refresh_says_so() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			TEST_PLATFORM.set(Platform::Web);
			let (mut tester, _) = mount(api.session.clone(), Plans::new("home"));
			resize(&mut tester, 390.0, 3200.0);
			wait_for(&mut tester, "Loading your plan…").await;
			expect(&mut api, "billing/getEntitlement", json!({}))
				.await
				.reply(entitlement("solana", "active", PLUS));
			wait_for(&mut tester, "Your OpenBudget Plus plan").await;

			press(&mut tester, &button("Check plan status")).await;
			next(&mut api).await.fail(500, json!({}));
			wait_for(
				&mut tester,
				"Could not load your plan. Check your connection, then try again.",
			)
			.await;
			tester.find(&Finder::text("Your OpenBudget Plus plan")).unwrap();
			api.quiet().await;
		})
		.await;
}
