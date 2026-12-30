//! Ported from the earlier server's budget_view_schema_test and
//! budget_view_turn_test: the guide composes bounded, server-resolved views
//! and clarifying questions, scoped to the conversation's budget.

use std::sync::Arc;

use serde_json::Value;
use serde_json::json;

use super::support;
use crate::api::guide::prompt::STATIC_RULES;
use crate::api::guide::testing::ScriptedTransport;
use crate::api::guide::testing::text_response;
use crate::api::guide::testing::tool_response;
use crate::api::guide::tools;
use crate::api::guide::tools::ToolContext;
use crate::api::guide::views::AGENT_UI_REFERENCE;
use crate::api::state::BackendState;

fn definition(name: &str) -> Value {
	tools::definitions(true)
		.into_iter()
		.find(|t| t["function"]["name"] == name)
		.unwrap_or_else(|| panic!("{name} is offered"))
}

// budget_view_schema_test

#[test]
fn the_provider_can_compose_a_bounded_server_resolved_view() {
	let function = &definition("compose_budget_view")["function"];
	let parameters = &function["parameters"];
	assert_eq!(parameters["additionalProperties"], false);
	let properties = parameters["properties"].as_object().unwrap();
	for key in ["dataset", "fields", "month", "filter", "order", "document"] {
		assert!(properties.contains_key(key), "{key}");
	}
	assert!(!properties.contains_key("rows"));
	assert!(STATIC_RULES.contains("<DataTable rows={envelopes} />"));
	assert!(STATIC_RULES.contains("*Display"));
	assert!(STATIC_RULES.contains("<Chart"));
	assert!(STATIC_RULES.contains("ask_budget_question"));
	assert!(STATIC_RULES.contains("<Button action=\"ask\" value=\"...\">"));
}

#[test]
fn the_provider_can_ask_a_bounded_question_with_buttons() {
	let function = &definition("ask_budget_question")["function"];
	assert!(function["description"].as_str().unwrap().contains("unclear what a receipt or payment was for"));
	let parameters = &function["parameters"];
	assert_eq!(parameters["additionalProperties"], false);
	assert_eq!(parameters["required"], json!(["question", "document", "textFallback"]));
	let properties = parameters["properties"].as_object().unwrap();
	for key in ["question", "document", "textFallback"] {
		assert!(properties.contains_key(key), "{key}");
	}
	// The earlier registry offered the question only to a conversation with
	// a budget. Every guide turn has one here; the unscoped surface is the
	// MCP catalog, which never lists it.
	let catalog: Value = serde_json::from_str(tools::CATALOG).unwrap();
	assert!(catalog["tools"].as_array().unwrap().iter().all(|t| t["name"] != "ask_budget_question"));
}

#[test]
fn the_guide_suggests_a_clear_tax_category_and_asks_about_an_unclear_one() {
	let section = STATIC_RULES
		.split("- Accounting and bookkeeping: ")
		.last()
		.unwrap()
		.split("\n\n")
		.next()
		.unwrap();
	let section = section.split_whitespace().collect::<Vec<_>>().join(" ");
	for phrase in [
		"payment of clear purpose, call propose_transaction_tax_category",
		"name the receipt to keep",
		"purpose or treatment is unclear",
		"record that would settle",
		"ask_budget_question is available, call it",
		"short question in prose",
		"withhold category proposals",
	] {
		assert!(section.contains(phrase), "{phrase}");
	}
}

#[test]
fn the_on_demand_reference_matches_the_renderer_fixture() {
	let fixture = include_str!("../../../../../docs/agent-views/reference.md");
	assert_eq!(AGENT_UI_REFERENCE, fixture);
}

// budget_view_turn_test

struct Book {
	state: BackendState,
	user: openbudget_db::Id<leptoskit_auth::Account>,
	token: String,
	entity: openbudget_db::Entity,
}

async fn book(currency: &str) -> Book {
	let state = support::state().await;
	let (user, token) = support::person(&state, &format!("{}@openbudget.test", uuid::Uuid::new_v4().simple())).await;
	let mut entity = support::entity_row(&state, user, "Household", "individual", "GB").await;
	if currency != "GBP" {
		entity.base_currency_code = currency.to_owned();
		entity.save(&state.db).await.unwrap();
	}
	Book {
		state,
		user,
		token,
		entity,
	}
}

impl Book {
	fn context(&self, can_propose: bool) -> ToolContext {
		ToolContext {
			user_id: self.user,
			entity_id: Some(self.entity.id),
			conversation_id: None,
			can_propose,
		}
	}

	async fn tool(&self, context: ToolContext, name: &str, args: Value) -> Value {
		let state = self.state.clone();
		let name = name.to_owned();
		let out = support::big_stack(async move { tools::call(&state, context, &name, args).await }).await;
		serde_json::from_str(&out).unwrap()
	}
}

fn funding(fields: &[&str]) -> Value {
	json!({"dataset": "envelope_funding", "fields": fields, "month": 202611, "filter": "all", "order": "name"})
}

#[tokio::test]
async fn foreign_currency_activity_resolves_in_the_base_currency() {
	let book = book("GBP").await;
	let envelope = support::envelopes(&book.state, &book.token, &book.entity, &["Groceries"]).await.remove(0);
	support::allocate(&book.state, &book.entity, &envelope, 202611, 5000).await;
	let usd = support::id_of(
		&support::ok(
			&book.state,
			&book.token,
			"/account/create",
			json!({"entityId": book.entity.id.to_string(), "name": "Dollars", "kind": "checking", "currencyCode": "USD", "onBudget": true}),
		)
		.await,
	);
	support::ok(
		&book.state,
		&book.token,
		"/transaction/create",
		json!({"input": {
			"accountId": usd,
			"date": "2026-11-10",
			"amountMinor": -1000,
			"fxRate": "0.8",
			"description": "Groceries abroad",
			"lines": [{"amountMinor": -1000, "envelopeId": envelope}],
		}}),
	)
	.await;

	let result = book.tool(book.context(false), "compose_budget_view", funding(&["availableMinor"])).await;
	let view = &result["view"];
	assert_eq!(view["currencyCode"], "GBP", "{result}");
	let row = &view["data"]["envelopes"][0];
	assert_eq!(row["availableMinor"], "4200");
	assert_eq!(row["availableDisplay"], "42.00 GBP");
	assert!(view["textFallback"].as_str().unwrap().contains("42.00 GBP"));
	assert_eq!(view["period"], json!({"month": 202611}));
}

/// A goal with a date asks for this month's share, as the Plan shows it, not
/// for everything still missing.
#[tokio::test]
async fn a_dated_goal_shows_the_same_shortfall_as_the_plan() {
	let book = book("GBP").await;
	let envelope = support::envelopes(&book.state, &book.token, &book.entity, &["Holiday"]).await.remove(0);
	support::allocate(&book.state, &book.entity, &envelope, 202611, 10_000).await;
	support::ok(
		&book.state,
		&book.token,
		"/envelopeGoal/upsert",
		json!({"envelopeId": envelope, "kind": "targetByDate", "amountMinor": 120_000, "targetDate": "2027-05-01"}),
	)
	.await;
	let plan = support::ok(
		&book.state,
		&book.token,
		"/budget/getMonth",
		json!({"entityId": book.entity.id.to_string(), "month": 202611}),
	)
	.await;
	let shortfall = &plan["envelopes"][0]["goalUnderfundedMinor"];
	// 1,100.00 still missing over the six months to May, less this month's 100.00.
	assert_eq!(*shortfall, 8_334);

	let result = book.tool(book.context(false), "compose_budget_view", funding(&["goalUnderfundedMinor"])).await;
	let row = &result["view"]["data"]["envelopes"][0];
	assert_eq!(row["goalUnderfundedMinor"], shortfall.to_string().as_str(), "{result}");
}

#[tokio::test]
async fn view_displays_safe_minor_unit_limits_at_currency_precision() {
	const MIN: i64 = -9_007_199_254_740_991;
	const MAX: i64 = 9_007_199_254_740_991;
	for (currency, amount, display) in [
		("JPY", MIN, "-9007199254740991 JPY"),
		("JPY", MAX, "9007199254740991 JPY"),
		("GBP", MIN, "-90071992547409.91 GBP"),
		("GBP", MAX, "90071992547409.91 GBP"),
		("KWD", MIN, "-9007199254740.991 KWD"),
		("KWD", MAX, "9007199254740.991 KWD"),
		("ZZZ", MIN, "-90071992547409.91 ZZZ"),
	] {
		let book = book(currency).await;
		let envelope = support::envelopes(&book.state, &book.token, &book.entity, &["Only"]).await.remove(0);
		support::allocate(&book.state, &book.entity, &envelope, 202611, amount).await;

		let result = book.tool(book.context(false), "compose_budget_view", funding(&["assignedMinor"])).await;
		let view = result.get("view").unwrap_or_else(|| panic!("{currency} {amount}: {result}"));
		let row = &view["data"]["envelopes"][0];
		assert_eq!(row["assignedMinor"], amount.to_string().as_str());
		assert_eq!(row["assignedDisplay"], display);
		assert!(view["textFallback"].as_str().unwrap().contains(display));
	}
}

fn script(book: &Book, responses: Vec<Value>) -> Arc<ScriptedTransport> {
	let transport = ScriptedTransport::new(responses);
	support::script(&book.state, &transport);
	transport
}

async fn chat(book: &Book, message: &str) -> Vec<Value> {
	let (status, body) = support::rpc(
		&book.state,
		&book.token,
		"chat",
		json!({"entityId": book.entity.id.to_string(), "conversationId": null, "message": message}),
	)
	.await;
	assert!(status.is_success(), "{body}");
	body.as_array().unwrap().clone()
}

async fn last_views_json(book: &Book, conversation: &Value) -> Value {
	let (_, messages) = support::rpc(&book.state, &book.token, "getMessages", json!({"conversationId": conversation})).await;
	messages.as_array().unwrap().last().unwrap()["viewsJson"].clone()
}

#[tokio::test]
async fn scripted_question_turn_is_retained_and_scoped() {
	let book = book("GBP").await;
	support::subscribe(&book.state, book.user, crate::billing::PLUS_PLAN_ID).await;
	let spec = json!({
		"question": "Which month should I chart?",
		"document": "<Row><Button action=\"ask\" value=\"2026-11\">November 2026</Button> <Button action=\"ask\" value=\"2026-10\">October 2026</Button></Row>",
		"textFallback": "November 2026 or October 2026.",
	});
	script(
		&book,
		vec![tool_response("ask_budget_question", &spec, "call_question"), text_response("Which month should I chart?")],
	);

	let events = chat(&book, "Show me a chart of my budget").await;
	let reply = events.iter().find(|e| e["kind"] == "textDelta").unwrap();
	let views: Value = serde_json::from_str(reply["viewsJson"].as_str().unwrap()).unwrap();
	let views = views.as_array().unwrap();
	assert_eq!(views.len(), 1);
	let view = &views[0];
	assert_eq!(view["version"], 1);
	assert_eq!(view["dataset"], "budget_question");
	assert_eq!(view["source"], json!({"type": "budget_conversation", "entityId": book.entity.id.to_string()}));
	assert_eq!(view["question"], "Which month should I chart?");
	assert!(view["document"].as_str().unwrap().contains("action=\"ask\""));
	assert_eq!(view["textFallback"], "November 2026 or October 2026.");
	assert_eq!(last_views_json(&book, &reply["conversationId"]).await, reply["viewsJson"]);

	let created = book.tool(book.context(false), "ask_budget_question", spec.clone()).await;
	assert_eq!(created["view"]["dataset"], "budget_question");
	let with = |key: &str, value: Value| {
		let mut out = spec.clone();
		out[key] = value;
		out
	};
	for invalid in [
		with("rows", json!([])),
		with("document", json!("Which month?")),
		with("document", json!("<Button action=\"delete\" value=\"x\">Delete</Button>")),
		with("question", json!("")),
		with("textFallback", json!("x".repeat(2001))),
		with("entityId", json!(book.entity.id.to_string())),
	] {
		let result = book.tool(book.context(false), "ask_budget_question", invalid.clone()).await;
		assert!(result.get("error").is_some(), "{invalid}: {result}");
	}
	// Two owners: another person in this budget's conversation is refused.
	let other = support::user(&book.state, "other-question@openbudget.test").await;
	let theirs = ToolContext {
		user_id: other,
		..book.context(false)
	};
	assert_eq!(book.tool(theirs, "ask_budget_question", spec).await["error"], "Entity not found");
}

#[tokio::test]
async fn scripted_view_turn_is_retained_and_scoped() {
	let book = book("GBP").await;
	support::subscribe(&book.state, book.user, crate::billing::PLUS_PLAN_ID).await;
	let envelope = support::envelopes(&book.state, &book.token, &book.entity, &["Synthetic groceries"]).await.remove(0);
	let reference_component = regex::Regex::new("### `<(DataTable)>`")
		.unwrap()
		.captures(AGENT_UI_REFERENCE)
		.expect("the reference documents DataTable")[1]
		.to_owned();
	let mut spec = funding(&["assignedMinor"]);
	spec["document"] = json!(format!("<{reference_component} rows={{envelopes}} />"));
	let transport = script(
		&book,
		vec![
			tool_response("get_agent_ui_reference", &json!({}), "call_1"),
			tool_response("compose_budget_view", &spec, "call_2"),
			text_response("Here is the plan."),
		],
	);

	let events = chat(&book, "Show this month").await;
	let reply = events.iter().find(|e| e["kind"] == "textDelta").unwrap();
	let views: Value = serde_json::from_str(reply["viewsJson"].as_str().unwrap()).unwrap();
	let view = &views.as_array().unwrap()[0];
	assert_eq!(view["currencyCode"], "GBP");
	let rows = view["data"]["envelopes"].as_array().unwrap();
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0]["id"], envelope.as_str());
	assert_eq!(last_views_json(&book, &reply["conversationId"]).await, reply["viewsJson"]);

	let requests = transport.recorded();
	assert!(requests[0].raw_body.contains("compose_budget_view"));
	assert!(requests[0].raw_body.contains("DataTable rows={envelopes}"));
	let system = requests[0].body["messages"][0]["content"].as_str().unwrap();
	assert!(!system.contains(AGENT_UI_REFERENCE.trim()));
	let tool_message = requests[1].body["messages"]
		.as_array()
		.unwrap()
		.iter()
		.find(|m| m["role"] == "tool")
		.unwrap()
		.clone();
	let reference: Value = serde_json::from_str(tool_message["content"].as_str().unwrap()).unwrap();
	assert_eq!(reference["reference"], AGENT_UI_REFERENCE);
	assert!(requests[2].raw_body.contains("compose_budget_view"));

	let refused = book.tool(book.context(false), "compose_budget_view", {
		let mut out = funding(&["assignedMinor"]);
		out["rows"] = json!([]);
		out
	})
	.await;
	assert!(refused.get("error").is_some());
	for invalid in [
		{
			let mut out = funding(&["assignedMinor"]);
			out["fields"] = json!(["unknown"]);
			out
		},
		{
			let mut out = funding(&["assignedMinor"]);
			out["document"] = json!("x".repeat(4097));
			out
		},
		{
			let mut out = funding(&["assignedMinor"]);
			out["entityId"] = json!(book.entity.id.to_string());
			out
		},
	] {
		let result = book.tool(book.context(false), "compose_budget_view", invalid.clone()).await;
		assert!(result.get("error").is_some(), "{invalid}: {result}");
	}
	let other = support::user(&book.state, "other-view@openbudget.test").await;
	let theirs = ToolContext {
		user_id: other,
		..book.context(false)
	};
	assert_eq!(
		book.tool(theirs, "compose_budget_view", funding(&["assignedMinor"])).await["error"],
		"Entity not found"
	);
}
