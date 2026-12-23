//! Payees and Transaction rules against a stub server. These port the
//! earlier app's `payee_list_screen_test` and `rule_list_screen_test`: each
//! test keeps the earlier one's name in its own, so the two can be matched,
//! and the earlier screens' actions that had no test (rename, merge, delete
//! with Undo, and a payee's default category) are covered here too.

use std::collections::HashSet;

use leptoskit::native::Role;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::components::budget_picker;
use crate::navigation;
use crate::routes::More;
use crate::routes::Payees;
use crate::routes::Route;
use crate::routes::Rules;
use crate::test_api::*;

fn household() -> Value {
	json!({
		"id": "home", "name": "Household", "ownerId": "test-user", "kind": "individual",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "envelope", "fiscalYearEndMonth": 4, "fiscalYearEndDay": 5,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
		"updatedAt": "2026-01-01"
	})
}

fn payee(id: &str, name: &str) -> Value {
	json!({"id": id, "entityId": "home", "name": name, "createdAt": "2026-12-01T00:00:00+00:00"})
}

fn rule(id: &str, payee: &str, envelope: &str, enabled: bool) -> Value {
	json!({
		"id": id, "entityId": "home", "payeeId": payee, "envelopeId": envelope,
		"enabled": enabled, "createdAt": "2026-12-01T00:00:00+00:00"
	})
}

fn tesco_rule() -> Value {
	rule("rule-1", "tesco", "groceries", true)
}

fn month() -> Value {
	let envelope = |id: &str, group: &str, name: &str, hidden: bool| {
		json!({
			"envelope": {"id": id, "entityId": "home", "categoryId": group, "name": name,
				"sortOrder": 0, "isHidden": hidden},
			"carryoverMinor": 0, "allocatedMinor": 0, "activityMinor": 0,
			"availableMinor": 0, "goalUnderfundedMinor": 0
		})
	};
	json!({
		"entityId": "home", "month": 202612, "currencyCode": "GBP",
		"summary": {"month": 202612, "incomeMinor": 0, "uncategorizedMinor": 0,
			"allocatedMinor": 0, "activityMinor": 0, "readyToAssignMinor": 0, "availableMinor": 0},
		"categories": [
			{"id": "living", "entityId": "home", "name": "Living", "isHidden": false},
			{"id": "fun", "entityId": "home", "name": "Fun", "isHidden": false}
		],
		"envelopes": [
			envelope("groceries", "living", "Groceries", false),
			envelope("eating", "fun", "Eating out", false),
			envelope("old", "fun", "Old hobby", true)
		]
	})
}

/// How a read is answered.
enum Answer {
	Reply(Value),
	Fail,
	/// Left unanswered, so the screen stays loading.
	Hold,
}

impl Fixture {
	/// Answers the shell's reads and the screen's three, in whatever order
	/// they come, and returns any request held open.
	async fn screen_reads(&mut self, payees: Answer, rules: Answer) -> Vec<Request> {
		let mut seen = HashSet::new();
		let mut held = Vec::new();
		let wanted = 3
			+ usize::from(crate::routes::budgets::entity_id::more::rules::READS_SUGGESTIONS.get())
			+ usize::from(crate::routes::budgets::entity_id::more::payees::READS_STATS.get());
		while seen.len() < wanted {
			let request = self.next().await;
			let answer = match request.path.as_str() {
				"transactionRule/suggest" => {
					assert!(seen.insert(request.path.clone()), "suggest twice");
					assert_eq!(request.body["entityId"], json!("home"));
					Answer::Reply(json!([{"payeeId": "tesco", "envelopeId": "groceries", "count": 6}]))
				}
				"payee/stats" => {
					assert!(seen.insert(request.path.clone()), "stats twice");
					assert_eq!(request.body["entityId"], json!("home"));
					Answer::Reply(json!([
						{"payeeId": "amazon", "count": 2, "outMinor": 1000, "inMinor": 0, "lastDate": "2026-12-05"}
					]))
				}
				"entity/list" => Answer::Reply(json!([household()])),
				"account/list" => Answer::Reply(json!([])),
				"payee/list" | "transactionRule/list" | "budget/getMonth" => {
					assert!(seen.insert(request.path.clone()), "{} twice", request.path);
					assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
					assert_eq!(request.body["entityId"], json!("home"));
					match request.path.as_str() {
						"payee/list" => clone_answer(&payees),
						"transactionRule/list" => clone_answer(&rules),
						_ => Answer::Reply(month()),
					}
				}
				other => panic!("unexpected request {other}: {}", request.body),
			};
			match answer {
				Answer::Reply(body) => request.reply(body),
				Answer::Fail => request.fail(500, json!({})),
				Answer::Hold => held.push(request),
			}
		}
		held
	}

	/// The next request that is not one of the shell's own reads, which
	/// must be this one exactly.
	async fn screen(&mut self, path: &str, body: Value) -> Request {
		loop {
			let request = self.next().await;
			match request.path.as_str() {
				"entity/list" => request.reply(json!([household()])),
				"account/list" => request.reply(json!([])),
				_ => {
					assert_eq!(request.path, path, "{}", request.body);
					assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
					assert_eq!(request.body, body, "body of {path}");
					return request;
				}
			}
		}
	}

	/// Answers a reload after a change.
	async fn reloaded(&mut self, payees: Value, rules: Value) {
		self.screen_reads(Answer::Reply(payees), Answer::Reply(rules))
			.await;
	}
}

fn clone_answer(answer: &Answer) -> Answer {
	match answer {
		Answer::Reply(body) => Answer::Reply(body.clone()),
		Answer::Fail => Answer::Fail,
		Answer::Hold => Answer::Hold,
	}
}

fn three_payees() -> Value {
	json!([
		payee("whole", "Whole Foods"),
		payee("amazon", "Amazon"),
		payee("netflix", "Netflix")
	])
}

async fn open_payees(
	payees: Value,
	rules: Value,
) -> (
	Fixture,
	leptoskit_testing::WidgetTester,
	crate::routes::Navigation,
) {
	let mut api = Fixture::new().await;
	let (mut tester, navigation) = mount(api.session.clone(), Payees::new("home"));
	resize(&mut tester, 390.0, 4000.0);
	api.screen_reads(Answer::Reply(payees), Answer::Reply(rules))
		.await;
	(api, tester, navigation)
}

#[test]
fn payees_and_rules_routes_round_trip_and_sit_under_more() {
	for (path, route) in [
		(
			"/budgets/home/more/payees",
			Route::Payees(Payees::new("home")),
		),
		("/budgets/home/more/rules", Route::Rules(Rules::new("home"))),
	] {
		let parsed = Route::parse(path).unwrap();
		assert_eq!(parsed, route);
		assert_eq!(parsed.href().as_str(), path);
		assert_eq!(navigation::entity_id(&parsed).as_deref(), Some("home"));
		assert_eq!(budget_picker::section_of(&parsed), Some("more"));
	}
}

// ── Payees (earlier `payee_list_screen_test`) ───────────────────────────

#[tokio::test]
async fn payees_renders_loading_indicator_while_payees_load() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Payees::new("home"));
			let _held = api
				.screen_reads(Answer::Hold, Answer::Reply(json!([])))
				.await;
			wait_for(&mut tester, "Loading payees…").await;
		})
		.await;
}

#[tokio::test]
async fn payees_renders_error_state_and_retries() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Payees::new("home"));
			api.screen_reads(Answer::Fail, Answer::Reply(json!([])))
				.await;
			wait_for(&mut tester, "Couldn't load your payees.").await;
			assert!(!tester.describe().contains("Exception"));
			press(&mut tester, &button("Retry")).await;
			api.reloaded(three_payees(), json!([])).await;
			wait_for(&mut tester, "Whole Foods").await;
		})
		.await;
}

#[tokio::test]
async fn payees_renders_empty_state_with_add_payee_button() {
	LocalSet::new()
		.run_until(async {
			let (_api, mut tester, _) = open_payees(json!([]), json!([])).await;
			wait_for_widget(&mut tester, &Finder::test_id("payee-list-empty")).await;
			wait_for(
				&mut tester,
				"No payees yet. Add payees to track who you transact with.",
			)
			.await;
			tester.get(&button("Add payee")).unwrap();
		})
		.await;
}

#[tokio::test]
async fn payees_add_payee_action_opens_a_hand_drawn_name_field_and_creates() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open_payees(json!([]), json!([])).await;
			press(&mut tester, &button("Add payee")).await;
			wait_for_widget(&mut tester, &Finder::label("Payee name")).await;
			// Save waits for a name and says so.
			let save = tester.find(&button("Save")).unwrap();
			assert_eq!(save.props.enabled, Some(false));
			wait_for(&mut tester, "Type a name first.").await;
			tester
				.enter_text(&Finder::label("Payee name"), "  Corner Shop ")
				.unwrap();
			press(&mut tester, &button("Save")).await;
			api.screen(
				"payee/create",
				json!({"entityId": "home", "name": "Corner Shop"}),
			)
			.await
			.reply(payee("corner", "Corner Shop"));
			api.reloaded(json!([payee("corner", "Corner Shop")]), json!([]))
				.await;
			wait_for(&mut tester, "Payee added.").await;
			wait_for(&mut tester, "Corner Shop").await;
			assert_accessible(&tester, "Payees");
		})
		.await;
}

#[tokio::test]
async fn payees_renders_payee_list_with_payee_names_title_search_and_add() {
	LocalSet::new()
		.run_until(async {
			let (_api, mut tester, _) = open_payees(three_payees(), json!([])).await;
			wait_for(&mut tester, "Whole Foods").await;
			wait_for(&mut tester, "Amazon").await;
			wait_for(&mut tester, "Netflix").await;
			// The title, the search field and the add action.
			tester.get(&Finder::text("Payees")).unwrap();
			tester.get(&Finder::label("Search payees")).unwrap();
			tester.get(&button("Add payee")).unwrap();
			// Every row opens its own actions.
			for name in ["Whole Foods", "Amazon", "Netflix"] {
				press(&mut tester, &button(&format!("Change {name}"))).await;
				tester.get(&button(&format!("Rename {name}"))).unwrap();
				tester
					.get(&button(&format!("Merge {name} into another payee")))
					.unwrap();
				tester.get(&button(&format!("Delete {name}"))).unwrap();
				tester
					.get(&button(&format!("Default category for {name}")))
					.unwrap();
				press(&mut tester, &button("Cancel")).await;
			}
			guard(&mut tester, "Payees");
		})
		.await;
}

#[tokio::test]
async fn payees_without_a_default_show_their_year_on_a_phone() {
	LocalSet::new()
		.run_until(async {
			crate::routes::budgets::entity_id::more::payees::READS_STATS.set(true);
			let (_api, mut tester, _) = open_payees(three_payees(), json!([])).await;
			crate::routes::budgets::entity_id::more::payees::READS_STATS.set(false);
			wait_for(&mut tester, "£10.00 out · 2 payments").await;
			tester.get(&Finder::text("3 payees")).unwrap();
			// A payee with nothing this year keeps the plain line.
			assert_eq!(tester.find_all(&Finder::text("No default category")).len(), 2);
		})
		.await;
}

#[tokio::test]
async fn a_payee_takes_the_category_its_history_points_to_in_one_press() {
	LocalSet::new()
		.run_until(async {
			crate::routes::budgets::entity_id::more::rules::READS_SUGGESTIONS.set(true);
			let payees = json!([payee("tesco", "Tesco"), payee("amazon", "Amazon")]);
			let (mut api, mut tester, _) = open_payees(payees.clone(), json!([])).await;
			crate::routes::budgets::entity_id::more::rules::READS_SUGGESTIONS.set(false);
			// Tesco's spending all went to Groceries; Amazon's points nowhere.
			wait_for(&mut tester, "Groceries?").await;
			assert_eq!(tester.find_all(&Finder::test_id("payee-suggested")).len(), 1);
			press(
				&mut tester,
				&button("Make Living / Groceries the default category for Tesco"),
			)
			.await;
			api.screen(
				"transactionRule/upsert",
				json!({"entityId": "home", "payeeId": "tesco", "envelopeId": "groceries", "enabled": true}),
			)
			.await
			.reply(rule("rule-1", "tesco", "groceries", true));
			api.reloaded(payees, json!([rule("rule-1", "tesco", "groceries", true)]))
				.await;
			wait_for(&mut tester, "Default category: Living / Groceries").await;
			absent(&tester, &Finder::test_id("payee-suggested"));
		})
		.await;
}

#[tokio::test]
async fn payees_search_filters_names_and_counts_results() {
	LocalSet::new()
		.run_until(async {
			let (_api, mut tester, _) = open_payees(three_payees(), json!([])).await;
			wait_for(&mut tester, "Netflix").await;
			tester
				.enter_text(&Finder::label("Search payees"), "NET")
				.unwrap();
			wait_for(&mut tester, "1 payee").await;
			wait_gone(&mut tester, &Finder::text("Amazon")).await;
			tester
				.enter_text(&Finder::label("Search payees"), "zzz")
				.unwrap();
			wait_for(&mut tester, "No matching payees.").await;
			wait_for(&mut tester, "0 payees").await;
		})
		.await;
}

#[tokio::test]
async fn payees_rename_sends_the_trimmed_name() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open_payees(three_payees(), json!([])).await;
			press(&mut tester, &button("Change Amazon")).await;
			press(&mut tester, &button("Rename Amazon")).await;
			wait_for_widget(&mut tester, &Finder::label("Payee name")).await;
			tester
				.enter_text(&Finder::label("Payee name"), "Amazon UK ")
				.unwrap();
			press(&mut tester, &button("Save")).await;
			api.screen(
				"payee/update",
				json!({"payeeId": "amazon", "name": "Amazon UK"}),
			)
			.await
			.reply(payee("amazon", "Amazon UK"));
			api.reloaded(json!([payee("amazon", "Amazon UK")]), json!([]))
				.await;
			wait_for(&mut tester, "Payee renamed.").await;
		})
		.await;
}

#[tokio::test]
async fn payees_rename_failure_keeps_the_sheet_and_says_why() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open_payees(three_payees(), json!([])).await;
			press(&mut tester, &button("Change Amazon")).await;
			press(&mut tester, &button("Rename Amazon")).await;
			tester
				.enter_text(&Finder::label("Payee name"), "Netflix")
				.unwrap();
			press(&mut tester, &button("Save")).await;
			api.screen(
				"payee/update",
				json!({"payeeId": "amazon", "name": "Netflix"}),
			)
			.await
			.fail(
				400,
				json!({"code": "InvalidInput", "message": "A payee with this name already exists"}),
			);
			wait_for(
				&mut tester,
				"Couldn't rename the payee. A payee may already have that name.",
			)
			.await;
			tester.get(&Finder::label("Payee name")).unwrap();
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn payees_merge_moves_one_payee_into_another() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open_payees(three_payees(), json!([])).await;
			press(&mut tester, &button("Change Amazon")).await;
			press(&mut tester, &button("Merge Amazon into another payee")).await;
			wait_for(&mut tester, "Merge Amazon into").await;
			// The payee being merged is not offered as its own target.
			absent(&tester, &Finder::aria_role(Role::Radio, "Amazon"));
			let confirm = tester.find(&button("Merge payees")).unwrap();
			assert_eq!(confirm.props.enabled, Some(false));
			tester
				.tap(&Finder::aria_role(Role::Radio, "Whole Foods"))
				.unwrap();
			press(&mut tester, &button("Merge payees")).await;
			api.screen(
				"payee/merge",
				json!({"sourcePayeeId": "amazon", "targetPayeeId": "whole"}),
			)
			.await
			.reply(json!(3));
			api.reloaded(
				json!([payee("whole", "Whole Foods"), payee("netflix", "Netflix")]),
				json!([]),
			)
			.await;
			wait_for(&mut tester, "Payees merged. 3 transactions moved.").await;
			wait_gone(&mut tester, &Finder::text("Amazon")).await;
		})
		.await;
}

#[tokio::test]
async fn payees_delete_asks_first_then_offers_undo() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open_payees(three_payees(), json!([])).await;
			press(&mut tester, &button("Change Netflix")).await;
			press(&mut tester, &button("Delete Netflix")).await;
			wait_for(
				&mut tester,
				"Delete Netflix? Its transactions keep their amounts and categories, without a payee.",
			)
			.await;
			// Keeping it sends nothing.
			press(&mut tester, &button("Keep it")).await;
			api.quiet().await;
			press(&mut tester, &button("Change Netflix")).await;
			press(&mut tester, &button("Delete Netflix")).await;
			press(&mut tester, &button("Delete payee")).await;
			api.screen("payee/delete", json!({"payeeId": "netflix"}))
				.await
				.reply(payee("netflix", "Netflix"));
			api.reloaded(
				json!([payee("whole", "Whole Foods"), payee("amazon", "Amazon")]),
				json!([]),
			)
			.await;
			wait_for(&mut tester, "Payee deleted.").await;
			// Undo adds a payee with the same name back.
			press(&mut tester, &button("Undo")).await;
			api.screen(
				"payee/create",
				json!({"entityId": "home", "name": "Netflix"}),
			)
			.await
			.reply(payee("netflix-2", "Netflix"));
			api.reloaded(three_payees(), json!([])).await;
			wait_for(
				&mut tester,
				"Payee restored. Its old transactions stay without a payee.",
			)
			.await;
		})
		.await;
}

#[tokio::test]
async fn payees_default_category_is_the_payees_rule() {
	LocalSet::new()
		.run_until(async {
			let payees = json!([payee("tesco", "Tesco"), payee("amazon", "Amazon")]);
			let (mut api, mut tester, _) = open_payees(payees.clone(), json!([tesco_rule()])).await;
			wait_for(&mut tester, "Default category: Living / Groceries").await;

			// Amazon has none yet: choosing one upserts its rule.
			press(&mut tester, &button("Change Amazon")).await;
			press(&mut tester, &button("Default category for Amazon")).await;
			wait_for_widget(
				&mut tester,
				&Finder::aria_role(Role::Radio, "Fun / Eating out"),
			)
			.await;
			// A hidden category is not offered.
			absent(&tester, &Finder::aria_role(Role::Radio, "Fun / Old hobby"));
			tester
				.tap(&Finder::aria_role(Role::Radio, "Fun / Eating out"))
				.unwrap();
			api.screen(
				"transactionRule/upsert",
				json!({"entityId": "home", "payeeId": "amazon", "envelopeId": "eating", "enabled": true}),
			)
			.await
			.reply(rule("rule-2", "amazon", "eating", true));
			let rules = json!([tesco_rule(), rule("rule-2", "amazon", "eating", true)]);
			api.reloaded(payees.clone(), rules).await;
			wait_for(&mut tester, "Default category saved.").await;
			wait_for(&mut tester, "Default category: Fun / Eating out").await;

			// "No default category" deletes Tesco's rule.
			press(&mut tester, &button("Change Tesco")).await;
			press(&mut tester, &button("Default category for Tesco")).await;
			tester
				.tap(&Finder::aria_role(Role::Radio, "No default category"))
				.unwrap();
			api.screen("transactionRule/delete", json!({"ruleId": "rule-1"}))
				.await
				.reply(tesco_rule());
			api.reloaded(payees, json!([rule("rule-2", "amazon", "eating", true)]))
				.await;
			wait_gone(
				&mut tester,
				&Finder::text("Default category: Living / Groceries"),
			)
			.await;
		})
		.await;
}

// ── Transaction rules (earlier `rule_list_screen_test`) ─────────────────

async fn open_rules(
	rules: Value,
	payees: Value,
) -> (
	Fixture,
	leptoskit_testing::WidgetTester,
	crate::routes::Navigation,
) {
	let mut api = Fixture::new().await;
	let (mut tester, navigation) = mount(api.session.clone(), Rules::new("home"));
	resize(&mut tester, 390.0, 4000.0);
	api.screen_reads(Answer::Reply(payees), Answer::Reply(rules))
		.await;
	(api, tester, navigation)
}

fn tesco() -> Value {
	json!([payee("tesco", "Tesco")])
}

#[tokio::test]
async fn rules_renders_the_loading_panel_while_rules_load() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Rules::new("home"));
			let _held = api.screen_reads(Answer::Reply(tesco()), Answer::Hold).await;
			wait_for(&mut tester, "Loading rules…").await;
		})
		.await;
}

#[tokio::test]
async fn rules_renders_the_problem_panel_when_rules_fail_to_load() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Rules::new("home"));
			api.screen_reads(Answer::Reply(tesco()), Answer::Fail).await;
			wait_for(&mut tester, "Couldn't load transaction rules.").await;
			tester.get(&button("Retry")).unwrap();
		})
		.await;
}

#[tokio::test]
async fn rules_renders_the_empty_state_with_its_add_prompt() {
	LocalSet::new()
		.run_until(async {
			let (_api, mut tester, _) = open_rules(json!([]), tesco()).await;
			wait_for_widget(&mut tester, &Finder::test_id("rule-list-empty")).await;
			wait_for(
				&mut tester,
				"No rules yet. Create rules to fill in a category when a payee is chosen.",
			)
			.await;
			tester.get(&button("Add rule")).unwrap();
		})
		.await;
}

#[tokio::test]
async fn rules_shows_the_title_the_back_action_and_add() {
	LocalSet::new()
		.run_until(async {
			let (_api, mut tester, navigation) = open_rules(json!([tesco_rule()]), tesco()).await;
			wait_for(&mut tester, "Transaction rules").await;
			tester.get(&button("Add rule")).unwrap();
			guard(&mut tester, "Transaction rules");
			resize(&mut tester, 390.0, 4000.0);
			press(&mut tester, &button("Back to More")).await;
			assert_eq!(
				navigation.current(),
				Route::More(More {
					entity_id: "home".into()
				})
			);
		})
		.await;
}

#[tokio::test]
async fn rules_lists_payee_and_envelope_names() {
	LocalSet::new()
		.run_until(async {
			let (_api, mut tester, _) = open_rules(json!([tesco_rule()]), tesco()).await;
			wait_for(&mut tester, "Tesco").await;
			wait_for(&mut tester, "Living / Groceries").await;
			assert!(!tester.query_all_by_text("Enabled").is_empty());
			assert_accessible(&tester, "Transaction rules");
		})
		.await;
}

#[tokio::test]
async fn rules_falls_back_to_unknown_payee_and_envelope() {
	LocalSet::new()
		.run_until(async {
			let (_api, mut tester, _) =
				open_rules(json!([rule("rule-1", "gone", "missing", true)]), tesco()).await;
			wait_for(&mut tester, "Unknown payee").await;
			wait_for(&mut tester, "Unknown category").await;
		})
		.await;
}

#[tokio::test]
async fn rules_toggles_a_rule_through_update() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open_rules(json!([tesco_rule()]), tesco()).await;
			let toggle = Finder::aria_role(Role::Checkbox, "Rule for Tesco is on");
			press(&mut tester, &toggle).await;
			api.screen(
				"transactionRule/update",
				json!({"ruleId": "rule-1", "envelopeId": null, "enabled": false}),
			)
			.await
			.reply(rule("rule-1", "tesco", "groceries", false));
			api.reloaded(
				tesco(),
				json!([rule("rule-1", "tesco", "groceries", false)]),
			)
			.await;
			wait_for(&mut tester, "Disabled").await;
		})
		.await;
}

#[tokio::test]
async fn rules_shows_the_disabled_label_for_an_inactive_rule() {
	LocalSet::new()
		.run_until(async {
			let rules = json!([
				rule("rule-1", "tesco", "groceries", false),
				rule("rule-2", "tesco", "eating", true)
			]);
			let (_api, mut tester, _) = open_rules(rules, tesco()).await;
			wait_for(&mut tester, "Fun / Eating out").await;
			assert!(tester.query_all_by_text("Disabled").len() >= 2);
		})
		.await;
}

#[tokio::test]
async fn rules_shows_the_summary_card_and_filters_by_disabled() {
	LocalSet::new()
		.run_until(async {
			let rules = json!([
				rule("rule-1", "tesco", "groceries", false),
				rule("rule-2", "tesco", "eating", true)
			]);
			let (_api, mut tester, _) = open_rules(rules, tesco()).await;
			wait_for(&mut tester, "2 total").await;
			tester.get(&button("Enabled")).unwrap();
			press(&mut tester, &button("Disabled")).await;
			wait_gone(&mut tester, &Finder::text("Fun / Eating out")).await;
			wait_for(&mut tester, "Living / Groceries").await;
			assert_eq!(
				tester
					.find_all(&Finder::aria_role(Role::Checkbox, "Rule for Tesco is on"))
					.len(),
				1
			);
			press(&mut tester, &button("Enabled")).await;
			wait_gone(&mut tester, &Finder::text("Living / Groceries")).await;
		})
		.await;
}

#[tokio::test]
async fn rules_suggests_rules_from_history_and_adds_one_with_a_tap() {
	LocalSet::new()
		.run_until(async {
			crate::routes::budgets::entity_id::more::rules::READS_SUGGESTIONS.set(true);
			let (mut api, mut tester, _) = open_rules(json!([]), tesco()).await;
			crate::routes::budgets::entity_id::more::rules::READS_SUGGESTIONS.set(false);
			wait_for(&mut tester, "Suggested from your history").await;
			wait_for(&mut tester, "6 payments this year went here").await;
			tester.get(&Finder::text("Living / Groceries")).unwrap();
			// On a phone a card is as tall as what it says, not stretched.
			let add = tester.get(&button("Add rule for Tesco")).unwrap().frame;
			let name = tester.get(&Finder::text("Tesco")).unwrap().frame;
			assert!(add.y + add.height - name.y < 160.0, "{name:?} {add:?}");
			absent(&tester, &button("Add all 1 rules"));
			press(&mut tester, &button("Add rule for Tesco")).await;
			api.screen(
				"transactionRule/create",
				json!({"entityId": "home", "payeeId": "tesco", "envelopeId": "groceries"}),
			)
			.await
			.reply(tesco_rule());
			api.reloaded(tesco(), json!([tesco_rule()])).await;
			wait_for(&mut tester, "Rule created.").await;
		})
		.await;
}

#[tokio::test]
async fn rules_the_add_dialog_creates_a_rule_for_a_payee_and_envelope() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open_rules(json!([]), tesco()).await;
			press(&mut tester, &button("Add rule")).await;
			wait_for(&mut tester, "When payee is").await;
			wait_for(&mut tester, "Assign to category").await;
			// Save waits for both choices.
			assert_eq!(
				tester.find(&button("Save")).unwrap().props.enabled,
				Some(false)
			);
			tester
				.tap(&Finder::aria_role(Role::Radio, "Tesco"))
				.unwrap();
			tester
				.tap(&Finder::aria_role(Role::Radio, "Living / Groceries"))
				.unwrap();
			press(&mut tester, &button("Save")).await;
			api.screen(
				"transactionRule/create",
				json!({"entityId": "home", "payeeId": "tesco", "envelopeId": "groceries"}),
			)
			.await
			.reply(tesco_rule());
			api.reloaded(tesco(), json!([tesco_rule()])).await;
			wait_for(&mut tester, "Rule created.").await;
		})
		.await;
}

#[tokio::test]
async fn rules_deletes_a_rule_after_confirmation() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, _) = open_rules(json!([tesco_rule()]), tesco()).await;
			press(&mut tester, &button("Delete rule for Tesco")).await;
			wait_for(&mut tester, "Delete the rule for Tesco?").await;
			press(&mut tester, &button("Delete rule")).await;
			api.screen("transactionRule/delete", json!({"ruleId": "rule-1"}))
				.await
				.reply(tesco_rule());
			api.reloaded(tesco(), json!([])).await;
			wait_for(&mut tester, "Rule deleted.").await;
		})
		.await;
}
