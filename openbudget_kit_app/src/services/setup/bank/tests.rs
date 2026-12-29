//! Linking a bank from setup's money step, against a stub server and a
//! stand-in for the bank's page.
use leptoskit::native::Role;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::WidgetTester;
use openbudget_api::TaxCountryAnswer;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use super::*;
use crate::receipt_entry::TEST_OPENED;
use crate::services::deep_link;
use crate::services::setup::Step;
use crate::test_api::*;

const PAGE: &str = "https://secure.plaid.com/link/example";
const RETURN: &str = "https://openbudget.fun/entities/create?step=money&bank=return";
const MONEY: &str = "/entities/create?step=money";
const SKIP: &str = "Skip, add accounts later";

fn entity(request: &Value) -> Value {
	let mut entity = request.clone();
	for (key, value) in [
		("id", json!("home")),
		("ownerId", json!("test-user")),
		("taxCountryCode", json!("GB")),
		("accountingMode", json!("envelope")),
		("includeInNetWorth", json!(true)),
		("sortOrder", json!(0)),
		("createdAt", json!("now")),
		("updatedAt", json!("now")),
	] {
		entity[key] = value;
	}
	entity
}

fn connection(id: &str, bank: &str, status: &str) -> Value {
	json!({
		"id":id, "entityId":"home", "plaidItemId":format!("item-{id}"), "institutionName":bank,
		"syncStatus":status, "createdAt":"now", "updatedAt":"now"
	})
}

fn account(id: &str, name: &str, currency: &str, minor: i64) -> Value {
	json!({
		"id":id, "entityId":"home", "name":name, "kind":"checking", "currencyCode":currency,
		"balanceSource":"transactions", "balanceMinor":minor, "onBudget":true, "sortOrder":0,
		"createdAt":"now", "updatedAt":"now"
	})
}

fn accounts() -> Value {
	json!([
		account("a", "Everyday", "GBP", 9_123),
		account("b", "Travel card", "USD", -1_000)
	])
}

fn offer() -> Finder {
	Finder::test_id("setup-bank")
}

/// The money step, with the server's answer about the draft's country.
async fn money(api: &mut Fixture, offered: bool) -> (WidgetTester, Navigation) {
	let (mut tester, navigation) = mount(api.session.clone(), Create::at(Step::Money));
	api.session
		.setup()
		.edit(|draft| draft.set_tax(vec![TaxCountryAnswer::new("GB")]));
	resize(&mut tester, 390.0, 2200.0);
	api.expect(
		"plaid/configured",
		Some("test-token"),
		json!({"countryCode":"GB"}),
	)
	.await
	.reply(json!(offered));
	if offered {
		wait_for_widget(&mut tester, &button(En.setup_bank_link())).await;
	}
	(tester, navigation)
}

/// Answers the budget's create; anything else fails the test.
async fn make_the_budget(api: &mut Fixture) {
	let request = api.next().await;
	assert_eq!(request.path, "entity/create");
	assert_eq!(request.body["taxCountries"], json!([{"countryCode":"GB"}]));
	let made = entity(&request.body);
	request.reply(made);
}

/// Answers the link's request and waits until the bank's page is open.
async fn open_the_bank(api: &mut Fixture, tester: &mut WidgetTester, ticket: &str) {
	TEST_OPENED.set(Some(Vec::new()));
	api.expect(
		"plaid/createLinkToken",
		Some("test-token"),
		json!({"entityId":"home","returnTo":"setup"}),
	)
	.await
	.reply(json!({"hostedLinkUrl":PAGE,"continuation":ticket}));
	wait_for_widget(tester, &button(En.plaid_finish())).await;
	assert_eq!(TEST_OPENED.take().unwrap(), vec![PAGE]);
}

/// The bank's page sends the person back, as the operating system hands
/// the address over.
fn come_back(tester: &mut WidgetTester, navigation: &Navigation) {
	let origins = [openbudget_api::WEB_ORIGIN.to_owned()];
	let route = deep_link::route_for(RETURN, &origins).unwrap();
	navigation.navigate(route);
	tester.pump();
}

async fn completing(api: &mut Fixture, ticket: &str) -> Request {
	api.expect(
		"plaid/completeLink",
		Some("test-token"),
		json!({"entityId":"home","continuation":ticket}),
	)
	.await
}

async fn listing(api: &mut Fixture, path: &str) -> Request {
	api.expect(path, Some("test-token"), json!({"entityId":"home"}))
		.await
}

/// Creates the budget from the categories step and returns every request
/// sent, in order, answering each.
async fn create_the_rest(
	api: &mut Fixture,
	tester: &mut WidgetTester,
	navigation: &Navigation,
) -> Vec<(String, Value)> {
	press(tester, &Finder::aria_role(Role::Radio, "Just the basics")).await;
	press(tester, &button("Create budget with 6 categories")).await;
	let mut sent = Vec::new();
	loop {
		tester.pump();
		if matches!(navigation.current(), Route::Goals(_)) {
			return sent;
		}
		let Ok(Some(request)) =
			tokio::time::timeout(std::time::Duration::from_millis(50), api.requests.recv()).await
		else {
			assert!(sent.len() < 40, "{sent:?}");
			continue;
		};
		sent.push((request.path.clone(), request.body.clone()));
		let id = format!("made-{}", sent.len());
		let reply = match request.path.as_str() {
			"entity/create" => entity(&request.body),
			"account/create" => account(&id, "Typed", "GBP", 0),
			"category/create" => json!({
				"id":id, "entityId":"home", "name":request.body["name"], "sortOrder":0,
				"isHidden":false, "createdAt":"now", "updatedAt":"now"
			}),
			"envelope/create" => json!({
				"id":id, "entityId":"home", "categoryId":request.body["categoryId"],
				"name":request.body["name"], "sortOrder":0, "isHidden":false, "createdAt":"now",
				"updatedAt":"now"
			}),
			other => panic!("unexpected request to {other}"),
		};
		request.reply(reply);
	}
}

fn count(sent: &[(String, Value)], path: &str) -> usize {
	sent.iter().filter(|(sent, _)| sent == path).count()
}

fn address(navigation: &Navigation) -> String {
	navigation.current().href().as_str().to_owned()
}

#[tokio::test]
async fn the_offer_is_hidden_when_the_country_or_server_has_no_linking() {
	LocalSet::new()
		.run_until(async {
			for (country, answer) in [("GB", Some(false)), ("NG", Some(false)), ("GB", None)] {
				let mut api = Fixture::new().await;
				let mut draft = SetupDraft::new("GBP", Some(country), None, None);
				draft.first_run = true;
				api.session.setup().start(draft);
				let (mut tester, navigation) = mount(api.session.clone(), Create::at(Step::Money));
				resize(&mut tester, 390.0, 2200.0);
				let request = api
					.expect(
						"plaid/configured",
						Some("test-token"),
						json!({"countryCode":country}),
					)
					.await;
				absent(&tester, &offer());
				match answer {
					Some(answer) => request.reply(json!(answer)),
					None => request.fail(503, json!({})),
				}
				api.quiet().await;
				guard(&mut tester, "setup: money without linking");
				resize(&mut tester, 390.0, 2200.0);
				absent(&tester, &offer());
				absent(&tester, &button(En.setup_bank_link()));
				absent(&tester, &Finder::text(En.setup_bank_or()));
				tester.find(&Finder::label("Account name")).unwrap();
				tester.find(&button("Back to budget")).unwrap();
				press(&mut tester, &button(SKIP)).await;
				tester.pump();
				assert_eq!(address(&navigation), "/entities/create?step=categories");
			}
		})
		.await;
}

#[tokio::test]
async fn a_linked_bank_stands_in_for_the_typed_account() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = money(&mut api, true).await;
			guard(&mut tester, "setup: money with linking offered");
			resize(&mut tester, 390.0, 2200.0);
			tester.find(&Finder::label("Account name")).unwrap();
			press(&mut tester, &button(En.setup_bank_link())).await;
			tester.pump();
			calm::assert_disabled_controls_say_why(&tester);
			make_the_budget(&mut api).await;
			open_the_bank(&mut api, &mut tester, "opaque").await;
			guard(&mut tester, "setup: waiting for the bank");
			resize(&mut tester, 390.0, 2200.0);
			let kept = trip::TEST_STORAGE.with_borrow(Clone::clone).unwrap();
			assert!(!kept.contains("opaque") && !kept.contains("test-token"));
			assert!(
				!api.session
					.setup()
					.draft_untracked()
					.unwrap()
					.progress
					.started
			);

			come_back(&mut tester, &navigation);
			let request = completing(&mut api, "opaque").await;
			tester.pump();
			calm::assert_disabled_controls_say_why(&tester);
			request.reply(connection("bank-1", "Example Bank", "synced"));
			listing(&mut api, "account/list").await.reply(accounts());
			wait_for(&mut tester, "Example Bank").await;
			assert_eq!(address(&navigation), MONEY);
			for shown in ["Everyday", "£91.23", "Travel card", "-$10.00"] {
				tester.find(&Finder::text(shown)).unwrap();
			}
			absent(&tester, &Finder::label("Account name"));
			absent(&tester, &button(SKIP));
			absent(&tester, &button("Back to budget"));
			absent(&tester, &button(En.plaid_finish()));
			tester.find(&button(En.setup_bank_another())).unwrap();
			assert_eq!(bank_link::continuation(&api.session, "home"), None);
			guard(&mut tester, "setup: money with a bank linked");
			resize(&mut tester, 390.0, 2200.0);

			press(&mut tester, &button("Continue")).await;
			let sent = create_the_rest(&mut api, &mut tester, &navigation).await;
			assert_eq!(count(&sent, "entity/create"), 0, "made once, for the link");
			assert_eq!(count(&sent, "account/create"), 0);
			assert_eq!(count(&sent, "envelope/create"), 6);
			assert_eq!(trip::TEST_STORAGE.with_borrow(Clone::clone), None);
		})
		.await;
}

#[tokio::test]
async fn a_second_bank_lists_only_its_own_accounts() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = money(&mut api, true).await;
			press(&mut tester, &button(En.setup_bank_link())).await;
			make_the_budget(&mut api).await;
			open_the_bank(&mut api, &mut tester, "first").await;
			come_back(&mut tester, &navigation);
			completing(&mut api, "first").await.reply(connection(
				"bank-1",
				"Example Bank",
				"synced",
			));
			listing(&mut api, "account/list").await.reply(accounts());
			wait_for(&mut tester, "Example Bank").await;

			press(&mut tester, &button(En.setup_bank_another())).await;
			open_the_bank(&mut api, &mut tester, "second").await;
			come_back(&mut tester, &navigation);
			completing(&mut api, "second").await.reply(connection(
				"bank-2",
				"Other Bank",
				"synced",
			));
			let mut all = accounts();
			all.as_array_mut()
				.unwrap()
				.push(account("c", "Savings", "EUR", 50_000));
			listing(&mut api, "account/list").await.reply(all);
			wait_for(&mut tester, "Other Bank").await;
			let banks = api.session.setup().draft_untracked().unwrap().banks;
			let ids: Vec<Vec<_>> = banks
				.iter()
				.map(|bank| bank.accounts.iter().map(|account| &*account.id).collect())
				.collect();
			assert_eq!(ids, [vec!["a", "b"], vec!["c"]]);
			guard(&mut tester, "setup: two banks linked");
			api.quiet().await;
		})
		.await;
}

/// The balance is hidden once a bank is linked, so a sum left unfinished in
/// it cannot hold up Continue, as it does while it shows.
#[tokio::test]
async fn an_unfinished_sum_does_not_hold_up_a_linked_bank() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = money(&mut api, true).await;
			for key in ["5", "Plus"] {
				press(&mut tester, &button(key)).await;
			}
			press(&mut tester, &button("Continue")).await;
			tester.pump();
			assert_eq!(address(&navigation), MONEY, "it waits for the sum");

			press(&mut tester, &button(En.setup_bank_link())).await;
			make_the_budget(&mut api).await;
			open_the_bank(&mut api, &mut tester, "opaque").await;
			come_back(&mut tester, &navigation);
			completing(&mut api, "opaque").await.reply(connection(
				"bank-1",
				"Example Bank",
				"synced",
			));
			listing(&mut api, "account/list").await.reply(accounts());
			wait_for(&mut tester, "Example Bank").await;
			let balance = api.session.setup().draft_untracked().unwrap().balance;
			assert!(balance.ends_with('+'), "still there, unseen: {balance:?}");

			press(&mut tester, &button("Continue")).await;
			let sent = create_the_rest(&mut api, &mut tester, &navigation).await;
			assert_eq!(count(&sent, "account/create"), 0);
		})
		.await;
}

/// On the web the bank's page replaces this one, so the answers in memory
/// are gone when the person comes back.
#[tokio::test]
async fn the_answers_survive_the_page_being_replaced() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = money(&mut api, true).await;
			api.session
				.setup()
				.edit(|draft| draft.account_name = "Joint".into());
			press(&mut tester, &button(En.setup_bank_link())).await;
			make_the_budget(&mut api).await;
			open_the_bank(&mut api, &mut tester, "opaque").await;
			drop(tester);
			let memory = api.session.setup();
			memory.draft.set(None);
			memory.link.set(Linking::default());

			let (mut tester, navigation) = mount(api.session.clone(), Create::bank_return());
			resize(&mut tester, 390.0, 2200.0);
			for _ in 0..3 {
				let request = api.next().await;
				match request.path.as_str() {
					"plaid/configured" => request.reply(json!(true)),
					"plaid/completeLink" => {
						request.reply(connection("bank-1", "Example Bank", "synced"));
					}
					"account/list" => request.reply(accounts()),
					other => panic!("unexpected request to {other}"),
				}
			}
			wait_for(&mut tester, "Example Bank").await;
			assert_eq!(address(&navigation), MONEY);
			let draft = memory.draft_untracked().unwrap();
			assert_eq!(draft.account_name, "Joint");
			assert_eq!(draft.tax, [TaxCountryAnswer::new("GB")]);
			assert_eq!(draft.progress.entity_id.as_deref(), Some("home"));
			assert_eq!(trip::TEST_STORAGE.with_borrow(Clone::clone), None);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn another_person_never_gets_the_answers_or_the_link() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = money(&mut api, true).await;
			press(&mut tester, &button(En.setup_bank_link())).await;
			make_the_budget(&mut api).await;
			open_the_bank(&mut api, &mut tester, "opaque").await;
			drop(tester);

			let mut other = Fixture::signed_out().await;
			let mut login = credentials("other-token");
			login.auth_user_id = "someone-else".into();
			other.session.sign_in(login);
			let (mut tester, _) = mount(other.session.clone(), Create::bank_return());
			resize(&mut tester, 390.0, 2200.0);
			other
				.expect(
					"plaid/configured",
					Some("other-token"),
					json!({"countryCode":"GB"}),
				)
				.await
				.reply(json!(true));
			wait_for(&mut tester, En.plaid_missing()).await;
			let draft = other.session.setup().draft_untracked().unwrap();
			assert_eq!(draft.progress.entity_id, None);
			assert_eq!(trip::TEST_STORAGE.with_borrow(Clone::clone), None);
			other.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_cancelled_link_leaves_the_account_to_type_by_hand() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = money(&mut api, true).await;
			press(&mut tester, &button(En.setup_bank_link())).await;
			make_the_budget(&mut api).await;
			open_the_bank(&mut api, &mut tester, "opaque").await;
			come_back(&mut tester, &navigation);
			completing(&mut api, "opaque").await.fail(400, json!({}));
			listing(&mut api, "plaid/listConnections")
				.await
				.reply(json!([]));
			wait_for(&mut tester, En.setup_bank_not_linked()).await;
			tester.find(&button(En.setup_bank_link())).unwrap();
			tester.find(&button(SKIP)).unwrap();
			absent(&tester, &button(En.plaid_finish()));
			absent(&tester, &button("Back to budget"));
			guard(&mut tester, "setup: a link cancelled");
			resize(&mut tester, 390.0, 2200.0);

			tester
				.enter_text(&Finder::label("Account name"), "Wallet")
				.unwrap();
			for key in ["2", "5"] {
				press(&mut tester, &button(key)).await;
			}
			press(&mut tester, &button("Continue")).await;
			let sent = create_the_rest(&mut api, &mut tester, &navigation).await;
			assert_eq!(count(&sent, "entity/create"), 0);
			let typed: Vec<_> = sent
				.iter()
				.filter(|(path, _)| path == "account/create")
				.map(|(_, body)| {
					(
						body["name"].clone(),
						body["currencyCode"].clone(),
						body["openingBalanceMinor"].clone(),
						body["entityId"].clone(),
					)
				})
				.collect();
			assert_eq!(
				typed,
				[(json!("Wallet"), json!("GBP"), json!(2_500), json!("home"))]
			);
		})
		.await;
}

#[tokio::test]
async fn trying_again_uses_the_same_budget() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = money(&mut api, true).await;
			press(&mut tester, &button(En.setup_bank_link())).await;
			make_the_budget(&mut api).await;
			// The bank's page could not be asked for.
			listing_link(&mut api).await.fail(400, json!({}));
			wait_for(&mut tester, En.setup_bank_not_opened()).await;
			assert_eq!(bank_link::continuation(&api.session, "home"), None);
			assert_eq!(trip::TEST_STORAGE.with_borrow(Clone::clone), None);

			press(&mut tester, &button(En.setup_bank_link())).await;
			open_the_bank(&mut api, &mut tester, "first").await;
			come_back(&mut tester, &navigation);
			completing(&mut api, "first").await.fail(400, json!({}));
			listing(&mut api, "plaid/listConnections")
				.await
				.reply(json!([]));
			wait_for(&mut tester, En.setup_bank_not_linked()).await;

			press(&mut tester, &button(En.setup_bank_link())).await;
			open_the_bank(&mut api, &mut tester, "second").await;
			come_back(&mut tester, &navigation);
			completing(&mut api, "second").await.reply(connection(
				"bank-1",
				"Example Bank",
				"synced",
			));
			listing(&mut api, "account/list").await.reply(accounts());
			wait_for(&mut tester, "Example Bank").await;
			api.quiet().await;
		})
		.await;
}

async fn listing_link(api: &mut Fixture) -> Request {
	api.expect(
		"plaid/createLinkToken",
		Some("test-token"),
		json!({"entityId":"home","returnTo":"setup"}),
	)
	.await
}

/// Coming back to the app without the return address, as when the browser
/// is closed by hand, still offers to finish.
#[tokio::test]
async fn finishing_by_hand_keeps_the_link_until_the_bank_is_done() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = money(&mut api, true).await;
			press(&mut tester, &button(En.setup_bank_link())).await;
			make_the_budget(&mut api).await;
			open_the_bank(&mut api, &mut tester, "opaque").await;
			tester.find(&Finder::text(En.setup_bank_waiting())).unwrap();
			press(&mut tester, &button(En.plaid_finish())).await;
			completing(&mut api, "opaque").await.fail(400, json!({}));
			listing(&mut api, "plaid/listConnections")
				.await
				.reply(json!([]));
			wait_for(&mut tester, En.setup_bank_unfinished()).await;

			press(&mut tester, &button(En.plaid_finish())).await;
			completing(&mut api, "opaque").await.reply(connection(
				"bank-1",
				"Example Bank",
				"synced",
			));
			listing(&mut api, "account/list").await.reply(accounts());
			wait_for(&mut tester, "Example Bank").await;
			api.quiet().await;
		})
		.await;
}

/// A completed link whose reply was lost is found, not linked twice.
#[tokio::test]
async fn a_link_that_worked_after_all_is_found() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = money(&mut api, true).await;
			press(&mut tester, &button(En.setup_bank_link())).await;
			make_the_budget(&mut api).await;
			open_the_bank(&mut api, &mut tester, "opaque").await;
			come_back(&mut tester, &navigation);
			completing(&mut api, "opaque").await.hang_up();
			listing(&mut api, "plaid/listConnections")
				.await
				.fail(503, json!({}));
			wait_for(&mut tester, En.setup_bank_unknown()).await;
			press(&mut tester, &button(En.plaid_finish())).await;
			completing(&mut api, "opaque").await.fail(400, json!({}));
			listing(&mut api, "plaid/listConnections")
				.await
				.reply(json!([connection("bank-1", "Example Bank", "synced")]));
			listing(&mut api, "account/list").await.reply(accounts());
			wait_for(&mut tester, "Example Bank").await;
			absent(&tester, &button(En.plaid_finish()));
			api.quiet().await;
		})
		.await;
}

/// A bank that is connected but could not be read is read again, not
/// connected a second time.
#[tokio::test]
async fn a_connected_bank_without_its_accounts_is_read_again() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = money(&mut api, true).await;
			press(&mut tester, &button(En.setup_bank_link())).await;
			make_the_budget(&mut api).await;
			open_the_bank(&mut api, &mut tester, "opaque").await;
			come_back(&mut tester, &navigation);
			completing(&mut api, "opaque").await.fail(400, json!({}));
			listing(&mut api, "plaid/listConnections")
				.await
				.reply(json!([connection("bank-1", "Example Bank", "failed")]));
			wait_for(&mut tester, En.setup_bank_unread()).await;
			absent(&tester, &button(En.setup_bank_link()));
			absent(&tester, &button(En.plaid_finish()));
			tester.find(&button(SKIP)).unwrap();
			guard(&mut tester, "setup: a bank connected but not read");
			resize(&mut tester, 390.0, 2200.0);
			press(&mut tester, &button(En.setup_bank_read_again())).await;
			api.expect(
				"plaid/syncConnection",
				Some("test-token"),
				json!({"connectionId":"bank-1"}),
			)
			.await
			.reply(connection("bank-1", "Example Bank", "synced"));
			listing(&mut api, "account/list").await.reply(accounts());
			wait_for(&mut tester, "£91.23").await;
			absent(&tester, &button(En.setup_bank_read_again()));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn pressing_twice_makes_one_budget_and_one_link() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = money(&mut api, true).await;
			let memory = api.session.setup();
			start(&api.session, &memory);
			start(&api.session, &memory);
			make_the_budget(&mut api).await;
			start(&api.session, &memory);
			// The rest of setup waits too.
			memory.edit(|draft| draft.currency = "USD".into());
			assert_eq!(memory.draft_untracked().unwrap().currency, "GBP");
			open_the_bank(&mut api, &mut tester, "opaque").await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_budget_whose_reply_was_lost_is_adopted() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = money(&mut api, true).await;
			press(&mut tester, &button(En.setup_bank_link())).await;
			let request = api.next().await;
			assert_eq!(request.path, "entity/create");
			let made = entity(&request.body);
			request.hang_up();
			wait_for(&mut tester, En.setup_bank_no_budget()).await;
			// It may be made, so its answers wait for it to be found.
			navigation.navigate(Create::new());
			tester.pump();
			tester
				.find(&Finder::aria_role(Role::Heading, "Your money today"))
				.unwrap();

			press(&mut tester, &button(En.setup_bank_link())).await;
			api.expect(
				"entity/list",
				Some("test-token"),
				json!({"includeArchived":null}),
			)
			.await
			.reply(json!([made]));
			open_the_bank(&mut api, &mut tester, "opaque").await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn the_first_step_is_closed_once_the_budget_exists() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = money(&mut api, true).await;
			press(&mut tester, &button(En.setup_bank_link())).await;
			make_the_budget(&mut api).await;
			open_the_bank(&mut api, &mut tester, "opaque").await;
			navigation.navigate(Create::new());
			tester.pump();
			tester
				.find(&Finder::aria_role(Role::Heading, "Your money today"))
				.unwrap();
			absent(&tester, &Finder::label("Budget name"));
			let memory = api.session.setup();
			let before = memory.draft_untracked().unwrap();
			memory.edit(|draft| {
				draft.name = "Other".into();
				draft.currency = "USD".into();
				draft.country = "US".into();
				draft.set_tax(vec![TaxCountryAnswer::new("US")]);
			});
			memory.edit(SetupDraft::say_tax_later);
			assert_eq!(memory.draft_untracked().unwrap(), before);
			api.quiet().await;
		})
		.await;
}

/// The first step's answers are checked before a budget is made from them.
#[tokio::test]
async fn an_unusable_first_step_is_fixed_before_anything_is_made() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = money(&mut api, true).await;
			api.session.setup().edit(|draft| draft.name = " ".into());
			press(&mut tester, &button(En.setup_bank_link())).await;
			tester.pump();
			assert_eq!(address(&navigation), "/entities/create");
			wait_for(
				&mut tester,
				"Give the budget a name, for example Household.",
			)
			.await;
			api.quiet().await;
		})
		.await;
}
