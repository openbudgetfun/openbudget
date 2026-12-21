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
		kind: "personal".into(),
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
		let request = Request::post(path)
			.header(header::AUTHORIZATION, format!("Bearer {}", self.session))
			.header(header::CONTENT_TYPE, "application/json")
			.body(Body::from(args.to_string()))
			.unwrap();
		let (status, _, body) = Self::send(&self.api, request).await;
		(status, body)
	}

	/// An MCP tool call with an AI app's access token.
	async fn tool(&self, token: &str, name: &str, args: Value) -> (StatusCode, Value) {
		let body = json!({
			"jsonrpc": "2.0",
			"id": 1,
			"method": "tools/call",
			"params": {"name": name, "arguments": args},
		});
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
