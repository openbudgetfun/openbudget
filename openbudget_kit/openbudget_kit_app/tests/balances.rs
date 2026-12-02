use leptoskit::native::Role;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_kit_app::components::balances::BalanceList;
use openbudget_kit_app::components::balances::BalanceState;
use openbudget_serverpod_client::BudgetMonth;

fn month(envelopes: serde_json::Value) -> BudgetMonth {
	serde_json::from_value(serde_json::json!({
		"entityId": "entity", "month": 202611, "currencyCode": "GBP",
		"categories": [
			{"id":"c","entityId":"entity","name":"Everyday","sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"},
			{"id":"empty","entityId":"entity","name":"Empty group","sortOrder":1,"isHidden":false,"createdAt":"now","updatedAt":"now"}
		],
		"summary": {"month": 202611, "incomeMinor": 0, "uncategorizedMinor": 0,
			"fxDifferenceMinor": 0, "allocatedMinor": 0, "activityMinor": 0,
			"overspentLastMonthMinor": 0, "assignedInFutureMinor": 0,
			"readyToAssignMinor": 0, "availableMinor": 0},
		"envelopes": envelopes
	}))
	.unwrap()
}

#[test]
fn renders_available_amount_in_entity_currency() -> Result<(), Box<dyn std::error::Error>> {
	let tester = WidgetTester::new(
		|| {
			BalanceList(BalanceState::Ready {
				month: &month(serde_json::json!([{
					"envelope": {"id": "food", "entityId": "entity", "categoryId": "c", "name": "Food", "sortOrder": 0,
						"isHidden": false, "createdAt": "now", "updatedAt": "now"},
					"carryoverMinor": 0, "allocatedMinor": 0, "activityMinor": 0,
					"availableMinor": -1234, "goalUnderfundedMinor": 0
				}])),
				currency_code: "JPY",
			})
		},
		390.0,
		844.0,
	)?;
	tester.get_by_text("Food")?;
	tester.get_by_text("-¥1,234")?;
	Ok(())
}

#[test]
fn wraps_long_envelope_details_at_extension_width() -> Result<(), Box<dyn std::error::Error>> {
	let name = "Household repairs, annual replacements and emergency maintenance";
	let tester = WidgetTester::new(
		move || {
			let plan = month(serde_json::json!([
				{
					"envelope": {"id":"long","entityId":"entity","categoryId":"c","name":name,"sortOrder":0,
						"isHidden":false,"createdAt":"now","updatedAt":"now"},
					"carryoverMinor":0,"allocatedMinor":i64::MAX,"activityMinor":i64::MIN,
					"availableMinor":-1,"goalUnderfundedMinor":0
				},
				{
					"envelope": {"id":"hidden","entityId":"entity","categoryId":"c","name":"Hidden envelope","sortOrder":1,
						"isHidden":true,"createdAt":"now","updatedAt":"now"},
					"carryoverMinor":0,"allocatedMinor":0,"activityMinor":0,"availableMinor":0,"goalUnderfundedMinor":0
				},
				{
					"envelope": {"id":"orphan","entityId":"entity","categoryId":"missing","name":"Unsorted envelope","sortOrder":2,
						"isHidden":false,"createdAt":"now","updatedAt":"now"},
					"carryoverMinor":0,"allocatedMinor":0,"activityMinor":0,"availableMinor":42,"goalUnderfundedMinor":0
				}
			]));
			BalanceList(BalanceState::Ready {
				month: &plan,
				currency_code: &plan.currency_code,
			})
		},
		320.0,
		800.0,
	)?;
	tester.find(&Finder::aria_role(Role::Heading, "Everyday"))?;
	tester.find(&Finder::aria_role(Role::Heading, "Uncategorised"))?;
	tester.get_by_text("Unsorted envelope")?;
	assert!(tester.query_all_by_text("Empty group").is_empty());
	assert!(tester.query_all_by_text("Hidden envelope").is_empty());
	assert!(tester.get_by_text(name)?.frame.height > 24.0);

	for content in [
		name,
		"£92,233,720,368,547,758.07",
		"-£92,233,720,368,547,758.08",
		"-£0.01",
	] {
		let frame = tester.get_by_text(content)?.frame;
		assert!(
			frame.x >= 0.0 && frame.x + frame.width <= 320.0,
			"{content}: {frame:?}"
		);
	}

	Ok(())
}

#[test]
fn renders_empty_loading_and_error_states() -> Result<(), Box<dyn std::error::Error>> {
	let empty = WidgetTester::new(
		|| {
			BalanceList(BalanceState::Ready {
				month: &month(serde_json::json!([])),
				currency_code: "USD",
			})
		},
		390.0,
		844.0,
	)?;
	empty.get_by_text("No categories yet.")?;
	let loading = WidgetTester::new(|| BalanceList(BalanceState::Loading), 390.0, 844.0)?;
	loading.find(&Finder::aria_role(Role::Status, "Loading balances…"))?;
	let failed = WidgetTester::new(|| BalanceList(BalanceState::Failed), 390.0, 844.0)?;
	failed.find(&Finder::aria_role(
		Role::Alert,
		"Could not load balances. Please try again.",
	))?;
	Ok(())
}

#[test]
fn disambiguates_shared_currency_symbols() -> Result<(), Box<dyn std::error::Error>> {
	let tester = WidgetTester::new(
		|| {
			BalanceList(BalanceState::Ready {
				month: &month(serde_json::json!([{
					"envelope": {"id":"food","entityId":"entity","categoryId":"c","name":"Food",
						"sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"},
					"carryoverMinor":0,"allocatedMinor":0,"activityMinor":0,
					"availableMinor":1234,"goalUnderfundedMinor":0
				}])),
				currency_code: "SEK",
			})
		},
		320.0,
		620.0,
	)?;
	tester.get_by_text("SEK kr 12.34")?;
	Ok(())
}

#[test]
fn an_envelope_row_is_read_as_one_phrase() -> Result<(), Box<dyn std::error::Error>> {
	let tester = WidgetTester::new(
		|| {
			BalanceList(BalanceState::Ready {
				month: &month(serde_json::json!([{
					"envelope": {"id": "groceries", "entityId": "entity", "categoryId": "c", "name": "Groceries", "sortOrder": 0,
						"isHidden": false, "createdAt": "now", "updatedAt": "now"},
					"carryoverMinor": 0, "allocatedMinor": 0, "activityMinor": -600,
					"availableMinor": 39_400, "goalUnderfundedMinor": 0
				}])),
				currency_code: "GBP",
			})
		},
		390.0,
		844.0,
	)?;
	tester.get_by_role(
		Role::ListItem,
		"Groceries, £394.00 available, funded, assigned £0.00, activity minus £6.00",
	)?;
	Ok(())
}

#[test]
fn available_figures_carry_the_state_of_their_money() -> Result<(), Box<dyn std::error::Error>> {
	let envelope = |id: &str, available: i64, underfunded: i64| {
		serde_json::json!({
			"envelope": {"id": id, "entityId": "entity", "categoryId": "c", "name": id, "sortOrder": 0,
				"isHidden": false, "createdAt": "now", "updatedAt": "now"},
			"carryoverMinor": 0, "allocatedMinor": 7, "activityMinor": -3,
			"availableMinor": available, "goalUnderfundedMinor": underfunded
		})
	};
	let tester = WidgetTester::new(
		move || {
			BalanceList(BalanceState::Ready {
				month: &month(serde_json::json!([
					envelope("Groceries", 39_400, 0),
					envelope("Rent", 0, 0),
					envelope("Eating out", -2_650, 0),
					envelope("Gifts", 13_600, 10_000),
				])),
				currency_code: "GBP",
			})
		},
		390.0,
		844.0,
	)?;
	for (name, figure, state, said) in [
		(
			"Groceries",
			"£394.00",
			"money-funded",
			"£394.00 available, funded",
		),
		(
			"Rent",
			"£0.00",
			"money-nothing-left",
			"£0.00 available, nothing left",
		),
		(
			"Eating out",
			"-£26.50",
			"money-overspent",
			"minus £26.50 available, overspent by £26.50",
		),
		(
			"Gifts",
			"£136.00",
			"money-needs-money",
			"£136.00 available, needs £100.00 more",
		),
	] {
		// The state is said in words too, never left to colour or a sign.
		tester.get_by_role(
			Role::ListItem,
			&format!("{name}, {said}, assigned £0.07, activity minus £0.03"),
		)?;
		let markers = tester.find_all(&Finder::test_id(state));
		assert_eq!(markers.len(), 1, "{name}: one {state} marker");
		let marker = markers[0].frame;
		let amount = tester.get_by_text(figure)?.frame;
		assert!(
			amount.x >= marker.x
				&& amount.y >= marker.y
				&& amount.x + amount.width <= marker.x + marker.width + 0.5
				&& amount.y + amount.height <= marker.y + marker.height + 0.5,
			"{name}: {figure} sits on its {state} marker ({amount:?} in {marker:?})"
		);
	}
	Ok(())
}
