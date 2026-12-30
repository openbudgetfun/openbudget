//! Ported from the earlier server's agent_endpoint_test: the guide's RPCs
//! through the real router, with a scripted provider and no network.

use std::sync::Arc;

use axum::http::StatusCode;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentMessage;
use openbudget_db::AgentProposal;
use openbudget_db::AgentProviderSettings;
use openbudget_db::AgentUsageRecord;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewAgentUsageRecord;
use serde_json::Value;
use serde_json::json;

use super::support;
use crate::api::guide::jurisdiction;
use crate::api::guide::jurisdiction::EntityShape;
use crate::api::guide::pricing;
use crate::api::guide::prompt::STATIC_RULES;
use crate::api::guide::testing::ScriptedTransport;
use crate::api::guide::testing::text_response;
use crate::api::guide::testing::text_response_with;
use crate::api::guide::testing::tool_response;
use crate::api::guide::tools;
use crate::api::guide::tools::ToolContext;
use crate::api::state::BackendState;
use crate::billing::INCLUDED_AGENT_USAGE_MICRO_USD;

struct World {
	state: BackendState,
	user: Id<AuthAccount>,
	token: String,
	entity: Entity,
}

async fn world(name: &str) -> World {
	let state = support::state().await;
	let (user, token) = support::person(&state, &format!("{}@openbudget.test", uuid::Uuid::new_v4().simple())).await;
	let entity = support::entity_row(&state, user, name, "individual", "GB").await;
	World {
		state,
		user,
		token,
		entity,
	}
}

fn script(world: &World, responses: Vec<Value>) -> Arc<ScriptedTransport> {
	let transport = ScriptedTransport::new(responses);
	support::script(&world.state, &transport);
	transport
}

async fn chat(world: &World, message: &str) -> (StatusCode, Value) {
	support::rpc(
		&world.state,
		&world.token,
		"chat",
		json!({"entityId": world.entity.id.to_string(), "conversationId": null, "message": message}),
	)
	.await
}

async fn chat_ok(world: &World, message: &str) -> Vec<Value> {
	let (status, body) = chat(world, message).await;
	assert_eq!(status, StatusCode::OK, "{body}");
	body.as_array().expect("events").clone()
}

fn kinds(events: &[Value]) -> Vec<&str> {
	events.iter().map(|e| e["kind"].as_str().unwrap_or("")).collect()
}

fn context(world: &World, can_propose: bool) -> ToolContext {
	ToolContext {
		user_id: world.user,
		entity_id: Some(world.entity.id),
		conversation_id: None,
		can_propose,
	}
}

/// Runs a tool on a spawned task: the tool futures are large in debug
/// builds, and the task keeps them off the test thread's stack.
async fn tool(world: &World, context: ToolContext, name: &str, args: Value) -> Value {
	let state = world.state.clone();
	let name = name.to_owned();
	let out = support::big_stack(async move { tools::call(&state, context, &name, args).await }).await;
	serde_json::from_str(&out).expect("json")
}

async fn usage_rows(world: &World) -> Vec<AgentUsageRecord> {
	let user = world.user;
	AgentUsageRecord::query().filter(|u| u.user_id.eq(user)).all(&world.state.db).await.unwrap()
}

fn this_month(entity: &Entity) -> i32 {
	tools::current_month(entity)
}

// when chatting

#[tokio::test]
async fn then_a_plain_reply_streams_usage_text_and_done_and_stores_the_turn() {
	let world = world("Household").await;
	support::subscribe(&world.state, world.user, crate::billing::PLUS_PLAN_ID).await;
	script(&world, vec![text_response_with("You have two envelopes.", 1000, Some(400), 200)]);

	let message = "Which of my envelopes went over this month, and how much is left in the others?".to_owned();
	let events = chat_ok(&world, &message).await;

	assert_eq!(kinds(&events), ["usage", "textDelta", "done"]);
	assert_eq!(events[1]["text"], "You have two envelopes.");
	assert_eq!(events[0]["costMicroUsd"], 423);
	assert_eq!(events[2]["conversationId"], events[0]["conversationId"]);

	let (_, conversations) = support::rpc(
		&world.state,
		&world.token,
		"listConversations",
		json!({"entityId": world.entity.id.to_string()}),
	)
	.await;
	let conversations = conversations.as_array().unwrap();
	assert_eq!(conversations.len(), 1);
	assert_eq!(conversations[0]["title"], "Which of my envelopes went over this month, and how much is…");

	let (_, messages) = support::rpc(
		&world.state,
		&world.token,
		"getMessages",
		json!({"conversationId": events[0]["conversationId"]}),
	)
	.await;
	let messages = messages.as_array().unwrap();
	let roles: Vec<&str> = messages.iter().map(|m| m["role"].as_str().unwrap()).collect();
	assert_eq!(roles, ["user", "assistant"]);
	assert_eq!(messages[0]["content"], message.as_str());
	assert_eq!(messages[1]["content"], "You have two envelopes.");

	let rows = usage_rows(&world).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].provider, "zen");
	assert_eq!(rows[0].cost_micro_usd, 423);
}

#[tokio::test]
async fn then_the_provider_request_carries_no_user_identity() {
	let world = world("Household").await;
	support::subscribe(&world.state, world.user, crate::billing::PLUS_PLAN_ID).await;
	let transport = script(&world, vec![text_response("Fine.")]);

	chat_ok(&world, "Hi").await;

	let requests = transport.recorded();
	assert_eq!(requests.len(), 1);
	let request = &requests[0];
	assert!(!request.raw_body.contains(&world.user.to_string()));
	assert!(!request.raw_body.contains("@openbudget.test"));
	assert!(request.body.get("user").is_none());
	assert_eq!(request.body["stream"], false);
	assert_eq!(request.body["tool_choice"], "auto");
	let names: Vec<&str> = request.body["tools"]
		.as_array()
		.unwrap()
		.iter()
		.map(|t| t["function"]["name"].as_str().unwrap())
		.collect();
	assert!(names.contains(&"list_entities"));
	assert!(names.contains(&"propose_move_money"));
}

#[tokio::test]
async fn then_the_request_opens_with_the_static_rules_and_the_entity_brief() {
	let world = world("Zebediah Quillfeather").await;
	support::subscribe(&world.state, world.user, crate::billing::PLUS_PLAN_ID).await;
	let transport = script(&world, vec![text_response("Fine.")]);

	chat_ok(&world, "Hi").await;

	let body = &transport.recorded()[0].body;
	let messages = body["messages"].as_array().unwrap();
	assert_eq!(messages[0]["role"], "system");
	assert_eq!(messages[0]["content"], STATIC_RULES);
	assert_eq!(messages[1]["role"], "system");
	let brief = messages[1]["content"].as_str().unwrap();
	assert!(brief.starts_with("Entity: individual in GB, base currency GBP"), "{brief}");
	// The earlier test pinned its clock to 2026-11-14; this one reads the
	// year the real clock falls in.
	let period = jurisdiction::current_period(&EntityShape::from(&world.entity), Utc::now()).unwrap();
	assert!(brief.contains(&format!("Tax year now: {}, {}", period.label, period.start)), "{brief}");
	assert!(brief.contains("Jurisdiction: preview"));
	assert!(brief.contains("Profile: tax resident of GB not recorded"));
	assert!(!brief.contains("Zebediah"));
	assert!(!brief.contains(&world.entity.id.to_string()));
	assert_eq!(messages[2]["role"], "user");
}

#[tokio::test]
async fn then_a_stored_no_reaches_the_brief_as_an_answer() {
	let world = world("Household").await;
	support::subscribe(&world.state, world.user, crate::billing::PLUS_PLAN_ID).await;
	support::ok(
		&world.state,
		&world.token,
		"/tax/saveProfile",
		json!({
			"entityId": world.entity.id.to_string(),
			"jurisdiction": "GB",
			"entityKind": "individual",
			"profileJson": json!({"entityKind": "individual", "taxResident": false, "usPerson": true}).to_string(),
		}),
	)
	.await;
	let transport = script(&world, vec![text_response("Fine.")]);

	chat_ok(&world, "Hi").await;

	let body = &transport.recorded()[0].body;
	assert!(
		body["messages"][1]["content"]
			.as_str()
			.unwrap()
			.contains("Profile: tax resident of GB no; US person yes.")
	);
}

#[tokio::test]
async fn then_a_tool_call_is_persisted_and_answered_before_the_reply() {
	let world = world("Household").await;
	support::subscribe(&world.state, world.user, crate::billing::PLUS_PLAN_ID).await;
	let transport = script(
		&world,
		vec![
			tool_response("list_entities", &json!({}), "call_1"),
			text_response("You have one entity called Household."),
		],
	);

	let events = chat_ok(&world, "Which entities do I own?").await;

	assert_eq!(kinds(&events), ["usage", "toolCall", "usage", "textDelta", "done"]);
	assert_eq!(events[1]["toolName"], "list_entities");
	let conversation: Id<openbudget_db::AgentConversation> =
		Id::parse(events[0]["conversationId"].as_str().unwrap()).unwrap();
	let messages = AgentMessage::query()
		.filter(|m| m.conversation_id.eq(conversation))
		.all(&world.state.db)
		.await
		.unwrap();
	let tool_message = messages.iter().find(|m| m.role == "tool").expect("tool message");
	assert_eq!(tool_message.tool_call_id.as_deref(), Some("call_1"));
	let result: Value = serde_json::from_str(&tool_message.content).unwrap();
	assert!(result["entities"].is_array());

	let (_, visible) = support::rpc(
		&world.state,
		&world.token,
		"getMessages",
		json!({"conversationId": conversation.to_string()}),
	)
	.await;
	let roles: Vec<&str> = visible.as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
	assert_eq!(roles, ["user", "assistant"]);

	let second = &transport.recorded()[1].body;
	assert!(second["messages"].as_array().unwrap().iter().any(|m| m["role"] == "tool"));
}

#[tokio::test]
async fn then_deleting_a_conversation_removes_its_messages() {
	let world = world("Household").await;
	support::subscribe(&world.state, world.user, crate::billing::PLUS_PLAN_ID).await;
	script(&world, vec![text_response("Done.")]);

	let events = chat_ok(&world, "Hello").await;
	let conversation = events[0]["conversationId"].as_str().unwrap().to_owned();

	let (status, _) = support::rpc(&world.state, &world.token, "deleteConversation", json!({"conversationId": conversation})).await;
	assert_eq!(status, StatusCode::OK);

	let (_, listed) = support::rpc(
		&world.state,
		&world.token,
		"listConversations",
		json!({"entityId": world.entity.id.to_string()}),
	)
	.await;
	assert_eq!(listed, json!([]));
	let id: Id<openbudget_db::AgentConversation> = Id::parse(&conversation).unwrap();
	let left = AgentMessage::query().filter(|m| m.conversation_id.eq(id)).count(&world.state.db).await.unwrap();
	assert_eq!(left, 0);
	let (status, body) = support::rpc(&world.state, &world.token, "getMessages", json!({"conversationId": conversation})).await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	assert_eq!(body["code"], "NotFoundException");
	// The usage row keeps its cost and loses the deleted conversation.
	let rows = usage_rows(&world).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].conversation_id, None);
}

// when proposing a change

struct Move {
	from: String,
	to: String,
	month: i32,
}

async fn set_up_move(world: &World) -> Move {
	support::subscribe(&world.state, world.user, crate::billing::PLUS_PLAN_ID).await;
	let ids = support::envelopes(&world.state, &world.token, &world.entity, &["Groceries", "Dining"]).await;
	let month = this_month(&world.entity);
	support::allocate(&world.state, &world.entity, &ids[0], month, 10_000).await;
	Move {
		from: ids[0].clone(),
		to: ids[1].clone(),
		month,
	}
}

async fn chat_proposal(world: &World, setup: &Move) -> Value {
	script(
		world,
		vec![
			tool_response(
				"propose_move_money",
				&json!({
					"entityId": world.entity.id.to_string(),
					"fromEnvelopeId": setup.from,
					"toEnvelopeId": setup.to,
					"amountMinor": 2500,
					"month": setup.month,
					"reason": "Dining is short this month.",
				}),
				"call_1",
			),
			text_response("I proposed moving 25.00 GBP to Dining."),
		],
	);
	let events = chat_ok(world, "Move 25 to dining").await;
	assert_eq!(kinds(&events), ["usage", "toolCall", "proposal", "usage", "textDelta", "done"]);
	let proposal = events[2]["proposal"].clone();
	assert_eq!(proposal["status"], "pending");
	assert_eq!(proposal["kind"], "moveMoney");
	assert_eq!(proposal["conversationId"], events[0]["conversationId"]);
	proposal
}

async fn list_proposals(world: &World, pending_only: bool) -> Vec<Value> {
	let (status, body) = support::rpc(
		&world.state,
		&world.token,
		"listProposals",
		json!({"entityId": world.entity.id.to_string(), "pendingOnly": pending_only}),
	)
	.await;
	assert_eq!(status, StatusCode::OK, "{body}");
	body.as_array().unwrap().clone()
}

#[tokio::test]
async fn then_applying_a_money_move_actually_moves_it() {
	let world = world("Household").await;
	let setup = set_up_move(&world).await;
	let proposal = chat_proposal(&world, &setup).await;

	assert_eq!(list_proposals(&world, true).await.len(), 1);

	let (status, applied) = support::rpc(&world.state, &world.token, "applyProposal", json!({"proposalId": proposal["id"]})).await;
	assert_eq!(status, StatusCode::OK, "{applied}");
	assert_eq!(applied["status"], "applied");
	assert!(applied["resolvedAt"].is_string());

	assert_eq!(support::allocated(&world.state, &setup.from, setup.month).await, 7500);
	assert_eq!(support::allocated(&world.state, &setup.to, setup.month).await, 2500);

	assert!(list_proposals(&world, true).await.is_empty());
	assert_eq!(list_proposals(&world, false).await.len(), 1);
	let (status, body) = support::rpc(&world.state, &world.token, "applyProposal", json!({"proposalId": proposal["id"]})).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(body["code"], "ValidationException");
	assert_eq!(body["message"], "This proposal has already been resolved.");
}

#[tokio::test]
async fn then_a_move_that_fails_leaves_the_proposal_pending() {
	let world = world("Household").await;
	let setup = set_up_move(&world).await;
	let proposal = chat_proposal(&world, &setup).await;
	// Point the move at an envelope that no longer exists.
	let id: Id<AgentProposal> = Id::parse(proposal["id"].as_str().unwrap()).unwrap();
	let mut stored = AgentProposal::query().filter(|p| p.id.eq(id)).first(&world.state.db).await.unwrap().unwrap();
	let mut payload: Value = serde_json::from_str(&stored.payload_json).unwrap();
	payload["toEnvelopeId"] = json!("01900000-0000-7000-8000-000000000000");
	stored.payload_json = payload.to_string();
	stored.save(&world.state.db).await.unwrap();

	let (status, _) = support::rpc(&world.state, &world.token, "applyProposal", json!({"proposalId": proposal["id"]})).await;
	assert_ne!(status, StatusCode::OK);

	let pending = list_proposals(&world, true).await;
	assert_eq!(pending.len(), 1);
	assert_eq!(pending[0]["id"], proposal["id"]);
	assert!(pending[0]["resolvedAt"].is_null());
	// The half of the move that ran before the failure was rolled back.
	assert_eq!(support::allocated(&world.state, &setup.from, setup.month).await, 10_000);
}

#[tokio::test]
async fn then_dismissing_leaves_the_allocations_alone() {
	let world = world("Household").await;
	let setup = set_up_move(&world).await;
	let proposal = chat_proposal(&world, &setup).await;

	let (status, dismissed) = support::rpc(&world.state, &world.token, "dismissProposal", json!({"proposalId": proposal["id"]})).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(dismissed["status"], "dismissed");

	assert_eq!(support::allocated(&world.state, &setup.from, setup.month).await, 10_000);
	assert_eq!(support::allocated(&world.state, &setup.to, setup.month).await, 0);

	let (status, body) = support::rpc(&world.state, &world.token, "applyProposal", json!({"proposalId": proposal["id"]})).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(body["code"], "ValidationException");
}

#[tokio::test]
async fn then_another_user_cannot_apply_the_proposal() {
	let world = world("Household").await;
	let setup = set_up_move(&world).await;
	let proposal = chat_proposal(&world, &setup).await;
	let (_, other) = support::person(&world.state, "other-apply@openbudget.test").await;

	for method in ["applyProposal", "dismissProposal"] {
		let (status, body) = support::rpc(&world.state, &other, method, json!({"proposalId": proposal["id"]})).await;
		assert_eq!(status, StatusCode::NOT_FOUND, "{method}");
		assert_eq!(body["code"], "NotFoundException");
	}
	// The earlier server answered a stranger's budget as missing; the native
	// access check answers it as forbidden.
	let (status, _) = support::rpc(
		&world.state,
		&other,
		"listProposals",
		json!({"entityId": world.entity.id.to_string(), "pendingOnly": true}),
	)
	.await;
	assert_eq!(status, StatusCode::FORBIDDEN);
	assert_eq!(support::allocated(&world.state, &setup.from, setup.month).await, 10_000);
	assert_eq!(list_proposals(&world, true).await.len(), 1);
}

// when proposing a tax category

/// Saves the tax profile a budget's tax codes need.
async fn tax_profile(world: &World) {
	support::ok(
		&world.state,
		&world.token,
		"/tax/saveProfile",
		json!({
			"entityId": world.entity.id.to_string(),
			"jurisdiction": "GB",
			"entityKind": "individual",
			"profileJson": json!({"entityKind": "individual"}).to_string(),
		}),
	)
	.await;
}

#[tokio::test]
async fn then_applying_sets_it_and_keeps_the_other_tax_fields() {
	let world = world("Household").await;
	tax_profile(&world).await;
	let envelope = support::envelopes(&world.state, &world.token, &world.entity, &["Office"]).await.remove(0);
	let account = support::account(&world.state, &world.token, &world.entity).await;
	support::transaction(
		&world.state,
		&world.token,
		&account,
		"2026-06-10",
		-5000,
		"Printer paper",
		json!([{
			"amountMinor": -5000,
			"envelopeId": envelope,
			"taxCategoryCode": "gb.ind.employment",
			"businessUsePercent": 40,
			"salesTaxMinor": -500,
		}]),
	)
	.await;
	let line = only_line(&world).await;

	let result = tool(
		&world,
		context(&world, true),
		"propose_transaction_tax_category",
		json!({"transactionLineId": line.id.to_string(), "code": "gb.ind.property", "reason": "Printer paper is an office cost."}),
	)
	.await;
	let proposal_id = result["proposalId"].as_str().unwrap_or_else(|| panic!("{result}")).to_owned();

	let (status, applied) = support::rpc(&world.state, &world.token, "applyProposal", json!({"proposalId": proposal_id})).await;
	assert_eq!(status, StatusCode::OK, "{applied}");
	assert_eq!(applied["kind"], "setTransactionTaxCategory");
	assert_eq!(applied["status"], "applied");

	let updated = only_line(&world).await;
	assert_eq!(updated.tax_category_code.as_deref(), Some("gb.ind.property"));
	assert_eq!(updated.business_use_percent, Some(40));
	assert_eq!(updated.sales_tax_minor, Some(-500));
}

async fn only_line(world: &World) -> openbudget_db::TransactionLine {
	let entity = world.entity.id;
	let header = openbudget_db::Transaction::query()
		.filter(|t| t.entity_id.eq(entity))
		.first(&world.state.db)
		.await
		.unwrap()
		.expect("transaction");
	openbudget_db::TransactionLine::query()
		.filter(|l| l.transaction_id.eq(header.id))
		.first(&world.state.db)
		.await
		.unwrap()
		.expect("line")
}

// when the allowance is spent

#[tokio::test]
async fn then_a_recorded_dollar_of_usage_stops_the_next_zen_call() {
	let world = world("Household").await;
	support::subscribe(&world.state, world.user, crate::billing::PLUS_PLAN_ID).await;
	NewAgentUsageRecord {
		user_id: world.user,
		conversation_id: None,
		provider: "zen".into(),
		model: pricing::ZEN_MODEL.into(),
		prompt_tokens: 0,
		cached_tokens: 0,
		completion_tokens: 0,
		cost_micro_usd: INCLUDED_AGENT_USAGE_MICRO_USD,
		allowance_period_start: None,
		allowance_period_end: None,
	}
	.insert(&world.state.db)
	.await
	.unwrap();
	let transport = script(&world, vec![text_response("This will not be reached.")]);

	let (status, body) = chat(&world, "Hello").await;
	assert_eq!(body["code"], "AgentAllowanceExhaustedException", "{status} {body}");
	assert!(transport.recorded().is_empty());
}

// when the subscription is missing

#[tokio::test]
async fn then_zen_chat_needs_openbudget_plus() {
	let world = world("Household").await;
	let transport = script(&world, vec![text_response("This will not be reached.")]);

	let (_, body) = chat(&world, "Hello").await;
	assert_eq!(body["code"], "EntitlementRequiredException", "{body}");
	assert!(transport.recorded().is_empty());
	let listed = openbudget_db::AgentConversation::query().count(&world.state.db).await.unwrap();
	assert_eq!(listed, 0, "a refused turn leaves no conversation behind");
}

// when the Zen key is missing

#[tokio::test]
async fn then_the_provider_is_reported_unavailable() {
	let state = support::state_with(|name| {
		(name == "AGENT_KEY_ENCRYPTION_KEY").then(|| support::SEALING_KEY.to_owned())
	})
	.await;
	let (user, token) = support::person(&state, "no-zen@openbudget.test").await;
	let entity = support::entity_row(&state, user, "Household", "individual", "GB").await;
	support::subscribe(&state, user, crate::billing::PLUS_PLAN_ID).await;
	let world = World {
		state,
		user,
		token,
		entity,
	};
	let transport = script(&world, vec![text_response("This will not be reached.")]);

	let (status, body) = chat(&world, "Hello").await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(body["code"], "AgentProviderUnavailableException");
	assert!(transport.recorded().is_empty());
}

// when the user brings their own provider

#[tokio::test]
async fn then_it_works_without_a_subscription_and_is_not_metered() {
	let world = world("Household").await;
	let (status, view) = support::rpc(
		&world.state,
		&world.token,
		"saveProviderSettings",
		json!({"baseUrl": "https://api.example.test/v1", "model": "byo-model", "apiKey": "sk-test-secret-1234"}),
	)
	.await;
	assert_eq!(status, StatusCode::OK, "{view}");
	assert_eq!(view["baseUrl"], "https://api.example.test/v1");
	assert_eq!(view["model"], "byo-model");
	assert_eq!(view["keyHint"], "1234");
	assert!(!view.to_string().contains("sk-test"));

	let user = world.user;
	let stored = AgentProviderSettings::query()
		.filter(|s| s.user_id.eq(user))
		.first(&world.state.db)
		.await
		.unwrap()
		.expect("settings");
	assert_ne!(stored.encrypted_api_key, "sk-test-secret-1234");
	assert!(!stored.encrypted_api_key.contains("sk-test"));
	assert!(!stored.nonce.is_empty());
	assert_eq!(
		crate::secret_box::open(&stored.encrypted_api_key, &stored.nonce, support::SEALING_KEY).unwrap(),
		"sk-test-secret-1234"
	);

	let (_, settings) = support::rpc(&world.state, &world.token, "getProviderSettings", json!({})).await;
	assert_eq!(settings["keyHint"], "1234");

	let transport = script(&world, vec![text_response("Hello from your own provider.")]);
	let events = chat_ok(&world, "Hello").await;
	assert_eq!(events.last().unwrap()["kind"], "done");
	assert_eq!(events[1]["text"], "Hello from your own provider.");
	let requests = transport.recorded();
	assert_eq!(requests.len(), 1);
	assert_eq!(requests[0].url, "https://api.example.test/v1/chat/completions");
	assert_eq!(requests[0].api_key, "sk-test-secret-1234");
	assert!(requests[0].body.get("max_tokens").is_none());

	let rows = usage_rows(&world).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].provider, "byo");
	assert_eq!(rows[0].cost_micro_usd, 0);

	let (_, usage) = support::rpc(&world.state, &world.token, "getUsage", json!({})).await;
	assert_eq!(usage["provider"], "byo");
	assert_eq!(usage["usedMicroUsd"], 0);
	assert_eq!(usage["allowanceMicroUsd"], 0);

	let (status, _) = support::rpc(&world.state, &world.token, "clearProviderSettings", json!({})).await;
	assert_eq!(status, StatusCode::OK);
	let (_, settings) = support::rpc(&world.state, &world.token, "getProviderSettings", json!({})).await;
	assert!(settings.is_null());
	let (_, usage) = support::rpc(&world.state, &world.token, "getUsage", json!({})).await;
	assert_eq!(usage["provider"], "zen");
}

#[tokio::test]
async fn then_a_non_https_base_url_is_rejected() {
	let world = world("Household").await;
	let (status, body) = support::rpc(
		&world.state,
		&world.token,
		"saveProviderSettings",
		json!({"baseUrl": "http://api.example.test/v1", "model": "byo-model", "apiKey": "sk-test-secret-1234"}),
	)
	.await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(body["code"], "ValidationException");
}

// when tools read another user

#[tokio::test]
async fn then_every_entity_bound_tool_refuses_the_entity() {
	let world = world("Household").await;
	let ids = support::envelopes(&world.state, &world.token, &world.entity, &["Groceries", "Dining"]).await;
	let account = support::account(&world.state, &world.token, &world.entity).await;
	support::transaction(
		&world.state,
		&world.token,
		&account,
		"2026-06-10",
		-2500,
		"Supermarket",
		json!([{"amountMinor": -2500, "envelopeId": ids[0]}]),
	)
	.await;
	let line = only_line(&world).await;
	let other = support::user(&world.state, "other-tools@openbudget.test").await;
	let other_entity = support::entity_row(&world.state, other, "Theirs", "individual", "GB").await;
	let theirs = ToolContext {
		user_id: other,
		entity_id: Some(other_entity.id),
		conversation_id: None,
		can_propose: true,
	};
	let eid = world.entity.id.to_string();
	let month = this_month(&world.entity);
	let calls = [
		("list_envelopes", json!({"entityId": eid})),
		("search_transactions", json!({"entityId": eid})),
		("list_unsorted", json!({"entityId": eid})),
		(
			"propose_file_payments",
			json!({"entityId": eid, "description": "Shop", "envelopeId": ids[0], "reason": "Test"}),
		),
		("get_tax_report", json!({"entityId": eid})),
		("list_tax_categories", json!({"entityId": eid})),
		("get_net_worth", json!({"entityId": eid})),
		("get_spending_summary", json!({"entityId": eid})),
		("get_tax_calendar", json!({"entityId": eid})),
		("get_tax_summary", json!({"entityId": eid})),
		(
			"propose_move_money",
			json!({"entityId": eid, "fromEnvelopeId": ids[0], "toEnvelopeId": ids[1], "amountMinor": 100, "month": month, "reason": "Test"}),
		),
		(
			"propose_transaction_tax_category",
			json!({"transactionLineId": line.id.to_string(), "code": "gb.se.office_costs", "reason": "Test"}),
		),
		(
			"propose_envelope_tax_category",
			json!({"envelopeId": ids[0], "code": "gb.se.office_costs", "reason": "Test"}),
		),
	];
	for (name, args) in calls {
		let result = tool(&world, theirs, name, args).await;
		assert_eq!(result["error"], "Entity not found", "{name}: {result}");
	}
	assert_eq!(AgentProposal::query().count(&world.state.db).await.unwrap(), 0);

	let entities = tool(&world, theirs, "list_entities", json!({})).await;
	let listed = entities["entities"].as_array().unwrap();
	assert!(listed.iter().all(|e| e["id"] != json!(eid)), "{entities}");
	let unknown = tool(&world, theirs, "not_a_tool", json!({})).await;
	assert!(unknown["error"].as_str().unwrap().contains("Unknown tool"));
	let bad = tool(&world, theirs, "list_envelopes", json!({"entityId": "not-a-uuid"})).await;
	assert!(bad["error"].as_str().unwrap().contains("must be a UUID"), "{bad}");
}

// when reading through the registry

#[tokio::test]
async fn then_envelopes_carry_this_months_assigned_and_available_amounts_and_proposed_tools_honour_can_propose() {
	let world = world("Household").await;
	let envelope = support::envelopes(&world.state, &world.token, &world.entity, &["Groceries"]).await.remove(0);
	let month = this_month(&world.entity);
	support::allocate(&world.state, &world.entity, &envelope, month, 10_000).await;
	let account = support::account(&world.state, &world.token, &world.entity).await;
	let today = jurisdiction::entity_today(&world.entity.time_zone, Utc::now());
	support::transaction(
		&world.state,
		&world.token,
		&account,
		&today.to_string(),
		-2500,
		"Supermarket",
		json!([{"amountMinor": -2500, "envelopeId": envelope}]),
	)
	.await;

	let read_only = context(&world, false);
	let decoded = tool(&world, read_only, "list_envelopes", json!({"entityId": world.entity.id.to_string()})).await;
	let envelopes = decoded["envelopes"].as_array().unwrap();
	assert_eq!(envelopes.len(), 1);
	let first = &envelopes[0];
	assert_eq!(first["name"], "Groceries");
	assert_eq!(decoded["currencyCode"], "GBP");
	assert_eq!(first["assignedMinor"], 10_000);
	assert_eq!(first["activityMinor"], -2500);
	assert_eq!(first["availableMinor"], 7500);

	let names: Vec<String> = tools::definitions(false)
		.iter()
		.map(|t| t["function"]["name"].as_str().unwrap().to_owned())
		.collect();
	assert!(!names.iter().any(|n| n == "propose_move_money"));
	let refused = tool(
		&world,
		read_only,
		"propose_move_money",
		json!({"entityId": world.entity.id.to_string(), "fromEnvelopeId": envelope, "toEnvelopeId": envelope, "amountMinor": 100, "month": month, "reason": "Test"}),
	)
	.await;
	assert_eq!(refused["error"], "The propose tools are not available.");
}

#[tokio::test]
async fn then_a_search_finds_transactions_by_text() {
	let world = world("Household").await;
	let envelope = support::envelopes(&world.state, &world.token, &world.entity, &["Groceries"]).await.remove(0);
	let account = support::account(&world.state, &world.token, &world.entity).await;
	support::transaction(
		&world.state,
		&world.token,
		&account,
		"2026-03-10",
		-2500,
		"Tesco Supermarket",
		json!([{"amountMinor": -2500, "envelopeId": envelope}]),
	)
	.await;
	support::transaction(&world.state, &world.token, &account, "2026-04-10", -400, "Coffee", json!([])).await;

	let decoded = tool(
		&world,
		context(&world, true),
		"search_transactions",
		json!({"entityId": world.entity.id.to_string(), "query": "market", "fromDate": "2026-03-01", "toDate": "2026-03-31"}),
	)
	.await;
	assert_eq!(decoded["baseCurrencyCode"], "GBP");
	let rows = decoded["transactions"].as_array().unwrap_or_else(|| panic!("{decoded}"));
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0]["description"], "Tesco Supermarket");
	assert_eq!(rows[0]["amountMinor"], -2500);
	assert_eq!(rows[0]["currencyCode"], "GBP");
	assert_eq!(rows[0]["baseAmountMinor"], -2500);
	assert_eq!(rows[0]["lines"].as_array().map(Vec::len), Some(1));
}

// when reading tax through the registry

#[tokio::test]
async fn then_a_tax_proposal_records_the_rule_version() {
	let world = world("Household").await;
	tax_profile(&world).await;
	let envelope = support::envelopes(&world.state, &world.token, &world.entity, &["Salary"]).await.remove(0);

	let result = tool(
		&world,
		context(&world, true),
		"propose_envelope_tax_category",
		json!({"envelopeId": envelope, "code": "gb.ind.employment", "reason": "Test"}),
	)
	.await;
	let id: Id<AgentProposal> = Id::parse(result["proposalId"].as_str().unwrap_or_else(|| panic!("{result}"))).unwrap();
	let stored = AgentProposal::query().filter(|p| p.id.eq(id)).first(&world.state.db).await.unwrap().unwrap();

	let pack = jurisdiction::Jurisdiction::Gb;
	let year = pack.tax_year_for(jurisdiction::entity_today(&world.entity.time_zone, Utc::now())).unwrap();
	assert_eq!(stored.rules_version, pack.rules_version(year.start_year));
	let version = stored.rules_version.unwrap();
	assert!(regex::Regex::new(r"^gb-\d{4}-r\d+$").unwrap().is_match(&version), "{version}");
}

// when reading a conversation

#[tokio::test]
async fn then_another_user_cannot_see_it() {
	let world = world("Household").await;
	support::subscribe(&world.state, world.user, crate::billing::PLUS_PLAN_ID).await;
	script(&world, vec![text_response("Hello.")]);
	let events = chat_ok(&world, "Hi").await;
	let conversation = events[0]["conversationId"].clone();
	let (_, other) = support::person(&world.state, "other-reader@openbudget.test").await;

	for method in ["getMessages", "deleteConversation"] {
		let (status, body) = support::rpc(&world.state, &other, method, json!({"conversationId": conversation})).await;
		assert_eq!(status, StatusCode::NOT_FOUND, "{method}");
		assert_eq!(body["code"], "NotFoundException");
	}
	let (status, _) = support::rpc(&world.state, &other, "listConversations", json!({"entityId": world.entity.id.to_string()})).await;
	assert_eq!(status, StatusCode::FORBIDDEN);
	let (_, mine) = support::rpc(&world.state, &world.token, "getMessages", json!({"conversationId": conversation})).await;
	assert_eq!(mine.as_array().unwrap().len(), 2);
}

/// Two owners: a turn cannot run in another's budget or continue another's
/// conversation, and neither writes anything.
#[tokio::test]
async fn a_turn_refuses_another_owners_budget_and_conversation() {
	let world = world("Household").await;
	support::subscribe(&world.state, world.user, crate::billing::PLUS_PLAN_ID).await;
	script(&world, vec![text_response("Mine."), text_response("Not reached.")]);
	let events = chat_ok(&world, "Hi").await;
	let conversation = events[0]["conversationId"].clone();

	let (other, other_token) = support::person(&world.state, "other-chat@openbudget.test").await;
	support::subscribe(&world.state, other, crate::billing::PLUS_PLAN_ID).await;
	let theirs = support::entity_row(&world.state, other, "Theirs", "individual", "GB").await;

	let (status, _) = support::rpc(
		&world.state,
		&other_token,
		"chat",
		json!({"entityId": world.entity.id.to_string(), "conversationId": null, "message": "Hi"}),
	)
	.await;
	assert_eq!(status, StatusCode::FORBIDDEN);
	let (status, body) = support::rpc(
		&world.state,
		&other_token,
		"chatComplete",
		json!({"entityId": theirs.id.to_string(), "conversationId": conversation, "message": "Hi"}),
	)
	.await;
	assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
	assert_eq!(body["message"], "Conversation not found");
	let messages = AgentMessage::query().count(&world.state.db).await.unwrap();
	assert_eq!(messages, 2, "only the owner's turn is stored");
	assert_eq!(openbudget_db::AgentConversation::query().count(&world.state.db).await.unwrap(), 1);
}

// when the agent is not signed in

#[tokio::test]
async fn then_it_rejects_the_caller() {
	let world = world("Household").await;
	for (method, args) in [
		("listConversations", json!({"entityId": world.entity.id.to_string()})),
		("getUsage", json!({})),
	] {
		let (status, _) = support::rpc(&world.state, "not-a-session", method, args).await;
		assert_eq!(status, StatusCode::UNAUTHORIZED, "{method}");
	}
}

// when usage is read

#[tokio::test]
async fn then_it_reports_the_period_and_the_spend() {
	let world = world("Household").await;
	support::subscribe(&world.state, world.user, crate::billing::PLUS_PLAN_ID).await;
	NewAgentUsageRecord {
		user_id: world.user,
		conversation_id: None,
		provider: "zen".into(),
		model: pricing::ZEN_MODEL.into(),
		prompt_tokens: 100,
		cached_tokens: 0,
		completion_tokens: 10,
		cost_micro_usd: 42_000,
		allowance_period_start: None,
		allowance_period_end: None,
	}
	.insert(&world.state.db)
	.await
	.unwrap();

	let (status, usage) = support::rpc(&world.state, &world.token, "getUsage", json!({})).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(usage["provider"], "zen");
	assert_eq!(usage["allowanceMicroUsd"], INCLUDED_AGENT_USAGE_MICRO_USD);
	assert_eq!(usage["usedMicroUsd"], 42_000);
	assert!(usage["periodEnd"].is_string());
}
