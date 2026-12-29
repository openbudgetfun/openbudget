//! Proposals: changes the guide or an AI app suggests and the person
//! applies or dismisses.
//!
//! Applying claims the proposal with a conditional update (pending to
//! applied), then runs the effect through the writer the app's own route
//! uses (the plan, the tax writer, spending cuts, planning). Only the call
//! that claimed goes on, so two concurrent applies cannot both move the
//! money, and a refused effect hands the proposal back as pending. Every id
//! in a payload is checked against the proposal's own budget.

use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentConversation;
use openbudget_db::AgentProposal;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::NewAgentProposal;
use openbudget_db::TransactionLine;
use openbudget_db::Tx;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use crate::api::agent_oauth;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::envelope_in;
use crate::api::state::served_app;
use crate::api::state::transaction_line_with_header;

pub const PENDING: &str = "pending";
pub const APPLIED: &str = "applied";
pub const DISMISSED: &str = "dismissed";

fn already_resolved() -> ApiError {
	ApiError::validation("This proposal has already been resolved.")
}

fn not_found() -> ApiError {
	ApiError::not_found("Proposal not found")
}

/// Inserts a pending proposal, credited to the outside app being served, if
/// any.
///
/// # Errors
///
/// When the row cannot be written.
#[allow(clippy::too_many_arguments)]
pub async fn create(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	conversation_id: Option<Id<AgentConversation>>,
	kind: &str,
	payload: &Value,
	summary: &str,
	rules_version: Option<String>,
) -> Result<AgentProposal, ApiError> {
	let (connection_id, app_name) = match served_app() {
		Some(app) => {
			let name = match app.token_name {
				Some(name) => Some(name),
				None => agent_oauth::app_name(state, &app.connection_id).await?,
			};
			(Some(app.connection_id), name)
		}
		None => (None, None),
	};
	Ok(NewAgentProposal {
		user_id,
		entity_id,
		conversation_id,
		kind: kind.to_owned(),
		payload_json: serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_owned()),
		summary: summary.to_owned(),
		status: PENDING.to_owned(),
		rules_version,
		resolved_at: None,
		connection_id,
		app_name,
	}
	.insert(&state.db)
	.await?)
}

/// Proposals for one budget the caller made, newest first.
///
/// # Errors
///
/// When the caller cannot read the budget.
pub async fn list(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	pending_only: bool,
) -> Result<Vec<AgentProposal>, ApiError> {
	state.require_entity(user_id, entity_id, RoleLevel::Viewer).await?;
	let mut rows = AgentProposal::query()
		.filter(|p| p.entity_id.eq(entity_id) & p.user_id.eq(user_id))
		.all(&state.db)
		.await?;
	if pending_only {
		rows.retain(|p| p.status == PENDING);
	}
	rows.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.uuid().cmp(&a.id.uuid())));
	Ok(rows)
}

async fn require_owned(state: &BackendState, user_id: Id<AuthAccount>, id: Id<AgentProposal>) -> Result<AgentProposal, ApiError> {
	AgentProposal::query()
		.filter(|p| p.id.eq(id) & p.user_id.eq(user_id))
		.first(&state.db)
		.await?
		.ok_or_else(not_found)
}

/// Dismisses a pending proposal without changing anything.
///
/// # Errors
///
/// `NotFoundException` for someone else's proposal and
/// `ValidationException` for a resolved one.
pub async fn dismiss(state: &BackendState, user_id: Id<AuthAccount>, id: Id<AgentProposal>) -> Result<AgentProposal, ApiError> {
	let proposal = require_owned(state, user_id, id).await?;
	if proposal.status != PENDING {
		return Err(already_resolved());
	}
	let changed = AgentProposal::update()
		.filter(|p| p.id.eq(id) & p.status.eq(PENDING.to_owned()))
		.set(|p| p.status, DISMISSED.to_owned())
		.set(|p| p.resolved_at, Some(Utc::now()))
		.run(&state.db)
		.await?;
	if changed == 0 {
		return Err(already_resolved());
	}
	require_owned(state, user_id, id).await
}

/// Who said yes to a proposal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppliedBy {
	/// The person, in OpenBudget.
	Person,
	/// A connected AI app with full control. Nothing here shows whether the
	/// person agreed, so what it files is not taken for their choice.
	App,
}

/// Applies a pending proposal and marks it applied, atomically.
///
/// # Errors
///
/// `NotFoundException` for someone else's proposal, `ValidationException`
/// for a resolved proposal or a bad payload, and whatever the effect
/// refuses; the proposal then stays pending.
pub async fn apply(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	id: Id<AgentProposal>,
	by: AppliedBy,
) -> Result<AgentProposal, ApiError> {
	let proposal = require_owned(state, user_id, id).await?;
	if proposal.status != PENDING {
		return Err(already_resolved());
	}
	let payload = payload_of(&proposal)?;
	// Tax coding is a books task; every other kind edits the plan.
	let needed = match proposal.kind.as_str() {
		"setTransactionTaxCategory" | "setEnvelopeTaxCategory" => RoleLevel::Books,
		_ => RoleLevel::Editor,
	};
	let (entity, _) = state.require_entity(user_id, proposal.entity_id, needed).await?;
	if proposal.kind == "setSpendingCutTarget" {
		// The spending-cuts writer owns its own transaction, so this kind
		// claims first and hands the proposal back if the writer refuses.
		return apply_spending_cut(state, user_id, &entity, &proposal, &payload).await;
	}
	if matches!(proposal.kind.as_str(), "setTransactionTaxCategory" | "setEnvelopeTaxCategory") {
		return apply_tax(state, user_id, &entity, &proposal, &payload).await;
	}
	if matches!(proposal.kind.as_str(), "setGoal" | "rememberPreference") {
		// Goals and preferences are saved by the planning module's own
		// scoped writers, the ones `goal/save` and `purchase/savePreference`
		// use, so a guide proposal lands exactly as the RPC would.
		return apply_planning(state, user_id, &proposal).await;
	}
	match proposal.kind.as_str() {
		"moveMoney" => apply_move_money(state, user_id, &entity, &proposal, &payload).await,
		"filePayments" => apply_file_payments(state, user_id, &entity, &proposal, &payload, by).await,
		other => Err(ApiError::validation(format!("Unsupported proposal kind: {other}"))),
	}
}

/// Only the call that flips the row from pending goes on to apply it.
async fn claim(tx: &Tx, id: Id<AgentProposal>) -> Result<(), ApiError> {
	let claimed = AgentProposal::update()
		.filter(|p| p.id.eq(id) & p.status.eq(PENDING.to_owned()))
		.set(|p| p.status, APPLIED.to_owned())
		.set(|p| p.resolved_at, Some(Utc::now()))
		.run(tx)
		.await?;
	if claimed == 0 {
		return Err(already_resolved());
	}
	Ok(())
}

fn payload_of(proposal: &AgentProposal) -> Result<Map<String, Value>, ApiError> {
	let decoded: Value = serde_json::from_str(&proposal.payload_json)
		.map_err(|_| ApiError::validation("The proposal payload is not valid JSON."))?;
	match decoded {
		Value::Object(map) => Ok(map),
		_ => Err(ApiError::validation("The proposal payload is not an object.")),
	}
}

fn required_string<'a>(payload: &'a Map<String, Value>, key: &str) -> Result<&'a str, ApiError> {
	payload
		.get(key)
		.and_then(Value::as_str)
		.filter(|s| !s.is_empty())
		.ok_or_else(|| ApiError::validation(format!("The proposal payload is missing \"{key}\".")))
}

fn required_id<T>(payload: &Map<String, Value>, key: &str) -> Result<Id<T>, ApiError> {
	let raw = required_string(payload, key)?;
	crate::api::state::parse_id(raw, key).map_err(|_| ApiError::validation(format!("The proposal payload has a bad \"{key}\".")))
}

fn optional_int(payload: &Map<String, Value>, key: &str) -> Result<Option<i64>, ApiError> {
	match payload.get(key) {
		None | Some(Value::Null) => Ok(None),
		Some(value) => {
			if let Some(n) = value.as_i64() {
				return Ok(Some(n));
			}
			match value.as_f64() {
				#[allow(clippy::cast_possible_truncation)]
				Some(f) if f.fract() == 0.0 && f.abs() < 9.0e15 => Ok(Some(f as i64)),
				_ => Err(ApiError::validation(format!("The proposal payload has a bad \"{key}\"."))),
			}
		}
	}
}

fn required_int(payload: &Map<String, Value>, key: &str) -> Result<i64, ApiError> {
	optional_int(payload, key)?.ok_or_else(|| ApiError::validation(format!("The proposal payload is missing \"{key}\".")))
}

/// Moves money between two envelopes of the proposal's budget in one month
/// through the plan's own writer, the one `budget/moveMoney` uses: it locks
/// the book and both envelopes, rechecks the caller's role under the lock,
/// refuses an archived book and an envelope of another budget, and checks
/// the sums. The writer opens its own transaction, so the proposal is
/// claimed first and handed back as pending if the writer refuses.
async fn apply_move_money(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity: &Entity,
	proposal: &AgentProposal,
	payload: &Map<String, Value>,
) -> Result<AgentProposal, ApiError> {
	let from: Id<Envelope> = required_id(payload, "fromEnvelopeId")?;
	let to: Id<Envelope> = required_id(payload, "toEnvelopeId")?;
	let amount = required_int(payload, "amountMinor")?;
	if amount <= 0 {
		return Err(ApiError::validation("The proposal amount must be positive."));
	}
	if from == to {
		return Err(ApiError::validation("The proposal must move money between two envelopes."));
	}
	let month = required_int(payload, "month")?;
	let input = json!({
		"entityId": entity.id.to_string(),
		"month": month,
		"fromEnvelopeId": from.to_string(),
		"toEnvelopeId": to.to_string(),
		"amountMinor": amount,
	});
	let tx = state.db.begin().await?;
	claim(&tx, proposal.id).await?;
	tx.commit().await?;
	if let Err(error) = Box::pin(crate::api::budget::household_call(state, user_id, "budget", "moveMoney", &input)).await {
		unclaim(state, proposal.id).await;
		return Err(error);
	}
	require_owned(state, user_id, proposal.id).await
}

/// Files the payments through the register, as the person's own press on the
/// list to sort does: it locks the book, rechecks the role, and leaves what
/// has been filed, split or closed since. The register opens its own
/// transaction, so the proposal is claimed first and handed back as pending
/// if the register refuses.
async fn apply_file_payments(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity: &Entity,
	proposal: &AgentProposal,
	payload: &Map<String, Value>,
	by: AppliedBy,
) -> Result<AgentProposal, ApiError> {
	// The list the person was asked about ends at this moment.
	required_string(payload, "asOf")?;
	let mut input = json!({"entityId": entity.id.to_string()});
	for key in ["payeeId", "description", "envelopeId", "transactionIds", "asOf", "remember"] {
		if let Some(value) = payload.get(key) {
			input[key] = value.clone();
		}
	}
	let tx = state.db.begin().await?;
	claim(&tx, proposal.id).await?;
	tx.commit().await?;
	let filed = match by {
		AppliedBy::Person => Box::pin(crate::api::budget::register_call(state, user_id, "sorting", "file", &input)).await,
		AppliedBy::App => Box::pin(crate::api::budget::file_by_app(state, user_id, &input)).await,
	};
	if let Err(error) = filed {
		unclaim(state, proposal.id).await;
		return Err(error);
	}
	require_owned(state, user_id, proposal.id).await
}

/// Codes a line or an envelope through the tax writer, the one the tax
/// screen uses: it checks the code against the budget's category list,
/// takes the register's locks and writes the audit; nothing here writes
/// `tax_category_code` directly. The line or envelope must
/// belong to the proposal's budget; one from another budget answers as
/// missing. The writer opens its own transaction, so the proposal is claimed
/// first and handed back as pending if the writer refuses.
async fn apply_tax(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity: &Entity,
	proposal: &AgentProposal,
	payload: &Map<String, Value>,
) -> Result<AgentProposal, ApiError> {
	let (method, input) = if proposal.kind == "setTransactionTaxCategory" {
		let line_id: Id<TransactionLine> = required_id(payload, "transactionLineId")?;
		let business_use = optional_int(payload, "businessUsePercent")?;
		if business_use.is_some_and(|p| !(0..=100).contains(&p)) {
			return Err(ApiError::validation("businessUsePercent must be between 0 and 100."));
		}
		let (_, header) = transaction_line_with_header(&state.db, line_id)
			.await
			.map_err(|_| ApiError::not_found("Transaction line not found."))?;
		if header.entity_id != entity.id {
			return Err(ApiError::not_found("Transaction line not found."));
		}
		let mut input = json!({"transactionLineId": line_id.to_string(), "businessUsePercent": business_use});
		match payload.get("code").and_then(Value::as_str).filter(|c| !c.trim().is_empty()) {
			Some(code) => input["taxCategoryCode"] = json!(code),
			None => input["clearTaxCategoryCode"] = json!(true),
		}
		("setLineTax", input)
	} else {
		let envelope_id: Id<Envelope> = required_id(payload, "envelopeId")?;
		envelope_in(&state.db, entity.id, envelope_id)
			.await
			.map_err(|_| ApiError::not_found("Envelope not found."))?;
		let code = payload.get("code").cloned().unwrap_or(Value::Null);
		("setEnvelopeTaxCategory", json!({"envelopeId": envelope_id.to_string(), "code": code}))
	};
	let tx = state.db.begin().await?;
	claim(&tx, proposal.id).await?;
	tx.commit().await?;
	if let Err(error) = Box::pin(crate::api::tax::call(state, user_id, method, &input)).await {
		unclaim(state, proposal.id).await;
		return Err(error);
	}
	require_owned(state, user_id, proposal.id).await
}

async fn apply_spending_cut(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity: &Entity,
	proposal: &AgentProposal,
	payload: &Map<String, Value>,
) -> Result<AgentProposal, ApiError> {
	let target = required_int(payload, "monthlyTargetMinor")?;
	let window = optional_int(payload, "baselineWindowDays")?.and_then(|d| i32::try_from(d).ok());
	let reset = payload.get("resetBaseline").and_then(Value::as_bool).unwrap_or(false);
	let note = payload.get("note").and_then(Value::as_str).map(str::to_owned);
	let tx = state.db.begin().await?;
	claim(&tx, proposal.id).await?;
	tx.commit().await?;
	if let Err(error) = crate::api::spending_cuts::set_target_for_entity(state, entity, target, window, reset, note).await {
		unclaim(state, proposal.id).await;
		return Err(error);
	}
	require_owned(state, user_id, proposal.id).await
}

/// Claims the proposal, then saves it through the planning module, which
/// opens its own transaction and checks the caller's role and budget again.
/// A refusal hands the proposal back as pending.
async fn apply_planning(state: &BackendState, user_id: Id<AuthAccount>, proposal: &AgentProposal) -> Result<AgentProposal, ApiError> {
	let tx = state.db.begin().await?;
	claim(&tx, proposal.id).await?;
	tx.commit().await?;
	// The planning writer reads the proposal as the person last saw it:
	// pending, and theirs.
	if let Err(error) = Box::pin(crate::api::planning::apply_planning_proposal(state, user_id, proposal)).await {
		unclaim(state, proposal.id).await;
		return Err(error);
	}
	require_owned(state, user_id, proposal.id).await
}

/// Hands a claimed proposal back as pending after its writer refused.
async fn unclaim(state: &BackendState, id: Id<AgentProposal>) {
	let _ = AgentProposal::update()
		.filter(|p| p.id.eq(id) & p.status.eq(APPLIED.to_owned()))
		.set(|p| p.status, PENDING.to_owned())
		.set(|p| p.resolved_at, None)
		.run(&state.db)
		.await;
}

/// The JSON a client reads for one proposal.
#[must_use]
pub fn json(p: &AgentProposal) -> Value {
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
		"connectionId": p.connection_id,
		"appName": p.app_name,
	})
}
