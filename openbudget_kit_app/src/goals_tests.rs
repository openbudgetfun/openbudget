//! Goals against a stub server: a template's answers are sent in minor
//! units, the plan reads as sentences with the trims from the budget's own
//! spending, "Do you enjoy this?" answers are kept and replan, a goal is
//! saved only when asked, and ways to earn more come with their sources
//! and the guidance line.

use leptoskit::native::Role;
use leptoskit_testing::Finder;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::Goals;
use crate::routes::More;
use crate::routes::budgets::entity_id::more::goals::GUIDANCE;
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

fn input(id: &str, label: &str, kind: &str, default: Option<i64>) -> Value {
	json!({
		"id": id, "label": label, "kind": kind, "defaultValue": default,
		"optional": false, "help": null,
	})
}

fn start() -> Value {
	json!({
		"currencyCode": "GBP",
		"essentialsMonthlyMinor": 150_000,
		"templates": [
			{
				"kind": "travel", "title": "Travel more",
				"example": "Visit 10 countries this year", "defaultMonths": 12,
				"inputs": [
					input("trips", "Trips", "count", Some(10)),
					input("costPerTrip", "Cost of each trip", "money", None),
				],
			},
			{
				"kind": "emergencyFund", "title": "A safety net",
				"example": "Three months of essentials", "defaultMonths": 12,
				"inputs": [input("months", "Months of essentials", "count", Some(3))],
			},
		],
		"suggestions": [{
			"kind": "emergencyFund", "reason": "thinSafetyNet",
			"sentence": "Your cash would cover about 1 month of essentials.",
			"amountMinor": 450_000,
		}],
	})
}

fn source(id: &str, title: &str, url: &str, grade: &str) -> Value {
	json!({"id": id, "title": title, "url": url, "grade": grade})
}

fn ideas() -> Value {
	json!({
		"countryCode": "GB",
		"sectorId": null,
		"disclaimerKey": "gb",
		"ideas": [
			{
				"id": "tutoring", "category": "skills", "title": "Tutoring",
				"question": "Do you enjoy teaching?", "questionKey": "income.tutoring",
				"earnings": "Often £25 to £45 an hour.",
				"firstSteps": ["Pick one subject you know well."],
				"watchOut": "Evenings and weekends go first.",
				"taxNote": "Tell HMRC if you earn over £1,000 a year.",
				"enjoys": null, "sourceIds": ["findtutors-2026"],
			},
			{
				"id": "streaming", "category": "creative", "title": "Streaming",
				"question": "Do you enjoy streaming?", "questionKey": "income.streaming",
				"earnings": "Most streamers earn little at first.",
				"firstSteps": ["Stream on a set schedule."],
				"watchOut": "It takes months to grow an audience.",
				"taxNote": null, "enjoys": null, "sourceIds": ["twitch-monetization-2026"],
			},
		],
		"payBenchmarks": [{
			"id": "gb-professional", "countryCode": "GB", "group": "occupation",
			"label": "Professional occupations", "medianAnnualMinor": 5_068_300,
			"hourlyMinor": null, "currencyCode": "GBP", "period": "April 2026",
			"basis": "Full-time employees", "sourceId": "ons-ashe-2026",
		}],
		"sources": [source(
			"ons-ashe-2026", "ONS: Annual Survey of Hours and Earnings 2026",
			"https://www.ons.gov.uk/employmentandlabourmarket/peopleinwork/earningsandworkinghours",
			"primary",
		)],
	})
}

fn plan(pace: &str, enjoys: Value) -> Value {
	json!({
		"currencyCode": "GBP", "kind": "travel", "title": "Visit 10 countries",
		"targetMinor": 800_000, "savedMinor": 0, "months": 12,
		"targetDate": "2027-12-31", "growthBps": 0,
		"monthlyNeededMinor": 66_667, "surplusNowMinor": 50_000, "gapMinor": 16_667,
		"adjustments": [{
			"envelopeId": "e1", "name": "Eating out", "monthlyMinor": 30_000,
			"trimMinor": 7_500, "enjoyed": enjoys == json!(true),
		}],
		"trimsMinor": 7_500, "incomeNeededMinor": 9_167,
		"monthsAtCurrentPace": 16, "pace": pace,
		"workings": ["10 trips at £800.00 each."],
		"illustrations": [],
		"spendingQuestions": [{
			"questionKey": "spending.e1", "envelopeId": "e1", "name": "Eating out",
			"monthlyMinor": 30_000, "question": "Do you enjoy eating out?", "enjoys": enjoys,
		}],
		"baselineNotes": [],
		"assumptions": ["Spare money is your average over the last 3 months."],
		"sources": [],
		"signposts": [source(
			"moneyhelper-debt-save-invest", "MoneyHelper: should I save or invest?",
			"https://www.moneyhelper.org.uk/en/savings/how-to-save/should-i-save-or-invest",
			"primary",
		)],
		"disclaimerKey": "gb",
	})
}

fn saved_goal(id: &str, title: &str) -> Value {
	json!({
		"goal": {
			"id": id, "entityId": "home", "envelopeId": "g1", "kind": "travel",
			"title": title, "targetMinor": 800_000, "currencyCode": "GBP",
			"targetDate": "2027-12-31", "answersJson": "{}", "growthBps": 0,
		},
		"envelopeName": title, "savedMinor": 0, "monthlyNeededMinor": 66_667,
		"monthsLeft": 12, "pace": "needsTrims",
	})
}

impl Fixture {
	/// The next request that is not the budget's own reads, which must be
	/// this one exactly.
	async fn goal(&mut self, path: &str, body: Value) -> Request {
		loop {
			let request = self.next().await;
			match request.path.as_str() {
				"entity/list" => {
					request.reply(json!([household()]));
					continue;
				}
				"account/list" => {
					request.reply(json!([]));
					continue;
				}
				_ => {}
			}
			assert_eq!(request.path, path, "{}", request.body);
			assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
			assert_eq!(request.body, body, "body of {path}");
			return request;
		}
	}

	/// Answers the screen's three reads: templates, saved goals and ways
	/// to earn more (fired concurrently).
	async fn opened(&mut self, goals: Value) {
		let home = json!({"entityId": "home"});
		let (mut got_start, mut got_list, mut got_ideas) = (false, false, false);
		while !(got_start && got_list && got_ideas) {
			let request = self.next().await;
			match request.path.as_str() {
				"entity/list" => request.reply(json!([household()])),
				"account/list" => request.reply(json!([])),
				"goal/start" => {
					assert!(!got_start, "duplicate goal/start");
					assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
					assert_eq!(request.body, home, "body of goal/start");
					got_start = true;
					request.reply(start());
				}
				"goal/list" => {
					assert!(!got_list, "duplicate goal/list");
					assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
					assert_eq!(request.body, home, "body of goal/list");
					got_list = true;
					request.reply(goals.clone());
				}
				"goal/incomeIdeas" => {
					assert!(!got_ideas, "duplicate goal/incomeIdeas");
					assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
					assert_eq!(request.body, home, "body of goal/incomeIdeas");
					got_ideas = true;
					request.reply(ideas());
				}
				other => panic!("unexpected startup request {other}: {}", request.body),
			}
		}
	}
}

fn travel_request() -> Value {
	json!({
		"entityId": "home",
		"request": {
			"kind": "travel", "title": "Visit 10 countries",
			"answers": {"costPerTrip": 80_000, "trips": 10}, "months": 12,
		},
	})
}

#[tokio::test]
async fn a_goal_is_planned_from_spending_answered_and_saved_when_asked() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(api.session.clone(), Goals::welcome("home"));
			api.opened(json!([])).await;
			resize(&mut tester, 390.0, 9000.0);
			wait_for(
				&mut tester,
				"Your budget is ready. What would you like your money to do? Set a goal, or go straight to your plan.",
			)
			.await;
			// The budget's own habits point to a goal.
			wait_for(&mut tester, "Your cash would cover about 1 month of essentials.").await;
			api.quiet().await;

			tester
				.tap(&Finder::aria_role(Role::Radio, "Travel more"))
				.unwrap();
			wait_for_widget(&mut tester, &Finder::label("Cost of each trip")).await;
			// The template fills its defaults; a missing name is explained.
			tester.enter_text(&Finder::label("Name it"), "").unwrap();
			press(&mut tester, &button("Show what it takes")).await;
			wait_for(&mut tester, "Give the goal a name.").await;
			api.quiet().await;

			tester
				.enter_text(&Finder::label("Name it"), "Visit 10 countries")
				.unwrap();
			tester
				.enter_text(&Finder::label("Cost of each trip"), "800")
				.unwrap();
			press(&mut tester, &button("Show what it takes")).await;
			let request = api.goal("goal/plan", travel_request()).await;
			wait_for(&mut tester, "Working it out…").await;
			// Without spending history there is nothing to trim yet.
			let mut untrimmed = plan("needsIncome", Value::Null);
			untrimmed["adjustments"] = json!([]);
			untrimmed["trimsMinor"] = json!(0);
			request.reply(untrimmed);
			wait_for(&mut tester, "£666.67").await;
			wait_for(&mut tester, "£8,000.00 is the target, by 31 Dec 2027.").await;
			tester
				.find(&Finder::text("You have £500.00 spare each month now, on average."))
				.unwrap();
			tester
				.find(&Finder::text(
					"£666.67 a month is more than you have spare. It needs more income too.",
				))
				.unwrap();
			tester
				.find(&Finder::text(
					"It needs about £91.67 more coming in each month. Ways to earn more are below.",
				))
				.unwrap();
			tester.find(&Finder::test_id("goal-enjoy")).unwrap();

			// A yes is kept, then the plan is worked out again.
			press(
				&mut tester,
				&Finder::aria_role(Role::Radio, "Do you enjoy eating out? Yes"),
			)
			.await;
			api.goal(
				"goal/answer",
				json!({"entityId": "home", "questionKey": "spending.e1", "yes": true}),
			)
			.await
			.reply(json!({
				"id": "p1", "entityId": "home", "topic": "enjoyment",
				"statement": "I enjoy eating out", "importance": 4, "questionKey": "spending.e1",
				"createdAt": "2026-12-06T09:00:00.000Z", "updatedAt": "2026-12-06T09:00:00.000Z",
			}));
			api.goal("goal/plan", travel_request())
				.await
				.reply(plan("needsIncome", json!(true)));
			wait_for(&mut tester, "now £300.00 a month · you enjoy this").await;
			tester.find(&Finder::text("−£75.00")).unwrap();
			tester
				.find(&Finder::text(
					"£666.67 a month is more than you have spare, even after trims. It needs more income too.",
				))
				.unwrap();
			tester
				.find(&Finder::text(
					"After those trims, it still needs about £91.67 more coming in each month. Ways to earn more are below.",
				))
				.unwrap();
			tester
				.find(&Finder::aria_role(
					Role::Radio,
					"Do you enjoy eating out? Yes, selected",
				))
				.unwrap();
			api.quiet().await;

			press(&mut tester, &button("Save this goal")).await;
			let mut body = travel_request();
			body["id"] = Value::Null;
			api.goal("goal/save", body)
				.await
				.reply(saved_goal("g-1", "Visit 10 countries"));
			wait_for(
				&mut tester,
				"Saved. “Visit 10 countries” has its own envelope under Goals on your plan, aiming for £8,000.00 by 31 Dec 2027.",
			)
			.await;
			tester.find(&Finder::test_id("your-goals")).unwrap();
			tester.find(&Finder::test_id("nest-hug")).unwrap();
			// The plan and the ways to earn more each say it.
			assert_eq!(tester.find_all(&Finder::text(GUIDANCE)).len(), 2);
			api.quiet().await;

			// Welcome offers the plan instead.
			press(&mut tester, &button("Not now, open my plan")).await;
			assert!(matches!(
				navigation.current(),
				crate::routes::Route::Plan(_)
			));
		})
		.await;
}

#[tokio::test]
async fn ways_to_earn_more_follow_what_the_person_enjoys() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Goals::new("home"));
			api.opened(json!([saved_goal("g-1", "Visit 10 countries")])).await;
			resize(&mut tester, 390.0, 9000.0);
			wait_for(&mut tester, "Tutoring").await;
			tester
				.find(&Finder::text(
					"£0.00 of £8,000.00 saved. £666.67 a month until 31 Dec 2027, 1 year from now.",
				))
				.unwrap();
			// The pace leads in a chip, the bar shows a month ahead, and
			// the totals sit above the cards.
			tester.find(&Finder::text("Needs more each month")).unwrap();
			tester.find(&Finder::text("8% after next month")).unwrap();
			tester.find(&Finder::test_id("goal-next-month")).unwrap();
			tester.find(&Finder::test_id("goals-summary")).unwrap();
			tester.find(&Finder::text(GUIDANCE)).unwrap();
			api.quiet().await;

			// Choosing a kind of work keeps it and shows the middle pay.
			press(
				&mut tester,
				&Finder::aria_role(
					Role::Radio,
					"I work in Professional occupations: £50,683.00 a year",
				),
			)
			.await;
			api.goal(
				"goal/setSector",
				json!({"entityId": "home", "benchmarkId": "gb-professional"}),
			)
			.await
			.reply(Value::Null);
			wait_for(
				&mut tester,
				"The middle of full-time pay for professional occupations is £50,683.00 a year (April 2026). If you earn less, it may be worth a pay review or a step up.",
			)
			.await;

			// A no tucks an idea away; a yes shows its first steps.
			press(
				&mut tester,
				&Finder::aria_role(Role::Radio, "Do you enjoy streaming? No"),
			)
			.await;
			api.goal(
				"goal/answer",
				json!({"entityId": "home", "questionKey": "income.streaming", "yes": false}),
			)
			.await
			.reply(json!({
				"id": "p2", "entityId": "home", "topic": "work",
				"statement": "I don't enjoy streaming", "importance": 1,
				"questionKey": "income.streaming",
				"createdAt": "2026-12-06T09:00:00.000Z", "updatedAt": "2026-12-06T09:00:00.000Z",
			}));
			wait_for(&mut tester, "Not for you: Streaming").await;
			press(
				&mut tester,
				&Finder::aria_role(Role::Radio, "Do you enjoy teaching? Yes"),
			)
			.await;
			api.goal(
				"goal/answer",
				json!({"entityId": "home", "questionKey": "income.tutoring", "yes": true}),
			)
			.await
			.reply(json!({
				"id": "p3", "entityId": "home", "topic": "work",
				"statement": "I enjoy teaching", "importance": 4,
				"questionKey": "income.tutoring",
				"createdAt": "2026-12-06T09:00:00.000Z", "updatedAt": "2026-12-06T09:00:00.000Z",
			}));
			wait_for(&mut tester, "• Pick one subject you know well.").await;
			absent(&tester, &Finder::text("• Stream on a set schedule."));

			// Sources open the page they name.
			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(
				&mut tester,
				&Finder::aria_role(Role::Link, "ONS: Annual Survey of Hours and Earnings 2026"),
			)
			.await;
			tokio::time::timeout(WAIT, async {
				while crate::receipt_entry::TEST_OPENED
					.with_borrow(|opened| opened.as_ref().is_none_or(Vec::is_empty))
				{
					tester.pump();
					tokio::time::sleep(std::time::Duration::from_millis(10)).await;
				}
			})
			.await
			.expect("the link should open");
			assert_eq!(
				crate::receipt_entry::TEST_OPENED.take().unwrap(),
				["https://www.ons.gov.uk/employmentandlabourmarket/peopleinwork/earningsandworkinghours"]
			);

			// Forgetting a goal keeps its envelope.
			press(&mut tester, &button("Forget Visit 10 countries")).await;
			api.goal("goal/delete", json!({"entityId": "home", "id": "g-1"}))
				.await
				.reply(Value::Null);
			wait_for(
				&mut tester,
				"Goal forgotten. Its envelope and any money in it are still on your plan.",
			)
			.await;
			absent(&tester, &Finder::test_id("your-goals"));
			api.quiet().await;
			guard(&mut tester, "Goals");
		})
		.await;
}

#[tokio::test]
async fn more_leads_to_goals_at_every_width() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(
				api.session.clone(),
				More {
					entity_id: "home".into(),
				},
			);
			let mut requests =
				std::mem::replace(&mut api.requests, tokio::sync::mpsc::unbounded_channel().1);
			tokio::task::spawn_local(async move {
				while let Some(request) = requests.recv().await {
					match request.path.as_str() {
						"entity/list" => request.reply(json!([household()])),
						_ => request.reply(json!([])),
					}
				}
			});
			let row = Finder::aria_role(Role::Link, "Goals");
			wait_for_widget(&mut tester, &row).await;
			resize(&mut tester, 1440.0, 1100.0);
			tester.find(&row).unwrap();
			tester.tap(&row).unwrap();
			assert!(matches!(
				navigation.current(),
				crate::routes::Route::Goals(Goals { ref entity_id, kind: None, welcome: None }) if entity_id == "home"
			));
		})
		.await;
}

#[tokio::test]
async fn starter_is_usable_when_saved_goals_fail_and_income_ideas_are_pending() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Goals::welcome("home"));
			resize(&mut tester, 390., 9000.);
			let mut ideas_request = None;
			let mut received = 0;
			while received < 3 {
				let request = api.next().await;
				match request.path.as_str() {
					"entity/list" => {
						request.reply(json!([household()]));
						continue;
					}
					"account/list" => {
						request.reply(json!([]));
						continue;
					}
					"goal/start" => request.reply(start()),
					"goal/list" => request.fail(500, json!({})),
					"goal/incomeIdeas" => ideas_request = Some(request),
					other => panic!("{other}"),
				}
				received += 1;
			}
			wait_for(&mut tester, "Could not load saved goals.").await;
			wait_for(
				&mut tester,
				"Your cash would cover about 1 month of essentials.",
			)
			.await;
			tester
				.tap(&Finder::aria_role(Role::Radio, "Travel more"))
				.unwrap();
			wait_for_widget(&mut tester, &Finder::label("Cost of each trip")).await;
			ideas_request.unwrap().reply(ideas());
		})
		.await;
}
