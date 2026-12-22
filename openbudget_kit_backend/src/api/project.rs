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
use openbudget_core::project::purchase::{Links, project_report};

mod purchases;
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

/// Maximum serialized request / plan payload size in bytes.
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

impl From<ProjectRunError> for ApiError {
	fn from(error: ProjectRunError) -> Self {
		match error {
			ProjectRunError::NotFound(message) => Self::not_found(message),
			ProjectRunError::Forbidden(message) => Self::forbidden(message),
			ProjectRunError::Validation(message) => Self::validation(message),
			ProjectRunError::Internal(message) => Self::internal(message),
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

impl From<project::ProjectError> for ProjectRunError {
	fn from(error: project::ProjectError) -> Self {
		Self::Validation(error.0)
	}
}

impl From<openbudget_db::DbError> for ProjectRunError {
	fn from(error: openbudget_db::DbError) -> Self {
		Self::Internal(error.to_string())
	}
}

fn invalid(msg: &str) -> ProjectRunError {
	ProjectRunError::Validation(msg.to_owned())
}

fn decode_snapshot(raw: &str) -> Result<(Value, Links), ProjectRunError> {
	let mut plan = decode_project_object(raw)?;
	let stored = plan.as_object_mut().unwrap().remove("purchases");
	let links = stored
		.map(serde_json::from_value)
		.transpose()
		.map_err(|_| invalid("Invalid stored project links."))?
		.unwrap_or_default();
	Ok((plan, links))
}

fn bounded(value: &Value) -> Result<String, ProjectRunError> {
	let raw = value.to_string();
	if raw.len() > MAX_REQUEST_LEN {
		return Err(invalid("Draft too large."));
	}
	Ok(raw)
}

fn encode_snapshot(mut plan: Value, links: &Links) -> Result<String, ProjectRunError> {
	if !links.is_empty() {
		plan["purchases"] = json!(links);
	}
	bounded(&plan)
}

fn review_payments(links: &mut Links, edits: &Value, opening: &str) -> Result<(), ProjectRunError> {
	let problem = || invalid("Reopen the project to review linked payments.");
	for (id, changes) in edits.as_object().ok_or_else(problem)? {
		let link = links.get_mut(id).ok_or_else(problem)?;
		for (key, checked) in changes.as_object().ok_or_else(problem)? {
			let index = key.parse::<usize>().map_err(|_| problem())?;
			if index.to_string() != *key {
				return Err(problem());
			}
			link.resolve(index, opening, checked.as_bool().ok_or_else(problem)?)?;
		}
	}
	Ok(())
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
	run(state, owner, budget, operation, request, false).await
}

// The MCP entry point cannot select a schedule or mark payments included.
async fn run(
	state: &BackendState,
	owner: Id<AuthAccount>,
	budget: Id<Entity>,
	operation: &str,
	request: Value,
	from_app: bool,
) -> Result<Value, ProjectRunError> {
	bounded(&request)?;
	let (entity, _) = state
		.require_entity(owner, budget, RoleLevel::Viewer)
		.await?;
	let currency = entity.base_currency_code.clone();
	let Some(req_obj) = request.as_object() else {
		return Err(ProjectRunError::Validation(
			"Expected a small project object.".to_owned(),
		));
	};

	if let Some(action) = operation.strip_prefix("purchase.") {
		if action == "select" && !from_app {
			return Err(ProjectRunError::Forbidden(
				"Choose a schedule in Purchases.".into(),
			));
		}
		return Box::pin(purchases::run(
			state, owner, budget, &currency, action, &request,
		))
		.await;
	}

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
					&& a.on_budget && a.currency_code == currency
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
		let (plan, links) = decode_snapshot(&row.plan_json)?;
		let report = project_report(&plan, &links, &currency)?;
		return Ok(json!({
			"projectId": id_str,
			"revision": row.revision,
			"purchases":links,
			"plan": plan,
			"report": report,
		}));
	}

	let id_opt = req_obj.get("projectId").and_then(Value::as_str);
	let rev_opt = req_obj.get("revision").and_then(Value::as_i64);
	let plan = req_obj.get("plan").filter(|p| p.is_object());

	let edits = request.get("includedPayments");
	let cas = rev_opt
		.and_then(|r| i32::try_from(r).ok())
		.filter(|r| *r > 0 && *r < i32::MAX)
		.zip(id_opt);
	let valid_cas = cas.is_some()
		&& (req_obj.len() == 3 || (from_app && edits.is_some() && req_obj.len() == 4));
	let Some(plan) = plan
		.filter(|_| matches!(operation, "simulate" | "save") && (req_obj.len() == 1 || valid_cas))
	else {
		return Err(invalid(
			"Use a plan alone or supply both projectId and revision.",
		));
	};
	let tx = state.db.begin_serializable().await?;
	let mut links = Links::new();
	let existing = if let Some((revision, id)) = cas {
		let draft_id = parse_id::<ProjectDraft>(id, "projectId")?;
		let row = ProjectDraft::query()
			.filter(|d| {
				d.id.eq(draft_id)
					& d.user_id.eq(owner)
					& d.entity_id.eq(budget)
					& d.revision.eq(revision)
			})
			.first(&tx)
			.await?
			.ok_or_else(|| invalid("Project missing or changed. Reopen before editing."))?;
		links = decode_snapshot(&row.plan_json)?.1;
		if let Some(changes) = edits {
			review_payments(&mut links, changes, plan["start"].as_str().unwrap_or(""))?;
		}
		Some(row)
	} else {
		None
	};
	let report = project_report(plan, &links, &currency)?;
	if operation == "simulate" {
		tx.commit().await?;
		return Ok(json!({"plan":plan,"purchases":links,"report":report}));
	}
	let title = plan["title"].as_str().unwrap().to_owned();
	let plan_json = encode_snapshot(plan.clone(), &links)?;
	let saved = if let Some(mut row) = existing {
		row.title = title;
		row.plan_json = plan_json;
		row.revision += 1;
		row.save(&tx).await?;
		row
	} else {
		NewProjectDraft {
			user_id: owner,
			entity_id: budget,
			title,
			plan_json,
			revision: 1,
		}
		.insert(&tx)
		.await?
	};
	tx.commit().await?;

	Ok(json!({
		"projectId": saved.id.to_string(),
		"revision": saved.revision,
		"purchases":links,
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
	let operation = v.get("operation").and_then(Value::as_str).unwrap_or("");
	let request_str = v
		.get("request")
		.and_then(Value::as_str)
		.ok_or_else(|| ApiError::validation("Expected a project request string."))?;

	let outcome = match decode_project_object(request_str) {
		Ok(req) => run(state, user_id, entity_id, operation, req, true).await,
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
