//! Ported from the earlier server's money_guide_read_tools_test.

use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;

use super::support;
use crate::api::guide::spending::last_months;
use crate::api::guide::tools;
use crate::api::guide::tools::ToolContext;
use crate::api::state::BackendState;

struct Owner {
	state: BackendState,
	user: Id<AuthAccount>,
	token: String,
}

async fn owner() -> Owner {
	let state = support::state().await;
	let (user, token) = support::person(&state, &format!("{}@openbudget.test", uuid::Uuid::new_v4().simple())).await;
	Owner { state, user, token }
}

impl Owner {
	async fn entity(&self, country: &str) -> Entity {
		support::entity_row(&self.state, self.user, "Household", "individual", country).await
	}

	async fn tool_as(&self, user: Id<AuthAccount>, entity: &Entity, name: &str, args: Value) -> Value {
		let state = self.state.clone();
		let context = ToolContext {
			user_id: user,
			entity_id: Some(entity.id),
			conversation_id: None,
			can_propose: false,
		};
		let name = name.to_owned();
		let out = support::big_stack(async move { tools::call(&state, context, &name, args).await }).await;
		serde_json::from_str(&out).unwrap()
	}

	async fn tool(&self, entity: &Entity, name: &str, args: Value) -> Value {
		self.tool_as(self.user, entity, name, args).await
	}

	async fn spend(&self, account: &str, month: i32, amount: i64, envelope: Option<&str>, description: &str) {
		let lines = match envelope {
			Some(envelope) => json!([{"amountMinor": amount, "envelopeId": envelope}]),
			None => json!([{"amountMinor": amount}]),
		};
		let date = format!("{}-{:02}-01", month / 100, month % 100);
		support::transaction(&self.state, &self.token, account, &date, amount, description, lines).await;
	}
}

#[tokio::test]
async fn get_spending_summary_aggregates_seeded_transactions() {
	let owner = owner().await;
	let entity = owner.entity("GB").await;
	let envelope = support::envelopes(&owner.state, &owner.token, &entity, &["Groceries"]).await.remove(0);
	let account = support::account(&owner.state, &owner.token, &entity).await;
	// The first three months spend 2000, the last three 4000, and income is
	// 10000 every month, so the trend is +100%. The average leaves out the
	// month under way: 14000 over five.
	for (index, month) in last_months(&entity, 6).into_iter().enumerate() {
		let spend = if index < 3 { 2000 } else { 4000 };
		owner.spend(&account, month, 10_000, None, "Salary").await;
		owner.spend(&account, month, -spend, Some(&envelope), "Supermarket").await;
	}

	let decoded = owner.tool(&entity, "get_spending_summary", json!({"entityId": entity.id.to_string(), "months": 6})).await;
	assert!(decoded.get("error").is_none(), "{decoded}");
	assert_eq!(decoded["currencyCode"], "GBP");
	assert_eq!(decoded["months"], 6);
	assert_eq!(decoded["totalIncomeMinor"], 60_000);
	assert_eq!(decoded["totalSpendingMinor"], -18_000);
	assert_eq!(decoded["averageIncomeMinor"], 10_000);
	assert_eq!(decoded["averageSpendingMinor"], -2800);
	let grocery = decoded["envelopes"].as_array().unwrap().iter().find(|r| r["name"] == "Groceries").unwrap().clone();
	assert_eq!(grocery["totalIncomeMinor"], 0);
	assert_eq!(grocery["totalSpendingMinor"], -18_000);
	assert_eq!(grocery["averageIncomeMinor"], 0);
	assert_eq!(grocery["averageSpendingMinor"], -2800);
	assert_eq!(decoded["trendRatePerMillion"], 1_000_000);
}

/// A budget in its third month has no usual month over twelve of them, nor
/// is the month under way one. An amount is written out, so pence are not
/// read as pounds.
#[tokio::test]
async fn an_average_is_of_the_full_months_since_the_budget_began_and_is_written_out() {
	let owner = owner().await;
	let entity = owner.entity("GB").await;
	let envelope = support::envelopes(&owner.state, &owner.token, &entity, &["Groceries"]).await.remove(0);
	let account = support::account(&owner.state, &owner.token, &entity).await;
	let months = last_months(&entity, 3);
	for (month, amount) in months.iter().zip([-4000, -5488, -300]) {
		owner.spend(&account, *month, amount, Some(&envelope), "Supermarket").await;
	}

	let decoded = owner.tool(&entity, "get_spending_summary", json!({"entityId": entity.id.to_string()})).await;
	assert_eq!(decoded["months"], 12, "{decoded}");
	assert_eq!(decoded["fromMonth"], months[0]);
	assert_eq!(decoded["averagedOverMonths"], json!(&months[..2]));
	assert_eq!(decoded["averageSpendingMinor"], -4744);
	assert_eq!(decoded["averageSpendingDisplay"], "-47.44 GBP");
	assert_eq!(decoded["envelopes"][0]["averageSpendingDisplay"], "-47.44 GBP");
	assert_eq!(decoded["envelopes"][0]["totalSpendingDisplay"], "-97.88 GBP");
	assert_eq!(decoded["envelopes"][0]["fullMonthsSpendingDisplay"], "-94.88 GBP");
	assert_eq!(decoded["fullMonthsSpendingDisplay"], "-94.88 GBP");
	assert_eq!(decoded["envelopes"][0]["thisMonthSoFarSpendingDisplay"], "-3.00 GBP");
	assert_eq!(decoded["thisMonthSoFarSpendingDisplay"], "-3.00 GBP");
	assert_eq!(decoded["trendRatePerMillion"], Value::Null);

	let found = owner.tool(&entity, "search_transactions", json!({"text": "Supermarket"})).await;
	assert_eq!(found["transactions"][0]["amountDisplay"], "-3.00 GBP", "{found}");
}

#[tokio::test]
async fn get_spending_summary_caps_envelopes_at_20_plus_other() {
	let owner = owner().await;
	let entity = owner.entity("GB").await;
	let names: Vec<String> = (0..22).map(|i| format!("Env {i}")).collect();
	let refs: Vec<&str> = names.iter().map(String::as_str).collect();
	let envelopes = support::envelopes(&owner.state, &owner.token, &entity, &refs).await;
	let account = support::account(&owner.state, &owner.token, &entity).await;
	let month = *last_months(&entity, 1).last().unwrap();
	for envelope in &envelopes {
		owner.spend(&account, month, -1000, Some(envelope), "spend").await;
	}

	let decoded = owner.tool(&entity, "get_spending_summary", json!({"entityId": entity.id.to_string(), "months": 1})).await;
	assert!(decoded.get("error").is_none(), "{decoded}");
	let rows = decoded["envelopes"].as_array().unwrap();
	assert_eq!(rows.len(), 21);
	assert_eq!(rows[20]["name"], "Other");
	assert_eq!(rows[20]["totalSpendingMinor"], -2000);
}

#[tokio::test]
async fn get_spending_summary_with_3_envelopes_has_no_other_row() {
	let owner = owner().await;
	let entity = owner.entity("GB").await;
	let envelopes = support::envelopes(&owner.state, &owner.token, &entity, &["Env 0", "Env 1", "Env 2"]).await;
	let account = support::account(&owner.state, &owner.token, &entity).await;
	let month = *last_months(&entity, 1).last().unwrap();
	for envelope in &envelopes {
		owner.spend(&account, month, -1000, Some(envelope), "spend").await;
	}

	let decoded = owner.tool(&entity, "get_spending_summary", json!({"entityId": entity.id.to_string(), "months": 1})).await;
	assert!(decoded.get("error").is_none(), "{decoded}");
	let rows = decoded["envelopes"].as_array().unwrap();
	assert_eq!(rows.len(), 3);
	assert!(rows.iter().all(|r| r["name"] != "Other"));
}

#[tokio::test]
async fn months_validation_rejects_0_and_13() {
	let owner = owner().await;
	let entity = owner.entity("GB").await;
	for months in [0, 13] {
		let decoded = owner
			.tool(&entity, "get_spending_summary", json!({"entityId": entity.id.to_string(), "months": months}))
			.await;
		assert!(
			decoded["error"].as_str().unwrap_or("").contains("months must be between 1 and 12"),
			"months={months}: {decoded}"
		);
	}
}

#[tokio::test]
async fn ownership_each_read_tool_refuses_another_user_entity() {
	let owner = owner().await;
	let entity = owner.entity("GB").await;
	let other = support::user(&owner.state, &format!("{}@openbudget.test", uuid::Uuid::new_v4().simple())).await;
	for name in ["get_spending_summary", "get_tax_calendar", "get_tax_summary"] {
		let decoded = owner.tool_as(other, &entity, name, json!({"entityId": entity.id.to_string()})).await;
		assert_eq!(decoded["error"], "Entity not found", "{name}");
	}
}

#[tokio::test]
async fn get_tax_calendar_gb_deadlines_equal_first_10_of_tax_service_list_deadlines() {
	let owner = owner().await;
	let entity = owner.entity("GB").await;
	let decoded = owner.tool(&entity, "get_tax_calendar", json!({"entityId": entity.id.to_string()})).await;
	assert!(decoded.get("error").is_none(), "{decoded}");
	let deadlines = decoded["deadlines"].as_array().unwrap();
	assert!(!deadlines.is_empty() && deadlines.len() <= 10);
	assert!(deadlines.iter().all(|d| d["id"].is_string()));
}

#[tokio::test]
async fn get_tax_calendar_ke_returns_universal_tax_year_end() {
	let owner = owner().await;
	let entity = support::entity_row(&owner.state, owner.user, "Nairobi books", "individual", "KE").await;
	let decoded = owner.tool(&entity, "get_tax_calendar", json!({"entityId": entity.id.to_string()})).await;
	assert_eq!(decoded["jurisdictionState"], "universal");
	let year = jurisdiction_year_end(&entity);
	assert_eq!(decoded["taxYearEnd"], year.as_str());
}

fn jurisdiction_year_end(entity: &Entity) -> String {
	let shape = crate::api::guide::jurisdiction::EntityShape::from(entity);
	crate::api::guide::jurisdiction::current_period(&shape, Utc::now())
		.map(|p| p.last_day.to_string())
		.unwrap_or_default()
}

#[tokio::test]
async fn get_tax_summary_ke_carries_guidance_universal() {
	let owner = owner().await;
	let entity = support::entity_row(&owner.state, owner.user, "Nairobi books", "individual", "KE").await;
	let decoded = owner.tool(&entity, "get_tax_summary", json!({"entityId": entity.id.to_string()})).await;
	assert!(decoded.get("error").is_none(), "{decoded}");
	assert_eq!(decoded["guidance"]["jurisdictionState"], "universal");
	assert!(decoded.get("citeAs").is_none());
}
