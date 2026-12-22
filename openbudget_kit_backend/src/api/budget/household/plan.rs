//! The Plan screen: one month's envelope fold, allocations, money moves,
//! month copies and budget templates, ported from the earlier server's
//! `BudgetMonthService` and `BudgetService`.
//!
//! The month view reads every fact in one snapshot with a fixed number of
//! reads (month facts, categories, envelopes, goals), however many envelopes
//! or transactions the book has. Every write locks
//! the entity, then the envelopes it touches in UUID order, commits, and
//! then answers with a fresh month view.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;

use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_api::BudgetSummary;
use openbudget_core::budgeting::EnvelopeFoldResult;
use openbudget_core::budgeting::EnvelopeMonthBalance;
use openbudget_core::budgeting::fold_envelope_months;
use openbudget_core::budgeting::next_month;
use openbudget_core::budgeting::validate_month_key;
use openbudget_db::BudgetTemplate;
use openbudget_db::BudgetTemplateLine;
use openbudget_db::Category;
use openbudget_db::Connection;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::Id;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewBudgetTemplate;
use openbudget_db::NewBudgetTemplateLine;
use openbudget_db::NewMonthlyAllocation;
use openbudget_db::Timestamp;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use super::access;
use super::args::Args;
use super::catalogue::plan_order;
use super::clock;
use super::facts::Totals;
use super::locks;
use super::writer::MAX_SAFE_MINOR;
use crate::api::budget::BudgetMonthResponse;
use crate::api::budget::BudgetMonthSummaryWire;
use crate::api::budget::EntityWire;
use crate::api::budget::EnvelopeMonthWire;
use crate::api::budget::category_json;
use crate::api::budget::entity_json;
use crate::api::budget::envelope_json;
use crate::api::budget::goal_json;
use crate::api::codec::ApiError;
use crate::api::reads;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

fn month_invalid() -> ApiError {
	ApiError::validation("Month must be a valid yyyymm calendar month")
}

#[cfg(test)]
tokio::task_local! {
	// Set by a test to fail a plan write after its rows changed, the
	// stand-in for the old `debugBeforeCommit` hook. Task-local, so
	// parallel tests never see each other's flag.
	pub(super) static FAIL_BEFORE_COMMIT: bool;
}

/// Checks a `YYYYMM` key: months 01 to 12 of years 1900 to 9999.
pub(super) fn require_month(month: i32) -> Result<(), ApiError> {
	if !(190_001..=999_912).contains(&month) {
		return Err(month_invalid());
	}
	validate_month_key(month).map_err(|_| month_invalid())?;
	Ok(())
}

/// UTC midnight of the first day of `month`.
pub(super) fn first_day_of(month: i32) -> Result<Timestamp, ApiError> {
	require_month(month)?;
	let date = chrono::NaiveDate::from_ymd_opt(month / 100, (month % 100) as u32, 1).ok_or_else(month_invalid)?;
	Ok(clock::midnight(date))
}

/// UTC midnight of the first day after `month`.
pub(super) fn first_day_of_next_month(month: i32) -> Result<Timestamp, ApiError> {
	require_month(month)?;
	let next = next_month(month);
	let date = chrono::NaiveDate::from_ymd_opt(next / 100, (next % 100) as u32, 1).ok_or_else(month_invalid)?;
	Ok(clock::midnight(date))
}

fn require_safe(value: i64, field: &str) -> Result<i64, ApiError> {
	if !(-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(&value) {
		return Err(ApiError::validation(format!("{field} exceeds the safe minor-unit range")));
	}
	Ok(value)
}

fn checked_sum(a: i64, b: i64, context: &str) -> Result<i64, ApiError> {
	a.checked_add(b)
		.filter(|s| (-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(s))
		.ok_or_else(|| ApiError::validation(format!("{context} exceeds the safe minor-unit range")))
}

/// Folds one entity's facts for `month`. Later months count only as money
/// already assigned.
pub(super) fn fold_for(month: i32, facts: &Totals) -> Result<EnvelopeFoldResult, ApiError> {
	let end = next_month(month);
	let net: BTreeMap<i32, i64> = facts.flows(end).map(|(m, v)| (*m, v.net())).collect();
	fold_envelope_months(month, &facts.envelopes(end), &net).map_err(ApiError::validation)
}

/// What a goal still needs in `month`, in base minor units: the earlier
/// core library's `underfundedMinor`, term for term.
pub(super) fn goal_underfunded(goal: &EnvelopeGoal, month: i32, balance: &EnvelopeMonthBalance) -> i64 {
	let available = balance.carryover_minor + balance.allocated_minor + balance.activity_minor;
	let allocated = balance.allocated_minor;
	match goal.kind.as_str() {
		"targetBalance" => (goal.amount_minor - available).max(0),
		"monthlyFunding" => (goal.amount_minor - allocated).max(0),
		"targetByDate" => {
			use chrono::Datelike;
			let remaining = goal.target_date.map_or(0, |d| {
				(i64::from(d.year()) - i64::from(month / 100)) * 12 + i64::from(d.month()) - i64::from(month % 100)
			});
			let total = (goal.amount_minor - available).max(0);
			if remaining <= 0 {
				return total;
			}
			((total + remaining - 1) / remaining - allocated).max(0)
		}
		_ => 0,
	}
}

/// The month reply is main's Plan contract, built from this module's fold:
/// `summary` flattens `openbudget_api::BudgetSummary` and keeps the legacy
/// totals, and each envelope carries both underfunded keys.
pub(super) type MonthWire = BudgetMonthResponse;

/// One month's totals, and every envelope's balance by its id.
type MonthFigures = (BudgetSummary, HashMap<String, EnvelopeMonthBalance>);

/// `budget.getMonth`.
pub(super) async fn get_month(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<MonthWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let month = args.i32("month")?;
	require_month(month)?;
	month_view(state, user_id, entity_id, month).await
}

/// What the Plan screen needs to open: the budget itself, the month it is
/// in now, and one month's plan.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OpenedPlanWire {
	entity: EntityWire,
	/// The budget month in progress in the budget's time zone.
	current_month: i32,
	plan: MonthWire,
}

/// `budget.open`: `month`, or the month in progress without one.
pub(super) async fn open(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<OpenedPlanWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let month = args.opt_i32("month")?;
	if let Some(month) = month {
		require_month(month)?;
	}
	// On the heap, like `month_view`: an unoptimised dispatcher makes room on
	// its stack for every handler's future at once.
	Box::pin(opened_at(state, user_id, entity_id, month, Utc::now())).await
}

/// The statements each month read ran, by entity, in order: the earlier
/// server's `debugStatementLabels`, so a test can pin the read to a fixed
/// number of statements however long the book's history is.
#[cfg(test)]
pub(super) static MONTH_READS: std::sync::Mutex<Vec<(Id<Entity>, &'static str)>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
fn record_read(entity: Id<Entity>, label: &'static str) {
	MONTH_READS
		.lock()
		.unwrap_or_else(std::sync::PoisonError::into_inner)
		.push((entity, label));
}

#[cfg(not(test))]
fn record_read(_: Id<Entity>, _: &'static str) {}

async fn month_view(state: &BackendState, user_id: Id<AuthAccount>, entity_id: Id<Entity>, month: i32) -> Result<MonthWire, ApiError> {
	// On the heap: the plan writes answer with this from deep inside their
	// own work, and an unoptimised build has little stack left there.
	Ok(Box::pin(opened_at(state, user_id, entity_id, Some(month), Utc::now())).await?.plan)
}

/// Builds the month view from one consistent snapshot. The statements do not
/// depend on each other, so they leave together and wait for the database
/// once. Without a `month` they leave with the one it is in UTC, which is
/// the budget's own month but for a few hours around the turn of a month;
/// then its figures are read again.
pub(super) async fn opened_at(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	month: Option<i32>,
	now: Timestamp,
) -> Result<OpenedPlanWire, ApiError> {
	let facts = state.month_facts.reader();
	let guess = month.unwrap_or_else(|| clock::month_of(now));
	let tx = state.db.begin_serializable().await?;
	for label in ["entity", "membership", "facts", "categories", "envelopes", "goals"] {
		record_read(entity_id, label);
	}
	let (entity, member, mut plan, categories, envelopes, goals) = tokio::try_join!(
		async { Ok(Entity::query().filter(|e| e.id.eq(entity_id)).first(&tx).await?) },
		access::member(&tx, entity_id, user_id),
		// Its own errors wait until the caller is known to have access.
		async { Ok(super::super::reports::single_month(&tx, &facts, entity_id, guess).await) },
		async { Ok(Category::query().filter(|c| c.entity_id.eq(entity_id)).all(&tx).await?) },
		async { Ok(Envelope::query().filter(|e| e.entity_id.eq(entity_id)).all(&tx).await?) },
		async { Ok(EnvelopeGoal::query().filter(|g| g.entity_id.eq(entity_id)).all(&tx).await?) },
	)?;
	let current = entity.as_ref().map(|entity| clock::today_in(&entity.time_zone, now).map(clock::month_of));
	let month = match &current {
		Some(Ok(current)) => month.unwrap_or(*current),
		_ => guess,
	};
	if month != guess {
		record_read(entity_id, "facts");
		plan = super::super::reports::single_month(&tx, &facts, entity_id, month).await;
	}
	reads::finish(tx).await?;
	let entity = entity.ok_or_else(access::hidden)?;
	access::check_member(&entity, user_id, member, RoleLevel::Viewer)?;
	let current_month = current.ok_or_else(access::hidden)??;
	let plan = month_wire(&entity, month, plan?, categories, envelopes, goals)?;
	Ok(OpenedPlanWire {
		entity: entity_json(&entity),
		current_month,
		plan,
	})
}

/// The month for a caller whose access to `entity` is already checked: the
/// Money guide's views and the life goals read the Plan's own figures.
pub(crate) async fn month_for(state: &BackendState, entity: &Entity, month: i32) -> Result<MonthWire, ApiError> {
	let facts = state.month_facts.reader();
	let id = entity.id;
	let tx = state.db.begin_serializable().await?;
	let (figures, categories, envelopes, goals) = tokio::try_join!(
		super::super::reports::single_month(&tx, &facts, id, month),
		async { Ok(Category::query().filter(|c| c.entity_id.eq(id)).all(&tx).await?) },
		async { Ok(Envelope::query().filter(|e| e.entity_id.eq(id)).all(&tx).await?) },
		async { Ok(EnvelopeGoal::query().filter(|g| g.entity_id.eq(id)).all(&tx).await?) },
	)?;
	reads::finish(tx).await?;
	month_wire(entity, month, figures, categories, envelopes, goals)
}

/// The Plan as the app reads it, from one month's figures and the book's
/// categories, envelopes and goals.
fn month_wire(
	entity: &Entity,
	month: i32,
	(plan, balances): MonthFigures,
	categories: Vec<Category>,
	envelopes: Vec<Envelope>,
	goals: Vec<EnvelopeGoal>,
) -> Result<MonthWire, ApiError> {
	let goals: HashMap<Id<Envelope>, EnvelopeGoal> = goals.into_iter().map(|g| (g.envelope_id, g)).collect();
	let mut sorted_categories = categories.clone();
	sorted_categories.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then_with(|| a.id.uuid().cmp(&b.id.uuid())));
	let ordered = plan_order(categories, envelopes);

	let mut overspent_cash = 0_i64;
	let mut rows = Vec::with_capacity(ordered.len());
	for envelope in &ordered {
		let key = envelope.id.to_string();
		let balance = balances.get(&key).copied().unwrap_or_default();
		let goal = goals.get(&envelope.id);
		let underfunded = goal.map_or(Ok(0), |g| require_safe(goal_underfunded(g, month, &balance), "Goal underfunded amount"))?;
		if balance.available_minor < 0 {
			overspent_cash = checked_sum(overspent_cash, balance.available_minor, "Overspent this month")?;
		}
		rows.push(EnvelopeMonthWire {
			envelope: envelope_json(envelope),
			goal: goal.map(goal_json),
			carryover_minor: balance.carryover_minor,
			allocated_minor: balance.allocated_minor,
			activity_minor: balance.activity_minor,
			available_minor: balance.available_minor,
			goal_underfunded_minor: underfunded,
			underfunded_minor: underfunded,
		});
	}
	Ok(BudgetMonthResponse {
		entity_id: entity.id.to_string(),
		month,
		currency_code: entity.base_currency_code.clone(),
		summary: BudgetMonthSummaryWire {
			total_allocated_minor: plan.allocated_minor,
			total_activity_minor: plan.activity_minor,
			total_available_minor: plan.available_minor,
			plan,
			// Overspending shown on the Plan; credit overspending is not split
			// out, as on main.
			overspent_cash_minor: overspent_cash,
			overspent_credit_minor: 0,
		},
		categories: sorted_categories.iter().map(category_json).collect(),
		envelopes: rows,
	})
}

/// Locks the entity for a plan write, checks the caller's editor role
/// again under the lock and rejects an archived book.
async fn lock_writable(
	conn: &impl Connection,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
) -> Result<Entity, ApiError> {
	let actor = locks::Actor::User(user_id, RoleLevel::Editor);
	let entity = locks::entity(conn, entity_id, locks::Mode::NoKeyUpdate, actor).await?;
	if entity.archived_at.is_some() {
		return Err(ApiError::validation("An archived entity rejects plan changes"));
	}
	Ok(entity)
}

/// Locks envelopes in UUID order; each must exist and belong to `entity`.
///
/// Only `entity`'s rows are locked, and an envelope of another book is not
/// found, exactly like a missing one, as `state::envelope_in` answers. The
/// earlier server said Forbidden, which told a stranger the id exists.
async fn lock_envelopes(conn: &impl Connection, entity: &Entity, ids: &[Id<Envelope>]) -> Result<(), ApiError> {
	if ids.is_empty() {
		return Ok(());
	}
	let mut ordered: Vec<Id<Envelope>> = ids.to_vec();
	ordered.sort_by_key(|id| id.uuid());
	ordered.dedup();
	let uuids: Vec<Uuid> = ordered.iter().map(|id| id.uuid()).collect();
	locks::rows_in(conn, "envelope", entity.id, &uuids, locks::Mode::Update).await?;
	let found: HashMap<Id<Envelope>, Envelope> = Envelope::query()
		.filter(|e| e.id.in_list(ordered.clone()) & e.entity_id.eq(entity.id))
		.all(conn)
		.await?
		.into_iter()
		.map(|e| (e.id, e))
		.collect();
	for id in &ordered {
		match found.get(id) {
			None => return Err(ApiError::not_found("Envelope not found")),
			Some(_) => {}
		}
	}
	Ok(())
}

/// Stores `amount` for `envelope_id` in `month` unless the month already
/// has an allocation, which is left as it is; answers the new row. The
/// caller holds `entity`'s lock in this transaction and checked the role
/// under it; the import calls this so an imported plan follows the same
/// month and amount rules.
pub(in crate::api) async fn create_allocation_if_absent(
	conn: &impl Connection,
	entity: &Entity,
	envelope_id: Id<Envelope>,
	month: i32,
	amount: i64,
) -> Result<Option<MonthlyAllocation>, ApiError> {
	if entity.archived_at.is_some() {
		return Err(ApiError::validation("An archived entity rejects plan changes"));
	}
	require_month(month)?;
	require_safe(amount, "allocatedMinor")?;
	lock_envelopes(conn, entity, &[envelope_id]).await?;
	let existing = MonthlyAllocation::query()
		.filter(|m| m.entity_id.eq(entity.id) & m.envelope_id.eq(envelope_id) & m.month.eq(month))
		.first(conn)
		.await?;
	if existing.is_some() {
		return Ok(None);
	}
	Ok(Some(
		NewMonthlyAllocation {
			entity_id: entity.id,
			envelope_id,
			month,
			allocated_minor: amount,
		}
		.insert(conn)
		.await?,
	))
}

/// Sets `envelope`'s allocation in `month` to `value`; zero deletes it.
async fn put_allocation(
	conn: &impl Connection,
	entity_id: Id<Entity>,
	envelope_id: Id<Envelope>,
	month: i32,
	value: i64,
) -> Result<(), ApiError> {
	// Scoped by entity as well as envelope: the caller locked and checked
	// the envelope, and this keeps a stray row of another book untouchable.
	let existing = MonthlyAllocation::query()
		.filter(|m| m.entity_id.eq(entity_id) & m.envelope_id.eq(envelope_id) & m.month.eq(month))
		.first(conn)
		.await?;
	match (existing, value) {
		(None, 0) => {}
		(Some(row), 0) => row.destroy(conn).await?,
		(Some(mut row), v) => {
			row.allocated_minor = v;
			row.save(conn).await?;
		}
		(None, v) => {
			NewMonthlyAllocation {
				entity_id,
				envelope_id,
				month,
				allocated_minor: v,
			}
			.insert(conn)
			.await?;
		}
	}
	Ok(())
}

pub(super) async fn set_allocations(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<MonthWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let month = args.i32("month")?;
	require_month(month)?;
	let items = match args.value("allocations") {
		Some(Value::Array(items)) => items.clone(),
		Some(_) => return Err(ApiError::validation("allocations has the wrong type")),
		None => return Err(ApiError::validation("allocations is required")),
	};
	let mut inputs: Vec<(Id<Envelope>, i64)> = Vec::with_capacity(items.len());
	let mut seen = HashSet::new();
	for item in &items {
		let a = Args(item);
		let envelope = a.id::<Envelope>("envelopeId")?;
		let value = require_safe(a.i64("allocatedMinor")?, "allocatedMinor")?;
		if !seen.insert(envelope) {
			return Err(ApiError::validation("setAllocations rejects duplicate envelope ids"));
		}
		inputs.push((envelope, value));
	}
	access::require(state, user_id, entity_id, RoleLevel::Editor).await?;
	let entity = state
		.db
		.transaction(async |tx| {
			let entity = lock_writable(tx, user_id, entity_id).await?;
			let ids: Vec<Id<Envelope>> = inputs.iter().map(|(id, _)| *id).collect();
			lock_envelopes(tx, &entity, &ids).await?;
			for (envelope, value) in &inputs {
				put_allocation(tx, entity.id, *envelope, month, *value).await?;
			}
			#[cfg(test)]
			if FAIL_BEFORE_COMMIT.try_with(|fail| *fail).unwrap_or(false) {
				return Err(ApiError::validation("forced rollback"));
			}
			Ok::<_, ApiError>(entity)
		})
		.await?;
	month_view(state, user_id, entity.id, month).await
}

pub(super) async fn move_money(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<MonthWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let month = args.i32("month")?;
	require_month(month)?;
	let from = args.opt_id::<Envelope>("fromEnvelopeId")?;
	let to = args.opt_id::<Envelope>("toEnvelopeId")?;
	let amount = args.i64("amountMinor")?;
	if amount <= 0 {
		return Err(ApiError::validation("amountMinor must be positive"));
	}
	require_safe(amount, "amountMinor")?;
	if from.is_none() && to.is_none() {
		return Err(ApiError::validation("moveMoney needs a source or a destination envelope"));
	}
	if from.is_some() && from == to {
		return Err(ApiError::validation("moveMoney needs two different envelopes"));
	}
	access::require(state, user_id, entity_id, RoleLevel::Editor).await?;
	let entity = state
		.db
		.transaction(async |tx| {
			let entity = lock_writable(tx, user_id, entity_id).await?;
			let mut deltas: Vec<(Id<Envelope>, i64)> = Vec::new();
			deltas.extend(from.map(|id| (id, -amount)));
			deltas.extend(to.map(|id| (id, amount)));
			deltas.sort_by_key(|(id, _)| id.uuid());
			let ids: Vec<Id<Envelope>> = deltas.iter().map(|(id, _)| *id).collect();
			lock_envelopes(tx, &entity, &ids).await?;
			let existing: HashMap<Id<Envelope>, i64> = MonthlyAllocation::query()
				.filter(|m| m.entity_id.eq(entity.id) & m.envelope_id.in_list(ids.clone()) & m.month.eq(month))
				.all(tx)
				.await?
				.into_iter()
				.map(|m| (m.envelope_id, m.allocated_minor))
				.collect();
			for (envelope, delta) in deltas {
				let current = existing.get(&envelope).copied().unwrap_or(0);
				let next = checked_sum(current, delta, &format!("Allocation for envelope {envelope}"))?;
				put_allocation(tx, entity.id, envelope, month, next).await?;
			}
			Ok::<_, ApiError>(entity)
		})
		.await?;
	month_view(state, user_id, entity.id, month).await
}

/// Replaces `toMonth`'s allocations with `fromMonth`'s. The same month is
/// a no-op.
pub(super) async fn copy_month(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<MonthWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let from = args.i32("fromMonth")?;
	let to = args.i32("toMonth")?;
	require_month(from)?;
	require_month(to)?;
	access::require(state, user_id, entity_id, RoleLevel::Editor).await?;
	let entity = state
		.db
		.transaction(async |tx| {
			let entity = lock_writable(tx, user_id, entity_id).await?;
			if from == to {
				return Ok::<_, ApiError>(entity);
			}
			let source = MonthlyAllocation::query()
				.filter(|m| m.entity_id.eq(entity.id) & m.month.eq(from))
				.all(tx)
				.await?;
			for row in &source {
				require_safe(row.allocated_minor, &format!("Allocation for month {from}"))?;
			}
			let target = MonthlyAllocation::query()
				.filter(|m| m.entity_id.eq(entity.id) & m.month.eq(to))
				.all(tx)
				.await?;
			let ids: Vec<Id<Envelope>> = source.iter().chain(target.iter()).map(|m| m.envelope_id).collect();
			lock_envelopes(tx, &entity, &ids).await?;
			MonthlyAllocation::query()
				.filter(|m| m.entity_id.eq(entity.id) & m.month.eq(to))
				.delete(tx)
				.await?;
			let copies: Vec<MonthlyAllocation> = source
				.iter()
				.filter(|r| r.allocated_minor != 0)
				.map(|r| {
					NewMonthlyAllocation {
						entity_id: entity.id,
						envelope_id: r.envelope_id,
						month: to,
						allocated_minor: r.allocated_minor,
					}
					.into_row()
				})
				.collect();
			if !copies.is_empty() {
				openbudget_db::insert_many_fast(tx, copies).await?;
			}
			Ok(entity)
		})
		.await?;
	month_view(state, user_id, entity.id, to).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TemplateWire {
	id: String,
	entity_id: String,
	name: String,
	created_at: String,
	updated_at: String,
}

fn template_wire(t: &BudgetTemplate) -> TemplateWire {
	TemplateWire {
		id: t.id.to_string(),
		entity_id: t.entity_id.to_string(),
		name: t.name.clone(),
		created_at: clock::iso(t.created_at),
		updated_at: clock::iso(t.updated_at),
	}
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TemplateLineWire {
	id: String,
	template_id: String,
	envelope_id: String,
	allocated_minor: i64,
}

/// Saves `month`'s non-zero allocations as a new named template.
pub(super) async fn save_template(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<TemplateWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let month = args.i32("month")?;
	require_month(month)?;
	let name = args.str("name")?.trim().to_owned();
	if name.is_empty() {
		return Err(ApiError::validation("Template name is required"));
	}
	access::require(state, user_id, entity_id, RoleLevel::Editor).await?;
	let template = state
		.db
		.transaction(async |tx| {
			let entity = lock_writable(tx, user_id, entity_id).await?;
			let allocations = MonthlyAllocation::query()
				.filter(|m| m.entity_id.eq(entity.id) & m.month.eq(month))
				.all(tx)
				.await?;
			for row in &allocations {
				require_safe(row.allocated_minor, &format!("Allocation for month {month}"))?;
			}
			let template = NewBudgetTemplate {
				entity_id: entity.id,
				name: name.clone(),
			}
			.insert(tx)
			.await?;
			let lines: Vec<BudgetTemplateLine> = allocations
				.iter()
				.filter(|r| r.allocated_minor != 0)
				.map(|r| {
					NewBudgetTemplateLine {
						template_id: template.id,
						envelope_id: r.envelope_id,
						allocated_minor: r.allocated_minor,
					}
					.into_row()
				})
				.collect();
			if !lines.is_empty() {
				openbudget_db::insert_many_fast(tx, lines).await?;
			}
			Ok::<_, ApiError>(template)
		})
		.await?;
	Ok(template_wire(&template))
}

pub(super) async fn list_templates(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<TemplateWire>, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	access::require(state, user_id, entity_id, RoleLevel::Viewer).await?;
	let mut rows = BudgetTemplate::query().filter(|t| t.entity_id.eq(entity_id)).all(&state.db).await?;
	rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.uuid().cmp(&b.id.uuid())));
	Ok(rows.iter().map(template_wire).collect())
}

/// Loads a template and checks the caller's `level` on its book; one in a
/// book the caller cannot see is not found, like a missing one.
async fn find_template(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	id: Id<BudgetTemplate>,
	level: RoleLevel,
) -> Result<BudgetTemplate, ApiError> {
	let template = BudgetTemplate::query()
		.filter(|t| t.id.eq(id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Budget template not found"))?;
	access::require(state, user_id, template.entity_id, level)
		.await
		.map_err(|e| access::as_missing(e, "Budget template not found"))?;
	Ok(template)
}

pub(super) async fn template_lines(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<TemplateLineWire>, ApiError> {
	let template = find_template(state, user_id, args.id("templateId")?, RoleLevel::Viewer).await?;
	let mut lines = BudgetTemplateLine::query()
		.filter(|l| l.template_id.eq(template.id))
		.all(&state.db)
		.await?;
	lines.sort_by_key(|l| l.envelope_id.uuid());
	Ok(lines
		.iter()
		.map(|l| TemplateLineWire {
			id: l.id.to_string(),
			template_id: l.template_id.to_string(),
			envelope_id: l.envelope_id.to_string(),
			allocated_minor: l.allocated_minor,
		})
		.collect())
}

/// Locks a template inside a write and checks it still belongs to the
/// authorised entity.
async fn relock_template(
	conn: &impl Connection,
	id: Id<BudgetTemplate>,
	entity_id: Id<Entity>,
	verb: &str,
) -> Result<BudgetTemplate, ApiError> {
	locks::rows_in(conn, "budget_template", entity_id, &[id.uuid()], locks::Mode::Update).await?;
	let template = BudgetTemplate::query()
		.filter(|t| t.id.eq(id))
		.first(conn)
		.await?
		.ok_or_else(|| ApiError::not_found("Budget template not found"))?;
	if template.entity_id != entity_id {
		return Err(ApiError::validation(format!("The template changed concurrently; retry the {verb}")));
	}
	Ok(template)
}

/// Replaces `month`'s allocations with the template's lines.
pub(super) async fn apply_template(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<MonthWire, ApiError> {
	let template_id = args.id::<BudgetTemplate>("templateId")?;
	let month = args.i32("month")?;
	require_month(month)?;
	let found = find_template(state, user_id, template_id, RoleLevel::Editor).await?;
	let entity = state
		.db
		.transaction(async |tx| {
			let entity = lock_writable(tx, user_id, found.entity_id).await?;
			relock_template(tx, template_id, entity.id, "apply").await?;
			let lines = BudgetTemplateLine::query()
				.filter(|l| l.template_id.eq(template_id))
				.all(tx)
				.await?;
			let mut seen = HashSet::new();
			for line in &lines {
				if !seen.insert(line.envelope_id) {
					return Err(ApiError::validation("Budget template has a duplicate envelope line"));
				}
				require_safe(line.allocated_minor, "Template line allocation")?;
			}
			let target = MonthlyAllocation::query()
				.filter(|m| m.entity_id.eq(entity.id) & m.month.eq(month))
				.all(tx)
				.await?;
			let ids: Vec<Id<Envelope>> =
				lines.iter().map(|l| l.envelope_id).chain(target.iter().map(|m| m.envelope_id)).collect();
			lock_envelopes(tx, &entity, &ids).await?;
			MonthlyAllocation::query()
				.filter(|m| m.entity_id.eq(entity.id) & m.month.eq(month))
				.delete(tx)
				.await?;
			let rows: Vec<MonthlyAllocation> = lines
				.iter()
				.filter(|l| l.allocated_minor != 0)
				.map(|l| {
					NewMonthlyAllocation {
						entity_id: entity.id,
						envelope_id: l.envelope_id,
						month,
						allocated_minor: l.allocated_minor,
					}
					.into_row()
				})
				.collect();
			if !rows.is_empty() {
				openbudget_db::insert_many_fast(tx, rows).await?;
			}
			Ok::<_, ApiError>(entity)
		})
		.await?;
	month_view(state, user_id, entity.id, month).await
}

pub(super) async fn delete_template(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<(), ApiError> {
	let template_id = args.id::<BudgetTemplate>("templateId")?;
	let found = find_template(state, user_id, template_id, RoleLevel::Editor).await?;
	state
		.db
		.transaction(async |tx| {
			let entity = lock_writable(tx, user_id, found.entity_id).await?;
			let template = relock_template(tx, template_id, entity.id, "delete").await?;
			template.destroy(tx).await?;
			Ok::<_, ApiError>(())
		})
		.await
}

#[cfg(test)]
mod tests {
	use super::*;

	fn goal(kind: &str, amount: i64, target: Option<(i32, u32)>) -> EnvelopeGoal {
		let now = leptoskit_db::now();
		EnvelopeGoal {
			id: Id::from_uuid(Uuid::new_v4()),
			entity_id: Id::from_uuid(Uuid::new_v4()),
			envelope_id: Id::from_uuid(Uuid::new_v4()),
			kind: kind.to_owned(),
			amount_minor: amount,
			target_date: target.map(|(y, m)| clock::midnight(chrono::NaiveDate::from_ymd_opt(y, m, 1).unwrap())),
			created_at: now,
			updated_at: now,
		}
	}

	fn balance(carryover: i64, allocated: i64, activity: i64) -> EnvelopeMonthBalance {
		EnvelopeMonthBalance {
			carryover_minor: carryover,
			allocated_minor: allocated,
			activity_minor: activity,
			available_minor: carryover + allocated + activity,
		}
	}

	#[test]
	fn goal_underfunded_matches_the_retired_goal_math() {
		assert_eq!(goal_underfunded(&goal("targetBalance", 1000, None), 202601, &balance(200, 300, -100)), 600);
		assert_eq!(goal_underfunded(&goal("targetBalance", 100, None), 202601, &balance(200, 0, 0)), 0);
		assert_eq!(goal_underfunded(&goal("monthlyFunding", 500, None), 202601, &balance(900, 200, 0)), 300);
		// 950 still missing over 4 months is 238 a month (rounded up), less
		// the 50 already given this month.
		assert_eq!(goal_underfunded(&goal("targetByDate", 1000, Some((2026, 5))), 202601, &balance(0, 50, 0)), 188);
		// Rounds up: 1000 over 3 months is 334.
		assert_eq!(goal_underfunded(&goal("targetByDate", 1000, Some((2026, 4))), 202601, &balance(0, 0, 0)), 334);
		// Past the date the whole gap is due now.
		assert_eq!(goal_underfunded(&goal("targetByDate", 1000, Some((2025, 12))), 202601, &balance(0, 400, 0)), 600);
	}

	#[test]
	fn month_keys_are_checked() {
		assert!(require_month(202612).is_ok());
		assert!(require_month(202613).is_err());
		assert!(require_month(189912).is_err());
		assert!(require_month(1_000_001).is_err());
	}
}
