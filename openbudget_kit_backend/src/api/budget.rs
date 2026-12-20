//! Core budgeting, entity, membership, settings, accounts, categories,
//! envelopes, goals, budget month fold, payees, transactions, rules,
//! recurring schedules, reports, and FX endpoints.

mod household;
mod peers;
mod register;
mod reports;

use std::collections::BTreeMap;
use std::collections::HashMap;

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::DateTime;
use chrono::NaiveDate;
use chrono::Utc;
use openbudget_core::budgeting::EnvelopeMonthAmounts;
use openbudget_core::budgeting::fold_envelope_month_range;
use openbudget_core::budgeting::fold_envelope_months;
use openbudget_core::budgeting::month_key_of;
use openbudget_core::budgeting::next_month;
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
use openbudget_db::FxRate;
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
	pub ready_to_assign_minor: i64,
	pub total_allocated_minor: i64,
	pub total_activity_minor: i64,
	pub total_available_minor: i64,
	pub overspent_cash_minor: i64,
	pub overspent_credit_minor: i64,
	pub assigned_in_future_minor: i64,
	pub overspent_last_month_minor: i64,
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

/// Computes typed `BudgetMonthResponse` for `(entity, month)` using concurrent
/// queries (`tokio::try_join!`), SQL pushdown aggregation for on-budget activity,
/// and the pure Rust single-pass envelope fold.
pub async fn build_budget_month_json(
	state: &BackendState,
	entity: &Entity,
	month: i32,
) -> Result<BudgetMonthResponse, ApiError> {
	let db = &state.db;
	let eid = entity.id;
	let (categories, envelopes, goals, allocations, activity_aggs) = tokio::try_join!(
		Category::query()
			.filter(|c| c.entity_id.eq(eid))
			.order_by(|c| c.sort_order.asc())
			.all(db),
		Envelope::query()
			.filter(|e| e.entity_id.eq(eid))
			.order_by(|e| e.sort_order.asc())
			.all(db),
		EnvelopeGoal::query().filter(|g| g.entity_id.eq(eid)).all(db),
		MonthlyAllocation::query()
			.filter(|m| m.entity_id.eq(eid))
			.all(db),
		crate::api::sql_agg::envelope_activity_and_flows(db, eid, true, false),
	)?;

	let mut env_id_strs: HashMap<Id<Envelope>, String> = HashMap::with_capacity(envelopes.len());
	let mut env_sparse: HashMap<String, BTreeMap<i32, EnvelopeMonthAmounts>> =
		HashMap::with_capacity(envelopes.len());
	for env in &envelopes {
		let key = env.id.to_string();
		env_id_strs.insert(env.id, key.clone());
		env_sparse.insert(key, BTreeMap::new());
	}
	for alloc in &allocations {
		let key = env_id_strs
			.entry(alloc.envelope_id)
			.or_insert_with(|| alloc.envelope_id.to_string());
		let entry = env_sparse
			.entry(key.clone())
			.or_default()
			.entry(alloc.month)
			.or_default();
		entry.allocated_minor += alloc.allocated_minor;
	}

	let mut flows: BTreeMap<i32, i64> = BTreeMap::new();
	for (env_opt, m, amount) in activity_aggs {
		if let Some(env_id) = env_opt {
			let key = env_id_strs
				.entry(env_id)
				.or_insert_with(|| env_id.to_string());
			let entry = env_sparse
				.entry(key.clone())
				.or_default()
				.entry(m)
				.or_default();
			entry.activity_minor += amount;
		} else {
			*flows.entry(m).or_insert(0) += amount;
		}
	}

	let folded = fold_envelope_months(month, &env_sparse, &flows)
		.map_err(ApiError::validation)?;
	let goal_by_env: HashMap<Id<Envelope>, &EnvelopeGoal> =
		goals.iter().map(|g| (g.envelope_id, g)).collect();

	let mut overspent_cash = 0i64;
	let env_months: Vec<EnvelopeMonthWire> = envelopes
		.iter()
		.map(|env| {
			let key = env_id_strs
				.get(&env.id)
				.map(String::as_str)
				.unwrap_or("");
			let bal = folded.envelopes.get(key).copied().unwrap_or_default();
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
				underfunded_minor: underfunded,
			}
		})
		.collect();

	Ok(BudgetMonthResponse {
		entity_id: entity.id.to_string(),
		month,
		currency_code: entity.base_currency_code.clone(),
		summary: BudgetMonthSummaryWire {
			ready_to_assign_minor: folded.ready_to_assign_minor,
			total_allocated_minor: folded.allocated_minor,
			total_activity_minor: folded.activity_minor,
			total_available_minor: folded.available_minor,
			overspent_cash_minor: overspent_cash,
			overspent_credit_minor: 0,
			assigned_in_future_minor: folded.assigned_in_future_minor,
			overspent_last_month_minor: folded.overspent_last_month_minor,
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
				let now = leptoskit_db::now();
				let _ = NewTransaction {
					entity_id: eid,
					account_id: account.id,
					date: now,
					amount_minor: opening,
					base_amount_minor: opening,
					fx_rate: "1".into(),
					fx_rate_date: now,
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
			let mut acc = Account::query().filter(|a| a.id.eq(aid)).one(db).await?;
			let _ = state.require_entity(user_id, acc.entity_id, RoleLevel::Editor).await?;
			let date = parse_timestamp(v.get("valuationDate").and_then(Value::as_str).unwrap_or(""))?;
			let value_minor = v.get("valueMinor").and_then(Value::as_i64).unwrap_or(0);
			let row = NewAccountValuation {
				account_id: aid,
				valuation_date: date,
				value_minor,
				source: v.get("source").and_then(Value::as_str).unwrap_or("manual").to_owned(),
				note: v.get("note").and_then(Value::as_str).map(str::to_owned),
			}
			.insert(db)
			.await?;
			acc.balance_minor = value_minor;
			acc.save(db).await?;
			Ok(Some(encode_response(fmt, &json!({"id": row.id.to_string(), "accountId": aid.to_string(), "valuationDate": row.valuation_date.to_rfc3339(), "valueMinor": row.value_minor, "source": row.source, "note": row.note}))))
		}
		("account", "deleteValuation") => {
			let vid = parse_id::<AccountValuation>(v.get("valuationId").and_then(Value::as_str).unwrap_or(""), "valuationId")?;
			let row = AccountValuation::query().filter(|x| x.id.eq(vid)).one(db).await?;
			let acc = Account::query().filter(|a| a.id.eq(row.account_id)).one(db).await?;
			let _ = state.require_entity(user_id, acc.entity_id, RoleLevel::Editor).await?;
			row.destroy(db).await?;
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
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let cid = parse_id::<Category>(v.get("categoryId").and_then(Value::as_str).unwrap_or(""), "categoryId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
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
		// ---- PAYEES ----
		("payee", "list") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let payees = Payee::query().filter(|p| p.entity_id.eq(eid)).order_by(|p| p.name.asc()).all(db).await?;
			Ok(Some(encode_response(fmt, &payees.iter().map(payee_json).collect::<Vec<_>>())))
		}
		("payee", "create") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let name = v.get("name").and_then(Value::as_str).unwrap_or("").trim().to_owned();
			if name.is_empty() {
				return Err(ApiError::validation("Payee name is required."));
			}
			let p = if let Some(existing) = Payee::query().filter(|p| p.entity_id.eq(eid) & p.name.eq(name.clone())).first(db).await? {
				existing
			} else {
				NewPayee { entity_id: eid, name }.insert(db).await?
			};
			Ok(Some(encode_response(fmt, &payee_json(&p))))
		}
		("payee", "get") => {
			let id = parse_id::<Payee>(v.get("payeeId").and_then(Value::as_str).unwrap_or(""), "payeeId")?;
			let p = Payee::query().filter(|p| p.id.eq(id)).one(db).await?;
			let _ = state.require_entity(user_id, p.entity_id, RoleLevel::Viewer).await?;
			Ok(Some(encode_response(fmt, &payee_json(&p))))
		}
		("payee", "update") => {
			let id = parse_id::<Payee>(v.get("payeeId").and_then(Value::as_str).unwrap_or(""), "payeeId")?;
			let mut p = Payee::query().filter(|p| p.id.eq(id)).one(db).await?;
			let _ = state.require_entity(user_id, p.entity_id, RoleLevel::Editor).await?;
			if let Some(name) = v.get("name").and_then(Value::as_str) {
				p.name = name.trim().to_owned();
			}
			p.save(db).await?;
			Ok(Some(encode_response(fmt, &payee_json(&p))))
		}
		("payee", "lastUsedEnvelopeId") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let pid = parse_id::<Payee>(v.get("payeeId").and_then(Value::as_str).unwrap_or(""), "payeeId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let rule = TransactionRule::query().filter(|r| r.payee_id.eq(pid) & r.enabled.eq(true)).first(db).await?;
			if let Some(r) = rule {
				return Ok(Some(encode_response(fmt, &Some(r.envelope_id.to_string()))));
			}
			let last_tx = Transaction::query()
				.filter(|t| t.entity_id.eq(eid) & t.payee_id.eq(Some(pid)))
				.order_by(|t| t.date.desc())
				.first(db)
				.await?;
			let env_id = if let Some(tx) = last_tx {
				TransactionLine::query()
					.filter(|l| l.transaction_id.eq(tx.id))
					.first(db)
					.await?
					.and_then(|l| l.envelope_id.map(|id| id.to_string()))
			} else {
				None
			};
			Ok(Some(encode_response(fmt, &env_id)))
		}
		("payee", "merge") => {
			let from_id = parse_id::<Payee>(v.get("sourcePayeeId").and_then(Value::as_str).unwrap_or(""), "sourcePayeeId")?;
			let into_id = parse_id::<Payee>(v.get("targetPayeeId").and_then(Value::as_str).unwrap_or(""), "targetPayeeId")?;
			let from = Payee::query().filter(|p| p.id.eq(from_id)).one(db).await?;
			let into = Payee::query().filter(|p| p.id.eq(into_id)).one(db).await?;
			let _ = state.require_entity(user_id, from.entity_id, RoleLevel::Editor).await?;
			Transaction::update()
				.filter(|t| t.payee_id.eq(Some(from_id)))
				.set(|t| t.payee_id, Some(into_id))
				.run(db)
				.await?;
			from.destroy(db).await?;
			Ok(Some(encode_response(fmt, &payee_json(&into))))
		}
		("payee", "delete") => {
			let id = parse_id::<Payee>(v.get("payeeId").and_then(Value::as_str).unwrap_or(""), "payeeId")?;
			let p = Payee::query().filter(|p| p.id.eq(id)).one(db).await?;
			let _ = state.require_entity(user_id, p.entity_id, RoleLevel::Editor).await?;
			p.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		// ---- TRANSACTIONS ----
		("transaction", "list") => {
			let query = v.get("query").unwrap_or(&v);
			let eid = parse_id::<Entity>(query.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let limit = query.get("limit").and_then(Value::as_u64).unwrap_or(100).clamp(1, 500);
			let account_filter = query.get("accountId").and_then(Value::as_str).map(|s| parse_id::<Account>(s, "accountId")).transpose()?;
			let from_date = query.get("fromDate").and_then(Value::as_str).map(parse_timestamp).transpose()?;
			let to_date = query.get("toDate").and_then(Value::as_str).map(parse_timestamp).transpose()?;
			let search = query.get("search").and_then(Value::as_str).map(|s| s.to_lowercase());

			let mut q = Transaction::query().filter(|t| t.entity_id.eq(eid));
			if let Some(aid) = account_filter {
				q = q.filter(|t| t.account_id.eq(aid));
			}
			if let Some(from) = from_date {
				q = q.filter(|t| t.date.gte(from));
			}
			if let Some(to) = to_date {
				q = q.filter(|t| t.date.lte(to));
			}
			let (txs, accounts, payees) = tokio::try_join!(
				q.order_by(|t| t.date.desc()).limit(limit).all(db),
				Account::query().filter(|a| a.entity_id.eq(eid)).all(db),
				Payee::query().filter(|p| p.entity_id.eq(eid)).all(db),
			)?;

			let tx_ids: Vec<Id<Transaction>> = txs.iter().map(|t| t.id).collect();
			let mut peers = peers::for_register(db, eid, &tx_ids).await?;
			let mut lines_by_tx: HashMap<Id<Transaction>, Vec<TransactionLine>> = HashMap::new();
			for chunk in tx_ids.chunks(500) {
				let rows = TransactionLine::query()
					.filter(|l| l.transaction_id.in_list(chunk.to_vec()))
					.order_by(|l| l.sort_order.asc())
					.all(db)
					.await?;
				for l in rows {
					lines_by_tx.entry(l.transaction_id).or_default().push(l);
				}
			}

			let acc_map: HashMap<Id<Account>, &Account> = accounts.iter().map(|a| (a.id, a)).collect();
			let payee_map: HashMap<Id<Payee>, &str> = payees.iter().map(|p| (p.id, p.name.as_str())).collect();

			let mut items = Vec::with_capacity(txs.len());
			for t in &txs {
				let payee_name = t.payee_id.and_then(|pid| payee_map.get(&pid).copied());
				if let Some(needle) = &search {
					let hit = t.description.to_lowercase().contains(needle)
						|| t.memo.as_deref().unwrap_or("").to_lowercase().contains(needle)
						|| payee_name.unwrap_or("").to_lowercase().contains(needle);
					if !hit {
						continue;
					}
				}
				let acc = acc_map.get(&t.account_id);
				let lines = lines_by_tx
					.get(&t.id)
					.map(|ls| ls.iter().map(transaction_line_json).collect::<Vec<_>>())
					.unwrap_or_default();
				items.push(TransactionListItemWire {
					transaction: transaction_json(t),
					account_currency_code: acc
						.map(|a| a.currency_code.clone())
						.unwrap_or_else(|| "GBP".to_owned()),
					account_name: acc
						.map(|a| a.name.clone())
						.unwrap_or_else(|| "Account".to_owned()),
					payee_name: payee_name.map(str::to_owned),
					transfer_peer: peers.remove(&t.id),
					lines,
				});
			}

			Ok(Some(encode_response(
				fmt,
				&TransactionListResponse {
					items,
					next_cursor: None,
				},
			)))
		}
		("transaction", "get") => {
			let tid = parse_id::<Transaction>(v.get("transactionId").and_then(Value::as_str).unwrap_or(""), "transactionId")?;
			let t = Transaction::query().filter(|t| t.id.eq(tid)).one(db).await?;
			let _ = state.require_entity(user_id, t.entity_id, RoleLevel::Viewer).await?;
			let (acc, lines, payee) = tokio::try_join!(
				Account::query().filter(|a| a.id.eq(t.account_id) & a.entity_id.eq(t.entity_id)).one(db),
				TransactionLine::query().filter(|l| l.transaction_id.eq(tid)).order_by(|l| l.sort_order.asc()).all(db),
				async {
					if let Some(pid) = t.payee_id {
						Payee::query().filter(|p| p.id.eq(pid) & p.entity_id.eq(t.entity_id)).first(db).await
					} else {
						Ok(None)
					}
				},
			)?;
			Ok(Some(encode_response(
				fmt,
				&TransactionListItemWire {
					transaction: transaction_json(&t),
					account_currency_code: acc.currency_code,
					account_name: acc.name,
					payee_name: payee.map(|p| p.name),
					transfer_peer: peers::for_register(db, t.entity_id, &[tid]).await?.remove(&tid),
					lines: lines.iter().map(transaction_line_json).collect(),
				},
			)))
		}
		("transaction", "create") => {
			let input = v.get("input").unwrap_or(&v);
			let eid = parse_id::<Entity>(input.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let aid = parse_id::<Account>(input.get("accountId").and_then(Value::as_str).unwrap_or(""), "accountId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let mut acc = Account::query().filter(|a| a.id.eq(aid) & a.entity_id.eq(eid)).one(db).await?;
			let date = input
				.get("date")
				.and_then(Value::as_str)
				.map(parse_timestamp)
				.transpose()?
				.unwrap_or_else(leptoskit_db::now);
			let amount_minor = input.get("amountMinor").and_then(Value::as_i64).unwrap_or(0);
			let base_amount_minor = input.get("baseAmountMinor").and_then(Value::as_i64).unwrap_or(amount_minor);
			let payee_id = if let Some(pid) = input.get("payeeId").and_then(Value::as_str) {
				Some(parse_id::<Payee>(pid, "payeeId")?)
			} else if let Some(pname) = input.get("payeeName").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
				let p = if let Some(existing) = Payee::query().filter(|p| p.entity_id.eq(eid) & p.name.eq(pname.to_owned())).first(db).await? {
					existing
				} else {
					NewPayee { entity_id: eid, name: pname.to_owned() }.insert(db).await?
				};
				Some(p.id)
			} else {
				None
			};

			let tx_row = NewTransaction {
				entity_id: eid,
				account_id: aid,
				date,
				amount_minor,
				base_amount_minor,
				fx_rate: "1".into(),
				fx_rate_date: date,
				fx_rate_source: "identity".into(),
				kind: input.get("kind").and_then(Value::as_str).unwrap_or("standard").to_owned(),
				status: input.get("status").and_then(Value::as_str).unwrap_or("uncleared").to_owned(),
				flag: input.get("flag").and_then(Value::as_str).map(str::to_owned),
				payee_id,
				description: input.get("description").and_then(Value::as_str).unwrap_or("").to_owned(),
				memo: input.get("memo").and_then(Value::as_str).map(str::to_owned),
				external_id: input.get("externalId").and_then(Value::as_str).map(str::to_owned),
				recurring_transaction_id: None,
				revision: 0,
			}
			.insert(db)
			.await?;

			let mut created_lines = Vec::new();
			if let Some(lines) = input.get("lines").and_then(Value::as_array) {
				let to_insert: Vec<TransactionLine> = lines
					.iter()
					.enumerate()
					.map(|(idx, l)| {
						let l_amt = l.get("amountMinor").and_then(Value::as_i64).unwrap_or(amount_minor);
						NewTransactionLine {
							transaction_id: tx_row.id,
							amount_minor: l_amt,
							base_amount_minor: l.get("baseAmountMinor").and_then(Value::as_i64).unwrap_or(l_amt),
							envelope_id: l.get("envelopeId").and_then(Value::as_str).and_then(|s| parse_id::<Envelope>(s, "envelopeId").ok()),
							ledger_account_id: l.get("ledgerAccountId").and_then(Value::as_str).and_then(|s| Uuid::parse_str(s).ok()),
							tax_category_code: l.get("taxCategoryCode").and_then(Value::as_str).map(str::to_owned),
							business_use_percent: l.get("businessUsePercent").and_then(Value::as_i64).map(|x| x as i32),
							sales_tax_minor: l.get("salesTaxMinor").and_then(Value::as_i64),
							memo: l.get("memo").and_then(Value::as_str).map(str::to_owned),
							sort_order: idx as i32,
						}
						.into_row()
					})
					.collect();
				created_lines = openbudget_db::insert_many_fast(db, to_insert).await?;
			} else if let Some(env_id) = input.get("envelopeId").and_then(Value::as_str) {
				let line = NewTransactionLine {
					transaction_id: tx_row.id,
					amount_minor,
					base_amount_minor,
					envelope_id: Some(parse_id::<Envelope>(env_id, "envelopeId")?),
					ledger_account_id: None,
					tax_category_code: None,
					business_use_percent: None,
					sales_tax_minor: None,
					memo: None,
					sort_order: 0,
				}
				.insert(db)
				.await?;
				created_lines.push(line);
			}

			acc.balance_minor += amount_minor;
			acc.save(db).await?;

			Ok(Some(encode_response(
				fmt,
				&TransactionListItemWire {
					transaction: transaction_json(&tx_row),
					account_currency_code: acc.currency_code,
					account_name: acc.name,
					payee_name: input
						.get("payeeName")
						.and_then(Value::as_str)
						.map(str::to_owned),
					transfer_peer: None,
					lines: created_lines.iter().map(transaction_line_json).collect(),
				},
			)))
		}
		("transaction", "update") => {
			let input = v.get("input").unwrap_or(&v);
			let tid = parse_id::<Transaction>(
				input.get("transactionId").or_else(|| input.get("id")).and_then(Value::as_str).unwrap_or(""),
				"transactionId",
			)?;
			let mut tx = Transaction::query().filter(|t| t.id.eq(tid)).one(db).await?;
			let _ = state.require_entity(user_id, tx.entity_id, RoleLevel::Editor).await?;
			let old_amount = tx.amount_minor;
			if let Some(amt) = input.get("amountMinor").and_then(Value::as_i64) {
				tx.amount_minor = amt;
				tx.base_amount_minor = input.get("baseAmountMinor").and_then(Value::as_i64).unwrap_or(amt);
			}
			if let Some(d) = input.get("date").and_then(Value::as_str) {
				tx.date = parse_timestamp(d)?;
			}
			if let Some(desc) = input.get("description").and_then(Value::as_str) {
				tx.description = desc.to_owned();
			}
			if let Some(memo) = input.get("memo").and_then(Value::as_str) {
				tx.memo = Some(memo.to_owned());
			}
			if let Some(status) = input.get("status").and_then(Value::as_str) {
				tx.status = status.to_owned();
			}
			if let Some(flag) = input.get("flag").and_then(Value::as_str) {
				tx.flag = Some(flag.to_owned());
			}
			tx.revision += 1;
			tx.save(db).await?;
			if tx.amount_minor != old_amount {
				let mut acc = Account::query().filter(|a| a.id.eq(tx.account_id)).one(db).await?;
				acc.balance_minor += tx.amount_minor - old_amount;
				acc.save(db).await?;
			}
			let acc = Account::query().filter(|a| a.id.eq(tx.account_id)).one(db).await?;
			let lines = TransactionLine::query().filter(|l| l.transaction_id.eq(tid)).all(db).await?;
			Ok(Some(encode_response(
				fmt,
				&TransactionListItemWire {
					transaction: transaction_json(&tx),
					account_currency_code: acc.currency_code,
					account_name: acc.name,
					payee_name: None,
					transfer_peer: None,
					lines: lines.iter().map(transaction_line_json).collect(),
				},
			)))
		}
		("transaction", "delete") => {
			let tid = parse_id::<Transaction>(v.get("transactionId").and_then(Value::as_str).unwrap_or(""), "transactionId")?;
			let tx = Transaction::query().filter(|t| t.id.eq(tid)).one(db).await?;
			let _ = state.require_entity(user_id, tx.entity_id, RoleLevel::Editor).await?;
			let mut acc = Account::query().filter(|a| a.id.eq(tx.account_id)).one(db).await?;
			acc.balance_minor -= tx.amount_minor;
			acc.save(db).await?;
			tx.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		("transaction", "setStatus") => {
			let tid = parse_id::<Transaction>(v.get("transactionId").and_then(Value::as_str).unwrap_or(""), "transactionId")?;
			let mut tx = Transaction::query().filter(|t| t.id.eq(tid)).one(db).await?;
			let _ = state.require_entity(user_id, tx.entity_id, RoleLevel::Editor).await?;
			tx.status = v.get("status").and_then(Value::as_str).unwrap_or("cleared").to_owned();
			tx.save(db).await?;
			Ok(Some(encode_response(fmt, &transaction_json(&tx))))
		}
		("transaction", "bulkSetStatus") => {
			let status = v.get("status").and_then(Value::as_str).unwrap_or("cleared").to_owned();
			let mut count = 0usize;
			if let Some(ids) = v.get("transactionIds").and_then(Value::as_array) {
				let parsed_ids: Vec<Id<Transaction>> = ids
					.iter()
					.filter_map(|raw| raw.as_str().and_then(|s| parse_id::<Transaction>(s, "transactionId").ok()))
					.collect();
				let mut allowed_entities: HashMap<Id<Entity>, bool> = HashMap::new();
				let mut allowed_ids: Vec<Id<Transaction>> = Vec::with_capacity(parsed_ids.len());
				for chunk in parsed_ids.chunks(500) {
					let txs = Transaction::query()
						.filter(|t| t.id.in_list(chunk.to_vec()))
						.all(db)
						.await?;
					for tx in txs {
						let ok = match allowed_entities.get(&tx.entity_id) {
							Some(&cached) => cached,
							None => {
								let perm = state
									.require_entity(user_id, tx.entity_id, RoleLevel::Editor)
									.await
									.is_ok();
								allowed_entities.insert(tx.entity_id, perm);
								perm
							}
						};
						if ok {
							allowed_ids.push(tx.id);
						}
					}
				}
				for chunk in allowed_ids.chunks(500) {
					let updated = Transaction::update()
						.filter(|t| t.id.in_list(chunk.to_vec()))
						.set(|t| t.status, status.clone())
						.run(db)
						.await?;
					count += updated as usize;
				}
			}
			Ok(Some(encode_response(fmt, &json!({ "updatedCount": count }))))
		}
		("transaction", "createTransfer") => {
			let input = v.get("input").unwrap_or(&v);
			let from_aid = parse_id::<Account>(input.get("fromAccountId").and_then(Value::as_str).unwrap_or(""), "fromAccountId")?;
			let to_aid = parse_id::<Account>(input.get("toAccountId").and_then(Value::as_str).unwrap_or(""), "toAccountId")?;
			let mut from_acc = Account::query().filter(|a| a.id.eq(from_aid)).one(db).await?;
			let mut to_acc = Account::query().filter(|a| a.id.eq(to_aid)).one(db).await?;
			let _ = state.require_entity(user_id, from_acc.entity_id, RoleLevel::Editor).await?;
			let _ = state.require_entity(user_id, to_acc.entity_id, RoleLevel::Editor).await?;
			let amount = input.get("amountMinor").and_then(Value::as_i64).unwrap_or(0).abs();
			let to_amount = input.get("toAmountMinor").and_then(Value::as_i64).unwrap_or(amount).abs();
			let date = input.get("date").and_then(Value::as_str).map(parse_timestamp).transpose()?.unwrap_or_else(leptoskit_db::now);
			let memo = input.get("memo").and_then(Value::as_str).map(str::to_owned);
			let out_tx = NewTransaction {
				entity_id: from_acc.entity_id,
				account_id: from_aid,
				date,
				amount_minor: -amount,
				base_amount_minor: -amount,
				fx_rate: "1".into(),
				fx_rate_date: date,
				fx_rate_source: "identity".into(),
				kind: "standard".into(),
				status: "cleared".into(),
				flag: None,
				payee_id: None,
				description: format!("Transfer to {}", to_acc.name),
				memo: memo.clone(),
				external_id: None,
				recurring_transaction_id: None,
				revision: 0,
			}
			.insert(db)
			.await?;
			let in_tx = NewTransaction {
				entity_id: to_acc.entity_id,
				account_id: to_aid,
				date,
				amount_minor: to_amount,
				base_amount_minor: to_amount,
				fx_rate: "1".into(),
				fx_rate_date: date,
				fx_rate_source: "identity".into(),
				kind: "standard".into(),
				status: "cleared".into(),
				flag: None,
				payee_id: None,
				description: format!("Transfer from {}", from_acc.name),
				memo,
				external_id: None,
				recurring_transaction_id: None,
				revision: 0,
			}
			.insert(db)
			.await?;
			let xfer = NewTransfer {
				from_transaction_id: out_tx.id,
				to_transaction_id: in_tx.id,
			}
			.insert(db)
			.await?;
			from_acc.balance_minor -= amount;
			to_acc.balance_minor += to_amount;
			from_acc.save(db).await?;
			to_acc.save(db).await?;
			Ok(Some(encode_response(
				fmt,
				&CreateTransferWire {
					id: xfer.id.to_string(),
					from_transaction: transaction_json(&out_tx),
					to_transaction: transaction_json(&in_tx),
				},
			)))
		}
		// ---- TRANSACTION RULES ----
		("transactionRule", "list") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let rules = TransactionRule::query().filter(|r| r.entity_id.eq(eid)).all(db).await?;
			let out: Vec<Value> = rules
				.into_iter()
				.map(|r| json!({"id": r.id.to_string(), "entityId": r.entity_id.to_string(), "payeeId": r.payee_id.to_string(), "envelopeId": r.envelope_id.to_string(), "enabled": r.enabled}))
				.collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("transactionRule", "upsert") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let pid = parse_id::<Payee>(v.get("payeeId").and_then(Value::as_str).unwrap_or(""), "payeeId")?;
			let env_id = parse_id::<Envelope>(v.get("envelopeId").and_then(Value::as_str).unwrap_or(""), "envelopeId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let row = if let Some(mut existing) = TransactionRule::query().filter(|r| r.payee_id.eq(pid)).first(db).await? {
				existing.envelope_id = env_id;
				existing.enabled = v.get("enabled").and_then(Value::as_bool).unwrap_or(true);
				existing.save(db).await?;
				existing
			} else {
				NewTransactionRule { entity_id: eid, payee_id: pid, envelope_id: env_id, enabled: true }.insert(db).await?
			};
			Ok(Some(encode_response(fmt, &json!({"id": row.id.to_string(), "entityId": eid.to_string(), "payeeId": pid.to_string(), "envelopeId": env_id.to_string(), "enabled": row.enabled}))))
		}
		("transactionRule", "delete") => {
			let rid = parse_id::<TransactionRule>(v.get("ruleId").and_then(Value::as_str).unwrap_or(""), "ruleId")?;
			let row = TransactionRule::query().filter(|r| r.id.eq(rid)).one(db).await?;
			let _ = state.require_entity(user_id, row.entity_id, RoleLevel::Editor).await?;
			row.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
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
		// ---- REPORTS ----
		("report", "spending") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let from = v.get("from").and_then(Value::as_str).map(parse_timestamp).transpose()?;
			let to = v.get("to").and_then(Value::as_str).map(parse_timestamp).transpose()?;
			let ((total_inflow, total_outflow), spent_rows, envelopes) = tokio::try_join!(
				crate::api::sql_agg::spending_inflow_outflow(db, eid, from, to, false),
				crate::api::sql_agg::spending_by_envelope(db, eid, from, to),
				Envelope::query().filter(|e| e.entity_id.eq(eid)).all(db),
			)?;
			let env_names: HashMap<Id<Envelope>, &str> =
				envelopes.iter().map(|e| (e.id, e.name.as_str())).collect();
			let mut by_env: BTreeMap<String, i64> = BTreeMap::new();
			for (env_id, spent_minor) in spent_rows {
				let name = env_id
					.and_then(|id| env_names.get(&id).copied())
					.unwrap_or("Uncategorised")
					.to_owned();
				*by_env.entry(name).or_insert(0) += spent_minor;
			}
			let categories: Vec<Value> = by_env
				.into_iter()
				.map(|(name, total_minor)| json!({ "name": name, "spentMinor": total_minor }))
				.collect();
			Ok(Some(encode_response(
				fmt,
				&json!({
					"entityId": entity.id.to_string(),
					"currencyCode": entity.base_currency_code,
					"totalInflowMinor": total_inflow,
					"totalOutflowMinor": total_outflow,
					"netMinor": total_inflow - total_outflow,
					"byEnvelope": categories,
				}),
			)))
		}
		("report", "netWorthHistory") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let accounts = Account::query().filter(|a| a.entity_id.eq(eid)).all(db).await?;
			let assets: i64 = accounts.iter().filter(|a| a.balance_minor > 0).map(|a| a.balance_minor).sum();
			let debts: i64 = accounts.iter().filter(|a| a.balance_minor < 0).map(|a| a.balance_minor.abs()).sum();
			let cur = month_key_of(Utc::now().date_naive());
			Ok(Some(encode_response(
				fmt,
				&json!({
					"entityId": entity.id.to_string(),
					"currencyCode": entity.base_currency_code,
					"points": [{
						"month": cur,
						"assetsMinor": assets,
						"debtsMinor": debts,
						"netWorthMinor": assets - debts,
					}],
				}),
			)))
		}
		("report", "monthSummaries") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let to_month = v.get("toMonth").and_then(Value::as_i64).map(|x| x as i32).unwrap_or_else(|| month_key_of(Utc::now().date_naive()));
			let from_month = v.get("fromMonth").and_then(Value::as_i64).map(|x| x as i32).unwrap_or(to_month);
			let (allocs, flows) = tokio::try_join!(
				MonthlyAllocation::query().filter(|m| m.entity_id.eq(eid)).all(db),
				crate::api::sql_agg::monthly_flows_for_entity(db, eid),
			)?;
			let mut env_sparse: HashMap<String, BTreeMap<i32, EnvelopeMonthAmounts>> = HashMap::new();
			let mut env_keys: HashMap<Id<Envelope>, String> = HashMap::new();
			for a in allocs {
				let key = env_keys
					.entry(a.envelope_id)
					.or_insert_with(|| a.envelope_id.to_string());
				env_sparse
					.entry(key.clone())
					.or_default()
					.entry(a.month)
					.or_default()
					.allocated_minor += a.allocated_minor;
			}
			let range = fold_envelope_month_range(from_month, to_month, &env_sparse, &flows)
				.map_err(ApiError::validation)?;
			let mut items = Vec::new();
			let mut m = from_month;
			loop {
				let totals = range.months.get(&m).copied().unwrap_or_default();
				items.push(json!({
					"month": m,
					"allocatedMinor": totals.allocated_minor,
					"activityMinor": totals.activity_minor,
					"availableMinor": totals.available_minor,
					"readyToAssignMinor": totals.ready_to_assign_minor,
				}));
				if m == to_month {
					break;
				}
				m = next_month(m);
			}
			Ok(Some(encode_response(
				fmt,
				&json!({
					"entityId": entity.id.to_string(),
					"currencyCode": entity.base_currency_code,
					"months": items,
				}),
			)))
		}
		// ---- FX RATES ----
		("fxRate", "getRate" | "list") => {
			let ccy = v.get("currencyCode").and_then(Value::as_str).unwrap_or("USD").to_uppercase();
			let today = Utc::now().date_naive().format("%Y-%m-%d").to_string();
			if let Ok(cache) = state.fx_cache.read()
				&& let Some(rate) = cache.get(&(ccy.clone(), today.clone()))
			{
				return Ok(Some(encode_response(
					fmt,
					&json!({ "currencyCode": ccy, "rate": rate, "rateDate": today, "provider": "cache" }),
				)));
			}
			let row = FxRate::query()
				.filter(|f| f.currency_code.eq(ccy.clone()))
				.order_by(|f| f.rate_date.desc())
				.first(db)
				.await?;
			let rate = row.map(|r| r.rate).unwrap_or_else(|| "1".to_owned());
			if let Ok(mut cache) = state.fx_cache.write() {
				cache.insert((ccy.clone(), today.clone()), rate.clone());
			}
			Ok(Some(encode_response(
				fmt,
				&json!({ "currencyCode": ccy, "rate": rate, "rateDate": today, "provider": "leptoskit_db" }),
			)))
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
