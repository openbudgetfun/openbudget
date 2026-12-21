//! Personal access tokens through the real RPC routes, ported from the
//! earlier server's `agent_token_endpoint_test`, plus revocation reaching an
//! open MCP connection.

use axum::Router;
use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use openbudget_db::AgentAccessToken;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;
use sha2::Digest;
use tower::ServiceExt;

use crate::api::state::BackendState;

struct Person {
	session: String,
	id: Id<leptoskit_auth::Account>,
}

struct World {
	state: BackendState,
	api: Router,
	person: Person,
}

async fn person(state: &BackendState, email: &str) -> Person {
	let registered = crate::api::auth::register_email_password(
		state,
		email,
		"Example-password-ForTests-47!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.unwrap();
	Person {
		session: registered.token,
		id: Id::from_uuid(uuid::Uuid::parse_str(&registered.auth_user_id).unwrap()),
	}
}

impl World {
	async fn new() -> Self {
		let db = openbudget_db::open_in_memory().await.unwrap();
		let state =
			BackendState::new(db, "https://app.openbudget.test", b"synthetic-token-key", None).unwrap();
		let person = person(&state, "token-owner@example.com").await;
		let api = crate::api::router(state.clone());
		Self { state, api, person }
	}

	async fn call(&self, token: Option<&str>, path: &str, args: Value) -> (StatusCode, Value) {
		let mut request = Request::post(path).header(header::CONTENT_TYPE, "application/json");
		if let Some(token) = token {
			request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
		}
		let response = self
			.api
			.clone()
			.oneshot(request.body(Body::from(args.to_string())).unwrap())
			.await
			.unwrap();
		let status = response.status();
		let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		(status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
	}

	async fn ok(&self, path: &str, args: Value) -> Value {
		let (status, body) = self.call(Some(&self.person.session), path, args).await;
		assert_eq!(status, StatusCode::OK, "{path}: {body}");
		body
	}

	async fn create(&self, name: &str, can_propose: bool) -> Value {
		self.ok(
			"/agentToken/createAccessToken",
			json!({"name": name, "canPropose": can_propose}),
		)
		.await
	}

	async fn stored(&self) -> Vec<AgentAccessToken> {
		let user = self.person.id;
		let mut rows = AgentAccessToken::query()
			.filter(|t| t.user_id.eq(user))
			.all(&self.state.db)
			.await
			.unwrap();
		rows.sort_by(|a, b| a.created_at.cmp(&b.created_at));
		rows
	}
}

#[test]
fn only_the_hash_is_stored_and_the_secret_is_returned_once() {
	crate::api::access_tests::big_stack(only_the_hash_is_stored_and_the_secret_is_returned_once_body);
}

async fn only_the_hash_is_stored_and_the_secret_is_returned_once_body() {
	let world = World::new().await;
	let created = world.create("  Claude Code  ", true).await;
	let token = created["token"].as_str().unwrap();
	assert!(token.starts_with("obk_"));
	assert_eq!(token.len(), 47);
	assert!(
		token[4..]
			.bytes()
			.all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
	);
	let view = &created["view"];
	assert_eq!(view["name"], "Claude Code");
	assert_eq!(view["canPropose"], true);
	assert_eq!(view["tokenPrefix"], &token[..12]);
	assert!(view["createdAt"].is_string());
	assert!(view["lastUsedAt"].is_null());
	assert!(view["revokedAt"].is_null());

	let rows = world.stored().await;
	assert_eq!(rows.len(), 1);
	let expected: String = sha2::Sha256::digest(token.as_bytes())
		.iter()
		.map(|byte| format!("{byte:02x}"))
		.collect();
	assert_eq!(rows[0].token_hash, expected);
	assert!(expected.len() == 64 && expected.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
	assert_ne!(rows[0].token_hash, token);
	assert_eq!(rows[0].token_prefix, &token[..12]);
	// Nothing listed afterwards carries the secret or its hash.
	let listed = world.ok("/agentToken/listAccessTokens", json!({})).await.to_string();
	assert!(!listed.contains(token));
	assert!(!listed.contains(&expected));
}

#[test]
fn two_tokens_are_different_secrets() {
	crate::api::access_tests::big_stack(two_tokens_are_different_secrets_body);
}

async fn two_tokens_are_different_secrets_body() {
	let world = World::new().await;
	let first = world.create("First", false).await;
	let second = world.create("Second", false).await;
	assert_ne!(first["token"], second["token"]);
	assert_ne!(first["view"]["id"], second["view"]["id"]);
	assert_eq!(first["view"]["canPropose"], false);
}

#[test]
fn a_blank_or_overlong_name_is_refused() {
	crate::api::access_tests::big_stack(a_blank_or_overlong_name_is_refused_body);
}

async fn a_blank_or_overlong_name_is_refused_body() {
	let world = World::new().await;
	for name in ["   ".to_owned(), "x".repeat(61)] {
		let (status, body) = world
			.call(
				Some(&world.person.session),
				"/agentToken/createAccessToken",
				json!({"name": name, "canPropose": true}),
			)
			.await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		assert_eq!(body["code"], "ValidationException", "{body}");
	}
	assert!(world.stored().await.is_empty());
	// Sixty characters is allowed.
	world.create(&"x".repeat(60), true).await;
}

#[test]
fn a_user_cannot_hold_more_than_ten_unrevoked_tokens() {
	crate::api::access_tests::big_stack(a_user_cannot_hold_more_than_ten_unrevoked_tokens_body);
}

async fn a_user_cannot_hold_more_than_ten_unrevoked_tokens_body() {
	let world = World::new().await;
	for index in 0..10 {
		world.create(&format!("Client {index}"), false).await;
	}
	let (status, body) = world
		.call(
			Some(&world.person.session),
			"/agentToken/create",
			json!({"name": "One too many"}),
		)
		.await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
	assert_eq!(body["code"], "ValidationException");
	assert_eq!(world.stored().await.len(), 10);

	let first = world.stored().await[0].id;
	world
		.ok("/agentToken/revokeAccessToken", json!({"id": first.to_string()}))
		.await;
	let replacement = world.create("Replacement", false).await;
	assert_eq!(replacement["view"]["name"], "Replacement");
}

#[test]
fn only_the_owner_sees_views_without_the_hash() {
	crate::api::access_tests::big_stack(only_the_owner_sees_views_without_the_hash_body);
}

async fn only_the_owner_sees_views_without_the_hash_body() {
	let world = World::new().await;
	let created = world.create("Codex", true).await;
	let other = person(&world.state, "someone-else@example.com").await;

	let views = world.ok("/agentToken/listAccessTokens", json!({})).await;
	let views = views.as_array().unwrap();
	assert_eq!(views.len(), 1);
	assert_eq!(views[0]["id"], created["view"]["id"]);
	assert_eq!(views[0]["tokenPrefix"], &created["token"].as_str().unwrap()[..12]);
	assert_eq!(views[0]["canPropose"], true);
	assert!(views[0]["lastUsedAt"].is_null());
	assert!(views[0]["revokedAt"].is_null());
	assert!(views[0].get("tokenHash").is_none());
	assert!(views[0].get("token").is_none());

	let (status, theirs) = world
		.call(Some(&other.session), "/agentToken/listAccessTokens", json!({}))
		.await;
	assert_eq!(status, StatusCode::OK);
	assert_eq!(theirs, json!([]));
}

#[test]
fn revoking_marks_it_revoked_and_again_is_harmless() {
	crate::api::access_tests::big_stack(revoking_marks_it_revoked_and_again_is_harmless_body);
}

async fn revoking_marks_it_revoked_and_again_is_harmless_body() {
	let world = World::new().await;
	let created = world.create("Claude Code", true).await;
	let id = created["view"]["id"].clone();
	let revoked = world.ok("/agentToken/revokeAccessToken", json!({"id": id})).await;
	assert!(revoked["revokedAt"].is_string());
	let again = world.ok("/agentToken/revokeAccessToken", json!({"id": id})).await;
	assert_eq!(again["revokedAt"], revoked["revokedAt"]);
	assert!(world.stored().await[0].revoked_at.is_some());
}

#[test]
fn another_user_cannot_revoke_it() {
	crate::api::access_tests::big_stack(another_user_cannot_revoke_it_body);
}

async fn another_user_cannot_revoke_it_body() {
	let world = World::new().await;
	let created = world.create("Claude Code", true).await;
	let other = person(&world.state, "intruder@example.com").await;
	let (status, body) = world
		.call(
			Some(&other.session),
			"/agentToken/revokeAccessToken",
			json!({"id": created["view"]["id"]}),
		)
		.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	assert_eq!(body["code"], "NotFoundException");
	// A missing token is answered the same way.
	let (status, _) = world
		.call(
			Some(&world.person.session),
			"/agentToken/revoke",
			json!({"tokenId": uuid::Uuid::new_v4().to_string()}),
		)
		.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	assert!(world.stored().await[0].revoked_at.is_none());
}

#[test]
fn every_method_rejects_a_caller_who_is_not_signed_in() {
	crate::api::access_tests::big_stack(every_method_rejects_a_caller_who_is_not_signed_in_body);
}

async fn every_method_rejects_a_caller_who_is_not_signed_in_body() {
	let world = World::new().await;
	for (path, args) in [
		("/agentToken/listAccessTokens", json!({})),
		("/agentToken/createAccessToken", json!({"name": "Anonymous", "canPropose": false})),
		(
			"/agentToken/revokeAccessToken",
			json!({"id": "01900000-0000-7000-8000-000000000000"}),
		),
	] {
		let (status, body) = world.call(None, path, args.clone()).await;
		assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
		assert_eq!(body["code"], "AuthenticationRequiredException");
		// An access token is not a session.
		let token = world.create("Not a session", false).await;
		let (status, _) = world.call(token["token"].as_str(), path, args).await;
		assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
	}
}

#[test]
fn levels_map_to_the_stored_flags() {
	crate::api::access_tests::big_stack(levels_map_to_the_stored_flags_body);
}

async fn levels_map_to_the_stored_flags_body() {
	let world = World::new().await;
	for (level, propose, write) in [("read", false, false), ("propose", true, false), ("write", true, true)] {
		let created = world
			.ok(
				"/agentToken/createAccessTokenWithLevel",
				json!({"name": level, "accessLevel": level}),
			)
			.await;
		assert_eq!(created["view"]["canPropose"], propose, "{level}");
		assert_eq!(created["view"]["canWrite"], write, "{level}");
	}
	let (status, _) = world
		.call(
			Some(&world.person.session),
			"/agentToken/createAccessTokenWithLevel",
			json!({"name": "Odd", "accessLevel": "admin"}),
		)
		.await;
	assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[test]
fn authenticating_records_last_use_at_most_once_a_minute() {
	crate::api::access_tests::big_stack(authenticating_records_last_use_at_most_once_a_minute_body);
}

async fn authenticating_records_last_use_at_most_once_a_minute_body() {
	let world = World::new().await;
	let created = world.create("Claude Code", true).await;
	let secret = created["token"].as_str().unwrap();
	let start = chrono::Utc::now();
	let first = super::authenticate(&world.state.db, secret, start).await.unwrap().unwrap();
	assert_eq!(first.last_used_at.map(|t| t.timestamp()), Some(start.timestamp()));
	let soon = start + chrono::Duration::seconds(30);
	super::authenticate(&world.state.db, secret, soon).await.unwrap().unwrap();
	assert_eq!(world.stored().await[0].last_used_at.map(|t| t.timestamp()), Some(start.timestamp()));
	let later = start + chrono::Duration::minutes(2);
	super::authenticate(&world.state.db, secret, later).await.unwrap().unwrap();
	assert_eq!(world.stored().await[0].last_used_at.map(|t| t.timestamp()), Some(later.timestamp()));

	assert!(super::authenticate(&world.state.db, "obk_wrong", start).await.unwrap().is_none());
	assert!(super::authenticate(&world.state.db, "not-a-token", start).await.unwrap().is_none());
	world.ok("/agentToken/revoke", json!({"tokenId": created["view"]["id"]})).await;
	assert!(super::authenticate(&world.state.db, secret, later).await.unwrap().is_none());
}

#[test]
fn revoking_stops_an_open_mcp_connection_on_its_next_request() {
	crate::api::access_tests::big_stack(revoking_stops_an_open_mcp_connection_on_its_next_request_body);
}

async fn revoking_stops_an_open_mcp_connection_on_its_next_request_body() {
	let world = World::new().await;
	let created = world.create("Claude Code", true).await;
	let token = created["token"].as_str().unwrap().to_owned();
	let mcp = crate::mcp::Mcp::from_state(world.state.clone()).unwrap().router();
	let list = |token: String| {
		let mcp = mcp.clone();
		async move {
			let request = Request::post("/mcp")
				.header(header::CONTENT_TYPE, "application/json")
				.header(header::ACCEPT, "application/json, text/event-stream")
				.header("mcp-protocol-version", "2025-06-18")
				.header(header::AUTHORIZATION, format!("Bearer {token}"))
				.body(Body::from(
					json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}).to_string(),
				))
				.unwrap();
			mcp.oneshot(request).await.unwrap().status()
		}
	};
	assert_eq!(list(token.clone()).await, StatusCode::OK);
	world
		.ok("/agentOAuth/disconnect", json!({"kind": "token", "id": created["view"]["id"]}))
		.await;
	assert_eq!(list(token.clone()).await, StatusCode::UNAUTHORIZED);
	// An app session is never an MCP credential.
	assert_eq!(list(world.person.session.clone()).await, StatusCode::UNAUTHORIZED);
}
