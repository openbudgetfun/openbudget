//! Core budgeting, entity, membership, settings, accounts, categories,
//! envelopes, goals, budget month fold, payees, transactions, rules,
//! recurring schedules, reports, and FX endpoints.

mod household;
#[cfg(test)]
mod onboarding_tests;
mod peers;
pub(super) mod register;
// The Money guide reads the register through its own query.
pub(in crate::api) use register::list_transactions;
pub mod reports;

pub use household::post_due_for_every_entity;
pub(in crate::api) use household::creators as household_writes;
pub(crate) use household::create_account as create_household_account;
pub(crate) use household::call as household_call;
pub(crate) use register::call as register_call;
pub(crate) use register::verify::nightly as nightly_balance_check;
pub use household::spawn_background as spawn_household_background;

use std::collections::HashMap;

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::DateTime;
use chrono::NaiveDate;
use chrono::Utc;
use openbudget_core::budgeting::month_key_of;
use openbudget_core::budgeting::underfunded_for_goal;
use openbudget_db::Account;
use openbudget_db::Category;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::Id;
use openbudget_db::NewAccount;
use openbudget_db::NewCategory;
use openbudget_db::NewEntity;
use openbudget_db::NewEntityMember;
use openbudget_db::NewEnvelope;
use openbudget_db::NewPayee;
use openbudget_db::NewRecurringTransaction;
use openbudget_db::NewTransaction;
use openbudget_db::NewTransactionLine;
use openbudget_db::NewTransactionRule;
use openbudget_db::NewTransfer;
use openbudget_db::Payee;
use openbudget_db::RecurringTransaction;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::TransactionRule;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;

pub fn parse_timestamp(raw: &str) -> Result<DateTime<Utc>, ApiError> {
	if let Ok(dt) = DateTime::parse_from_rfc3339(raw.trim()) {
		return Ok(dt.with_timezone(&Utc));
	}
	if let Ok(d) = NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d") {
		return Ok(d.and_hms_opt(0, 0, 0).expect("midnight").and_utc());
	}
	Err(ApiError::validation(format!("invalid date `{raw}`")))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityWire {
	pub id: String,
	pub owner_id: String,
	pub name: String,
	pub kind: String,
	pub country_code: String,
	pub base_currency_code: String,
	pub time_zone: String,
	pub accounting_mode: String,
	pub fiscal_year_end_month: i32,
	pub fiscal_year_end_day: i32,
	pub include_in_net_worth: bool,
	pub linked_personal_entity_id: Option<String>,
	pub sort_order: i32,
	pub archived_at: Option<String>,
	pub created_at: String,
	pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountWire {
	pub id: String,
	pub entity_id: String,
	pub name: String,
	pub kind: String,
	pub currency_code: String,
	pub balance_source: String,
	pub balance_minor: i64,
	pub on_budget: bool,
	pub closed_at: Option<String>,
	pub ledger_account_id: Option<String>,
	pub note: Option<String>,
	pub sort_order: i32,
	pub created_at: String,
	pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryWire {
	pub id: String,
	pub entity_id: String,
	pub name: String,
	pub sort_order: i32,
	pub is_hidden: bool,
	pub created_at: String,
	pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeWire {
	pub id: String,
	pub entity_id: String,
	pub category_id: String,
	pub name: String,
	pub sort_order: i32,
	pub is_hidden: bool,
	pub note: Option<String>,
	pub tax_category_code: Option<String>,
	pub default_ledger_account_id: Option<String>,
	pub created_at: String,
	pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalWire {
	pub id: String,
	pub entity_id: String,
	pub envelope_id: String,
	pub kind: String,
	pub amount_minor: i64,
	pub target_date: Option<String>,
	pub created_at: String,
	pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PayeeWire {
	pub id: String,
	pub entity_id: String,
	pub name: String,
	pub created_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringWire {
	pub id: String,
	pub entity_id: String,
	pub account_id: String,
	pub payee_id: Option<String>,
	pub envelope_id: Option<String>,
	pub description: String,
	pub memo: Option<String>,
	pub amount_minor: i64,
	pub frequency: String,
	pub next_date: String,
	pub end_date: Option<String>,
	pub is_active: bool,
	pub created_at: String,
	pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionWire {
	pub id: String,
	pub entity_id: String,
	pub account_id: String,
	pub date: String,
	pub amount_minor: i64,
	pub base_amount_minor: i64,
	pub fx_rate: String,
	pub fx_rate_date: String,
	pub fx_rate_source: String,
	pub kind: String,
	pub status: String,
	pub flag: Option<String>,
	pub payee_id: Option<String>,
	pub description: String,
	pub memo: Option<String>,
	pub revision: i64,
	pub created_at: String,
	pub updated_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionLineWire {
	pub id: String,
	pub transaction_id: String,
	pub amount_minor: i64,
	pub base_amount_minor: i64,
	pub envelope_id: Option<String>,
	pub ledger_account_id: Option<String>,
	pub tax_category_code: Option<String>,
	pub business_use_percent: Option<i32>,
	pub sales_tax_minor: Option<i64>,
	pub memo: Option<String>,
	pub sort_order: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TransactionListItemWire {
	pub(crate) transaction: TransactionWire,
	pub(crate) account_currency_code: String,
	pub(crate) account_name: String,
	pub(crate) payee_name: Option<String>,
	pub(crate) transfer_peer: Option<peers::TransferPeerWire>,
	pub(crate) lines: Vec<TransactionLineWire>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TransactionListResponse {
	pub(crate) items: Vec<TransactionListItemWire>,
	pub(crate) next_cursor: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreateTransferWire {
	id: String,
	from_transaction: TransactionWire,
	to_transaction: TransactionWire,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetMonthSummaryWire {
	#[serde(flatten)]
	pub plan: openbudget_api::BudgetSummary,
	// Keep the original totals for clients that still read these keys.
	pub total_allocated_minor: i64,
	pub total_activity_minor: i64,
	pub total_available_minor: i64,
	pub overspent_cash_minor: i64,
	pub overspent_credit_minor: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeMonthWire {
	pub envelope: EnvelopeWire,
	pub goal: Option<GoalWire>,
	pub carryover_minor: i64,
	pub allocated_minor: i64,
	pub activity_minor: i64,
	pub available_minor: i64,
	pub goal_underfunded_minor: i64,
	pub underfunded_minor: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetMonthResponse {
	pub entity_id: String,
	pub month: i32,
	pub currency_code: String,
	pub summary: BudgetMonthSummaryWire,
	pub categories: Vec<CategoryWire>,
	pub envelopes: Vec<EnvelopeMonthWire>,
}

pub fn entity_json(e: &Entity) -> EntityWire {
	EntityWire {
		id: e.id.to_string(),
		owner_id: e.owner_id.to_string(),
		name: e.name.clone(),
		kind: e.kind.clone(),
		country_code: e.country_code.clone(),
		base_currency_code: e.base_currency_code.clone(),
		time_zone: e.time_zone.clone(),
		accounting_mode: e.accounting_mode.clone(),
		fiscal_year_end_month: e.fiscal_year_end_month,
		fiscal_year_end_day: e.fiscal_year_end_day,
		include_in_net_worth: e.include_in_net_worth,
		linked_personal_entity_id: e.linked_personal_entity_id.map(|id| id.to_string()),
		sort_order: e.sort_order,
		archived_at: e.archived_at.map(|t| t.to_rfc3339()),
		created_at: e.created_at.to_rfc3339(),
		updated_at: e.updated_at.to_rfc3339(),
	}
}

pub fn account_json(a: &Account) -> AccountWire {
	AccountWire {
		id: a.id.to_string(),
		entity_id: a.entity_id.to_string(),
		name: a.name.clone(),
		kind: a.kind.clone(),
		currency_code: a.currency_code.clone(),
		balance_source: a.balance_source.clone(),
		balance_minor: a.balance_minor,
		on_budget: a.on_budget,
		closed_at: a.closed_at.map(|t| t.to_rfc3339()),
		ledger_account_id: a.ledger_account_id.map(|u| u.to_string()),
		note: a.note.clone(),
		sort_order: a.sort_order,
		created_at: a.created_at.to_rfc3339(),
		updated_at: a.updated_at.to_rfc3339(),
	}
}

pub fn category_json(c: &Category) -> CategoryWire {
	CategoryWire {
		id: c.id.to_string(),
		entity_id: c.entity_id.to_string(),
		name: c.name.clone(),
		sort_order: c.sort_order,
		is_hidden: c.is_hidden,
		created_at: c.created_at.to_rfc3339(),
		updated_at: c.updated_at.to_rfc3339(),
	}
}

pub fn envelope_json(e: &Envelope) -> EnvelopeWire {
	EnvelopeWire {
		id: e.id.to_string(),
		entity_id: e.entity_id.to_string(),
		category_id: e.category_id.to_string(),
		name: e.name.clone(),
		sort_order: e.sort_order,
		is_hidden: e.is_hidden,
		note: e.note.clone(),
		tax_category_code: e.tax_category_code.clone(),
		default_ledger_account_id: e.default_ledger_account_id.map(|u| u.to_string()),
		created_at: e.created_at.to_rfc3339(),
		updated_at: e.updated_at.to_rfc3339(),
	}
}

pub fn goal_json(g: &EnvelopeGoal) -> GoalWire {
	GoalWire {
		id: g.id.to_string(),
		entity_id: g.entity_id.to_string(),
		envelope_id: g.envelope_id.to_string(),
		kind: g.kind.clone(),
		amount_minor: g.amount_minor,
		target_date: g.target_date.map(|t| t.to_rfc3339()),
		created_at: g.created_at.to_rfc3339(),
		updated_at: g.updated_at.to_rfc3339(),
	}
}

pub fn payee_json(p: &Payee) -> PayeeWire {
	PayeeWire {
		id: p.id.to_string(),
		entity_id: p.entity_id.to_string(),
		name: p.name.clone(),
		created_at: p.created_at.to_rfc3339(),
	}
}

pub fn recurring_json(r: &RecurringTransaction) -> RecurringWire {
	RecurringWire {
		id: r.id.to_string(),
		entity_id: r.entity_id.to_string(),
		account_id: r.account_id.to_string(),
		payee_id: r.payee_id.map(|id| id.to_string()),
		envelope_id: r.envelope_id.map(|id| id.to_string()),
		description: r.description.clone(),
		memo: r.memo.clone(),
		amount_minor: r.amount_minor,
		frequency: r.frequency.clone(),
		next_date: r.next_date.to_rfc3339(),
		end_date: r.end_date.map(|t| t.to_rfc3339()),
		is_active: r.is_active,
		created_at: r.created_at.to_rfc3339(),
		updated_at: r.updated_at.to_rfc3339(),
	}
}

pub fn transaction_json(t: &Transaction) -> TransactionWire {
	TransactionWire {
		id: t.id.to_string(),
		entity_id: t.entity_id.to_string(),
		account_id: t.account_id.to_string(),
		date: t.date.to_rfc3339(),
		amount_minor: t.amount_minor,
		base_amount_minor: t.base_amount_minor,
		fx_rate: t.fx_rate.clone(),
		fx_rate_date: t.fx_rate_date.to_rfc3339(),
		fx_rate_source: t.fx_rate_source.clone(),
		kind: t.kind.clone(),
		status: t.status.clone(),
		flag: t.flag.clone(),
		payee_id: t.payee_id.map(|id| id.to_string()),
		description: t.description.clone(),
		memo: t.memo.clone(),
		revision: t.revision,
		created_at: t.created_at.to_rfc3339(),
		updated_at: t.updated_at.to_rfc3339(),
	}
}

pub fn transaction_line_json(l: &TransactionLine) -> TransactionLineWire {
	TransactionLineWire {
		id: l.id.to_string(),
		transaction_id: l.transaction_id.to_string(),
		amount_minor: l.amount_minor,
		base_amount_minor: l.base_amount_minor,
		envelope_id: l.envelope_id.map(|id| id.to_string()),
		ledger_account_id: l.ledger_account_id.map(|id| id.to_string()),
		tax_category_code: l.tax_category_code.clone(),
		business_use_percent: l.business_use_percent,
		sales_tax_minor: l.sales_tax_minor,
		memo: l.memo.clone(),
		sort_order: l.sort_order,
	}
}

/// Read Plan and its report totals from one consistent budget snapshot.
pub async fn build_budget_month_json(
	state: &BackendState,
	entity: &Entity,
	month: i32,
) -> Result<BudgetMonthResponse, ApiError> {
	let tx = state.db.begin_serializable().await?;
	let eid = entity.id;
	let mut categories = Category::query()
		.filter(|c| c.entity_id.eq(eid))
		.order_by(|c| c.sort_order.asc())
		.all(&tx)
		.await?;
	let envelopes = Envelope::query()
		.filter(|e| e.entity_id.eq(eid))
		.order_by(|e| e.sort_order.asc())
		.all(&tx)
		.await?;
	let goals = EnvelopeGoal::query()
		.filter(|g| g.entity_id.eq(eid))
		.all(&tx)
		.await?;
	let (plan, balances) = reports::single_month(&tx, eid, month).await?;
	tx.commit().await?;
	categories.sort_by_key(|c| (c.sort_order, c.id.uuid()));
	let envelopes = household::plan_order(categories.clone(), envelopes);
	let goal_by_env: HashMap<Id<Envelope>, &EnvelopeGoal> =
		goals.iter().map(|g| (g.envelope_id, g)).collect();

	let mut overspent_cash = 0i64;
	let env_months: Vec<EnvelopeMonthWire> = envelopes
		.iter()
		.map(|env| {
			let bal = balances
				.get(&env.id.to_string())
				.copied()
				.unwrap_or_default();
			if bal.available_minor < 0 {
				overspent_cash += bal.available_minor;
			}
			let goal = goal_by_env.get(&env.id).copied();
			let underfunded = goal
				.map(|g| {
					underfunded_for_goal(
						&g.kind,
						g.amount_minor,
						g.target_date.map(|d| month_key_of(d.date_naive())),
						month,
						bal,
					)
				})
				.unwrap_or(0);
			EnvelopeMonthWire {
				envelope: envelope_json(env),
				goal: goal.map(goal_json),
				carryover_minor: bal.carryover_minor,
				allocated_minor: bal.allocated_minor,
				activity_minor: bal.activity_minor,
				available_minor: bal.available_minor,
				goal_underfunded_minor: underfunded,
				underfunded_minor: underfunded,
			}
		})
		.collect();

	Ok(BudgetMonthResponse {
		entity_id: entity.id.to_string(),
		month,
		currency_code: entity.base_currency_code.clone(),
		summary: BudgetMonthSummaryWire {
			total_allocated_minor: plan.allocated_minor,
			total_activity_minor: plan.activity_minor,
			total_available_minor: plan.available_minor,
			overspent_cash_minor: overspent_cash,
			overspent_credit_minor: 0,
			plan,
		},
		categories: categories.iter().map(category_json).collect(),
		envelopes: env_months,
	})
}

/// Unified dispatcher for all core budgeting endpoints under `/{endpoint}/{method}`.
pub async fn dispatch(
	state: &BackendState,
	endpoint: &str,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Option<Response>, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user_id = state.authenticate(headers).await?;
	let v: Value = decode_body(headers, body)?;

	match (endpoint, method) {
		// Handlers ported after the first native cut live beside this file.
		_ => match register::dispatch(state, user_id, endpoint, method, fmt, &v).await? {
			Some(response) => Ok(Some(response)),
			None => match household::dispatch(state, user_id, endpoint, method, fmt, &v).await? {
				Some(response) => Ok(Some(response)),
				None => reports::dispatch(state, user_id, endpoint, method, fmt, &v).await,
			},
		},
	}
}
