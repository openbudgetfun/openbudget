//! The Plan's month tools against a stub server, ported from the earlier
//! app's Plan tests: copy last month (the header button, its confirmation
//! and Cancel), templates, quick budget, age of money (its provider tests),
//! the Spotlight summary and "Cost to be me" (the edit-plan screen test),
//! the ready to assign breakdown, credit card payments, the category note
//! and group order.

use leptoskit::native::Role;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_api::BudgetMonth;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use super::READS_DEPTH;
use super::cards;
use super::quick::Suggestion;
use super::summary::monthly_targets;
use super::summary::priorities;
use super::summary;
use crate::components::balances::budget_amount;
use crate::routes::Plan;
use crate::test_api::*;

const SHOWN: i32 = 202612;

/// What the Plan opens with when `current` is the month in progress.
fn opened(current: i32, plan: Value) -> Value {
	json!({"entity": {
		"id": "home", "ownerId": "test-user", "name": "Home", "kind": "individual",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0,
		"createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z"
	}, "currentMonth": current, "plan": plan})
}

fn group(id: &str, name: &str, order: i32, hidden: bool) -> Value {
	json!({"id": id, "entityId": "home", "name": name, "sortOrder": order, "isHidden": hidden,
		"createdAt": "now", "updatedAt": "now"})
}

/// One category's month. `goal` is `(kind, amount)`.
fn row(
	id: &str,
	name: &str,
	group: &str,
	allocated: i64,
	activity: i64,
	goal: Option<(&str, i64, i64)>,
	note: Option<&str>,
) -> Value {
	let mut value = json!({
		"envelope": {"id": id, "entityId": "home", "categoryId": group, "name": name,
			"sortOrder": 0, "isHidden": false, "createdAt": "now", "updatedAt": "now", "note": note},
		"carryoverMinor": 0, "allocatedMinor": allocated, "activityMinor": activity,
		"availableMinor": allocated + activity, "goalUnderfundedMinor": 0,
	});
	if let Some((kind, amount, underfunded)) = goal {
		value["goal"] = json!({"id": format!("goal-{id}"), "entityId": "home", "envelopeId": id,
			"kind": kind, "amountMinor": amount});
		value["goalUnderfundedMinor"] = json!(underfunded);
	}
	value
}

/// December 2026 of the "Home" budget: Food and Clothing under Needs with
/// targets, Cinema under Fun, and a hidden group between them.
fn month(key: i32, food_allocated: i64) -> Value {
	json!({
		"entityId": "home", "month": key, "currencyCode": "GBP",
		"categories": [group("needs", "Needs", 0, false), group("old", "Old", 1, true), group("fun", "Fun", 2, false)],
		"summary": {"month": key, "incomeMinor": 800_000, "uncategorizedMinor": -1_999, "fxDifferenceMinor": 0,
			"allocatedMinor": food_allocated + 40_000, "activityMinor": -50_000, "overspentLastMonthMinor": 2_500,
			"assignedInFutureMinor": 10_000, "readyToAssignMinor": 625_501, "availableMinor": 110_000},
		"envelopes": [
			row("food", "Food", "needs", food_allocated, -40_000, Some(("monthlyFunding", 150_000, 30_000)), Some("Weekly shop")),
			row("clothing", "Clothing", "needs", 40_000, -10_000, Some(("targetBalance", 100_000, 70_000)), None),
			row("cinema", "Cinema", "fun", 0, 0, None, None),
		]
	})
}

fn parsed(value: Value) -> BudgetMonth {
	serde_json::from_value(value).unwrap()
}

/// Opens the Plan on December 2026 and answers its one read.
async fn open(api: &mut Fixture, route: Plan) -> (WidgetTester, crate::routes::Navigation) {
	let (mut tester, navigation) = mount(api.session.clone(), route);
	resize(&mut tester, 390.0, 2200.0);
	api.expect(
		"budget/open",
		Some("test-token"),
		json!({"entityId": "home", "month": null}),
	)
	.await
	.reply(opened(SHOWN, month(SHOWN, 120_000)));
	wait_for(&mut tester, "Clothing").await;
	(tester, navigation)
}

fn plan_with(sheet: Option<&str>, cat: Option<&str>) -> Plan {
	Plan {
		sheet: sheet.map(str::to_owned),
		cat: cat.map(str::to_owned),
		..Plan::new("home")
	}
}

/// The next request, drawing the screen while it waits so reads that a
/// render starts are sent.
async fn next(api: &mut Fixture, tester: &mut WidgetTester) -> Request {
	for _ in 0..300 {
		tester.pump();
		if let Ok(Some(request)) =
			tokio::time::timeout(std::time::Duration::from_millis(10), api.requests.recv()).await
		{
			return request;
		}
	}
	panic!("a request should arrive\n{}", tester.describe());
}

/// The next request, which must be this one exactly.
async fn expect(api: &mut Fixture, tester: &mut WidgetTester, path: &str, body: Value) -> Request {
	let request = next(api, tester).await;
	assert_eq!(request.path, path);
	assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
	assert_eq!(request.body, body, "body of {path}");
	request
}

/// Answers the recent activity a category's details read.
async fn answer_activity(api: &mut Fixture, tester: &mut WidgetTester) {
	let request = next(api, tester).await;
	assert_eq!(request.path, "transaction/list");
	request.reply(json!({"items": [], "nextCursor": null}));
}

// ── Pure parts ──────────────────────────────────────────────────────────

#[test]
fn quick_budget_takes_last_month_and_three_month_averages_in_whole_units() {
	// From the earlier app's quick budget provider: the latest month gives
	// "last month", spending is the size of the activity, a month without
	// the category counts as nothing, and the averages divide by three,
	// truncating.
	let months = vec![
		Some(parsed(month(202611, 100_000))),
		Some(parsed(month(202610, 50_001))),
		None,
	];
	let suggestion = Suggestion::from_months(&months, "food");
	assert_eq!(
		suggestion,
		Suggestion {
			last_assigned_minor: 100_000,
			last_spent_minor: 40_000,
			average_assigned_minor: 50_000,
			average_spent_minor: 26_666,
		}
	);
	// A category the earlier months never had suggests nothing.
	assert_eq!(
		Suggestion::from_months(&months, "missing"),
		Suggestion::default()
	);
	// Taking money back leaves a negative allocation; its average truncates
	// toward zero as the earlier app's integer division did.
	let mut negative = parsed(month(202611, -100));
	negative.envelopes[0].activity_minor = i64::MIN;
	let suggestion = Suggestion::from_months(&[Some(negative), None, None], "food");
	assert_eq!(suggestion.average_assigned_minor, -33);
	assert_eq!(suggestion.last_spent_minor, i64::MAX);
	assert_eq!(suggestion.average_spent_minor, 3_074_457_345_618_258_602);
}

#[test]
fn cost_to_be_me_adds_shown_targets_and_compares_them_with_income() {
	let mut shown = parsed(month(SHOWN, 120_000));
	assert_eq!(monthly_targets(&shown), 250_000);
	assert_eq!(summary::share_percent(250_000, 800_000), Some(31));
	assert_eq!(summary::share_percent(250_000, 0), None);
	assert_eq!(
		summary::share_percent(i64::MAX, 1),
		Some(i128::from(i64::MAX) * 100)
	);
	// A hidden category's target is not part of the plan on show.
	shown.envelopes[1].envelope.is_hidden = true;
	assert_eq!(monthly_targets(&shown), 150_000);
	assert_eq!(
		priorities(&parsed(month(SHOWN, 120_000))),
		[
			("clothing".to_owned(), "Clothing".to_owned(), 70_000),
			("food".to_owned(), "Food".to_owned(), 30_000),
		]
	);
}

#[test]
fn card_spending_adds_outflows_only_and_lists_open_cards() {
	let views: Vec<openbudget_api::TransactionView> = serde_json::from_value(json!([
		{"transaction": {"accountId": "visa", "date": "2026-12-02", "amountMinor": -2_000},
			"accountCurrencyCode": "GBP", "accountName": "Visa"},
		{"transaction": {"accountId": "visa", "date": "2026-12-03", "amountMinor": 10_000},
			"accountCurrencyCode": "GBP", "accountName": "Visa"},
		{"transaction": {"accountId": "visa", "date": "2026-12-04", "amountMinor": i64::MIN},
			"accountCurrencyCode": "GBP", "accountName": "Visa"},
	]))
	.unwrap();
	assert_eq!(cards::spent(&views[..2]), 2_000);
	assert_eq!(cards::spent(&views), i64::MAX);
	let accounts: Vec<openbudget_api::Account> = serde_json::from_value(json!([
		account("visa", "Visa", "creditCard", "GBP", -45_000, None),
		account(
			"old",
			"Old card",
			"creditCard",
			"GBP",
			0,
			Some("2026-01-01T00:00:00.000Z")
		),
		account("bank", "Bank", "checking", "GBP", 90_000, None),
	]))
	.unwrap();
	let open: Vec<_> = cards::open_cards(&accounts)
		.into_iter()
		.map(|card| card.name.as_str())
		.collect();
	assert_eq!(open, ["Visa"]);
}

#[test]
fn a_group_moves_past_the_shown_group_beside_it_with_every_group_listed() {
	let shown = parsed(month(SHOWN, 0));
	let names = |id: &str| -> Vec<(&'static str, Vec<String>)> {
		crate::components::plan_structure::group_moves(&shown, id)
	};
	// The hidden group stays in the list the server is sent.
	assert_eq!(
		names("fun"),
		[(
			"Move group up",
			vec!["fun".to_owned(), "needs".into(), "old".into()]
		)]
	);
	assert_eq!(
		names("needs"),
		[(
			"Move group down",
			vec!["old".to_owned(), "fun".into(), "needs".into()]
		)]
	);
	assert!(
		names("old").is_empty(),
		"a hidden group is not moved from the Plan"
	);
}

#[test]
fn the_breakdown_lists_every_figure_and_an_exchange_difference_only_when_there_is_one() {
	for (fx, shown) in [(0, false), (-1_234, true)] {
		let mut value = month(SHOWN, 120_000);
		value["summary"]["fxDifferenceMinor"] = json!(fx);
		let plan = parsed(value);
		let tester = WidgetTester::new(move || summary::breakdown(&plan), 390.0, 1200.0).unwrap();
		for (label, figure) in [
			("Income this month", "£8,000.00"),
			("Spent without a category", "£19.99"),
			("Assigned this month", "£1,600.00"),
			("Overspent last month", "-£25.00"),
			("Assigned in future months", "-£100.00"),
			("Available in categories", "£1,100.00"),
			("Ready to assign", "£6,255.01"),
		] {
			tester.find(&Finder::text(label)).unwrap();
			tester.find(&Finder::text(figure)).unwrap();
		}
		assert_eq!(
			tester.query_all_by_text("Exchange-rate difference").len(),
			usize::from(shown),
			"fx {fx}"
		);
		if shown {
			tester.find(&Finder::text("-£12.34")).unwrap();
		}
		assert!(tester.query_all_by_text("Already in accounts you added").is_empty());
	}
}

/// An account added this month brings its balance with it, which nobody
/// earned this month.
#[test]
fn money_already_in_a_new_account_is_not_this_months_income() {
	let mut value = month(SHOWN, 120_000);
	value["summary"]["startingMinor"] = json!(500_000);
	let plan = parsed(value);
	let tester = WidgetTester::new(move || summary::breakdown(&plan), 390.0, 1200.0).unwrap();
	for words in ["Income this month", "£3,000.00", "Already in accounts you added", "£5,000.00"] {
		tester.find(&Finder::text(words)).unwrap();
	}
}

#[test]
fn hidden_amounts_mask_every_new_figure() {
	openbudget_money::set_display_style(openbudget_money::DisplayStyle {
		hidden: true,
		..Default::default()
	});
	let plan = parsed(month(SHOWN, 120_000));
	let tester = WidgetTester::new(move || summary::breakdown(&plan), 390.0, 1200.0).unwrap();
	let described = tester.describe();
	openbudget_money::set_display_style(openbudget_money::DisplayStyle::default());
	assert!(!described.contains('£'), "{described}");
	assert!(!described.contains("8,000"), "{described}");
	assert!(described.contains("••••"));
}

fn account(
	id: &str,
	name: &str,
	kind: &str,
	currency: &str,
	balance: i64,
	closed: Option<&str>,
) -> Value {
	json!({"id": id, "entityId": "home", "name": name, "kind": kind, "currencyCode": currency,
		"balanceSource": "manual", "balanceMinor": balance, "onBudget": true, "closedAt": closed})
}

// ── On the Plan ─────────────────────────────────────────────────────────

#[tokio::test(flavor = "current_thread")]
async fn copying_last_month_is_confirmed_first_and_cancel_sends_nothing() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = open(&mut api, Plan::new("home")).await;
			// The month tools sit under ready to assign, where the earlier
			// app's header had Copy Last Month.
			press(&mut tester, &button("Month tools")).await;
			press(&mut tester, &button("Copy last month's plan")).await;
			wait_for(
				&mut tester,
				"Copies every amount assigned in November 2026 into December 2026. Amounts already assigned in December 2026 are replaced.",
			)
			.await;
			press(&mut tester, &button("Cancel")).await;
			wait_gone(&mut tester, &Finder::test_id("plan-copy-confirm")).await;
			api.quiet().await;

			press(&mut tester, &button("Month tools")).await;
			press(&mut tester, &button("Copy last month's plan")).await;
			press(&mut tester, &Finder::test_id("plan-copy-confirm")).await;
			expect(&mut api, &mut tester, "budget/copyMonth", json!({"entityId": "home", "fromMonth": 202611, "toMonth": SHOWN}),
			)
			.await
			.fail(500, json!({"error": "unavailable"}));
			// A failure keeps the month and the sheet, and says so.
			wait_for(&mut tester, "Could not copy last month's plan. Nothing changed. Try again.").await;
			assert!(tester.query_all_by_text("£590.00").is_empty());

			press(&mut tester, &Finder::test_id("plan-copy-confirm")).await;
			expect(&mut api, &mut tester, "budget/copyMonth", json!({"entityId": "home", "fromMonth": 202611, "toMonth": SHOWN}),
			)
			.await
			.reply(month(SHOWN, 99_000));
			wait_for(&mut tester, "Copied the plan from November 2026 into December 2026.").await;
			wait_for(&mut tester, "£590.00").await;
			absent(&tester, &Finder::test_id("plan-copy-confirm"));
			api.quiet().await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn templates_are_saved_listed_applied_and_deleted() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = open(&mut api, Plan::new("home")).await;
			press(&mut tester, &button("Month tools")).await;
			press(&mut tester, &button("Templates")).await;
			expect(
				&mut api,
				&mut tester,
				"budget/listTemplates",
				json!({"entityId": "home"}),
			)
			.await
			.reply(json!([]));
			wait_for(&mut tester, "No templates yet.").await;
			// Nothing is saved without a name, and the reason is said.
			wait_for(&mut tester, "Enter a template name.").await;
			tester
				.enter_text(&Finder::label("Template name"), "Standard month")
				.unwrap();
			press(&mut tester, &Finder::test_id("plan-template-save")).await;
			let template = json!({"id": "t1", "entityId": "home", "name": "Standard month",
				"createdAt": "2026-12-01T00:00:00.000Z", "updatedAt": "2026-12-01T00:00:00.000Z"});
			expect(
				&mut api,
				&mut tester,
				"budget/saveTemplate",
				json!({"entityId": "home", "month": SHOWN, "name": "Standard month"}),
			)
			.await
			.reply(template.clone());
			expect(
				&mut api,
				&mut tester,
				"budget/listTemplates",
				json!({"entityId": "home"}),
			)
			.await
			.reply(json!([template]));
			wait_for(&mut tester, "Saved the template Standard month.").await;
			wait_for(&mut tester, "Standard month").await;

			press(
				&mut tester,
				&button("Apply Standard month to December 2026"),
			)
			.await;
			expect(
				&mut api,
				&mut tester,
				"budget/applyTemplate",
				json!({"templateId": "t1", "month": SHOWN}),
			)
			.await
			.reply(month(SHOWN, 77_700));
			wait_for(&mut tester, "Applied Standard month to December 2026.").await;
			wait_for(&mut tester, "£377.00").await;

			// Opening the templates again reads them afresh.
			navigation.replace(plan_with(Some("templates"), None));
			expect(
				&mut api,
				&mut tester,
				"budget/listTemplates",
				json!({"entityId": "home"}),
			)
			.await
			.reply(json!([template]));
			wait_for(&mut tester, "Standard month").await;
			press(&mut tester, &button("Delete the template Standard month")).await;
			expect(
				&mut api,
				&mut tester,
				"budget/deleteTemplate",
				json!({"templateId": "t1"}),
			)
			.await
			.reply(Value::Null);
			expect(
				&mut api,
				&mut tester,
				"budget/listTemplates",
				json!({"entityId": "home"}),
			)
			.await
			.reply(json!([]));
			wait_for(&mut tester, "Deleted the template Standard month.").await;
			wait_for(&mut tester, "No templates yet.").await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn quick_budget_reads_three_earlier_months_and_assigns_the_choice() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = open(&mut api, Plan::new("home")).await;
			navigation.replace(plan_with(None, Some("food")));
			answer_activity(&mut api, &mut tester).await;
			press(&mut tester, &button("Quick budget")).await;
			let earlier = [
				(202611, Some(100_000)),
				(202610, Some(50_001)),
				(202609, None),
			];
			for (key, allocated) in earlier {
				let request = expect(
					&mut api,
					&mut tester,
					"budget/getMonth",
					json!({"entityId": "home", "month": key}),
				)
				.await;
				let mut value = month(key, allocated.unwrap_or(0));
				if allocated.is_none() {
					value["envelopes"].as_array_mut().unwrap().remove(0);
				}
				request.reply(value);
			}
			wait_for(&mut tester, "Quick budget for Food").await;
			wait_for_widget(&mut tester, &button("Average spent, £266.66. Assign it")).await;
			for (label, amount) in [
				("Assigned last month", "£1,000.00"),
				("Spent last month", "£400.00"),
				("Average assigned", "£500.00"),
				("Average spent", "£266.66"),
			] {
				tester
					.find(&button(&format!("{label}, {amount}. Assign it")))
					.unwrap();
			}
			// Food has £1,200.00 assigned: the average takes £700.00 back.
			press(&mut tester, &button("Average assigned, £500.00. Assign it")).await;
			expect(
				&mut api,
				&mut tester,
				"budget/moveMoney",
				json!({"entityId": "home", "month": SHOWN, "fromEnvelopeId": "food",
					"toEnvelopeId": null, "amountMinor": 70_000}),
			)
			.await
			.reply(month(SHOWN, 50_000));
			wait_for(
				&mut tester,
				"Took back £700.00 from Food. £6,255.01 ready to assign.",
			)
			.await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_category_note_is_shown_and_edited_from_its_details() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = open(&mut api, Plan::new("home")).await;
			// A category without a note says so, with the control to add one.
			navigation.replace(plan_with(None, Some("clothing")));
			answer_activity(&mut api, &mut tester).await;
			wait_for(&mut tester, "No note yet.").await;
			tester.find(&button("Add a note")).unwrap();

			navigation.replace(plan_with(None, Some("food")));
			answer_activity(&mut api, &mut tester).await;
			wait_for(&mut tester, "Weekly shop").await;
			press(&mut tester, &button("Edit note")).await;
			wait_for(&mut tester, "Note for Food").await;
			tester
				.enter_text(&Finder::label("Note"), "  Big shop on Fridays ")
				.unwrap();
			press(&mut tester, &Finder::test_id("plan-note-save")).await;
			let request = next(&mut api, &mut tester).await;
			assert_eq!(request.path, "envelope/update");
			assert_eq!(request.body["envelopeId"], "food");
			assert_eq!(request.body["note"], "Big shop on Fridays");
			assert_eq!(request.body["name"], Value::Null);
			request.reply(
				row(
					"food",
					"Food",
					"needs",
					0,
					0,
					None,
					Some("Big shop on Fridays"),
				)["envelope"]
					.clone(),
			);
			let mut refreshed = month(SHOWN, 120_000);
			refreshed["envelopes"][0]["envelope"]["note"] = json!("Big shop on Fridays");
			expect(
				&mut api,
				&mut tester,
				"budget/getMonth",
				json!({"entityId": "home", "month": SHOWN}),
			)
			.await
			.reply(refreshed);
			wait_for(&mut tester, "Saved the note for Food.").await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_group_moves_up_with_the_whole_order_sent() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = open(&mut api, Plan::new("home")).await;
			navigation.replace(plan_with(Some("group:fun"), None));
			press(&mut tester, &button("Move group up")).await;
			absent(&tester, &button("Move group down"));
			expect(
				&mut api,
				&mut tester,
				"category/reorder",
				json!({"entityId": "home", "categoryIds": ["fun", "needs", "old"]}),
			)
			.await
			.reply(json!([]));
			expect(
				&mut api,
				&mut tester,
				"budget/getMonth",
				json!({"entityId": "home", "month": SHOWN}),
			)
			.await
			.reply(month(SHOWN, 120_000));
			wait_for(&mut tester, "Moved Fun.").await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn only_an_empty_group_can_be_deleted() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = open(&mut api, Plan::new("home")).await;
			navigation.replace(plan_with(Some("group:fun"), None));
			wait_for(&mut tester, En.plan_group_delete_blocked()).await;
			absent(&tester, &button(En.plan_group_delete()));
			navigation.replace(plan_with(Some("group:old"), None));
			press(&mut tester, &button(En.plan_group_delete())).await;
			expect(
				&mut api,
				&mut tester,
				"category/delete",
				json!({"categoryId": "old"}),
			)
			.await
			.reply(Value::Null);
			let mut refreshed = month(SHOWN, 120_000);
			refreshed["categories"].as_array_mut().unwrap().remove(1);
			expect(
				&mut api,
				&mut tester,
				"budget/getMonth",
				json!({"entityId": "home", "month": SHOWN}),
			)
			.await
			.reply(refreshed);
			wait_for(&mut tester, &En.plan_group_deleted("Old")).await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn the_month_summary_lists_priorities_targets_and_cost_to_be_me() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = open(&mut api, Plan::new("home")).await;
			press(&mut tester, &button("Month tools")).await;
			press(&mut tester, &button("Month summary")).await;
			wait_for(&mut tester, "December 2026 summary").await;
			for text in [
				"Top priorities",
				"Total targets",
				"Still needed",
				"Assigned",
				"Spent",
				"Cost to be me",
				"Monthly targets",
				"Monthly income",
				"Targets come to 31% of this month's income.",
			] {
				tester.find(&Finder::text(text)).unwrap();
			}
			// Largest shortfall first.
			let first = tester
				.get(&button("Clothing, £700.00 still needed"))
				.unwrap()
				.frame;
			let second = tester
				.get(&button("Food, £300.00 still needed"))
				.unwrap()
				.frame;
			assert!(first.y < second.y);
			assert!(tester.query_all_by_text("£2,500.00").len() >= 2);
			press(&mut tester, &button("Clothing, £700.00 still needed")).await;
			match navigation.current() {
				crate::routes::Route::Plan(plan) => {
					assert_eq!(plan.cat.as_deref(), Some("clothing"));
					assert!(plan.sheet.is_none());
				}
				other => panic!("{other:?}"),
			}
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn age_of_money_reads_days_and_retries_a_failure() {
	READS_DEPTH.set(true);
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = open(&mut api, Plan::new("home")).await;
			let mut age = None;
			for _ in 0..2 {
				let request = next(&mut api, &mut tester).await;
				match request.path.as_str() {
					"report/ageOfMoney" => {
						assert_eq!(request.body, json!({"entityId": "home"}));
						age = Some(request);
					}
					"account/list" => request.reply(json!([])),
					other => panic!("unexpected {other}"),
				}
			}
			age.unwrap().fail(500, json!({"error": "unavailable"}));
			// A failed read stays beside the figure; the plan is all there.
			wait_for(&mut tester, "Age of money didn't load.").await;
			tester.find(&Finder::text("Clothing")).unwrap();
			press(&mut tester, &button("Retry")).await;
			expect(
				&mut api,
				&mut tester,
				"report/ageOfMoney",
				json!({"entityId": "home"}),
			)
			.await
			.reply(json!(42));
			wait_for(&mut tester, "Age of money: 42 days").await;
			api.quiet().await;
		})
		.await;
	READS_DEPTH.set(false);
}

#[tokio::test(flavor = "current_thread")]
async fn age_of_money_says_when_there_is_too_little_history() {
	READS_DEPTH.set(true);
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = open(&mut api, Plan::new("home")).await;
			for _ in 0..2 {
				let request = next(&mut api, &mut tester).await;
				match request.path.as_str() {
					"report/ageOfMoney" => request.reply(Value::Null),
					"account/list" => request.reply(json!([])),
					other => panic!("unexpected {other}"),
				}
			}
			wait_for(&mut tester, "Age of money: not enough history yet").await;
			api.quiet().await;
		})
		.await;
	READS_DEPTH.set(false);
}

#[tokio::test(flavor = "current_thread")]
async fn credit_cards_show_what_each_owes_and_spent_in_its_own_currency() {
	READS_DEPTH.set(true);
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = open(&mut api, Plan::new("home")).await;
			for _ in 0..2 {
				let request = next(&mut api, &mut tester).await;
				match request.path.as_str() {
					"report/ageOfMoney" => request.reply(json!(12)),
					"account/list" => {
						request.reply(json!([
							account("visa", "Visa", "creditCard", "GBP", -45_000, None),
							account("amex", "Travel card", "creditCard", "USD", -12_345, None),
							account(
								"old",
								"Old card",
								"creditCard",
								"GBP",
								-1,
								Some("2026-01-01T00:00:00.000Z")
							),
							account("bank", "Bank", "checking", "GBP", 90_000, None),
						]))
					}
					other => panic!("unexpected {other}"),
				}
			}
			let query = |account: &str, cursor: Value| {
				json!({"query": {"entityId": "home", "accountId": account,
					"fromDate": "2026-12-01T00:00:00.000Z", "toDate": "2026-12-31T00:00:00.000Z",
					"uncategorizedOnly": false, "limit": 200, "cursor": cursor}})
			};
			let item = |account: &str, minor: i64| {
				json!({"transaction": {"accountId": account, "date": "2026-12-02", "amountMinor": minor},
					"accountCurrencyCode": "GBP", "accountName": account})
			};
			// The first card's month runs to a second page.
			let mut first = query("visa", Value::Null);
			first["query"].as_object_mut().unwrap().remove("cursor");
			expect(&mut api, &mut tester, "transaction/list", first)
				.await
				.reply(
					json!({"items": [item("visa", -2_000), item("visa", 10_000)], "nextCursor": "page-2"}),
				);
			expect(
				&mut api,
				&mut tester,
				"transaction/list",
				query("visa", json!("page-2")),
			)
			.await
			.reply(json!({"items": [item("visa", -3_500)], "nextCursor": null}));
			let mut second = query("amex", Value::Null);
			second["query"].as_object_mut().unwrap().remove("cursor");
			expect(&mut api, &mut tester, "transaction/list", second)
				.await
				.reply(json!({"items": [item("amex", -1_001)], "nextCursor": null}));
			wait_for(&mut tester, "Credit card payments").await;
			tester.find(&Finder::text("Owes £450.00")).unwrap();
			tester
				.find(&Finder::text("£55.00 spent this month"))
				.unwrap();
			let owed = budget_amount(12_345, "USD");
			let spent = budget_amount(1_001, "USD");
			tester
				.find(&Finder::aria_role(
					Role::ListItem,
					&format!("Travel card: owes {owed}, {spent} spent this month"),
				))
				.unwrap();
			assert!(tester.query_all_by_text("Old card").is_empty());
			assert!(tester.query_all_by_text("Bank").is_empty());
			api.quiet().await;
		})
		.await;
	READS_DEPTH.set(false);
}
