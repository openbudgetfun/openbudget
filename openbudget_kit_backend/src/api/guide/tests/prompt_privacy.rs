//! What a guide turn sends to the provider, pinned: never the person's
//! email (OpenBudget keeps no other name for them), another budget's rows,
//! a bank feed's account or item id, a wallet address, or another person's
//! own provider key; and only the built-in key goes to the built-in
//! provider.

use axum::http::StatusCode;
use openbudget_db::Account;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewPlaidConnection;
use openbudget_db::NewWallet;
use serde_json::Value;
use serde_json::json;

use super::support;
use crate::api::guide::testing::ScriptedTransport;
use crate::api::guide::testing::text_response;
use crate::api::guide::testing::tool_calls_response;
use crate::billing::PLUS_PLAN_ID;

const ALICE_EMAIL: &str = "alice.privacy-probe@openbudget.test";
const BOB_KEY: &str = "sk-bob-own-provider-key-7731";
const BOB_ROW: &str = "Bob private pharmacy visit";
const PLAID_ITEM: &str = "item-privacy-probe-5521";
const PLAID_ACCOUNT: &str = "plaid-account-privacy-probe-0042";
const WALLET_ADDRESS: &str = "bc1qprivacyprobe0wallet0address0do0not0send";

/// Links Alice's account to a bank feed: the item and account ids are the
/// bank identifiers OpenBudget stores.
async fn identifiers(state: &crate::api::state::BackendState, entity: &Entity, account: &str) {
	let connection = NewPlaidConnection {
		entity_id: entity.id,
		plaid_item_id: PLAID_ITEM.into(),
		access_token_ciphertext: None,
		access_token_nonce: None,
		plaid_institution_id: None,
		institution_name: Some("Example Bank".into()),
		transactions_cursor: None,
		sync_status: "active".into(),
		last_synced_at: None,
		last_sync_error: None,
	}
	.insert(&state.db)
	.await
	.expect("connection");
	let id: Id<Account> = Id::parse(account).expect("account");
	let mut row = Account::query().filter(|a| a.id.eq(id)).one(&state.db).await.expect("account");
	row.plaid_connection_id = Some(connection.id);
	row.plaid_account_id = Some(PLAID_ACCOUNT.into());
	row.save(&state.db).await.expect("save");
}

#[tokio::test]
async fn a_turn_sends_no_identity_other_budget_rows_identifiers_or_other_keys() {
	let state = support::state().await;
	let (alice, alice_token) = support::person(&state, ALICE_EMAIL).await;
	let (bob, bob_token) = support::person(&state, "bob.privacy-probe@openbudget.test").await;
	let mine = support::entity_row(&state, alice, "Household", "individual", "GB").await;
	let theirs = support::entity_row(&state, bob, "Bob household", "individual", "GB").await;

	// Alice's budget: an envelope, a coded spend and identifiers on her
	// accounts.
	let envelopes = support::envelopes(&state, &alice_token, &mine, &["Groceries"]).await;
	let account = support::account(&state, &alice_token, &mine).await;
	support::transaction(&state, &alice_token, &account, "2026-12-01", -4200, "Corner shop", json!([{"amountMinor": -4200, "envelopeId": envelopes[0]}])).await;
	identifiers(&state, &mine, &account).await;
	let wallet_account: Id<Account> = Id::parse(&support::account(&state, &alice_token, &mine).await).expect("account");
	NewWallet {
		entity_id: mine.id,
		account_id: wallet_account,
		network: "bitcoin".into(),
		address: WALLET_ADDRESS.into(),
		scan_networks: None,
		descriptor_ciphertext: None,
		descriptor_nonce: None,
		label: Some("Cold storage".into()),
		last_signature: None,
		sync_status: "pending".into(),
		last_synced_at: None,
		last_sync_error: None,
	}
	.insert(&state.db)
	.await
	.expect("wallet");

	// Bob's budget, with a row of his own and his own provider key.
	let bob_account = support::account(&state, &bob_token, &theirs).await;
	support::transaction(&state, &bob_token, &bob_account, "2026-12-02", -9900, BOB_ROW, json!([{"amountMinor": -9900}])).await;

	let them = theirs.id.to_string();
	let transport = ScriptedTransport::new(vec![
		tool_calls_response(&[
			("list_entities", json!({}), "call-1"),
			("list_envelopes", json!({"entityId": mine.id.to_string()}), "call-2"),
			("search_transactions", json!({}), "call-3"),
			("get_spending_summary", json!({"entityId": mine.id.to_string(), "months": 1}), "call-4"),
		]),
		tool_calls_response(&[
			("get_net_worth", json!({"entityId": mine.id.to_string()}), "call-5"),
			("compose_budget_view", json!({"dataset": "envelope_funding", "fields": ["assignedMinor"], "filter": "all", "order": "name"}), "call-6"),
			// Reaching for the other budget answers as missing.
			("search_transactions", json!({"entityId": them, "query": "pharmacy"}), "call-7"),
			("get_spending_summary", json!({"entityId": them}), "call-8"),
			("list_envelopes", json!({"entityId": them}), "call-9"),
		]),
		text_response("Groceries took 42.00 this month."),
	]);
	support::script(&state, &transport);

	let (status, view) = support::rpc(
		&state,
		&bob_token,
		"saveProviderSettings",
		json!({"baseUrl": "https://api.example.test/v1", "model": "byo-model", "apiKey": BOB_KEY}),
	)
	.await;
	assert_eq!(status, StatusCode::OK, "{view}");
	support::subscribe(&state, alice, PLUS_PLAN_ID).await;

	let (status, events) = support::rpc(
		&state,
		&alice_token,
		"chat",
		json!({"entityId": mine.id.to_string(), "conversationId": null, "message": "What did groceries take this month?"}),
	)
	.await;
	assert_eq!(status, StatusCode::OK, "{events}");

	let requests = transport.recorded();
	assert_eq!(requests.len(), 3, "three provider calls");
	for request in &requests {
		assert_eq!(request.api_key, "zen-test-key", "only the built-in key goes to the built-in provider");
		let body = &request.raw_body;
		for forbidden in [ALICE_EMAIL, "alice.privacy-probe", "bob.privacy-probe", BOB_KEY, BOB_ROW, "Bob household", PLAID_ITEM, PLAID_ACCOUNT, WALLET_ADDRESS] {
			assert!(!body.contains(forbidden), "the provider request carries {forbidden:?}");
		}
		assert!(!body.contains(&bob.to_string()), "the provider request carries the other person's id");
		assert!(!body.contains(&alice.to_string()), "the provider request carries the person's id");
	}
	// The turn did read Alice's own rows, so the check above is not vacuous.
	let last = &requests[2].raw_body;
	assert!(last.contains("Corner shop"), "{last}");
	assert!(last.contains("Groceries"));
	// And every reach into Bob's budget came back as an error.
	let tool_results: Vec<Value> = requests[2].body["messages"]
		.as_array()
		.expect("messages")
		.iter()
		.filter(|m| m["role"] == "tool")
		.map(|m| serde_json::from_str(m["content"].as_str().expect("content")).expect("json"))
		.collect();
	assert_eq!(tool_results.len(), 9);
	for result in &tool_results[6..] {
		assert!(result.get("error").is_some(), "{result}");
	}
}

#[tokio::test]
async fn the_system_prompt_names_neither_the_person_nor_the_budget() {
	let state = support::state().await;
	let (alice, token) = support::person(&state, ALICE_EMAIL).await;
	let entity = support::entity_row(&state, alice, "Alice Example's money", "individual", "GB").await;
	support::subscribe(&state, alice, PLUS_PLAN_ID).await;
	let transport = ScriptedTransport::new(vec![text_response("Hello.")]);
	support::script(&state, &transport);
	let (status, body) = support::rpc(
		&state,
		&token,
		"chat",
		json!({"entityId": entity.id.to_string(), "conversationId": null, "message": "Hello"}),
	)
	.await;
	assert_eq!(status, StatusCode::OK, "{body}");
	let request = &transport.recorded()[0];
	for forbidden in [ALICE_EMAIL, "alice.privacy-probe", "Alice Example"] {
		assert!(!request.raw_body.contains(forbidden), "the provider request carries {forbidden:?}");
	}
}
