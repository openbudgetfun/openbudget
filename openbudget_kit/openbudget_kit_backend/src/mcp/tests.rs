//! `/mcp` end to end through the real router, with a gateway double that
//! answers the way Dart's `AgentMcpGateway` does.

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
					"url": "https://app.openbudget.app/views/60000000-0000-4000-a000-000000000001",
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
		public_url: Url::parse("https://app.openbudget.app/mcp").unwrap(),
		gateway_origin: Url::parse("http://127.0.0.1:8082").unwrap(),
		api_origin: Url::parse("http://127.0.0.1:8080").unwrap(),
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
fn the_catalog_matches_what_dart_serves() {
	assert_eq!(CATALOG_DATA.server.name, "openbudget");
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
	] {
		assert!(CATALOG_DATA.tools.iter().all(|tool| tool.name != hidden));
	}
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
		"Bearer resource_metadata=\"https://app.openbudget.app/.well-known/oauth-protected-resource/mcp\""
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

	// A checked token is trusted briefly, so a burst costs one check.
	let _ = post(&router, Some(READ), ping, &[]).await;
	let checks = gateway.calls("caller/get");
	assert_eq!(checks.iter().filter(|(token, _)| token == READ).count(), 1);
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
	assert!(
		body["result"]["instructions"]
			.as_str()
			.unwrap()
			.contains("This connection has full control")
	);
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
	// Plus the view guide and the widget's render tool, served here.
	assert_eq!(read_names.len(), read_tools + 2);
	assert!(read_names.contains(&"get_view_guide".to_owned()));
	assert!(read_names.contains(&"list_accounts".to_owned()));
	assert!(!read_names.contains(&"propose_move_money".to_owned()));
	assert!(!read_names.contains(&"create_transaction".to_owned()));

	let (_, _, write) = post(&router, Some(WRITE), rpc("tools/list", json!({})), &[]).await;
	let tools = write["result"]["tools"].as_array().unwrap();
	assert_eq!(tools.len(), CATALOG_DATA.tools.len() + 2);
	let delete = tools
		.iter()
		.find(|tool| tool["name"] == "delete_transaction")
		.unwrap();
	assert_eq!(delete["annotations"]["destructiveHint"], true);
	assert_eq!(delete["annotations"]["readOnlyHint"], false);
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
async fn a_tool_above_the_level_gets_a_step_up_without_reaching_dart() {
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
		&[("origin", "https://app.openbudget.app")],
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
	for name in ["show_view", "forecast_what_if", "forecast_project", "compare_purchase"] {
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
		"https://app.openbudget.app/views/60000000-0000-4000-a000-000000000001"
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
