use openbudget_db::EntityMember;
use openbudget_db::Id;
use openbudget_db::Transaction;
use openbudget_db::WidgetEdit;

use super::*;

impl Home {
	/// Presses a button of an unsaved widget that has only `action`.
	async fn press(&self, action: &str, value: Value) -> Value {
		self.ok(
			"/widget/previewEdit",
			json!({"entityId": self.budget(), "spec": button(action), "action": action, "value": value}),
		)
		.await
	}

	async fn press_refused(&self, action: &str, value: Value) -> String {
		self.refused(
			"/widget/previewEdit",
			json!({"entityId": self.budget(), "spec": button(action), "action": action, "value": value}),
		)
		.await
	}

	async fn confirm(&self, asked: &Value) -> Value {
		self.ok("/widget/confirmEdit", json!({"editId": asked["id"]}))
			.await
	}

	async fn transactions(&self) -> u64 {
		Transaction::query()
			.count(&self.world.state.db)
			.await
			.unwrap()
	}
}

fn changes(asked: &Value) -> Vec<(String, Option<String>, String)> {
	asked["changes"]
		.as_array()
		.unwrap()
		.iter()
		.map(|change| {
			(
				change["label"].as_str().unwrap().to_owned(),
				change["before"].as_str().map(str::to_owned),
				change["after"].as_str().unwrap().to_owned(),
			)
		})
		.collect()
}

fn change(label: &str, before: &str, after: &str) -> (String, Option<String>, String) {
	(label.to_owned(), Some(before.to_owned()), after.to_owned())
}

#[test]
fn moving_money_is_asked_about_first_and_done_once() {
	big_stack(async || {
		let home = Home::new().await;
		let value = json!({"from": home.id("Trips"), "to": home.id("Food"), "amount": 50.25});
		let asked = home.press("move_money", value).await;
		assert_eq!(asked["title"], "Move £50.25 from Trips to Food");
		assert_eq!(
			changes(&asked),
			[
				change("Left in Trips", "£100.00", "£49.75"),
				change("Left in Food", "-£50.25", "£0.00")
			]
		);
		assert_eq!(asked["warnings"], json!([]));
		assert_eq!(
			(home.pot("Trips").await, home.pot("Food").await),
			((10_000, 10_000), (30_000, -5_025)),
			"asking changes nothing"
		);

		assert_eq!(home.confirm(&asked).await, "Move £50.25 from Trips to Food");
		let after = ((4_975, 4_975), (35_025, 0));
		assert_eq!((home.pot("Trips").await, home.pot("Food").await), after);
		// Again, such as after a lost connection.
		home.confirm(&asked).await;
		assert_eq!((home.pot("Trips").await, home.pot("Food").await), after);

		let asked = home
			.press(
				"move_money",
				json!({"from": home.id("Trips"), "to": home.id("Food"), "amount": 100}),
			)
			.await;
		assert_eq!(asked["warnings"], json!(["Trips would go below zero."]));
	});
}

#[test]
fn every_other_change_does_what_it_said() {
	big_stack(async || {
		let home = Home::new().await;
		let (food, trips, current) = (home.id("Food"), home.id("Trips"), home.id("Current"));

		let asked = home
			.press("assign_money", json!({"envelope": trips, "amount": 25.5}))
			.await;
		assert_eq!(asked["title"], "Give Trips £25.50 more");
		assert_eq!(
			changes(&asked),
			[
				change("Left in Trips", "£100.00", "£125.50"),
				change("Ready to assign", "£1,687.50", "£1,662.00")
			]
		);
		home.confirm(&asked).await;
		assert_eq!(home.pot("Trips").await, (12_550, 12_550));
		let asked = home
			.press("assign_money", json!({"envelope": trips, "amount": -25.5}))
			.await;
		assert_eq!(asked["title"], "Take £25.50 back from Trips");
		home.confirm(&asked).await;
		assert_eq!(home.pot("Trips").await, (10_000, 10_000));
		let asked = home
			.press("assign_money", json!({"envelope": trips, "amount": 2000}))
			.await;
		assert_eq!(
			asked["warnings"],
			json!(["That is £312.50 more than is ready to assign."])
		);

		let asked = home
			.press(
				"set_budgets",
				json!({"budgets": {trips: 40, food: 360.25, home.id("Rent"): 800}}),
			)
			.await;
		assert_eq!(asked["title"], "Change what 2 envelopes are given in June");
		assert_eq!(
			changes(&asked),
			[
				change("Food", "£300.00", "£360.25"),
				change("Trips", "£100.00", "£40.00"),
				change("Ready to assign", "£1,687.50", "£1,687.25")
			]
		);
		home.confirm(&asked).await;
		assert_eq!(
			(home.pot("Food").await.0, home.pot("Trips").await.0),
			(36_025, 4_000)
		);
		let again = home
			.press_refused("set_budgets", json!({"budgets": {trips: 40}}))
			.await;
		assert_eq!(again, "Those envelopes already have these amounts.");

		let asked = home
			.press(
				"set_goal",
				json!({"envelope": trips, "kind": "byDate", "amount": 900, "date": "2026-12-01"}),
			)
			.await;
		assert_eq!(asked["title"], "Set a goal for Trips");
		assert_eq!(
			changes(&asked),
			[(
				"Goal".to_owned(),
				None,
				"£900.00 by 1 December 2026".to_owned()
			)]
		);
		home.confirm(&asked).await;
		let asked = home
			.press(
				"set_goal",
				json!({"envelope": trips, "kind": "monthly", "amount": 75}),
			)
			.await;
		assert_eq!(asked["title"], "Change the goal for Trips");
		assert_eq!(
			changes(&asked),
			[change(
				"Goal",
				"£900.00 by 1 December 2026",
				"£75.00 every month"
			)]
		);
		home.confirm(&asked).await;
		let asked = home.press("remove_goal", json!({"envelope": trips})).await;
		assert_eq!(
			changes(&asked),
			[change("Goal", "£75.00 every month", "None")]
		);
		home.confirm(&asked).await;
		assert_eq!(
			home.press_refused("remove_goal", json!({"envelope": trips}))
				.await,
			"Trips has no goal."
		);

		let before = home.transactions().await;
		let asked = home.press("add_spending", json!({"account": current, "envelope": trips, "amount": 12.99, "payee": "Rail", "note": "Leeds"})).await;
		assert_eq!(asked["title"], "Add £12.99 spent at Rail");
		assert_eq!(
			changes(&asked),
			[
				change("Current", "£1,749.75", "£1,736.76"),
				change("Left in Trips", "£40.00", "£27.01"),
				("Day".to_owned(), None, "15 June 2026".to_owned()),
				("Note".to_owned(), None, "Leeds".to_owned()),
			]
		);
		assert_eq!(home.transactions().await, before);
		home.confirm(&asked).await;
		home.confirm(&asked).await;
		assert_eq!(home.transactions().await, before + 1);
		assert_eq!(home.pot("Trips").await, (4_000, 2_701));

		let asked = home
			.press(
				"add_income",
				json!({"account": current, "amount": 100, "payee": "Freelance", "date": "2026-06-03"}),
			)
			.await;
		assert_eq!(asked["title"], "Add £100.00 from Freelance");
		home.confirm(&asked).await;

		let list = json!({"query": {"entityId": home.budget(), "uncategorizedOnly": true}});
		let loose = home.ok("/transaction/list", list).await;
		let mystery = loose["items"]
			.as_array()
			.unwrap()
			.iter()
			.find(|item| item["payeeName"] == "Mystery")
			.unwrap()["transaction"]["id"]
			.clone();
		let asked = home
			.press(
				"categorise",
				json!({"transaction": mystery, "envelope": trips}),
			)
			.await;
		assert_eq!(asked["title"], "Put £12.50 at Mystery in Trips");
		assert_eq!(changes(&asked), [change("Envelope", "None", "Trips")]);
		home.confirm(&asked).await;
		assert_eq!(home.pot("Trips").await, (4_000, 1_451));
		assert_eq!(
			home.press_refused(
				"categorise",
				json!({"transaction": mystery, "envelope": trips})
			)
			.await,
			"It is already in Trips."
		);
	});
}

#[test]
fn a_yes_to_figures_that_moved_is_refused() {
	big_stack(async || {
		let home = Home::new().await;
		let value = json!({"from": home.id("Trips"), "to": home.id("Food"), "amount": 20});
		let asked = home.press("move_money", value.clone()).await;
		home.spend("Current", "2026-06-14", -9_000, "Hotel", Some("Trips"))
			.await;
		let answer = home
			.refused("/widget/confirmEdit", json!({"editId": asked["id"]}))
			.await;
		assert_eq!(
			answer,
			"Something in this budget changed since you were asked. Look at it again."
		);
		assert_eq!(home.pot("Trips").await, (10_000, 1_000));

		// Asked again, it says what is true now.
		let asked = home.press("move_money", value).await;
		assert_eq!(asked["warnings"], json!(["Trips would go below zero."]));
		let id: Id<WidgetEdit> = Id::from_uuid(asked["id"].as_str().unwrap().parse().unwrap());
		WidgetEdit::update()
			.filter(|e| e.id.eq(id))
			.set(
				|e| e.expires_at,
				chrono::Utc::now() - chrono::Duration::seconds(1),
			)
			.run(&home.world.state.db)
			.await
			.unwrap();
		home.refused("/widget/confirmEdit", json!({"editId": asked["id"]}))
			.await;
		assert_eq!(home.pot("Trips").await, (10_000, 1_000));
	});
}

#[test]
fn two_yeses_at_once_make_one_change() {
	big_stack(async || {
		let home = Home::new().await;
		let before = home.transactions().await;
		let asked = home
			.press(
				"add_spending",
				json!({"account": home.id("Current"), "amount": 5, "payee": "Cafe"}),
			)
			.await;
		let yes = || home.call("/widget/confirmEdit", json!({"editId": asked["id"]}));
		let (a, b, c) = tokio::join!(yes(), yes(), yes());
		assert!([a.0, b.0, c.0].contains(&StatusCode::OK));
		assert_eq!(home.transactions().await, before + 1);
	});
}

#[test]
fn only_someone_who_may_change_the_budget_can() {
	big_stack(async || {
		let home = Home::new().await;
		let (member, member_id) = (&home.world.member.0, home.world.member.1);
		let role = async |role: &str| {
			let entity = home.world.entity;
			EntityMember::update()
				.filter(|m| m.entity_id.eq(entity) & m.user_id.eq(member_id))
				.set(|m| m.role, role.to_owned())
				.run(&home.world.state.db)
				.await
				.unwrap();
			home.world.state.invalidate_entity(home.world.entity);
		};
		let press = json!({
			"entityId": home.budget(), "spec": button("assign_money"), "action": "assign_money",
			"value": {"envelope": home.id("Trips"), "amount": 5},
		});
		let theirs = home
			.ok_as(member, "/widget/previewEdit", press.clone())
			.await;
		// One person's question is no one else's to answer.
		let answer = home
			.refused("/widget/confirmEdit", json!({"editId": theirs["id"]}))
			.await;
		assert_eq!(answer, "Change not found.");

		role("viewer").await;
		home.refused_as(
			member,
			"/widget/confirmEdit",
			json!({"editId": theirs["id"]}),
		)
		.await;
		home.refused_as(member, "/widget/previewEdit", press.clone())
			.await;
		let spec =
			json!({"title": "All", "source": "Hi", "queries": {"month": {"from": "budget"}}});
		let look = home
			.ok_as(
				member,
				"/widget/getFigures",
				json!({"entityId": home.budget(), "spec": spec}),
			)
			.await;
		assert_eq!(look["canEdit"], false);
		assert_eq!(home.pot("Trips").await, (10_000, 10_000));
	});
}

#[test]
fn a_button_the_widget_does_not_have_does_nothing() {
	big_stack(async || {
		let home = Home::new().await;
		let kept = home.save(&button("open")).await;
		let value = json!({"envelope": home.id("Trips"), "amount": 5});
		// The kept widget is what counts, whatever is sent along with it.
		let args = json!({"widgetId": kept["id"], "spec": button("assign_money"), "action": "assign_money", "value": value});
		assert_eq!(
			home.refused("/widget/previewEdit", args).await,
			"This widget has no such button."
		);
		for action in ["open", "ask", "delete_budget", "budget/moveMoney", ""] {
			let args = json!({"entityId": home.budget(), "spec": button("open"), "action": action, "value": "plan"});
			assert_eq!(
				home.refused("/widget/previewEdit", args).await,
				"This widget has no such button.",
				"{action}"
			);
		}
		assert_eq!(
			WidgetEdit::query()
				.count(&home.world.state.db)
				.await
				.unwrap(),
			0
		);
	});
}

#[test]
fn values_that_do_not_fit_are_refused() {
	big_stack(async || {
		let home = Home::new().await;
		let (food, trips, current) = (home.id("Food"), home.id("Trips"), home.id("Current"));
		let own = json!({"name": "Private", "kind": "individual", "countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London"});
		let other = home.ok("/entity/create", own).await["id"].clone();
		let group = home
			.ok("/category/create", json!({"entityId": other, "name": "G"}))
			.await;
		let elsewhere = home
			.ok(
				"/envelope/create",
				json!({"entityId": other, "categoryId": group["id"], "name": "Elsewhere"}),
			)
			.await["id"]
			.clone();
		for (action, value) in [
			(
				"move_money",
				json!({"from": trips, "to": food, "amount": 0}),
			),
			(
				"move_money",
				json!({"from": trips, "to": food, "amount": -5}),
			),
			(
				"move_money",
				json!({"from": trips, "to": food, "amount": "5"}),
			),
			(
				"move_money",
				json!({"from": trips, "to": food, "amount": 1e300}),
			),
			("move_money", json!({"from": trips, "to": food})),
			(
				"move_money",
				json!({"from": trips, "to": food, "amount": 5, "entityId": other}),
			),
			(
				"move_money",
				json!({"from": trips, "to": elsewhere, "amount": 5}),
			),
			(
				"move_money",
				json!({"from": elsewhere, "to": trips, "amount": 5}),
			),
			(
				"move_money",
				json!({"from": "' OR 1=1 --", "to": trips, "amount": 5}),
			),
			("move_money", json!([trips, food, 5])),
			(
				"set_budgets",
				json!({"budgets": {elsewhere.as_str().unwrap(): 5}}),
			),
			("set_budgets", json!({"budgets": {}})),
			(
				"set_goal",
				json!({"envelope": trips, "kind": "byDate", "amount": 5, "date": "2020-01-01"}),
			),
			(
				"set_goal",
				json!({"envelope": trips, "kind": "byDate", "amount": 5, "date": "2026-02-30"}),
			),
			(
				"add_spending",
				json!({"account": elsewhere, "amount": 5, "payee": "X"}),
			),
			(
				"add_spending",
				json!({"account": current, "amount": 5, "payee": ""}),
			),
			(
				"add_spending",
				json!({"account": current, "amount": 5, "payee": "X\u{202e}live"}),
			),
			(
				"add_spending",
				json!({"account": current, "amount": 5, "payee": "X", "date": "2026-07-01"}),
			),
			(
				"add_spending",
				json!({"account": home.id("Euros"), "amount": 5, "payee": "X"}),
			),
			(
				"categorise",
				json!({"transaction": elsewhere, "envelope": trips}),
			),
		] {
			let answer = home.press_refused(action, value.clone()).await;
			assert!(
				!answer.contains('`') && !answer.contains("Elsewhere"),
				"{action} {value}: {answer}"
			);
		}
		assert_eq!(
			WidgetEdit::query()
				.count(&home.world.state.db)
				.await
				.unwrap(),
			0
		);
	});
}
