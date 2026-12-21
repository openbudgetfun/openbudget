//! Native LeptosKit Money Guide conversations, proposals (including
//! `setSpendingCutTarget`), MCP access tokens (`obk_`), OAuth connections,
//! saved agent views, and Private AI API endpoints.

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentAccessToken;
use openbudget_db::AgentConversation;
use openbudget_db::AgentProposal;
use openbudget_db::AgentView;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewAgentView;
use openbudget_db::Read as _;
use serde_json::Value;
use serde_json::json;

use crate::api::agent_oauth;
use crate::api::agent_oauth::Level;
use crate::api::agent_tokens;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;

fn s_opt<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
	v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

pub fn proposal_json(p: &AgentProposal) -> Value {
	json!({
		"id": p.id.to_string(),
		"userId": p.user_id.to_string(),
		"entityId": p.entity_id.to_string(),
		"conversationId": p.conversation_id.map(|id| id.to_string()),
		"kind": p.kind,
		"payloadJson": p.payload_json,
		"summary": p.summary,
		"status": p.status,
		"rulesVersion": p.rules_version,
		"createdAt": p.created_at.to_rfc3339(),
		"resolvedAt": p.resolved_at.map(|t| t.to_rfc3339()),
	})
}

pub fn agent_view_json(v: &AgentView) -> Value {
	json!({
		"id": v.id.to_string(),
		"userId": v.user_id.to_string(),
		"entityId": v.entity_id.map(|id| id.to_string()),
		"title": v.title,
		"source": v.source,
		"dataJson": v.data_json,
		"appName": v.app_name,
		"createdAt": v.created_at.to_rfc3339(),
		"expiresAt": v.expires_at.to_rfc3339(),
	})
}

/// How long a saved view is kept.
pub const VIEW_LIFETIME_DAYS: i64 = 90;
/// The most views one person keeps; the oldest go first.
pub const MAX_VIEWS_PER_USER: usize = 200;
/// The longest view title, in characters.
pub const MAX_VIEW_TITLE_CHARS: usize = 120;
/// The largest view document, in bytes.
pub const MAX_VIEW_SOURCE_BYTES: usize = 32 * 1024;
/// The largest view data, in bytes of JSON.
pub const MAX_VIEW_DATA_BYTES: usize = 256 * 1024;

/// Saves a rendered view in `agent_view` and returns `(view_id, url)`.
///
/// A view names an entity only when the caller may read it, so a view cannot
/// be filed under someone else's budget. Views are kept for 90 days and each
/// person keeps at most 200, oldest removed first.
pub async fn save_agent_view(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Option<Id<Entity>>,
	title: &str,
	source: &str,
	data: &Value,
	app_name: Option<&str>,
) -> Result<(Id<AgentView>, String), ApiError> {
	let title = title.trim();
	let title_chars = title.chars().count();
	if title_chars == 0 || title_chars > MAX_VIEW_TITLE_CHARS {
		return Err(ApiError::validation(format!(
			"title must be 1 to {MAX_VIEW_TITLE_CHARS} characters."
		)));
	}
	if source.trim().is_empty() || source.len() > MAX_VIEW_SOURCE_BYTES {
		return Err(ApiError::validation(format!(
			"document must be text of at most {MAX_VIEW_SOURCE_BYTES} bytes."
		)));
	}
	let data_json = serde_json::to_string(data).unwrap_or_else(|_| "{}".to_owned());
	if data_json.len() > MAX_VIEW_DATA_BYTES {
		return Err(ApiError::validation(format!(
			"data must be at most {MAX_VIEW_DATA_BYTES} bytes of JSON."
		)));
	}
	if let Some(eid) = entity_id {
		state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
	}
	let now = Utc::now();
	let new = NewAgentView {
		user_id,
		entity_id,
		title: title.to_owned(),
		source: source.to_owned(),
		data_json,
		app_name: app_name.map(str::to_owned),
		expires_at: now + Duration::days(VIEW_LIFETIME_DAYS),
	};
	let row = state
		.db
		.transaction(async |tx| {
			// The view names its budget without a foreign key. Holding the
			// budget's row (`FOR KEY SHARE`, which no book write waits on)
			// makes a view saved while the budget is deleted wait, then find
			// it gone, instead of outliving it.
			if let Some(eid) = entity_id {
				if tx.dialect() == openbudget_db::Dialect::Postgres {
					tx.fetch(openbudget_db::Statement {
						sql: r#"SELECT "id" FROM "entity" WHERE "id" = $1 FOR KEY SHARE"#.into(),
						args: vec![openbudget_db::Value::Uuid(eid.uuid())],
					})
					.await?;
				}
				if Entity::query().filter(|e| e.id.eq(eid)).count(tx).await? == 0 {
					return Err(ApiError::not_found("Budget not found."));
				}
			}
			Ok::<_, ApiError>(new.insert(tx).await?)
		})
		.await?;
	prune_agent_views(state, user_id, now).await?;
	let url = format!("{}/views/{}", state.public_origin, row.id);
	Ok((row.id, url))
}

/// Removes `user_id`'s expired views and any beyond the newest 200.
async fn prune_agent_views(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	now: chrono::DateTime<Utc>,
) -> Result<(), ApiError> {
	AgentView::query()
		.filter(|v| v.user_id.eq(user_id) & v.expires_at.lte(now))
		.delete(&state.db)
		.await?;
	let mut views = AgentView::query()
		.filter(|v| v.user_id.eq(user_id))
		.all(&state.db)
		.await?;
	if views.len() <= MAX_VIEWS_PER_USER {
		return Ok(());
	}
	views.sort_by(|a, b| {
		b.created_at
			.cmp(&a.created_at)
			.then_with(|| b.id.uuid().cmp(&a.id.uuid()))
	});
	let extra: Vec<_> = views.split_off(MAX_VIEWS_PER_USER).into_iter().map(|v| v.id).collect();
	AgentView::query()
		.filter(|v| v.id.in_list(extra.clone()))
		.delete(&state.db)
		.await?;
	Ok(())
}

/// Whether `user_id` may still read the budget `view` is filed under. A view
/// without a budget is always readable by its owner.
async fn view_entity_readable(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	view: &AgentView,
) -> Result<bool, ApiError> {
	let Some(eid) = view.entity_id else {
		return Ok(true);
	};
	match state.require_entity(user_id, eid, RoleLevel::Viewer).await {
		Ok(_) => Ok(true),
		Err(error) if error.code == "ForbiddenException" || error.code == "NotFoundException" => {
			Ok(false)
		}
		Err(error) => Err(error),
	}
}

/// `user_id`'s view `id` while it is kept and its budget is still theirs to
/// read; otherwise "not found", whatever the reason.
pub async fn open_agent_view(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	id: Id<AgentView>,
) -> Result<AgentView, ApiError> {
	let not_found = || ApiError::not_found("View not found");
	let view = AgentView::query()
		.filter(|v| v.id.eq(id) & v.user_id.eq(user_id))
		.first(&state.db)
		.await?
		.ok_or_else(not_found)?;
	if view.expires_at <= Utc::now() || !view_entity_readable(state, user_id, &view).await? {
		return Err(not_found());
	}
	Ok(view)
}

/// Creates a pending proposal row (used by both in-app chat and MCP `propose_*` tools).
/// Tax kinds record the rules version of the budget's pack for this tax year.
pub async fn create_proposal(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	conversation_id: Option<Id<AgentConversation>>,
	kind: &str,
	payload: &Value,
	summary: &str,
) -> Result<AgentProposal, ApiError> {
	let rules_version = match kind {
		"setTransactionTaxCategory" | "setEnvelopeTaxCategory" => {
			let (entity, _) = state.require_entity(user_id, entity_id, RoleLevel::Viewer).await?;
			super::guide::tools::tax_rules_version(&entity).ok()
		}
		_ => None,
	};
	super::guide::proposals::create(
		state,
		user_id,
		entity_id,
		conversation_id,
		kind,
		payload,
		summary,
		rules_version,
	)
	.await
}

/// Applies a pending proposal: the claim and its effect commit together, so
/// two concurrent applies cannot both move the money.
pub async fn apply_proposal_record(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	proposal: AgentProposal,
) -> Result<AgentProposal, ApiError> {
	super::guide::proposals::apply(state, user_id, proposal.id).await
}

/// Dispatches `agent/*`, `agentToken/*`, `agentOAuth/*`, `agentView/*`, `privateAi/*`.
pub async fn handle_agent_domain(
	state: &BackendState,
	endpoint: &str,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user_id = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;

	match (endpoint, method) {
		("agent", "usageHistory") => {
			let report = super::history::usage(state, user_id, &args).await?;
			Ok(encode_response(fmt, &report))
		}
		("agent", method) if super::guide::handles(method) => {
			let out = super::guide::dispatch(state, user_id, method, &args).await?;
			Ok(encode_response(fmt, &out))
		}
		("agentToken", "create" | "createAccessToken" | "createAccessTokenWithLevel") => {
			let name = args.get("name").and_then(Value::as_str).unwrap_or_default();
			let (can_propose, can_write) = if method == "createAccessTokenWithLevel" {
				match args.get("accessLevel").and_then(Value::as_str).and_then(Level::parse) {
					Some(Level::Write) => (true, true),
					Some(Level::Propose) => (true, false),
					Some(Level::Read) => (false, false),
					None => return Err(ApiError::validation("accessLevel must be read, propose or write.")),
				}
			} else {
				let can_write = args.get("canWrite").and_then(Value::as_bool).unwrap_or(false);
				let default_propose = method == "create";
				(
					args.get("canPropose")
						.and_then(Value::as_bool)
						.unwrap_or(default_propose),
					can_write,
				)
			};
			let created =
				agent_tokens::create(&state.db, user_id, name, can_propose, can_write).await?;
			let view = agent_tokens::view(&created.row);
			let mut out = view.clone();
			out["token"] = json!(created.token);
			out["view"] = view;
			Ok(encode_response(fmt, &out))
		}
		("agentToken", "list" | "listAccessTokens") => {
			let rows = agent_tokens::list(&state.db, user_id).await?;
			let out: Vec<Value> = rows.iter().map(agent_tokens::view).collect();
			Ok(encode_response(fmt, &out))
		}
		("agentToken", "revoke" | "revokeAccessToken") => {
			let raw = s_opt(&args, "tokenId").or_else(|| s_opt(&args, "id")).unwrap_or_default();
			let tid: Id<AgentAccessToken> = parse_id(raw, "id")?;
			let row = agent_tokens::revoke(&state.db, user_id, tid, Utc::now()).await?;
			Ok(encode_response(fmt, &agent_tokens::view(&row)))
		}
		("agentOAuth", "listConnections") => {
			let me = super::sessions::signed_in(state, headers).await?;
			let connections = Box::pin(agent_oauth::list_connections(state, &me)).await?;
			Ok(encode_response(fmt, &connections))
		}
		("agentOAuth", "disconnect") => {
			let id_raw = s_opt(&args, "id").unwrap_or_default();
			match s_opt(&args, "kind") {
				Some("token") => {
					let tid: Id<AgentAccessToken> = parse_id(id_raw, "id")?;
					agent_tokens::revoke(&state.db, user_id, tid, Utc::now()).await?;
				}
				Some("oauth") => {
					let me = super::sessions::signed_in(state, headers).await?;
					let info = crate::api::auth::request_info_from_headers(headers);
					Box::pin(agent_oauth::disconnect(state, &me, id_raw.trim(), &info)).await?;
				}
				_ => return Err(ApiError::validation("kind must be oauth or token.")),
			}
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		("agentOAuth", "describeRequest") => {
			let handle = s_opt(&args, "handle")
				.ok_or_else(|| ApiError::validation("handle is required."))?;
			let me = super::sessions::signed_in(state, headers).await?;
			let info = crate::api::auth::request_info_from_headers(headers);
			let view = Box::pin(agent_oauth::describe(state, &me, handle, &info)).await?;
			Ok(encode_response(fmt, &view))
		}
		("agentOAuth", "approveRequest") => {
			let handle = s_opt(&args, "handle")
				.ok_or_else(|| ApiError::validation("handle is required."))?;
			let level = s_opt(&args, "accessLevel")
				.and_then(Level::parse)
				.ok_or_else(|| ApiError::validation("accessLevel must be read, propose or write."))?;
			let budgets = match args.get("entityIds") {
				None | Some(Value::Null) => None,
				Some(Value::Array(items)) => Some(
					items
						.iter()
						.map(|item| parse_id(item.as_str().unwrap_or_default(), "entityIds"))
						.collect::<Result<Vec<Id<Entity>>, ApiError>>()?,
				),
				Some(_) => return Err(ApiError::validation("entityIds must be a list of budget ids.")),
			};
			let me = super::sessions::signed_in(state, headers).await?;
			let info = crate::api::auth::request_info_from_headers(headers);
			let redirect_url =
				Box::pin(agent_oauth::approve(state, &me, handle, level, budgets, &info)).await?;
			Ok(encode_response(fmt, &json!({ "redirectUrl": redirect_url })))
		}
		("agentOAuth", "denyRequest") => {
			let handle = s_opt(&args, "handle")
				.ok_or_else(|| ApiError::validation("handle is required."))?;
			let me = super::sessions::signed_in(state, headers).await?;
			let info = crate::api::auth::request_info_from_headers(headers);
			let redirect_url = Box::pin(agent_oauth::deny(state, &me, handle, &info)).await?;
			Ok(encode_response(fmt, &json!({ "redirectUrl": redirect_url })))
		}
		("agentView", "get") => {
			let vid: Id<AgentView> =
				parse_id(s_opt(&args, "viewId").unwrap_or_default(), "viewId")?;
			let view = open_agent_view(state, user_id, vid).await?;
			Ok(encode_response(fmt, &agent_view_json(&view)))
		}
		("agentView", "list") => {
			let mut views = AgentView::query()
				.filter(|v| v.user_id.eq(user_id) & v.expires_at.gt(Utc::now()))
				.all(&state.db)
				.await?;
			let mut readable = Vec::with_capacity(views.len());
			views.sort_by(|a, b| b.created_at.cmp(&a.created_at));
			for view in views {
				if view_entity_readable(state, user_id, &view).await? {
					readable.push(agent_view_json(&view));
				}
			}
			Ok(encode_response(fmt, &readable))
		}
		("agentView", "delete") => {
			let vid: Id<AgentView> =
				parse_id(s_opt(&args, "viewId").unwrap_or_default(), "viewId")?;
			AgentView::query()
				.filter(|v| v.id.eq(vid) & v.user_id.eq(user_id))
				.delete(&state.db)
				.await?;
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		("privateAi", method) => {
			let out = crate::private_ai::service::dispatch(state, user_id, method, &args).await?;
			Ok(encode_response(fmt, &out))
		}
		_ => Err(ApiError::not_found(format!(
			"Unknown {endpoint} method: {method}"
		))),
	}
}

#[cfg(test)]
mod tests {
	use axum::body::Body;
	use axum::body::to_bytes;
	use axum::http::Request;
	use axum::http::StatusCode;
	use axum::http::header;
	use serde_json::Value;
	use serde_json::json;
	use tower::ServiceExt;

	use crate::api::state::BackendState;

	async fn test_state() -> BackendState {
		let db = openbudget_db::open_in_memory().await.unwrap();
		BackendState::new(
			db,
			"https://app.openbudget.test",
			b"synthetic-signing-key-for-private-ai-test",
			None,
		)
		.unwrap()
	}

	#[tokio::test]
	async fn private_ai_status_and_set_enabled_fail_closed_as_unavailable() {
		// Without the enclave provider setting, the status says privacy mode
		// is unavailable and turning it on is refused.
		let state = test_state().await;
		let auth = crate::api::auth::register_email_password(
			&state,
			"private-ai@openbudget.test",
			"SyntheticPassphrase1!",
			&leptoskit_auth::RequestInfo::default(),
		)
		.await
		.unwrap();
		let app = crate::api::router::<()>(state);

		for (path, payload, expected) in [
			("/privateAi/status", json!({}), StatusCode::OK),
			("/privateAi/setEnabled", json!({ "enabled": true }), StatusCode::BAD_REQUEST),
			("/privateAi/status", json!({}), StatusCode::OK),
		] {
			let response = app
				.clone()
				.oneshot(
					Request::post(path)
						.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
						.header(header::CONTENT_TYPE, "application/json")
						.header(header::ACCEPT, "application/json")
						.body(Body::from(payload.to_string()))
						.unwrap(),
				)
				.await
				.unwrap();
			assert_eq!(response.status(), expected, "{path}");
			let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
			let body: Value = serde_json::from_slice(&bytes).unwrap();
			if expected != StatusCode::OK {
				assert_eq!(body["code"], json!("ValidationException"), "{path}");
				continue;
			}
			assert_eq!(body["available"], json!(false), "{path}");
			assert_eq!(body["entitled"], json!(false), "{path}");
			assert_eq!(body["enabled"], json!(false), "{path}");
			let parsed: openbudget_api::PrivateAiStatus = serde_json::from_value(body).unwrap();
			assert!(!parsed.available);
			assert!(!parsed.entitled);
			assert!(!parsed.enabled);
		}
	}

	#[tokio::test]
	async fn private_ai_status_and_set_enabled_require_authentication() {
		let state = test_state().await;
		let app = crate::api::router::<()>(state);

		for (path, payload) in [
			("/privateAi/status", json!({})),
			("/privateAi/setEnabled", json!({ "enabled": true })),
		] {
			let response = app
				.clone()
				.oneshot(
					Request::post(path)
						.header(header::CONTENT_TYPE, "application/json")
						.header(header::ACCEPT, "application/json")
						.body(Body::from(payload.to_string()))
						.unwrap(),
				)
				.await
				.unwrap();
			assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
		}
	}
}
