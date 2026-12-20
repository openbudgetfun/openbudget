//! Walk the real account sheets against a synthetic bank and RPC server.
use leptoskit_testing::Finder;
use leptoskit_testing::WidgetTester;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::receipt_entry::TEST_OPENED;
use crate::routes::Accounts;
use crate::test_api::*;

fn row(status: &str) -> Value {
	json!({"id":"bank-1","entityId":"home","plaidItemId":"item-1","institutionName":"Example Bank","syncStatus":status,"createdAt":"2026-01-05","updatedAt":"2026-01-06"})
}

async fn sheet(api: &mut Fixture, configured: bool, rows: Value) -> WidgetTester {
	mount_banks(api, configured, rows, false).await
}

async fn mount_banks(
	api: &mut Fixture,
	configured: bool,
	rows: Value,
	returning: bool,
) -> WidgetTester {
	crate::navigation::TEST_WIDTH.set(390.0);
	let entity = json!({
		"id":"home","ownerId":"test-user","name":"Household","kind":"individual",
		"countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"UTC","accountingMode":"cash",
		"fiscalYearEndMonth":12,"fiscalYearEndDay":31,"includeInNetWorth":true,
		"sortOrder":0,"createdAt":"2026-01-01","updatedAt":"2026-01-01"
	});
	api.session
		.remember_entities([serde_json::from_value(entity).unwrap()]);
	let (mut tester, _) = mount(
		api.session.clone(),
		Accounts::new("home").with_sheet(if returning {
			"bank-return"
		} else {
			"new-account"
		}),
	);
	resize(&mut tester, 390.0, 844.0);
	let list = api.next().await;
	assert_eq!(list.path, "account/list");
	list.reply(json!([]));
	if !returning {
		press(&mut tester, &button(En.plaid_manage())).await;
	}
	wait_for(&mut tester, En.plaid_title()).await;
	api.expect(
		"plaid/configured",
		Some("test-token"),
		json!({"entityId":"home"}),
	)
	.await
	.reply(json!(configured));
	api.expect(
		"plaid/listConnections",
		Some("test-token"),
		json!({"entityId":"home"}),
	)
	.await
	.reply(rows);
	tester
}

#[tokio::test]
async fn unconfigured_banks_offer_manual_entry() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = sheet(&mut api, false, json!([])).await;
			wait_for(&mut tester, En.plaid_not_configured()).await;
			absent(&tester, &button(En.plaid_start()));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn hosted_link_opens_and_completes_with_an_opaque_continuation() {
	LocalSet::new()
		.run_until(async {
			TEST_OPENED.with_borrow_mut(|opened| *opened = Some(Vec::new()));
			let mut api = Fixture::new().await;
			let mut tester = sheet(&mut api, true, json!([])).await;
			wait_for(&mut tester, En.plaid_empty()).await;
			press(&mut tester, &button(En.plaid_start())).await;
			let url = "https://secure.plaid.com/link/example";
			api.expect(
				"plaid/createLinkToken",
				Some("test-token"),
				json!({"entityId":"home"}),
			)
			.await
			.reply(json!({"hostedLinkUrl":url,"continuation":"opaque"}));
			wait_for(&mut tester, En.plaid_return()).await;
			assert_eq!(
				TEST_OPENED.with_borrow_mut(Option::take).unwrap(),
				vec![url]
			);
			press(&mut tester, &button(En.plaid_finish())).await;
			api.expect(
				"plaid/completeLink",
				Some("test-token"),
				json!({"entityId":"home","continuation":"opaque"}),
			)
			.await
			.reply(row("synced"));
			wait_for(&mut tester, En.plaid_done()).await;
			tester.find(&Finder::text("Example Bank")).unwrap();
			absent(&tester, &button(En.plaid_finish()));
			let list = api.next().await;
			assert_eq!(list.path, "account/list");
			list.reply(json!([]));
		})
		.await;
}

#[tokio::test]
async fn attention_sync_error_retry_and_confirmed_disconnect() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = sheet(&mut api, true, json!([row("failed")])).await;
			wait_for(&mut tester, En.plaid_attention()).await;
			press(&mut tester, &button(En.plaid_sync())).await;
			api.expect(
				"plaid/syncConnection",
				Some("test-token"),
				json!({"connectionId":"bank-1"}),
			)
			.await
			.fail(503, json!({}));
			wait_for(&mut tester, En.plaid_failed()).await;
			press(&mut tester, &button(En.plaid_sync())).await;
			api.next().await.reply(row("synced"));
			wait_for(&mut tester, En.plaid_updated()).await;
			let list = api.next().await;
			assert_eq!(list.path, "account/list");
			list.reply(json!([]));
			press(&mut tester, &button(En.plaid_remove())).await;
			wait_for(&mut tester, En.plaid_confirm()).await;
			api.quiet().await;
			press(&mut tester, &button(En.plaid_yes())).await;
			api.expect(
				"plaid/removeConnection",
				Some("test-token"),
				json!({"connectionId":"bank-1"}),
			)
			.await
			.reply(Value::Null);
			wait_for(&mut tester, En.plaid_removed()).await;
			absent(&tester, &Finder::text("Example Bank"));
			api.next().await.reply(json!([]));
		})
		.await;
}

#[tokio::test]
async fn return_route_finishes_only_the_original_budget_and_allows_a_retry() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			assert!(super::persist(&api.session, "home", Some("opaque")));
			assert!(super::continuation(&api.session, "other").is_none());
			let mut tester = mount_banks(&mut api, true, json!([]), true).await;
			api.expect(
				"plaid/completeLink",
				Some("test-token"),
				json!({"entityId":"home","continuation":"opaque"}),
			)
			.await
			.fail(400, json!({}));
			wait_for(&mut tester, En.plaid_incomplete()).await;
			press(&mut tester, &button(En.plaid_finish())).await;
			api.expect(
				"plaid/completeLink",
				Some("test-token"),
				json!({"entityId":"home","continuation":"opaque"}),
			)
			.await
			.reply(row("synced"));
			wait_for(&mut tester, En.plaid_done()).await;
			assert!(super::continuation(&api.session, "home").is_none());
			api.next().await.reply(json!([]));
		})
		.await;
}
