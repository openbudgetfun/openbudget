//! `/mcp` end to end through the real router, with a gateway double that
//! implements the native gateway contract.

use std::sync::Arc;
use std::sync::Mutex;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use reqwest::Url;
use serde_json::Value;
use serde_json::json;
use tower::ServiceExt;

use super::Gateway;
use super::GatewayError;
use super::Mcp;
use super::McpSettings;
use super::catalog::CATALOG_DATA;

const READ: &str = "obk_read_token";
const WRITE: &str = "oba_write_token";
const DOWN: &str = "obk_gateway_down";

#[derive(Default)]
struct FakeGateway {
	calls: Mutex<Vec<(String, String, Value)>>,
}

impl FakeGateway {
	fn calls(&self, method: &str) -> Vec<(String, Value)> {
		self.calls
			.lock()
			.unwrap()
			.iter()
			.filter(|(_, called, _)| called == method)
			.map(|(token, _, params)| (token.clone(), params.clone()))
			.collect()
	}
}

#[async_trait]
impl Gateway for FakeGateway {
	async fn send(&self, token: &str, method: &str, params: Value) -> Result<Value, GatewayError> {
		self.calls
			.lock()
			.unwrap()
			.push((token.to_owned(), method.to_owned(), params.clone()));
		let level = match token {
			READ => "read",
			WRITE => "write",
			DOWN => return Err(GatewayError::Unavailable),
			_ => return Err(GatewayError::Unauthorized),
		};
		match method {
			"caller/get" => Ok(json!({
				"userId": "50000000-0000-4000-a000-000000000001",
				"level": level,
				"scopes": match level {
					"read" => json!(["openbudget.read"]),
					_ => json!(["openbudget.read", "openbudget.propose", "openbudget.write"]),
				},
				"grantId": format!("grant-{level}"),
				"auth": if level == "write" { "oauth" } else { "token" },
				"clientId": if level == "write" { json!("https://claude.ai/oauth/client.json") } else { Value::Null },
				"clientName": if level == "write" { "Claude" } else { "Reader" },
			})),
			"tools/call" if params["name"] == "show_view" => {
				let arguments = &params["arguments"];
				let structured = json!({
					"viewId": "60000000-0000-4000-a000-000000000001",
					"url": "https://openbudget.fun/views/60000000-0000-4000-a000-000000000001",
					"view": {
						"title": arguments["title"],
						"document": arguments["document"],
						"data": arguments["data"],
					},
				});
				Ok(json!({
					"content": [{ "type": "text", "text": structured.to_string() }],
					"structuredContent": structured,
					"isError": false,
				}))
			}
			"tools/call" => {
				let text =
					json!({ "ran": params["name"], "with": params["arguments"] }).to_string();
				Ok(json!({
					"content": [{ "type": "text", "text": text }],
					"structuredContent": { "ran": params["name"], "with": params["arguments"] },
					"isError": false,
				}))
			}
			"prompts/get" => Ok(json!({
				"description": "Monthly check-in",
				"messages": [{ "role": "user", "content": { "type": "text", "text": format!("check in on {}", params["arguments"]["entityId"]) } }],
			})),
			"resources/read" => {
				let uri = params["uri"].as_str().unwrap_or_default();
				if uri.contains("00000000-0000-0000-0000-000000000000") {
					return Err(GatewayError::Rpc {
						code: -32002,
						message: "Resource not found".to_owned(),
					});
				}
				Ok(
					json!({ "contents": [{ "uri": uri, "mimeType": "text/plain", "text": "Entity: individual in GB" }] }),
				)
			}
			_ => Err(GatewayError::Rpc {
				code: -32601,
				message: "Method not found".to_owned(),
			}),
		}
	}
}

fn settings(allowed_origins: &[&str]) -> McpSettings {
	McpSettings {
		public_url: Url::parse("https://openbudget.fun/mcp").unwrap(),
		allowed_origins: allowed_origins
			.iter()
			.map(|origin| (*origin).to_owned())
			.collect(),
	}
}

fn app(gateway: Arc<FakeGateway>, allowed_origins: &[&str]) -> Router {
	Mcp::new(&settings(allowed_origins), gateway)
		.unwrap()
		.router()
}

async fn post(
	router: &Router,
	token: Option<&str>,
	body: Value,
	extra: &[(&str, &str)],
) -> (StatusCode, axum::http::HeaderMap, Value) {
	let mut request = Request::post("/mcp").header(header::CONTENT_TYPE, "application/json");
	if let Some(token) = token {
		request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
	}
	for (name, value) in extra {
		request = request.header(*name, *value);
	}
	let response = router
		.clone()
		.oneshot(request.body(Body::from(body.to_string())).unwrap())
		.await
		.unwrap();
	let status = response.status();
	let headers = response.headers().clone();
	let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
	let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
	(status, headers, value)
}

fn rpc(method: &str, params: Value) -> Value {
	json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })
}

fn names(result: &Value, key: &str) -> Vec<String> {
	result["result"][key]
		.as_array()
		.unwrap()
		.iter()
		.map(|item| item["name"].as_str().unwrap().to_owned())
		.collect()
}

#[test]
fn the_catalog_exposes_public_tools_and_hides_internal_views() {
	assert_eq!(CATALOG_DATA.server.name, "openbudget");
	assert_eq!(
		CATALOG_DATA.server.url,
		format!("{}/mcp", openbudget_api::WEB_ORIGIN)
	);
	assert!(CATALOG_DATA.tools.len() >= 45);
	assert!(
		CATALOG_DATA
			.tools
			.iter()
			.any(|tool| tool.name == "list_entities")
	);
	assert!(
		CATALOG_DATA
			.tools
			.iter()
			.any(|tool| tool.name == "delete_transaction")
	);
	assert!(
		CATALOG_DATA
			.prompts
			.iter()
			.any(|prompt| prompt.name == "money_guide")
	);
	assert_eq!(
		CATALOG_DATA.resource_templates[0].uri_template,
		"openbudget://budgets/{entityId}/brief"
	);
	// The in-app views never reach an outside app.
	for hidden in [
		"compose_budget_view",
		"ask_budget_question",
		"get_agent_ui_reference",
		"make_widget",
		"show_widget",
		"offer_screens",
	] {
		assert!(CATALOG_DATA.tools.iter().all(|tool| tool.name != hidden));
	}
}

#[tokio::test]
async fn connect_metadata_says_oauth_and_access_tokens_work() {
	let router = app(Arc::new(FakeGateway::default()), &[]);
	let response = router
		.oneshot(
			Request::get("/.well-known/mcp-connect.json")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(response.status(), StatusCode::OK);
	let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
	let metadata: Value = serde_json::from_slice(&bytes).unwrap();
	assert_eq!(metadata["oauthEnabled"], json!(true));
	assert_eq!(metadata["patEnabled"], json!(true));
	assert_eq!(metadata["endpoint"], "https://openbudget.fun/mcp");
	assert_eq!(metadata["levels"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn tokens_are_checked_with_the_gateway() {
	let gateway = Arc::new(FakeGateway::default());
	let router = app(gateway.clone(), &[]);
	let ping = rpc("ping", json!({}));

	let (status, headers, _) = post(&router, None, ping.clone(), &[]).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	assert_eq!(
		headers[header::WWW_AUTHENTICATE],
		"Bearer resource_metadata=\"https://openbudget.fun/.well-known/oauth-protected-resource/mcp\""
	);

	let (status, headers, _) = post(&router, Some("obk_unknown"), ping.clone(), &[]).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
	assert!(
		headers[header::WWW_AUTHENTICATE]
			.to_str()
			.unwrap()
			.starts_with("Bearer error=\"invalid_token\"")
	);

	// An outage must not make an AI app throw its token away.
	let (status, headers, _) = post(&router, Some(DOWN), ping.clone(), &[]).await;
	assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
	assert!(headers.get(header::WWW_AUTHENTICATE).is_none());

	let (status, headers, _) = post(&router, Some(READ), ping.clone(), &[]).await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(headers[header::CACHE_CONTROL], "no-store");

	// Every request checks the token again, so a revoked token or a lost
	// budget stops the next call.
	let _ = post(&router, Some(READ), ping, &[]).await;
	let checks = gateway.calls("caller/get");
	assert_eq!(checks.iter().filter(|(token, _)| token == READ).count(), 2);
}

#[tokio::test]
async fn legacy_and_stateless_clients_get_the_money_guide() {
	let router = app(Arc::new(FakeGateway::default()), &[]);

	let (status, _, body) = post(
		&router,
		Some(READ),
		rpc(
			"initialize",
			json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } }),
		),
		&[],
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body["result"]["protocolVersion"], "2025-06-18");
	assert_eq!(body["result"]["serverInfo"]["name"], "openbudget");
	let instructions = body["result"]["instructions"].as_str().unwrap();
	assert!(instructions.contains("Start with list_entities"));
	assert!(instructions.contains("This connection is read only"));
	assert!(!instructions.contains("full control"));
	assert!(!instructions.contains(&CATALOG_DATA.instructions.ask_which));

	let (status, _, body) = post(
		&router,
		Some(WRITE),
		rpc(
			"server/discover",
			json!({ "_meta": {
				"io.modelcontextprotocol/protocolVersion": "2026-07-28",
				"io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1" },
				"io.modelcontextprotocol/clientCapabilities": {},
			} }),
		),
		&[
			("mcp-protocol-version", "2026-07-28"),
			("mcp-method", "server/discover"),
		],
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body["result"]["resultType"], "complete");
	assert_eq!(
		body["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
		"openbudget"
	);
	assert!(
		body["result"]["supportedVersions"]
			.as_array()
			.unwrap()
			.contains(&json!("2025-11-25"))
	);
	let instructions = body["result"]["instructions"].as_str().unwrap();
	assert!(instructions.contains("This connection has full control"));
	assert!(instructions.contains(&CATALOG_DATA.instructions.ask_which));
}

#[tokio::test]
async fn tools_are_listed_by_level_and_forwarded_with_the_token() {
	let gateway = Arc::new(FakeGateway::default());
	let router = app(gateway.clone(), &[]);

	let (_, _, read) = post(&router, Some(READ), rpc("tools/list", json!({})), &[]).await;
	let read_names = names(&read, "tools");
	let read_tools = CATALOG_DATA
		.tools
		.iter()
		.filter(|tool| matches!(tool.level, super::catalog::CatalogLevel::Read))
		.count();
	assert!(read_tools >= 18);
	// Plus the view and widget guides and the view frame's render tool, served
	// here.
	assert_eq!(read_names.len(), read_tools + 3);
	assert!(read_names.contains(&"get_view_guide".to_owned()));
	assert!(read_names.contains(&"list_accounts".to_owned()));
	assert!(!read_names.contains(&"propose_move_money".to_owned()));
	assert!(!read_names.contains(&"create_transaction".to_owned()));

	let (_, _, write) = post(&router, Some(WRITE), rpc("tools/list", json!({})), &[]).await;
	let tools = write["result"]["tools"].as_array().unwrap();
	assert_eq!(tools.len(), CATALOG_DATA.tools.len() + 3);
	let delete = tools
		.iter()
		.find(|tool| tool["name"] == "delete_transaction")
		.unwrap();
	assert_eq!(delete["annotations"]["destructiveHint"], true);
	assert_eq!(delete["annotations"]["readOnlyHint"], false);
	let update = tools.iter().find(|tool| tool["name"] == "update_transaction").unwrap();
	assert!(update["description"].as_str().unwrap().contains("ask which one before calling this"));
	// Remembering an envelope writes over the payee's earlier rule.
	let file = tools.iter().find(|tool| tool["name"] == "file_payments").unwrap();
	assert_eq!(file["annotations"]["destructiveHint"], true);
	assert!(file["description"].as_str().unwrap().contains("replaces the payee's earlier rule"));
	assert!(delete["title"].is_string());
	let list = tools
		.iter()
		.find(|tool| tool["name"] == "list_accounts")
		.unwrap();
	assert_eq!(list["annotations"]["readOnlyHint"], true);

	let (status, _, called) = post(
		&router,
		Some(WRITE),
		rpc(
			"tools/call",
			json!({ "name": "create_transaction", "arguments": { "accountId": "a", "amountMinor": -4520 } }),
		),
		&[],
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(called["result"]["isError"], Value::Null);
	assert_eq!(
		called["result"]["structuredContent"]["ran"],
		"create_transaction"
	);
	assert_eq!(
		called["result"]["structuredContent"]["with"]["amountMinor"],
		-4520
	);
	let forwarded = gateway.calls("tools/call");
	assert_eq!(forwarded.len(), 1);
	assert_eq!(forwarded[0].0, WRITE);
	assert_eq!(forwarded[0].1["name"], "create_transaction");
}

#[tokio::test]
async fn a_tool_above_the_level_gets_a_step_up_without_reaching_the_gateway() {
	let gateway = Arc::new(FakeGateway::default());
	let router = app(gateway.clone(), &[]);

	let (status, _, body) = post(
		&router,
		Some(READ),
		rpc(
			"tools/call",
			json!({ "name": "delete_transaction", "arguments": { "transactionId": "t" } }),
		),
		&[],
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body["result"]["isError"], true);
	let challenge = body["result"]["_meta"]["mcp/www_authenticate"][0]
		.as_str()
		.unwrap();
	assert!(challenge.contains("insufficient_scope"));
	assert!(challenge.contains("openbudget.write"));
	assert!(gateway.calls("tools/call").is_empty());
}

#[tokio::test]
async fn an_unreachable_tool_is_a_tool_error() {
	struct Flaky(FakeGateway);

	#[async_trait]
	impl Gateway for Flaky {
		async fn send(
			&self,
			token: &str,
			method: &str,
			params: Value,
		) -> Result<Value, GatewayError> {
			if method == "tools/call" {
				return Err(GatewayError::Unavailable);
			}
			self.0.send(token, method, params).await
		}
	}

	let router = Mcp::new(&settings(&[]), Arc::new(Flaky(FakeGateway::default())))
		.unwrap()
		.router::<()>();
	let (status, _, body) = post(
		&router,
		Some(READ),
		rpc(
			"tools/call",
			json!({ "name": "list_entities", "arguments": {} }),
		),
		&[],
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(body["result"]["isError"], true);
	assert!(
		body["result"]["content"][0]["text"]
			.as_str()
			.unwrap()
			.contains("not reachable")
	);
}

#[tokio::test]
async fn prompts_and_resources_are_forwarded() {
	let gateway = Arc::new(FakeGateway::default());
	let router = app(gateway.clone(), &[]);

	let (_, _, prompts) = post(&router, Some(READ), rpc("prompts/list", json!({})), &[]).await;
	let prompt_names = names(&prompts, "prompts");
	assert!(prompt_names.contains(&"money_guide".to_owned()));
	assert!(prompt_names.contains(&"monthly_check_in".to_owned()));

	let (_, _, prompt) = post(
		&router,
		Some(READ),
		rpc(
			"prompts/get",
			json!({ "name": "monthly_check_in", "arguments": { "entityId": "e-1" } }),
		),
		&[],
	)
	.await;
	assert_eq!(
		prompt["result"]["messages"][0]["content"]["text"],
		"check in on \"e-1\""
	);

	let (_, _, resources) = post(&router, Some(READ), rpc("resources/list", json!({})), &[]).await;
	let uris: Vec<&str> = resources["result"]["resources"]
		.as_array()
		.unwrap()
		.iter()
		.map(|resource| resource["uri"].as_str().unwrap())
		.collect();
	assert!(uris.contains(&"openbudget://guide/rules"));
	assert!(
		uris.iter()
			.any(|uri| uri.starts_with("openbudget://knowledge/"))
	);

	let (_, _, templates) = post(
		&router,
		Some(READ),
		rpc("resources/templates/list", json!({})),
		&[],
	)
	.await;
	assert_eq!(
		templates["result"]["resourceTemplates"][0]["uriTemplate"],
		"openbudget://budgets/{entityId}/brief"
	);

	let brief = "openbudget://budgets/50000000-0000-4000-a000-000000000002/brief";
	let (_, _, read) = post(
		&router,
		Some(READ),
		rpc("resources/read", json!({ "uri": brief })),
		&[],
	)
	.await;
	assert_eq!(
		read["result"]["contents"][0]["text"],
		"Entity: individual in GB"
	);
	assert_eq!(read["result"]["contents"][0]["uri"], brief);
	assert_eq!(gateway.calls("resources/read")[0].1["uri"], brief);

	let missing = "openbudget://budgets/00000000-0000-0000-0000-000000000000/brief";
	let (_, _, not_found) = post(
		&router,
		Some(READ),
		rpc("resources/read", json!({ "uri": missing })),
		&[],
	)
	.await;
	assert_eq!(not_found["error"]["code"], -32602);
}

#[tokio::test]
async fn browsers_need_an_allowed_origin() {
	let router = app(
		Arc::new(FakeGateway::default()),
		&["https://app.example.com"],
	);
	let ping = rpc("ping", json!({}));

	let (status, _, _) = post(
		&router,
		Some(READ),
		ping.clone(),
		&[("origin", "https://evil.example.com")],
	)
	.await;
	assert_eq!(status, StatusCode::FORBIDDEN);

	let (status, headers, _) = post(
		&router,
		Some(READ),
		ping.clone(),
		&[("origin", "https://app.example.com")],
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(
		headers[header::ACCESS_CONTROL_ALLOW_ORIGIN],
		"https://app.example.com"
	);

	// The app's own origin may always call.
	let (status, _, _) = post(
		&router,
		Some(READ),
		ping,
		&[("origin", "https://openbudget.fun")],
	)
	.await;
	assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn get_and_delete_are_not_allowed() {
	let router = app(Arc::new(FakeGateway::default()), &[]);
	for method in ["GET", "DELETE"] {
		let response = router
			.clone()
			.oneshot(
				Request::builder()
					.method(method)
					.uri("/mcp")
					.body(Body::empty())
					.unwrap(),
			)
			.await
			.unwrap();
		assert_eq!(
			response.status(),
			StatusCode::METHOD_NOT_ALLOWED,
			"{method}"
		);
	}
}

const WHAT_IF_VIEW: &str = include_str!("testdata/what_if_view.json");

#[tokio::test]
async fn view_tools_open_the_widget_and_render_in_it() {
	let router = app(Arc::new(FakeGateway::default()), &[]);

	let (_, _, listed) = post(&router, Some(READ), rpc("tools/list", json!({})), &[]).await;
	let tools = listed["result"]["tools"].as_array().unwrap();
	let tool = |name: &str| {
		tools
			.iter()
			.find(|tool| tool["name"] == name)
			.unwrap_or_else(|| panic!("{name} is listed"))
			.clone()
	};
	for name in ["show_view", "forecast_what_if", "forecast_project"] {
		assert_eq!(
			tool(name)["_meta"]["ui"]["resourceUri"],
			"ui://openbudget/view",
			"{name}"
		);
	}
	assert_eq!(
		tool("agent_ui_render")["_meta"]["ui"]["visibility"],
		json!(["app"])
	);
	assert!(tool("list_accounts")["_meta"]["ui"].is_null());

	let (_, _, widget) = post(
		&router,
		Some(READ),
		rpc("resources/read", json!({ "uri": "ui://openbudget/view" })),
		&[],
	)
	.await;
	let content = &widget["result"]["contents"][0];
	assert_eq!(content["mimeType"], "text/html;profile=mcp-app");
	assert!(content["text"].as_str().unwrap().contains("ui/initialize"));

	let view: Value = serde_json::from_str(WHAT_IF_VIEW).unwrap();
	let (_, _, shown) = post(
		&router,
		Some(READ),
		rpc(
			"tools/call",
			json!({ "name": "show_view", "arguments": {
				"title": view["title"],
				"document": view["document"],
				"data": view["data"],
			} }),
		),
		&[],
	)
	.await;
	let result = &shown["result"];
	assert_ne!(result["isError"], json!(true));
	assert_eq!(
		result["structuredContent"]["url"],
		"https://openbudget.fun/views/60000000-0000-4000-a000-000000000001"
	);
	assert!(
		result["structuredContent"]["viewProblems"].is_null(),
		"{}",
		result["structuredContent"]["viewProblems"]
	);
	let rendered = &result["_meta"]["leptoskit/agentUi"];
	let html = rendered["html"].as_str().unwrap();
	assert!(html.contains("<svg"), "the charts are drawn");
	assert!(html.contains("What if I got £1m?"));
	assert!(html.contains("Windfall"));
	assert!(html.contains("£"), "amounts show in pounds");
	assert!(!html.contains("$"), "no dollar signs");
	assert!(
		result["content"][0]["text"]
			.as_str()
			.unwrap()
			.contains("viewId")
	);
}

const IMAGINE_VIEW: &str = include_str!("testdata/imagine_view.json");

#[tokio::test]
async fn an_imagined_future_renders_without_problems() {
	let router = app(Arc::new(FakeGateway::default()), &[]);
	let view: Value = serde_json::from_str(IMAGINE_VIEW).unwrap();
	let (_, _, shown) = post(
		&router,
		Some(READ),
		rpc(
			"tools/call",
			json!({ "name": "show_view", "arguments": {
				"title": view["title"],
				"document": view["document"],
				"data": view["data"],
			} }),
		),
		&[],
	)
	.await;
	let result = &shown["result"];
	assert!(
		result["structuredContent"]["viewProblems"].is_null(),
		"{}",
		result["structuredContent"]["viewProblems"]
	);
	let html = result["_meta"]["leptoskit/agentUi"]["html"]
		.as_str()
		.unwrap();
	assert!(html.contains("<svg"), "the paths are drawn");
	assert!(html.contains("A deposit"), "the big cost is listed");
	assert!(html.contains("Net worth after 5 years, imagined"));
	assert!(html.contains("£"), "amounts show in pounds");
	assert!(!html.contains("$"), "no dollar signs");
}

#[tokio::test]
async fn a_broken_view_tells_the_model_what_to_fix() {
	let router = app(Arc::new(FakeGateway::default()), &[]);
	let (_, _, shown) = post(
		&router,
		Some(READ),
		rpc(
			"tools/call",
			json!({ "name": "show_view", "arguments": {
				"title": "Broken",
				"document": "<Stat label=\"Spent\" value={missing + } />",
			} }),
		),
		&[],
	)
	.await;
	let result = &shown["result"];
	assert!(result["structuredContent"]["viewProblems"].is_array());
	assert!(
		result["content"][0]["text"]
			.as_str()
			.unwrap()
			.contains("The view has problems to fix")
	);
}

#[tokio::test]
async fn the_view_guide_teaches_the_language_and_the_money_rules() {
	let router = app(Arc::new(FakeGateway::default()), &[]);
	let (_, _, guide) = post(
		&router,
		Some(READ),
		rpc(
			"tools/call",
			json!({ "name": "get_view_guide", "arguments": {} }),
		),
		&[],
	)
	.await;
	let text = guide["result"]["content"][0]["text"].as_str().unwrap();
	assert!(text.contains("<Chart>"));
	assert!(text.contains("`symbol`"));
	assert!(text.contains("## OpenBudget rules"));

	let (_, _, resource) = post(
		&router,
		Some(READ),
		rpc(
			"resources/read",
			json!({ "uri": "openbudget://guide/views" }),
		),
		&[],
	)
	.await;
	assert_eq!(resource["result"]["contents"][0]["text"], text);

	let (_, _, discover) = post(
		&router,
		Some(READ),
		rpc("server/discover", json!({})),
		&[("mcp-protocol-version", "2026-07-28")],
	)
	.await;
	assert!(
		discover["result"]["instructions"]
			.as_str()
			.unwrap()
			.contains("get_view_guide")
	);
}

/// An AI app learns to write a widget from the same guide the app's own
/// builder reads, and it covers what a widget can read and ask for.
#[tokio::test]
async fn the_widget_guide_teaches_what_the_checks_accept() {
	let router = app(Arc::new(FakeGateway::default()), &[]);
	let (status, _, body) = post(
		&router,
		Some(READ),
		rpc("tools/call", json!({ "name": "get_widget_guide", "arguments": {} })),
		&[],
	)
	.await;
	assert_eq!(status, StatusCode::OK);
	let text = body["result"]["content"][0]["text"].as_str().unwrap();
	for source in openbudget_widgets::SOURCES {
		assert!(text.contains(source.name), "{}", source.name);
	}
	for action in openbudget_widgets::actions() {
		assert!(text.contains(action.name()), "{}", action.name());
	}
	assert!(text.contains("create_widget"));
}

#[tokio::test]
async fn the_views_page_frame_is_served_for_the_app_only() {
	let router = app(Arc::new(FakeGateway::default()), &[]);
	let response = router
		.clone()
		.oneshot(Request::get(super::FRAME_PATH).body(Body::empty()).unwrap())
		.await
		.unwrap();
	assert_eq!(response.status(), StatusCode::OK);
	let policy = response.headers()[header::CONTENT_SECURITY_POLICY]
		.to_str()
		.unwrap()
		.to_owned();
	assert!(policy.contains("frame-ancestors 'self'"));
	assert!(policy.contains("default-src 'none'"));
	let frame_html =
		String::from_utf8(to_bytes(response.into_body(), usize::MAX).await.unwrap().to_vec())
			.unwrap();
	assert!(frame_html.contains("data-agent-set"));

	// Drawing a saved view needs the person's own sign-in.
	let response = router
		.oneshot(
			Request::post("/api/views/v1/60000000-0000-4000-a000-000000000001/render")
				.body(Body::from("{}"))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn native_leptoskit_api_lkw_wire_and_mcp_spending_cuts_end_to_end() {
	use chrono::Duration;
	use chrono::Utc;
	use openbudget_db::NewAccount;
	use openbudget_db::NewCategory;
	use openbudget_db::NewEntity;
	use openbudget_db::NewEnvelope;
	use openbudget_db::NewPayee;
	use openbudget_db::NewTransaction;
	use openbudget_db::NewTransactionLine;

	let db = openbudget_db::open_in_memory().await.unwrap();
	let state = crate::BackendState::new(
		db.clone(),
		"https://openbudget.fun",
		b"test-signing-key-for-native-e2e",
		None,
	)
	.unwrap();

	let auth = crate::api::auth::register_email_password(
		&state,
		"cuts@openbudget.test",
		"CorrectHorseBatteryStaple1!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.unwrap();
	let owner_id =
		openbudget_db::Id::from_uuid(uuid::Uuid::parse_str(&auth.auth_user_id).unwrap());

	let entity = NewEntity {
		owner_id,
		name: "Personal Budget".into(),
		kind: "individual".into(),
		country_code: "GB".into(),
		base_currency_code: "GBP".into(),
		time_zone: "Europe/London".into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: 0,
		archived_at: None,
		tax_country_known: true,
	}
	.insert(&db)
	.await
	.unwrap();

	let acc = NewAccount {
		entity_id: entity.id,
		name: "Monzo Current".into(),
		kind: "checking".into(),
		currency_code: "GBP".into(),
		balance_source: "transactions".into(),
		balance_minor: 0,
		on_budget: true,
		institution_id: None,
		plaid_connection_id: None,
		plaid_account_id: None,
		reported_balance_minor: None,
		reported_balance_at: None,
		ledger_account_id: None,
		reconciled_through_date: None,
		note: None,
		sort_order: 0,
		closed_at: None,
	}
	.insert(&db)
	.await
	.unwrap();

	let cat = NewCategory {
		entity_id: entity.id,
		name: "Fun".into(),
		sort_order: 0,
		is_hidden: false,
	}
	.insert(&db)
	.await
	.unwrap();
	let env_subs = NewEnvelope {
		entity_id: entity.id,
		category_id: cat.id,
		name: "Subscriptions".into(),
		sort_order: 0,
		note: None,
		tax_category_code: None,
		default_ledger_account_id: None,
		is_hidden: false,
	}
	.insert(&db)
	.await
	.unwrap();

	let netflix = NewPayee {
		entity_id: entity.id,
		name: "Netflix".into(),
	}
	.insert(&db)
	.await
	.unwrap();
	let disney = NewPayee {
		entity_id: entity.id,
		name: "Disney+".into(),
	}
	.insert(&db)
	.await
	.unwrap();

	let now = Utc::now();
	for (days_ago, payee, amt, desc) in [
		(70, netflix.id, -1_099, "Netflix"),
		(40, netflix.id, -1_099, "Netflix"),
		(10, netflix.id, -1_299, "Netflix"),
		(68, disney.id, -899, "Disney+"),
		(38, disney.id, -899, "Disney+"),
		(8, disney.id, -899, "Disney+"),
	] {
		let dt = now - Duration::days(days_ago);
		let tx = NewTransaction {
			entity_id: entity.id,
			account_id: acc.id,
			date: dt,
			amount_minor: amt,
			base_amount_minor: amt,
			fx_rate: "1".into(),
			fx_rate_date: dt,
			fx_rate_source: "identity".into(),
			kind: "standard".into(),
			status: "cleared".into(),
			flag: None,
			payee_id: Some(payee),
			description: desc.into(),
			memo: None,
			external_id: None,
			recurring_transaction_id: None,
			revision: 0,
		}
		.insert(&db)
		.await
		.unwrap();
		NewTransactionLine {
			transaction_id: tx.id,
			amount_minor: amt,
			base_amount_minor: amt,
			envelope_id: Some(env_subs.id),
			ledger_account_id: None,
			tax_category_code: None,
			business_use_percent: None,
			sales_tax_minor: None,
			memo: None,
			sort_order: 0,
			filing: None,
		}
		.insert(&db)
		.await
		.unwrap();
	}

	let api_router: Router = crate::api::router(state.clone());
	let mcp = Mcp::from_state(state.clone()).unwrap();
	let mcp_router: Router = mcp.router();

	// 1. Call POST /spendingCut/setTarget over LKW v1 binary AND verify compressed payload!
	let req_body = leptoskit_wire::to_bytes_with(
		&json!({
			"entityId": entity.id.to_string(),
			"monthlyTargetMinor": 10_000,
			"note": "Trim overlapping streaming"
		}),
		leptoskit_wire::Options::lz4().human_readable(true),
	)
	.unwrap();
	let lkw_resp = api_router
		.clone()
		.oneshot(
			Request::post("/spendingCut/setTarget")
				.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
				.header(header::CONTENT_TYPE, leptoskit_wire::CONTENT_TYPE)
				.header(header::ACCEPT, leptoskit_wire::CONTENT_TYPE)
				.body(Body::from(req_body))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(lkw_resp.status(), StatusCode::OK);
	assert_eq!(
		lkw_resp.headers()[header::CONTENT_TYPE],
		leptoskit_wire::CONTENT_TYPE
	);
	let lkw_bytes = to_bytes(lkw_resp.into_body(), usize::MAX).await.unwrap();
	let review_lkw: openbudget_core::spending_cuts::SpendingCutsReview =
		leptoskit_wire::from_bytes(&lkw_bytes).unwrap();
	assert_eq!(
		review_lkw.progress.target.as_ref().unwrap().monthly_target_minor,
		10_000
	);

	// Compare against JSON size on the exact same review response
	let json_resp = api_router
		.clone()
		.oneshot(
			Request::post("/spendingCut/review")
				.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
				.header(header::CONTENT_TYPE, "application/json")
				.header(header::ACCEPT, "application/json")
				.body(Body::from(
					json!({ "entityId": entity.id.to_string() }).to_string(),
				))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(json_resp.status(), StatusCode::OK);
	let json_bytes = to_bytes(json_resp.into_body(), usize::MAX).await.unwrap();
	assert!(
		lkw_bytes.len() < json_bytes.len(),
		"LKW v1 ({} B) should be smaller than JSON ({} B)",
		lkw_bytes.len(),
		json_bytes.len()
	);

	// 2. Mint an `obk_` PAT and exercise native MCP end-to-end!
	let pat_resp = api_router
		.clone()
		.oneshot(
			Request::post("/agentToken/create")
				.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
				.header(header::CONTENT_TYPE, "application/json")
				.body(Body::from(
					json!({ "name": "Claude Desktop", "canPropose": true, "canWrite": false })
						.to_string(),
				))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(pat_resp.status(), StatusCode::OK);
	let pat_json: Value =
		serde_json::from_slice(&to_bytes(pat_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
	let pat = pat_json["token"].as_str().unwrap().to_owned();
	assert!(pat.starts_with("obk_"));

	// 3. Call MCP `review_spending_cuts` — renders valid SVG AgentUi view + privacy note!
	let (st, _, shown) = post(
		&mcp_router,
		Some(&pat),
		rpc(
			"tools/call",
			json!({ "name": "review_spending_cuts", "arguments": { "entityId": entity.id.to_string() } }),
		),
		&[],
	)
	.await;
	assert_eq!(st, StatusCode::OK);
	let res = &shown["result"];
	assert_ne!(res["isError"], json!(true));
	assert!(
		res["structuredContent"]["viewProblems"].is_null(),
		"unexpected viewProblems: {}",
		res["structuredContent"]["viewProblems"]
	);
	let html = res["_meta"]["leptoskit/agentUi"]["html"].as_str().unwrap();
	assert!(
		html.contains("role=\"img\"") && html.contains("Baseline vs recent 30-day spending"),
		"bar chart rendered cleanly in AgentUi HTML"
	);
	assert!(html.contains("£"), "GBP symbol rendered");
	assert!(
		res["structuredContent"]["emailPrivacyNote"]
			.as_str()
			.unwrap()
			.contains("does not connect to Gmail")
	);

	// 4. Saved view renders directly from native DB via `/api/views/v1/{id}/render`!
	let view_id = res["structuredContent"]["viewId"].as_str().unwrap();
	let render_resp = mcp_router
		.clone()
		.oneshot(
			Request::post(format!("/api/views/v1/{view_id}/render"))
				.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
				.body(Body::from("{}"))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(render_resp.status(), StatusCode::OK);

	// 5. Call MCP `prompts/get` `cut_spending` and verify email cross-check instructions!
	let (_, _, prompt_res) = post(
		&mcp_router,
		Some(&pat),
		rpc(
			"prompts/get",
			json!({ "name": "cut_spending", "arguments": { "entityId": entity.id.to_string(), "monthlyTarget": "100 GBP" } }),
		),
		&[],
	)
	.await;
	let prompt_text = prompt_res["result"]["messages"][0]["content"]["text"]
		.as_str()
		.unwrap();
	assert!(prompt_text.contains("review_spending_cuts"));
	assert!(prompt_text.contains("email"));

	// 6. Propose a new spending cut target over MCP, then apply it via native API!
	let (_, _, prop_res) = post(
		&mcp_router,
		Some(&pat),
		rpc(
			"tools/call",
			json!({
				"name": "propose_set_spending_cut_target",
				"arguments": {
					"entityId": entity.id.to_string(),
					"monthlyTargetMinor": 15_000,
					"note": "Save £150/mo"
				}
			}),
		),
		&[],
	)
	.await;
	let proposal_id = prop_res["result"]["structuredContent"]["proposal"]["id"]
		.as_str()
		.unwrap()
		.to_owned();
	let apply_resp = api_router
		.clone()
		.oneshot(
			Request::post("/agent/applyProposal")
				.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
				.header(header::CONTENT_TYPE, "application/json")
				.body(Body::from(json!({ "proposalId": proposal_id }).to_string()))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(apply_resp.status(), StatusCode::OK);
	let applied_review =
		crate::api::spending_cuts::compute_review_for_entity(&state, &entity, Some(90))
			.await
			.unwrap();
	assert_eq!(
		applied_review.progress.target.as_ref().unwrap().monthly_target_minor,
		15_000
	);
}

#[tokio::test]
async fn native_project_forecast_api_and_mcp_end_to_end() {
	use openbudget_db::NewAccount;
	use openbudget_db::NewEntity;

	let db = openbudget_db::open_in_memory().await.unwrap();
	let state = crate::BackendState::new(
		db.clone(),
		"https://openbudget.fun",
		b"test-signing-key-for-project-e2e",
		None,
	)
	.unwrap();

	let auth = crate::api::auth::register_email_password(
		&state,
		"projects@openbudget.test",
		"CorrectHorseBatteryStaple1!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.unwrap();
	let owner_id =
		openbudget_db::Id::from_uuid(uuid::Uuid::parse_str(&auth.auth_user_id).unwrap());

	let entity = NewEntity {
		owner_id,
		name: "Household".into(),
		kind: "individual".into(),
		country_code: "GB".into(),
		base_currency_code: "GBP".into(),
		time_zone: "Europe/London".into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: 0,
		archived_at: None,
		tax_country_known: true,
	}
	.insert(&db)
	.await
	.unwrap();

	NewAccount {
		entity_id: entity.id,
		name: "Main Checking".into(),
		kind: "checking".into(),
		currency_code: "GBP".into(),
		balance_source: "manual".into(),
		balance_minor: 230_000,
		on_budget: true,
		institution_id: None,
		plaid_connection_id: None,
		plaid_account_id: None,
		reported_balance_minor: None,
		reported_balance_at: None,
		ledger_account_id: None,
		reconciled_through_date: None,
		note: None,
		sort_order: 0,
		closed_at: None,
	}
	.insert(&db)
	.await
	.unwrap();

	// Off-budget account should not be counted in project opening cash.
	NewAccount {
		entity_id: entity.id,
		name: "Brokerage".into(),
		kind: "investment".into(),
		currency_code: "GBP".into(),
		balance_source: "manual".into(),
		balance_minor: 5_000_000,
		on_budget: false,
		institution_id: None,
		plaid_connection_id: None,
		plaid_account_id: None,
		reported_balance_minor: None,
		reported_balance_at: None,
		ledger_account_id: None,
		reconciled_through_date: None,
		note: None,
		sort_order: 1,
		closed_at: None,
	}
	.insert(&db)
	.await
	.unwrap();

	let api_router: Router = crate::api::router(state.clone());
	let mcp = Mcp::from_state(state.clone()).unwrap();
	let mcp_router: Router = mcp.router();

	let call_forecast = |op: &str, req: Value| {
		let router = api_router.clone();
		let token = auth.token.clone();
		let eid = entity.id.to_string();
		let op = op.to_owned();
		async move {
			let resp = router
				.oneshot(
					Request::post("/project/forecast")
						.header(header::AUTHORIZATION, format!("Bearer {token}"))
						.header(header::CONTENT_TYPE, "application/json")
						.body(Body::from(
							json!({
								"entityId": eid,
								"operation": op,
								"request": req.to_string(),
							})
							.to_string(),
						))
						.unwrap(),
				)
				.await
				.unwrap();
			assert_eq!(resp.status(), StatusCode::OK);
			let inner_str: String =
				serde_json::from_slice(&to_bytes(resp.into_body(), usize::MAX).await.unwrap())
					.unwrap();
			serde_json::from_str::<Value>(&inner_str).unwrap()
		}
	};

	// 1. Baseline returns on-budget cash/checking/savings only.
	let base = call_forecast("baseline", json!({})).await;
	assert_eq!(base["currency"], "GBP");
	assert_eq!(base["openingMinor"], 230_000);
	assert_eq!(base["projects"], json!([]));

	// 2. Save a draft with a stage + deferred terms, then test CAS conflict.
	let plan = json!({
		"title": "Move",
		"currency": "GBP",
		"scenario": "Overlap",
		"start": "2027-01-01",
		"openingMinor": 230_000,
		"bufferMinor": 0,
		"flows": [
			{ "phase": "Move", "label": "Stage 1", "date": "2027-01-10", "kind": "stage", "amountMinor": 60_000, "months": 1, "optional": false },
			{ "phase": "Move", "label": "Stage 2", "date": "2027-01-30", "kind": "stage", "amountMinor": 40_000, "months": 1, "optional": false },
			{ "phase": "Move", "label": "Old rent", "date": "2027-01-12", "kind": "cost", "amountMinor": 60_000, "months": 1, "optional": true }
		],
		"deferred": {
			"due": "2027-02-01",
			"clear": "2027-02-11",
			"feeMinor": 500,
			"lateBps": 3650
		}
	});

	let saved = call_forecast("save", json!({ "plan": plan })).await;
	let pid = saved["projectId"].as_str().unwrap().to_owned();
	assert_eq!(saved["revision"], 1);
	assert_eq!(saved["report"]["deferred"]["payoffMinor"], 101_500);

	// Stale revision fails CAS cleanly with `{ "error": ... }`.
	let stale = call_forecast(
		"save",
		json!({ "projectId": pid, "revision": 99, "plan": plan }),
	)
	.await;
	assert!(
		stale["error"]
			.as_str()
			.unwrap()
			.contains("missing or changed")
	);

	// 3. Mint read-only and propose PATs and test MCP tools end-to-end.
	let mint_pat = |can_propose: bool| {
		let router = api_router.clone();
		let token = auth.token.clone();
		async move {
			let resp = router
				.oneshot(
					Request::post("/agentToken/create")
						.header(header::AUTHORIZATION, format!("Bearer {token}"))
						.header(header::CONTENT_TYPE, "application/json")
						.body(Body::from(
							json!({ "name": "Test Client", "canPropose": can_propose, "canWrite": false })
								.to_string(),
						))
						.unwrap(),
				)
				.await
				.unwrap();
			let v: Value =
				serde_json::from_slice(&to_bytes(resp.into_body(), usize::MAX).await.unwrap())
					.unwrap();
			v["token"].as_str().unwrap().to_owned()
		}
	};

	let read_pat = mint_pat(false).await;
	let propose_pat = mint_pat(true).await;

	// `project_baseline` works on read-only PAT and lists the saved draft.
	let (st, _, res) = post(
		&mcp_router,
		Some(&read_pat),
		rpc(
			"tools/call",
			json!({ "name": "project_baseline", "arguments": { "entityId": entity.id.to_string() } }),
		),
		&[],
	)
	.await;
	assert_eq!(st, StatusCode::OK);
	assert_ne!(res["result"]["isError"], json!(true));
	assert_eq!(res["result"]["structuredContent"]["openingMinor"], 230_000);
	assert_eq!(
		res["result"]["structuredContent"]["projects"][0]["projectId"],
		pid
	);

	// `forecast_project` reopens by `projectId` and renders a clean AgentUi view!
	let (st, _, res) = post(
		&mcp_router,
		Some(&read_pat),
		rpc(
			"tools/call",
			json!({
				"name": "forecast_project",
				"arguments": { "entityId": entity.id.to_string(), "projectId": pid }
			}),
		),
		&[],
	)
	.await;
	assert_eq!(st, StatusCode::OK);
	let fc = &res["result"];
	assert_ne!(fc["isError"], json!(true));
	assert!(
		fc["structuredContent"]["viewProblems"].is_null(),
		"unexpected viewProblems: {}",
		fc["structuredContent"]["viewProblems"]
	);
	let html = fc["_meta"]["leptoskit/agentUi"]["html"].as_str().unwrap();
	assert!(html.contains("<svg"), "chart SVG rendered");
	assert!(html.contains("Cash after each payment"));
	assert!(html.contains("£"));

	// `save_project` requires propose access, then saves revision 2!
	let (_, _, denied) = post(
		&mcp_router,
		Some(&read_pat),
		rpc(
			"tools/call",
			json!({
				"name": "save_project",
				"arguments": { "entityId": entity.id.to_string(), "plan": plan }
			}),
		),
		&[],
	)
	.await;
	assert_eq!(denied["result"]["isError"], json!(true));

	let (st, _, updated) = post(
		&mcp_router,
		Some(&propose_pat),
		rpc(
			"tools/call",
			json!({
				"name": "save_project",
				"arguments": {
					"entityId": entity.id.to_string(),
					"projectId": pid,
					"revision": 1,
					"plan": plan
				}
			}),
		),
		&[],
	)
	.await;
	assert_eq!(st, StatusCode::OK);
	assert_ne!(updated["result"]["isError"], json!(true));
	assert_eq!(updated["result"]["structuredContent"]["revision"], 2);
}

mod live;
mod purchases;
mod tenancy;
