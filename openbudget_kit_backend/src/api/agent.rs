//! Native LeptosKit Money Guide conversations, proposals (including
//! `setSpendingCutTarget`), MCP access tokens (`obk_`), OAuth 2.1 connections
//! (`leptoskit_idp`), saved agent views, and Private AI API endpoints.

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_core::guidance::GUIDANCE_DISCLAIMER;
use openbudget_core::guidance::SPENDING_CUTS_EMAIL_PRIVACY_NOTE;
use openbudget_db::AgentAccessToken;
use openbudget_db::AgentConversation;
use openbudget_db::AgentMessage;
use openbudget_db::AgentProposal;
use openbudget_db::AgentView;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewAgentAccessToken;
use openbudget_db::NewAgentConversation;
use openbudget_db::NewAgentMessage;
use openbudget_db::NewAgentProposal;
use openbudget_db::NewAgentView;
use openbudget_db::NewLifeGoal;
use openbudget_db::NewLifePreference;
use openbudget_db::NewMonthlyAllocation;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::spending_cuts::set_target_for_entity;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::envelope_in;
use crate::api::state::parse_id;
use crate::api::state::transaction_line_with_header;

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

/// Saves a rendered view in `agent_view` and returns `(view_id, url)`.
///
/// A view names an entity only when the caller may read it, so a view cannot
/// be filed under someone else's budget.
pub async fn save_agent_view(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Option<Id<Entity>>,
	title: &str,
	source: &str,
	data: &Value,
	app_name: Option<&str>,
) -> Result<(Id<AgentView>, String), ApiError> {
	if let Some(eid) = entity_id {
		state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
	}
	let row = NewAgentView {
		user_id,
		entity_id,
		title: title.to_owned(),
		source: source.to_owned(),
		data_json: serde_json::to_string(data).unwrap_or_else(|_| "{}".to_owned()),
		app_name: app_name.map(str::to_owned),
		expires_at: Utc::now() + Duration::days(30),
	}
	.insert(&state.db)
	.await?;
	let url = format!("{}/views/{}", state.public_origin, row.id);
	Ok((row.id, url))
}

/// Creates a pending proposal row (used by both in-app chat and MCP `propose_*` tools).
pub async fn create_proposal(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	conversation_id: Option<Id<AgentConversation>>,
	kind: &str,
	payload: &Value,
	summary: &str,
) -> Result<AgentProposal, ApiError> {
	Ok(NewAgentProposal {
		user_id,
		entity_id,
		conversation_id,
		kind: kind.to_owned(),
		payload_json: serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_owned()),
		summary: summary.to_owned(),
		status: "pending".to_owned(),
		rules_version: Some("2026.1".to_owned()),
		resolved_at: None,
	}
	.insert(&state.db)
	.await?)
}

/// Applies a pending proposal's mutation cleanly against `openbudget_db`.
pub async fn apply_proposal_record(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	mut proposal: AgentProposal,
) -> Result<AgentProposal, ApiError> {
	if proposal.status != "pending" {
		return Err(ApiError::validation("Proposal is already resolved."));
	}
	// Tax coding is a books task; every other kind moves money or edits the
	// plan. This follows the services each kind went through in the earlier
	// server.
	let needed = match proposal.kind.as_str() {
		"setTransactionTaxCategory" | "setEnvelopeTaxCategory" => RoleLevel::Books,
		_ => RoleLevel::Editor,
	};
	let (entity, _) = state
		.require_entity(user_id, proposal.entity_id, needed)
		.await?;
	let payload: Value = serde_json::from_str(&proposal.payload_json)
		.map_err(|_| ApiError::validation("Proposal payload is invalid JSON."))?;

	match proposal.kind.as_str() {
		"moveMoney" => {
			let from_id: Id<Envelope> = parse_id(
				s_opt(&payload, "fromEnvelopeId").unwrap_or_default(),
				"fromEnvelopeId",
			)?;
			let to_id: Id<Envelope> = parse_id(
				s_opt(&payload, "toEnvelopeId").unwrap_or_default(),
				"toEnvelopeId",
			)?;
			let month = payload
				.get("month")
				.and_then(Value::as_i64)
				.ok_or_else(|| ApiError::validation("month is required"))? as i32;
			let amount = payload
				.get("amountMinor")
				.and_then(Value::as_i64)
				.ok_or_else(|| ApiError::validation("amountMinor is required"))?;
			for env_id in [from_id, to_id] {
				envelope_in(&state.db, proposal.entity_id, env_id).await?;
			}
			adjust_allocation(state, proposal.entity_id, from_id, month, -amount).await?;
			adjust_allocation(state, proposal.entity_id, to_id, month, amount).await?;
		}
		"setTransactionTaxCategory" => {
			let line_id: Id<TransactionLine> = parse_id(
				s_opt(&payload, "transactionLineId").unwrap_or_default(),
				"transactionLineId",
			)?;
			// The line must belong to the proposal's budget; one from another
			// budget answers as missing.
			let (_, header) = transaction_line_with_header(&state.db, line_id).await?;
			if header.entity_id != proposal.entity_id {
				return Err(ApiError::not_found("Transaction line not found."));
			}
			// The tax writer checks the code, takes the register's locks and
			// writes the audit, exactly as coding the line in the app does.
			let mut input = json!({
				"transactionLineId": line_id.to_string(),
				"businessUsePercent": payload.get("businessUsePercent").cloned().unwrap_or(Value::Null),
			});
			match s_opt(&payload, "code") {
				Some(code) => input["taxCategoryCode"] = json!(code),
				None => input["clearTaxCategoryCode"] = json!(true),
			}
			crate::api::tax::call(state, user_id, "setLineTax", &input).await?;
		}
		"setEnvelopeTaxCategory" => {
			let env_id: Id<Envelope> = parse_id(
				s_opt(&payload, "envelopeId").unwrap_or_default(),
				"envelopeId",
			)?;
			envelope_in(&state.db, proposal.entity_id, env_id).await?;
			crate::api::tax::call(
				state,
				user_id,
				"setEnvelopeTaxCategory",
				&json!({
					"envelopeId": env_id.to_string(),
					"code": payload.get("code").cloned().unwrap_or(Value::Null),
				}),
			)
			.await?;
		}
		"rememberPreference" => {
			let topic = s_opt(&payload, "topic").unwrap_or("spending").to_owned();
			let statement = s_opt(&payload, "statement")
				.unwrap_or(&proposal.summary)
				.to_owned();
			let importance = payload
				.get("importance")
				.and_then(Value::as_i64)
				.unwrap_or(50) as i32;
			NewLifePreference {
				entity_id: proposal.entity_id,
				topic,
				statement,
				importance,
				question_key: s_opt(&payload, "questionKey").map(str::to_owned),
			}
			.insert(&state.db)
			.await?;
		}
		"setGoal" => {
			let req = payload.get("request").unwrap_or(&payload);
			let kind = s_opt(req, "kind").unwrap_or("custom").to_owned();
			let title = s_opt(req, "title").unwrap_or(&proposal.summary).to_owned();
			let target_minor = req.get("targetMinor").and_then(Value::as_i64).unwrap_or(0);
			let months = req.get("months").and_then(Value::as_i64).unwrap_or(12) as i32;
			let target_date = Utc::now() + Duration::days(i64::from(months.max(1)) * 30);
			NewLifeGoal {
				entity_id: proposal.entity_id,
				envelope_id: None,
				kind,
				title,
				target_minor,
				currency_code: entity.base_currency_code.clone(),
				target_date,
				answers_json: req.to_string(),
				growth_bps: 0,
			}
			.insert(&state.db)
			.await?;
		}
		"setSpendingCutTarget" => {
			let monthly_target_minor = payload
				.get("monthlyTargetMinor")
				.and_then(Value::as_i64)
				.ok_or_else(|| ApiError::validation("monthlyTargetMinor is required."))?;
			let baseline_window_days = payload
				.get("baselineWindowDays")
				.and_then(Value::as_i64)
				.map(|v| v as i32);
			let reset_baseline = payload
				.get("resetBaseline")
				.and_then(Value::as_bool)
				.unwrap_or(false);
			let note = s_opt(&payload, "note").map(str::to_owned);
			let _ = set_target_for_entity(
				state,
				&entity,
				monthly_target_minor,
				baseline_window_days,
				reset_baseline,
				note,
			)
			.await?;
		}
		other => {
			return Err(ApiError::validation(format!(
				"Unsupported proposal kind: {other}"
			)));
		}
	}

	proposal.status = "applied".to_owned();
	proposal.resolved_at = Some(Utc::now());
	proposal.save(&state.db).await?;
	Ok(proposal)
}

async fn adjust_allocation(
	state: &BackendState,
	entity_id: Id<Entity>,
	envelope_id: Id<Envelope>,
	month: i32,
	delta: i64,
) -> Result<(), ApiError> {
	if let Some(mut existing) = MonthlyAllocation::query()
		.filter(|a| a.entity_id.eq(entity_id) & a.envelope_id.eq(envelope_id) & a.month.eq(month))
		.first(&state.db)
		.await?
	{
		existing.allocated_minor += delta;
		existing.save(&state.db).await?;
	} else {
		NewMonthlyAllocation {
			entity_id,
			envelope_id,
			month,
			allocated_minor: delta,
		}
		.insert(&state.db)
		.await?;
	}
	Ok(())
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
		("agent", "listConversations") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let mut rows = AgentConversation::query()
				.filter(|c| c.entity_id.eq(eid) & c.user_id.eq(user_id))
				.all(&state.db)
				.await?;
			rows.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
			let out: Vec<Value> = rows
				.into_iter()
				.map(|c| {
					json!({
						"id": c.id.to_string(),
						"userId": c.user_id.to_string(),
						"entityId": c.entity_id.to_string(),
						"title": c.title,
						"createdAt": c.created_at.to_rfc3339(),
						"updatedAt": c.updated_at.to_rfc3339(),
					})
				})
				.collect();
			Ok(encode_response(fmt, &out))
		}
		("agent", "getMessages") => {
			let cid: Id<AgentConversation> = parse_id(
				s_opt(&args, "conversationId").unwrap_or_default(),
				"conversationId",
			)?;
			let conv = AgentConversation::query()
				.filter(|c| c.id.eq(cid) & c.user_id.eq(user_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Conversation not found."))?;
			// A member removed from the budget no longer reads its guide history.
			state.require_entity(user_id, conv.entity_id, RoleLevel::Viewer).await?;
			let mut msgs = AgentMessage::query()
				.filter(|m| m.conversation_id.eq(conv.id))
				.all(&state.db)
				.await?;
			msgs.sort_by_key(|m| m.created_at);
			let out: Vec<Value> = msgs
				.into_iter()
				.map(|m| {
					json!({
						"id": m.id.to_string(),
						"conversationId": m.conversation_id.to_string(),
						"role": m.role,
						"content": m.content,
						"citationsJson": m.citations_json,
						"touchesTaxOrInvestment": m.touches_tax_or_investment,
						"createdAt": m.created_at.to_rfc3339(),
					})
				})
				.collect();
			Ok(encode_response(fmt, &out))
		}
		("agent", "chatComplete") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let text = s_opt(&args, "message").unwrap_or_default();
			let conv = if let Some(cid_raw) = s_opt(&args, "conversationId") {
				let cid: Id<AgentConversation> = parse_id(cid_raw, "conversationId")?;
				AgentConversation::query()
					.filter(|c| c.id.eq(cid) & c.user_id.eq(user_id) & c.entity_id.eq(eid))
					.first(&state.db)
					.await?
					.ok_or_else(|| ApiError::not_found("Conversation not found."))?
			} else {
				let title: String = text.chars().take(60).collect();
				NewAgentConversation {
					user_id,
					entity_id: eid,
					title: if title.is_empty() {
						"Money guide".to_owned()
					} else {
						title
					},
				}
				.insert(&state.db)
				.await?
			};
			NewAgentMessage {
				conversation_id: conv.id,
				role: "user".to_owned(),
				content: text.to_owned(),
				tool_calls_json: None,
				tool_call_id: None,
				citations_json: None,
				touches_tax_or_investment: false,
			}
			.insert(&state.db)
			.await?;
			let reply = format!(
				"OpenBudget's native LeptosKit backend is ready for {} ({}). You can also connect Claude, ChatGPT, or Gemini over MCP at {}/mcp to review spending cuts or cross-check email receipts.\n\n{}",
				entity.name, entity.base_currency_code, state.public_origin, GUIDANCE_DISCLAIMER
			);
			let assistant_msg = NewAgentMessage {
				conversation_id: conv.id,
				role: "assistant".to_owned(),
				content: reply.clone(),
				tool_calls_json: None,
				tool_call_id: None,
				citations_json: None,
				touches_tax_or_investment: false,
			}
			.insert(&state.db)
			.await?;
			Ok(encode_response(
				fmt,
				&json!({
					"conversationId": conv.id.to_string(),
					"message": {
						"id": assistant_msg.id.to_string(),
						"conversationId": conv.id.to_string(),
						"role": "assistant",
						"content": reply,
						"touchesTaxOrInvestment": false,
						"createdAt": assistant_msg.created_at.to_rfc3339(),
					},
					"proposals": [],
				}),
			))
		}
		("agent", "listProposals") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let pending_only = args
				.get("pendingOnly")
				.and_then(Value::as_bool)
				.unwrap_or(true);
			let mut rows = AgentProposal::query()
				.filter(|p| p.entity_id.eq(eid) & p.user_id.eq(user_id))
				.all(&state.db)
				.await?;
			if pending_only {
				rows.retain(|p| p.status == "pending");
			}
			rows.sort_by(|a, b| b.created_at.cmp(&a.created_at));
			let out: Vec<Value> = rows.iter().map(proposal_json).collect();
			Ok(encode_response(fmt, &out))
		}
		("agent", "applyProposal") => {
			let pid: Id<AgentProposal> =
				parse_id(s_opt(&args, "proposalId").unwrap_or_default(), "proposalId")?;
			let proposal = AgentProposal::query()
				.filter(|p| p.id.eq(pid) & p.user_id.eq(user_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Proposal not found."))?;
			let resolved = apply_proposal_record(state, user_id, proposal).await?;
			Ok(encode_response(fmt, &proposal_json(&resolved)))
		}
		("agent", "dismissProposal") => {
			let pid: Id<AgentProposal> =
				parse_id(s_opt(&args, "proposalId").unwrap_or_default(), "proposalId")?;
			let mut proposal = AgentProposal::query()
				.filter(|p| p.id.eq(pid) & p.user_id.eq(user_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Proposal not found."))?;
			if proposal.status != "pending" {
				return Err(ApiError::validation("Proposal is already resolved."));
			}
			proposal.status = "dismissed".to_owned();
			proposal.resolved_at = Some(Utc::now());
			proposal.save(&state.db).await?;
			Ok(encode_response(fmt, &proposal_json(&proposal)))
		}
		("agentToken", "create") => {
			let name = s_opt(&args, "name").unwrap_or("MCP client").to_owned();
			let can_propose = args.get("canPropose").and_then(Value::as_bool).unwrap_or(true);
			let can_write = args.get("canWrite").and_then(Value::as_bool).unwrap_or(false);
			let raw_token = format!("obk_{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
			let token_hash = BackendState::sha256_hex(raw_token.as_bytes());
			let token_prefix = raw_token.chars().take(12).collect::<String>();
			let row = NewAgentAccessToken {
				user_id,
				name,
				token_hash,
				token_prefix: token_prefix.clone(),
				can_propose: can_propose || can_write,
				can_write,
				last_used_at: None,
				revoked_at: None,
			}
			.insert(&state.db)
			.await?;
			Ok(encode_response(
				fmt,
				&json!({
					"id": row.id.to_string(),
					"name": row.name,
					"token": raw_token,
					"tokenPrefix": token_prefix,
					"canPropose": row.can_propose,
					"canWrite": row.can_write,
					"createdAt": row.created_at.to_rfc3339(),
				}),
			))
		}
		("agentToken", "list") => {
			let mut rows = AgentAccessToken::query()
				.filter(|t| t.user_id.eq(user_id))
				.all(&state.db)
				.await?;
			rows.sort_by(|a, b| b.created_at.cmp(&a.created_at));
			let out: Vec<Value> = rows
				.into_iter()
				.map(|t| {
					json!({
						"id": t.id.to_string(),
						"name": t.name,
						"tokenPrefix": t.token_prefix,
						"canPropose": t.can_propose,
						"canWrite": t.can_write,
						"createdAt": t.created_at.to_rfc3339(),
						"lastUsedAt": t.last_used_at.map(|d| d.to_rfc3339()),
						"revokedAt": t.revoked_at.map(|d| d.to_rfc3339()),
					})
				})
				.collect();
			Ok(encode_response(fmt, &out))
		}
		("agentToken", "revoke") => {
			let tid: Id<AgentAccessToken> =
				parse_id(s_opt(&args, "tokenId").unwrap_or_default(), "tokenId")?;
			if let Some(mut row) = AgentAccessToken::query()
				.filter(|t| t.id.eq(tid) & t.user_id.eq(user_id))
				.first(&state.db)
				.await?
			{
				row.revoked_at = Some(Utc::now());
				row.save(&state.db).await?;
				state.invalidate_pat_id(tid);
			}
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		("agentOAuth", "listConnections") => {
			let mut connections = Vec::new();
			let signed_in = leptoskit_auth::SignedIn {
				account: user_id,
				session: Id::from_uuid(Uuid::nil()),
				aal: leptoskit_auth::Aal::One,
				authenticated_at: leptoskit_db::now(),
				mfa_at: None,
			};
			if let Ok(apps) = state.idp.connected_apps(&signed_in).await {
				for app in apps {
					let level = if app.scopes.iter().any(|s| s.name == "openbudget.write") {
						"write"
					} else if app.scopes.iter().any(|s| s.name == "openbudget.propose") {
						"propose"
					} else {
						"read"
					};
					connections.push(json!({
						"id": app.app.client_id,
						"kind": "oauth",
						"name": app.app.name,
						"accessLevel": level,
						"createdAt": app.connected_at.to_rfc3339(),
						"lastUsedAt": app.last_used_at.map(|d| d.to_rfc3339()),
						"revokedAt": null,
					}));
				}
			}
			let tokens = AgentAccessToken::query()
				.filter(|t| t.user_id.eq(user_id))
				.all(&state.db)
				.await?;
			for t in tokens {
				if t.revoked_at.is_some() {
					continue;
				}
				let level = if t.can_write {
					"write"
				} else if t.can_propose {
					"propose"
				} else {
					"read"
				};
				connections.push(json!({
					"id": t.id.to_string(),
					"kind": "token",
					"name": t.name,
					"accessLevel": level,
					"createdAt": t.created_at.to_rfc3339(),
					"lastUsedAt": t.last_used_at.map(|d| d.to_rfc3339()),
					"revokedAt": null,
				}));
			}
			Ok(encode_response(fmt, &connections))
		}
		("agentOAuth", "disconnect") => {
			let kind = s_opt(&args, "kind").unwrap_or("token");
			let id_raw = s_opt(&args, "id").unwrap_or_default();
			if kind == "token" {
				let tid: Id<AgentAccessToken> = parse_id(id_raw, "id")?;
				if let Some(mut row) = AgentAccessToken::query()
					.filter(|t| t.id.eq(tid) & t.user_id.eq(user_id))
					.first(&state.db)
					.await?
				{
					row.revoked_at = Some(Utc::now());
					row.save(&state.db).await?;
					state.invalidate_pat_id(tid);
				}
			} else if kind == "oauth" {
				let signed_in = leptoskit_auth::SignedIn {
					account: user_id,
					session: Id::from_uuid(Uuid::nil()),
					aal: leptoskit_auth::Aal::One,
					authenticated_at: leptoskit_db::now(),
					mfa_at: None,
				};
				let info = crate::api::auth::request_info_from_headers(headers);
				let _ = state.idp.disconnect(&signed_in, id_raw, &info).await;
			}
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		("agentOAuth", "describeRequest") => {
			let handle = s_opt(&args, "handle")
				.ok_or_else(|| ApiError::validation("handle is required."))?;
			let signed_in = leptoskit_auth::SignedIn {
				account: user_id,
				session: Id::from_uuid(Uuid::nil()),
				aal: leptoskit_auth::Aal::One,
				authenticated_at: leptoskit_db::now(),
				mfa_at: None,
			};
			let details = state
				.idp
				.consent_request(&signed_in, handle)
				.await
				.map_err(|_| ApiError::not_found("Authorization request not found or expired."))?;
			let req_level = if details.scopes.iter().any(|s| s.name == "openbudget.write") {
				"write"
			} else if details.scopes.iter().any(|s| s.name == "openbudget.propose") {
				"propose"
			} else {
				"read"
			};
			Ok(encode_response(
				fmt,
				&json!({
					"clientName": details.app.name,
					"redirectHost": details.redirect_host,
					"loopbackOnly": details.returns_to_device,
					"requestedLevel": req_level,
					"suggestedLevel": "propose",
					"expiresAt": (Utc::now() + Duration::minutes(10)).to_rfc3339(),
				}),
			))
		}
		("agentOAuth", "approveRequest") => {
			let handle = s_opt(&args, "handle")
				.ok_or_else(|| ApiError::validation("handle is required."))?;
			let level = s_opt(&args, "accessLevel").unwrap_or("propose");
			let scopes: Vec<String> = match level {
				"write" => vec![
					"openbudget.read".into(),
					"openbudget.propose".into(),
					"openbudget.write".into(),
				],
				"propose" => vec!["openbudget.read".into(), "openbudget.propose".into()],
				_ => vec!["openbudget.read".into()],
			};
			let signed_in = leptoskit_auth::SignedIn {
				account: user_id,
				session: Id::from_uuid(Uuid::nil()),
				aal: leptoskit_auth::Aal::One,
				authenticated_at: leptoskit_db::now(),
				mfa_at: None,
			};
			let info = crate::api::auth::request_info_from_headers(headers);
			let redirect_url = state
				.idp
				.decide_with_scopes(&signed_in, handle, true, Some(&scopes), &info)
				.await
				.map_err(|e| ApiError::validation(e.to_string()))?;
			Ok(encode_response(fmt, &json!({ "redirectUrl": redirect_url })))
		}
		("agentOAuth", "denyRequest") => {
			let handle = s_opt(&args, "handle")
				.ok_or_else(|| ApiError::validation("handle is required."))?;
			let signed_in = leptoskit_auth::SignedIn {
				account: user_id,
				session: Id::from_uuid(Uuid::nil()),
				aal: leptoskit_auth::Aal::One,
				authenticated_at: leptoskit_db::now(),
				mfa_at: None,
			};
			let info = crate::api::auth::request_info_from_headers(headers);
			let redirect_url = state
				.idp
				.decide(&signed_in, handle, false, &info)
				.await
				.map_err(|e| ApiError::validation(e.to_string()))?;
			Ok(encode_response(fmt, &json!({ "redirectUrl": redirect_url })))
		}
		("agentView", "get") => {
			let vid: Id<AgentView> =
				parse_id(s_opt(&args, "viewId").unwrap_or_default(), "viewId")?;
			let view = AgentView::query()
				.filter(|v| v.id.eq(vid) & v.user_id.eq(user_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("View not found."))?;
			if view.expires_at <= Utc::now() {
				return Err(ApiError::not_found("View has expired."));
			}
			Ok(encode_response(fmt, &agent_view_json(&view)))
		}
		("agentView", "list") => {
			let mut views = AgentView::query()
				.filter(|v| v.user_id.eq(user_id))
				.all(&state.db)
				.await?;
			let now = Utc::now();
			views.retain(|v| v.expires_at > now);
			views.sort_by(|a, b| b.created_at.cmp(&a.created_at));
			let out: Vec<Value> = views.iter().map(agent_view_json).collect();
			Ok(encode_response(fmt, &out))
		}
		("agentView", "delete") => {
			let vid: Id<AgentView> =
				parse_id(s_opt(&args, "viewId").unwrap_or_default(), "viewId")?;
			if let Some(view) = AgentView::query()
				.filter(|v| v.id.eq(vid) & v.user_id.eq(user_id))
				.first(&state.db)
				.await?
			{
				view.destroy(&state.db).await?;
			}
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		("privateAi", "status" | "setEnabled") => {
			Ok(encode_response(fmt, &private_ai_unavailable_status()))
		}
		("privateAi", "guide") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let system = json!([
				{
					"role": "system",
					"content": format!(
						"You are OpenBudget's Money guide for {} ({}). {}\n{}",
						entity.name,
						entity.base_currency_code,
						GUIDANCE_DISCLAIMER,
						SPENDING_CUTS_EMAIL_PRIVACY_NOTE
					)
				}
			]);
			Ok(encode_response(
				fmt,
				&json!({
					"systemMessagesJson": system.to_string(),
					"toolsJson": "[]",
					"canPropose": true,
					"model": "deepseek-v4-1-flash",
				}),
			))
		}
		("privateAi", "runTool") => {
			let name = s_opt(&args, "name").unwrap_or_default();
			let raw_args = s_opt(&args, "argumentsJson").unwrap_or("{}");
			let tool_args: Value = serde_json::from_str(raw_args).unwrap_or_else(|_| json!({}));
			let result = crate::mcp::native::run_native_tool(
				state,
				user_id,
				crate::mcp::AccessLevel::Propose,
				name,
				tool_args,
			)
			.await
			.map_err(|e| ApiError::validation(e.to_string()))?;
			Ok(encode_response(fmt, &result.to_string()))
		}
		_ => Err(ApiError::not_found(format!(
			"Unknown {endpoint} method: {method}"
		))),
	}
}

/// Private AI fails closed as unavailable until the native relay verifies
/// OpenBudget sessions locally, checks Private-plan entitlement and metering,
/// and authenticates to the enclave provider with separate server-held
/// credentials.
fn private_ai_unavailable_status() -> Value {
	json!({
		"available": false,
		"entitled": false,
		"enabled": false,
		"defaultModel": "deepseek-v4-1-flash",
		"models": ["deepseek-v4-1-flash", "gpt-oss-120b"],
		"transcriptionModel": "whisper-large-v3-turbo",
		"maxOutputTokens": 8192,
		"relayPath": "/private-ai",
		"enclaveHost": "tinfoil.sh",
	})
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

		for (path, payload) in [
			("/privateAi/status", json!({})),
			("/privateAi/setEnabled", json!({ "enabled": true })),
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
			assert_eq!(response.status(), StatusCode::OK, "{path}");
			let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
			let status: Value = serde_json::from_slice(&bytes).unwrap();
			assert_eq!(status["available"], json!(false), "{path}");
			assert_eq!(status["entitled"], json!(false), "{path}");
			assert_eq!(status["enabled"], json!(false), "{path}");
			let parsed: openbudget_api::PrivateAiStatus = serde_json::from_value(status).unwrap();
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
