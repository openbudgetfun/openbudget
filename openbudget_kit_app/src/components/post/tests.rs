//! The day's post against a stub server: what each press says and sends, how
//! it is undone, and getting through a pile without a mouse.

use leptoskit::native::KeyPress;
use leptoskit::native::Role;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::Widget;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use super::COUNTS;
use crate::components::budget_picker;
use crate::routes::More;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::Post;
use crate::routes::Route;
use crate::test_api::*;

const AS_OF: &str = "2026-12-20T08:00:00.000Z";

fn household() -> Value {
	json!({
		"id": "home", "name": "Household", "ownerId": "test-user", "kind": "individual",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "envelope", "fiscalYearEndMonth": 4, "fiscalYearEndDay": 5,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

/// Ten envelopes, one of them hidden, so the list has its search.
fn month() -> Value {
	let envelope = |id: &str, name: &str, hidden: bool| {
		json!({
			"envelope": {"id": id, "entityId": "home", "categoryId": "living", "name": name,
				"sortOrder": 0, "isHidden": hidden},
			"carryoverMinor": 0, "allocatedMinor": 0, "activityMinor": 0,
			"availableMinor": 0, "goalUnderfundedMinor": 0
		})
	};
	let mut envelopes = vec![
		envelope("groceries", "Groceries", false),
		envelope("eating", "Eating out", false),
		envelope("old", "Old hobby", true),
	];
	envelopes.extend((1..=7).map(|n| envelope(&format!("e{n}"), &format!("Spare {n}"), false)));
	json!({
		"entityId": "home", "month": 202612, "currencyCode": "GBP",
		"summary": {"month": 202612, "incomeMinor": 0, "uncategorizedMinor": -1_999,
			"allocatedMinor": 0, "activityMinor": 0, "readyToAssignMinor": 0, "availableMinor": 0},
		"categories": [{"id": "living", "entityId": "home", "name": "Living", "isHidden": false}],
		"envelopes": envelopes,
	})
}

fn suggestion(id: &str, name: &str, steady: bool) -> Value {
	json!({"envelopeId": id, "envelopeName": name, "steady": steady,
		"reason": if steady { "You always put this payee here." } else { "The name is like Tesco." }})
}

fn letter(id: &str, name: &str, count: i64, suggestion: Value) -> Value {
	json!({
		"payeeId": id, "description": null, "name": name, "count": count, "lockedCount": 0,
		"readyCount": 0,
		"firstDate": "2026-12-01", "lastDate": "2026-12-14",
		"totals": [{"currencyCode": "GBP", "amountMinor": -1_250 * count}],
		"rule": null, "suggestion": suggestion,
		"samples": [{
			"transactionId": format!("{id}-1"), "date": "2026-12-14", "amountMinor": -1_250,
			"currencyCode": "GBP", "accountName": "Everyday", "description": name
		}],
	})
}

fn page(letters: Vec<Value>) -> Value {
	json!({
		"groupCount": letters.len(), "entryCount": 0, "items": letters, "nextCursor": null,
		"readyCount": 0, "lockedCount": 0, "otherCount": 0, "filedCount": 0, "asOf": AS_OF,
	})
}

/// A steady letter, a guess, and one nobody has an idea about.
fn three() -> Value {
	page(vec![
		letter(
			"tesco",
			"Tesco",
			14,
			suggestion("groceries", "Groceries", true),
		),
		letter(
			"tosca",
			"Tosca",
			2,
			suggestion("eating", "Eating out", false),
		),
		letter("kiosk", "Kiosk", 1, Value::Null),
	])
}

fn sorted(field: &str, count: i64, undo: &str) -> Value {
	json!({field: count, "lockedCount": 0, "undo": {"moves": [undo], "rule": null}})
}

impl Fixture {
	/// The next request about the letters, which must be this one exactly.
	async fn sorting(&mut self, method: &str, body: Value) -> Request {
		loop {
			let request = self.next().await;
			match request.path.as_str() {
				"entity/list" => request.reply(json!([household()])),
				"account/list" => request.reply(json!([])),
				"budget/getMonth" => request.reply(month()),
				path => {
					assert_eq!(path, format!("sorting/{method}"), "{}", request.body);
					assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
					assert_eq!(request.body, body, "body of {method}");
					return request;
				}
			}
		}
	}

	async fn list(&mut self, letters: Value) {
		self.sorting("list", json!({"entityId": "home", "cursor": null}))
			.await
			.reply(letters);
	}
}

async fn open(letters: Value) -> (Fixture, WidgetTester, Navigation) {
	let mut api = Fixture::new().await;
	let (mut tester, navigation) = mount(api.session.clone(), Post::new("home"));
	resize(&mut tester, 390.0, 4000.0);
	api.list(letters).await;
	(api, tester, navigation)
}

/// The whole name of a press, which starts with the words on it.
fn says(tester: &WidgetTester, id: &str) -> String {
	let press = tester.find(&Finder::test_id(id)).unwrap();
	press.props.accessibility_label.clone().unwrap_or_default()
}

fn name(tester: &WidgetTester) -> Widget {
	tester.find(&Finder::test_id("post-letter-name")).unwrap()
}

fn key(tester: &mut WidgetTester, on: &str, key: &str) {
	tester
		.press_key(&Finder::test_id(on), KeyPress::new(key))
		.unwrap();
}

fn filing(payee: &str, envelope: &str, remember: bool) -> Value {
	json!({"entityId": "home", "payeeId": payee, "description": null,
		"envelopeId": envelope, "remember": remember, "asOf": AS_OF})
}

#[test]
fn the_post_route_round_trips_and_sits_under_more() {
	let route = Route::Post(Post::new("home"));
	assert_eq!(route.href().as_str(), "/budgets/home/post");
	assert_eq!(Route::parse("/budgets/home/post").unwrap(), route);
	assert_eq!(budget_picker::section_of(&route), Some("more"));
}

#[tokio::test]
async fn the_first_press_makes_a_rule_only_when_the_persons_own_choices_say_so() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open(three()).await;
			wait_for(&mut tester, "Tesco").await;
			for words in ["Always Groceries", "Just these 14"] {
				tester.find(&Finder::text(words)).unwrap();
			}
			assert_eq!(
				says(&tester, "post-main"),
				"Always Groceries: these 14 payments and later ones"
			);
			assert_eq!(says(&tester, "post-second"), "Just these 14, in Groceries");
			wait_for(&mut tester, "You always put this payee here.").await;

			// A guess is for these payments only, unless the person says more.
			press(&mut tester, &button("Later")).await;
			wait_for(&mut tester, "Tosca").await;
			assert_eq!(says(&tester, "post-main"), "Just these 2, in Eating out");
			press(&mut tester, &Finder::test_id("post-main")).await;
			api.sorting("file", filing("tosca", "eating", false))
				.await
				.reply(sorted("filedCount", 2, "tosca"));
			wait_for(&mut tester, "2 payments to Tosca are in Eating out.").await;

			// With no idea at all, the press opens the envelopes.
			wait_for(&mut tester, "Kiosk").await;
			absent(&tester, &Finder::test_id("post-second"));
			press(&mut tester, &button("Choose an envelope")).await;
			wait_for_widget(&mut tester, &Finder::test_id("post-chooser")).await;
			absent(&tester, &button("Old hobby"));
			tester
				.enter_text(&Finder::label("Find an envelope"), "gro")
				.unwrap();
			absent(&tester, &button("Eating out"));
			press(&mut tester, &button("Groceries")).await;
			wait_gone(&mut tester, &Finder::test_id("post-chooser")).await;
			// Picking files nothing: the press that follows says what will.
			api.quiet().await;
			wait_for(&mut tester, "Into Groceries").await;
			assert_eq!(
				says(&tester, "post-main"),
				"Always Groceries: this payment and later ones"
			);
			press(&mut tester, &Finder::test_id("post-main")).await;
			api.sorting("file", filing("kiosk", "groceries", true))
				.await
				.reply(sorted("filedCount", 1, "kiosk"));
			wait_for(
				&mut tester,
				"1 payment to Kiosk is in Groceries, and later ones go there too.",
			)
			.await;
		})
		.await;
}

#[tokio::test]
async fn payments_with_no_payee_make_no_rule() {
	LocalSet::new()
		.run_until(async {
			let mut card = letter(
				"x",
				"CARD 1234",
				3,
				suggestion("eating", "Eating out", true),
			);
			card["payeeId"] = Value::Null;
			card["description"] = json!("CARD 1234");
			let (mut api, mut tester, _) = open(page(vec![card])).await;
			wait_for(&mut tester, "CARD 1234").await;
			assert_eq!(says(&tester, "post-main"), "Just these 3, in Eating out");
			absent(&tester, &Finder::test_id("post-second"));
			wait_for(
				&mut tester,
				"The bank didn't name a payee, so there is nobody to make a rule for.",
			)
			.await;
			press(&mut tester, &Finder::test_id("post-main")).await;
			api.sorting(
				"file",
				json!({"entityId": "home", "payeeId": null, "description": "CARD 1234",
					"envelopeId": "eating", "remember": false, "asOf": AS_OF}),
			)
			.await
			.reply(sorted("filedCount", 3, "card"));
			// More came while the last letter was put away, and focus follows.
			wait_for(&mut tester, "Nothing left to sort.").await;
			let to = suggestion("eating", "Eating out", false);
			api.list(page(vec![letter("tosca", "Tosca", 1, to)])).await;
			wait_for(&mut tester, "Tosca").await;
			assert!(name(&tester).props.focus_request.is_some());
			press(&mut tester, &Finder::test_id("post-main")).await;
			api.sorting("file", filing("tosca", "eating", false))
				.await
				.reply(sorted("filedCount", 1, "tosca"));
			api.list(page(vec![])).await;
			wait_for(&mut tester, "Nothing left to sort.").await;
			wait_for(&mut tester, "You put 4 payments in their envelopes.").await;
		})
		.await;
}

#[tokio::test]
async fn a_rule_the_press_replaces_is_named_first() {
	LocalSet::new()
		.run_until(async {
			let mut tesco = letter(
				"tesco",
				"Tesco",
				2,
				suggestion("groceries", "Groceries", false),
			);
			tesco["rule"] = json!({"envelopeId": "eating", "envelopeName": "Eating out"});
			let (_api, mut tester, _) = open(page(vec![tesco])).await;
			wait_for(
				&mut tester,
				"Always Groceries replaces this payee's rule for Eating out.",
			)
			.await;
		})
		.await;
}

#[tokio::test]
async fn every_press_is_undone_from_the_same_spot() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open(three()).await;
			wait_for(&mut tester, "Tesco").await;
			absent(&tester, &button("Undo"));
			for (payee, envelope, always, count) in [
				("tesco", "groceries", true, 14),
				("tosca", "eating", false, 2),
			] {
				press(&mut tester, &Finder::test_id("post-main")).await;
				api.sorting("file", filing(payee, envelope, always))
					.await
					.reply(sorted("filedCount", count, payee));
				wait_enabled(&mut tester, &button("Undo")).await;
			}
			wait_for(&mut tester, "Kiosk").await;

			// The latest first, then the one before it.
			let before = name(&tester).props.focus_request;
			press(&mut tester, &button("Undo")).await;
			let undo =
				|what: &str| json!({"entityId": "home", "undo": {"moves": [what], "rule": null}});
			api.sorting("restore", undo("tosca"))
				.await
				.reply(json!({"restoredCount": 2, "keptCount": 0, "ruleRestored": false}));
			wait_for(&mut tester, "Tosca").await;
			assert_eq!(name(&tester).props.text.as_deref(), Some("Tosca"));
			assert!(name(&tester).props.focus_request > before);
			wait_for(&mut tester, "Undone. 2 payments are back where they were.").await;

			key(&mut tester, "post-letter-name", "u");
			api.sorting("restore", undo("tesco"))
				.await
				.reply(json!({"restoredCount": 13, "keptCount": 1, "ruleRestored": true}));
			wait_for(
				&mut tester,
				"Undone. 13 payments are back where they were. 1 had changed since and stays as \
				 it is.",
			)
			.await;
			assert_eq!(name(&tester).props.text.as_deref(), Some("Tesco"));
			absent(&tester, &button("Undo"));
			// With nothing left to undo, the key does nothing.
			key(&mut tester, "post-letter-name", "u");
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn the_whole_pile_is_sorted_from_the_keyboard() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open(three()).await;
			wait_for(&mut tester, "Tesco").await;
			// The page opens without taking focus from where the person is.
			assert_eq!(name(&tester).props.focus_request, None);

			// The arrows turn the letters, both ways and round the end.
			for (arrow, at) in [
				("ArrowRight", "Tosca"),
				("ArrowRight", "Kiosk"),
				("ArrowRight", "Tesco"),
				("ArrowLeft", "Kiosk"),
				("ArrowRight", "Tesco"),
			] {
				let before = name(&tester).props.focus_request;
				key(&mut tester, "post-letter-name", arrow);
				tester.pump();
				assert_eq!(name(&tester).props.text.as_deref(), Some(at));
				assert!(name(&tester).props.focus_request > before, "{at} has focus");
			}

			// Enter on a letter is its first press, and focus lands on the
			// next letter, which says all of itself.
			key(&mut tester, "post-letter-name", "Enter");
			api.sorting("file", filing("tesco", "groceries", true))
				.await
				.reply(sorted("filedCount", 14, "tesco"));
			wait_for(&mut tester, "Tosca").await;
			assert_eq!(
				name(&tester).props.accessibility_label.as_deref(),
				Some("Tosca, 2 payments, £25.00")
			);
			tester.find(&Finder::label("Letter 1 of 2")).unwrap();
			let said = tester.find(&Finder::test_id("post-said")).unwrap();
			assert_eq!(said.props.aria().role, Some(Role::Status));
			assert_eq!(
				said.props.text.as_deref(),
				Some("14 payments to Tesco are in Groceries, and later ones go there too.")
			);

			// On one with no suggestion it opens the envelopes, and the first
			// match is one more Enter away.
			key(&mut tester, "post-letter-name", "ArrowRight");
			key(&mut tester, "post-letter-name", "Enter");
			wait_for_widget(&mut tester, &Finder::test_id("post-chooser")).await;
			let find = Finder::label("Find an envelope");
			tester.enter_text(&find, "eat").unwrap();
			tester.press_key(&find, KeyPress::new("Enter")).unwrap();
			wait_gone(&mut tester, &Finder::test_id("post-chooser")).await;
			let main = tester.find(&Finder::test_id("post-main")).unwrap();
			assert_eq!(
				main.props.accessibility_label.as_deref(),
				Some("Always Eating out: this payment and later ones")
			);
			assert!(main.props.focus_request.is_some());
		})
		.await;
}

#[tokio::test]
async fn what_the_rules_already_place_is_one_press_and_one_undo() {
	LocalSet::new()
		.run_until(async {
			let mut post = three();
			post["readyCount"] = json!(14);
			let (mut api, mut tester, _) = open(post).await;
			press(&mut tester, &button("Put those 14 away")).await;
			api.sorting("fileKnown", json!({"entityId": "home", "asOf": AS_OF}))
				.await
				.reply(sorted("filedCount", 14, "known"));
			let mut left = page(vec![letter("kiosk", "Kiosk", 1, Value::Null)]);
			left["filedCount"] = json!(14);
			api.list(left).await;
			wait_for(
				&mut tester,
				"14 payments are put away. They are under Already sorted.",
			)
			.await;
			wait_for(&mut tester, "Kiosk").await;
			absent(&tester, &Finder::test_id("post-ready"));
			let undo = tester.find(&button("Undo")).unwrap();
			assert!(undo.props.focus_request.is_some());
			press(&mut tester, &button("Undo")).await;
			api.sorting(
				"restore",
				json!({"entityId": "home", "undo": {"moves": ["known"], "rule": null}}),
			)
			.await
			.reply(json!({"restoredCount": 14, "keptCount": 0, "ruleRestored": false}));
			// The letters are back, behind the one the person is on.
			api.list(three()).await;
			wait_for_widget(&mut tester, &Finder::label("Letter 3 of 3")).await;
			assert_eq!(name(&tester).props.text.as_deref(), Some("Kiosk"));
		})
		.await;
}

/// Whatever order the answers come in, a letter that was filed stays filed
/// and one that was put back is there once.
#[tokio::test]
async fn a_read_from_before_a_press_never_undoes_it() {
	LocalSet::new()
		.run_until(async {
			let mut post = three();
			post["items"][0]["readyCount"] = json!(14);
			post["readyCount"] = json!(16);
			let (mut api, mut tester, _) = open(post.clone()).await;
			let top = json!({"entityId": "home", "cursor": null});
			press(&mut tester, &button("Put those 16 away")).await;
			api.sorting("fileKnown", json!({"entityId": "home", "asOf": AS_OF}))
				.await
				.reply(sorted("filedCount", 0, "known"));
			let early = api.sorting("list", top.clone()).await;

			// Filed while that read is on its way, which answers last.
			wait_enabled(&mut tester, &Finder::test_id("post-main")).await;
			key(&mut tester, "post-letter-name", "Enter");
			api.sorting("file", filing("tesco", "groceries", true))
				.await
				.reply(sorted("filedCount", 14, "tesco"));
			wait_for(&mut tester, "Tosca").await;
			wait_for(&mut tester, "Put those 2 away").await;
			let again = api.sorting("list", top.clone()).await;
			early.reply(post.clone());
			api.quiet().await;
			tester.pump();
			tester.find(&Finder::label("Letter 1 of 2")).unwrap();
			assert_eq!(name(&tester).props.text.as_deref(), Some("Tosca"));

			// Undone while the second read is on its way.
			key(&mut tester, "post-letter-name", "u");
			let undo = json!({"entityId": "home", "undo": {"moves": ["tesco"], "rule": null}});
			let restore = api.sorting("restore", undo).await;
			restore.reply(json!({"restoredCount": 14, "keptCount": 0, "ruleRestored": true}));
			wait_for(&mut tester, "Put those 16 away").await;
			let latest = api.sorting("list", top).await;
			let mut without = post.clone();
			without["items"].as_array_mut().unwrap().remove(0);
			without["groupCount"] = json!(2);
			again.reply(without);
			api.quiet().await;
			tester.pump();
			tester.find(&Finder::label("Letter 1 of 3")).unwrap();
			assert_eq!(name(&tester).props.text.as_deref(), Some("Tesco"));

			latest.reply(post);
			api.quiet().await;
			tester.pump();
			tester.find(&Finder::label("Letter 1 of 3")).unwrap();
		})
		.await;
}

fn pile(id: &str, name: &str, envelope: &str, filing: &str) -> Value {
	json!({"payeeId": id, "description": null, "name": name, "envelopeId": envelope,
		"envelopeName": "Groceries", "filing": filing, "count": 2, "lastDate": "2026-12-14",
		"totals": [{"currencyCode": "GBP", "amountMinor": -500},
			{"currencyCode": "EUR", "amountMinor": -700}]})
}

#[tokio::test]
async fn already_sorted_says_who_filed_and_gives_any_pile_back() {
	LocalSet::new()
		.run_until(async {
			let mut post = page(vec![]);
			post["filedCount"] = json!(6);
			let (mut api, mut tester, _) = open(post.clone()).await;
			wait_for(&mut tester, "Nothing left to sort.").await;
			wait_for(&mut tester, "Payments that need you will wait here.").await;
			press(&mut tester, &button("Already sorted (6)")).await;
			let read = json!({"entityId": "home", "limit": 50});
			let all = [
				pile("tesco", "Tesco", "groceries", "rule"),
				pile("aldi", "Aldi", "groceries", "history"),
				pile("cafe", "Cafe", "groceries", "app"),
			];
			api.sorting("sorted", read.clone())
				.await
				.reply(json!({"items": all, "groupCount": 3, "entryCount": 6}));
			for by in ["Your rule", "You always put them there", "Filed by your AI"] {
				wait_for(&mut tester, by).await;
			}
			// Two currencies are two figures.
			assert!(
				tester
					.describe()
					.contains("2 payments in Groceries · £5.00 GBP + €7.00 EUR")
					|| tester.describe().contains("GBP £5.00 + EUR €7.00"),
				"{}",
				tester.describe()
			);
			assert_accessible(&tester, "Already sorted");

			press(&mut tester, &button("Take back Cafe from Groceries")).await;
			api.sorting(
				"undo",
				json!({"entityId": "home", "payeeId": "cafe", "description": null,
					"envelopeId": "groceries", "filing": "app"}),
			)
			.await
			.reply(sorted("undoneCount", 2, "cafe"));
			post["filedCount"] = json!(4);
			// Both are read again, in either order.
			for _ in 0..2 {
				let request = api.next().await;
				match request.path.as_str() {
					"sorting/list" => request.reply(post.clone()),
					"sorting/sorted" => {
						request.reply(json!({"items": all[..2], "groupCount": 2, "entryCount": 4}))
					}
					other => panic!("unexpected request {other}"),
				}
			}
			wait_for(&mut tester, "2 payments are back in the post.").await;
			wait_gone(&mut tester, &Finder::text("Filed by your AI")).await;

			press(&mut tester, &button("Take them all back")).await;
			api.sorting(
				"undo",
				json!({"entityId": "home", "payeeId": null, "description": null,
					"envelopeId": null, "filing": null}),
			)
			.await
			.reply(sorted("undoneCount", 4, "all"));
		})
		.await;
}

#[tokio::test]
async fn a_failure_keeps_the_letter_and_says_what_to_do() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Post::new("home"));
			resize(&mut tester, 390.0, 4000.0);
			api.sorting("list", json!({"entityId": "home", "cursor": null}))
				.await
				.fail(500, json!({}));
			wait_for(&mut tester, "Couldn't fetch the post.").await;
			press(&mut tester, &button("Retry")).await;
			api.list(three()).await;
			wait_for(&mut tester, "Tesco").await;

			press(&mut tester, &Finder::test_id("post-main")).await;
			let file = filing("tesco", "groceries", true);
			let request = api.sorting("file", file.clone()).await;
			// A second press while one is on its way sends nothing.
			key(&mut tester, "post-letter-name", "Enter");
			api.quiet().await;
			request.fail(500, json!({}));
			wait_for(
				&mut tester,
				"Couldn't confirm that change. Fetch the post again to see where things are.",
			)
			.await;
			assert_eq!(name(&tester).props.text.as_deref(), Some("Tesco"));
			absent(&tester, &button("Undo"));

			press(&mut tester, &Finder::test_id("post-main")).await;
			api.sorting("file", file).await.fail(403, json!({}));
			wait_for(
				&mut tester,
				"You can look at this budget but not change it.",
			)
			.await;
		})
		.await;
}

#[tokio::test]
async fn a_hundred_letters_draw_one_and_fetch_ahead() {
	LocalSet::new()
		.run_until(async {
			let many = |from: usize, to: usize, next: Value| {
				let mut page = page(
					(from..to)
						.map(|n| {
							let to = suggestion("groceries", "Groceries", false);
							letter(&format!("p{n}"), &format!("Payee {n}"), 20, to)
						})
						.collect(),
				);
				page["groupCount"] = json!(100);
				page["nextCursor"] = next;
				page
			};
			let (mut api, mut tester, _) = open(many(0, 50, json!("next"))).await;
			wait_for(&mut tester, "Payee 0").await;
			tester.find(&Finder::label("Letter 1 of 100")).unwrap();
			absent(&tester, &Finder::text("Payee 1"));
			for _ in 0..45 {
				key(&mut tester, "post-letter-name", "ArrowRight");
			}
			// Five before the end, the rest is asked for once.
			api.sorting("list", json!({"entityId": "home", "cursor": "next"}))
				.await
				.reply(many(50, 100, Value::Null));
			for _ in 0..4 {
				key(&mut tester, "post-letter-name", "ArrowRight");
			}
			wait_for(&mut tester, "Payee 49").await;
			api.quiet().await;
			key(&mut tester, "post-letter-name", "ArrowRight");
			wait_for(&mut tester, "Payee 50").await;
			assert_eq!(
				tester.find_all(&Finder::test_id("post-letter-name")).len(),
				1
			);
		})
		.await;
}

/// A letter comes in on a spring, which the renderer leaves out where the
/// person has asked for less motion. Nothing on the page may depend on it:
/// every part is in place, whole and visible without it.
#[tokio::test]
async fn nothing_waits_for_motion() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open(three()).await;
			wait_for(&mut tester, "Tesco").await;
			press(&mut tester, &Finder::test_id("post-main")).await;
			api.sorting("file", filing("tesco", "groceries", true))
				.await
				.reply(sorted("filedCount", 14, "tesco"));
			wait_for(&mut tester, "Tosca").await;
			let surface = tester.surface();
			let mut pending: Vec<_> = surface.root().into_iter().collect();
			let mut moving = 0;
			while let Some(id) = pending.pop() {
				let props = surface.props(id);
				if props.motion.is_some() {
					moving += 1;
				}
				assert!(props.animation.is_none(), "only springs move here");
				assert_eq!(props.opacity.unwrap_or(1.0), 1.0);
				pending.extend(surface.children(id).iter().copied());
			}
			assert_eq!(moving, 2, "the letter, and the one that was put away");
		})
		.await;
}

#[tokio::test]
async fn the_post_reads_well_at_every_width() {
	LocalSet::new()
		.run_until(async {
			let mut post = three();
			post["readyCount"] = json!(14);
			post["filedCount"] = json!(2);
			let (mut api, mut tester, _) = open(post).await;
			wait_for(&mut tester, "Tesco").await;
			// A second look, so the envelopes have come too.
			press(&mut tester, &Finder::test_id("post-main")).await;
			api.sorting("file", filing("tesco", "groceries", true))
				.await
				.reply(sorted("filedCount", 14, "tesco"));
			wait_for(&mut tester, "Tosca").await;
			guard(&mut tester, "The day's post");
			for width in [390.0, 1440.0] {
				resize(&mut tester, width, 1100.0);
				assert_accessible(&tester, "The day's post");
			}
			// On a desk the envelopes are out already, and the one the letter
			// is going in says so.
			let wall = tester.find(&Finder::test_id("post-envelopes")).unwrap();
			assert!(wall.frame.x > 600.0);
			let to = tester.find(&button("Eating out")).unwrap();
			assert_eq!(
				to.props.aria().pressed,
				Some(leptoskit::native::Tristate::True)
			);
			// Changing it goes there, with no list over the page.
			let find = Finder::label("Find an envelope");
			let before = tester.find(&find).unwrap().props.focus_request;
			tester.tap(&button("Another envelope")).unwrap();
			assert!(tester.find(&find).unwrap().props.focus_request > before);
			absent(&tester, &Finder::test_id("post-chooser"));
			tester.tap(&button("Groceries")).unwrap();
			wait_for(&mut tester, "Into Groceries").await;
			absent(&tester, &Finder::test_id("post-chooser"));
		})
		.await;
}

/// The ways in say how much waits, and nothing when nothing does.
#[tokio::test]
async fn the_ways_in_count_the_letters_and_never_nag() {
	LocalSet::new()
		.run_until(async {
			COUNTS.set(true);
			for (count, route) in [
				(3, Route::Plan(Plan::new("home"))),
				(0, Route::Plan(Plan::new("home"))),
				(
					3,
					Route::More(More {
						entity_id: "home".into(),
					}),
				),
				(
					0,
					Route::More(More {
						entity_id: "home".into(),
					}),
				),
			] {
				let plan = matches!(route, Route::Plan(_));
				let mut api = Fixture::new().await;
				let (mut tester, navigation) = mount(api.session.clone(), route);
				resize(&mut tester, 390.0, 6000.0);
				let (mut counted, mut asked) = (false, Vec::new());
				let mut idle = 0;
				while idle < 40 {
					tester.pump();
					let next = tokio::time::timeout(
						std::time::Duration::from_millis(10),
						api.requests.recv(),
					);
					let Ok(Some(request)) = next.await else {
						idle += 1;
						continue;
					};
					idle = 0;
					asked.push(request.path.clone());
					match request.path.as_str() {
						"entity/list" => request.reply(json!([household()])),
						"entity/get" => request.reply(household()),
						"budget/getMonth" => request.reply(month()),
						"budget/open" => request.reply(json!({
							"entity": household(), "currentMonth": 202612, "plan": month()
						})),
						"sorting/count" => {
							assert_eq!(request.body, json!({"entityId": "home"}));
							counted = true;
							request.reply(json!({"groupCount": count, "entryCount": count * 2}));
						}
						path if path.ends_with("/list") => request.reply(json!([])),
						_ => request.fail(500, json!({})),
					}
				}
				assert!(counted, "the count is read, after {asked:?}");
				match (plan, count) {
					(true, 3) => {
						// One chip to sort them, in place of the amount.
						absent(&tester, &Finder::test_id("plan-uncategorised"));
						press(&mut tester, &link("3 letters to sort")).await;
						assert_eq!(navigation.current(), Route::Post(Post::new("home")));
					}
					(true, _) => absent(&tester, &Finder::test_id("plan-post")),
					(false, 3) => {
						tester.find(&Finder::text("The day's post (3)")).unwrap();
					}
					(false, _) => {
						tester.find(&Finder::text("The day's post")).unwrap();
					}
				}
			}
			COUNTS.set(false);
		})
		.await;
}
