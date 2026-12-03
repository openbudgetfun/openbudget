use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_kit_app::components::balances::BalanceList;
use openbudget_kit_app::components::balances::BalanceState;
use openbudget_serverpod_client::BudgetMonth;

fn month(envelopes: serde_json::Value) -> BudgetMonth {
	serde_json::from_value(serde_json::json!({
		"entityId": "entity", "month": 202611, "currencyCode": "USD", "categories": [],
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
fn renders_empty_and_error_states() -> Result<(), Box<dyn std::error::Error>> {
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
	empty.get_by_text("No envelopes for this month yet.")?;
	let failed = WidgetTester::new(|| BalanceList(BalanceState::Failed), 390.0, 844.0)?;
	failed.get_by_text("Could not load balances. Please try again.")?;
	Ok(())
}
