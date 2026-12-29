//! Entity lifecycle, home-screen summaries and the portable export, ported
//! from the retired `EntityService`, `EntitySummaryService` and
//! `EntityEndpoint`.
//!
//! Native keeps one deliberate difference: a company is created in ledger
//! mode with the starter chart of accounts (the retired server created
//! every entity in envelope mode and seeded the chart later).

use std::collections::HashMap;
use std::collections::HashSet;

use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Account;
use openbudget_db::AgentProposal;
use openbudget_db::Category;
use openbudget_db::Connection;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewEntity;
use openbudget_db::Payee;
use openbudget_db::RecurringTransaction;
use openbudget_db::Timestamp;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_money::currency_for_code;
use openbudget_money::normalize_currency_code;
use serde::Serialize;
use serde_json::json;

use super::access;
use crate::api::state::RoleLevel;
use super::args::Args;
use super::clock;
use super::countries::COUNTRIES;
use super::country;
use super::facts;
use super::fx;
use super::locks;
use super::plan;
use super::recurring;
use super::settings;
use super::tax_countries;
use crate::api::budget::EntityWire;
use crate::api::budget::entity_json;
use crate::api::codec::ApiError;
use crate::api::reads;
use crate::api::state::BackendState;

/// The entity kinds the API accepts.
const KINDS: &[&str] = &["individual", "soleTrader", "company"];

/// Normalises `raw` and returns it when OpenBudget supports the currency.
pub(super) fn require_currency(raw: &str) -> Result<String, ApiError> {
	let code = normalize_currency_code(raw);
	if currency_for_code(&code).is_none() {
		return Err(ApiError::validation(format!(
			"Unsupported currency: {}",
			raw.trim()
		)));
	}
	Ok(code)
}

/// The fiscal year end a new entity gets when the caller names none: a
/// company's statutory default, or the day before an individual's tax year
/// starts, or 31 December.
pub(super) fn default_fiscal_year_end(country: &str, kind: &str) -> (i32, i32) {
	let Some(row) = COUNTRIES.iter().find(|row| row.code == country) else {
		return (12, 31);
	};
	let end = if kind == "company" {
		row.company_year_end
	} else {
		row.individual_year_start.map(day_before)
	};
	end.map_or((12, 31), |(m, d)| (m as i32, d as i32))
}

/// The day before `(month, day)` in a non-leap year.
fn day_before((month, day): (u32, u32)) -> (u32, u32) {
	if day > 1 {
		return (month, day - 1);
	}
	let previous = if month == 1 { 12 } else { month - 1 };
	let last = match previous {
		2 => 28,
		4 | 6 | 9 | 11 => 30,
		_ => 31,
	};
	(previous, last)
}

/// The shared field checks of create and update.
fn validate(name: &str, zone: &str, month: i32, day: i32) -> Result<(), ApiError> {
	if name.trim().is_empty() {
		return Err(ApiError::validation("Name is required"));
	}
	clock::require_zone(zone)?;
	// 2000 is a leap year, so 29 February is a valid year end.
	let valid = u32::try_from(month)
		.ok()
		.zip(u32::try_from(day).ok())
		.and_then(|(m, d)| chrono::NaiveDate::from_ymd_opt(2000, m, d))
		.is_some();
	if !valid {
		return Err(ApiError::validation("Invalid fiscal year end"));
	}
	Ok(())
}

/// A linked personal entity must be the caller's own individual book.
///
/// Checked inside the write, holding the personal book's row so its
/// deletion (which clears every link to it) either runs first and is seen
/// here, or waits and then clears this link too. Callers lock it before
/// their own entity, the order entity deletion takes.
async fn lock_link(
	conn: &impl Connection,
	user_id: Id<AuthAccount>,
	linked: Option<Id<Entity>>,
) -> Result<(), ApiError> {
	let Some(linked) = linked else {
		return Ok(());
	};
	let actor = locks::Actor::User(user_id, RoleLevel::Owner);
	// The link is a reference, not the book being changed: a book the
	// caller cannot see reads like one that does not exist.
	let entity = locks::entity(conn, linked, locks::Mode::NoKeyUpdate, actor)
		.await
		.map_err(|e| access::as_missing(e, "Entity not found"))?;
	if entity.kind != "individual" {
		return Err(ApiError::validation("Link must refer to a personal entity"));
	}
	Ok(())
}

fn owner(user_id: Id<AuthAccount>) -> locks::Actor {
	locks::Actor::User(user_id, RoleLevel::Owner)
}

pub(super) async fn create(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<EntityWire, ApiError> {
	let name = args.str("name")?.trim().to_owned();
	let kind = args.str("kind")?.to_owned();
	if !KINDS.contains(&kind.as_str()) {
		return Err(ApiError::validation("Unknown entity kind"));
	}
	let country = args.str("countryCode")?.trim().to_uppercase();
	if country.len() != 2 || !country.bytes().all(|b| b.is_ascii_uppercase()) {
		return Err(ApiError::validation("Country must be an ISO alpha-2 code"));
	}
	let currency = require_currency(args.str("baseCurrencyCode")?)?;
	let time_zone = args.str("timeZone")?.to_owned();
	let (default_month, default_day) = default_fiscal_year_end(&country, &kind);
	let month = args.opt_i32("fiscalYearEndMonth")?.unwrap_or(default_month);
	let day = args.opt_i32("fiscalYearEndDay")?.unwrap_or(default_day);
	validate(&name, &time_zone, month, day)?;
	let linked = args.opt_id::<Entity>("linkedPersonalEntityId")?;
	let tax_countries = tax_countries::parse(args, "taxCountries")?.unwrap_or_default();

	let accounting_mode = if kind == "company" { "ledger" } else { "envelope" };
	let entity = state
		.db
		.transaction(async |tx| {
			lock_link(tx, user_id, linked).await?;
			let mut entity = NewEntity {
				owner_id: user_id,
				name: name.clone(),
				kind: kind.clone(),
				country_code: country.clone(),
				base_currency_code: currency.clone(),
				time_zone: time_zone.clone(),
				accounting_mode: accounting_mode.to_owned(),
				fiscal_year_end_month: month,
				fiscal_year_end_day: day,
				include_in_net_worth: kind != "company",
				linked_personal_entity_id: linked,
				sort_order: 0,
				archived_at: None,
				tax_country_known: false,
			}
			.insert(tx)
			.await?;
			tax_countries::create(tx, &mut entity, &tax_countries).await?;
			if accounting_mode == "ledger" {
				let starters: Vec<openbudget_db::LedgerAccount> =
					openbudget_core::ledger::starter_chart_of_accounts(&country)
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
				openbudget_db::insert_many_fast(tx, starters).await?;
			}
			settings::ensure(tx, user_id).await?;
			Ok::<_, ApiError>(entity)
		})
		.await?;
	Ok(entity_json(&entity))
}

/// The ids of entities the caller belongs to without owning them, with
/// their roles.
async fn memberships(
	conn: &impl openbudget_db::Read,
	user_id: Id<AuthAccount>,
) -> Result<HashMap<Id<Entity>, String>, ApiError> {
	Ok(EntityMember::query()
		.filter(|m| m.user_id.eq(user_id))
		.all(conn)
		.await?
		.into_iter()
		.map(|m| (m.entity_id, m.role))
		.collect())
}

/// Owned and shared entities in display order `(sortOrder, id)`.
async fn visible_entities(
	conn: &impl openbudget_db::Read,
	user_id: Id<AuthAccount>,
	include_archived: bool,
) -> Result<(Vec<Entity>, HashMap<Id<Entity>, String>), ApiError> {
	let (roles, mut rows) = tokio::try_join!(memberships(conn, user_id), async {
		Ok(Entity::query().filter(|e| e.owner_id.eq(user_id)).all(conn).await?)
	})?;
	let owned: HashSet<Id<Entity>> = rows.iter().map(|e| e.id).collect();
	let shared: Vec<Id<Entity>> = roles.keys().copied().filter(|id| !owned.contains(id)).collect();
	if !shared.is_empty() {
		rows.extend(Entity::query().filter(|e| e.id.in_list(shared)).all(conn).await?);
	}
	if !include_archived {
		rows.retain(|e| e.archived_at.is_none());
	}
	rows.retain(|e| crate::api::state::budget_granted(e.id));
	rows.sort_by(|a, b| {
		a.sort_order
			.cmp(&b.sort_order)
			.then_with(|| a.id.uuid().cmp(&b.id.uuid()))
	});
	Ok((rows, roles))
}

pub(super) async fn list(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<EntityWire>, ApiError> {
	let include_archived = args.flag("includeArchived")?;
	let (rows, _) = visible_entities(&state.db, user_id, include_archived).await?;
	Ok(rows.iter().map(entity_json).collect())
}

/// Every budget the caller can open, archived ones included, in display
/// order with the caller's role in it.
pub(super) async fn list_with_roles(
	state: &BackendState,
	user_id: Id<AuthAccount>,
) -> Result<Vec<(Entity, String)>, ApiError> {
	let (rows, mut roles) = visible_entities(&state.db, user_id, true).await?;
	Ok(rows
		.into_iter()
		.map(|entity| {
			let role = if entity.owner_id == user_id {
				"owner".to_owned()
			} else {
				roles.remove(&entity.id).unwrap_or_default()
			};
			(entity, role)
		})
		.collect())
}

pub(super) async fn get(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<EntityWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let (entity, _) = access::require(state, user_id, entity_id, RoleLevel::Viewer).await?;
	Ok(entity_json(&entity))
}

pub(super) async fn update(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<EntityWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	access::require(state, user_id, entity_id, RoleLevel::Owner).await?;
	let currency = args
		.opt_str("baseCurrencyCode")?
		.map(require_currency)
		.transpose()?;
	let country = args
		.opt_str("countryCode")?
		.map(country::require_served)
		.transpose()?;
	let name = args.opt_str("name")?.map(|n| n.trim().to_owned());
	let time_zone = args.opt_str("timeZone")?.map(str::to_owned);
	let month = args.opt_i32("fiscalYearEndMonth")?;
	let day = args.opt_i32("fiscalYearEndDay")?;
	let include = args.opt_bool("includeInNetWorth")?;
	let linked = args.opt_id::<Entity>("linkedPersonalEntityId")?;
	let clear_linked = args.flag("clearLinkedPersonalEntity")?;
	let sort_order = args.opt_i32("sortOrder")?;
	if linked == Some(entity_id) {
		return Err(ApiError::validation("Link must refer to a personal entity"));
	}

	let entity = state
		.db
		.transaction(async |tx| {
			if !clear_linked {
				lock_link(tx, user_id, linked).await?;
			}
			let mut entity = locks::entity(tx, entity_id, locks::Mode::NoKeyUpdate, owner(user_id)).await?;
			if let Some(currency) = currency.clone()
				&& currency != entity.base_currency_code
			{
				// Upgrade to FOR UPDATE so a racing transaction insert either
				// commits first and is counted, or waits for this change.
				locks::entity(tx, entity_id, locks::Mode::Update, locks::Actor::System).await?;
				let used = Transaction::query()
					.filter(|t| t.entity_id.eq(entity_id))
					.exists(tx)
					.await?;
				if used {
					return Err(ApiError::validation(
						"Base currency is fixed after the first transaction",
					));
				}
				entity.base_currency_code = currency;
			}
			// Before the year end, so one sent with the country wins.
			if let Some(country) = &country
				&& *country != entity.country_code
			{
				locks::entity(tx, entity_id, locks::Mode::Update, locks::Actor::System).await?;
				country::require_no_tax_details(tx, &entity).await?;
				let old = entity.country_code.clone();
				country::change(tx, &mut entity, country).await?;
				tax_countries::corrected(tx, &entity, &old).await?;
			}
			if let Some(name) = name.clone() {
				entity.name = name;
			}
			if let Some(zone) = time_zone.clone() {
				entity.time_zone = zone;
			}
			if let Some(month) = month {
				entity.fiscal_year_end_month = month;
			}
			if let Some(day) = day {
				entity.fiscal_year_end_day = day;
			}
			if let Some(include) = include {
				entity.include_in_net_worth = include;
			}
			if clear_linked {
				entity.linked_personal_entity_id = None;
			} else if linked.is_some() {
				entity.linked_personal_entity_id = linked;
			}
			if let Some(sort_order) = sort_order {
				entity.sort_order = sort_order;
			}
			validate(
				&entity.name,
				&entity.time_zone,
				entity.fiscal_year_end_month,
				entity.fiscal_year_end_day,
			)?;
			entity.save(tx).await?;
			Ok::<_, ApiError>(entity)
		})
		.await?;
	state.invalidate_entity(entity_id);
	Ok(entity_json(&entity))
}

pub(super) async fn set_archived(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
	archived: bool,
) -> Result<EntityWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	access::require(state, user_id, entity_id, RoleLevel::Owner).await?;
	let entity = state
		.db
		.transaction(async |tx| {
			let mut entity = locks::entity(tx, entity_id, locks::Mode::NoKeyUpdate, owner(user_id)).await?;
			entity.archived_at = archived.then(leptoskit_db::now);
			entity.save(tx).await?;
			Ok::<_, ApiError>(entity)
		})
		.await?;
	state.invalidate_entity(entity_id);
	Ok(entity_json(&entity))
}

pub(super) async fn delete(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<(), ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let confirm = args.str("confirmName")?.to_owned();
	access::require(state, user_id, entity_id, RoleLevel::Owner).await?;
	let erased = state
		.db
		.transaction(async |tx| {
			let entity = locks::entity(tx, entity_id, locks::Mode::Update, owner(user_id)).await?;
			if confirm != entity.name {
				return Err(ApiError::validation(
					"Type the exact entity name to confirm deletion",
				));
			}
			// The same erasure as account deletion: bank revocations queued,
			// stored files and saved views removed, then the rows.
			Ok::<_, ApiError>(crate::api::lifecycle::budget::erase_budget(tx, entity_id).await?)
		})
		.await?;
	state.invalidate_entity(entity_id);
	crate::api::lifecycle::budget::revoke_after_commit(state, &erased.connections).await;
	Ok(())
}

/// Every record of an owned entity as one portable JSON document (export
/// version 2). Amounts are minor units in the row's own currency:
/// transactions carry the account currency plus the stored base amount,
/// allocations are in base currency, and lines travel with their header so
/// the document can be re-imported through the ordinary write path.
pub(super) async fn export_data(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<String, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let (entity, _) = access::require(state, user_id, entity_id, RoleLevel::Owner).await?;
	let tx = state.db.begin_serializable().await?;
	let accounts = Account::query()
		.filter(|a| a.entity_id.eq(entity_id))
		.order_by(|a| a.sort_order.asc())
		.all(&tx)
		.await?;
	let categories = Category::query()
		.filter(|c| c.entity_id.eq(entity_id))
		.order_by(|c| c.sort_order.asc())
		.all(&tx)
		.await?;
	let envelopes = Envelope::query()
		.filter(|e| e.entity_id.eq(entity_id))
		.order_by(|e| e.category_id.asc())
		.all(&tx)
		.await?;
	let transactions = Transaction::query()
		.filter(|t| t.entity_id.eq(entity_id))
		.order_by(|t| t.date.asc())
		.all(&tx)
		.await?;
	let mut lines_by_header: HashMap<Id<Transaction>, Vec<TransactionLine>> = HashMap::new();
	let ids: Vec<Id<Transaction>> = transactions.iter().map(|t| t.id).collect();
	for batch in ids.chunks(400) {
		let lines = TransactionLine::query()
			.filter(|l| l.transaction_id.in_list(batch.to_vec()))
			.order_by(|l| l.sort_order.asc())
			.all(&tx)
			.await?;
		for line in lines {
			lines_by_header.entry(line.transaction_id).or_default().push(line);
		}
	}
	let payees = Payee::query()
		.filter(|p| p.entity_id.eq(entity_id))
		.order_by(|p| p.name.asc())
		.all(&tx)
		.await?;
	let recurring_rows = RecurringTransaction::query()
		.filter(|r| r.entity_id.eq(entity_id))
		.order_by(|r| r.next_date.asc())
		.all(&tx)
		.await?;
	let mut allocations = MonthlyAllocation::query()
		.filter(|a| a.entity_id.eq(entity_id))
		.all(&tx)
		.await?;
	let tax_countries = tax_countries::rows(&tx, &entity).await?;
	tx.commit().await?;
	allocations.sort_by(|a, b| {
		a.month
			.cmp(&b.month)
			.then_with(|| a.envelope_id.uuid().cmp(&b.envelope_id.uuid()))
	});

	let document = json!({
		"exportVersion": 2,
		"exportedAt": clock::iso(Utc::now()),
		"entity": {
			"id": entity.id.to_string(),
			"name": entity.name,
			"kind": entity.kind,
			"countryCode": entity.country_code,
			"baseCurrencyCode": entity.base_currency_code,
			"timeZone": entity.time_zone,
			"fiscalYearEndMonth": entity.fiscal_year_end_month,
			"fiscalYearEndDay": entity.fiscal_year_end_day,
			"createdAt": clock::iso(entity.created_at),
		},
		// Main country first; none until someone has said.
		"taxCountries": tax_countries.iter().map(|c| json!({
			"countryCode": c.country_code,
			"basis": c.basis,
			"startsOn": c.starts_on.map(clock::iso),
			"endsOn": c.ends_on.map(clock::iso),
		})).collect::<Vec<_>>(),
		"categories": categories.iter().map(|c| json!({
			"id": c.id.to_string(),
			"name": c.name,
			"sortOrder": c.sort_order,
			"isHidden": c.is_hidden,
		})).collect::<Vec<_>>(),
		"envelopes": envelopes.iter().map(|e| json!({
			"id": e.id.to_string(),
			"name": e.name,
			"categoryId": e.category_id.to_string(),
			"note": e.note,
			"taxCategoryCode": e.tax_category_code,
			"isHidden": e.is_hidden,
		})).collect::<Vec<_>>(),
		"accounts": accounts.iter().map(|a| json!({
			"id": a.id.to_string(),
			"name": a.name,
			"kind": a.kind,
			"currencyCode": a.currency_code,
			"balanceSource": a.balance_source,
			"balanceMinor": a.balance_minor,
			"onBudget": a.on_budget,
			"closedAt": a.closed_at.map(clock::iso),
		})).collect::<Vec<_>>(),
		"transactions": transactions.iter().map(|t| json!({
			"id": t.id.to_string(),
			"accountId": t.account_id.to_string(),
			"date": clock::iso(t.date),
			"amountMinor": t.amount_minor,
			"baseAmountMinor": t.base_amount_minor,
			"fxRate": t.fx_rate,
			"fxRateDate": clock::iso(t.fx_rate_date),
			"fxRateSource": t.fx_rate_source,
			"kind": t.kind,
			"status": t.status,
			"description": t.description,
			"memo": t.memo,
			"payeeId": t.payee_id.map(|id| id.to_string()),
			"lines": lines_by_header.get(&t.id).map(Vec::as_slice).unwrap_or_default().iter().map(|l| json!({
				"amountMinor": l.amount_minor,
				"baseAmountMinor": l.base_amount_minor,
				"envelopeId": l.envelope_id.map(|id| id.to_string()),
				"ledgerAccountId": l.ledger_account_id.map(|id| id.to_string()),
				"taxCategoryCode": l.tax_category_code,
				"businessUsePercent": l.business_use_percent,
				"salesTaxMinor": l.sales_tax_minor,
				"memo": l.memo,
				"sortOrder": l.sort_order,
			})).collect::<Vec<_>>(),
		})).collect::<Vec<_>>(),
		"payees": payees.iter().map(|p| json!({
			"id": p.id.to_string(),
			"name": p.name,
		})).collect::<Vec<_>>(),
		"recurringTransactions": recurring_rows.iter().map(|r| json!({
			"id": r.id.to_string(),
			"accountId": r.account_id.to_string(),
			"description": r.description,
			"amountMinor": r.amount_minor,
			"frequency": r.frequency,
			"nextDate": clock::iso(r.next_date),
			"endDate": r.end_date.map(clock::iso),
			"isActive": r.is_active,
		})).collect::<Vec<_>>(),
		"monthlyAllocations": allocations.iter().map(|a| json!({
			"envelopeId": a.envelope_id.to_string(),
			"month": a.month,
			"allocatedMinor": a.allocated_minor,
		})).collect::<Vec<_>>(),
	});
	serde_json::to_string(&document).map_err(|e| ApiError::internal(e.to_string()))
}

/// One entity's headline figures for the home screen.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct EntitySummaryWire {
	pub(super) entity: EntityWire,
	/// The current budget month (`YYYYMM`) in the entity's time zone.
	pub(super) month: i32,
	/// Ready to Assign this month; `None` without an on-budget account.
	pub(super) ready_to_assign_minor: Option<i64>,
	pub(super) overspent_envelope_count: i64,
	/// Account balances in base minor units at today's rates.
	pub(super) net_worth_minor: i64,
	/// False when an account had no rate and was left out.
	pub(super) net_worth_complete: bool,
	pub(super) uncategorized_count: i64,
	pub(super) pending_proposal_count: i64,
	pub(super) due_recurring_count: i64,
	pub(super) role: String,
}

pub(super) async fn list_summaries(
	state: &BackendState,
	user_id: Id<AuthAccount>,
) -> Result<Vec<EntitySummaryWire>, ApiError> {
	// On the heap: see `plan::open`.
	Box::pin(summaries_at(state, user_id, Utc::now())).await
}

/// The statements each summary read ran, by caller, in order: the earlier
/// server's `debugStatementLabels`, so a test can pin the count as books
/// are added.
#[cfg(test)]
pub(super) static SUMMARY_READS: std::sync::Mutex<Vec<(Id<AuthAccount>, &'static str)>> =
	std::sync::Mutex::new(Vec::new());

#[cfg(test)]
fn record_read(user_id: Id<AuthAccount>, label: &'static str) {
	SUMMARY_READS
		.lock()
		.unwrap_or_else(std::sync::PoisonError::into_inner)
		.push((user_id, label));
}

#[cfg(not(test))]
fn record_read(_: Id<AuthAccount>, _: &'static str) {}

/// Every summary as of `now`. Each fact kind is one statement batched over
/// all the caller's entities, so the cost does not grow per entity, and all
/// of them read one snapshot.
pub(super) async fn summaries_at(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	now: Timestamp,
) -> Result<Vec<EntitySummaryWire>, ApiError> {
	// Membership and books are read in the same snapshot as the figures, so a
	// removal that commits mid-read never leaves a book's new data visible.
	let facts = state.month_facts.reader();
	let tx = state.db.begin_serializable().await?;
	record_read(user_id, "memberships");
	record_read(user_id, "entities");
	let (entities, roles) = visible_entities(&tx, user_id, false).await?;
	if entities.is_empty() {
		reads::finish(tx).await?;
		return Ok(Vec::new());
	}
	let ids: Vec<Id<Entity>> = entities.iter().map(|e| e.id).collect();
	let mut today = HashMap::new();
	for entity in &entities {
		today.insert(entity.id, clock::today_in(&entity.time_zone, now)?);
	}
	let months: HashMap<Id<Entity>, i32> = today
		.iter()
		.map(|(id, day)| (*id, clock::month_of(*day)))
		.collect();
	let cutoff = months
		.values()
		.map(|m| plan::first_day_of_next_month(*m))
		.collect::<Result<Vec<_>, _>>()?
		.into_iter()
		.max()
		.unwrap_or_else(Utc::now);

	// None of these depends on another, so they wait for the database once.
	for label in ["accounts", "facts", "proposals", "recurring"] {
		record_read(user_id, label);
	}
	let (accounts, facts, proposals, schedules) = tokio::try_join!(
		async { Ok(Account::query().filter(|a| a.entity_id.in_list(ids.clone())).all(&tx).await?) },
		facts.read(&tx, &ids, cutoff),
		async {
			Ok(AgentProposal::query()
				.filter(|p| {
					p.entity_id.in_list(ids.clone()) & p.user_id.eq(user_id) & p.status.eq("pending".to_owned())
				})
				.all(&tx)
				.await?)
		},
		async { Ok(RecurringTransaction::query().filter(|r| r.entity_id.in_list(ids.clone())).all(&tx).await?) },
	)?;
	let entity_by_id: HashMap<Id<Entity>, &Entity> = entities.iter().map(|e| (e.id, e)).collect();
	let mut needed: HashSet<String> = HashSet::new();
	for account in &accounts {
		if let Some(entity) = entity_by_id.get(&account.entity_id)
			&& account.currency_code != entity.base_currency_code
		{
			needed.insert(account.currency_code.clone());
			needed.insert(entity.base_currency_code.clone());
		}
	}
	let earliest = today.values().min().copied().unwrap_or(now);
	let latest = today.values().max().copied().unwrap_or(now);
	// The rate read runs only when two currencies meet.
	if needed.len() >= 2 {
		record_read(user_id, "rates");
	}
	let rates = fx::Rates::load(&tx, needed.into_iter().collect(), earliest.date_naive(), latest.date_naive()).await?;
	reads::finish(tx).await?;

	let mut out = Vec::with_capacity(entities.len());
	for entity in &entities {
		let id = entity.id;
		let month = months[&id];
		let day = today[&id];
		let own_accounts: Vec<&Account> = accounts.iter().filter(|a| a.entity_id == id).collect();
		let facts = facts.get(&id.uuid()).cloned().unwrap_or_default();
		let folded = plan::fold_for(month, &facts)?;
		let overspent = folded
			.envelopes
			.values()
			.filter(|balance| balance.available_minor < 0)
			.count();
		let mut net_worth = 0i64;
		let mut complete = true;
		for account in &own_accounts {
			if account.balance_minor == 0 {
				continue;
			}
			let Some(quote) = rates.select(
				super::super::reports::currency(&account.currency_code)?.code,
				super::super::reports::currency(&entity.base_currency_code)?.code,
				day.date_naive(), now,
			)
			else {
				complete = false;
				super::super::reports::fx::enqueue(state, day.date_naive(), now);
				continue;
			};
			let converted = fx::convert(
				account.balance_minor,
				&quote.rate,
				&account.currency_code,
				&entity.base_currency_code,
			)?;
			net_worth = facts::checked_add(net_worth, converted, "Entity net worth")?;
		}
		let due = schedules
			.iter()
			.filter(|r| r.entity_id == id && recurring::is_due(r, day))
			.count();
		out.push(EntitySummaryWire {
			entity: entity_json(entity),
			month,
			ready_to_assign_minor: own_accounts
				.iter()
				.any(|a| a.on_budget)
				.then_some(folded.ready_to_assign_minor),
			overspent_envelope_count: overspent as i64,
			net_worth_minor: net_worth,
			net_worth_complete: complete,
			uncategorized_count: facts.flow(month).uncategorized_count,
			pending_proposal_count: proposals.iter().filter(|p| p.entity_id == id).count() as i64,
			due_recurring_count: due as i64,
			role: if entity.owner_id == user_id {
				"owner".to_owned()
			} else {
				roles.get(&id).cloned().unwrap_or_else(|| "viewer".to_owned())
			},
		});
	}
	Ok(out)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn fiscal_defaults_follow_the_country_dataset() {
		assert_eq!(default_fiscal_year_end("GB", "individual"), (4, 5));
		assert_eq!(default_fiscal_year_end("GB", "company"), (3, 31));
		assert_eq!(default_fiscal_year_end("US", "individual"), (12, 31));
		assert_eq!(default_fiscal_year_end("AU", "individual"), (6, 30));
		assert_eq!(default_fiscal_year_end("ZZ", "company"), (12, 31));
	}

	#[test]
	fn unsupported_currencies_are_rejected_with_the_old_message() {
		assert_eq!(require_currency(" gbp ").unwrap(), "GBP");
		let error = require_currency("XYZ").unwrap_err();
		assert_eq!(error.code, "ValidationException");
		assert!(error.message.contains("Unsupported currency: XYZ"));
	}
}
