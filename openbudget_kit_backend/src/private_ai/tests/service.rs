//! `privateAi.*`: the earlier `private_ai_test` group "when the person
//! switches privacy mode", then the scoping of the guide and its tools.

use axum::http::StatusCode;
use chrono::Duration;
use chrono::Utc;
use openbudget_db::AgentConversation;
use openbudget_db::AgentMessage;
use openbudget_db::Entitlement;
use openbudget_db::UserSettings;
use serde_json::Value;
use serde_json::json;

use super::fake;
use crate::api::guide::tests::support;
use crate::billing::PLUS_PLAN_ID;
use crate::billing::PRIVATE_PLAN_ID;

async fn private(state: &crate::api::state::BackendState, token: &str, method: &str, args: Value) -> (StatusCode, Value) {
	support::call(state, token, &format!("/privateAi/{method}"), args).await
}

fn tool_names(guide: &Value) -> Vec<String> {
	let tools: Value = serde_json::from_str(guide["toolsJson"].as_str().unwrap()).unwrap();
	tools
		.as_array()
		.unwrap()
		.iter()
		.map(|t| t["function"]["name"].as_str().unwrap().to_owned())
		.collect()
}

// Given privacy mode, when the person switches privacy mode
#[tokio::test]
async fn then_it_needs_the_private_plan() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PLUS_PLAN_ID).await;
	let (code, body) = private(&state, &token, "setEnabled", json!({"enabled": true})).await;
	assert_eq!(code, StatusCode::FORBIDDEN);
	assert_eq!(body["code"], "ForbiddenException");
	assert_eq!(body["message"], "Privacy mode needs the Private plan.");
	let status = support::ok(&state, &token, "/privateAi/status", json!({})).await;
	assert_eq!(status["available"], true);
	assert_eq!(status["entitled"], false);
	assert_eq!(status["enabled"], false);
}

#[tokio::test]
async fn then_the_server_refuses_guide_chats_and_hands_the_device_the_guide() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	let entity = support::entity_row(&state, user, "Household", "individual", "GB").await;
	let eid = entity.id.to_string();
	support::envelopes(&state, &token, &entity, &["Groceries"]).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;

	let status = support::ok(&state, &token, "/privateAi/setEnabled", json!({"enabled": true})).await;
	assert_eq!(status["enabled"], true);
	assert_eq!(status["relayPath"], "/private-ai");
	let parsed: openbudget_api::PrivateAiStatus = serde_json::from_value(status).unwrap();
	assert!(parsed.available && parsed.entitled && parsed.enabled);

	let (code, body) = support::rpc(&state, &token, "chat", json!({"entityId": eid, "message": "How am I doing?"})).await;
	assert_eq!(code, StatusCode::BAD_REQUEST);
	assert_eq!(body["code"], "ValidationException");
	assert_eq!(AgentConversation::query().count(&state.db).await.unwrap(), 0);

	let guide = support::ok(&state, &token, "/privateAi/guide", json!({"entityId": eid})).await;
	assert_eq!(guide["canPropose"], true);
	assert_eq!(guide["model"], "deepseek-v4-1-flash");
	let system: Value = serde_json::from_str(guide["systemMessagesJson"].as_str().unwrap()).unwrap();
	assert_eq!(system.as_array().unwrap().len(), 3);
	assert!(system[2]["content"].as_str().unwrap().starts_with("Privacy mode:"));
	let tools = tool_names(&guide);
	assert!(tools.contains(&"list_envelopes".to_owned()));
	assert!(tools.contains(&"propose_move_money".to_owned()));
	let parsed: openbudget_api::PrivateGuide = serde_json::from_value(guide).unwrap();
	assert!(parsed.can_propose);

	let result = support::ok(
		&state,
		&token,
		"/privateAi/runTool",
		json!({"entityId": eid, "name": "list_envelopes", "argumentsJson": "{}"}),
	)
	.await;
	let decoded: Value = serde_json::from_str(result.as_str().unwrap()).unwrap();
	assert!(decoded.is_object(), "{decoded}");
	assert!(!result.as_str().unwrap().contains("\"error\""), "{result}");
	assert!(result.as_str().unwrap().contains("Groceries"));

	let bad = support::ok(
		&state,
		&token,
		"/privateAi/runTool",
		json!({"entityId": eid, "name": "list_envelopes", "argumentsJson": "not json"}),
	)
	.await;
	assert!(bad.as_str().unwrap().contains("\"error\""));
	// The device's turn left nothing of the conversation on the server.
	assert_eq!(AgentConversation::query().count(&state.db).await.unwrap(), 0);
	assert_eq!(AgentMessage::query().count(&state.db).await.unwrap(), 0);
}

#[tokio::test]
async fn then_the_guide_is_not_handed_out_while_it_is_off() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	let entity = support::entity_row(&state, user, "Household", "individual", "GB").await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let (code, body) = private(&state, &token, "guide", json!({"entityId": entity.id.to_string()})).await;
	assert_eq!(code, StatusCode::BAD_REQUEST);
	assert_eq!(body["code"], "ValidationException");
	assert_eq!(body["message"], "Turn on privacy mode first.");
	let (code, _) = private(
		&state,
		&token,
		"runTool",
		json!({"entityId": entity.id.to_string(), "name": "list_envelopes", "argumentsJson": "{}"}),
	)
	.await;
	assert_eq!(code, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn then_turning_it_off_always_works() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	support::ok(&state, &token, "/privateAi/setEnabled", json!({"enabled": true})).await;
	// The plan changes to Plus: the same subscription now names no privacy.
	let mut row = Entitlement::query().filter(|e| e.user_id.eq(user)).first(&state.db).await.unwrap().unwrap();
	row.plan_id = None;
	row.current_period_start = Utc::now();
	row.current_period_end = Utc::now() + Duration::days(20);
	row.save(&state.db).await.unwrap();

	let status = support::ok(&state, &token, "/privateAi/setEnabled", json!({"enabled": false})).await;
	assert_eq!(status["entitled"], false);
	assert_eq!(status["enabled"], false);
}

// The switch and its scoping.

#[tokio::test]
async fn the_switch_is_stored_and_refused_without_the_provider() {
	let state = fake::state(false).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let (code, body) = private(&state, &token, "setEnabled", json!({"enabled": true})).await;
	assert_eq!(code, StatusCode::BAD_REQUEST);
	assert_eq!(body["message"], "Privacy mode is not available on this server.");
	let status = support::ok(&state, &token, "/privateAi/status", json!({})).await;
	assert_eq!((status["available"].clone(), status["entitled"].clone()), (json!(false), json!(true)));

	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	support::ok(&state, &token, "/privateAi/setEnabled", json!({"enabled": true})).await;
	let stored = UserSettings::query().filter(|s| s.user_id.eq(user)).first(&state.db).await.unwrap().unwrap();
	assert!(stored.private_guide);
	assert_eq!(stored.reporting_currency_code, "USD");
	let (code, _) = private(&state, &token, "setEnabled", json!({})).await;
	assert_eq!(code, StatusCode::BAD_REQUEST);
	let status = support::ok(&state, &token, "/privateAi/status", json!({})).await;
	assert_eq!(status["enabled"], true);
	assert_eq!(status["models"][0], "deepseek-v4-1-flash");
	assert_eq!(status["maxOutputTokens"], 8192);
	assert_eq!(status["enclaveHost"], "tinfoil.sh");
	assert_eq!(status["transcriptionModel"], "whisper-large-v3-turbo");
}

#[tokio::test]
async fn private_ai_methods_require_a_session() {
	let state = fake::state(true).await;
	for method in ["status", "setEnabled", "guide", "runTool"] {
		let (code, _) = private(&state, "not-a-session", method, json!({"enabled": true})).await;
		assert_eq!(code, StatusCode::UNAUTHORIZED, "{method}");
	}
}

/// A Private subscriber with privacy mode on, a budget with one envelope,
/// and their token.
async fn switched_on(state: &crate::api::state::BackendState) -> (openbudget_db::Entity, String) {
	let (user, token) = fake::person(state).await;
	let entity = support::entity_row(state, user, "Household", "individual", "GB").await;
	support::subscribe(state, user, PRIVATE_PLAN_ID).await;
	support::ok(state, &token, "/privateAi/setEnabled", json!({"enabled": true})).await;
	(entity, token)
}

async fn run(state: &crate::api::state::BackendState, token: &str, entity: &str, name: &str, arguments: &str) -> String {
	support::ok(state, token, "/privateAi/runTool", json!({"entityId": entity, "name": name, "argumentsJson": arguments}))
		.await
		.as_str()
		.unwrap()
		.to_owned()
}

#[tokio::test]
async fn tool_arguments_over_64_kib_or_not_an_object_are_refused() {
	let state = fake::state(true).await;
	let (entity, token) = switched_on(&state).await;
	let eid = entity.id.to_string();
	let long = format!("{{\"q\":\"{}\"}}", "x".repeat(64 * 1024));
	let (code, body) = private(&state, &token, "runTool", json!({"entityId": eid, "name": "list_envelopes", "argumentsJson": long})).await;
	assert_eq!(code, StatusCode::BAD_REQUEST);
	assert_eq!(body["message"], "The tool arguments are too long.");
	assert_eq!(run(&state, &token, &eid, "list_envelopes", "[1]").await, r#"{"error":"The arguments must be a JSON object."}"#);
	assert!(!run(&state, &token, &eid, "list_envelopes", "").await.contains("\"error\""));
}

#[tokio::test]
async fn only_the_guides_own_tools_run() {
	let state = fake::state(true).await;
	let (entity, token) = switched_on(&state).await;
	let eid = entity.id.to_string();
	for name in ["create_transaction", "delete_entity", "apply_proposal", "made_up"] {
		let out = run(&state, &token, &eid, name, "{}").await;
		assert!(out.contains("Unknown tool"), "{name}: {out}");
	}
}

/// The person's own words about themselves stay sealed: privacy mode does
/// not offer, or run, the tool that would store them on the server.
#[tokio::test]
async fn privacy_mode_never_stores_a_preference_in_the_persons_words() {
	let state = fake::state(true).await;
	let (entity, token) = switched_on(&state).await;
	let eid = entity.id.to_string();
	let guide = support::ok(&state, &token, "/privateAi/guide", json!({"entityId": eid})).await;
	let tools = tool_names(&guide);
	assert!(!tools.contains(&"propose_remember_preference".to_owned()));
	assert!(tools.contains(&"list_preferences".to_owned()));
	assert!(tools.contains(&"propose_set_goal".to_owned()));
	let out = run(
		&state,
		&token,
		&eid,
		"propose_remember_preference",
		r#"{"topic":"travel","statement":"I visit clients every week","importance":4}"#,
	)
	.await;
	assert_eq!(out, r#"{"error":"This tool is not available in privacy mode."}"#);
	assert_eq!(openbudget_db::AgentProposal::query().count(&state.db).await.unwrap(), 0);
}

/// `settings.update` turns privacy mode on only as its own switch would,
/// so someone who cannot use it never loses the ordinary guide.
#[tokio::test]
async fn settings_turn_privacy_mode_on_only_with_the_plan_and_the_provider() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	let entity = support::entity_row(&state, user, "Household", "individual", "GB").await;
	support::subscribe(&state, user, PLUS_PLAN_ID).await;
	let (code, body) = support::call(&state, &token, "/settings/update", json!({"privateGuide": true})).await;
	assert_eq!(code, StatusCode::FORBIDDEN, "{body}");
	assert_eq!(body["message"], "Privacy mode needs the Private plan.");
	let settings = UserSettings::query().filter(|s| s.user_id.eq(user)).first(&state.db).await.unwrap();
	assert!(!settings.is_some_and(|s| s.private_guide));
	// The ordinary guide still answers rather than asking for privacy mode.
	let (code, body) = support::rpc(&state, &token, "chat", json!({"entityId": entity.id.to_string(), "message": "Hi"})).await;
	assert_ne!(body["message"], crate::api::guide::turn::PRIVACY_MODE_MESSAGE, "{code} {body}");
	// Off always works; the currency still changes alongside.
	let off = support::ok(&state, &token, "/settings/update", json!({"privateGuide": false, "reportingCurrencyCode": "EUR"})).await;
	assert_eq!(off["reportingCurrencyCode"], "EUR");

	let without_provider = fake::state(false).await;
	let (user, token) = fake::person(&without_provider).await;
	support::subscribe(&without_provider, user, PRIVATE_PLAN_ID).await;
	let (code, body) = support::call(&without_provider, &token, "/settings/update", json!({"privateGuide": true})).await;
	assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");
	assert_eq!(body["message"], "Privacy mode is not available on this server.");

	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let on = support::ok(&state, &token, "/settings/update", json!({"privateGuide": true})).await;
	assert_eq!(on["privateGuide"], true);
}

#[tokio::test]
async fn tools_are_bound_to_the_guides_budget() {
	let state = fake::state(true).await;
	let (user, token) = fake::person(&state).await;
	support::subscribe(&state, user, PRIVATE_PLAN_ID).await;
	let home = support::entity_row(&state, user, "Home", "individual", "GB").await;
	let side = support::entity_row(&state, user, "Side", "individual", "GB").await;
	support::envelopes(&state, &token, &home, &["Groceries"]).await;
	let side_envelopes = support::envelopes(&state, &token, &side, &["Studio rent"]).await;
	support::ok(&state, &token, "/privateAi/setEnabled", json!({"enabled": true})).await;
	let hid = home.id.to_string();

	// The model names the other budget; the guide's budget answers.
	let out = run(&state, &token, &hid, "list_envelopes", &json!({"entityId": side.id.to_string()}).to_string()).await;
	assert!(out.contains("Groceries"), "{out}");
	assert!(!out.contains("Studio rent"), "{out}");
	// A row from the other budget answers as missing.
	let out = run(
		&state,
		&token,
		&hid,
		"propose_envelope_tax_category",
		&json!({"envelopeId": side_envelopes[0], "code": "x", "reason": "r"}).to_string(),
	)
	.await;
	assert!(out.contains("not found"), "{out}");
}

#[tokio::test]
async fn a_viewer_gets_no_propose_tools_and_another_persons_budget_is_refused() {
	let state = fake::state(true).await;
	let (owner, owner_token) = fake::person(&state).await;
	let entity = support::entity_row(&state, owner, "Household", "individual", "GB").await;
	let (viewer, viewer_token) = fake::person(&state).await;
	support::subscribe(&state, viewer, PRIVATE_PLAN_ID).await;
	support::ok(&state, &viewer_token, "/privateAi/setEnabled", json!({"enabled": true})).await;
	let eid = entity.id.to_string();

	// Not a member: the budget is refused.
	let (code, _) = private(&state, &viewer_token, "guide", json!({"entityId": eid})).await;
	assert!(code == StatusCode::FORBIDDEN || code == StatusCode::NOT_FOUND, "{code}");
	let (code, _) = private(&state, &viewer_token, "runTool", json!({"entityId": eid, "name": "list_envelopes", "argumentsJson": "{}"})).await;
	assert!(code == StatusCode::FORBIDDEN || code == StatusCode::NOT_FOUND, "{code}");

	openbudget_db::NewEntityMember {
		entity_id: entity.id,
		user_id: viewer,
		role: "viewer".into(),
		invited_by_id: Some(owner),
	}
	.insert(&state.db)
	.await
	.unwrap();
	let _ = owner_token;
	let guide = support::ok(&state, &viewer_token, "/privateAi/guide", json!({"entityId": eid})).await;
	assert_eq!(guide["canPropose"], false);
	assert!(!tool_names(&guide).iter().any(|n| n.starts_with("propose_") || n == "save_project"));
	let out = run(&state, &viewer_token, &eid, "propose_move_money", "{}").await;
	assert!(out.contains("The propose tools are not available."), "{out}");
}
