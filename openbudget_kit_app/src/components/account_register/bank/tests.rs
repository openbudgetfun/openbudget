//! Walks the real screens against a server that answers by path, with a
//! bank the test can change while they are open.
mod token;

use std::cell::RefCell;
use std::rc::Rc;

use leptoskit::prelude::View;
use leptoskit::reactive::Owner;
use leptoskit::remember::ScreenState;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use super::CHOOSE;
use super::CONNECT_MONZO;
use super::CONNECT_TOKEN;
use super::Context;
use super::DETAILS;
use super::TEST_BANK_FEEDS;
use crate::receipt_entry::TEST_OPENED;
use crate::routes::Accounts;
use crate::routes::ConnectMonzo;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::test_api::*;

const BACK: &str = "https://app.openbudget.test/banks/monzo";
const MONZO_PAGE: &str = "https://auth.monzo.test/?state=synthetic";

struct World {
	feeds: Vec<Value>,
	connection: Option<Value>,
	/// Whose setup tokens the server takes.
	hosts: Vec<&'static str>,
	/// The connections made with one.
	tokens: Vec<Value>,
	/// What comparing answers, first to last.
	checks: Vec<Value>,
	/// Paths that do not get through.
	down: Vec<&'static str>,
	/// Paths the server says no to, and how it says so.
	refused: Vec<&'static str>,
	refusal: &'static str,
	asked: Vec<(String, Value)>,
	budgets: Vec<Value>,
}

type Shared = Rc<RefCell<World>>;

fn budget(id: &str, name: &str) -> Value {
	json!({
		"id":id,"ownerId":"test-user","name":name,"kind":"individual","countryCode":"GB","baseCurrencyCode":"GBP",
		"timeZone":"UTC","accountingMode":"cash","fiscalYearEndMonth":12,"fiscalYearEndDay":31,
		"includeInNetWorth":true,"sortOrder":0,"createdAt":"2026-01-01","updatedAt":"2026-01-01",
	})
}

fn feed(link: Value) -> Value {
	json!({
		"id":"feed","entityId":"home","provider":"monzo","connectionId":"monzo-1","accountId":"bank",
		"institutionId":null,"name":"Monzo","kind":"checking","currencyCode":"GBP","balanceMinor":12_000,
		"balanceAt":"2026-12-02T09:00:00.000Z","asideMinor":null,"state":"linked","toReview":0,"held":0,
		"link":link,"mine":true,"lastReadAt":"2026-12-02T09:00:00.000Z",
	})
}

fn connection(status: &str, transactions: i64) -> Value {
	json!({
		"id":"monzo-1","entityId":"home","status":status,"mine":true,"transactions":transactions,"partial":false,
		"failing":false,"lastSyncedAt":null,"createdAt":"2026-12-02T09:00:00.000Z",
	})
}

fn check(difference: i64) -> Value {
	json!({
		"agrees":difference == 0,"adjustmentMinor":0,"bankMinor":12_000 + difference,"accountMinor":12_000,
		"differenceMinor":difference,"pendingMinor":0,"asideMinor":null,"balanceAt":"2026-12-02T09:00:00.000Z",
		"reconciledCount":if difference == 0 { 3 } else { 0 },"leftOpenCount":0,"gaps":[],"more":0,"unexplainedMinor":0,
	})
}

fn answer(world: &mut World, path: &str, body: &Value) -> Value {
	match path {
		"entity/list" => json!(world.budgets),
		"account/list" => json!([{
			"id":"bank","name":"Everyday","currencyCode":"GBP","entityId":"home","kind":"checking",
			"balanceSource":"transactions","balanceMinor":12_000,"onBudget":true,
		}]),
		"account/getBalances" => json!({
			"accountId":"bank","currencyCode":"GBP","balanceMinor":12_000,"clearedMinor":12_000,"unclearedMinor":0,
		}),
		"transaction/list" => json!({"items":[],"nextCursor":null}),
		"bankFeed/list" => json!(world.feeds),
		"bankFeed/update" => world.feeds[0].clone(),
		"bankFeed/banks" => {
			let bank = |id: &str, name: &str, ways: Value| json!({"id":id,"name":name,"website":null,"ways":ways});
			let mut banks = vec![
				bank("1", "Monzo", json!(["monzo", "file"])),
				bank("2", "Revolut", json!(["file"])),
			];
			banks.retain(|bank| {
				let query = body["query"].as_str().unwrap().to_lowercase();
				bank["name"]
					.as_str()
					.unwrap()
					.to_lowercase()
					.contains(&query)
			});
			json!({"banks":banks,"plaid":false})
		}
		"bankFeed/open" | "bankFeed/attach" | "bankFeed/unlink" => {
			let mut feeds = world.feeds.iter_mut();
			let Some(feed) = feeds.find(|feed| feed["id"] == body["feedId"]) else {
				return json!([]);
			};
			(feed["accountId"], feed["state"]) = match path {
				"bankFeed/unlink" => (Value::Null, json!("ignored")),
				"bankFeed/attach" => (body["accountId"].clone(), json!("linked")),
				_ => (json!("made"), json!("linked")),
			};
			feed.clone()
		}
		"simplefin/offer" => json!({"available":!world.hosts.is_empty(),"hosts":world.hosts}),
		"simplefin/connections" => json!(world.tokens),
		"simplefin/connect" | "simplefin/sync" => world.tokens[0].clone(),
		"simplefin/disconnect" => {
			world.tokens.clear();
			world.feeds.clear();
			Value::Null
		}
		"monzo/offer" => json!({"available":true,"redirectUrl":BACK}),
		"monzo/connections" => json!(world.connection.iter().collect::<Vec<_>>()),
		"monzo/start" => {
			json!({"connectionId":"monzo-1","url":MONZO_PAGE,"expiresAt":"2026-12-02T09:30:00.000Z"})
		}
		"monzo/complete" => connection("approving", 0),
		_ => json!([]),
	}
}

/// Opens `route` on a phone, with a server that answers from the world.
async fn open(route: impl Into<Route>, feeds: Vec<Value>) -> (WidgetTester, Navigation, Shared) {
	open_with(route, budget("home", "Household"), |world| world.feeds = feeds).await
}

/// As [`open`], for someone's `budget` in the world `set` makes.
async fn open_with(
	route: impl Into<Route>,
	budget: Value,
	set: impl FnOnce(&mut World),
) -> (WidgetTester, Navigation, Shared) {
	TEST_BANK_FEEDS.set(true);
	crate::navigation::TEST_WIDTH.set(390.0);
	let mut api = Fixture::new().await;
	api.session
		.remember_entities([serde_json::from_value(budget.clone()).unwrap()]);
	let mut world = World {
		feeds: Vec::new(),
		connection: None,
		hosts: Vec::new(),
		tokens: Vec::new(),
		checks: Vec::new(),
		down: Vec::new(),
		refused: Vec::new(),
		refusal: "ValidationException",
		asked: Vec::new(),
		budgets: vec![budget],
	};
	set(&mut world);
	let world = Rc::new(RefCell::new(world));
	let (mut tester, navigation) = mount(api.session.clone(), route);
	resize(&mut tester, 390.0, 844.0);
	let serving = world.clone();
	tokio::task::spawn_local(async move {
		loop {
			let request = api.next().await;
			// Comparing takes until the test has an answer for it.
			while request.path == "bankFeed/reconcile" && serving.borrow().checks.is_empty() {
				tokio::time::sleep(std::time::Duration::from_millis(1)).await;
			}
			let mut world = serving.borrow_mut();
			world
				.asked
				.push((request.path.clone(), request.body.clone()));
			if world.down.contains(&request.path.as_str()) {
				request.fail(503, json!({}));
			} else if world.refused.contains(&request.path.as_str()) {
				let refusal = json!({"code":world.refusal});
				request.fail(400, refusal);
			} else if request.path == "bankFeed/reconcile" {
				let check = world.checks.remove(0);
				request.reply(check);
			} else {
				let answer = answer(&mut world, &request.path, &request.body);
				request.reply(answer);
			}
		}
	});
	(tester, navigation, world)
}

/// Room for every step at once: only what is on screen can be found.
fn unroll(tester: &mut WidgetTester) {
	resize(tester, 390.0, 2_600.0);
}

fn account() -> Accounts {
	Accounts::for_account("home", Some("bank".into()))
}

/// What was asked of `path`, in order.
fn asked(world: &Shared, path: &str) -> Vec<Value> {
	world
		.borrow()
		.asked
		.iter()
		.filter(|(p, _)| p == path)
		.map(|(_, body)| body.clone())
		.collect()
}

#[tokio::test]
async fn an_account_says_how_its_bank_is_and_updates_now() {
	LocalSet::new()
		.run_until(async {
			let (mut tester, navigation, world) =
				open(account(), vec![feed(json!("working"))]).await;
			wait_for(
				&mut tester,
				&En.bank_line_updated(&super::display_date("2026-12-02")),
			)
			.await;
			press(&mut tester, &button(En.bank_line_update())).await;
			world.borrow_mut().feeds[0]["link"] = json!("ended");
			wait_for(&mut tester, En.bank_line_ended()).await;
			assert_eq!(asked(&world, "bankFeed/update"), [json!({"feedId":"feed"})]);
			absent(&tester, &button(En.bank_line_update()));
			// What comes after the button stays on the screen, however wide it is.
			for width in WIDTHS {
				resize(&mut tester, width, 844.0);
				let menu = tester.find(&button(En.bank_line_details())).unwrap();
				let end = menu.frame.x + menu.frame.width;
				assert!(end <= width, "it ends at {end} of {width}");
			}
			resize(&mut tester, 390.0, 844.0);
			press(&mut tester, &button(&En.bank_line_reconnect("Monzo"))).await;
			assert_eq!(
				navigation.current(),
				Route::Accounts(account().with_sheet(CONNECT_MONZO))
			);
		})
		.await;
}

#[tokio::test]
async fn an_account_with_no_bank_offers_to_connect_one() {
	LocalSet::new()
		.run_until(async {
			let (mut tester, navigation, world) = open(account(), Vec::new()).await;
			wait_for_widget(&mut tester, &button(En.bank_line_connect())).await;
			press(&mut tester, &button(En.bank_line_connect())).await;
			assert_eq!(
				navigation.current(),
				Route::Accounts(account().with_sheet(CHOOSE))
			);
			// Each bank says how it connects, before it is chosen.
			wait_for(&mut tester, En.bank_choose_auto()).await;
			for typed in ["r", "re", "revo"] {
				tester
					.enter_text(&Finder::label(En.bank_choose_search()), typed)
					.unwrap();
			}
			// The list stays up until the next one is here.
			for _ in 0..1_000 {
				if tester.find_all(&button("Monzo")).is_empty() {
					break;
				}
				absent(&tester, &Finder::text(En.bank_choose_loading()));
				tokio::time::sleep(std::time::Duration::from_millis(1)).await;
				tester.pump();
			}
			wait_gone(&mut tester, &button("Monzo")).await;
			wait_for_widget(&mut tester, &button("Revolut")).await;
			absent(&tester, &Finder::text(En.bank_choose_auto()));
			press(&mut tester, &button("Revolut")).await;
			wait_for(&mut tester, En.bank_choose_file_about()).await;
			absent(&tester, &Finder::text(En.bank_choose_monzo_about()));
			press(
				&mut tester,
				&button(&format!("Back to {}", En.bank_choose_back())),
			)
			.await;
			tester
				.enter_text(&Finder::label(En.bank_choose_search()), "")
				.unwrap();
			wait_for_widget(&mut tester, &button("Monzo")).await;
			let searches = asked(&world, "bankFeed/banks")
				.iter()
				.map(|body| body["query"].as_str().unwrap().to_owned())
				.collect::<Vec<_>>();
			assert_eq!(searches[..2], ["", "revo"], "asked once typing pauses");
			// A bank that is not listed has no name to put in the title.
			press(&mut tester, &button(En.bank_choose_unlisted())).await;
			wait_for(&mut tester, En.bank_choose_file_about()).await;
			wait_for(&mut tester, En.bank_choose_unlisted()).await;
			press(
				&mut tester,
				&button(&format!("Back to {}", En.bank_choose_back())),
			)
			.await;
			press(&mut tester, &button("Monzo")).await;
			wait_for(&mut tester, En.bank_choose_monzo_about()).await;
			press(&mut tester, &button(En.bank_choose_monzo())).await;
			assert_eq!(
				navigation.current(),
				Route::Accounts(account().with_sheet(CONNECT_MONZO))
			);
		})
		.await;
}

#[tokio::test]
async fn connecting_monzo_moves_on_by_itself() {
	LocalSet::new()
		.run_until(async {
			TEST_OPENED.with_borrow_mut(|opened| *opened = Some(Vec::new()));
			let (mut tester, navigation, world) =
				open(account().with_sheet(CONNECT_MONZO), Vec::new()).await;
			unroll(&mut tester);
			wait_for(&mut tester, BACK).await;
			press(&mut tester, &button(En.monzo_open())).await;
			wait_for(&mut tester, En.monzo_missing()).await;
			assert!(asked(&world, "monzo/start").is_empty());

			tester
				.enter_text(
					&Finder::label(En.monzo_client_id()),
					" oauth2client_example ",
				)
				.unwrap();
			tester
				.enter_text(&Finder::label(En.monzo_secret()), "mnzconf.example")
				.unwrap();
			world.borrow_mut().down = vec!["monzo/start"];
			press(&mut tester, &button(En.monzo_open())).await;
			wait_for(&mut tester, En.monzo_failed()).await;
			world.borrow_mut().down.clear();
			world.borrow_mut().connection = Some(connection("new", 0));
			press(&mut tester, &button(En.monzo_open())).await;
			wait_for(&mut tester, En.monzo_away()).await;
			let sent = json!({
				"entityId":"home","clientId":"oauth2client_example","clientSecret":"mnzconf.example",
				"accountId":"bank","connectionId":null,
			});
			assert_eq!(asked(&world, "monzo/start"), [sent.clone(), sent]);
			assert_eq!(
				TEST_OPENED.with_borrow_mut(Option::take).unwrap(),
				[MONZO_PAGE]
			);
			// The secret is gone from the screen, and stays gone.
			assert!(!tester.describe().contains("mnzconf.example"));
			press(&mut tester, &button(En.monzo_other_client())).await;
			wait_for(&mut tester, BACK).await;
			assert_eq!(
				tester
					.find(&Finder::label(En.monzo_secret()))
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("")
			);
			assert_eq!(
				tester
					.find(&Finder::label(En.monzo_client_id()))
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("")
			);
			drop(tester);

			// The person comes back, and approves in the Monzo app.
			let (mut tester, _, world) =
				open(account().with_sheet(CONNECT_MONZO), Vec::new()).await;
			world.borrow_mut().connection = Some(connection("approving", 0));
			wait_for(&mut tester, En.monzo_approve()).await;
			tester.find(&Finder::text(En.monzo_waiting())).unwrap();
			world.borrow_mut().connection = Some(connection("reading", 240));
			wait_for(&mut tester, &En.monzo_reading(240)).await;
			world.borrow_mut().feeds = vec![feed(json!("working"))];
			world.borrow_mut().connection = Some(connection("linked", 1_204));
			wait_for(&mut tester, &En.monzo_done(1_204)).await;
			wait_for_widget(&mut tester, &button(En.monzo_see_account())).await;
			let _ = navigation;
		})
		.await;
}

#[tokio::test]
async fn the_person_says_where_a_bank_account_goes() {
	LocalSet::new()
		.run_until(async {
			let mut loose = feed(json!("working"));
			(loose["accountId"], loose["state"]) = (Value::Null, json!("choose"));
			let route = Accounts::new("home").with_sheet(CONNECT_MONZO);
			let (mut tester, _, world) = open(route.clone(), Vec::new()).await;
			world.borrow_mut().connection = Some(connection("approving", 0));
			wait_for(&mut tester, En.monzo_approve()).await;
			world.borrow_mut().feeds = vec![loose.clone()];
			world.borrow_mut().connection = Some(connection("linked", 12));
			// Nothing leads away while the bank account is still being read.
			let title = Finder::text(&*En.bank_place_title("Monzo"));
			for _ in 0..1_000 {
				tester.pump();
				if !tester.find_all(&title).is_empty() {
					break;
				}
				absent(&tester, &button(En.monzo_see_account()));
				tokio::time::sleep(std::time::Duration::from_millis(1)).await;
			}
			wait_for(&mut tester, &En.bank_place_title("Monzo")).await;
			tester.find(&Finder::text(En.bank_place_about())).unwrap();
			absent(&tester, &button(En.monzo_see_account()));
			press(&mut tester, &button(&En.bank_place_to("Everyday"))).await;
			world.borrow_mut().feeds = vec![feed(json!("working"))];
			wait_for_widget(&mut tester, &button(En.monzo_see_account())).await;
			assert_eq!(
				asked(&world, "bankFeed/attach"),
				[json!({"feedId":"feed","accountId":"bank"})]
			);

			// Their only account is linked already, so there is none to match.
			loose["id"] = json!("other");
			let (mut tester, _, world) = open(route, vec![feed(json!("working")), loose]).await;
			world.borrow_mut().connection = Some(connection("linked", 12));
			wait_for_widget(&mut tester, &button(En.bank_place_new())).await;
			absent(&tester, &button(&En.bank_place_to("Everyday")));
			absent(&tester, &Finder::text(En.bank_place_about()));
		})
		.await;
}

#[tokio::test]
async fn a_joint_account_someone_else_connected_is_not_offered_again() {
	LocalSet::new()
		.run_until(async {
			let mut joint = feed(json!("working"));
			(joint["accountId"], joint["state"]) = (Value::Null, json!("choose"));
			(joint["name"], joint["alreadyUpdates"]) =
				(json!("Monzo joint account"), json!("bank"));
			let route = Accounts::new("home").with_sheet(CONNECT_MONZO);
			let (mut tester, _, world) = open(route, vec![joint.clone()]).await;
			world.borrow_mut().connection = Some(connection("linked", 12));
			wait_for(&mut tester, &En.bank_place_already("Monzo joint account")).await;
			tester
				.find(&Finder::text(&*En.bank_place_already_about("Everyday")))
				.unwrap();
			absent(&tester, &button(En.bank_place_new()));
			absent(&tester, &button(&En.bank_place_to("Everyday")));
			press(&mut tester, &button(En.bank_place_already_ok())).await;
			joint["state"] = json!("ignored");
			world.borrow_mut().feeds = vec![joint];
			wait_for_widget(&mut tester, &button(En.monzo_see_account())).await;
			assert_eq!(asked(&world, "bankFeed/unlink"), [json!({"feedId":"feed"})]);
			assert!(asked(&world, "bankFeed/open").is_empty());
		})
		.await;
}

#[tokio::test]
async fn a_second_person_can_connect_their_own_monzo() {
	LocalSet::new()
		.run_until(async {
			let route = Accounts::new("home").with_sheet(CONNECT_MONZO);
			let (mut tester, _, world) = open(route, vec![feed(json!("working"))]).await;
			unroll(&mut tester);
			let mut theirs = connection("linked", 12);
			theirs["mine"] = json!(false);
			world.borrow_mut().connection = Some(theirs);
			wait_for(&mut tester, En.monzo_theirs()).await;
			press(&mut tester, &button(En.monzo_own_too())).await;
			wait_for(&mut tester, BACK).await;
			tester
				.enter_text(&Finder::label(En.monzo_client_id()), "oauth2client_example")
				.unwrap();
			tester
				.enter_text(&Finder::label(En.monzo_secret()), "mnzconf.example")
				.unwrap();
			press(&mut tester, &button(En.monzo_open())).await;
			tokio::time::sleep(std::time::Duration::from_millis(20)).await;
			assert_eq!(
				asked(&world, "monzo/start"),
				[json!({
					"entityId":"home","clientId":"oauth2client_example","clientSecret":"mnzconf.example",
					"accountId":null,"connectionId":null,
				})],
				"it is a connection of their own, not a change to the other"
			);
		})
		.await;
}

#[tokio::test]
async fn reconcile_updates_compares_and_finishes_in_one_press() {
	LocalSet::new()
		.run_until(async {
			let (mut tester, _, world) = open(account(), vec![feed(json!("working"))]).await;
			wait_for_widget(&mut tester, &button(En.bank_line_update())).await;
			world.borrow_mut().checks = vec![check(0)];
			press(&mut tester, &button("Reconcile")).await;
			wait_for(&mut tester, &En.bank_check_agrees("Monzo")).await;
			tester
				.find(&Finder::text(&*En.bank_check_locked(3)))
				.unwrap();
			let steps = world
				.borrow()
				.asked
				.iter()
				.map(|(path, _)| path.clone())
				.collect::<Vec<_>>();
			let at = |path: &str| steps.iter().position(|step| step == path).unwrap();
			assert!(
				at("bankFeed/update") < at("bankFeed/reconcile"),
				"{steps:?}"
			);
			assert!(
				steps[at("bankFeed/update")..].contains(&"account/list".to_owned()),
				"the balances beside it are read again: {steps:?}"
			);
			assert_eq!(
				asked(&world, "bankFeed/reconcile"),
				[json!({"feedId":"feed","adjustMinor":null})]
			);
			press(&mut tester, &button("Done")).await;
			wait_gone(&mut tester, &button("Done")).await;
		})
		.await;
}

/// The open sheet says what came of it. Someone who closed it meanwhile is
/// told on the account instead.
#[tokio::test]
async fn what_reconciling_did_is_said_once() {
	LocalSet::new()
		.run_until(async {
			let said = format!(
				"{} {}",
				En.bank_check_agrees("Monzo"),
				En.bank_check_locked(3)
			);
			let route = account().with_sheet("reconcile");
			for stays in [true, false] {
				let (mut tester, _, world) =
					open(route.clone(), vec![feed(json!("working"))]).await;
				wait_for(&mut tester, &En.bank_check_comparing("Monzo")).await;
				if stays {
					world.borrow_mut().checks = vec![check(0)];
					wait_for(&mut tester, &En.bank_check_agrees("Monzo")).await;
					absent(&tester, &Finder::text(&*said));
				} else {
					press(&mut tester, &button("Close reconcile")).await;
					wait_gone(&mut tester, &button("Close reconcile")).await;
					world.borrow_mut().checks = vec![check(0)];
					wait_for(&mut tester, &said).await;
				}
			}
		})
		.await;
}

#[tokio::test]
async fn a_difference_is_shown_and_made_up_only_after_a_yes() {
	LocalSet::new()
		.run_until(async {
			let route = account().with_sheet("reconcile");
			let (mut tester, _, world) = open(route, vec![feed(json!("working"))]).await;
			let mut differs = check(-499);
			differs["gaps"] = json!([{
				"kind":"leftOut","id":"entry","date":"2026-12-01T00:00:00.000Z","description":"Market stall",
				"effectMinor":-500,
			}]);
			differs["unexplainedMinor"] = json!(1);
			let mut adjusted = check(0);
			adjusted["adjustmentMinor"] = json!(-499);
			world.borrow_mut().checks = vec![differs, adjusted];
			wait_for(&mut tester, "Market stall").await;
			let amount = super::budget_amount(-499, "GBP");
			tester
				.find(&Finder::text(
					&*En.bank_check_unexplained(&super::budget_amount(1, "GBP")),
				))
				.unwrap();
			press(&mut tester, &button(&En.bank_check_adjust(&amount))).await;
			wait_for(&mut tester, &En.bank_check_adjust_ask(&amount)).await;
			assert_eq!(
				asked(&world, "bankFeed/reconcile").len(),
				1,
				"nothing is added before a yes"
			);
			press(&mut tester, &button(En.bank_check_adjust_no())).await;
			press(&mut tester, &button(&En.bank_check_adjust(&amount))).await;
			press(&mut tester, &button(En.bank_check_adjust_yes())).await;
			wait_for(&mut tester, &En.bank_check_adjusted(&amount)).await;
			assert_eq!(
				asked(&world, "bankFeed/reconcile")[1],
				json!({"feedId":"feed","adjustMinor":-499})
			);
		})
		.await;
}

#[tokio::test]
async fn an_entry_left_open_leads_to_the_payment_it_might_be() {
	LocalSet::new()
		.run_until(async {
			let mut asks = feed(json!("working"));
			asks["toReview"] = json!(1);
			let route = account().with_sheet("reconcile");
			let (mut tester, navigation, world) = open(route, vec![asks]).await;
			let mut unsure = check(0);
			unsure["leftOpenCount"] = json!(1);
			world.borrow_mut().checks = vec![unsure];
			wait_for(&mut tester, &En.bank_check_agrees("Monzo")).await;
			tester
				.find(&Finder::text(&*En.bank_check_left_open(1)))
				.unwrap();
			tester.find(&button("Done")).unwrap();
			// The account behind the sheet has a button of the same name.
			press(&mut tester, &Finder::test_id("bank-check-review")).await;
			assert_eq!(
				navigation.current(),
				Route::Accounts(account().with_sheet(DETAILS))
			);
		})
		.await;
}

/// The bank's own update would otherwise be called someone else's change,
/// and the balances beside the sheet would stay behind until it closes.
#[tokio::test]
async fn newer_figures_wait_only_for_a_sheet_with_a_draft() {
	LocalSet::new()
		.run_until(async {
			let api = Fixture::new().await;
			let waits = |route: Accounts, linked: &Value| {
				let owner = Owner::new();
				let screen = owner.with(ScreenState::new);
				let mut waits = false;
				owner.with(|| {
					screen.provide();
					screen.build(|| {
						let ctx = Context {
							navigation: Navigation::new(route.clone()),
							accounts: super::super::BudgetAccounts::for_budget(
								&api.session,
								"home",
							),
							memory: api.session.register_memory().for_budget("home"),
							session: api.session.clone(),
							route,
						};
						super::Banks::of(&ctx)
							.put(serde_json::from_value(linked.clone()).unwrap());
						waits = super::drafting(&ctx);
						View()
					});
				});
				waits
			};
			let linked = feed(json!("working"));
			assert!(!waits(account(), &linked));
			for sheet in [CHOOSE, CONNECT_MONZO, CONNECT_TOKEN, DETAILS, "reconcile"] {
				assert!(!waits(account().with_sheet(sheet), &linked), "{sheet}");
			}
			for sheet in ["add", "transfer", "import", "account"] {
				assert!(waits(account().with_sheet(sheet), &linked), "{sheet}");
			}
			// Without a bank to ask, the balance is typed from a statement.
			let mut elsewhere = linked;
			elsewhere["accountId"] = json!("another");
			assert!(waits(account().with_sheet("reconcile"), &elsewhere));
			elsewhere["accountId"] = Value::Null;
			assert!(waits(
				Accounts::new("home").with_sheet("reconcile"),
				&elsewhere
			));
		})
		.await;
}

#[tokio::test]
async fn a_bank_that_cannot_be_reached_still_leaves_ways_to_reconcile() {
	LocalSet::new()
		.run_until(async {
			let route = account().with_sheet("reconcile");
			let (mut tester, _, world) = open(route, vec![feed(json!("working"))]).await;
			world.borrow_mut().down = vec!["bankFeed/update"];
			wait_for(&mut tester, &En.bank_check_no_update("Monzo")).await;
			assert!(
				asked(&world, "bankFeed/reconcile").is_empty(),
				"an old balance is not compared unasked"
			);
			world.borrow_mut().checks = vec![check(0)];
			press(&mut tester, &button(En.bank_check_last())).await;
			wait_for(&mut tester, &En.bank_check_agrees("Monzo")).await;
		})
		.await;
	LocalSet::new()
		.run_until(async {
			let route = account().with_sheet("reconcile");
			let (mut tester, _, world) = open(route, vec![feed(json!("ended"))]).await;
			wait_for_widget(&mut tester, &button(&En.bank_line_reconnect("Monzo"))).await;
			assert!(asked(&world, "bankFeed/update").is_empty());
			press(&mut tester, &button(En.bank_check_statement())).await;
			wait_for(&mut tester, "What does your bank say the balance is?").await;
		})
		.await;
}

#[tokio::test]
async fn back_from_monzo_the_code_is_spent_once_and_leaves_the_address() {
	LocalSet::new()
		.run_until(async {
			let back = ConnectMonzo {
				code: Some("synthetic-code".into()),
				state: Some("synthetic-state".into()),
			};
			let printed = format!("{:?}", Route::from(back.clone()));
			assert!(!printed.contains("synthetic"), "{printed}");
			let (mut tester, navigation, world) = open(back.clone(), Vec::new()).await;
			world.borrow_mut().connection = Some(connection("approving", 0));
			wait_for(&mut tester, En.monzo_approve()).await;
			assert_eq!(
				asked(&world, "monzo/complete"),
				[json!({"state":"synthetic-state","code":"synthetic-code"})]
			);
			assert_eq!(
				navigation.current(),
				Route::Accounts(Accounts::new("home").with_sheet(CONNECT_MONZO))
			);

			// The secret was wrong. The code is spent, so it leaves as well, and
			// opening the page again sends nothing.
			let (mut tester, navigation, world) = open(back.clone(), Vec::new()).await;
			world.borrow_mut().refused.push("monzo/complete");
			wait_for(&mut tester, En.monzo_return_stale()).await;
			let Route::ConnectMonzo(left) = navigation.current() else {
				panic!("{:?}", navigation.current());
			};
			assert_eq!(left.code, None);
			assert_ne!(left.state, back.state);
			assert_eq!(asked(&world, "monzo/complete").len(), 1);
			let (mut tester, _, world) = open(left, Vec::new()).await;
			wait_for(&mut tester, En.monzo_return_stale()).await;
			assert!(asked(&world, "monzo/complete").is_empty());

			// Monzo said no, so there is no code. Starting again shows the steps.
			let (mut tester, navigation, world) =
				open(ConnectMonzo { code: None, ..back }, Vec::new()).await;
			wait_for(&mut tester, En.monzo_return_stale()).await;
			assert!(asked(&world, "monzo/complete").is_empty());
			press(&mut tester, &button(En.monzo_return_again())).await;
			wait_for(&mut tester, En.monzo_free()).await;
			assert_eq!(
				navigation.current(),
				Route::Accounts(Accounts::new("home").with_sheet(CONNECT_MONZO))
			);
		})
		.await;
}

#[tokio::test]
async fn the_steps_have_an_address_of_their_own() {
	LocalSet::new()
		.run_until(async {
			// The person's only budget opens at once.
			let (mut tester, navigation, _) = open(ConnectMonzo::default(), Vec::new()).await;
			unroll(&mut tester);
			wait_for(&mut tester, En.monzo_free()).await;
			assert_eq!(
				navigation.current(),
				Route::Accounts(Accounts::new("home").with_sheet(CONNECT_MONZO))
			);
			for part in [
				En.monzo_field_name_value(),
				En.monzo_field_confidentiality_value(),
				BACK,
				En.monzo_client_seen(),
				En.monzo_keys_kept(),
				En.monzo_approve_seen(),
			] {
				assert!(
					!tester.query_all_by_text(part).is_empty(),
					"{part}\n{}",
					tester.describe()
				);
			}
			TEST_OPENED.with_borrow_mut(|opened| *opened = Some(Vec::new()));
			press(&mut tester, &link(En.monzo_open_developers())).await;
			tokio::time::sleep(std::time::Duration::from_millis(20)).await;
			assert_eq!(
				TEST_OPENED.with_borrow_mut(Option::take).unwrap(),
				["https://developers.monzo.com/"]
			);

			// With more than one, they say which it is for.
			let (mut tester, navigation, world) = open(ConnectMonzo::default(), Vec::new()).await;
			world.borrow_mut().budgets.push(budget("shop", "Side shop"));
			wait_for(&mut tester, En.monzo_choose_budget()).await;
			assert_eq!(
				navigation.current(),
				Route::ConnectMonzo(ConnectMonzo::default())
			);

			// Signed out, it asks for that first and keeps the address.
			let api = Fixture::signed_out().await;
			let (mut tester, navigation) = mount(api.session.clone(), ConnectMonzo::default());
			wait_for(&mut tester, "Forgot your password?").await;
			assert_eq!(
				navigation.current(),
				Route::ConnectMonzo(ConnectMonzo::default())
			);
		})
		.await;
}

/// What a person reads in the form and what a connected AI reads to them
/// are the same steps, in the same words.
#[test]
fn the_guide_says_what_the_form_says() {
	let guide = include_str!("../../../../../docs/connect/monzo.md");
	let steps = [
		En.monzo_step_sign_in(),
		En.monzo_step_client(),
		En.monzo_step_keys(),
		En.monzo_step_open(),
		En.monzo_step_approve(),
	];
	let mut rest = guide;
	for (index, step) in steps.iter().enumerate() {
		let heading = format!("\n## {}. {step}\n", index + 1);
		rest = rest
			.split_once(&heading)
			.unwrap_or_else(|| panic!("{heading:?} is missing or out of order"))
			.1;
	}
	for (name, value) in [
		(En.monzo_field_name(), En.monzo_field_name_value()),
		(En.monzo_field_logo(), En.monzo_field_logo_value()),
		(
			En.monzo_field_redirect(),
			"https://openbudget.fun/banks/monzo",
		),
		(
			En.monzo_field_description(),
			En.monzo_field_description_value(),
		),
		(
			En.monzo_field_confidentiality(),
			En.monzo_field_confidentiality_value(),
		),
	] {
		let row = guide
			.lines()
			.find(|line| line.starts_with(&format!("| {name} ")))
			.expect(name);
		assert!(row.contains(value), "{row}");
	}
	// Every word to pick or type at Monzo is in both.
	for text in [
		En.monzo_sign_in_how(),
		En.monzo_sign_in_approve(),
		En.monzo_sign_in_seen(),
		En.monzo_client_how(),
		En.monzo_client_submit(),
		En.monzo_keys_how(),
		En.monzo_approve_how(),
	] {
		for quoted in text.split('“').skip(1) {
			let quoted = quoted.split_once('”').expect(text).0;
			assert!(
				guide.contains(&format!("“{quoted}”")),
				"the guide does not say “{quoted}”"
			);
		}
	}
	for said in [En.monzo_open(), En.monzo_other_client()] {
		assert!(
			guide.contains(&format!("“{said}”")),
			"the guide does not say “{said}”"
		);
	}
	assert!(guide.contains("Never paste your Monzo client secret into a chat"));
	assert!(guide.contains(En.monzo_free()));
}
