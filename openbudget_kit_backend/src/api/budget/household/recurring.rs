//! Recurring schedules and their posting, ported from the earlier server's
//! `RecurringTransactionService` and its hourly `RecurringPostFutureCall`.
//!
//! Each occurrence posts in its own database transaction together with the
//! schedule's advance, so a crash never leaves one without the other. The
//! posted transaction carries `externalId = recurring:{id}:{YYYY-MM-DD}`;
//! a second poster that finds that occurrence already written advances
//! nothing and posts nothing. One run posts at most
//! [`MAX_OCCURRENCES_PER_RUN`] occurrences of one schedule; the next run
//! carries on.

use std::time::Duration;

use leptoskit_auth::Account as AuthAccount;
use openbudget_core::budgeting::step_recurrence;
use openbudget_db::Account;
use openbudget_db::Connection;
use openbudget_db::Db;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::NewRecurringTransaction;
use openbudget_db::Payee;
use openbudget_db::RecurringTransaction;
use openbudget_db::Timestamp;
use openbudget_db::Transaction;
use openbudget_db::TransactionRule;
use openbudget_db::Tx;
use serde_json::json;

use super::access;
use crate::api::state::RoleLevel;
use super::args::Args;
use super::args::trimmed;
use super::clock;
use super::locks;
use super::writer;
use super::writer::MAX_SAFE_MINOR;
use crate::api::budget::RecurringWire;
use crate::api::budget::Removal;
use crate::api::budget::TransactionWire;
use crate::api::budget::recurring_json;
use crate::api::budget::transaction_json;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;

/// The most occurrences of one schedule a single run posts.
pub(super) const MAX_OCCURRENCES_PER_RUN: usize = 100;

/// How often the server posts due schedules on its own.
const SWEEP_INTERVAL: Duration = Duration::from_secs(60 * 60);

const FREQUENCIES: &[&str] = &["daily", "weekly", "biweekly", "monthly", "yearly"];

/// Whether `row` has an occurrence due on or before `today`.
pub(super) fn is_due(row: &RecurringTransaction, today: Timestamp) -> bool {
	row.is_active && row.next_date <= today && row.end_date.is_none_or(|end| row.next_date <= end)
}

/// The last calendar year a schedule may name. Stepping a year past it
/// still fits the calendar library, so an advance never overflows.
const LATEST_YEAR: i32 = 9999;

/// The occurrence after `date`, keeping the day of month where the month
/// has it (31 January, then 29 February in a leap year). Matches the earlier
/// core library's `nextOccurrence(frequency, date, date)`.
///
/// A date past [`LATEST_YEAR`], which only stored data from before the bound
/// can hold, is refused rather than stepped toward the calendar's end.
pub(super) fn next_occurrence(frequency: &str, date: Timestamp) -> Result<Timestamp, ApiError> {
	if chrono::Datelike::year(&date) > LATEST_YEAR {
		return Err(ApiError::validation(
			"The recurring schedule's next date is after the supported calendar range",
		));
	}
	Ok(clock::midnight(step_recurrence(date.date_naive(), frequency)))
}

fn external_id(schedule: &RecurringTransaction, date: Timestamp) -> String {
	format!("recurring:{}:{}", schedule.id, clock::date_key(date))
}

fn require_writable(entity: &Entity) -> Result<(), ApiError> {
	if entity.archived_at.is_some() {
		return Err(ApiError::validation("An archived entity rejects recurring changes"));
	}
	Ok(())
}

fn require_description(raw: &str) -> Result<String, ApiError> {
	let text = raw.trim();
	if text.is_empty() {
		return Err(ApiError::validation("Description is required"));
	}
	Ok(text.to_owned())
}

fn require_amount(amount: i64) -> Result<(), ApiError> {
	if amount == 0 {
		return Err(ApiError::validation("amountMinor must not be zero"));
	}
	if !(-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(&amount) {
		return Err(ApiError::validation("amountMinor exceeds the safe minor-unit range"));
	}
	Ok(())
}

fn require_frequency(raw: &str) -> Result<String, ApiError> {
	if !FREQUENCIES.contains(&raw) {
		return Err(ApiError::validation(format!("Unknown recurrence frequency: {raw}")));
	}
	Ok(raw.to_owned())
}

/// A civil date from 1900 to the end of [`LATEST_YEAR`].
fn require_date(args: &Args<'_>, key: &str) -> Result<Option<Timestamp>, ApiError> {
	let Some(date) = args.opt_date(key)? else {
		return Ok(None);
	};
	let year = chrono::Datelike::year(&date);
	if year < 1900 {
		return Err(ApiError::validation(format!("{key} must be a UTC calendar date")));
	}
	if year > LATEST_YEAR {
		return Err(ApiError::validation(format!("{key} is after the supported calendar range")));
	}
	Ok(Some(date))
}

fn require_end(end: Option<Timestamp>, next: Timestamp) -> Result<(), ApiError> {
	if end.is_some_and(|end| end < next) {
		return Err(ApiError::validation("endDate cannot be before nextDate"));
	}
	Ok(())
}

/// The account must be in the schedule's book; a foreign one is not found,
/// as `state::account_in` answers. Checked on the locked row in the write
/// transaction, where the `&Db` helper cannot run.
fn require_posting_account(account: &Account, entity_id: Id<Entity>) -> Result<(), ApiError> {
	if account.entity_id != entity_id {
		return Err(ApiError::not_found("Account not found"));
	}
	if account.balance_source != "transactions" {
		return Err(ApiError::validation("Recurring transactions require a transactions account"));
	}
	if account.closed_at.is_some() {
		return Err(ApiError::validation("A closed account rejects recurring transactions"));
	}
	Ok(())
}

/// `state::payee_in` on the write transaction: a foreign payee is not found.
async fn require_payee(conn: &impl Connection, entity_id: Id<Entity>, id: Option<Id<Payee>>) -> Result<(), ApiError> {
	let Some(id) = id else {
		return Ok(());
	};
	match Payee::query().filter(|p| p.id.eq(id)).first(conn).await? {
		Some(p) if p.entity_id == entity_id => Ok(()),
		_ => Err(ApiError::not_found("Payee not found")),
	}
}

/// `id` when it names a payee of `entity_id`, else `None`.
async fn live_payee(conn: &impl Connection, entity_id: Id<Entity>, id: Option<Id<Payee>>) -> Result<Option<Id<Payee>>, ApiError> {
	let Some(id) = id else {
		return Ok(None);
	};
	let found = Payee::query().filter(|p| p.id.eq(id) & p.entity_id.eq(entity_id)).exists(conn).await?;
	Ok(found.then_some(id))
}

/// `id` when it names an envelope of `entity_id`, else `None`.
async fn live_envelope(
	conn: &impl Connection,
	entity_id: Id<Entity>,
	id: Option<Id<Envelope>>,
) -> Result<Option<Id<Envelope>>, ApiError> {
	let Some(id) = id else {
		return Ok(None);
	};
	let found = Envelope::query().filter(|e| e.id.eq(id) & e.entity_id.eq(entity_id)).exists(conn).await?;
	Ok(found.then_some(id))
}

/// `state::envelope_in` on the write transaction: a foreign envelope is not
/// found.
async fn require_envelope(
	conn: &impl Connection,
	entity_id: Id<Entity>,
	id: Option<Id<Envelope>>,
) -> Result<(), ApiError> {
	let Some(id) = id else {
		return Ok(());
	};
	match Envelope::query().filter(|e| e.id.eq(id)).first(conn).await? {
		Some(e) if e.entity_id == entity_id => Ok(()),
		_ => Err(ApiError::not_found("Envelope not found")),
	}
}

/// Locks the entity, re-reads it and the actor's role, and rejects an
/// archived book.
async fn lock_entity(conn: &impl Connection, actor: locks::Actor, entity_id: Id<Entity>) -> Result<Entity, ApiError> {
	let entity = locks::entity(conn, entity_id, locks::Mode::NoKeyUpdate, actor).await?;
	require_writable(&entity)?;
	Ok(entity)
}

fn editor(user_id: Id<AuthAccount>) -> locks::Actor {
	locks::Actor::User(user_id, RoleLevel::Editor)
}

/// The schedule id: `recurringTransactionId`, or the native `recurringId`.
fn schedule_id(args: &Args<'_>) -> Result<Id<RecurringTransaction>, ApiError> {
	if args.has("recurringTransactionId") {
		return args.id("recurringTransactionId");
	}
	if args.has("recurringId") {
		return args.id("recurringId");
	}
	args.id("recurringTransactionId")
}

/// Loads a schedule and checks the caller's `level` on its book; one in a
/// book the caller cannot see is not found, like a missing one.
async fn find(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	id: Id<RecurringTransaction>,
	level: RoleLevel,
) -> Result<RecurringTransaction, ApiError> {
	let row = RecurringTransaction::query()
		.filter(|r| r.id.eq(id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Recurring transaction not found"))?;
	access::require(state, user_id, row.entity_id, level)
		.await
		.map_err(|e| access::as_missing(e, "Recurring transaction not found"))?;
	Ok(row)
}

/// Inside a write: the schedule again, checked against the entity that was
/// authorised.
async fn relock(
	conn: &impl Connection,
	id: Id<RecurringTransaction>,
	entity_id: Id<Entity>,
	verb: &str,
) -> Result<RecurringTransaction, ApiError> {
	locks::rows_in(conn, "recurring_transaction", entity_id, &[id.uuid()], locks::Mode::Update).await?;
	let row = RecurringTransaction::query()
		.filter(|r| r.id.eq(id))
		.first(conn)
		.await?
		.ok_or_else(|| ApiError::not_found("Recurring transaction not found"))?;
	if row.entity_id != entity_id {
		return Err(ApiError::validation(format!(
			"The recurring transaction changed concurrently; retry the {verb}"
		)));
	}
	Ok(row)
}

pub(super) async fn create(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<RecurringWire, ApiError> {
	let account_id = args.id::<Account>("accountId")?;
	let description = require_description(args.str("description")?)?;
	let amount = args.i64("amountMinor")?;
	require_amount(amount)?;
	let frequency = require_frequency(args.str("frequency")?)?;
	let next = require_date(args, "nextDate")?.ok_or_else(|| ApiError::validation("nextDate is required"))?;
	let end = require_date(args, "endDate")?;
	require_end(end, next)?;
	let payee = args.opt_id::<Payee>("payeeId")?;
	let envelope = args.opt_id::<Envelope>("envelopeId")?;
	let memo = trimmed(args.opt_str("memo")?);
	let found = Account::query()
		.filter(|a| a.id.eq(account_id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Account not found"))?;
	access::require(state, user_id, found.entity_id, RoleLevel::Editor)
		.await
		.map_err(|e| access::as_missing(e, "Account not found"))?;
	let row = state
		.db
		.transaction(async |tx| {
			let entity = lock_entity(tx, editor(user_id), found.entity_id).await?;
			locks::rows_in(tx, "account", entity.id, &[account_id.uuid()], locks::Mode::Update).await?;
			let account = Account::query()
				.filter(|a| a.id.eq(account_id))
				.first(tx)
				.await?
				.ok_or_else(|| ApiError::not_found("Account not found"))?;
			require_posting_account(&account, entity.id)?;
			require_payee(tx, entity.id, payee).await?;
			require_envelope(tx, entity.id, envelope).await?;
			Ok::<_, ApiError>(
				NewRecurringTransaction {
					entity_id: entity.id,
					account_id,
					payee_id: payee,
					envelope_id: envelope,
					description: description.clone(),
					memo: memo.clone(),
					amount_minor: amount,
					frequency: frequency.clone(),
					next_date: next,
					end_date: end,
					is_active: true,
				}
				.insert(tx)
				.await?,
			)
		})
		.await?;
	Ok(recurring_json(&row))
}

pub(super) async fn list(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<RecurringWire>, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	access::require(state, user_id, entity_id, RoleLevel::Viewer).await?;
	let mut rows = RecurringTransaction::query()
		.filter(|r| r.entity_id.eq(entity_id))
		.all(&state.db)
		.await?;
	rows.sort_by(|a, b| a.next_date.cmp(&b.next_date).then_with(|| a.id.uuid().cmp(&b.id.uuid())));
	Ok(rows.iter().map(recurring_json).collect())
}

pub(super) async fn get(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<RecurringWire, ApiError> {
	let row = find(state, user_id, schedule_id(args)?, RoleLevel::Viewer).await?;
	Ok(recurring_json(&row))
}

pub(super) async fn update(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<RecurringWire, ApiError> {
	let id = schedule_id(args)?;
	let account = args.opt_id::<Account>("accountId")?;
	let description = args.opt_str("description")?.map(require_description).transpose()?;
	let amount = args.opt_i64("amountMinor")?;
	if let Some(amount) = amount {
		require_amount(amount)?;
	}
	let frequency = args.opt_str("frequency")?.map(require_frequency).transpose()?;
	let next = require_date(args, "nextDate")?;
	let end = require_date(args, "endDate")?;
	let payee = args.opt_id::<Payee>("payeeId")?;
	let envelope = args.opt_id::<Envelope>("envelopeId")?;
	let clear_payee = args.flag("clearPayee")?;
	let clear_envelope = args.flag("clearEnvelope")?;
	let clear_end = args.flag("clearEndDate")?;
	let memo = args.opt_str("memo")?.map(|m| trimmed(Some(m)));
	let active = args.opt_bool("isActive")?;
	if payee.is_some() && clear_payee {
		return Err(ApiError::validation("A payee update cannot also clear the payee"));
	}
	if envelope.is_some() && clear_envelope {
		return Err(ApiError::validation("An envelope update cannot also clear the envelope"));
	}
	if end.is_some() && clear_end {
		return Err(ApiError::validation("An end date update cannot also clear the end date"));
	}
	let found = find(state, user_id, id, RoleLevel::Editor).await?;
	let row = state
		.db
		.transaction(async |tx| {
			let entity = lock_entity(tx, editor(user_id), found.entity_id).await?;
			let target_account = account.unwrap_or(found.account_id);
			locks::rows_in(
				tx,
				"account",
				entity.id,
				&[found.account_id.uuid(), target_account.uuid()],
				locks::Mode::Update,
			)
			.await?;
			let mut row = relock(tx, id, entity.id, "update").await?;
			if row.account_id != found.account_id {
				return Err(ApiError::validation(
					"The recurring transaction changed concurrently; retry the update",
				));
			}
			let target = Account::query()
				.filter(|a| a.id.eq(target_account))
				.first(tx)
				.await?
				.ok_or_else(|| ApiError::not_found("Account not found"))?;
			require_posting_account(&target, entity.id)?;
			require_payee(tx, entity.id, payee).await?;
			require_envelope(tx, entity.id, envelope).await?;
			let next_date = next.unwrap_or(row.next_date);
			let end_date = if clear_end { None } else { end.or(row.end_date) };
			require_end(end_date, next_date)?;
			row.account_id = target_account;
			if clear_payee {
				row.payee_id = None;
			} else if payee.is_some() {
				row.payee_id = payee;
			}
			if clear_envelope {
				row.envelope_id = None;
			} else if envelope.is_some() {
				row.envelope_id = envelope;
			}
			if let Some(description) = &description {
				row.description = description.clone();
			}
			if let Some(memo) = &memo {
				row.memo = memo.clone();
			}
			if let Some(amount) = amount {
				row.amount_minor = amount;
			}
			if let Some(frequency) = &frequency {
				row.frequency = frequency.clone();
			}
			row.next_date = next_date;
			row.end_date = end_date;
			if let Some(active) = active {
				row.is_active = active;
			}
			row.save(tx).await?;
			Ok::<_, ApiError>(row)
		})
		.await?;
	Ok(recurring_json(&row))
}

/// Deletes a schedule and returns it as it was. Transactions it already
/// posted keep their amounts and lose the link to the schedule.
pub(super) async fn delete(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<RecurringWire, ApiError> {
	let id = schedule_id(args)?;
	let found = find(state, user_id, id, RoleLevel::Editor).await?;
	let (row, _) = state
		.db
		.transaction(async |tx| delete_in(tx, user_id, &found).await)
		.await?;
	Ok(recurring_json(&row))
}

/// [`delete`] for a caller that has to ask twice: kept only when `expected`
/// is the fingerprint of what would go, and rolled back otherwise.
pub(super) async fn remove(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
	expected: Option<&str>,
) -> Result<Removal, ApiError> {
	let id = schedule_id(args)?;
	let found = find(state, user_id, id, RoleLevel::Editor).await?;
	let tx = state.db.begin().await?;
	let (row, posted) = delete_in(&tx, user_id, &found).await?;
	let account = Account::query().filter(|a| a.id.eq(row.account_id)).one(&tx).await?;
	let going = json!({
		"schedule": {
			"recurringId": row.id,
			"description": row.description,
			"memo": row.memo,
			"amountMinor": row.amount_minor,
			"currencyCode": account.currency_code,
			"accountName": account.name,
			"frequency": row.frequency,
			"nextDate": row.next_date.date_naive().to_string(),
			"endDate": row.end_date.map(|d| d.date_naive().to_string()),
		},
		"postedTransactionsKept": posted,
	});
	let removal = Removal::new(going, &json!(recurring_json(&row)), expected);
	if removal.done {
		tx.commit().await?;
	} else {
		tx.rollback().await?;
	}
	Ok(removal)
}

/// Deletes the schedule under its book's lock, answering it as it was and
/// how many posted transactions lost their link to it.
async fn delete_in(
	tx: &Tx,
	user_id: Id<AuthAccount>,
	found: &RecurringTransaction,
) -> Result<(RecurringTransaction, u64), ApiError> {
	let entity = lock_entity(tx, editor(user_id), found.entity_id).await?;
	let row = relock(tx, found.id, entity.id, "delete").await?;
	// The column has no foreign key natively, so posted transactions
	// are unlinked here, as the earlier server's `SET NULL` did.
	let posted = Transaction::update()
		.filter(|t| t.recurring_transaction_id.eq(Some(found.id)) & t.entity_id.eq(entity.id))
		.set(|t| t.recurring_transaction_id, None)
		.run(tx)
		.await?;
	row.clone().destroy(tx).await?;
	Ok((row, posted))
}

/// Skips the next occurrence. With `expectedOccurrenceDate`, a schedule
/// whose next date moved since the caller looked is rejected.
pub(super) async fn skip_occurrence(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<RecurringWire, ApiError> {
	let id = schedule_id(args)?;
	let expected = require_date(args, "expectedOccurrenceDate")?;
	let found = find(state, user_id, id, RoleLevel::Editor).await?;
	let row = state
		.db
		.transaction(async |tx| {
			let entity = lock_entity(tx, editor(user_id), found.entity_id).await?;
			let mut row = relock(tx, id, entity.id, "skip").await?;
			if expected.is_some_and(|date| date != row.next_date) {
				return Err(ApiError::validation(
					"The occurrence has changed. Refresh schedules before skipping.",
				));
			}
			if !row.is_active {
				return Err(ApiError::validation("An inactive recurring transaction cannot skip"));
			}
			let next = next_occurrence(&row.frequency, row.next_date)?;
			row.is_active = row.end_date.is_none_or(|end| next <= end);
			row.next_date = next;
			row.save(tx).await?;
			Ok::<_, ApiError>(row)
		})
		.await?;
	Ok(recurring_json(&row))
}

/// How many schedules (not occurrences) are due today in the entity's zone.
pub(super) async fn count_due(state: &BackendState, user_id: Id<AuthAccount>, args: &Args<'_>) -> Result<i64, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let (entity, _) = access::require(state, user_id, entity_id, RoleLevel::Viewer).await?;
	let today = clock::today(&entity)?;
	let rows = RecurringTransaction::query()
		.filter(|r| r.entity_id.eq(entity_id) & r.is_active.eq(true) & r.next_date.lte(today))
		.all(&state.db)
		.await?;
	Ok(rows.iter().filter(|r| is_due(r, today)).count() as i64)
}

/// Posts every due occurrence of the entity's schedules. The first failure
/// fails the call; occurrences already posted stay posted.
pub(super) async fn post_due(state: &BackendState, user_id: Id<AuthAccount>, args: &Args<'_>) -> Result<i64, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let (entity, _) = access::require(state, user_id, entity_id, RoleLevel::Editor).await?;
	require_writable(&entity)?;
	let report = post_due_for(&state.db, &entity, editor(user_id), false, Some(state)).await?;
	Ok(report.posted as i64)
}

/// Posts the next occurrence of one schedule, due or not, and returns it.
/// A native extra the earlier server did not have.
pub(super) async fn post_one(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<TransactionWire, ApiError> {
	let id = schedule_id(args)?;
	let found = find(state, user_id, id, RoleLevel::Editor).await?;
	if !found.is_active {
		return Err(ApiError::validation("An inactive recurring transaction cannot post"));
	}
	match post_occurrence(&state.db, editor(user_id), id, found.next_date, true).await.inspect_err(|err| super::super::reports::fx::backfill_error(state,err))? {
		Posted::Inserted(tx) => Ok(transaction_json(&tx)),
		Posted::Skipped => Err(ApiError::validation(
			"The recurring schedule changed while posting; retry the occurrence",
		)),
	}
}

/// Counts of one sweep, for the log line. Counts only: never names,
/// amounts or ids.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SweepReport {
	/// Occurrences written.
	pub posted: usize,
	/// Schedules that failed and stay due (a missing rate, a closed account).
	pub failed: usize,
	/// Books whose schedules could not be listed at all.
	pub failed_entities: usize,
	/// Schedules that reached the per-run cap with occurrences still due;
	/// the next run continues them.
	pub capped: usize,
}

/// Posts due schedules of every live entity, the hourly system job.
/// One schedule failing (a missing FX rate, a closed account) leaves it due
/// and the rest still post.
pub async fn post_due_for_every_entity(db: &Db) -> SweepReport {
	sweep(db, None).await
}

async fn sweep(db: &Db, state: Option<&BackendState>) -> SweepReport {
	let mut report = SweepReport::default();
	let Ok(mut entities) = Entity::query().filter(|e| e.archived_at.is_null()).all(db).await else {
		report.failed += 1;
		return report;
	};
	entities.sort_by_key(|e| e.id.uuid());
	for entity in entities {
		match post_due_for(db, &entity, locks::Actor::System, true, state).await {
			Ok(one) => {
				report.posted += one.posted;
				report.failed += one.failed;
				report.capped += one.capped;
			}
			Err(_) => report.failed_entities += 1,
		}
	}
	report
}

/// Registers the hourly sweep on the shared job runner, which logs its
/// counts and keeps two instances from sweeping at once. Only the
/// application server calls this.
pub fn spawn_background(state: &BackendState) {
	crate::background::start(
		state,
		crate::background::Job::new(
			"recurring-post",
			SWEEP_INTERVAL,
			Duration::from_secs(30 * 60),
			|state, _now| async move {
				let report = sweep(&state.db, Some(&state)).await;
				// The runner's line has the totals; this one says which kind
				// of trouble, so a schedule left due by a missing rate or the
				// cap is visible without naming it.
				if report.failed + report.failed_entities + report.capped > 0 {
					eprintln!(
						"background: recurring-post schedule failures={} entity failures={} capped={}",
						report.failed, report.failed_entities, report.capped
					);
				}
				Ok(crate::background::Report {
					done: report.posted,
					skipped: report.capped,
					failed: report.failed + report.failed_entities,
				})
			},
		),
	);
}

/// Posts `entity`'s due schedules for `actor`: a caller's manual run, whose
/// role every occurrence checks again under its lock, or the system sweep.
async fn post_due_for(
	db: &Db,
	entity: &Entity,
	actor: locks::Actor,
	continue_on_error: bool,
	state: Option<&BackendState>,
) -> Result<SweepReport, ApiError> {
	let today = clock::today(entity)?;
	let mut due = RecurringTransaction::query()
		.filter(|r| r.entity_id.eq(entity.id) & r.is_active.eq(true) & r.next_date.lte(today))
		.all(db)
		.await?;
	due.sort_by(|a, b| a.next_date.cmp(&b.next_date).then_with(|| a.id.uuid().cmp(&b.id.uuid())));
	let mut report = SweepReport::default();
	for schedule in due.into_iter().filter(|s| is_due(s, today)) {
		let run = catch_up(db, actor, schedule.id, today).await;
		// Occurrences written before a failure stay written and counted.
		report.posted += run.posted;
		report.capped += usize::from(run.capped);
		if let Some(error) = run.error {
			// A missing rate asks for its backfill, as on main.
			if let Some(state) = state {
				super::super::reports::fx::backfill_error(state, &error);
			}
			if !continue_on_error {
				return Err(error);
			}
			report.failed += 1;
		}
	}
	Ok(report)
}

/// One schedule's catch-up: what it wrote, whether it stopped at the cap
/// with more due, and the failure that stopped it, if any.
#[derive(Default)]
struct CatchUp {
	posted: usize,
	capped: bool,
	error: Option<ApiError>,
}

/// Posts due occurrences of one schedule, up to the per-run cap.
///
/// A post that finds the schedule moved (a concurrent poster won the
/// occurrence, or an edit or skip changed it) re-reads it and continues
/// from where it now stands, as the earlier server did after losing a
/// race. A schedule still unchanged after that is left for the next run.
async fn catch_up(db: &Db, actor: locks::Actor, id: Id<RecurringTransaction>, today: Timestamp) -> CatchUp {
	let mut run = CatchUp::default();
	let mut tried = None;
	while run.posted < MAX_OCCURRENCES_PER_RUN {
		let schedule = match RecurringTransaction::query().filter(|r| r.id.eq(id)).first(db).await {
			Ok(Some(schedule)) => schedule,
			Ok(None) => return run,
			Err(error) => {
				run.error = Some(error.into());
				return run;
			}
		};
		if !is_due(&schedule, today) {
			return run;
		}
		let attempt = (schedule.next_date, schedule.account_id);
		if tried == Some(attempt) {
			return run;
		}
		tried = Some(attempt);
		match post_occurrence(db, actor, id, schedule.next_date, false).await {
			Ok(Posted::Inserted(_)) => run.posted += 1,
			Ok(Posted::Skipped) => {}
			Err(error) => {
				run.error = Some(error);
				return run;
			}
		}
	}
	run.capped = matches!(
		RecurringTransaction::query().filter(|r| r.id.eq(id)).first(db).await,
		Ok(Some(schedule)) if is_due(&schedule, today)
	);
	run
}

enum Posted {
	Inserted(Transaction),
	Skipped,
}

/// Posts the occurrence on `date` of schedule `id` and advances it, in one
/// transaction. `Skipped` when another poster got there first.
async fn post_occurrence(
	db: &Db,
	actor: locks::Actor,
	id: Id<RecurringTransaction>,
	date: Timestamp,
	ignore_due: bool,
) -> Result<Posted, ApiError> {
	let Some(seen) = RecurringTransaction::query().filter(|r| r.id.eq(id)).first(db).await? else {
		return Ok(Posted::Skipped);
	};
	db.transaction(async |tx| {
		let entity = lock_entity(tx, actor, seen.entity_id).await?;
		locks::rows_in(tx, "account", entity.id, &[seen.account_id.uuid()], locks::Mode::Update).await?;
		let account = Account::query()
			.filter(|a| a.id.eq(seen.account_id))
			.first(tx)
			.await?
			.ok_or_else(|| ApiError::not_found("Account not found"))?;
		require_posting_account(&account, entity.id)?;
		locks::rows_in(tx, "recurring_transaction", entity.id, &[id.uuid()], locks::Mode::Update).await?;
		let Some(current) = RecurringTransaction::query().filter(|r| r.id.eq(id)).first(tx).await? else {
			return Ok(Posted::Skipped);
		};
		let moved = current.entity_id != entity.id
			|| current.account_id != account.id
			|| !current.is_active
			|| current.next_date != date
			|| (!ignore_due && current.end_date.is_some_and(|end| current.next_date > end));
		if moved {
			return Ok(Posted::Skipped);
		}
		// The register's window: nothing is dated after the book's tomorrow,
		// so posting a schedule's next occurrence early cannot reach further.
		if date > clock::today(&entity)? + chrono::Duration::days(1) {
			return Err(ApiError::validation(
				"A transaction cannot be dated after the entity today plus one",
			));
		}
		let external = external_id(&current, date);
		let already = Transaction::query()
			.filter(|t| t.account_id.eq(account.id) & t.external_id.eq(Some(external.clone())))
			.exists(tx)
			.await?;
		if already {
			return Err(ApiError::validation(
				"The recurring occurrence was posted concurrently but its schedule did not advance; retry after repairing the schedule",
			));
		}
		// The stored payee and envelope are checked again on every post. One
		// that is gone, or not in this book, is cleared as the earlier
		// schema's `ON DELETE SET NULL` cleared it, so a line never points at a
		// row the plan totals but cannot show.
		let payee = live_payee(tx, entity.id, current.payee_id).await?;
		let stored_envelope = live_envelope(tx, entity.id, current.envelope_id).await?;
		if payee != current.payee_id || stored_envelope != current.envelope_id {
			RecurringTransaction::update()
				.filter(|r| r.id.eq(current.id))
				.set(|r| r.payee_id, payee)
				.set(|r| r.envelope_id, stored_envelope)
				.run(tx)
				.await?;
		}
		// A schedule with no envelope is coded by its payee's rule, as the
		// register codes a new on-budget outflow for that payee.
		let envelope = match (stored_envelope, payee) {
			(Some(envelope), _) => Some(envelope),
			(None, Some(payee)) if account.on_budget && current.amount_minor < 0 => {
				let rule = TransactionRule::query()
					.filter(|r| r.payee_id.eq(payee) & r.entity_id.eq(entity.id) & r.enabled.eq(true))
					.first(tx)
					.await?;
				live_envelope(tx, entity.id, rule.map(|r| r.envelope_id)).await?
			}
			(None, _) => None,
		};
		let posted = writer::insert(
			tx,
			&entity,
			&account,
			writer::Draft {
				date,
				amount_minor: current.amount_minor,
				kind: "standard",
				payee_id: payee,
				description: current.description.clone(),
				memo: current.memo.clone(),
				external_id: Some(external),
				recurring_id: Some(current.id),
				lines: envelope
					.map(|envelope_id| writer::DraftLine {
						amount_minor: current.amount_minor,
						envelope_id: Some(envelope_id),
					})
					.into_iter()
					.collect(),
			},
		)
		.await?;
		// Only the advance is written: a whole-row save would put back a payee
		// that a concurrent merge just repointed.
		let next = next_occurrence(&current.frequency, current.next_date)?;
		let active = current.end_date.is_none_or(|end| next <= end);
		RecurringTransaction::update()
			.filter(|r| r.id.eq(current.id))
			.set(|r| r.next_date, next)
			.set(|r| r.is_active, active)
			.run(tx)
			.await?;
		Ok::<_, ApiError>(Posted::Inserted(posted))
	})
	.await
}

#[cfg(test)]
mod tests {
	use super::*;

	fn day(y: i32, m: u32, d: u32) -> Timestamp {
		clock::midnight(chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap())
	}

	#[test]
	fn next_occurrence_keeps_the_anchor_day_where_it_can() {
		assert_eq!(next_occurrence("monthly", day(2024, 1, 31)).unwrap(), day(2024, 2, 29));
		assert_eq!(next_occurrence("yearly", day(2024, 2, 29)).unwrap(), day(2025, 2, 28));
		assert_eq!(next_occurrence("biweekly", day(2026, 1, 1)).unwrap(), day(2026, 1, 15));
		assert_eq!(next_occurrence("weekly", day(2026, 12, 28)).unwrap(), day(2027, 1, 4));
		assert_eq!(next_occurrence("daily", day(2026, 2, 28)).unwrap(), day(2026, 3, 1));
	}
}
