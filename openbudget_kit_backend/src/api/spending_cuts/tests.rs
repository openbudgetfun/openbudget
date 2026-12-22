use chrono::Duration;
use chrono::Utc;
use serde_json::Value;
use serde_json::json;

use crate::api::guide::tests::support;

/// Moving money between a budget's own accounts is not spending, in the
/// review or in the baseline a target is measured from. Paying into an
/// account outside the budget is, as in the reports.
#[tokio::test]
async fn transfers_between_own_accounts_are_not_spending() {
	let state = support::state().await;
	let (user, token) = support::person(&state, "cuts@openbudget.test").await;
	let entity = support::entity_row(&state, user, "Home", "individual", "GB").await;
	let eid = entity.id.to_string();
	let call = async |path: &str, args: Value| support::ok(&state, &token, path, args).await;
	let account = async |name: &str, on_budget: bool| {
		let args = json!({"entityId": eid, "name": name, "kind": "checking", "currencyCode": "GBP", "onBudget": on_budget});
		support::id_of(&call("/account/create", args).await)
	};
	let current = account("Current", true).await;
	let savings = account("Savings", true).await;
	let pension = account("Pension", false).await;
	let day = (Utc::now() - Duration::days(3)).date_naive().to_string();
	for (from, amount) in [(&current, -4_520), (&pension, -9_999)] {
		call(
			"/transaction/create",
			json!({"input": {
				"accountId": from, "date": day, "amountMinor": amount,
				"description": "Shop", "lines": [{"amountMinor": amount}],
			}}),
		)
		.await;
	}
	for (to, amount) in [(&savings, 20_000), (&pension, 5_000)] {
		call(
			"/transaction/createTransfer",
			json!({"input": {"fromAccountId": current, "toAccountId": to, "date": day, "fromAmountMinor": amount}}),
		)
		.await;
	}

	let review = call("/spendingCut/review", json!({"entityId": eid, "lookbackDays": 30})).await;
	assert_eq!(review["progress"]["recentMonthlySpendMinor"], 4_520 + 5_000, "{review}");

	let target = json!({"entityId": eid, "monthlyTargetMinor": 1_000, "baselineWindowDays": 30});
	let review = call("/spendingCut/setTarget", target).await;
	assert_eq!(review["progress"]["baselineMonthlySpendMinor"], 4_520 + 5_000, "{review}");
}
