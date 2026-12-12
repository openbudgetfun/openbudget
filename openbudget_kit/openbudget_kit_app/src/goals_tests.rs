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
	/// to earn more.
	async fn opened(&mut self, goals: Value) {
		let home = json!({"entityId": "home"});
		self.goal("goal/start", home.clone()).await.reply(start());
		self.goal("goal/list", home.clone()).await.reply(goals);
		self.goal("goal/incomeIdeas", home).await.reply(ideas());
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
			let heading = Finder::aria_role(Role::Heading, "Your goal plan");
			let first = tester.find(&heading).unwrap();
			assert!(first.props.focus_request.is_some());
			assert_eq!(
				first.props.reveal.unwrap().align,
				leptoskit::native::ScrollAlign::Start
			);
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
			// Answering a spending question updates the plan in place.
			let updated = tester.find(&heading).unwrap();
			assert_eq!(updated.props.focus_request, first.props.focus_request);
			assert_eq!(updated.props.reveal, first.props.reveal);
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
			// The plan and the ways to earn more each say it.
			assert_eq!(tester.find_all(&Finder::text(GUIDANCE)).len(), 2);
			api.quiet().await;

			let trips = Finder::label("Trips");
			tester.enter_text(&trips, "12").unwrap();
			wait_for(&mut tester, "Previous results").await;
			absent(&tester, &heading);
			assert_eq!(tester.find(&trips).unwrap().props.value.as_deref(), Some("12"));
			tester.find(&Finder::text("£666.67")).unwrap();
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
async fn saved_progress_and_travel_fields_fit_the_goal_column() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut travel = saved_goal("g-1", "Autumn break");
			travel["savedMinor"] = json!(200_000);
			travel["monthlyNeededMinor"] = json!(50_000);
			let mut reached = saved_goal("g-2", "Weekend away");
			reached["savedMinor"] = json!(825_000);
			reached["monthlyNeededMinor"] = json!(0);
			reached["pace"] = json!("reached");
			let mut route = Goals::new("home");
			route.kind = Some("travel".into());
			let (mut tester, _) = mount(api.session.clone(), route);
			api.opened(json!([travel, reached])).await;
			resize(&mut tester, 390.0, 9000.0);
			wait_for_widget(&mut tester, &Finder::label("Trips")).await;
			tester
				.find(&Finder::aria_role(
					Role::ListItem,
					"Weekend away: £8,250.00 saved. Reached.",
				))
				.unwrap();
			tester.find(&Finder::text("£8,250.00")).unwrap();
			for width in [320.0, 390.0, 1440.0] {
				resize(&mut tester, width, 9000.0);
				let tracks = tester.find_all(&Finder::test_id("goal-progress"));
				let fills = tester.find_all(&Finder::test_id("goal-fill"));
				assert_eq!((tracks.len(), fills.len()), (2, 2));
				for ((track, fill), share) in tracks.iter().zip(&fills).zip([0.25, 1.0]) {
					assert!(track.frame.width > 240.0 && track.frame.width <= 672.0);
					assert!((fill.frame.width - share * track.frame.width).abs() <= 2.5);
				}
				let frame = |finder| tester.find(&finder).unwrap().frame;
				let title = frame(Finder::text("Autumn break"));
				let forget = frame(button("Forget Autumn break"));
				assert!(forget.height >= 44.0 && forget.width >= 44.0);
				assert!((0.0..=16.0).contains(&(forget.x - title.x - title.width)));
				let saved = frame(Finder::text("£2,000.00"));
				let target = tester.find_all(&Finder::text("£8,000.00"))[0].frame;
				assert!(saved.x + saved.width <= target.x && target.x + target.width <= width);
				let monthly = frame(Finder::text("£500.00 a month for 1 year"));
				let bar = tracks[0].frame;
				assert!(saved.y + saved.height <= bar.y && bar.y + bar.height <= monthly.y);
				let first = frame(Finder::aria_role(Role::Radio, "Travel more, selected"));
				let next = frame(Finder::aria_role(Role::Radio, "A safety net"));
				assert!(next.y >= first.y + first.height + 7.0);
				let field = frame(Finder::label("Trips"));
				assert!(field.width > 200.0 && field.width <= bar.width + 1.0);
				assert!(field.x + field.width <= width && first.x + first.width <= width);
			}
			guard(&mut tester, "Saved goals and travel form");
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
			tester.find(&Finder::test_id("goal-progress")).unwrap();
			absent(&tester, &Finder::test_id("goal-fill"));
			tester.find(&Finder::text("£0.00")).unwrap();
			tester.find(&Finder::text("£8,000.00")).unwrap();
			tester.find(&Finder::text("£666.67 a month for 1 year")).unwrap();
			tester
				.find(&Finder::aria_role(
					Role::ListItem,
					"Visit 10 countries: £0.00 of £8,000.00 saved. £666.67 a month for 1 year.",
				))
				.unwrap();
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
