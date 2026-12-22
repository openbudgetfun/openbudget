//! Ported from the earlier server's search_knowledge_test.

use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;

use super::support;
use crate::api::guide::jurisdiction::EntityShape;
use crate::api::guide::knowledge::SHIPPED_CARDS;
use crate::api::guide::knowledge::search_knowledge_result;
use crate::api::guide::tools;
use crate::api::guide::tools::ToolContext;
use crate::api::state::BackendState;

struct Book {
	state: BackendState,
	token: String,
	user: Id<AuthAccount>,
	entity: Entity,
}

async fn book(name: &str, country: &str) -> Book {
	let state = support::state().await;
	let (user, token) = support::person(&state, &format!("{}@openbudget.test", uuid::Uuid::new_v4().simple())).await;
	let entity = support::entity_row(&state, user, name, "individual", country).await;
	Book { state, token, user, entity }
}

fn search(entity: &Entity, args: Value) -> Value {
	search_knowledge_result(&EntityShape::from(entity), &args, Utc::now()).expect("search")
}

async fn tool(book: &Book, name: &str, args: Value) -> Value {
	let state = book.state.clone();
	let context = ToolContext {
		user_id: book.user,
		entity_id: Some(book.entity.id),
		conversation_id: None,
		can_propose: false,
	};
	let name = name.to_owned();
	let out = support::big_stack(async move { tools::call(&state, context, &name, args).await }).await;
	serde_json::from_str(&out).expect("tool json")
}

// for a GB entity

#[tokio::test]
async fn then_a_matching_query_returns_cards_with_the_required_shape() {
	let book = book("Household", "GB").await;
	let result = search(&book.entity, json!({"query": "emergency fund"}));
	let cards = result["cards"].as_array().unwrap();
	assert!(!cards.is_empty());
	for card in cards {
		for key in [
			"id",
			"citeAs",
			"title",
			"grade",
			"verifiedOn",
			"perimeter",
			"needsEvidence",
			"announced",
			"body",
			"sources",
		] {
			assert!(!card[key].is_null(), "{key}");
		}
		assert!(!card["body"].as_str().unwrap().contains("{{"));
	}
	for key in ["disclaimerKey", "scopeStatement", "jurisdictionState", "rulesVersion"] {
		assert!(result["guidance"].get(key).is_some(), "{key}");
	}
	assert!(result.get("crossBorder").is_none());
}

#[tokio::test]
async fn then_ids_reads_a_named_card_directly() {
	let book = book("Household", "GB").await;
	let first = search(&book.entity, json!({"query": "emergency fund"}));
	let id = first["cards"][0]["id"].as_str().unwrap().to_owned();
	let by_id = search(&book.entity, json!({"ids": [id]}));
	let cards = by_id["cards"].as_array().unwrap();
	assert_eq!(cards.len(), 1);
	assert_eq!(cards[0]["id"], id.as_str());
}

#[tokio::test]
async fn then_more_than_4_ids_are_capped_at_4() {
	let book = book("Household", "GB").await;
	let ids: Vec<&str> = SHIPPED_CARDS.iter().take(6).map(|c| c.id.as_str()).collect();
	let result = search(&book.entity, json!({"ids": ids}));
	assert_eq!(result["cards"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn then_a_cross_country_search_sets_cross_border_and_excludes_gb_cards() {
	let book = book("Household", "GB").await;
	let result = search(&book.entity, json!({"query": "emergency fund", "country": "DE"}));
	assert_eq!(result["guidance"]["crossBorder"], true);
	for card in result["cards"].as_array().unwrap() {
		assert!(!card["id"].as_str().unwrap().starts_with("gb-"));
	}
}

// get_tax_report via the tool registry

#[tokio::test]
async fn then_a_ke_entity_returns_universal_hint() {
	let book = book("Nairobi books", "KE").await;
	let decoded = tool(&book, "get_tax_report", json!({"entityId": book.entity.id.to_string()})).await;
	assert_eq!(decoded["jurisdictionState"], "universal");
	assert_eq!(decoded["use"], "get_tax_summary");
	assert!(decoded.get("guidance").is_some());
}

#[tokio::test]
async fn then_a_gb_entity_report_carries_a_guidance_block() {
	let book = book("Household", "GB").await;
	support::ok(
		&book.state,
		&book.token,
		"/tax/saveProfile",
		json!({
			"entityId": book.entity.id.to_string(),
			"jurisdiction": "GB",
			"entityKind": "individual",
			"profileJson": json!({"entityKind": "individual"}).to_string(),
		}),
	)
	.await;
	let decoded = tool(&book, "get_tax_report", json!({"entityId": book.entity.id.to_string()})).await;
	assert!(decoded.get("error").is_none(), "{decoded}");
	assert!(decoded.get("guidance").is_some());
}
