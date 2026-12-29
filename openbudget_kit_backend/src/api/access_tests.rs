//! Saved views and membership freshness, on in-memory SQLite.

use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentView;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Id;
use openbudget_db::NewEntity;
use openbudget_db::NewEntityMember;
use serde_json::Value;
use serde_json::json;
use tower::ServiceExt;

use crate::api::agent::MAX_VIEWS_PER_USER;
use crate::api::agent::save_agent_view;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::as_cached_read;

pub(super) struct World {
	pub(super) state: BackendState,
	pub(super) owner: (String, Id<AuthAccount>),
	pub(super) member: (String, Id<AuthAccount>),
	pub(super) entity: Id<Entity>,
}

pub(super) async fn person(state: &BackendState, email: &str) -> (String, Id<AuthAccount>) {
	let registered = crate::api::auth::register_email_password(
		state,
		email,
		"Example-password-ForTests-47!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.unwrap();
	(
		registered.token,
		Id::from_uuid(uuid::Uuid::parse_str(&registered.auth_user_id).unwrap()),
	)
}

impl World {
	pub(super) async fn new() -> Self {
		let db = openbudget_db::open_in_memory().await.unwrap();
		let state =
			BackendState::new(db, "https://app.openbudget.test", b"synthetic-access-key", None).unwrap();
		Self::on(state).await
	}

	/// The same people and budget on a server set up some other way.
	pub(super) async fn on(state: BackendState) -> Self {
		let owner = person(&state, "owner@example.com").await;
		let member = person(&state, "member@example.com").await;
		let entity = NewEntity {
			owner_id: owner.1,
			name: "Shared".into(),
			kind: "company".into(),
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
		.id;
		NewEntityMember {
			entity_id: entity,
			user_id: member.1,
			role: "editor".into(),
			invited_by_id: None,
		}
		.insert(&state.db)
		.await
		.unwrap();
		Self {
			state,
			owner,
			member,
			entity,
		}
	}

	pub(super) async fn remove_member(&self) {
		let (member, entity) = (self.member.1, self.entity);
		EntityMember::query()
			.filter(|m| m.entity_id.eq(entity) & m.user_id.eq(member))
			.delete(&self.state.db)
			.await
			.unwrap();
	}

	pub(super) async fn call(&self, token: &str, path: &str, args: Value) -> (StatusCode, Value) {
		let response = crate::api::router::<()>(self.state.clone())
			.oneshot(
				Request::post(path)
					.header(header::AUTHORIZATION, format!("Bearer {token}"))
					.header(header::CONTENT_TYPE, "application/json")
					.body(Body::from(args.to_string()))
					.unwrap(),
			)
			.await
			.unwrap();
		let status = response.status();
		let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
		(status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
	}
}

/// Runs `body` on a thread with a 16 MiB stack: the unoptimised RPC
/// dispatcher needs more than a test thread's default.
pub(crate) fn big_stack<F, Fut>(body: F)
where
	F: FnOnce() -> Fut + Send,
	Fut: std::future::Future<Output = ()>,
{
	std::thread::scope(|scope| {
		std::thread::Builder::new()
			.stack_size(16 * 1024 * 1024)
			.spawn_scoped(scope, || {
				tokio::runtime::Builder::new_current_thread()
					.enable_all()
					.build()
					.unwrap()
					.block_on(body());
			})
			.unwrap()
			.join()
			.unwrap();
	});
}

// Membership -------------------------------------------------------------

#[test]
fn a_removed_member_cannot_write_even_while_a_read_is_cached() {
	big_stack(a_removed_member_cannot_write_even_while_a_read_is_cached_body);
}

async fn a_removed_member_cannot_write_even_while_a_read_is_cached_body() {
	let world = World::new().await;
	let (member, entity) = (world.member.1, world.entity);
	as_cached_read(world.state.require_entity(member, entity, RoleLevel::Viewer))
		.await
		.unwrap();
	// Removed directly in the database, as another server would.
	world.remove_member().await;

	let (status, _) = world
		.call(
			&world.member.0,
			"/category/create",
			json!({"entityId": entity.to_string(), "name": "After removal"}),
		)
		.await;
	assert_eq!(status, StatusCode::FORBIDDEN);
	assert!(world.state.require_entity(member, entity, RoleLevel::Editor).await.is_err());
	assert!(world.state.require_entity(member, entity, RoleLevel::Viewer).await.is_err());
	// A read-only request may still be answered from the cache for a moment.
	assert!(
		as_cached_read(world.state.require_entity(member, entity, RoleLevel::Viewer))
			.await
			.is_ok()
	);
}

#[test]
fn a_demoted_member_loses_write_access_at_once() {
	big_stack(a_demoted_member_loses_write_access_at_once_body);
}

async fn a_demoted_member_loses_write_access_at_once_body() {
	let world = World::new().await;
	let (member, entity) = (world.member.1, world.entity);
	as_cached_read(world.state.require_entity(member, entity, RoleLevel::Viewer))
		.await
		.unwrap();
	let mut row = EntityMember::query()
		.filter(|m| m.entity_id.eq(entity) & m.user_id.eq(member))
		.first(&world.state.db)
		.await
		.unwrap()
		.unwrap();
	row.role = "viewer".into();
	row.save(&world.state.db).await.unwrap();
	let (status, _) = world
		.call(
			&world.member.0,
			"/category/create",
			json!({"entityId": entity.to_string(), "name": "After demotion"}),
		)
		.await;
	assert_eq!(status, StatusCode::FORBIDDEN);
	let (status, _) = world
		.call(&world.member.0, "/category/list", json!({"entityId": entity.to_string()}))
		.await;
	assert_eq!(status, StatusCode::OK);
}

#[test]
fn an_ai_app_loses_a_budget_as_soon_as_its_person_does() {
	big_stack(an_ai_app_loses_a_budget_as_soon_as_its_person_does_body);
}

async fn an_ai_app_loses_a_budget_as_soon_as_its_person_does_body() {
	let world = World::new().await;
	let (member, entity) = (world.member.1, world.entity);
	let created = world
		.call(
			&world.member.0,
			"/agentToken/create",
			json!({"name": "Claude", "canPropose": true, "canWrite": true}),
		)
		.await
		.1;
	let token = created["token"].as_str().unwrap().to_owned();
	let mcp = crate::mcp::Mcp::from_state(world.state.clone()).unwrap().router::<()>();
	let call = |name: &'static str| {
		let mcp = mcp.clone();
		let token = token.clone();
		async move {
			let request = Request::post("/mcp")
				.header(header::CONTENT_TYPE, "application/json")
				.header(header::ACCEPT, "application/json, text/event-stream")
				.header("mcp-protocol-version", "2025-06-18")
				.header(header::AUTHORIZATION, format!("Bearer {token}"))
				.body(Body::from(
					json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
						"name": name,
						"arguments": {"entityId": entity.to_string()}
					}})
					.to_string(),
				))
				.unwrap();
			let response = mcp.oneshot(request).await.unwrap();
			let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
			serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null)
		}
	};
	let before = call("list_accounts").await;
	assert!(before["error"].is_null() && before["result"]["isError"] != true, "{before}");
	as_cached_read(world.state.require_entity(member, entity, RoleLevel::Viewer))
		.await
		.unwrap();
	world.remove_member().await;
	let after = call("list_accounts").await;
	assert!(after["error"].is_object() || after["result"]["isError"] == true, "{after}");
}

#[test]
fn only_reads_may_use_the_cache() {
	for read in ["get", "getMonth", "list", "listAccounts", "search", "review", "summary", "report", "getReport"] {
		assert!(super::is_cached_read("budget", read), "{read}");
	}
	for (endpoint, read) in [("budget", "open"), ("report", "spending"), ("ledger", "trialBalance")] {
		assert!(super::is_cached_read(endpoint, read), "{endpoint}/{read}");
	}
	for other in [
		"create",
		"update",
		"getDownload",
		"getInboxDownload",
		"listen",
		"reviewed",
		"setTarget",
		"delete",
		"forecast",
		"getaway",
	] {
		assert!(!super::is_cached_read("budget", other), "{other}");
	}
}

// Saved views ------------------------------------------------------------

#[test]
fn views_check_title_document_and_data_size() {
	big_stack(views_check_title_document_and_data_size_body);
}

async fn views_check_title_document_and_data_size_body() {
	let world = World::new().await;
	let owner = world.owner.1;
	let save = |title: String, source: String, data: Value| {
		let state = world.state.clone();
		async move { save_agent_view(&state, owner, None, &title, &source, &data, None).await }
	};
	for title in ["   ".to_owned(), "t".repeat(121)] {
		let error = save(title, "# Doc".into(), json!({})).await.unwrap_err();
		assert_eq!(error.code, "ValidationException");
	}
	save("t".repeat(120), "# Doc".into(), json!({})).await.unwrap();
	assert_eq!(
		save("Title".into(), "  ".into(), json!({})).await.unwrap_err().code,
		"ValidationException"
	);
	assert_eq!(
		save("Title".into(), "x".repeat(32 * 1024 + 1), json!({})).await.unwrap_err().code,
		"ValidationException"
	);
	save("Title".into(), "x".repeat(32 * 1024), json!({})).await.unwrap();
	assert_eq!(
		save("Title".into(), "# Doc".into(), json!({"big": "x".repeat(256 * 1024)}))
			.await
			.unwrap_err()
			.code,
		"ValidationException"
	);
	let (id, url) = save("  Trimmed  ".into(), "# Doc".into(), json!({"a": 1})).await.unwrap();
	assert_eq!(url, format!("https://app.openbudget.test/views/{id}"));
	let view = AgentView::query().filter(|v| v.id.eq(id)).first(&world.state.db).await.unwrap().unwrap();
	assert_eq!(view.title, "Trimmed");
	let kept = view.expires_at - view.created_at;
	assert!((kept - Duration::days(90)).num_seconds().abs() < 5, "{kept}");
}

#[test]
fn a_view_is_filed_only_under_a_budget_its_owner_reads() {
	big_stack(a_view_is_filed_only_under_a_budget_its_owner_reads_body);
}

async fn a_view_is_filed_only_under_a_budget_its_owner_reads_body() {
	let world = World::new().await;
	let stranger = person(&world.state, "stranger@example.com").await;
	let error = save_agent_view(&world.state, stranger.1, Some(world.entity), "T", "# D", &json!({}), None)
		.await
		.unwrap_err();
	assert_eq!(error.code, "ForbiddenException");
}

#[test]
fn each_person_keeps_at_most_two_hundred_views() {
	big_stack(each_person_keeps_at_most_two_hundred_views_body);
}

async fn each_person_keeps_at_most_two_hundred_views_body() {
	let world = World::new().await;
	let owner = world.owner.1;
	let mut first = None;
	for index in 0..=MAX_VIEWS_PER_USER {
		let (id, _) = save_agent_view(&world.state, owner, None, &format!("View {index}"), "# D", &json!({}), None)
			.await
			.unwrap();
		first.get_or_insert(id);
	}
	let count = AgentView::query().filter(|v| v.user_id.eq(owner)).count(&world.state.db).await.unwrap();
	assert_eq!(count, MAX_VIEWS_PER_USER as u64);
	let first = first.unwrap();
	assert!(
		AgentView::query().filter(|v| v.id.eq(first)).first(&world.state.db).await.unwrap().is_none(),
		"the oldest view goes first"
	);
}

#[test]
fn a_view_is_not_found_once_expired_foreign_or_its_budget_is_lost() {
	big_stack(a_view_is_not_found_once_expired_foreign_or_its_budget_is_lost_body);
}

async fn a_view_is_not_found_once_expired_foreign_or_its_budget_is_lost_body() {
	let world = World::new().await;
	let (member, entity) = (world.member.1, world.entity);
	let (id, _) = save_agent_view(&world.state, member, Some(entity), "Mine", "# D", &json!({}), None)
		.await
		.unwrap();
	let get = |token: String| {
		let world = &world;
		async move { world.call(&token, "/agentView/get", json!({"viewId": id.to_string()})).await }
	};
	let (status, body) = get(world.member.0.clone()).await;
	assert_eq!(status, StatusCode::OK, "{body}");
	assert_eq!(body["title"], "Mine");

	let (status, body) = get(world.owner.0.clone()).await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	assert_eq!(body["code"], "NotFoundException");

	// Removed as the member RPCs do, which clears this server's cache.
	world.remove_member().await;
	world.state.invalidate_entity(entity);
	let (status, _) = get(world.member.0.clone()).await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	let (_, listed) = world.call(&world.member.0, "/agentView/list", json!({})).await;
	assert_eq!(listed, json!([]));

	let (unbound, _) = save_agent_view(&world.state, member, None, "Loose", "# D", &json!({}), None)
		.await
		.unwrap();
	AgentView::update()
		.filter(|v| v.id.eq(unbound))
		.set(|v| v.expires_at, Utc::now() - Duration::seconds(1))
		.run(&world.state.db)
		.await
		.unwrap();
	let (status, body) = world
		.call(&world.member.0, "/agentView/get", json!({"viewId": unbound.to_string()}))
		.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	assert_eq!(body["message"], "View not found");

	// Deleting is harmless twice and never touches someone else's view.
	let (status, _) = world
		.call(&world.owner.0, "/agentView/delete", json!({"viewId": id.to_string()}))
		.await;
	assert_eq!(status, StatusCode::OK);
	assert!(AgentView::query().filter(|v| v.id.eq(id)).first(&world.state.db).await.unwrap().is_some());
}

// Sessions and sign-in methods ------------------------------------------

#[test]
fn people_list_and_end_their_own_sessions() {
	big_stack(people_list_and_end_their_own_sessions_body);
}

async fn people_list_and_end_their_own_sessions_body() {
	let world = World::new().await;
	let info = leptoskit_auth::RequestInfo::default();
	// A second device for the owner.
	let leptoskit_auth::SignInStep::SignedIn(second) = world
		.state
		.auth
		.sign_in_with_password("owner@example.com", "Example-password-ForTests-47!", &info)
		.await
		.unwrap()
	else {
		panic!("password sign-in needs no second step here");
	};
	let second = second.token.expose().to_owned();
	let (status, devices) = world.call(&world.owner.0, "/auth/listSessions", json!({})).await;
	assert_eq!(status, StatusCode::OK, "{devices}");
	let devices = devices.as_array().unwrap().clone();
	assert_eq!(devices.len(), 2);
	assert_eq!(devices.iter().filter(|d| d["current"] == true).count(), 1);
	for device in &devices {
		assert!(device["id"].is_string());
		assert!(device.get("token_hash").is_none() && device.get("tokenHash").is_none());
	}
	let other = devices.iter().find(|d| d["current"] == false).unwrap()["id"].clone();

	// Someone else cannot end it, and the answer is "not found".
	let (status, _) = world
		.call(&world.member.0, "/auth/revokeSession", json!({"sessionId": other}))
		.await;
	assert_eq!(status, StatusCode::NOT_FOUND);
	let (status, _) = world.call(&second, "/category/list", json!({"entityId": world.entity.to_string()})).await;
	assert_eq!(status, StatusCode::OK);

	let (status, _) = world
		.call(&world.owner.0, "/auth/revokeSession", json!({"sessionId": other}))
		.await;
	assert_eq!(status, StatusCode::OK);
	let (status, _) = world.call(&second, "/agentToken/list", json!({})).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);

	// Signing out everywhere ends this session too, at once for writes.
	let (status, body) = world.call(&world.owner.0, "/auth/signOutEverywhere", json!({})).await;
	assert_eq!(status, StatusCode::OK);
	assert!(body["ended"].as_u64().unwrap() >= 1, "{body}");
	let (status, _) = world
		.call(
			&world.owner.0,
			"/category/create",
			json!({"entityId": world.entity.to_string(), "name": "After sign-out"}),
		)
		.await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[test]
fn has_account_answers_only_for_the_caller() {
	big_stack(has_account_answers_only_for_the_caller_body);
}

async fn has_account_answers_only_for_the_caller_body() {
	let world = World::new().await;
	let (status, body) = world.call(&world.owner.0, "/emailIdp/hasAccount", json!({})).await;
	assert_eq!((status, body), (StatusCode::OK, json!(true)));
	for provider in ["googleIdp", "appleIdp"] {
		let (status, body) = world
			.call(&world.owner.0, &format!("/{provider}/hasAccount"), json!({}))
			.await;
		assert_eq!((status, body), (StatusCode::OK, json!(false)), "{provider}");
	}
	// It takes no address, so it cannot be asked about anyone else's.
	let (status, _) = world.call("not-a-session", "/emailIdp/hasAccount", json!({"email": "owner@example.com"})).await;
	assert_eq!(status, StatusCode::UNAUTHORIZED);
}
