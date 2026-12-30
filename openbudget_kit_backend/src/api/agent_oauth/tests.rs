//! AI apps connecting through `leptoskit_idp`, end to end through the real
//! API and MCP routers: discovery, registration, the authorization request,
//! the connect screen with a budget choice, the code, the token, MCP calls
//! confined to the chosen budget, refresh, revocation and disconnection.

use axum::Router;
use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewEntity;
use serde_json::Value;
use serde_json::json;
use sha2::Digest;
use sha2::Sha256;
use tower::ServiceExt;

use super::Level;
use super::app_schemes;
use super::is_this_device;
use super::open_handoff;
use super::query_of;
use super::seal_handoff;
use super::trusted_proxy_hops;
use crate::api::access_tests::big_stack;
use crate::api::state::BackendState;

const ORIGIN: &str = "https://app.openbudget.test";
const RESOURCE: &str = "https://app.openbudget.test/mcp";
const VERIFIER: &str = "a-long-random-pkce-verifier-with-enough-entropy-0123456789";
const CLAUDE_CALLBACK: &str = "https://claude.ai/api/mcp/auth_callback";
const GEMINI_CALLBACK: &str = "https://oauth-redirect.googleusercontent.com/r/openbudget";

struct World {
	state: BackendState,
	owner: Id<AuthAccount>,
	api: Router,
	mcp: Router,
	session: String,
	home: Id<Entity>,
	company: Id<Entity>,
}

async fn budget(state: &BackendState, owner: Id<AuthAccount>, name: &str) -> Id<Entity> {
	NewEntity {
		owner_id: owner,
		name: name.into(),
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
	.insert(&state.db)
	.await
	.unwrap()
	.id
}

impl World {
	async fn new() -> Self {
		let db = openbudget_db::open_in_memory().await.unwrap();
		let state = BackendState::new(db, ORIGIN, b"synthetic-oauth-key", None).unwrap();
		let registered = crate::api::auth::register_email_password(
			&state,
			"owner@example.com",
			"Example-password-ForTests-47!",
			&leptoskit_auth::RequestInfo::default(),
		)
		.await
		.unwrap();
		let owner: Id<AuthAccount> =
			Id::from_uuid(uuid::Uuid::parse_str(&registered.auth_user_id).unwrap());
		let home = budget(&state, owner, "Home").await;
		let company = budget(&state, owner, "Company").await;
		let api = crate::api::router::<()>(state.clone());
		let mcp = crate::mcp::Mcp::from_state(state.clone()).unwrap().router();
		Self {
			state,
			owner,
			api,
			mcp,
			session: registered.token,
			home,
			company,
		}
	}

	async fn send(router: &Router, request: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Value) {
		let response = router.clone().oneshot(request).await.unwrap();
		let status = response.status();
		let headers = response.headers().clone();
		let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		(status, headers, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
	}

	async fn get(&self, path: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
		Self::send(&self.api, Request::get(path).body(Body::empty()).unwrap()).await
	}

	async fn form(&self, path: &str, pairs: &[(&str, &str)]) -> (StatusCode, Value) {
		let body = url::form_urlencoded::Serializer::new(String::new())
			.extend_pairs(pairs)
			.finish();
		let request = Request::post(path)
			.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
			.body(Body::from(body))
			.unwrap();
		let (status, _, body) = Self::send(&self.api, request).await;
		(status, body)
	}

	async fn json(&self, path: &str, body: Value) -> (StatusCode, Value) {
		let request = Request::post(path)
			.header(header::CONTENT_TYPE, "application/json")
			.body(Body::from(body.to_string()))
			.unwrap();
		let (status, _, body) = Self::send(&self.api, request).await;
		(status, body)
	}

	/// An RPC as the signed-in owner, from the OpenBudget app.
	async fn rpc(&self, path: &str, args: Value) -> (StatusCode, Value) {
		self.rpc_as(&self.session, path, args).await
	}

	/// An RPC with session `session`.
	async fn rpc_as(&self, session: &str, path: &str, args: Value) -> (StatusCode, Value) {
		let request = Request::post(path)
			.header(header::AUTHORIZATION, format!("Bearer {session}"))
			.header(header::CONTENT_TYPE, "application/json")
			.body(Body::from(args.to_string()))
			.unwrap();
		let (status, _, body) = Self::send(&self.api, request).await;
		(status, body)
	}

	/// An MCP tool call with an AI app's access token.
	async fn tool(&self, token: &str, name: &str, args: Value) -> (StatusCode, Value) {
		self.mcp(token, "tools/call", json!({"name": name, "arguments": args})).await
	}

	/// Any MCP request with an AI app's access token.
	async fn mcp(&self, token: &str, method: &str, params: Value) -> (StatusCode, Value) {
		let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
		let request = Request::post("/mcp")
			.header(header::AUTHORIZATION, format!("Bearer {token}"))
			.header(header::CONTENT_TYPE, "application/json")
			.header(header::ACCEPT, "application/json, text/event-stream")
			.body(Body::from(body.to_string()))
			.unwrap();
		let (status, _, body) = Self::send(&self.mcp, request).await;
		(status, body)
	}

	/// The browser leg: the app's authorization link, through the hand-off,
	/// to the connect screen's request handle.
	async fn connect_link(&self, client_id: &str, redirect_uri: &str, extra: &[(&str, &str)]) -> String {
		let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER.as_bytes()));
		let mut pairs = vec![
			("response_type", "code"),
			("client_id", client_id),
			("redirect_uri", redirect_uri),
			("code_challenge", challenge.as_str()),
			("code_challenge_method", "S256"),
			("state", "app-state-1"),
		];
		pairs.extend_from_slice(extra);
		let query = url::form_urlencoded::Serializer::new(String::new())
			.extend_pairs(&pairs)
			.finish();
		let (status, headers, _) = self.get(&format!("/oauth/authorize?{query}")).await;
		assert!(status.is_redirection(), "authorize answered {status}");
		let to_handoff = headers[header::LOCATION].to_str().unwrap().to_owned();
		assert!(to_handoff.starts_with("/oauth/continue?"), "{to_handoff}");

		let (status, headers, _) = self.get(&to_handoff).await;
		assert_eq!(status, StatusCode::SEE_OTHER);
		let to_connect = headers[header::LOCATION].to_str().unwrap().to_owned();
		assert!(to_connect.starts_with("/connect?request=ob1."), "{to_connect}");
		query_of(&to_connect)
			.into_iter()
			.find(|(key, _)| key == "request")
			.unwrap()
			.1
	}

	/// The code the connect screen's approval sends the app back with.
	async fn approve(&self, handle: &str, level: &str, budgets: Option<Vec<Id<Entity>>>) -> String {
		let mut args = json!({"handle": handle, "accessLevel": level});
		if let Some(budgets) = budgets {
			args["entityIds"] = json!(budgets.iter().map(ToString::to_string).collect::<Vec<_>>());
		}
		let (status, body) = self.rpc("/agentOAuth/approveRequest", args).await;
		assert_eq!(status, StatusCode::OK, "{body}");
		let redirect = body["redirectUrl"].as_str().unwrap();
		let pairs = query_of(redirect);
		let find = |name: &str| pairs.iter().find(|(key, _)| key == name).map(|(_, v)| v.clone());
		assert_eq!(find("state").as_deref(), Some("app-state-1"));
		assert_eq!(find("iss").as_deref(), Some(ORIGIN));
		find("code").unwrap()
	}

	async fn exchange(&self, client: &[(&str, &str)], redirect_uri: &str, code: &str) -> Value {
		let mut pairs = vec![
			("grant_type", "authorization_code"),
			("code", code),
			("redirect_uri", redirect_uri),
			("code_verifier", VERIFIER),
		];
		pairs.extend_from_slice(client);
		let (status, body) = self.form("/oauth/token", &pairs).await;
		assert_eq!(status, StatusCode::OK, "{body}");
		body
	}

	async fn refresh(&self, client: &[(&str, &str)], refresh: &str) -> (StatusCode, Value) {
		let mut pairs = vec![("grant_type", "refresh_token"), ("refresh_token", refresh)];
		pairs.extend_from_slice(client);
		self.form("/oauth/token", &pairs).await
	}

	/// The budgets `list_entities` shows the app.
	async fn listed(&self, token: &str) -> Vec<String> {
		let (status, body) = self.tool(token, "list_entities", json!({})).await;
		assert_eq!(status, StatusCode::OK, "{body}");
		assert!(body["error"].is_null(), "{body}");
		body["result"]["structuredContent"]["entities"]
			.as_array()
			.unwrap()
			.iter()
			.map(|e| e["id"].as_str().unwrap().to_owned())
			.collect()
	}
}

fn refused(status: StatusCode, body: &Value) -> bool {
	status == StatusCode::UNAUTHORIZED || body["error"].is_object() || body["result"]["isError"] == true
}

#[test]
fn an_ai_app_connects_reaches_only_its_budget_refreshes_and_is_revoked() {
	big_stack(an_ai_app_connects_body);
}

async fn an_ai_app_connects_body() {
	let world = World::new().await;

	// Discovery, as an MCP client finds it from `/mcp`.
	let (status, _, resource) = world.get("/.well-known/oauth-protected-resource/mcp").await;
	assert_eq!(status, StatusCode::OK, "{resource}");
	assert_eq!(resource["resource"], RESOURCE);
	assert_eq!(resource["authorization_servers"][0], ORIGIN);
	let (status, _, metadata) = world.get("/.well-known/oauth-authorization-server").await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(metadata["issuer"], ORIGIN);
	assert_eq!(metadata["token_endpoint"], format!("{ORIGIN}/oauth/token"));
	assert_eq!(metadata["registration_endpoint"], format!("{ORIGIN}/oauth/register"));
	let scopes: Vec<&str> = metadata["scopes_supported"]
		.as_array()
		.unwrap()
		.iter()
		.filter_map(Value::as_str)
		.collect();
	for scope in Level::Write.scopes() {
		assert!(scopes.contains(scope), "{scopes:?}");
	}

	// Registration without scopes, as Claude registers.
	let (status, registered) = world
		.json(
			"/oauth/register",
			json!({
				"client_name": "Claude",
				"redirect_uris": [CLAUDE_CALLBACK],
				"token_endpoint_auth_method": "none",
				"grant_types": ["authorization_code", "refresh_token"],
				"response_types": ["code"],
			}),
		)
		.await;
	assert_eq!(status, StatusCode::CREATED, "{registered}");
	let client_id = registered["client_id"].as_str().unwrap().to_owned();
	assert!(registered["scope"].as_str().unwrap().contains("openbudget.write"));
	let client = [("client_id", client_id.as_str())];

	// No session reaches the authorization endpoint: the hand-off carries the
	// request to the connect screen, which asks with the app's session.
	let handle = world.connect_link(&client_id, CLAUDE_CALLBACK, &[]).await;
	let (status, described) = world
		.rpc("/agentOAuth/describeRequest", json!({"handle": handle}))
		.await;
	assert_eq!(status, StatusCode::OK, "{described}");
	assert_eq!(described["clientName"], "Claude");
	assert_eq!(described["redirectHost"], "claude.ai");
	assert_eq!(described["requestedLevel"], "propose");
	assert_eq!(described["suggestedLevel"], "propose");
	let expires = chrono::DateTime::parse_from_rfc3339(described["expiresAt"].as_str().unwrap()).unwrap();
	let left = expires.with_timezone(&chrono::Utc) - chrono::Utc::now();
	assert!(left > chrono::Duration::minutes(9) && left <= chrono::Duration::minutes(10));

	// A tampered handle is not a request.
	let mut tampered = handle.clone();
	tampered.insert(6, 'x');
	let (status, _) = world
		.rpc("/agentOAuth/describeRequest", json!({"handle": tampered}))
		.await;
	assert_eq!(status, StatusCode::NOT_FOUND);

	// Approved at read for the home budget only.
	let code = world.approve(&handle, "read", Some(vec![world.home])).await;
	let tokens = world.exchange(&client, CLAUDE_CALLBACK, &code).await;
	let access = tokens["access_token"].as_str().unwrap().to_owned();
	let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();
	assert_eq!(tokens["token_type"], "Bearer");
	assert_eq!(world.listed(&access).await, vec![world.home.to_string()]);

	// The code works once; using it again ends what it produced, and the
	// handle is answered.
	let mut again = vec![
		("grant_type", "authorization_code"),
		("code", code.as_str()),
		("redirect_uri", CLAUDE_CALLBACK),
		("code_verifier", VERIFIER),
	];
	again.extend_from_slice(&client);
	let (status, _) = world.form("/oauth/token", &again).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	let (status, body) = world.tool(&access, "list_entities", json!({})).await;
	assert!(refused(status, &body), "{body}");
	let (status, _) = world.refresh(&client, &refresh).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	let (status, _) = world
		.rpc("/agentOAuth/approveRequest", json!({"handle": handle, "accessLevel": "read"}))
		.await;
	assert_eq!(status, StatusCode::NOT_FOUND);

	// Connecting again starts a new request.
	let handle = world.connect_link(&client_id, CLAUDE_CALLBACK, &[]).await;
	let code = world.approve(&handle, "read", Some(vec![world.home])).await;
	let tokens = world.exchange(&client, CLAUDE_CALLBACK, &code).await;
	let access = tokens["access_token"].as_str().unwrap().to_owned();
	let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();

	// MCP sees only the chosen budget, and only at read.
	assert_eq!(world.listed(&access).await, vec![world.home.to_string()]);
	let (status, body) = world
		.tool(&access, "list_accounts", json!({"entityId": world.home.to_string()}))
		.await;
	assert!(!refused(status, &body), "{body}");
	let (status, body) = world
		.tool(&access, "list_accounts", json!({"entityId": world.company.to_string()}))
		.await;
	assert!(refused(status, &body), "{body}");
	let (status, body) = world
		.tool(
			&access,
			"create_category",
			json!({"entityId": world.home.to_string(), "name": "Groceries"}),
		)
		.await;
	assert!(refused(status, &body), "{body}");

	// The connection is listed with its budget.
	let (status, listed) = world.rpc("/agentOAuth/listConnections", json!({})).await;
	assert_eq!(status, StatusCode::OK);
	let connection = listed
		.as_array()
		.unwrap()
		.iter()
		.find(|c| c["id"] == client_id.as_str())
		.unwrap()
		.clone();
	assert_eq!(connection["kind"], "oauth");
	assert_eq!(connection["accessLevel"], "read");
	assert_eq!(connection["entityIds"], json!([world.home.to_string()]));

	// Refresh rotates: a new refresh token, and the old one is spent.
	let (status, rotated) = world.refresh(&client, &refresh).await;
	assert_eq!(status, StatusCode::OK, "{rotated}");
	let access = rotated["access_token"].as_str().unwrap().to_owned();
	let refresh_2 = rotated["refresh_token"].as_str().unwrap().to_owned();
	assert_ne!(refresh, refresh_2);
	assert_eq!(world.listed(&access).await, vec![world.home.to_string()]);

	// Revoking the refresh token ends the connection's tokens at once.
	let mut revoke = vec![("token", refresh_2.as_str()), ("token_type_hint", "refresh_token")];
	revoke.extend_from_slice(&client);
	let (status, _) = world.form("/oauth/revoke", &revoke).await;
	assert_eq!(status, StatusCode::OK);
	let (status, body) = world.tool(&access, "list_entities", json!({})).await;
	assert!(refused(status, &body), "{body}");
	let (status, _) = world.refresh(&client, &refresh_2).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[test]
fn an_app_that_registered_itself_can_remove_itself() {
	big_stack(removes_itself_body);
}

async fn removes_itself_body() {
	const CALLBACK: &str = "http://127.0.0.1/callback";
	let world = World::new().await;
	let (status, registered) = world
		.json(
			"/oauth/register",
			json!({
				"client_name": "Example",
				"redirect_uris": [CALLBACK],
				"token_endpoint_auth_method": "none",
				"grant_types": ["authorization_code", "refresh_token"],
				"response_types": ["code"],
			}),
		)
		.await;
	assert_eq!(status, StatusCode::CREATED, "{registered}");
	let client_id = registered["client_id"].as_str().unwrap();
	let manage = registered["registration_access_token"].as_str().unwrap();
	let client = [("client_id", client_id)];
	let managed = async |method: &str, token: &str| {
		let request = Request::builder()
			.method(method)
			.uri(format!("/oauth/register/{client_id}"))
			.header(header::AUTHORIZATION, format!("Bearer {token}"))
			.body(Body::empty())
			.unwrap();
		let (status, _, body) = World::send(&world.api, request).await;
		(status, body)
	};

	// Used, so it holds a grant and tokens.
	let handle = world.connect_link(client_id, CALLBACK, &[]).await;
	let code = world.approve(&handle, "read", None).await;
	let tokens = world.exchange(&client, CALLBACK, &code).await;
	let access = tokens["access_token"].as_str().unwrap();
	let refresh = tokens["refresh_token"].as_str().unwrap();
	assert_eq!(world.listed(access).await.len(), 2);

	let (status, described) = managed("GET", manage).await;
	assert_eq!(status, StatusCode::OK, "{described}");
	assert_eq!(described["client_id"], client_id);

	// Only the app's own token removes it.
	let (status, body) = managed("DELETE", "wrong").await;
	assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
	assert_eq!(world.listed(access).await.len(), 2);

	let (status, body) = managed("DELETE", manage).await;
	assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
	let (status, body) = world.tool(access, "list_entities", json!({})).await;
	assert!(refused(status, &body), "{body}");
	let (status, _) = world.refresh(&client, refresh).await;
	assert!(status.is_client_error(), "{status}");
	let (_, listed) = world.rpc("/agentOAuth/listConnections", json!({})).await;
	assert_eq!(listed, json!([]));
	let (status, _) = managed("DELETE", manage).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[test]
fn a_gemini_app_keeps_its_refresh_token_and_disconnecting_stops_it() {
	big_stack(a_gemini_app_body);
}

async fn a_gemini_app_body() {
	let world = World::new().await;
	let (status, registered) = world
		.json(
			"/oauth/register",
			json!({
				"client_name": "Gemini",
				"redirect_uris": [GEMINI_CALLBACK],
				"token_endpoint_auth_method": "client_secret_post",
				"grant_types": ["authorization_code", "refresh_token"],
				"response_types": ["code"],
				"scope": "openbudget.read openbudget.propose openbudget.write",
			}),
		)
		.await;
	assert_eq!(status, StatusCode::CREATED, "{registered}");
	let client_id = registered["client_id"].as_str().unwrap().to_owned();
	let secret = registered["client_secret"].as_str().unwrap().to_owned();
	let client = [("client_id", client_id.as_str()), ("client_secret", secret.as_str())];

	// Asking for write, granted propose on the company budget.
	let handle = world
		.connect_link(&client_id, GEMINI_CALLBACK, &[("scope", "openbudget.read openbudget.write"), ("resource", RESOURCE)])
		.await;
	let (_, described) = world
		.rpc("/agentOAuth/describeRequest", json!({"handle": handle}))
		.await;
	assert_eq!(described["requestedLevel"], "write");
	assert_eq!(described["suggestedLevel"], "propose");
	let code = world.approve(&handle, "propose", Some(vec![world.company])).await;
	let tokens = world.exchange(&client, GEMINI_CALLBACK, &code).await;
	let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();

	// The refresh token does not rotate: the same one works again.
	let (status, first) = world.refresh(&client, &refresh).await;
	assert_eq!(status, StatusCode::OK, "{first}");
	assert!(first.get("refresh_token").is_none_or(|kept| kept == refresh.as_str()));
	let (status, second) = world.refresh(&client, &refresh).await;
	assert_eq!(status, StatusCode::OK, "{second}");
	let access = second["access_token"].as_str().unwrap().to_owned();
	assert_eq!(world.listed(&access).await, vec![world.company.to_string()]);

	// Connecting again without choosing budgets keeps the earlier choice.
	let handle = world
		.connect_link(&client_id, GEMINI_CALLBACK, &[("resource", RESOURCE)])
		.await;
	let code = world.approve(&handle, "read", None).await;
	let tokens = world.exchange(&client, GEMINI_CALLBACK, &code).await;
	let access = tokens["access_token"].as_str().unwrap().to_owned();
	assert_eq!(world.listed(&access).await, vec![world.company.to_string()]);

	// A budget the person cannot read is not a choice.
	let handle = world
		.connect_link(&client_id, GEMINI_CALLBACK, &[("resource", RESOURCE)])
		.await;
	let foreign = Id::<Entity>::from_uuid(uuid::Uuid::new_v4());
	let (status, _) = world
		.rpc(
			"/agentOAuth/approveRequest",
			json!({"handle": handle, "accessLevel": "read", "entityIds": [foreign.to_string()]}),
		)
		.await;
	assert!(status == StatusCode::NOT_FOUND || status == StatusCode::FORBIDDEN, "{status}");

	// Disconnecting stops the app at once, and a second time is not found.
	let (status, body) = world
		.rpc("/agentOAuth/disconnect", json!({"kind": "oauth", "id": client_id}))
		.await;
	assert_eq!(status, StatusCode::OK, "{body}");
	let (status, body) = world.tool(&access, "list_entities", json!({})).await;
	assert!(refused(status, &body), "{body}");
	let (status, _) = world.refresh(&client, &refresh).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	let (status, _) = world
		.rpc("/agentOAuth/disconnect", json!({"kind": "oauth", "id": client_id}))
		.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn the_connect_screen_says_when_an_app_returns_to_this_device() {
	big_stack(returns_to_this_device_body);
}

async fn returns_to_this_device_body() {
	let world = World::new().await;
	for (callback, on_device) in [
		("http://127.0.0.1/callback", true),
		("http://localhost/callback", true),
		("http://[::1]/callback", true),
		(CLAUDE_CALLBACK, false),
		("https://127.0.0.1.example.com/callback", false),
	] {
		let (status, registered) = world
			.json(
				"/oauth/register",
				json!({
					"client_name": "Example",
					"redirect_uris": [callback],
					"token_endpoint_auth_method": "none",
					"grant_types": ["authorization_code", "refresh_token"],
					"response_types": ["code"],
				}),
			)
			.await;
		assert_eq!(status, StatusCode::CREATED, "{callback}: {registered}");
		let client_id = registered["client_id"].as_str().unwrap();
		let handle = world.connect_link(client_id, callback, &[]).await;
		let (status, described) = world
			.rpc("/agentOAuth/describeRequest", json!({"handle": handle}))
			.await;
		assert_eq!(status, StatusCode::OK, "{callback}: {described}");
		assert_eq!(described["loopbackOnly"], on_device, "{callback}");
	}
}

#[test]
fn only_loopback_hosts_are_this_device() {
	for host in ["localhost", "127.0.0.1", "127.9.8.7", "[::1]"] {
		assert!(is_this_device(host), "{host}");
	}
	for host in [
		"127.0.0.1.example.com",
		"localhost.example.com",
		"example.com",
		"128.0.0.1",
		"0.0.0.0",
		"192.168.1.4",
		"[::2]",
		"",
	] {
		assert!(!is_this_device(host), "{host}");
	}
}

#[test]
fn denying_sends_the_app_back_with_access_denied() {
	big_stack(denying_body);
}

async fn denying_body() {
	let world = World::new().await;
	let (_, registered) = world
		.json(
			"/oauth/register",
			json!({"client_name": "Other", "redirect_uris": [CLAUDE_CALLBACK], "token_endpoint_auth_method": "none"}),
		)
		.await;
	let client_id = registered["client_id"].as_str().unwrap().to_owned();
	let handle = world.connect_link(&client_id, CLAUDE_CALLBACK, &[]).await;
	let (status, body) = world
		.rpc("/agentOAuth/denyRequest", json!({"handle": handle}))
		.await;
	assert_eq!(status, StatusCode::OK, "{body}");
	let pairs = query_of(body["redirectUrl"].as_str().unwrap());
	assert!(pairs.contains(&("error".into(), "access_denied".into())));
	assert!(pairs.contains(&("state".into(), "app-state-1".into())));
	let (status, _) = world
		.rpc("/agentOAuth/approveRequest", json!({"handle": handle, "accessLevel": "read"}))
		.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn only_the_authorization_endpoint_reaches_the_hand_off() {
	big_stack(hand_off_body);
}

async fn hand_off_body() {
	let world = World::new().await;
	for to in [
		"/oauth/continue",
		"/oauth/continue?return_to=https://evil.example/oauth/authorize?x=1",
		"/oauth/continue?return_to=/connect?request=x",
	] {
		let (status, headers, _) = world.get(to).await;
		assert_eq!(status, StatusCode::BAD_REQUEST, "{to}");
		assert!(headers.get(header::LOCATION).is_none(), "{to}");
	}
}

#[test]
fn hand_off_handles_are_sealed_and_expire() {
	let now = chrono::Utc::now();
	let handle = seal_handoff(b"key", "client_id=abc&response_type=code", now);
	let (request, expires) = open_handoff(b"key", &handle, now).unwrap();
	assert_eq!(request.client_id.as_deref(), Some("abc"));
	assert_eq!(expires.timestamp(), (now + chrono::Duration::minutes(10)).timestamp());
	assert!(open_handoff(b"other key", &handle, now).is_none());
	assert!(open_handoff(b"key", &handle, now + chrono::Duration::minutes(11)).is_none());
	let forged = handle.replacen("ob1.", "ob1.9", 1);
	assert!(open_handoff(b"key", &forged, now).is_none());
}

#[test]
fn settings_refuse_malformed_values() {
	let unset = |_: &str| None;
	assert_eq!(trusted_proxy_hops(&unset), Ok(0));
	assert_eq!(app_schemes(&unset), Ok(Vec::new()));
	let hops = |value: &'static str| move |name: &str| (name == super::TRUSTED_PROXY_HOPS_SETTING).then(|| value.to_owned());
	assert_eq!(trusted_proxy_hops(&hops("2")), Ok(2));
	assert_eq!(trusted_proxy_hops(&hops("  ")), Ok(0));
	assert!(trusted_proxy_hops(&hops("two")).is_err());
	assert!(trusted_proxy_hops(&hops("11")).is_err());
	let schemes = |value: &'static str| move |name: &str| (name == super::APP_SCHEMES_SETTING).then(|| value.to_owned());
	assert_eq!(app_schemes(&schemes("MyApp, zed")), Ok(vec!["myapp".to_owned(), "zed".to_owned()]));
	assert!(app_schemes(&schemes("javascript")).is_err());
	assert!(app_schemes(&schemes("https")).is_err());
	assert!(app_schemes(&schemes("my app")).is_err());
	assert!(app_schemes(&schemes("myapp,")).is_err());
	// The server refuses to start rather than run without the setting.
	let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
	let db = runtime.block_on(openbudget_db::open_in_memory()).unwrap();
	let started = BackendState::new_with_providers(db, ORIGIN, b"key", None, |name| {
		(name == super::TRUSTED_PROXY_HOPS_SETTING).then(|| "lots".to_owned())
	});
	assert!(started.is_err());
}

#[test]
fn levels_follow_the_scopes() {
	assert_eq!(Level::requested_by(""), Level::Propose);
	assert_eq!(Level::requested_by("openid"), Level::Propose);
	assert_eq!(Level::requested_by("openbudget.read"), Level::Read);
	assert_eq!(Level::requested_by("openbudget.read openbudget.write"), Level::Write);
	assert_eq!(Level::granted_by(["openid"]), None);
	assert_eq!(Level::granted_by(["openbudget.propose"]), Some(Level::Propose));
}

// Reach and level ------------------------------------------------------------

impl World {
	/// A new app, connected at `level` to `budgets`: its client ID and its
	/// access and refresh tokens.
	async fn connect(&self, name: &str, level: &str, budgets: Option<Vec<Id<Entity>>>) -> (String, String, String) {
		let (status, registered) = self
			.json(
				"/oauth/register",
				json!({
					"client_name": name,
					"redirect_uris": [CLAUDE_CALLBACK],
					"token_endpoint_auth_method": "none",
					"grant_types": ["authorization_code", "refresh_token"],
					"response_types": ["code"],
				}),
			)
			.await;
		assert_eq!(status, StatusCode::CREATED, "{registered}");
		let client_id = registered["client_id"].as_str().unwrap().to_owned();
		let handle = self.connect_link(&client_id, CLAUDE_CALLBACK, &[]).await;
		let code = self.approve(&handle, level, budgets).await;
		let tokens = self
			.exchange(&[("client_id", client_id.as_str())], CLAUDE_CALLBACK, &code)
			.await;
		(
			client_id,
			tokens["access_token"].as_str().unwrap().to_owned(),
			tokens["refresh_token"].as_str().unwrap().to_owned(),
		)
	}

	/// A tool call's structured result, or the message it was refused with.
	async fn outcome(&self, token: &str, name: &str, args: Value) -> (Result<Value, String>, String) {
		let (status, body) = self.tool(token, name, args).await;
		let text = body.to_string();
		if !refused(status, &body) {
			return (Ok(body["result"]["structuredContent"].clone()), text);
		}
		let message = body["error"]["message"]
			.as_str()
			.or_else(|| body["result"]["content"][0]["text"].as_str())
			.map_or_else(|| status.to_string(), str::to_owned);
		(Err(message), text)
	}

	/// Every row of every budget table, to show nothing was written.
	async fn budget_rows(&self) -> String {
		use openbudget_db::Read as _;
		let statement = |sql: String| openbudget_db::Statement { sql, args: vec![] };
		let tables = self
			.state
			.db
			.fetch(statement(
				"SELECT m.name FROM sqlite_master m WHERE m.type = 'table' AND (m.name = 'entity' \
				 OR EXISTS (SELECT 1 FROM pragma_table_info(m.name) p WHERE p.name = 'entity_id')) \
				 ORDER BY m.name"
					.to_owned(),
			))
			.await
			.unwrap();
		assert!(tables.len() > 10, "{tables:?}");
		let mut out = String::new();
		for row in tables {
			let name = match &row[0] {
				openbudget_db::Value::Text(name) => name.clone(),
				other => panic!("{other:?}"),
			};
			let rows = self
				.state
				.db
				.fetch(statement(format!("SELECT * FROM \"{name}\" ORDER BY 1")))
				.await
				.unwrap();
			out.push_str(&format!("{name}: {rows:?}\n"));
		}
		out
	}
}

/// One budget's rows for the tool calls, made through a connection that
/// reaches every budget, named with `tag`.
async fn fixtures(world: &World, token: &str, entity: Id<Entity>, tag: &str) -> serde_json::Map<String, Value> {
	let today = chrono::Utc::now().date_naive();
	let month = today.format("%Y%m").to_string().parse::<i64>().unwrap();
	let mut f = serde_json::Map::new();
	f.insert("entity".into(), json!(entity.to_string()));
	f.insert("today".into(), json!(today.to_string()));
	f.insert("later".into(), json!((today + chrono::Duration::days(7)).to_string()));
	f.insert("month".into(), json!(month));
	let make = async |name: &str, args: Value| -> Value {
		let (result, text) = world.outcome(token, name, args).await;
		let result = result.unwrap_or_else(|message| panic!("{name}: {message} {text}"));
		result
			.get("id")
			.or_else(|| result.get("proposalId"))
			.or_else(|| result.get("widgetId"))
			.cloned()
			.unwrap_or_else(|| panic!("{name} gave no id: {text}"))
	};
	let e = entity.to_string();
	let account = make(
		"create_account",
		json!({"entityId": e, "name": format!("Checking {tag}"), "kind": "checking", "currencyCode": "GBP", "onBudget": true, "openingBalanceMinor": 500000}),
	)
	.await;
	let account2 = make(
		"create_account",
		json!({"entityId": e, "name": format!("Savings {tag}"), "kind": "savings", "currencyCode": "GBP", "onBudget": true}),
	)
	.await;
	let category = make("create_category", json!({"entityId": e, "name": format!("Bills {tag}")})).await;
	let envelope = make(
		"create_envelope",
		json!({"entityId": e, "categoryId": category, "name": format!("Rent {tag}")}),
	)
	.await;
	let envelope2 = make(
		"create_envelope",
		json!({"entityId": e, "categoryId": category, "name": format!("Fun {tag}")}),
	)
	.await;
	let transaction = make(
		"create_transaction",
		json!({"accountId": account, "date": today.to_string(), "amountMinor": -1234, "envelopeId": envelope, "payeeName": format!("Shop {tag}")}),
	)
	.await;
	let transaction_id: Id<openbudget_db::Transaction> =
		Id::from_uuid(uuid::Uuid::parse_str(transaction.as_str().unwrap()).unwrap());
	let line = openbudget_db::TransactionLine::query()
		.filter(|l| l.transaction_id.eq(transaction_id))
		.first(&world.state.db)
		.await
		.unwrap()
		.map(|l| json!(l.id.to_string()))
		.unwrap();
	make(
		"create_transaction",
		json!({"accountId": account, "date": today.to_string(), "amountMinor": -321, "payeeName": format!("Shop {tag}")}),
	)
	.await;
	let payee = openbudget_db::Payee::query()
		.filter(|p| p.entity_id.eq(entity) & p.name.eq(format!("Shop {tag}")))
		.one(&world.state.db)
		.await
		.unwrap();
	let goal = make(
		"set_envelope_goal",
		json!({"envelopeId": envelope2, "kind": "targetBalance", "amountMinor": 5000}),
	)
	.await;
	let recurring = make(
		"create_recurring",
		json!({"accountId": account, "description": format!("Gym {tag}"), "amountMinor": -2500, "frequency": "monthly", "nextDate": (today + chrono::Duration::days(7)).to_string(), "envelopeId": envelope}),
	)
	.await;
	let propose = json!({"entityId": e, "fromEnvelopeId": envelope, "toEnvelopeId": envelope2, "amountMinor": 100, "month": month, "reason": format!("Move {tag}")});
	let proposal = make("propose_move_money", propose.clone()).await;
	let proposal2 = make("propose_move_money", propose).await;
	let widget = make(
		"create_widget",
		json!({"entityId": e, "widget": {"title": format!("Card {tag}"), "source": "<Text>Hello</Text>"}}),
	)
	.await;
	for (key, value) in [
		("account", account),
		("account2", account2),
		("category", category),
		("envelope", envelope),
		("envelope2", envelope2),
		("transaction", transaction),
		("line", line),
		("payee", json!(payee.id.to_string())),
		("goal", goal),
		("recurring", recurring),
		("proposal", proposal),
		("proposal2", proposal2),
		("widget", widget),
	] {
		f.insert(key.into(), value);
	}
	f
}

/// `template` with every `"{name}"` string replaced by fixture `name`.
fn fill(template: &Value, f: &serde_json::Map<String, Value>) -> Value {
	match template {
		Value::String(text) => text
			.strip_prefix('{')
			.and_then(|rest| rest.strip_suffix('}'))
			.and_then(|name| f.get(name))
			.cloned()
			.unwrap_or_else(|| template.clone()),
		Value::Array(items) => Value::Array(items.iter().map(|item| fill(item, f)).collect()),
		Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), fill(v, f))).collect()),
		other => other.clone(),
	}
}

/// Arguments for every tool in the catalog, against one budget's fixtures.
/// A tool missing here fails the reach test.
fn tool_arguments() -> std::collections::BTreeMap<&'static str, Value> {
	let widget = json!({"title": "Card", "source": "<Text>Hello</Text>"});
	let offer = json!({
		"productId": "p1", "product": "Laptop", "variantId": "v1", "model": "M1", "size": "14in",
		"colour": "Grey", "spec": "16GB", "offerId": "o1", "seller": "Shop",
		"capturedAt": "2026-12-01T10:00:00Z", "url": "https://shop.example/laptop", "currency": "GBP",
		"priceMinor": 100000, "shippingMinor": 0,
		"plans": [{"planId": "now", "kind": "upfront", "purchaseDate": "{today}",
			"payments": [{"kind": "payoff", "due": "{today}", "date": "{today}", "principalMinor": 100000, "interestMinor": 0, "feeMinor": 0}]}],
	});
	let decision = json!({"title": "Laptop", "currency": "GBP", "start": "{today}", "openingMinor": 100000, "bufferMinor": 0, "offers": [offer]});
	let plan = json!({
		"title": "Kitchen", "currency": "GBP", "start": "{today}", "openingMinor": 100000, "bufferMinor": 0,
		"scenario": "Base",
		"flows": [{"phase": "Build", "label": "Deposit", "date": "{later}", "amountMinor": 5000, "kind": "cost", "months": 1, "optional": false}],
	});
	let entries = [
		("list_entities", json!({})),
		("list_envelopes", json!({"entityId": "{entity}"})),
		("search_transactions", json!({"entityId": "{entity}", "query": "Shop"})),
		("get_tax_report", json!({"entityId": "{entity}"})),
		("list_tax_categories", json!({"entityId": "{entity}"})),
		("search_knowledge", json!({"entityId": "{entity}", "query": "budget"})),
		("get_net_worth", json!({"entityId": "{entity}"})),
		("get_spending_summary", json!({"entityId": "{entity}"})),
		("get_tax_calendar", json!({"entityId": "{entity}"})),
		("list_notices", json!({"entityId": "{entity}"})),
		("review_fines_and_fees", json!({"entityId": "{entity}"})),
		("get_tax_summary", json!({"entityId": "{entity}"})),
		(
			"plan_home_purchase",
			json!({"entityId": "{entity}", "priceMinor": 30_000_000, "depositMinor": 3_000_000, "termMonths": 300, "initialRateBps": 450, "initialMonths": 24, "repayment": "repayment", "buyerType": "firstTime"}),
		),
		(
			"plan_car_purchase",
			json!({"entityId": "{entity}", "options": [{"label": "Cash", "type": "cash", "priceMinor": 1_000_000}], "used": true, "horizonMonths": 36}),
		),
		("get_house_price_trend", json!({"regionSlug": "london"})),
		("list_preferences", json!({"entityId": "{entity}"})),
		(
			"propose_remember_preference",
			json!({"entityId": "{entity}", "topic": "travel", "statement": "Trips matter", "importance": 3}),
		),
		("list_goal_templates", json!({"entityId": "{entity}"})),
		("plan_goal", json!({"entityId": "{entity}", "kind": "custom", "title": "Trip", "targetMinor": 100_000, "months": 12})),
		("list_life_goals", json!({"entityId": "{entity}"})),
		("get_income_ideas", json!({"entityId": "{entity}"})),
		("propose_set_goal", json!({"entityId": "{entity}", "kind": "custom", "title": "Trip", "targetMinor": 100_000, "months": 12})),
		("list_imagine_ideas", json!({"entityId": "{entity}"})),
		("imagine_future", json!({"entityId": "{entity}", "title": "Later"})),
		("estimate_take_home", json!({"entityId": "{entity}", "grossAnnualMinor": 4_000_000})),
		(
			"propose_move_money",
			json!({"entityId": "{entity}", "fromEnvelopeId": "{envelope}", "toEnvelopeId": "{envelope2}", "amountMinor": 100, "month": "{month}", "reason": "Move"}),
		),
		(
			"propose_transaction_tax_category",
			json!({"entityId": "{entity}", "transactionLineId": "{line}", "code": "office", "reason": "Work"}),
		),
		(
			"propose_envelope_tax_category",
			json!({"entityId": "{entity}", "envelopeId": "{envelope}", "code": "office", "reason": "Work"}),
		),
		("list_accounts", json!({"entityId": "{entity}"})),
		("get_account", json!({"accountId": "{account}"})),
		("list_categories", json!({"entityId": "{entity}"})),
		("list_payees", json!({"entityId": "{entity}"})),
		("list_unsorted", json!({"entityId": "{entity}"})),
		(
			"propose_file_payments",
			json!({"entityId": "{entity}", "payeeId": "{payee}", "envelopeId": "{envelope}", "reason": "Food"}),
		),
		("file_payments", json!({"entityId": "{entity}", "payeeId": "{payee}", "envelopeId": "{envelope}"})),
		("get_transaction", json!({"transactionId": "{transaction}"})),
		("list_goals", json!({"entityId": "{entity}"})),
		("list_recurring", json!({"entityId": "{entity}"})),
		("list_proposals", json!({"entityId": "{entity}"})),
		("dismiss_proposal", json!({"proposalId": "{proposal2}"})),
		("apply_proposal", json!({"proposalId": "{proposal}"})),
		(
			"create_transaction",
			json!({"accountId": "{account}", "date": "{today}", "amountMinor": -500, "envelopeId": "{envelope}"}),
		),
		("update_transaction", json!({"transactionId": "{transaction}", "memo": "Changed"})),
		("delete_transaction", json!({"transactionId": "{transaction}"})),
		("set_transaction_status", json!({"transactionIds": ["{transaction}"], "status": "cleared"})),
		(
			"create_transfer",
			json!({"fromAccountId": "{account}", "toAccountId": "{account2}", "date": "{today}", "amountMinor": 100}),
		),
		(
			"create_account",
			json!({"entityId": "{entity}", "name": "Another", "kind": "checking", "currencyCode": "GBP"}),
		),
		("update_account", json!({"accountId": "{account}", "name": "Renamed"})),
		("close_account", json!({"accountId": "{account2}"})),
		("reopen_account", json!({"accountId": "{account2}"})),
		("set_account_valuation", json!({"accountId": "{account2}", "date": "{today}", "valueMinor": 1000})),
		("create_category", json!({"entityId": "{entity}", "name": "More"})),
		("create_envelope", json!({"entityId": "{entity}", "categoryId": "{category}", "name": "More"})),
		("update_envelope", json!({"envelopeId": "{envelope}", "name": "Renamed"})),
		("delete_envelope", json!({"envelopeId": "{envelope2}", "reassignToEnvelopeId": "{envelope}"})),
		(
			"assign_money",
			json!({"entityId": "{entity}", "month": "{month}", "allocations": [{"envelopeId": "{envelope}", "assignedMinor": 1000}]}),
		),
		(
			"move_money",
			json!({"entityId": "{entity}", "month": "{month}", "fromEnvelopeId": "{envelope}", "toEnvelopeId": "{envelope2}", "amountMinor": 1}),
		),
		("set_envelope_goal", json!({"envelopeId": "{envelope}", "kind": "monthlyFunding", "amountMinor": 1000})),
		("delete_envelope_goal", json!({"goalId": "{goal}"})),
		(
			"create_recurring",
			json!({"accountId": "{account}", "description": "Paper", "amountMinor": -100, "frequency": "weekly", "nextDate": "{later}"}),
		),
		("delete_recurring", json!({"recurringId": "{recurring}"})),
		("set_transaction_tax_category", json!({"transactionLineId": "{line}"})),
		("set_envelope_tax_category", json!({"envelopeId": "{envelope}"})),
		("list_purchase_decisions", json!({"entityId": "{entity}"})),
		("compare_purchase", json!({"entityId": "{entity}", "decision": decision.clone()})),
		("save_purchase_decision", json!({"entityId": "{entity}", "decision": decision})),
		("project_baseline", json!({"entityId": "{entity}"})),
		("forecast_project", json!({"entityId": "{entity}", "plan": plan.clone()})),
		("save_project", json!({"entityId": "{entity}", "plan": plan})),
		("show_view", json!({"entityId": "{entity}", "title": "View", "document": "# Budget"})),
		(
			"forecast_what_if",
			json!({"entityId": "{entity}", "scenarios": [{"label": "Win", "events": [{"label": "Prize", "kind": "oneOff", "amountMinor": 1000}]}]}),
		),
		("list_widgets", json!({"entityId": "{entity}"})),
		("create_widget", json!({"entityId": "{entity}", "widget": widget.clone()})),
		("update_widget", json!({"widgetId": "{widget}", "revision": 1, "widget": widget})),
		("review_spending_cuts", json!({"entityId": "{entity}"})),
		("propose_set_spending_cut_target", json!({"entityId": "{entity}", "monthlyTargetMinor": 5000})),
		("set_spending_cut_target", json!({"entityId": "{entity}", "monthlyTargetMinor": 5000})),
	];
	entries.into_iter().collect()
}

/// Tools that name no budget: they are checked only for what they show.
const UNSCOPED_TOOLS: [&str; 2] = ["list_entities", "get_house_price_trend"];

/// Tools that change or remove a fixture: run last on the reachable budget.
const LAST_TOOLS: [&str; 8] = [
	"apply_proposal",
	"dismiss_proposal",
	"delete_envelope_goal",
	"delete_recurring",
	"delete_transaction",
	"delete_envelope",
	"close_account",
	"reopen_account",
];

#[test]
fn every_tool_refuses_a_budget_outside_the_connection() {
	big_stack(every_tool_refuses_body);
}

async fn every_tool_refuses_body() {
	let world = World::new().await;
	let (_, every, _) = world.connect("Fixtures", "write", None).await;
	let home = fixtures(&world, &every, world.home, "Aplain").await;
	let company = fixtures(&world, &every, world.company, "Bsecret").await;
	let (_, limited, _) = world.connect("Limited", "write", Some(vec![world.home])).await;

	let catalog: Value = serde_json::from_str(include_str!("../../mcp/catalog.json")).unwrap();
	let tools: Vec<String> = catalog["tools"]
		.as_array()
		.unwrap()
		.iter()
		.map(|tool| tool["name"].as_str().unwrap().to_owned())
		.collect();
	let arguments = tool_arguments();
	let untested: Vec<&String> = tools.iter().filter(|name| !arguments.contains_key(name.as_str())).collect();
	assert!(untested.is_empty(), "add reach arguments for {untested:?}");

	// On the budget outside the connection every tool is refused, shows
	// nothing of it and writes nothing.
	let company_id = world.company.to_string();
	let mut refusals = std::collections::BTreeMap::new();
	let mut problems = Vec::new();
	for name in &tools {
		let before = world.budget_rows().await;
		let args = fill(&arguments[name.as_str()], &company);
		let (result, text) = world.outcome(&limited, name, args).await;
		if text.contains("Bsecret") {
			problems.push(format!("{name} showed the other budget: {text}"));
		}
		if UNSCOPED_TOOLS.contains(&name.as_str()) {
			if text.contains(&company_id) {
				problems.push(format!("{name} showed the other budget: {text}"));
			}
		} else {
			match result {
				Err(message) => {
					refusals.insert(name.clone(), message);
				}
				Ok(_) => problems.push(format!("{name} reached the other budget: {text}")),
			}
		}
		if world.budget_rows().await != before {
			problems.push(format!("{name} wrote to a budget"));
		}
	}

	// The same calls on the connection's own budget are not refused for the
	// same reason, so the refusals above are the budget's.
	let (first, last): (Vec<&String>, Vec<&String>) =
		tools.iter().partition(|name| !LAST_TOOLS.contains(&name.as_str()));
	let last_ordered = LAST_TOOLS.iter().filter_map(|name| last.iter().find(|t| t.as_str() == *name).copied());
	for name in first.into_iter().chain(last_ordered) {
		let Some(refusal) = refusals.get(name) else { continue };
		let args = fill(&arguments[name.as_str()], &home);
		let (result, text) = world.outcome(&limited, name, args).await;
		if let Err(message) = result
			&& &message == refusal
		{
			problems.push(format!("{name} is refused on its own budget too: {text}"));
		}
	}
	assert!(problems.is_empty(), "{}", problems.join("\n\n"));
}

/// The amounts under `value` that are not also written to be read.
fn bare_amounts(value: &Value, path: &str, found: &mut Vec<String>) {
	match value {
		Value::Array(items) => items.iter().for_each(|item| bare_amounts(item, path, found)),
		Value::Object(fields) => {
			for (key, value) in fields {
				let path = format!("{path}.{key}");
				let Some(name) = key.strip_suffix("Minor") else {
					bare_amounts(value, &path, found);
					continue;
				};
				let amounts = value.is_i64() || value.as_array().is_some_and(|items| !items.is_empty());
				if amounts && fields.get(&format!("{name}Display")).is_none_or(Value::is_null) {
					found.push(path);
				}
			}
		}
		_ => {}
	}
}

#[test]
fn every_tool_writes_its_amounts_to_be_read() {
	big_stack(every_tool_writes_its_amounts_to_be_read_body);
}

/// A model that is given only minor units sometimes reads them as ten or a
/// hundred times too much or too little.
async fn every_tool_writes_its_amounts_to_be_read_body() {
	let world = World::new().await;
	let (_, token, _) = world.connect("Reader", "write", None).await;
	let home = fixtures(&world, &token, world.home, "Aplain").await;
	let profile = json!({"entityId": world.home.to_string(), "jurisdiction": "GB", "entityKind": "individual", "profileJson": json!({"entityKind": "individual"}).to_string()});
	let (status, saved) = world.rpc("/tax/saveProfile", profile).await;
	assert_eq!(status, StatusCode::OK, "{saved}");
	let arguments = tool_arguments();
	let mut problems = Vec::new();
	let mut answered = 0;
	let (mut minor_only, mut both) = (0, 0);
	let mut sizes = Vec::new();
	let last = LAST_TOOLS.iter().copied();
	for name in arguments.keys().copied().filter(|name| !LAST_TOOLS.contains(name)).chain(last) {
		let (result, _) = world.outcome(&token, name, fill(&arguments[name], &home)).await;
		// The house price tool needs the internet, and "office" is no tax code.
		let Ok(mut answer) = result else { continue };
		answered += 1;
		// A view is drawn from its own data and says money its own way.
		answer.as_object_mut().unwrap().remove("view");
		let mut found = Vec::new();
		bare_amounts(&answer, name, &mut found);
		problems.extend(found);
		let with = answer.to_string().len();
		crate::api::guide::views::drop_written_amounts(&mut answer);
		let without = answer.to_string().len();
		both += with;
		minor_only += without;
		sizes.push(format!("{name}: {without} to {with}"));
	}
	assert!(answered > 50, "only {answered} tools answered");
	assert!(problems.is_empty(), "no readable amount beside:\n{}", problems.join("\n"));
	// The model pays for every character of an answer.
	let grown = (both - minor_only) * 100 / minor_only;
	let report = format!("{minor_only} to {both} characters, {grown}% more:\n{}", sizes.join("\n"));
	eprintln!("{report}");
	assert!(grown < 40, "readable amounts add too much: {report}");
}

#[test]
fn a_changed_plan_can_be_sent_back_with_its_readable_amounts() {
	big_stack(a_changed_plan_can_be_sent_back_with_its_readable_amounts_body);
}

async fn a_changed_plan_can_be_sent_back_with_its_readable_amounts_body() {
	let world = World::new().await;
	let (_, token, _) = world.connect("Planner", "write", None).await;
	let home = fixtures(&world, &token, world.home, "Aplain").await;
	let arguments = tool_arguments();
	for (name, key) in [("save_project", "plan"), ("save_purchase_decision", "decision")] {
		let (result, text) = world.outcome(&token, name, fill(&arguments[name], &home)).await;
		let saved = result.unwrap_or_else(|_| panic!("{name}: {text}"));
		assert!(saved[key].to_string().contains("Display"), "{saved}");
		let args = json!({"entityId": world.home.to_string(), key: saved[key]});
		let (result, text) = world.outcome(&token, name, args).await;
		assert!(result.is_ok(), "{name}: {text}");
	}
}

#[test]
fn lowering_an_apps_access_ends_its_earlier_tokens() {
	big_stack(lowering_body);
}

async fn lowering_body() {
	let world = World::new().await;
	let (client_id, access, refresh) = world.connect("Lowered", "write", None).await;
	let client = [("client_id", client_id.as_str())];
	let category = json!({"entityId": world.home.to_string(), "name": "Groceries"});
	let (result, text) = world.outcome(&access, "create_category", category.clone()).await;
	assert!(result.is_ok(), "{text}");

	let handle = world.connect_link(&client_id, CLAUDE_CALLBACK, &[]).await;
	let code = world.approve(&handle, "read", None).await;
	let (status, body) = world.tool(&access, "list_entities", json!({})).await;
	assert!(refused(status, &body), "{body}");
	let (status, _) = world.refresh(&client, &refresh).await;
	assert_eq!(status, StatusCode::BAD_REQUEST);

	let tokens = world.exchange(&client, CLAUDE_CALLBACK, &code).await;
	let access = tokens["access_token"].as_str().unwrap().to_owned();
	let (result, text) = world.outcome(&access, "create_category", category).await;
	assert!(result.is_err(), "{text}");
	assert_eq!(world.listed(&access).await.len(), 2);
	let (_, listed) = world.rpc("/agentOAuth/listConnections", json!({})).await;
	let connection = listed
		.as_array()
		.unwrap()
		.iter()
		.find(|c| c["id"] == client_id.as_str())
		.unwrap()
		.clone();
	assert_eq!(connection["accessLevel"], "read");
	assert_eq!(connection["entityIds"], Value::Null);

	// Raising it again keeps the earlier tokens.
	let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();
	let handle = world.connect_link(&client_id, CLAUDE_CALLBACK, &[]).await;
	world.approve(&handle, "write", None).await;
	let (status, body) = world.refresh(&client, &refresh).await;
	assert_eq!(status, StatusCode::OK, "{body}");
}

#[test]
fn a_connection_without_a_budget_choice_reaches_nothing() {
	big_stack(no_choice_body);
}

async fn no_choice_body() {
	let world = World::new().await;
	let (client_id, access, _) = world.connect("Unchosen", "read", None).await;
	assert_eq!(world.listed(&access).await.len(), 2);
	openbudget_db::AgentConnectionBudget::query()
		.filter(|b| b.client_id.eq(client_id.clone()))
		.delete(&world.state.db)
		.await
		.unwrap();
	let (status, body) = world.tool(&access, "list_entities", json!({})).await;
	assert!(refused(status, &body), "{body}");
}

#[test]
fn ending_every_session_ends_every_outside_access() {
	big_stack(ending_every_session_body);
}

async fn ending_every_session_body() {
	for way in ["signOutEverywhere", "passwordReset"] {
		let world = World::new().await;
		let (client_id, access, refresh) = world.connect("App", "read", None).await;
		let client = [("client_id", client_id.as_str())];
		let (status, created) = world
			.rpc("/agentToken/createAccessTokenWithLevel", json!({"name": "cli", "accessLevel": "read"}))
			.await;
		assert_eq!(status, StatusCode::OK, "{created}");
		let pat = created["token"].as_str().unwrap().to_owned();

		// Signing one device out ends nothing else.
		let (status, signed_in) = world
			.json(
				"/emailIdp/login",
				json!({"email": "owner@example.com", "password": "Example-password-ForTests-47!"}),
			)
			.await;
		assert_eq!(status, StatusCode::OK, "{signed_in}");
		let device = signed_in["token"].as_str().unwrap().to_owned();
		let (status, _) = world.rpc_as(&device, "/auth/signOut", json!({})).await;
		assert_eq!(status, StatusCode::OK);
		assert_eq!(world.listed(&access).await.len(), 2, "{way}");
		assert_eq!(world.listed(&pat).await.len(), 2, "{way}");

		if way == "signOutEverywhere" {
			let (status, body) = world.rpc("/auth/signOutEverywhere", json!({})).await;
			assert_eq!(status, StatusCode::OK, "{body}");
		} else {
			let id = crate::api::auth::email_codes::store(&world.state, "reset", "owner@example.com", "123456")
				.await
				.unwrap();
			let crate::api::auth::email_codes::Checked::Matched(token) =
				crate::api::auth::email_codes::check(&world.state, id, "reset", "123456").await.unwrap()
			else {
				panic!("the code matches");
			};
			let (status, body) = world
				.json(
					"/emailIdp/finishPasswordReset",
					json!({"finishPasswordResetToken": token, "newPassword": "Another-password-ForTests-48!"}),
				)
				.await;
			assert_eq!(status, StatusCode::OK, "{body}");
		}
		for token in [&access, &pat] {
			let (status, body) = world.tool(token, "list_entities", json!({})).await;
			assert!(refused(status, &body), "{way}: {body}");
		}
		let (status, _) = world.refresh(&client, &refresh).await;
		assert_eq!(status, StatusCode::BAD_REQUEST, "{way}");
		assert!(
			openbudget_db::AgentConnectionBudget::query()
				.count(&world.state.db)
				.await
				.unwrap() == 0,
			"{way}"
		);
	}
}

#[test]
fn a_personal_access_token_stops_with_its_account() {
	big_stack(a_personal_access_token_stops_body);
}

async fn a_personal_access_token_stops_body() {
	use openbudget_db::Connection as _;
	let world = World::new().await;
	let (_, created) = world
		.rpc("/agentToken/createAccessTokenWithLevel", json!({"name": "cli", "accessLevel": "read"}))
		.await;
	let pat = created["token"].as_str().unwrap().to_owned();
	assert_eq!(world.listed(&pat).await.len(), 2);
	world
		.state
		.db
		.execute(openbudget_db::Statement::new(
			"UPDATE auth_accounts SET disabled_at = $1 WHERE id = $2",
			vec![
				openbudget_db::Value::Timestamp(chrono::Utc::now()),
				openbudget_db::Value::Uuid(world.owner.uuid()),
			],
		))
		.await
		.unwrap();
	let (status, body) = world.tool(&pat, "list_entities", json!({})).await;
	assert!(refused(status, &body), "{body}");
}

#[test]
fn the_shared_checks_refuse_a_budget_outside_the_reach() {
	big_stack(shared_checks_body);
}

async fn shared_checks_body() {
	use crate::api::budget::create_household_account;
	use crate::api::budget::household_call;
	use crate::api::state::Reach;
	use crate::api::state::RoleLevel;
	use crate::api::state::as_connection;

	let world = World::new().await;
	let state = &world.state;
	let owner = world.owner;
	let account = |entity: Id<Entity>| {
		json!({"entityId": entity.to_string(), "name": "Current", "kind": "checking", "currencyCode": "GBP"})
	};
	let category = |entity: Id<Entity>| json!({"entityId": entity.to_string(), "name": "Bills"});
	let reach = Reach::Only(std::sync::Arc::new(vec![world.home]));
	as_connection(reach, async {
		assert!(state.require_entity(owner, world.home, RoleLevel::Viewer).await.is_ok());
		assert!(state.require_entity(owner, world.company, RoleLevel::Viewer).await.is_err());
		assert!(household_call(state, owner, "category", "create", &category(world.home)).await.is_ok());
		assert!(household_call(state, owner, "category", "create", &category(world.company)).await.is_err());
		assert!(create_household_account(state, owner, &account(world.home)).await.is_ok());
		assert!(create_household_account(state, owner, &account(world.company)).await.is_err());
	})
	.await;
	// The person's own requests are limited only by their roles.
	assert!(create_household_account(state, owner, &account(world.company)).await.is_ok());
	let accounts = openbudget_db::Account::query()
		.filter(|a| a.entity_id.eq(world.company))
		.count(&state.db)
		.await
		.unwrap();
	assert_eq!(accounts, 1);
}

// Last use and credit --------------------------------------------------------

impl World {
	/// The connection `id` as the person's list shows it.
	async fn connection(&self, id: &str) -> Value {
		let (status, listed) = self.rpc("/agentOAuth/listConnections", json!({})).await;
		assert_eq!(status, StatusCode::OK, "{listed}");
		listed
			.as_array()
			.unwrap()
			.iter()
			.find(|c| c["id"] == id)
			.unwrap_or_else(|| panic!("{id} is not listed: {listed}"))
			.clone()
	}

	/// Moves the recorded last use of `client_id` back by `minutes`.
	async fn age_last_use(&self, client_id: &str, minutes: i64) {
		let changed = openbudget_db::AgentConnectionBudget::update()
			.filter(|b| b.client_id.eq(client_id.to_owned()))
			.set(|b| b.last_used_at, Some(chrono::Utc::now() - chrono::Duration::minutes(minutes)))
			.run(&self.state.db)
			.await
			.unwrap();
		assert_eq!(changed, 1);
	}

	/// The proposals the person sees for the home budget.
	async fn proposals(&self) -> Vec<Value> {
		let (status, listed) = self
			.rpc(
				"/agent/listProposals",
				json!({"entityId": self.home.to_string(), "pendingOnly": true}),
			)
			.await;
		assert_eq!(status, StatusCode::OK, "{listed}");
		listed.as_array().unwrap().clone()
	}
}

#[test]
fn a_connection_shows_when_its_app_last_asked_for_something() {
	big_stack(last_use_body);
}

async fn last_use_body() {
	let world = World::new().await;
	let (client_id, _, refresh) = world.connect("Letters", "read", None).await;
	let client = [("client_id", client_id.as_str())];
	assert_eq!(world.connection(&client_id).await["lastUsedAt"], Value::Null);

	// Renewing its tokens, the handshake and listing the tools are not a use.
	let (status, rotated) = world.refresh(&client, &refresh).await;
	assert_eq!(status, StatusCode::OK, "{rotated}");
	let access = rotated["access_token"].as_str().unwrap().to_owned();
	let hello = json!({
		"protocolVersion": "2025-06-18",
		"capabilities": {},
		"clientInfo": {"name": "Letters", "version": "1"},
	});
	for (method, params) in [("initialize", hello), ("tools/list", json!({}))] {
		let (status, body) = world.mcp(&access, method, params).await;
		assert!(!refused(status, &body), "{method}: {body}");
	}
	assert_eq!(world.connection(&client_id).await["lastUsedAt"], Value::Null);

	// The first tool call is, and calls within a minute keep its time.
	world.listed(&access).await;
	let first = world.connection(&client_id).await["lastUsedAt"].clone();
	assert!(first.is_string(), "{first}");
	world.listed(&access).await;
	assert_eq!(world.connection(&client_id).await["lastUsedAt"], first);

	// Later calls move it on, and so does reading a prompt.
	for method in ["tools/call", "prompts/get"] {
		world.age_last_use(&client_id, 2).await;
		let (name, args) = match method {
			"tools/call" => ("list_entities", json!({})),
			_ => ("money_guide", json!({})),
		};
		let (status, body) = world
			.mcp(&access, method, json!({"name": name, "arguments": args}))
			.await;
		assert!(!refused(status, &body), "{method}: {body}");
		let used = world.connection(&client_id).await["lastUsedAt"].clone();
		let used = chrono::DateTime::parse_from_rfc3339(used.as_str().unwrap()).unwrap();
		let ago = chrono::Utc::now() - used.with_timezone(&chrono::Utc);
		assert!(ago < chrono::Duration::minutes(1), "{method}: {ago}");
	}

	// One app's calls do not mark another.
	let (other, _, _) = world.connect("Quiet", "read", None).await;
	world.age_last_use(&client_id, 2).await;
	world.listed(&access).await;
	assert_eq!(world.connection(&other).await["lastUsedAt"], Value::Null);

	// Connected again after the person disconnected it, it starts afresh.
	let (status, _) = world
		.rpc("/agentOAuth/disconnect", json!({"kind": "oauth", "id": client_id}))
		.await;
	assert_eq!(status, StatusCode::OK);
	let handle = world.connect_link(&client_id, CLAUDE_CALLBACK, &[]).await;
	world.approve(&handle, "read", None).await;
	assert_eq!(world.connection(&client_id).await["lastUsedAt"], Value::Null);
}

#[test]
fn a_suggestion_names_the_app_that_made_it() {
	big_stack(suggestion_credit_body);
}

async fn suggestion_credit_body() {
	let world = World::new().await;
	let home = world.home.to_string();

	// A connected app, by its client id and the name it registered with. The
	// fixtures suggest moving money twice.
	let (claude, access, _) = world.connect("Claude", "write", None).await;
	fixtures(&world, &access, world.home, "credit").await;
	let made = world.proposals().await;
	assert_eq!(made.len(), 2, "{made:?}");
	for proposal in &made {
		assert_eq!(proposal["connectionId"], claude.as_str(), "{proposal}");
		assert_eq!(proposal["appName"], "Claude", "{proposal}");
	}

	// An access token, by its id and the name the person gave it, whichever
	// tool made the suggestion.
	let (_, created) = world
		.rpc("/agentToken/createAccessTokenWithLevel", json!({"name": "My laptop", "accessLevel": "propose"}))
		.await;
	let token = created["token"].as_str().unwrap().to_owned();
	for (name, args) in [
		(
			"propose_remember_preference",
			json!({"entityId": home, "topic": "travel", "statement": "Trips matter", "importance": 3}),
		),
		(
			"propose_set_goal",
			json!({"entityId": home, "kind": "custom", "title": "Trip", "targetMinor": 100_000, "months": 12}),
		),
		("propose_set_spending_cut_target", json!({"entityId": home, "monthlyTargetMinor": 5000})),
	] {
		let (result, text) = world.outcome(&token, name, args).await;
		let id = result.unwrap_or_else(|message| panic!("{name}: {message} {text}"))["proposalId"].clone();
		let made = world.proposals().await;
		let proposal = made.iter().find(|p| p["id"] == id).unwrap();
		assert_eq!(proposal["appName"], "My laptop", "{name}");
		let connection = world.connection(proposal["connectionId"].as_str().unwrap()).await;
		assert_eq!(connection["kind"], "token", "{name}");
		assert_eq!(connection["name"], "My laptop", "{name}");
	}

	// An app chooses its own name, so the longest it may register is cut.
	let (_, access, _) = world.connect(&"n".repeat(100), "propose", None).await;
	let (result, text) = world
		.outcome(&access, "propose_set_spending_cut_target", json!({"entityId": home, "monthlyTargetMinor": 6000}))
		.await;
	let id = result.unwrap_or_else(|message| panic!("{message} {text}"))["proposalId"].clone();
	let made = world.proposals().await;
	let proposal = made.iter().find(|p| p["id"] == id).unwrap();
	assert_eq!(proposal["appName"], "n".repeat(80));

	// The in-app guide is not an outside app.
	let own = crate::api::guide::proposals::create(
		&world.state,
		world.owner,
		world.home,
		None,
		"setSpendingCutTarget",
		&json!({"monthlyTargetMinor": 7000}),
		"Its own",
		None,
	)
	.await
	.unwrap();
	assert_eq!((own.connection_id, own.app_name), (None, None));
}

#[test]
fn a_saved_view_names_the_app_that_made_it() {
	big_stack(view_label_body);
}

async fn view_label_body() {
	let world = World::new().await;
	let (_, access, _) = world.connect("Claude", "read", None).await;
	let (result, text) = world
		.outcome(
			&access,
			"show_view",
			json!({"entityId": world.home.to_string(), "title": "December", "document": "# December"}),
		)
		.await;
	let shown = result.unwrap_or_else(|message| panic!("{message} {text}"));
	let (status, view) = world.rpc("/agentView/get", json!({"viewId": shown["viewId"]})).await;
	assert_eq!(status, StatusCode::OK, "{view}");
	assert_eq!(view["appName"], "Claude", "{view}");

	// An app chooses its own name, so the longest it may register is cut.
	let (_, access, _) = world.connect(&"n".repeat(100), "read", None).await;
	let (result, text) = world
		.outcome(
			&access,
			"show_view",
			json!({"entityId": world.home.to_string(), "title": "December", "document": "# December"}),
		)
		.await;
	let shown = result.unwrap_or_else(|message| panic!("{message} {text}"));
	let (_, view) = world.rpc("/agentView/get", json!({"viewId": shown["viewId"]})).await;
	assert_eq!(view["appName"], "n".repeat(80), "{view}");
}
