//! Proposals: changes the guide or an AI app suggests and the person
//! applies or dismisses.
//!
//! Applying claims the proposal with a conditional update (pending to
//! applied) inside the same database transaction as its financial effect,
//! so two concurrent applies cannot both move the money and a failed effect
//! leaves the proposal pending. Every id in a payload is checked against
//! the proposal's own budget.

use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentConversation;
use openbudget_db::AgentProposal;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewAgentProposal;
use openbudget_db::NewLifeGoal;
use openbudget_db::NewLifePreference;
use openbudget_db::NewMonthlyAllocation;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::Tx;
use openbudget_money::MAX_SAFE_MINOR;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

pub const PENDING: &str = "pending";
pub const APPLIED: &str = "applied";
pub const DISMISSED: &str = "dismissed";

fn already_resolved() -> ApiError {
	ApiError::validation("This proposal has already been resolved.")
}

fn not_found() -> ApiError {
	ApiError::not_found("Proposal not found")
}

/// Inserts a pending proposal.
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

/// Applies a pending proposal and marks it applied, atomically.
///
/// # Errors
///
/// `NotFoundException` for someone else's proposal, `ValidationException`
/// for a resolved proposal or a bad payload, and whatever the effect
/// refuses; the proposal then stays pending.
pub async fn apply(state: &BackendState, user_id: Id<AuthAccount>, id: Id<AgentProposal>) -> Result<AgentProposal, ApiError> {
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
	let tx = state.db.begin().await?;
	claim(&tx, id).await?;
	match proposal.kind.as_str() {
		"moveMoney" => move_money(&tx, &entity, &payload).await?,
		"setTransactionTaxCategory" => transaction_tax(&tx, &entity, &payload).await?,
		"setEnvelopeTaxCategory" => envelope_tax(&tx, &entity, &payload).await?,
		"rememberPreference" => preference(&tx, &entity, &payload).await?,
		"setGoal" => goal(&tx, &entity, &payload).await?,
		other => return Err(ApiError::validation(format!("Unsupported proposal kind: {other}"))),
	}
	tx.commit().await?;
	require_owned(state, user_id, id).await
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

/// Moves money between two envelopes of the proposal's budget in one
/// month, deleting an allocation that reaches zero.
///
/// PARITY-SEAM: the plan's own move-money writer is being rewritten in
/// `api/budget.rs` by the household workstream and does not yet check that
/// both envelopes belong to the budget, so this applies the same rules
/// itself inside the claim's transaction. Swap in the scoped writer, with
/// its transaction, once it exists.
async fn move_money(tx: &Tx, entity: &Entity, payload: &Map<String, Value>) -> Result<(), ApiError> {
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
	let month = i32::try_from(month)
		.ok()
		.filter(|m| openbudget_core::budgeting::validate_month_key(*m).is_ok())
		.ok_or_else(|| ApiError::validation("Month must be a valid yyyymm calendar month"))?;
	if amount > MAX_SAFE_MINOR {
		return Err(ApiError::validation("amountMinor exceeds the safe minor-unit range"));
	}
	let mut ordered = [(from, -amount), (to, amount)];
	ordered.sort_by_key(|(id, _)| id.uuid());
	for (envelope, delta) in ordered {
		envelope_in_tx(tx, entity.id, envelope).await?;
		let existing = MonthlyAllocation::query()
			.filter(|a| a.entity_id.eq(entity.id) & a.envelope_id.eq(envelope) & a.month.eq(month))
			.first(tx)
			.await?;
		let current = existing.as_ref().map_or(0, |a| a.allocated_minor);
		let next = current
			.checked_add(delta)
			.filter(|n| n.unsigned_abs() <= MAX_SAFE_MINOR.unsigned_abs())
			.ok_or_else(|| ApiError::validation(format!("Allocation for envelope {envelope} exceeds the safe minor-unit range")))?;
		match existing {
			Some(row) if next == 0 => row.destroy(tx).await?,
			Some(mut row) => {
				row.allocated_minor = next;
				row.save(tx).await?;
			}
			None if next == 0 => {}
			None => {
				NewMonthlyAllocation {
					entity_id: entity.id,
					envelope_id: envelope,
					month,
					allocated_minor: next,
				}
				.insert(tx)
				.await?;
			}
		}
	}
	Ok(())
}

/// Codes one line of a transaction in the proposal's budget. A missing
/// business-use share keeps the line's stored value.
///
/// PARITY-SEAM: the earlier server went through the tax writer, which also
/// checked the code against the budget's category list; the tax workstream
/// owns that writer.
async fn transaction_tax(tx: &Tx, entity: &Entity, payload: &Map<String, Value>) -> Result<(), ApiError> {
	let line_id: Id<TransactionLine> = required_id(payload, "transactionLineId")?;
	let code = required_string(payload, "code")?.to_owned();
	let business_use = optional_int(payload, "businessUsePercent")?;
	if business_use.is_some_and(|p| !(0..=100).contains(&p)) {
		return Err(ApiError::validation("businessUsePercent must be between 0 and 100."));
	}
	let mut line = TransactionLine::query()
		.filter(|l| l.id.eq(line_id))
		.first(tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Transaction line not found."))?;
	let header = Transaction::query()
		.filter(|t| t.id.eq(line.transaction_id))
		.first(tx)
		.await?;
	if header.is_none_or(|h| h.entity_id != entity.id) {
		return Err(ApiError::not_found("Transaction line not found."));
	}
	line.tax_category_code = Some(code);
	if let Some(percent) = business_use {
		line.business_use_percent = i32::try_from(percent).ok();
	}
	line.save(tx).await?;
	Ok(())
}

async fn envelope_tax(tx: &Tx, entity: &Entity, payload: &Map<String, Value>) -> Result<(), ApiError> {
	let envelope_id: Id<Envelope> = required_id(payload, "envelopeId")?;
	let code = required_string(payload, "code")?.to_owned();
	let mut envelope = Envelope::query()
		.filter(|e| e.id.eq(envelope_id) & e.entity_id.eq(entity.id))
		.first(tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Envelope not found."))?;
	envelope.tax_category_code = Some(code);
	envelope.save(tx).await?;
	Ok(())
}

/// Proves an envelope belongs to the budget. Reads through the claim's
/// transaction: a second connection would wait on the transaction's own
/// write lock on SQLite and never return.
async fn envelope_in_tx(tx: &Tx, entity_id: Id<Entity>, envelope_id: Id<Envelope>) -> Result<(), ApiError> {
	Envelope::query()
		.filter(|e| e.id.eq(envelope_id) & e.entity_id.eq(entity_id))
		.first(tx)
		.await?
		.map(|_| ())
		.ok_or_else(|| ApiError::not_found("Envelope not found."))
}

/// The life-preference topics the earlier server accepted.
const PREFERENCE_TOPICS: [&str; 8] = [
	"home",
	"travel",
	"family",
	"work",
	"enjoyment",
	"security",
	"freedom",
	"other",
];

async fn preference(tx: &Tx, entity: &Entity, payload: &Map<String, Value>) -> Result<(), ApiError> {
	let topic = required_string(payload, "topic")?;
	let importance = payload.get("importance").and_then(Value::as_i64);
	let (Some(importance), true) = (importance, PREFERENCE_TOPICS.contains(&topic)) else {
		return Err(ApiError::validation("The proposal is not valid."));
	};
	NewLifePreference {
		entity_id: entity.id,
		topic: topic.to_owned(),
		statement: required_string(payload, "statement")?.to_owned(),
		importance: i32::try_from(importance).map_err(|_| ApiError::validation("The proposal is not valid."))?,
		question_key: payload.get("questionKey").and_then(Value::as_str).map(str::to_owned),
	}
	.insert(tx)
	.await?;
	Ok(())
}

/// PARITY-SEAM: the earlier server saved the goal through the goal
/// planner, which priced it; the planning workstream owns that service.
/// This stores the request the person approved, in the budget's currency.
async fn goal(tx: &Tx, entity: &Entity, payload: &Map<String, Value>) -> Result<(), ApiError> {
	// PARITY-SEAM: the MCP propose_set_goal tool in `mcp/native.rs` stores
	// its raw arguments rather than `{"request": …}`; until it wraps them,
	// a payload with a goal `kind` at the top level is read as the request.
	let request = match payload.get("request") {
		Some(Value::Object(request)) => request,
		None if payload.get("kind").is_some_and(Value::is_string) => payload,
		_ => return Err(ApiError::validation("The proposal is not valid.")),
	};
	let text = |key: &str| request.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
	let months = request.get("months").and_then(Value::as_i64).unwrap_or(12).clamp(1, 1200);
	NewLifeGoal {
		entity_id: entity.id,
		envelope_id: None,
		kind: text("kind").unwrap_or("custom").to_owned(),
		title: text("title").unwrap_or("Goal").to_owned(),
		target_minor: request.get("targetMinor").and_then(Value::as_i64).unwrap_or(0).clamp(0, MAX_SAFE_MINOR),
		currency_code: entity.base_currency_code.clone(),
		target_date: Utc::now() + Duration::days(months * 30),
		answers_json: Value::Object(request.clone()).to_string(),
		growth_bps: 0,
	}
	.insert(tx)
	.await?;
	Ok(())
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
		let _ = AgentProposal::update()
			.filter(|p| p.id.eq(proposal.id) & p.status.eq(APPLIED.to_owned()))
			.set(|p| p.status, PENDING.to_owned())
			.set(|p| p.resolved_at, None)
			.run(&state.db)
			.await;
		return Err(error);
	}
	require_owned(state, user_id, proposal.id).await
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
	})
}
