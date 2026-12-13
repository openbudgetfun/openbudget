//! Native LeptosKit API endpoint and shared service for private dated project
//! cashflow forecasts (`ProjectDraft`).
//!
//! Both `/project/forecast` and MCP tools (`project_baseline`,
//! `forecast_project`, `save_project`) use [`run_project`] so they share the
//! exact same identity, budget access, validation, and CAS revision checks.

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_core::project;
use openbudget_db::Account;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewProjectDraft;
use openbudget_db::ProjectDraft;
use serde_json::Value;
use serde_json::json;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;

/// Maximum serialized request / plan payload size in bytes (matching Dart's 64 KiB cap).
const MAX_REQUEST_LEN: usize = 65_536;

/// Errors returned by [`run_project`].
#[derive(Debug)]
pub enum ProjectRunError {
	NotFound(&'static str),
	Forbidden(String),
	Validation(String),
	Internal(String),
}

impl From<ApiError> for ProjectRunError {
	fn from(err: ApiError) -> Self {
		if err.status == axum::http::StatusCode::NOT_FOUND {
			Self::NotFound("Budget not found.")
		} else if err.status == axum::http::StatusCode::FORBIDDEN {
			Self::Forbidden(err.message)
		} else if err.status == axum::http::StatusCode::BAD_REQUEST {
			Self::Validation(err.message)
		} else {
			Self::Internal(err.message)
		}
	}
}

/// Decodes a bounded JSON object string for project endpoints and stored drafts.
pub fn decode_project_object(raw: &str) -> Result<Value, ProjectRunError> {
	if raw.len() <= MAX_REQUEST_LEN
		&& let Ok(val) = serde_json::from_str::<Value>(raw)
		&& val.is_object()
	{
		return Ok(val);
	}
	Err(ProjectRunError::Validation(
		"Expected a small project object.".to_owned(),
	))
}

/// Executes `baseline`, `open`, `simulate`, or `save` for an owner's private
/// project draft on `entity_id`.
pub async fn run_project(
	state: &BackendState,
	owner: Id<AuthAccount>,
	budget: Id<Entity>,
	operation: &str,
	request: Value,
) -> Result<Value, ProjectRunError> {
	let (entity, _) = state
		.require_entity(owner, budget, RoleLevel::Viewer)
		.await?;
	let currency = entity.base_currency_code.clone();
	let Some(req_obj) = request.as_object() else {
		return Err(ProjectRunError::Validation(
			"Expected a small project object.".to_owned(),
		));
	};

	if operation == "baseline" && req_obj.is_empty() {
		let accounts = Account::query()
			.filter(|a| a.entity_id.eq(budget))
			.all(&state.db)
			.await
			.map_err(|e| ProjectRunError::Internal(e.to_string()))?;
		let mut drafts = ProjectDraft::query()
			.filter(|d| d.user_id.eq(owner) & d.entity_id.eq(budget))
			.all(&state.db)
			.await
			.map_err(|e| ProjectRunError::Internal(e.to_string()))?;
		drafts.sort_by_key(|d| std::cmp::Reverse(d.updated_at));

		let opening_minor: i64 = accounts
			.iter()
			.filter(|a| {
				a.closed_at.is_none()
					&& a.on_budget
					&& a.currency_code == currency
					&& matches!(a.kind.as_str(), "cash" | "checking" | "savings")
			})
			.map(|a| a.balance_minor)
			.sum();

		let projects: Vec<Value> = drafts
			.into_iter()
			.map(|d| {
				json!({
					"projectId": d.id.to_string(),
					"title": d.title,
					"revision": d.revision,
				})
			})
			.collect();

		return Ok(json!({
			"currency": currency,
			"start": Utc::now().date_naive().format("%Y-%m-%d").to_string(),
			"openingMinor": opening_minor,
			"projects": projects,
		}));
	}

	if operation == "open"
		&& req_obj.len() == 1
		&& let Some(id_str) = req_obj.get("projectId").and_then(Value::as_str)
	{
		let draft_id = parse_id::<ProjectDraft>(id_str, "projectId")?;
		let row = ProjectDraft::query()
			.filter(|d| d.id.eq(draft_id) & d.user_id.eq(owner) & d.entity_id.eq(budget))
			.first(&state.db)
			.await
			.map_err(|e| ProjectRunError::Internal(e.to_string()))?
			.ok_or(ProjectRunError::NotFound("Project not found."))?;
		let plan = decode_project_object(&row.plan_json)?;
		let report = project::calculate(&plan, &currency)
			.map_err(|e| ProjectRunError::Validation(e.message().to_owned()))?;
		return Ok(json!({
			"projectId": id_str,
			"revision": row.revision,
			"plan": plan,
			"report": report,
		}));
	}

	let id_opt = req_obj.get("projectId").and_then(Value::as_str);
	let rev_opt = req_obj.get("revision").and_then(Value::as_i64);
	let plan = req_obj.get("plan").filter(|p| p.is_object());

	let valid_save_cas = operation == "save"
		&& req_obj.len() == 3
		&& id_opt.is_some()
		&& rev_opt.is_some_and(|r| r > 0 && i32::try_from(r).is_ok());

	let Some(plan) = plan.filter(|_| {
		matches!(operation, "simulate" | "save") && (req_obj.len() == 1 || valid_save_cas)
	}) else {
		return Err(ProjectRunError::Validation(
			"Use a plan alone or save with both projectId and revision.".to_owned(),
		));
	};

	let report = project::calculate(plan, &currency)
		.map_err(|e| ProjectRunError::Validation(e.message().to_owned()))?;
	if operation == "simulate" {
		return Ok(json!({ "plan": plan, "report": report }));
	}

	let title = plan["title"]
		.as_str()
		.ok_or_else(|| ProjectRunError::Validation("Use a name of 1–60 characters.".to_owned()))?
		.to_owned();
	let plan_json = serde_json::to_string(plan)
		.map_err(|e| ProjectRunError::Internal(e.to_string()))?;

	let saved = if let (Some(id_str), Some(rev_i64)) = (id_opt, rev_opt) {
		let draft_id = parse_id::<ProjectDraft>(id_str, "projectId")?;
		let expected_rev = rev_i64 as i32;
		let tx = state
			.db
			.begin_serializable()
			.await
			.map_err(|e| ProjectRunError::Internal(e.to_string()))?;
		let mut existing = ProjectDraft::query()
			.filter(|d| {
				d.id.eq(draft_id)
					& d.user_id.eq(owner)
					& d.entity_id.eq(budget)
					& d.revision.eq(expected_rev)
			})
			.first(&tx)
			.await
			.map_err(|e| ProjectRunError::Internal(e.to_string()))?
			.ok_or_else(|| {
				ProjectRunError::Validation(
					"Project missing or changed. Reopen before editing.".to_owned(),
				)
			})?;
		existing.title = title;
		existing.plan_json = plan_json;
		existing.revision = expected_rev + 1;
		existing
			.save(&tx)
			.await
			.map_err(|e| ProjectRunError::Internal(e.to_string()))?;
		tx.commit()
			.await
			.map_err(|e| ProjectRunError::Internal(e.to_string()))?;
		existing
	} else {
		NewProjectDraft {
			user_id: owner,
			entity_id: budget,
			title,
			plan_json,
			revision: 1,
		}
		.insert(&state.db)
		.await
		.map_err(|e| ProjectRunError::Internal(e.to_string()))?
	};

	Ok(json!({
		"projectId": saved.id.to_string(),
		"revision": saved.revision,
		"plan": plan,
		"report": report,
	}))
}

/// `POST /project/forecast`
///
/// Accepts `{ entityId, operation, request }` and returns a JSON-encoded string
/// matching `openbudget_kit_app::projects::Editor` expectations.
pub async fn handle_forecast(
	state: &BackendState,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user_id = state.authenticate(headers).await?;
	let v: Value = decode_body(headers, body)?;

	let entity_id = parse_id::<Entity>(
		v.get("entityId").and_then(Value::as_str).unwrap_or(""),
		"entityId",
	)?;
	let operation = v
		.get("operation")
		.and_then(Value::as_str)
		.unwrap_or("");
	let request_str = v
		.get("request")
		.and_then(Value::as_str)
		.ok_or_else(|| ApiError::validation("Expected a project request string."))?;

	let outcome = match decode_project_object(request_str) {
		Ok(req) => run_project(state, user_id, entity_id, operation, req).await,
		Err(err) => Err(err),
	};

	match outcome {
		Ok(payload) => {
			let json_str = serde_json::to_string(&payload)
				.map_err(|e| ApiError::internal(format!("json encode failed: {e}")))?;
			Ok(encode_response(fmt, &json_str))
		}
		Err(ProjectRunError::Validation(msg)) => {
			let json_str = serde_json::to_string(&json!({ "error": msg }))
				.map_err(|e| ApiError::internal(format!("json encode failed: {e}")))?;
			Ok(encode_response(fmt, &json_str))
		}
		Err(ProjectRunError::NotFound(msg)) => Err(ApiError::not_found(msg)),
		Err(ProjectRunError::Forbidden(msg)) => Err(ApiError::forbidden(msg)),
		Err(ProjectRunError::Internal(msg)) => Err(ApiError::internal(msg)),
	}
}
