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
use crate::services::foreground;
use crate::test_api::*;

fn row(status: &str) -> Value {
	json!({"id":"bank-1","entityId":"home","plaidItemId":"item-1","institutionName":"Example Bank","syncStatus":status,"createdAt":"2026-01-05","updatedAt":"2026-01-06"})
}

/// The budget the bank tests open, as the session remembers it.
fn remember_household(api: &Fixture) {
	let entity = json!({
		"id":"home","ownerId":"test-user","name":"Household","kind":"individual",
		"countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"UTC","accountingMode":"cash",
		"fiscalYearEndMonth":12,"fiscalYearEndDay":31,"includeInNetWorth":true,
		"sortOrder":0,"createdAt":"2026-01-01","updatedAt":"2026-01-01"
	});
	api.session
		.remember_entities([serde_json::from_value(entity).unwrap()]);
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
	remember_household(api);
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
			assert!(crate::services::bank_link::persist(&api.session, "home", Some("opaque")));
			assert!(crate::services::bank_link::continuation(&api.session, "other").is_none());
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
			assert!(crate::services::bank_link::continuation(&api.session, "home").is_none());
			api.next().await.reply(json!([]));
		})
		.await;
}

/// Switches the accounts list's read of bank connections on for one test,
/// and off again however the test ends.
struct BankHealthReads;

impl BankHealthReads {
	fn on() -> Self {
		super::TEST_BANK_HEALTH.set(true);
		Self
	}
}

impl Drop for BankHealthReads {
	fn drop(&mut self) {
		super::TEST_BANK_HEALTH.set(false);
	}
}

fn failing(id: &str, problem: &str) -> Value {
	let mut row = row("failed");
	row["id"] = json!(id);
	row["lastSyncError"] = json!(problem);
	row
}

#[tokio::test]
async fn a_failing_bank_shows_its_last_problem_and_how_to_clear_it() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut synced = row("synced");
			synced["id"] = json!("bank-2");
			synced["institutionName"] = json!("Second Bank");
			synced["lastSyncError"] = json!("An old problem since cleared");
			let long = "x".repeat(400);
			let rows = json!([
				failing("bank-1", "The bank asked for a new sign-in"),
				synced,
				failing("bank-3", &long)
			]);
			let mut tester = sheet(&mut api, true, rows).await;
			resize(&mut tester, 390.0, 2200.0);
			wait_for(
				&mut tester,
				&En.bank_link_last_error("The bank asked for a new sign-in"),
			)
			.await;
			assert_eq!(
				tester
					.find_all(&Finder::text(En.bank_link_fix_hint()))
					.len(),
				2,
				"each failing bank says how to clear it"
			);
			absent(
				&tester,
				&Finder::text(&En.bank_link_last_error("An old problem since cleared")),
			);
			tester
				.find(&Finder::text(&En.bank_link_last_error(&"x".repeat(160))))
				.unwrap();
			tester.find(&Finder::text("Second Bank")).unwrap();
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn the_open_bank_sheet_reads_again_when_the_person_comes_back() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = sheet(&mut api, true, json!([row("pending")])).await;
			wait_for(&mut tester, En.plaid_pending()).await;
			api.quiet().await;
			foreground::note_return();
			tester.pump();
			let mut paths = Vec::new();
			for _ in 0..3 {
				let request = api.next().await;
				paths.push(request.path.clone());
				match request.path.as_str() {
					"plaid/configured" => request.reply(json!(true)),
					"plaid/listConnections" => request.reply(json!([row("synced")])),
					"account/list" => request.reply(json!([])),
					other => panic!("unexpected request to {other}"),
				}
			}
			paths.sort();
			assert_eq!(
				paths,
				["account/list", "plaid/configured", "plaid/listConnections"]
			);
			wait_for(&mut tester, En.plaid_synced()).await;
			absent(&tester, &Finder::text(En.plaid_pending()));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn the_accounts_list_says_when_a_linked_bank_needs_attention() {
	LocalSet::new()
		.run_until(async {
			let _reads = BankHealthReads::on();
			let mut api = Fixture::new().await;
			crate::navigation::TEST_WIDTH.set(390.0);
			remember_household(&api);
			let (mut tester, _) = mount(api.session.clone(), Accounts::new("home"));
			resize(&mut tester, 390.0, 844.0);
			api.expect(
				"account/list",
				Some("test-token"),
				json!({"entityId":"home"}),
			)
			.await
			.reply(json!([]));
			// The list is drawn, and asks after the banks.
			wait_for_widget(&mut tester, &Finder::test_id("accounts-overview")).await;
			api.expect(
				"plaid/listConnections",
				Some("test-token"),
				json!({"entityId":"home"}),
			)
			.await
			.reply(json!([row("synced")]));
			tester.pump();
			api.quiet().await;
			absent(&tester, &Finder::test_id("bank-attention"));

			// The bank failed while the person was elsewhere.
			foreground::note_return();
			tester.pump();
			for _ in 0..2 {
				let request = api.next().await;
				match request.path.as_str() {
					"plaid/listConnections" => {
						request.reply(json!([failing("bank-1", "Sign in again")]))
					}
					"account/list" => request.reply(json!([])),
					other => panic!("unexpected request to {other}"),
				}
			}
			wait_for(&mut tester, En.bank_link_banner()).await;
			api.quiet().await;

			press(&mut tester, &button(En.bank_link_banner_open())).await;
			wait_for(&mut tester, En.plaid_title()).await;
			api.expect(
				"plaid/configured",
				Some("test-token"),
				json!({"entityId":"home"}),
			)
			.await
			.reply(json!(true));
			api.expect(
				"plaid/listConnections",
				Some("test-token"),
				json!({"entityId":"home"}),
			)
			.await
			.reply(json!([failing("bank-1", "Sign in again")]));
			wait_for(&mut tester, &En.bank_link_last_error("Sign in again")).await;
			press(&mut tester, &button(En.plaid_sync())).await;
			api.expect(
				"plaid/syncConnection",
				Some("test-token"),
				json!({"connectionId":"bank-1"}),
			)
			.await
			.reply(row("synced"));
			wait_for(&mut tester, En.plaid_updated()).await;
			api.next().await.reply(json!([]));
			// The sheet's fresh status clears the line over the list.
			wait_gone(&mut tester, &Finder::test_id("bank-attention")).await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_failed_read_of_bank_connections_adds_nothing_to_the_accounts_list() {
	LocalSet::new()
		.run_until(async {
			let _reads = BankHealthReads::on();
			let mut api = Fixture::new().await;
			crate::navigation::TEST_WIDTH.set(390.0);
			remember_household(&api);
			let (mut tester, _) = mount(api.session.clone(), Accounts::new("home"));
			resize(&mut tester, 390.0, 844.0);
			api.expect(
				"account/list",
				Some("test-token"),
				json!({"entityId":"home"}),
			)
			.await
			.reply(json!([]));
			// The list is drawn, and asks after the banks.
			wait_for_widget(&mut tester, &Finder::test_id("accounts-overview")).await;
			api.expect(
				"plaid/listConnections",
				Some("test-token"),
				json!({"entityId":"home"}),
			)
			.await
			.fail(503, json!({}));
			tester.pump();
			api.quiet().await;
			absent(&tester, &Finder::test_id("bank-attention"));
			absent(&tester, &Finder::text(En.plaid_failed()));
		})
		.await;
}
