//! OpenBudget Plus under Settings against a stub server: the plans and the
//! ways to pay each platform may offer, card checkout and the billing portal
//! opened in the browser, a store plan managed in its store, and every state
//! a held plan can be in.

use leptoskit_testing::Finder;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::plans::Platform;
use crate::components::plans::TEST_PLATFORM;
use crate::routes::More;
use crate::test_api::*;

const BACK: &str = "https://app.openbudget.test/budgets/home/more";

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

/// Mounts Settings on a phone-sized window on this platform, opens the plan
/// sheet and answers its one read.
async fn opened(api: &mut Fixture, platform: Platform, held: Value) -> WidgetTester {
	TEST_PLATFORM.set(platform);
	let (mut tester, _) = mount(
		api.session.clone(),
		More {
			entity_id: "home".into(),
		},
	);
	resize(&mut tester, 390.0, 3200.0);
	api.expect("entity/get", Some("test-token"), json!({"entityId": "home"}))
		.await
		.reply(household());
	wait_for(&mut tester, "Your plan").await;
	api.quiet().await;

	press(&mut tester, &button("OpenBudget Plus")).await;
	api.expect("billing/getEntitlement", Some("test-token"), json!({}))
		.await
		.reply(held);
	tester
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

/// Without a plan the web shows both plans, card checkout and the USDC rail
/// this app cannot use yet. Choosing Private checks out that plan and comes
/// back to Settings.
#[tokio::test]
async fn the_web_offers_both_plans_and_checks_out_the_chosen_one() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened(&mut api, Platform::Web, Value::Null).await;
			wait_for(&mut tester, "Get more from every envelope").await;
			tester.find(&Finder::text("$20 a month")).unwrap();
			absent(&tester, &Finder::text("Privacy mode, with Private"));
			tester
				.find(&Finder::text("OpenBudget Plus is billed in US dollars."))
				.unwrap();
			let usdc = tester.find(&button("Pay with USDC")).unwrap();
			assert_eq!(usdc.props.enabled, Some(false));
			crate::components::calm::assert_disabled_controls_say_why(&tester);

			press(&mut tester, &button("Private")).await;
			wait_for(&mut tester, "$30 a month").await;
			tester
				.find(&Finder::text("Privacy mode, with Private"))
				.unwrap();

			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(&mut tester, &button("Pay with card")).await;
			api.expect(
				"billing/createStripeCheckoutForPlan",
				Some("test-token"),
				json!({
					"planId": "openbudget_private_monthly",
					"successUrl": BACK,
					"cancelUrl": BACK,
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

/// A rail the server has not set up says so, and nothing opens.
#[tokio::test]
async fn a_rail_the_server_cannot_use_says_so() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened(&mut api, Platform::Web, Value::Null).await;
			wait_for(&mut tester, "Get more from every envelope").await;

			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(&mut tester, &button("Pay with card")).await;
			api.next().await.fail(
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

/// A phone offers only its own store, never a card or USDC.
#[tokio::test]
async fn a_phone_offers_only_its_store() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened(&mut api, Platform::Ios, Value::Null).await;
			wait_for(&mut tester, "Get more from every envelope").await;
			let store = tester
				.find(&button("Subscribe in the App Store"))
				.unwrap();
			assert_eq!(store.props.enabled, Some(false));
			absent(&tester, &button("Pay with card"));
			absent(&tester, &button("Pay with USDC"));
			absent(&tester, &button("Subscribe on Google Play"));
			crate::components::calm::assert_disabled_controls_say_why(&tester);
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
			let mut tester = opened(&mut api, Platform::Desktop, Value::Null).await;
			wait_for(&mut tester, "Get more from every envelope").await;
			tester.find(&button("Pay with card")).unwrap();
			absent(&tester, &button("Pay with USDC"));

			press(&mut tester, &button("I've paid, refresh")).await;
			api.expect("billing/getEntitlement", Some("test-token"), json!({}))
				.await
				.reply(entitlement("stripe", "active", "openbudget_plus_monthly"));
			wait_for(&mut tester, "Your OpenBudget Plus plan").await;
			absent(&tester, &button("Pay with card"));
			api.quiet().await;
		})
		.await;
}

/// A card plan says when it renews and opens the Stripe billing portal,
/// which comes back to Settings.
#[tokio::test]
async fn a_card_plan_says_when_it_renews_and_opens_the_billing_portal() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened(
				&mut api,
				Platform::Web,
				entitlement("stripe", "active", "openbudget_plus_monthly"),
			)
			.await;
			wait_for(&mut tester, "Your OpenBudget Plus plan").await;
			tester.find(&Finder::text("Active")).unwrap();
			tester.find(&Finder::text("Paid with card")).unwrap();
			tester
				.find(&Finder::text("Renews on 20 January 2027"))
				.unwrap();
			absent(&tester, &button("Pay with card"));

			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(&mut tester, &button("Manage")).await;
			api.expect(
				"billing/createStripePortal",
				Some("test-token"),
				json!({"returnUrl": BACK}),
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

/// A cancelled store plan says when it ends and is managed in the store,
/// without asking OpenBudget for anything.
#[tokio::test]
async fn a_cancelled_store_plan_is_managed_in_its_store() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened(
				&mut api,
				Platform::Ios,
				entitlement("appStore", "canceled", "openbudget_private_monthly"),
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
			api.quiet().await;
		})
		.await;
}

/// A Solana plan whose last payment failed says so, and that it is cancelled
/// from the wallet rather than here.
#[tokio::test]
async fn a_past_due_wallet_plan_says_what_happens_next() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = opened(
				&mut api,
				Platform::Web,
				entitlement("solana", "pastDue", "openbudget_plus_monthly"),
			)
			.await;
			wait_for(&mut tester, "Past due").await;
			tester.find(&Finder::text("Paid with Solana")).unwrap();
			tester
				.find(&Finder::text(
					"The last payment didn't go through. The payment method is being tried \
					 again, and the plan stays on meanwhile.",
				))
				.unwrap();
			tester
				.find(&Finder::text(
					"Cancel from the wallet that approved this subscription. OpenBudget stops \
					 charging when the on-chain subscription ends.",
				))
				.unwrap();
			absent(&tester, &button("Manage"));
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
			let mut tester = opened(
				&mut api,
				Platform::Web,
				entitlement("stripe", "expired", "openbudget_plus_monthly"),
			)
			.await;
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
			let (mut tester, _) = mount(
				api.session.clone(),
				More {
					entity_id: "home".into(),
				},
			);
			resize(&mut tester, 390.0, 3200.0);
			api.expect("entity/get", Some("test-token"), json!({"entityId": "home"}))
				.await
				.reply(household());
			wait_for(&mut tester, "Your plan").await;
			api.quiet().await;

			press(&mut tester, &button("OpenBudget Plus")).await;
			api.next().await.fail(500, json!({}));
			wait_for(
				&mut tester,
				"Could not load your plan. Check your connection, then try again.",
			)
			.await;

			press(&mut tester, &button("Retry")).await;
			api.expect("billing/getEntitlement", Some("test-token"), json!({}))
				.await
				.reply(Value::Null);
			wait_for(&mut tester, "Get more from every envelope").await;

			press(&mut tester, &button("Close OpenBudget Plus")).await;
			wait_gone(&mut tester, &Finder::text("Get more from every envelope")).await;
			api.quiet().await;
		})
		.await;
}
