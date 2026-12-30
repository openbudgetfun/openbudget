//! Connecting banks with a setup token.
use leptoskit::native::Role;

use super::*;
use crate::components::calm_forms::press_enter_in;
use crate::routes::ConnectToken;

const BRIDGE: &str = "bridge.simplefin.org";
const LUNCH: &str = "lunchflow.app";
/// Made up, and not even the right shape.
const PASTED: &str = "one-time example";

fn token(status: &str, transactions: i64) -> Value {
	json!({
		"id":"token-1","entityId":"home","host":BRIDGE,"status":status,"mine":true,"transactions":transactions,
		"problems":[],"failing":false,"requestsLeft":9,"lastSyncedAt":null,"nextSyncAt":null,
		"createdAt":"2026-12-02T09:00:00.000Z",
	})
}

/// A bank account seen through that connection, which has no place yet.
fn found(id: &str, name: &str) -> Value {
	let mut found = feed(json!("working"));
	for (key, value) in [
		("id", json!(id)),
		("name", json!(name)),
		("provider", json!("simplefin")),
		("connectionId", json!("token-1")),
		("accountId", Value::Null),
		("kind", json!("")),
		("state", json!("choose")),
	] {
		found[key] = value;
	}
	found
}

/// The same, updating the person's own account.
fn linked(name: &str) -> Value {
	let mut linked = found("feed", name);
	(linked["accountId"], linked["state"]) = (json!("bank"), json!("linked"));
	linked
}

fn american() -> Value {
	let mut budget = budget("home", "Household");
	budget["countryCode"] = json!("US");
	budget
}

fn form() -> Accounts {
	Accounts::new("home").with_sheet(CONNECT_TOKEN)
}

/// Opens the form with room for all of it, where `hosts`' tokens are taken.
async fn open_form(
	hosts: &[&'static str],
	set: impl FnOnce(&mut World),
) -> (WidgetTester, Navigation, Shared) {
	let (mut tester, navigation, world) = open_with(form(), american(), |world| {
		world.hosts = hosts.to_vec();
		set(world);
	})
	.await;
	unroll(&mut tester);
	(tester, navigation, world)
}

fn typed(tester: &WidgetTester) -> Option<String> {
	let field = tester.find(&Finder::label(En.bank_token_field())).unwrap();
	field.props.value.clone()
}

fn paste(tester: &mut WidgetTester, text: &str) {
	tester
		.enter_text(&Finder::label(En.bank_token_field()), text)
		.unwrap();
}

/// How far down the screen `text` starts.
fn top(tester: &WidgetTester, text: &str) -> f32 {
	let finder = Finder::text(text);
	tester
		.find(&finder)
		.unwrap_or_else(|error| panic!("{text}: {error:?}\n{}", tester.describe()))
		.frame
		.y
}

/// Waits until `path` has been asked, and for the screen to show it.
async fn wait_asked(tester: &mut WidgetTester, world: &Shared, path: &str) {
	for _ in 0..400 {
		if !asked(world, path).is_empty() {
			tokio::time::sleep(std::time::Duration::from_millis(40)).await;
			tester.pump();
			return;
		}
		tokio::time::sleep(std::time::Duration::from_millis(5)).await;
		tester.pump();
	}
	panic!("{path} was not asked\n{}", tester.describe());
}

fn says(tester: &WidgetTester, text: &str) {
	assert!(
		!tester.query_all_by_text(text).is_empty(),
		"{text}\n{}",
		tester.describe()
	);
}

/// The pages that pressing the link `name` opens.
async fn opened(tester: &mut WidgetTester, name: &str) -> Vec<String> {
	TEST_OPENED.with_borrow_mut(|opened| *opened = Some(Vec::new()));
	press(tester, &link(name)).await;
	tokio::time::sleep(std::time::Duration::from_millis(20)).await;
	TEST_OPENED.with_borrow_mut(Option::take).unwrap()
}

#[tokio::test]
async fn a_token_is_sent_once_and_forgotten() {
	LocalSet::new()
		.run_until(async {
			let (mut tester, navigation, world) = open_form(&[BRIDGE], |_| ()).await;
			wait_for(&mut tester, En.bank_token_pays()).await;
			press(&mut tester, &button(En.bank_token_connect())).await;
			wait_for(&mut tester, En.bank_token_empty()).await;
			assert!(asked(&world, "simplefin/connect").is_empty());

			// Refused: used before, or not all of it.
			world.borrow_mut().refused = vec!["simplefin/connect"];
			paste(&mut tester, &format!("  {PASTED}\n"));
			press(&mut tester, &button(En.bank_token_connect())).await;
			wait_for(&mut tester, En.bank_token_refused()).await;
			let sent = json!({"entityId":"home","token":PASTED,"connectionId":null});
			assert_eq!(asked(&world, "simplefin/connect"), [sent.clone()]);
			assert_eq!(typed(&tester).as_deref(), Some(""));
			press(&mut tester, &button(En.bank_token_connect())).await;
			wait_for(&mut tester, En.bank_token_empty()).await;
			assert_eq!(asked(&world, "simplefin/connect").len(), 1);

			// No answer: it may have been used all the same.
			world.borrow_mut().refused.clear();
			world.borrow_mut().down = vec!["simplefin/connect"];
			paste(&mut tester, PASTED);
			press(&mut tester, &button(En.bank_token_connect())).await;
			wait_for(&mut tester, En.bank_token_unsure()).await;
			assert_eq!(typed(&tester).as_deref(), Some(""));

			world.borrow_mut().down.clear();
			paste(&mut tester, PASTED);
			world.borrow_mut().tokens = vec![token("reading", 0)];
			press_enter_in(&mut tester, En.bank_token_field());
			wait_for(&mut tester, &En.bank_token_reading(0)).await;
			assert_eq!(asked(&world, "simplefin/connect")[2], sent);
			assert!(!tester.describe().contains(PASTED));
			assert_eq!(navigation.current(), Route::Accounts(form()));

			// It moves on by itself, and asks nothing before it has it all.
			world.borrow_mut().feeds = vec![found("one", "Example Bank Current")];
			world.borrow_mut().tokens = vec![token("reading", 240)];
			wait_for(&mut tester, &En.bank_token_reading(240)).await;
			absent(&tester, &button(En.bank_place_new()));
			world.borrow_mut().tokens = vec![token("linked", 1_204)];
			wait_for(&mut tester, &En.bank_token_linked(1_204)).await;
			wait_for(&mut tester, &En.bank_place_title("Example Bank Current")).await;
		})
		.await;
}

/// Closing the sheet forgets what was typed in it.
#[tokio::test]
async fn a_token_that_was_not_sent_goes_with_the_sheet() {
	LocalSet::new()
		.run_until(async {
			let (mut tester, navigation, world) = open_form(&[BRIDGE], |_| ()).await;
			wait_for(&mut tester, En.bank_token_pays()).await;
			paste(&mut tester, PASTED);
			assert_eq!(typed(&tester).as_deref(), Some(PASTED));
			press(&mut tester, &button(En.bank_token_close())).await;
			wait_gone(&mut tester, &button(En.bank_token_close())).await;
			navigation.navigate(form());
			wait_for(&mut tester, En.bank_token_pays()).await;
			assert_eq!(typed(&tester).as_deref(), Some(""));
			assert!(asked(&world, "simplefin/connect").is_empty());
		})
		.await;
}

#[tokio::test]
async fn a_person_says_what_each_bank_account_is() {
	LocalSet::new()
		.run_until(async {
			let (mut tester, navigation, world) = open_form(&[BRIDGE], |world| {
				world.tokens = vec![token("linked", 12)];
				world.feeds = vec![found("one", "Current"), found("two", "Rainy day")];
			})
			.await;
			wait_for(&mut tester, &En.bank_place_title("Current")).await;
			absent(&tester, &button(En.monzo_see_account()));
			// One question at a time.
			absent(&tester, &Finder::text(&*En.bank_place_title("Rainy day")));
			assert!(top(&tester, "Rainy day") < top(&tester, En.bank_token_next()));

			// Their own account changes only after a yes.
			let to = button(&En.bank_place_to("Everyday"));
			press(&mut tester, &to).await;
			let ask = En.bank_token_confirm("Current", "Everyday");
			wait_for(&mut tester, &ask).await;
			says(
				&tester,
				&En.bank_token_confirm_about("Everyday", "Current account"),
			);
			assert!(asked(&world, "bankFeed/attach").is_empty());
			press(&mut tester, &button(En.bank_token_confirm_no())).await;
			wait_gone(&mut tester, &Finder::text(&*ask)).await;
			press(&mut tester, &to).await;
			press(&mut tester, &button(En.bank_token_confirm_yes())).await;
			wait_gone(&mut tester, &Finder::text(&*ask)).await;
			assert_eq!(
				asked(&world, "bankFeed/attach"),
				[json!({"feedId":"one","accountId":"bank","confirmed":true})]
			);

			// A new one needs its type, which nothing guesses.
			wait_for(&mut tester, &En.bank_place_title("Rainy day")).await;
			absent(&tester, &to);
			press(&mut tester, &button(En.bank_place_new())).await;
			wait_for(&mut tester, En.bank_token_kind()).await;
			says(&tester, &En.bank_token_kind_why("SimpleFIN Bridge"));
			let make = tester.find(&button(En.bank_token_make())).unwrap();
			assert_eq!(make.props.enabled, Some(false));
			says(&tester, En.bank_token_kind_first());
			let kinds = super::super::token::types().collect::<Vec<_>>();
			assert_eq!(kinds.len(), 8, "as many as the server takes");
			let radio = |name: &'static str| Finder::aria_role(Role::Radio, name);
			let (usual, rarer): (Vec<_>, Vec<_>) = kinds.into_iter().partition(|(kind, ..)| {
				use openbudget_api::AccountKind::*;
				matches!(kind, Checking | Savings | CreditCard | Investment)
			});
			for (_, name, _) in &usual {
				assert!(tester.find(&radio(name)).is_ok(), "{name}");
			}
			assert_eq!(marks_line_up(&tester, En.bank_token_kind()).len(), 4);
			// The rest are one tap away, and a chosen one stays named.
			absent(&tester, &radio(rarer[0].1));
			press(&mut tester, &button(En.bank_token_kind_more())).await;
			for (_, name, _) in &rarer {
				assert!(tester.find(&radio(name)).is_ok(), "{name}");
			}
			press(&mut tester, &radio(rarer[0].1)).await;
			wait_gone(&mut tester, &radio(rarer[0].1)).await;
			says(&tester, rarer[0].1);
			assert!(asked(&world, "bankFeed/open").is_empty());
			press(&mut tester, &radio(usual[1].1)).await;
			press(&mut tester, &button(En.bank_token_make())).await;
			wait_for_widget(&mut tester, &button(En.monzo_see_account())).await;
			assert_eq!(
				asked(&world, "bankFeed/open"),
				[json!({"feedId":"two","kind":"savings"})]
			);
			says(&tester, &En.bank_token_updates("Everyday"));
			press(&mut tester, &button(En.monzo_see_account())).await;
			assert_eq!(navigation.current(), Route::Accounts(account()));
		})
		.await;
}

/// A refused place is said where it was chosen, and nothing is lost.
#[tokio::test]
async fn an_account_that_cannot_be_made_can_be_tried_again() {
	LocalSet::new()
		.run_until(async {
			let (mut tester, _, world) = open_form(&[BRIDGE], |world| {
				world.tokens = vec![token("linked", 12)];
				world.feeds = vec![found("one", "Current")];
				world.refused = vec!["bankFeed/open"];
			})
			.await;
			press(&mut tester, &button(En.bank_place_new())).await;
			let checking = super::super::token::types().next().unwrap().1;
			press(&mut tester, &Finder::aria_role(Role::Radio, checking)).await;
			press(&mut tester, &button(En.bank_token_make())).await;
			wait_for(&mut tester, En.bank_link_refused()).await;
			assert!(
				top(&tester, En.bank_link_refused())
					> top(&tester, &En.bank_place_title("Current"))
			);
			world.borrow_mut().refused.clear();
			press(&mut tester, &button(En.bank_token_make())).await;
			wait_for_widget(&mut tester, &button(En.monzo_see_account())).await;
			assert_eq!(asked(&world, "bankFeed/open").len(), 2);
		})
		.await;
}

#[tokio::test]
async fn a_problem_with_one_bank_is_beside_that_bank() {
	LocalSet::new()
		.run_until(async {
			let problem = |kind: &str, name: Value, message: &str| json!({"kind":kind,"name":name,"message":message});
			let (mut tester, navigation, _) = open_with(
				account(),
				american(),
				|world| {
					let mut token = token("linked", 12);
					token["problems"] = json!([
						problem("signIn", json!("Example Bank"), "Sign in **here** [now](https://example.test)"),
						problem("unsupported", json!("Air miles"), "XMILES"),
						problem("provider", Value::Null, "Maintenance on Sunday"),
					]);
					let mut other = found("two", "Other Bank Savings");
					other["state"] = json!("ignored");
					world.hosts = vec![BRIDGE];
					world.tokens = vec![token];
					world.feeds = vec![linked("Example Bank Current"), other];
				},
			)
			.await;
			// The account it feeds says so, and leads to more.
			let sign_in = En.bank_token_sign_in("Example Bank", "SimpleFIN Bridge");
			wait_for(&mut tester, &sign_in).await;
			press(&mut tester, &button(En.bank_token_see())).await;
			assert_eq!(
				navigation.current(),
				Route::Accounts(account().with_sheet(CONNECT_TOKEN))
			);
			unroll(&mut tester);
			let connected = En.bank_token_linked(12);
			wait_for(&mut tester, &connected).await;

			// Under the connection, or under the bank it is about.
			let order = [
				&*connected,
				"Air miles",
				En.bank_token_unsupported(),
				"Maintenance on Sunday",
				// The provider's words are shown as they are, not as markup.
				"Sign in **here** [now](https://example.test)",
				"Other Bank Savings",
				En.bank_token_unused(),
			]
			.map(|text| (top(&tester, text), text));
			assert!(order.is_sorted_by(|a, b| a.0 < b.0), "{order:?}");
			absent(&tester, &Finder::text("XMILES"));
		})
		.await;
}

#[tokio::test]
async fn an_ended_connection_takes_a_new_token() {
	LocalSet::new()
		.run_until(async {
			let ended = En.bank_token_ended("SimpleFIN Bridge");
			let (mut tester, _, world) = open_form(&[LUNCH, BRIDGE], |world| {
				let mut feed = linked("Current");
				feed["link"] = json!("ended");
				world.tokens = vec![token("ended", 12)];
				world.feeds = vec![feed];
			})
			.await;
			wait_for_widget(&mut tester, &button(En.bank_token_renew())).await;
			says(&tester, &ended);
			absent(&tester, &Finder::label(En.bank_token_field()));
			press(&mut tester, &button(En.bank_token_renew())).await;
			wait_for_widget(&mut tester, &Finder::label(En.bank_token_field())).await;
			says(&tester, &En.bank_token_open("SimpleFIN Bridge"));
			// It is the same company's, so there is no choice of another.
			absent(&tester, &Finder::label(En.bank_token_which()));
			absent(&tester, &link(&En.bank_token_open("Lunch Flow")));

			// Going back empties the box.
			paste(&mut tester, PASTED);
			press(&mut tester, &button(En.bank_token_keep_as_is())).await;
			press(&mut tester, &button(En.bank_token_renew())).await;
			wait_for_widget(&mut tester, &Finder::label(En.bank_token_field())).await;
			assert_eq!(typed(&tester).as_deref(), Some(""));

			paste(&mut tester, PASTED);
			world.borrow_mut().tokens = vec![token("linked", 14)];
			press(&mut tester, &button(En.bank_token_connect())).await;
			wait_for(&mut tester, &En.bank_token_linked(14)).await;
			assert_eq!(
				asked(&world, "simplefin/connect"),
				[json!({"entityId":"home","token":PASTED,"connectionId":"token-1"})]
			);
			drop(tester);

			// Only whoever connected it can go on with it.
			let (mut tester, ..) = open_form(&[BRIDGE], |world| {
				let mut theirs = token("ended", 12);
				theirs["mine"] = json!(false);
				world.tokens = vec![theirs];
			})
			.await;
			wait_for(&mut tester, &En.bank_token_ended_other("SimpleFIN Bridge")).await;
			says(&tester, En.bank_token_theirs());
			absent(&tester, &button(En.bank_token_renew()));
			// The budget is this person's own, so they can still end it.
			tester.find(&button(En.bank_link_disconnect())).unwrap();
		})
		.await;
}

#[tokio::test]
async fn each_way_a_connection_can_be_is_explained() {
	let company = "SimpleFIN Bridge";
	let waits = |status: &str, left: i64, failing: bool| {
		let mut token = token(status, 12);
		(token["requestsLeft"], token["failing"]) = (json!(left), json!(failing));
		token
	};
	for (token, said, update) in [
		(
			waits("reading", 0, false),
			vec![En.bank_token_reading(12), En.bank_token_tomorrow(company)],
			None,
		),
		(
			waits("reading", 3, true),
			vec![En.bank_token_reading(12), En.bank_token_failing().into()],
			None,
		),
		(
			waits("linked", 3, false),
			vec![
				En.bank_token_linked(12),
				En.bank_token_linked_about().into(),
			],
			Some(true),
		),
		(
			waits("linked", 0, false),
			vec![En.bank_token_linked(12), En.bank_token_spent(company)],
			Some(false),
		),
		(
			waits("linked", 3, true),
			vec![En.bank_token_linked(12), En.bank_token_failing().into()],
			Some(true),
		),
		(
			waits("lapsed", 3, false),
			vec![En.bank_token_lapsed(company)],
			Some(true),
		),
		// One a newer server knows.
		(
			waits("resting", 3, false),
			vec![En.bank_token_unknown().into()],
			None,
		),
	] {
		LocalSet::new()
			.run_until(async {
				let (mut tester, _, world) =
					open_form(&[BRIDGE], |world| world.tokens = vec![token.clone()]).await;
				for said in said {
					wait_for(&mut tester, &said).await;
				}
				let found = tester.find_all(&button(En.bank_line_update()));
				let usable = found
					.first()
					.map(|update| update.props.enabled != Some(false));
				assert_eq!(usable, update, "{token}");
				if usable == Some(true) {
					press(&mut tester, &button(En.bank_line_update())).await;
					wait_asked(&mut tester, &world, "simplefin/sync").await;
					assert_eq!(
						asked(&world, "simplefin/sync"),
						[json!({"connectionId":"token-1"})]
					);
				}
				tester.find(&button(En.bank_token_another())).unwrap();
			})
			.await;
	}
}

/// What can only be put right at the company comes with one way there,
/// however many accounts it stands in the way of, for whoever can use it.
#[tokio::test]
async fn the_company_is_one_press_away_when_only_it_can_help() {
	let is = |status: &str, problem: Option<&str>| {
		let mut token = token(status, 12);
		if let Some(kind) = problem {
			token["problems"] = json!([{"kind":kind,"name":"Example Bank","message":""}]);
		}
		token
	};
	let with = |mut token: Value, key: &str, value: Value| {
		token[key] = value;
		token
	};
	for (token, leads) in [
		(is("linked", Some("signIn")), true),
		(is("lapsed", None), true),
		(is("ended", None), true),
		(is("linked", None), false),
		(is("linked", Some("bank")), false),
		(
			with(is("linked", Some("signIn")), "mine", json!(false)),
			false,
		),
		(with(is("lapsed", None), "mine", json!(false)), false),
		(with(is("ended", None), "mine", json!(false)), false),
		// There is no page to send the person to.
		(
			with(is("lapsed", None), "host", json!("bank.example")),
			false,
		),
	] {
		LocalSet::new()
			.run_until(async {
				let (mut tester, ..) = open_form(&[BRIDGE], |world| {
					let mut second = found("two", "Example Bank Savings");
					second["state"] = json!("ignored");
					world.tokens = vec![token.clone()];
					world.feeds = vec![linked("Example Bank Current"), second];
				})
				.await;
				wait_for(&mut tester, "Example Bank Savings").await;
				let name = En.bank_token_open("SimpleFIN Bridge");
				if leads {
					assert_eq!(tester.find_all(&link(&name)).len(), 1, "{token}");
					assert_eq!(
						opened(&mut tester, &name).await,
						["https://bridge.simplefin.org/simplefin/create"]
					);
				} else {
					assert!(tester.find_all(&link(&name)).is_empty(), "{token}");
					absent(&tester, &link(&En.bank_token_open("bank.example")));
				}
			})
			.await;
	}
}

#[tokio::test]
async fn what_only_this_person_can_put_right_is_over_their_accounts() {
	for (status, link, act) in [
		("lapsed", "failing", En.bank_token_see().to_owned()),
		("ended", "ended", En.bank_line_reconnect("Current")),
	] {
		LocalSet::new()
			.run_until(async {
				let shown = async |mine: bool| {
					open_with(Accounts::new("home"), american(), |world| {
						let (mut token, mut feed) = (token(status, 12), linked("Current"));
						(token["mine"], feed["mine"]) = (json!(mine), json!(mine));
						feed["link"] = json!(link);
						world.tokens = vec![token];
						world.feeds = vec![feed];
					})
					.await
				};
				let (mut tester, navigation, _) = shown(true).await;
				wait_for_widget(&mut tester, &Finder::test_id("bank-ended")).await;
				let said = if status == "lapsed" {
					En.bank_token_lapsed("SimpleFIN Bridge")
				} else {
					En.bank_token_ended("SimpleFIN Bridge")
				};
				says(&tester, &said);
				press(&mut tester, &button(&act)).await;
				assert_eq!(navigation.current(), Route::Accounts(form()));

				// Someone else's is not for this person to act on.
				let (mut tester, _, world) = shown(false).await;
				wait_for(&mut tester, "Everyday").await;
				wait_asked(&mut tester, &world, "simplefin/connections").await;
				absent(&tester, &Finder::test_id("bank-ended"));
			})
			.await;
	}
}

#[tokio::test]
async fn disconnecting_asks_first() {
	LocalSet::new()
		.run_until(async {
			let company = "SimpleFIN Bridge";
			let set = |world: &mut World| {
				world.hosts = vec![BRIDGE];
				world.tokens = vec![token("linked", 12)];
				world.feeds = vec![linked("Current")];
			};
			let (mut tester, _, world) = open_form(&[BRIDGE], set).await;
			press(&mut tester, &button(En.bank_link_disconnect())).await;
			wait_for(&mut tester, &En.bank_token_disconnect_ask(company)).await;
			says(&tester, &En.bank_token_disconnect_there(company));
			press(&mut tester, &button(En.bank_link_keep())).await;
			press(&mut tester, &button(En.bank_link_disconnect())).await;
			assert!(asked(&world, "simplefin/disconnect").is_empty());
			press(&mut tester, &button(En.bank_link_disconnect())).await;
			// The form is what is left.
			wait_for(&mut tester, En.bank_token_pays()).await;
			let ended = [json!({"connectionId":"token-1"})];
			assert_eq!(asked(&world, "simplefin/disconnect"), ended);

			// The account's own sheet ends it the same way, for those who may.
			let (mut tester, _, world) =
				open_with(account().with_sheet(DETAILS), american(), set).await;
			world.borrow_mut().refused = vec!["simplefin/disconnect"];
			world.borrow_mut().refusal = "ForbiddenException";
			press(&mut tester, &button(En.bank_link_disconnect())).await;
			press(&mut tester, &button(En.bank_link_disconnect())).await;
			wait_for(&mut tester, En.bank_link_disconnect_theirs()).await;
			world.borrow_mut().refused.clear();
			world.borrow_mut().asked.clear();
			press(&mut tester, &button(En.bank_link_disconnect())).await;
			press(&mut tester, &button(En.bank_link_disconnect())).await;
			wait_gone(&mut tester, &button(En.bank_link_disconnect())).await;
			assert_eq!(asked(&world, "simplefin/disconnect"), ended);
			let world = world.borrow();
			assert!(!world.asked.iter().any(|(path, _)| path.contains("remove")));
			drop(world);

			// Neither whoever connected it nor the budget's owner.
			let mut shared = american();
			shared["ownerId"] = json!("someone-else");
			let (mut tester, ..) = open_with(form(), shared, |world| {
				set(world);
				world.tokens[0]["mine"] = json!(false);
			})
			.await;
			wait_for(&mut tester, En.bank_token_theirs()).await;
			absent(&tester, &button(En.bank_link_disconnect()));
		})
		.await;
}

/// The list of banks offers it where the server takes tokens, and says so
/// on each bank's row where one of the companies has banks.
#[tokio::test]
async fn the_bank_list_offers_a_token_only_where_one_is_taken() {
	let file = En.bank_choose_file();
	for (country, hosts, row, card) in [
		("GB", vec![], file, None),
		(
			"GB",
			vec![BRIDGE],
			file,
			Some("SimpleFIN Bridge (US and Canada)"),
		),
		(
			"US",
			vec![BRIDGE],
			En.bank_choose_token_or_file(),
			Some("SimpleFIN Bridge (US and Canada)"),
		),
		(
			"GB",
			vec![BRIDGE, LUNCH],
			En.bank_choose_token_or_file(),
			Some("SimpleFIN Bridge (US and Canada) or Lunch Flow (UK, Europe and more)"),
		),
	] {
		LocalSet::new()
			.run_until(async {
				let mut budget = american();
				budget["countryCode"] = json!(country);
				let route = account().with_sheet(CHOOSE);
				let (mut tester, navigation, world) =
					open_with(route, budget, |world| world.hosts = hosts.clone()).await;
				wait_for_widget(&mut tester, &button("Revolut")).await;
				wait_for(&mut tester, row).await;
				// Monzo has a way of its own.
				says(&tester, En.bank_choose_auto());
				press(&mut tester, &button("Revolut")).await;
				wait_for(&mut tester, En.bank_choose_file_about()).await;
				wait_asked(&mut tester, &world, "simplefin/offer").await;
				let Some(companies) = card else {
					absent(&tester, &button(En.bank_choose_token()));
					return;
				};
				let about = En.bank_choose_token_about(companies);
				wait_for(&mut tester, &about).await;
				assert!(top(&tester, &about) < top(&tester, En.bank_choose_file_about()));
				press(&mut tester, &button(En.bank_choose_token())).await;
				assert_eq!(
					navigation.current(),
					Route::Accounts(account().with_sheet(CONNECT_TOKEN))
				);
			})
			.await;
	}
}

#[tokio::test]
async fn the_form_is_not_there_where_no_token_is_taken() {
	LocalSet::new()
		.run_until(async {
			let (mut tester, ..) = open_form(&[], |_| ()).await;
			wait_for(&mut tester, En.bank_token_unavailable()).await;
			absent(&tester, &Finder::label(En.bank_token_field()));
			absent(&tester, &button(En.bank_token_connect()));

			// One made while it was on is still shown, and can be ended.
			let (mut tester, ..) =
				open_form(&[], |world| world.tokens = vec![token("ended", 12)]).await;
			wait_for(&mut tester, &En.bank_token_ended("SimpleFIN Bridge")).await;
			tester.find(&button(En.bank_link_disconnect())).unwrap();
			absent(&tester, &button(En.bank_token_renew()));
			absent(&tester, &button(En.bank_token_another()));
		})
		.await;
}

#[tokio::test]
async fn each_company_has_its_own_steps_and_prices() {
	LocalSet::new()
		.run_until(async {
			let household = budget("home", "Household");
			let (mut tester, ..) = open_with(form(), household, |world| {
				world.hosts = vec![BRIDGE, LUNCH, "bank.example"];
			})
			.await;
			unroll(&mut tester);
			// The one with banks where the budget is comes chosen.
			wait_for(&mut tester, En.bank_token_lunchflow_how()).await;
			let company = |name: &str| Finder::aria_role(Role::Radio, name);
			for (name, how, site, prices) in [
				(
					"SimpleFIN Bridge",
					En.bank_token_simplefin_how(),
					"https://bridge.simplefin.org/simplefin/create",
					"https://beta-bridge.simplefin.org/",
				),
				(
					"Lunch Flow",
					En.bank_token_lunchflow_how(),
					"https://lunchflow.app/",
					"https://lunchflow.app/docs/guides/account/pricing",
				),
			] {
				press(&mut tester, &company(name)).await;
				wait_for(&mut tester, how).await;
				let site_opened = opened(&mut tester, &En.bank_token_open(name)).await;
				assert_eq!(site_opened, [site]);
				let price_opened = opened(&mut tester, &En.bank_token_prices(name)).await;
				assert_eq!(price_opened, [prices]);
			}
			// One this app has no page for is named, with nowhere to send
			// the person.
			press(&mut tester, &company("bank.example")).await;
			wait_for(&mut tester, En.bank_token_other_how()).await;
			absent(&tester, &link(&En.bank_token_open("bank.example")));
			absent(&tester, &link(&En.bank_token_prices("bank.example")));
		})
		.await;
}

#[tokio::test]
async fn the_token_form_has_an_address_of_its_own() {
	LocalSet::new()
		.run_until(async {
			let (mut tester, navigation, _) =
				open_with(ConnectToken, american(), |world| world.hosts = vec![BRIDGE]).await;
			wait_for(&mut tester, En.bank_token_pays()).await;
			assert_eq!(navigation.current(), Route::Accounts(form()));

			let (mut tester, navigation, _) = open_with(ConnectToken, american(), |world| {
				world.budgets.push(budget("shop", "Side shop"));
			})
			.await;
			wait_for(&mut tester, En.bank_token_choose_budget()).await;
			assert_eq!(navigation.current(), Route::ConnectToken);

			let api = Fixture::signed_out().await;
			let (mut tester, navigation) = mount(api.session.clone(), ConnectToken);
			wait_for(&mut tester, "Forgot your password?").await;
			assert_eq!(navigation.current(), Route::ConnectToken);
		})
		.await;
}

#[tokio::test]
async fn it_fits_every_window_with_larger_text_too() {
	for scale in [1.0, 1.6] {
		LocalSet::new()
			.run_until(async {
				let (mut tester, _, _) = open_form(&[BRIDGE, LUNCH], |_| ()).await;
				tester.set_text_scale(scale);
				wait_for(&mut tester, En.bank_token_pays()).await;
				guard(&mut tester, &format!("the form at {scale}"));
				assert_accessible(&tester, "the form");

				let (mut tester, _, _) = open_form(&[BRIDGE], |world| {
					let mut token = token("linked", 1_204);
					token["problems"] = json!([{
						"kind":"bank","name":"Example Bank","message":"The bank's own site is closed until tomorrow morning.",
					}]);
					world.tokens = vec![token];
					world.feeds = vec![
						found("one", "Example Bank Everyday Current Account 1234"),
						found("two", "Rainy day"),
					];
				})
				.await;
				tester.set_text_scale(scale);
				wait_for(&mut tester, "Rainy day").await;
				guard(&mut tester, &format!("the places at {scale}"));
				unroll(&mut tester);
				press(&mut tester, &button(En.bank_place_new())).await;
				wait_for(&mut tester, En.bank_token_kind()).await;
				guard(&mut tester, &format!("the types at {scale}"));
				assert_accessible(&tester, "the types");
			})
			.await;
	}
}

/// What a person reads in the form and what a connected AI reads to them
/// are the same steps, in the same words.
#[test]
fn the_token_guide_says_what_the_form_says() {
	let guide = include_str!("../../../../../../docs/connect/token.md");
	let mut rest = guide;
	for (index, step) in [
		En.bank_token_step_provider(),
		En.bank_token_step_token(),
		En.bank_token_step_paste(),
		En.bank_token_step_place(),
	]
	.iter()
	.enumerate()
	{
		let heading = format!("\n## {}. {step}\n", index + 1);
		rest = rest
			.split_once(&heading)
			.unwrap_or_else(|| panic!("{heading:?} is missing or out of order"))
			.1;
	}
	for text in [
		En.bank_token_simplefin_sign_up(),
		En.bank_token_simplefin_how(),
		En.bank_token_lunchflow_sign_up(),
		En.bank_token_lunchflow_how(),
	] {
		for quoted in text.split('“').skip(1) {
			let quoted = quoted.split_once('”').expect(text).0;
			assert!(
				guide.contains(&format!("“{quoted}”")),
				"the guide does not say “{quoted}”"
			);
		}
	}
	for said in [
		En.bank_token_field(),
		En.bank_token_connect(),
		En.bank_token_renew(),
		En.bank_link_disconnect(),
	] {
		assert!(
			guide.contains(&format!("“{said}”")),
			"the guide does not say “{said}”"
		);
	}
	for place in [
		En.bank_token_simplefin_places(),
		"https://bridge.simplefin.org/simplefin/create",
		"https://beta-bridge.simplefin.org/",
		"https://lunchflow.app/",
		"https://lunchflow.app/docs/guides/account/pricing",
		"https://openbudget.fun/banks/token",
	] {
		assert!(guide.contains(place), "the guide does not say {place}");
	}
	assert!(guide.contains(En.bank_token_pays()));
	assert!(guide.contains("Never paste a setup token into a chat"));
	assert!(En.bank_token_once().contains("never into a chat"));
}
