//! Core budgeting, entity, membership, settings, accounts, categories,
//! envelopes, goals, budget month fold, payees, transactions, rules,
//! recurring schedules, reports, and FX endpoints.

mod household;
#[cfg(test)]
mod onboarding_tests;
mod peers;
pub(super) mod register;
pub mod reports;

use std::collections::HashMap;

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::DateTime;
use chrono::NaiveDate;
use chrono::Utc;
use openbudget_core::budgeting::month_key_of;
use openbudget_core::budgeting::step_recurrence;
use openbudget_core::budgeting::underfunded_for_goal;
use openbudget_db::Account;
use openbudget_db::AccountValuation;
use openbudget_db::Category;
use openbudget_db::Entity;
use openbudget_db::EntityInvite;
use openbudget_db::EntityMember;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::Id;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewAccount;
use openbudget_db::NewAccountValuation;
use openbudget_db::NewCategory;
use openbudget_db::NewEntity;
use openbudget_db::NewEntityInvite;
use openbudget_db::NewEntityMember;
use openbudget_db::NewEnvelope;
use openbudget_db::NewEnvelopeGoal;
use openbudget_db::NewMonthlyAllocation;
use openbudget_db::NewPayee;
use openbudget_db::NewRecurringTransaction;
use openbudget_db::NewTransaction;
use openbudget_db::NewTransactionLine;
use openbudget_db::NewTransactionRule;
use openbudget_db::NewTransfer;
use openbudget_db::NewUserSettings;
use openbudget_db::Payee;
use openbudget_db::RecurringTransaction;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::TransactionRule;
use openbudget_db::UserSettings;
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
struct EntitySummaryWire {
	entity: EntityWire,
	month: i32,
	role: String,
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
	let categories = Category::query()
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

/// Reads the account for a valuation write, holding its row on PostgreSQL the
/// way the wallet writer does, so the two writers take turns.
async fn valuation_account(tx: &openbudget_db::Tx, id: Id<Account>) -> Result<Account, ApiError> {
	use openbudget_db::Connection;
	if tx.dialect() == openbudget_db::Dialect::Postgres {
		tx.execute(openbudget_db::Statement {
			sql: "SELECT id FROM account WHERE id=$1 FOR UPDATE".into(),
			args: vec![openbudget_db::Value::Uuid(id.uuid())],
		})
		.await?;
	}
	Ok(Account::query().filter(|a| a.id.eq(id)).one(tx).await?)
}

/// Moves a valuation-tracked account's balance to its latest stored valuation.
async fn follow_latest_valuation(tx: &openbudget_db::Tx, account: &mut Account) -> Result<(), ApiError> {
	// A register-tracked balance is the sum of its transactions, never a valuation.
	if account.balance_source == "transactions" {
		return Ok(());
	}
	let latest = AccountValuation::query()
		.filter(|x| x.account_id.eq(account.id))
		.order_by(|x| x.valuation_date.desc())
		.first(tx)
		.await?;
	let balance = latest.map_or(0, |x| x.value_minor);
	if account.balance_minor != balance {
		account.balance_minor = balance;
		account.save(tx).await?;
	}
	Ok(())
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
	let db = &state.db;
	let v: Value = decode_body(headers, body)?;

	match (endpoint, method) {
		// ---- ENTITY ----
		("entity", "list") => {
			let include_archived = v.get("includeArchived").and_then(Value::as_bool).unwrap_or(false);
			let (owned, memberships) = tokio::try_join!(
				Entity::query()
					.filter(|e| e.owner_id.eq(user_id))
					.order_by(|e| e.sort_order.asc())
					.all(db),
				EntityMember::query().filter(|m| m.user_id.eq(user_id)).all(db),
			)?;
			let mut entities = owned;
			let member_ids: Vec<Id<Entity>> = memberships
				.iter()
				.map(|m| m.entity_id)
				.filter(|id| !entities.iter().any(|e| e.id == *id))
				.collect();
			if !member_ids.is_empty() {
				let shared = Entity::query()
					.filter(|e| e.id.in_list(member_ids))
					.all(db)
					.await?;
				entities.extend(shared);
			}
			if !include_archived {
				entities.retain(|e| e.archived_at.is_none());
			}
			let out: Vec<EntityWire> = entities.iter().map(entity_json).collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("entity", "listSummaries") => {
			let (owned, memberships) = tokio::try_join!(
				Entity::query()
					.filter(|e| e.owner_id.eq(user_id))
					.order_by(|e| e.sort_order.asc())
					.all(db),
				EntityMember::query().filter(|m| m.user_id.eq(user_id)).all(db),
			)?;
			let cur_month = month_key_of(Utc::now().date_naive());
			let mut out = Vec::with_capacity(owned.len());
			for e in &owned {
				if e.archived_at.is_none() {
					out.push(EntitySummaryWire {
						entity: entity_json(e),
						month: cur_month,
						role: "owner".to_owned(),
					});
				}
			}
			let member_roles: HashMap<Id<Entity>, String> = memberships
				.into_iter()
				.map(|m| (m.entity_id, m.role))
				.collect();
			let extra_ids: Vec<Id<Entity>> = member_roles
				.keys()
				.copied()
				.filter(|id| !owned.iter().any(|e| e.id == *id))
				.collect();
			if !extra_ids.is_empty() {
				let shared = Entity::query().filter(|e| e.id.in_list(extra_ids)).all(db).await?;
				for e in &shared {
					if e.archived_at.is_none() {
						out.push(EntitySummaryWire {
							entity: entity_json(e),
							month: cur_month,
							role: member_roles
								.get(&e.id)
								.cloned()
								.unwrap_or_else(|| "viewer".into()),
						});
					}
				}
			}
			Ok(Some(encode_response(fmt, &out)))
		}
		("entity", "create") => {
			let name = v
				.get("name")
				.and_then(Value::as_str)
				.map(str::trim)
				.filter(|s| !s.is_empty())
				.ok_or_else(|| ApiError::validation("Budget name is required."))?
				.to_owned();
			let kind = v.get("kind").and_then(Value::as_str).unwrap_or("individual").to_owned();
			let country_code = v
				.get("countryCode")
				.and_then(Value::as_str)
				.unwrap_or("GB")
				.to_uppercase();
			let base_currency_code = v
				.get("baseCurrencyCode")
				.and_then(Value::as_str)
				.unwrap_or("GBP")
				.to_uppercase();
			let time_zone = v
				.get("timeZone")
				.and_then(Value::as_str)
				.unwrap_or("UTC")
				.to_owned();
			let fy_m = v.get("fiscalYearEndMonth").and_then(Value::as_i64).unwrap_or(12) as i32;
			let fy_d = v.get("fiscalYearEndDay").and_then(Value::as_i64).unwrap_or(31) as i32;
			let linked = v
				.get("linkedPersonalEntityId")
				.and_then(Value::as_str)
				.map(|s| parse_id::<Entity>(s, "linkedPersonalEntityId"))
				.transpose()?;
			let accounting_mode = if kind == "company" { "ledger" } else { "envelope" }.to_owned();

			let entity = NewEntity {
				owner_id: user_id,
				name,
				kind,
				country_code: country_code.clone(),
				base_currency_code,
				time_zone,
				accounting_mode: accounting_mode.clone(),
				fiscal_year_end_month: fy_m,
				fiscal_year_end_day: fy_d,
				include_in_net_worth: true,
				linked_personal_entity_id: linked,
				sort_order: 0,
				archived_at: None,
			}
			.insert(db)
			.await?;

			// Seed starter chart of accounts for business ledger entities in one fast batch.
			if accounting_mode == "ledger" {
				let starters: Vec<openbudget_db::LedgerAccount> =
					openbudget_core::ledger::starter_chart_of_accounts(&country_code)
						.into_iter()
						.map(|s| {
							openbudget_db::NewLedgerAccount {
								entity_id: entity.id,
								code: s.code.to_owned(),
								name: s.name.to_owned(),
								kind: s.kind.to_owned(),
								system_role: s.system_role.map(str::to_owned),
								currency_code: Some(entity.base_currency_code.clone()),
								tax_category_code: None,
								archived_at: None,
							}
							.into_row()
						})
						.collect();
				let _ = openbudget_db::insert_many_fast(db, starters).await;
			}
			Ok(Some(encode_response(fmt, &entity_json(&entity))))
		}
		("entity", "get") => {
			let eid = parse_id::<Entity>(
				v.get("entityId").and_then(Value::as_str).unwrap_or(""),
				"entityId",
			)?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			Ok(Some(encode_response(fmt, &entity_json(&entity))))
		}
		("entity", "update") => {
			let eid = parse_id::<Entity>(
				v.get("entityId").and_then(Value::as_str).unwrap_or(""),
				"entityId",
			)?;
			let (mut entity, _) = state.require_entity(user_id, eid, RoleLevel::Owner).await?;
			if let Some(name) = v.get("name").and_then(Value::as_str) {
				if name.trim().is_empty() {
					return Err(ApiError::validation("Name cannot be empty."));
				}
				entity.name = name.trim().to_owned();
			}
			if let Some(ccy) = v.get("baseCurrencyCode").and_then(Value::as_str) {
				let tx_count = Transaction::query()
					.filter(|t| t.entity_id.eq(eid))
					.count(db)
					.await?;
				if tx_count > 0 && !ccy.eq_ignore_ascii_case(&entity.base_currency_code) {
					return Err(ApiError::validation(
						"Currency cannot change after transactions exist.",
					));
				}
				entity.base_currency_code = ccy.to_uppercase();
			}
			if let Some(arch) = v.get("archived").and_then(Value::as_bool) {
				entity.archived_at = if arch { Some(leptoskit_db::now()) } else { None };
			}
			entity.save(db).await?;
			state.invalidate_entity(eid);
			Ok(Some(encode_response(fmt, &entity_json(&entity))))
		}
		// ---- MEMBERS ----
		("member", "list") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let members = EntityMember::query().filter(|m| m.entity_id.eq(eid)).all(db).await?;
			let mut out = vec![json!({
				"userId": entity.owner_id.to_string(),
				"role": "owner",
				"isOwner": true,
				"createdAt": entity.created_at.to_rfc3339(),
			})];
			for m in members {
				out.push(json!({
					"id": m.id.to_string(),
					"userId": m.user_id.to_string(),
					"role": m.role,
					"isOwner": false,
					"createdAt": m.created_at.to_rfc3339(),
				}));
			}
			Ok(Some(encode_response(fmt, &out)))
		}
		("member", "listInvites") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Owner).await?;
			let invites = EntityInvite::query().filter(|i| i.entity_id.eq(eid)).all(db).await?;
			let out: Vec<Value> = invites
				.into_iter()
				.filter(|i| i.revoked_at.is_none() && i.accepted_at.is_none())
				.map(|i| {
					json!({
						"id": i.id.to_string(),
						"entityId": i.entity_id.to_string(),
						"email": i.email,
						"role": i.role,
						"expiresAt": i.expires_at.to_rfc3339(),
						"createdAt": i.created_at.to_rfc3339(),
					})
				})
				.collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("member", "createInvite") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Owner).await?;
			let role = v.get("role").and_then(Value::as_str).unwrap_or("editor").to_owned();
			let raw_token = format!("obi_{}", Uuid::new_v4().simple());
			let token_hash = BackendState::sha256_hex(raw_token.as_bytes());
			let invite = NewEntityInvite {
				entity_id: eid,
				email: v.get("email").and_then(Value::as_str).map(str::to_owned),
				role: role.clone(),
				token_hash,
				invited_by_id: Some(user_id),
				expires_at: leptoskit_db::now() + chrono::Duration::days(7),
				accepted_at: None,
				accepted_by_id: None,
				revoked_at: None,
			}
			.insert(db)
			.await?;
			Ok(Some(encode_response(
				fmt,
				&json!({
					"id": invite.id.to_string(),
					"token": raw_token,
					"role": role,
					"expiresAt": invite.expires_at.to_rfc3339(),
				}),
			)))
		}
		("member", "revokeInvite") => {
			let invite_id = parse_id::<EntityInvite>(v.get("inviteId").and_then(Value::as_str).unwrap_or(""), "inviteId")?;
			let mut inv = EntityInvite::query().filter(|i| i.id.eq(invite_id)).one(db).await?;
			let _ = state.require_entity(user_id, inv.entity_id, RoleLevel::Owner).await?;
			inv.revoked_at = Some(leptoskit_db::now());
			inv.save(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		("member", "previewInvite") => {
			let raw = v.get("token").and_then(Value::as_str).unwrap_or("");
			let hash = BackendState::sha256_hex(raw.as_bytes());
			let inv = EntityInvite::query()
				.filter(|i| i.token_hash.eq(hash))
				.first(db)
				.await?
				.ok_or_else(|| ApiError::not_found("Invite not found."))?;
			let entity = Entity::query().filter(|e| e.id.eq(inv.entity_id)).one(db).await?;
			Ok(Some(encode_response(
				fmt,
				&json!({
					"entityId": entity.id.to_string(),
					"entityName": entity.name,
					"role": inv.role,
					"expiresAt": inv.expires_at.to_rfc3339(),
				}),
			)))
		}
		("member", "acceptInvite") => {
			let raw = v.get("token").and_then(Value::as_str).unwrap_or("");
			let hash = BackendState::sha256_hex(raw.as_bytes());
			let mut inv = EntityInvite::query()
				.filter(|i| i.token_hash.eq(hash))
				.first(db)
				.await?
				.ok_or_else(|| ApiError::not_found("Invite not found."))?;
			if inv.revoked_at.is_some() || inv.accepted_at.is_some() {
				return Err(ApiError::validation("Invite is no longer active."));
			}
			inv.accepted_at = Some(leptoskit_db::now());
			inv.accepted_by_id = Some(user_id);
			inv.save(db).await?;
			let _ = NewEntityMember {
				entity_id: inv.entity_id,
				user_id,
				role: inv.role.clone(),
				invited_by_id: inv.invited_by_id,
			}
			.insert(db)
			.await;
			state.invalidate_entity(inv.entity_id);
			let entity = Entity::query().filter(|e| e.id.eq(inv.entity_id)).one(db).await?;
			Ok(Some(encode_response(fmt, &entity_json(&entity))))
		}
		("member", "changeRole") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let target_uid = parse_id::<leptoskit_auth::Account>(v.get("userId").and_then(Value::as_str).unwrap_or(""), "userId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Owner).await?;
			let mut member = EntityMember::query()
				.filter(|m| m.entity_id.eq(eid) & m.user_id.eq(target_uid))
				.one(db)
				.await?;
			member.role = v.get("role").and_then(Value::as_str).unwrap_or("viewer").to_owned();
			member.save(db).await?;
			state.invalidate_entity(eid);
			Ok(Some(encode_response(fmt, &json!({ "userId": member.user_id.to_string(), "role": member.role }))))
		}
		("member", "remove") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let target_uid = parse_id::<leptoskit_auth::Account>(v.get("userId").and_then(Value::as_str).unwrap_or(""), "userId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Owner).await?;
			if let Some(m) = EntityMember::query()
				.filter(|m| m.entity_id.eq(eid) & m.user_id.eq(target_uid))
				.first(db)
				.await?
			{
				m.destroy(db).await?;
				state.invalidate_entity(eid);
			}
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		// ---- SETTINGS ----
		("settings", "get") => {
			let row = UserSettings::query().filter(|s| s.user_id.eq(user_id)).first(db).await?;
			let (ccy, priv_guide) = row
				.map(|r| (r.reporting_currency_code, r.private_guide))
				.unwrap_or_else(|| ("GBP".into(), false));
			Ok(Some(encode_response(
				fmt,
				&json!({
					"userId": user_id.to_string(),
					"reportingCurrencyCode": ccy,
					"privateGuide": priv_guide,
				}),
			)))
		}
		("settings", "update") => {
			let ccy = v
				.get("reportingCurrencyCode")
				.and_then(Value::as_str)
				.unwrap_or("GBP")
				.to_uppercase();
			let priv_guide = v.get("privateGuide").and_then(Value::as_bool);
			if let Some(mut existing) = UserSettings::query().filter(|s| s.user_id.eq(user_id)).first(db).await? {
				existing.reporting_currency_code = ccy.clone();
				if let Some(p) = priv_guide {
					existing.private_guide = p;
				}
				existing.save(db).await?;
				Ok(Some(encode_response(fmt, &json!({ "userId": user_id.to_string(), "reportingCurrencyCode": existing.reporting_currency_code, "privateGuide": existing.private_guide }))))
			} else {
				let inserted = NewUserSettings {
					user_id,
					reporting_currency_code: ccy,
					private_guide: priv_guide.unwrap_or(false),
				}
				.insert(db)
				.await?;
				Ok(Some(encode_response(fmt, &json!({ "userId": user_id.to_string(), "reportingCurrencyCode": inserted.reporting_currency_code, "privateGuide": inserted.private_guide }))))
			}
		}
		// ---- ACCOUNTS ----
		("account", "list") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let include_closed = v.get("includeClosed").and_then(Value::as_bool).unwrap_or(false);
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let mut list = Account::query()
				.filter(|a| a.entity_id.eq(eid))
				.order_by(|a| a.sort_order.asc())
				.all(db)
				.await?;
			if !include_closed {
				list.retain(|a| a.closed_at.is_none());
			}
			let out: Vec<AccountWire> = list.iter().map(account_json).collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("account", "create") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let name = v.get("name").and_then(Value::as_str).unwrap_or("Account").trim().to_owned();
			let kind = v.get("kind").and_then(Value::as_str).unwrap_or("checking").to_owned();
			let ccy = v
				.get("currencyCode")
				.and_then(Value::as_str)
				.unwrap_or(&entity.base_currency_code)
				.to_uppercase();
			let on_budget = v.get("onBudget").and_then(Value::as_bool).unwrap_or(true);
			let opening = v
				.get("openingBalanceMinor")
				.or_else(|| v.get("balanceMinor"))
				.and_then(Value::as_i64)
				.unwrap_or(0);
			let opening_date = v
				.get("openingDate")
				.and_then(Value::as_str)
				.map(parse_timestamp)
				.transpose()?;
			let account = NewAccount {
				entity_id: eid,
				name,
				kind,
				currency_code: ccy,
				balance_source: v.get("balanceSource").and_then(Value::as_str).unwrap_or("manual").to_owned(),
				balance_minor: opening,
				on_budget,
				institution_id: None,
				plaid_connection_id: None,
				plaid_account_id: None,
				reported_balance_minor: None,
				reported_balance_at: None,
				ledger_account_id: None,
				reconciled_through_date: None,
				note: v.get("note").and_then(Value::as_str).map(str::to_owned),
				sort_order: 0,
				closed_at: None,
			}
			.insert(db)
			.await?;
			if opening != 0 {
				let date = opening_date.unwrap_or_else(leptoskit_db::now);
				let _ = NewTransaction {
					entity_id: eid,
					account_id: account.id,
					date,
					amount_minor: opening,
					base_amount_minor: opening,
					fx_rate: "1".into(),
					fx_rate_date: date,
					fx_rate_source: "identity".into(),
					kind: "openingBalance".into(),
					status: "cleared".into(),
					flag: None,
					payee_id: None,
					description: "Opening balance".into(),
					memo: None,
					external_id: None,
					recurring_transaction_id: None,
					revision: 0,
				}
				.insert(db)
				.await?;
			}
			Ok(Some(encode_response(fmt, &account_json(&account))))
		}
		("account", "get") => {
			let aid = parse_id::<Account>(v.get("accountId").and_then(Value::as_str).unwrap_or(""), "accountId")?;
			let acc = Account::query().filter(|a| a.id.eq(aid)).one(db).await?;
			let _ = state.require_entity(user_id, acc.entity_id, RoleLevel::Viewer).await?;
			Ok(Some(encode_response(fmt, &account_json(&acc))))
		}
		("account", "update") => {
			let aid = parse_id::<Account>(v.get("accountId").and_then(Value::as_str).unwrap_or(""), "accountId")?;
			let mut acc = Account::query().filter(|a| a.id.eq(aid)).one(db).await?;
			let _ = state.require_entity(user_id, acc.entity_id, RoleLevel::Editor).await?;
			if let Some(name) = v.get("name").and_then(Value::as_str) {
				acc.name = name.trim().to_owned();
			}
			if let Some(note) = v.get("note").and_then(Value::as_str) {
				acc.note = Some(note.to_owned());
			}
			if let Some(on_budget) = v.get("onBudget").and_then(Value::as_bool) {
				acc.on_budget = on_budget;
			}
			acc.save(db).await?;
			Ok(Some(encode_response(fmt, &account_json(&acc))))
		}
		("account", "reorder") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			if let Some(ids) = v.get("accountIds").and_then(Value::as_array) {
				for (idx, raw) in ids.iter().enumerate() {
					if let Some(s) = raw.as_str()
						&& let Ok(id) = parse_id::<Account>(s, "accountId")
					{
						let _ = Account::update()
							.filter(|a| a.id.eq(id) & a.entity_id.eq(eid))
							.set(|a| a.sort_order, idx as i32)
							.run(db)
							.await;
					}
				}
			}
			let list = Account::query().filter(|a| a.entity_id.eq(eid)).order_by(|a| a.sort_order.asc()).all(db).await?;
			Ok(Some(encode_response(fmt, &list.iter().map(account_json).collect::<Vec<_>>())))
		}
		("account", "close") => {
			let aid = parse_id::<Account>(v.get("accountId").and_then(Value::as_str).unwrap_or(""), "accountId")?;
			let mut acc = Account::query().filter(|a| a.id.eq(aid)).one(db).await?;
			let _ = state.require_entity(user_id, acc.entity_id, RoleLevel::Editor).await?;
			acc.closed_at = Some(leptoskit_db::now());
			acc.save(db).await?;
			Ok(Some(encode_response(fmt, &account_json(&acc))))
		}
		("account", "reopen") => {
			let aid = parse_id::<Account>(v.get("accountId").and_then(Value::as_str).unwrap_or(""), "accountId")?;
			let mut acc = Account::query().filter(|a| a.id.eq(aid)).one(db).await?;
			let _ = state.require_entity(user_id, acc.entity_id, RoleLevel::Editor).await?;
			acc.closed_at = None;
			acc.save(db).await?;
			Ok(Some(encode_response(fmt, &account_json(&acc))))
		}
		("account", "delete") => {
			let aid = parse_id::<Account>(v.get("accountId").and_then(Value::as_str).unwrap_or(""), "accountId")?;
			let acc = Account::query().filter(|a| a.id.eq(aid)).one(db).await?;
			let _ = state.require_entity(user_id, acc.entity_id, RoleLevel::Editor).await?;
			acc.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		("account", "getBalances") => {
			let aid = parse_id::<Account>(v.get("accountId").and_then(Value::as_str).unwrap_or(""), "accountId")?;
			let acc = Account::query().filter(|a| a.id.eq(aid)).one(db).await?;
			let _ = state.require_entity(user_id, acc.entity_id, RoleLevel::Viewer).await?;
			let (cleared, uncleared) =
				crate::api::sql_agg::account_balances_by_status(db, aid).await?;
			Ok(Some(encode_response(
				fmt,
				&json!({
					"accountId": acc.id.to_string(),
					"balanceMinor": acc.balance_minor,
					"clearedMinor": cleared,
					"unclearedMinor": uncleared,
					"clearedBalanceMinor": cleared,
					"unclearedBalanceMinor": uncleared,
					"workingBalanceMinor": acc.balance_minor,
					"currencyCode": acc.currency_code,
				}),
			)))
		}
		("account", "listValuations") => {
			let aid = parse_id::<Account>(v.get("accountId").and_then(Value::as_str).unwrap_or(""), "accountId")?;
			let acc = Account::query().filter(|a| a.id.eq(aid)).one(db).await?;
			let _ = state.require_entity(user_id, acc.entity_id, RoleLevel::Viewer).await?;
			let vals = AccountValuation::query()
				.filter(|x| x.account_id.eq(aid))
				.order_by(|x| x.valuation_date.desc())
				.all(db)
				.await?;
			let out: Vec<Value> = vals
				.into_iter()
				.map(|x| json!({"id": x.id.to_string(), "accountId": x.account_id.to_string(), "valuationDate": x.valuation_date.to_rfc3339(), "valueMinor": x.value_minor, "source": x.source, "note": x.note}))
				.collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("account", "setValuation") => {
			let aid = parse_id::<Account>(v.get("accountId").and_then(Value::as_str).unwrap_or(""), "accountId")?;
			let acc = Account::query().filter(|a| a.id.eq(aid)).one(db).await?;
			let _ = state.require_entity(user_id, acc.entity_id, RoleLevel::Editor).await?;
			let date = parse_timestamp(v.get("valuationDate").and_then(Value::as_str).unwrap_or(""))?;
			let value_minor = v.get("valueMinor").and_then(Value::as_i64).unwrap_or(0);
			let source = v.get("source").and_then(Value::as_str).unwrap_or("manual").to_owned();
			let note = v.get("note").and_then(Value::as_str).map(str::to_owned);
			// One valuation per account and date, and the balance always follows the
			// latest stored valuation: both are written in one transaction so a
			// wallet sync for the same date cannot leave them disagreeing.
			let tx = db.begin().await?;
			let mut acc = valuation_account(&tx, aid).await?;
			let existing = AccountValuation::query()
				.filter(|x| x.account_id.eq(aid) & x.valuation_date.eq(date))
				.first(&tx)
				.await?;
			let row = match existing {
				Some(mut row) => {
					row.value_minor = value_minor;
					row.source = source;
					row.note = note;
					row.save(&tx).await?;
					row
				}
				None => {
					NewAccountValuation { account_id: aid, valuation_date: date, value_minor, source, note }
						.insert(&tx)
						.await?
				}
			};
			follow_latest_valuation(&tx, &mut acc).await?;
			tx.commit().await?;
			Ok(Some(encode_response(fmt, &json!({"id": row.id.to_string(), "accountId": aid.to_string(), "valuationDate": row.valuation_date.to_rfc3339(), "valueMinor": row.value_minor, "source": row.source, "note": row.note}))))
		}
		("account", "deleteValuation") => {
			let vid = parse_id::<AccountValuation>(v.get("valuationId").and_then(Value::as_str).unwrap_or(""), "valuationId")?;
			let row = AccountValuation::query().filter(|x| x.id.eq(vid)).one(db).await?;
			let acc = Account::query().filter(|a| a.id.eq(row.account_id)).one(db).await?;
			let _ = state.require_entity(user_id, acc.entity_id, RoleLevel::Editor).await?;
			let tx = db.begin().await?;
			let mut acc = valuation_account(&tx, acc.id).await?;
			AccountValuation::query().filter(|x| x.id.eq(vid)).delete(&tx).await?;
			follow_latest_valuation(&tx, &mut acc).await?;
			tx.commit().await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		// ---- CATEGORIES ----
		("category", "list") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let cats = Category::query().filter(|c| c.entity_id.eq(eid)).order_by(|c| c.sort_order.asc()).all(db).await?;
			Ok(Some(encode_response(fmt, &cats.iter().map(category_json).collect::<Vec<_>>())))
		}
		("category", "create") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let cat = NewCategory {
				entity_id: eid,
				name: v.get("name").and_then(Value::as_str).unwrap_or("Category").trim().to_owned(),
				sort_order: v.get("sortOrder").and_then(Value::as_i64).unwrap_or(0) as i32,
				is_hidden: false,
			}
			.insert(db)
			.await?;
			Ok(Some(encode_response(fmt, &category_json(&cat))))
		}
		("category", "get") => {
			let cid = parse_id::<Category>(v.get("categoryId").and_then(Value::as_str).unwrap_or(""), "categoryId")?;
			let cat = Category::query().filter(|c| c.id.eq(cid)).one(db).await?;
			let _ = state.require_entity(user_id, cat.entity_id, RoleLevel::Viewer).await?;
			Ok(Some(encode_response(fmt, &category_json(&cat))))
		}
		("category", "update") => {
			let cid = parse_id::<Category>(v.get("categoryId").and_then(Value::as_str).unwrap_or(""), "categoryId")?;
			let mut cat = Category::query().filter(|c| c.id.eq(cid)).one(db).await?;
			let _ = state.require_entity(user_id, cat.entity_id, RoleLevel::Editor).await?;
			if let Some(name) = v.get("name").and_then(Value::as_str) {
				cat.name = name.trim().to_owned();
			}
			if let Some(h) = v.get("isHidden").and_then(Value::as_bool) {
				cat.is_hidden = h;
			}
			cat.save(db).await?;
			Ok(Some(encode_response(fmt, &category_json(&cat))))
		}
		("category", "reorder") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			if let Some(ids) = v.get("categoryIds").and_then(Value::as_array) {
				for (idx, raw) in ids.iter().enumerate() {
					if let Some(s) = raw.as_str()
						&& let Ok(id) = parse_id::<Category>(s, "categoryId")
					{
						let _ = Category::update()
							.filter(|c| c.id.eq(id) & c.entity_id.eq(eid))
							.set(|c| c.sort_order, idx as i32)
							.run(db)
							.await;
					}
				}
			}
			let cats = Category::query().filter(|c| c.entity_id.eq(eid)).order_by(|c| c.sort_order.asc()).all(db).await?;
			Ok(Some(encode_response(fmt, &cats.iter().map(category_json).collect::<Vec<_>>())))
		}
		("category", "delete") => {
			let cid = parse_id::<Category>(v.get("categoryId").and_then(Value::as_str).unwrap_or(""), "categoryId")?;
			let cat = Category::query().filter(|c| c.id.eq(cid)).one(db).await?;
			let _ = state.require_entity(user_id, cat.entity_id, RoleLevel::Editor).await?;
			cat.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		// ---- ENVELOPES ----
		("envelope", "create") => {
			let cid = parse_id::<Category>(
				v.get("categoryId").and_then(Value::as_str).unwrap_or(""),
				"categoryId",
			)?;
			let category = Category::query().filter(|c| c.id.eq(cid)).one(db).await?;
			let eid = category.entity_id;
			state
				.require_entity(user_id, eid, RoleLevel::Editor)
				.await?;
			if let Some(raw) = v.get("entityId")
				&& parse_id::<Entity>(raw.as_str().unwrap_or(""), "entityId")? != eid
			{
				return Err(ApiError::validation(
					"Category does not belong to this entity.",
				));
			}
			let env = NewEnvelope {
				entity_id: eid,
				category_id: cid,
				name: v.get("name").and_then(Value::as_str).unwrap_or("Envelope").trim().to_owned(),
				sort_order: v.get("sortOrder").and_then(Value::as_i64).unwrap_or(0) as i32,
				note: v.get("note").and_then(Value::as_str).map(str::to_owned),
				tax_category_code: v.get("taxCategoryCode").and_then(Value::as_str).map(str::to_owned),
				default_ledger_account_id: None,
				is_hidden: false,
			}
			.insert(db)
			.await?;
			Ok(Some(encode_response(fmt, &envelope_json(&env))))
		}
		("envelope", "get") => {
			let id = parse_id::<Envelope>(v.get("envelopeId").and_then(Value::as_str).unwrap_or(""), "envelopeId")?;
			let env = Envelope::query().filter(|e| e.id.eq(id)).one(db).await?;
			let _ = state.require_entity(user_id, env.entity_id, RoleLevel::Viewer).await?;
			Ok(Some(encode_response(fmt, &envelope_json(&env))))
		}
		("envelope", "update") => {
			let id = parse_id::<Envelope>(v.get("envelopeId").and_then(Value::as_str).unwrap_or(""), "envelopeId")?;
			let mut env = Envelope::query().filter(|e| e.id.eq(id)).one(db).await?;
			let _ = state.require_entity(user_id, env.entity_id, RoleLevel::Editor).await?;
			if let Some(name) = v.get("name").and_then(Value::as_str) {
				env.name = name.trim().to_owned();
			}
			if let Some(cid) = v.get("categoryId").and_then(Value::as_str) {
				env.category_id = parse_id::<Category>(cid, "categoryId")?;
			}
			if let Some(note) = v.get("note").and_then(Value::as_str) {
				env.note = Some(note.to_owned());
			}
			if let Some(code) = v.get("taxCategoryCode").and_then(Value::as_str) {
				env.tax_category_code = Some(code.to_owned());
			}
			if let Some(hidden) = v.get("isHidden").and_then(Value::as_bool) {
				env.is_hidden = hidden;
			}
			env.save(db).await?;
			Ok(Some(encode_response(fmt, &envelope_json(&env))))
		}
		("envelope", "reorder") => {
			let cid = parse_id::<Category>(v.get("categoryId").and_then(Value::as_str).unwrap_or(""), "categoryId")?;
			let cat = Category::query().filter(|c| c.id.eq(cid)).one(db).await?;
			let _ = state.require_entity(user_id, cat.entity_id, RoleLevel::Editor).await?;
			if let Some(ids) = v.get("envelopeIds").and_then(Value::as_array) {
				for (idx, raw) in ids.iter().enumerate() {
					if let Some(s) = raw.as_str()
						&& let Ok(id) = parse_id::<Envelope>(s, "envelopeId")
					{
						let _ = Envelope::update()
							.filter(|e| e.id.eq(id) & e.entity_id.eq(cat.entity_id))
							.set(|e| e.sort_order, idx as i32)
							.run(db)
							.await;
					}
				}
			}
			let envs = Envelope::query().filter(|e| e.category_id.eq(cid)).order_by(|e| e.sort_order.asc()).all(db).await?;
			Ok(Some(encode_response(fmt, &envs.iter().map(envelope_json).collect::<Vec<_>>())))
		}
		("envelope", "delete") => {
			let id = parse_id::<Envelope>(v.get("envelopeId").and_then(Value::as_str).unwrap_or(""), "envelopeId")?;
			let env = Envelope::query().filter(|e| e.id.eq(id)).one(db).await?;
			let _ = state.require_entity(user_id, env.entity_id, RoleLevel::Editor).await?;
			env.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		// ---- ENVELOPE GOALS ----
		("envelopeGoal", "upsert") => {
			let env_id = parse_id::<Envelope>(v.get("envelopeId").and_then(Value::as_str).unwrap_or(""), "envelopeId")?;
			let env = Envelope::query().filter(|e| e.id.eq(env_id)).one(db).await?;
			let _ = state.require_entity(user_id, env.entity_id, RoleLevel::Editor).await?;
			let kind = v.get("kind").and_then(Value::as_str).unwrap_or("monthlyAllocation").to_owned();
			let amount_minor = v.get("amountMinor").and_then(Value::as_i64).unwrap_or(0);
			let target_date = v.get("targetDate").and_then(Value::as_str).map(parse_timestamp).transpose()?;
			let row = if let Some(mut existing) = EnvelopeGoal::query().filter(|g| g.envelope_id.eq(env_id)).first(db).await? {
				existing.kind = kind;
				existing.amount_minor = amount_minor;
				existing.target_date = target_date;
				existing.save(db).await?;
				existing
			} else {
				NewEnvelopeGoal {
					entity_id: env.entity_id,
					envelope_id: env_id,
					kind,
					amount_minor,
					target_date,
				}
				.insert(db)
				.await?
			};
			Ok(Some(encode_response(fmt, &goal_json(&row))))
		}
		("envelopeGoal", "list") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let rows = EnvelopeGoal::query().filter(|g| g.entity_id.eq(eid)).all(db).await?;
			Ok(Some(encode_response(fmt, &rows.iter().map(goal_json).collect::<Vec<_>>())))
		}
		("envelopeGoal", "delete") => {
			let env_id = parse_id::<Envelope>(v.get("envelopeId").and_then(Value::as_str).unwrap_or(""), "envelopeId")?;
			let env = Envelope::query().filter(|e| e.id.eq(env_id)).one(db).await?;
			let _ = state.require_entity(user_id, env.entity_id, RoleLevel::Editor).await?;
			if let Some(g) = EnvelopeGoal::query().filter(|g| g.envelope_id.eq(env_id)).first(db).await? {
				g.destroy(db).await?;
			}
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		// ---- BUDGET MONTH ----
		("budget", "getMonth") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let month = v
				.get("month")
				.and_then(Value::as_i64)
				.map(|m| m as i32)
				.unwrap_or_else(|| month_key_of(Utc::now().date_naive()));
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let out = build_budget_month_json(state, &entity, month).await?;
			Ok(Some(encode_response(fmt, &out)))
		}
		("budget", "setAllocations") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let month = v.get("month").and_then(Value::as_i64).unwrap_or(0) as i32;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			if let Some(items) = v.get("allocations").and_then(Value::as_array) {
				let mut seen = std::collections::HashSet::with_capacity(items.len());
				let mut parsed = Vec::with_capacity(items.len());
				for item in items {
					let env_id = parse_id::<Envelope>(
						item.get("envelopeId").and_then(Value::as_str).unwrap_or(""),
						"envelopeId",
					)?;
					if !seen.insert(env_id) {
						return Err(ApiError::validation("Duplicate envelope ID in setAllocations."));
					}
					let amount = item.get("allocatedMinor").and_then(Value::as_i64).unwrap_or(0);
					parsed.push((env_id, amount));
				}
				if !parsed.is_empty() {
					let existing_rows = MonthlyAllocation::query()
						.filter(|m| m.entity_id.eq(eid) & m.month.eq(month))
						.all(db)
						.await?;
					let mut existing_by_env: HashMap<Id<Envelope>, MonthlyAllocation> =
						existing_rows.into_iter().map(|r| (r.envelope_id, r)).collect();
					let mut to_delete: Vec<Id<MonthlyAllocation>> = Vec::new();
					let mut to_insert: Vec<MonthlyAllocation> = Vec::new();
					for (env_id, amount) in parsed {
						match (existing_by_env.remove(&env_id), amount) {
							(Some(row), 0) => to_delete.push(row.id),
							(Some(mut row), amt) if row.allocated_minor != amt => {
								row.allocated_minor = amt;
								row.save(db).await?;
							}
							(Some(_), _) | (None, 0) => {}
							(None, amt) => {
								to_insert.push(
									NewMonthlyAllocation {
										entity_id: eid,
										envelope_id: env_id,
										month,
										allocated_minor: amt,
									}
									.into_row(),
								);
							}
						}
					}
					if !to_delete.is_empty() {
						MonthlyAllocation::query()
							.filter(|m| m.id.in_list(to_delete))
							.delete(db)
							.await?;
					}
					if !to_insert.is_empty() {
						openbudget_db::insert_many_fast(db, to_insert).await?;
					}
				}
			}
			let out = build_budget_month_json(state, &entity, month).await?;
			Ok(Some(encode_response(fmt, &out)))
		}
		("budget", "moveMoney") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let month = v.get("month").and_then(Value::as_i64).unwrap_or(0) as i32;
			let amount = v.get("amountMinor").and_then(Value::as_i64).unwrap_or(0);
			if amount <= 0 {
				return Err(ApiError::validation("Move amount must be positive."));
			}
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let adjust = |env_id: Id<Envelope>, delta: i64| async move {
				if let Some(mut row) = MonthlyAllocation::query()
					.filter(|m| m.envelope_id.eq(env_id) & m.month.eq(month))
					.first(db)
					.await?
				{
					row.allocated_minor += delta;
					if row.allocated_minor == 0 {
						row.destroy(db).await?;
					} else {
						row.save(db).await?;
					}
				} else {
					NewMonthlyAllocation {
						entity_id: eid,
						envelope_id: env_id,
						month,
						allocated_minor: delta,
					}
					.insert(db)
					.await?;
				}
				Ok::<(), ApiError>(())
			};
			if let Some(from) = v.get("fromEnvelopeId").and_then(Value::as_str) {
				adjust(parse_id::<Envelope>(from, "fromEnvelopeId")?, -amount).await?;
			}
			if let Some(to) = v.get("toEnvelopeId").and_then(Value::as_str) {
				adjust(parse_id::<Envelope>(to, "toEnvelopeId")?, amount).await?;
			}
			let out = build_budget_month_json(state, &entity, month).await?;
			Ok(Some(encode_response(fmt, &out)))
		}
		// ---- RECURRING TRANSACTIONS ----
		("recurringTransaction", "list") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let rows = RecurringTransaction::query().filter(|r| r.entity_id.eq(eid)).order_by(|r| r.next_date.asc()).all(db).await?;
			Ok(Some(encode_response(fmt, &rows.iter().map(recurring_json).collect::<Vec<_>>())))
		}
		("recurringTransaction", "create") => {
			let input = v.get("input").unwrap_or(&v);
			let eid = parse_id::<Entity>(input.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let aid = parse_id::<Account>(input.get("accountId").and_then(Value::as_str).unwrap_or(""), "accountId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let row = NewRecurringTransaction {
				entity_id: eid,
				account_id: aid,
				payee_id: input.get("payeeId").and_then(Value::as_str).map(|s| parse_id::<Payee>(s, "payeeId")).transpose()?,
				envelope_id: input.get("envelopeId").and_then(Value::as_str).map(|s| parse_id::<Envelope>(s, "envelopeId")).transpose()?,
				description: input.get("description").and_then(Value::as_str).unwrap_or("Recurring").to_owned(),
				memo: input.get("memo").and_then(Value::as_str).map(str::to_owned),
				amount_minor: input.get("amountMinor").and_then(Value::as_i64).unwrap_or(0),
				frequency: input.get("frequency").and_then(Value::as_str).unwrap_or("monthly").to_owned(),
				next_date: parse_timestamp(input.get("nextDate").and_then(Value::as_str).unwrap_or("2026-12-15"))?,
				end_date: input.get("endDate").and_then(Value::as_str).map(parse_timestamp).transpose()?,
				is_active: true,
			}
			.insert(db)
			.await?;
			Ok(Some(encode_response(fmt, &recurring_json(&row))))
		}
		("recurringTransaction", "update") => {
			let input = v.get("input").unwrap_or(&v);
			let rid = parse_id::<RecurringTransaction>(input.get("recurringId").or_else(|| input.get("id")).and_then(Value::as_str).unwrap_or(""), "recurringId")?;
			let mut row = RecurringTransaction::query().filter(|r| r.id.eq(rid)).one(db).await?;
			let _ = state.require_entity(user_id, row.entity_id, RoleLevel::Editor).await?;
			if let Some(d) = input.get("description").and_then(Value::as_str) {
				row.description = d.to_owned();
			}
			if let Some(amt) = input.get("amountMinor").and_then(Value::as_i64) {
				row.amount_minor = amt;
			}
			if let Some(freq) = input.get("frequency").and_then(Value::as_str) {
				row.frequency = freq.to_owned();
			}
			if let Some(active) = input.get("isActive").and_then(Value::as_bool) {
				row.is_active = active;
			}
			row.save(db).await?;
			Ok(Some(encode_response(fmt, &recurring_json(&row))))
		}
		("recurringTransaction", "postDue" | "postOne") => {
			let rid = parse_id::<RecurringTransaction>(v.get("recurringId").and_then(Value::as_str).unwrap_or(""), "recurringId")?;
			let mut rec = RecurringTransaction::query().filter(|r| r.id.eq(rid)).one(db).await?;
			let _ = state.require_entity(user_id, rec.entity_id, RoleLevel::Editor).await?;
			let tx = NewTransaction {
				entity_id: rec.entity_id,
				account_id: rec.account_id,
				date: rec.next_date,
				amount_minor: rec.amount_minor,
				base_amount_minor: rec.amount_minor,
				fx_rate: "1".into(),
				fx_rate_date: rec.next_date,
				fx_rate_source: "identity".into(),
				kind: "standard".into(),
				status: "uncleared".into(),
				flag: None,
				payee_id: rec.payee_id,
				description: rec.description.clone(),
				memo: rec.memo.clone(),
				external_id: None,
				recurring_transaction_id: Some(rec.id),
				revision: 0,
			}
			.insert(db)
			.await?;
			if let Some(env_id) = rec.envelope_id {
				let _ = NewTransactionLine {
					transaction_id: tx.id,
					amount_minor: rec.amount_minor,
					base_amount_minor: rec.amount_minor,
					envelope_id: Some(env_id),
					ledger_account_id: None,
					tax_category_code: None,
					business_use_percent: None,
					sales_tax_minor: None,
					memo: None,
					sort_order: 0,
				}
				.insert(db)
				.await;
			}
			let next = step_recurrence(rec.next_date.date_naive(), &rec.frequency);
			rec.next_date = next.and_hms_opt(0, 0, 0).expect("midnight").and_utc();
			rec.save(db).await?;
			Ok(Some(encode_response(fmt, &transaction_json(&tx))))
		}
		("recurringTransaction", "delete") => {
			let rid = parse_id::<RecurringTransaction>(v.get("recurringId").and_then(Value::as_str).unwrap_or(""), "recurringId")?;
			let rec = RecurringTransaction::query().filter(|r| r.id.eq(rid)).one(db).await?;
			let _ = state.require_entity(user_id, rec.entity_id, RoleLevel::Editor).await?;
			rec.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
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
