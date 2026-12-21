//! The few register writes the household slice makes itself: opening
//! balances and recurring posts. Account deletion finds its transfers here
//! and removes them through the register's own delete.
//!
//! PARITY-SEAM: `register::writer` is the one writer of transactions on
//! main, but it runs inside the register's own transaction and request
//! state, so these narrow writes keep their own helper on the household's
//! transaction. They follow its rules for these cases: market FX with no
//! guess when a quote is missing, one line per transaction with its base
//! amount, the period lock in ledger mode, the closed-account refusal, no
//! envelopes on an off-budget account, payee-rule coding only for an
//! on-budget outflow, and the cached balance moved in the same transaction.
//! Not followed: the register's change broadcast (only its tests listen),
//! its "manual" balance source alias for older accounts, and journal
//! posting for ledger-mode books, which neither writer does per transaction.

use std::collections::BTreeSet;
use std::collections::HashSet;

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Account;
use openbudget_db::AuditEvent;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::LedgerPeriodLock;
use openbudget_db::NewAuditEvent;
use openbudget_db::NewTransaction;
use openbudget_db::NewTransactionLine;
use openbudget_db::Payee;
use openbudget_db::RecurringTransaction;
use openbudget_db::Statement;
use openbudget_db::Timestamp;
use openbudget_db::Transaction;
use openbudget_db::Transfer;
use openbudget_db::Value as Sql;

use super::fx;
use crate::api::codec::ApiError;

/// The largest amount any minor-unit field may hold, the old
/// `maxSafeMinor` (2^53 - 1) so a JSON number never loses precision.
pub(super) const MAX_SAFE_MINOR: i64 = 9_007_199_254_740_991;

/// Liability account kinds.
pub(super) const LIABILITIES: &[&str] = &["creditCard", "loan", "mortgage", "otherLiability"];

/// One envelope line of a new transaction.
pub(super) struct DraftLine {
	pub(super) amount_minor: i64,
	pub(super) envelope_id: Option<Id<Envelope>>,
}

/// A new transaction on `account`.
pub(super) struct Draft {
	pub(super) date: Timestamp,
	pub(super) amount_minor: i64,
	pub(super) kind: &'static str,
	pub(super) payee_id: Option<Id<Payee>>,
	pub(super) description: String,
	pub(super) memo: Option<String>,
	pub(super) external_id: Option<String>,
	pub(super) recurring_id: Option<Id<RecurringTransaction>>,
	pub(super) lines: Vec<DraftLine>,
}

/// Rejects a minor amount outside the safe range.
pub(super) fn require_safe(amount: i64, field: &str) -> Result<(), ApiError> {
	if !(-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(&amount) {
		return Err(ApiError::validation(format!(
			"{field} exceeds the safe minor-unit range"
		)));
	}
	Ok(())
}

/// The date through which a ledger-mode entity is locked, if any. Envelope
/// books have no period lock.
pub(super) async fn period_lock(
	conn: &impl Connection,
	entity: &Entity,
) -> Result<Option<Timestamp>, ApiError> {
	if entity.accounting_mode != "ledger" {
		return Ok(None);
	}
	Ok(LedgerPeriodLock::query()
		.filter(|l| l.entity_id.eq(entity.id))
		.first(conn)
		.await?
		.map(|l| l.lock_date))
}

/// Rejects `date` on or before the entity's period lock.
pub(super) async fn require_open_period(
	conn: &impl Connection,
	entity: &Entity,
	date: Timestamp,
) -> Result<(), ApiError> {
	if let Some(lock) = period_lock(conn, entity).await?
		&& date <= lock
	{
		return Err(ApiError::validation("The entity period lock rejects this date"));
	}
	Ok(())
}

/// Adds `delta` to the cached balance of `account_id`, checked.
pub(super) async fn move_balance(
	conn: &impl Connection,
	account_id: Id<Account>,
	delta: i64,
) -> Result<(), ApiError> {
	if delta == 0 {
		return Ok(());
	}
	// A delta in place, as the register's `apply_balances` writes it: a wallet
	// or register writer that committed since this transaction read the row
	// keeps its change, and the range check sees the stored balance.
	let sql = "UPDATE account SET balance_minor=balance_minor+$1, updated_at=$2 WHERE id=$3 \
		AND balance_minor+$1 BETWEEN $4 AND $5 RETURNING balance_minor";
	let sql = if conn.dialect() == Dialect::Sqlite { sql.replace('$', "?") } else { sql.to_owned() };
	let updated = conn
		.fetch(Statement {
			sql,
			args: vec![
				Sql::Int(delta),
				Sql::Timestamp(leptoskit_db::now()),
				Sql::Uuid(account_id.uuid()),
				Sql::Int(-MAX_SAFE_MINOR),
				Sql::Int(MAX_SAFE_MINOR),
			],
		})
		.await?;
	if updated.is_empty() {
		return Err(ApiError::validation("The account balance exceeds the safe minor-unit range"));
	}
	Ok(())
}

/// Writes `draft` on `account`, converting into the entity base currency
/// at the stored market rate. The caller holds the entity lock.
///
/// A missing quote is `FxRateUnavailableException` and writes nothing.
pub(super) async fn insert(
	conn: &impl Connection,
	entity: &Entity,
	account: &Account,
	draft: Draft,
) -> Result<Transaction, ApiError> {
	if account.closed_at.is_some() {
		return Err(ApiError::validation("A closed account rejects new transactions"));
	}
	require_safe(draft.amount_minor, "amountMinor")?;
	if !account.on_budget && draft.lines.iter().any(|l| l.envelope_id.is_some()) {
		return Err(ApiError::validation("An off-budget account cannot use envelopes"));
	}
	require_open_period(conn, entity, draft.date).await?;
	let base = &entity.base_currency_code;
	let quote = fx::require_rate(conn, &account.currency_code, base, draft.date, chrono::Utc::now()).await?;
	let base_amount = fx::convert(draft.amount_minor, &quote.rate, &account.currency_code, base)?;
	let row = NewTransaction {
		entity_id: entity.id,
		account_id: account.id,
		date: draft.date,
		amount_minor: draft.amount_minor,
		base_amount_minor: base_amount,
		fx_rate: quote.rate.clone(),
		fx_rate_date: super::clock::midnight(quote.rate_date),
		fx_rate_source: quote.source.to_owned(),
		kind: draft.kind.to_owned(),
		status: "uncleared".to_owned(),
		flag: None,
		payee_id: draft.payee_id,
		description: draft.description,
		memo: draft.memo,
		external_id: draft.external_id,
		recurring_transaction_id: draft.recurring_id,
		revision: 0,
	}
	.insert(conn)
	.await?;
	// A transaction always has at least one line: with none given, the whole
	// amount is one uncategorised line, as the earlier writer stored it.
	let lines = if draft.lines.is_empty() {
		vec![DraftLine {
			amount_minor: draft.amount_minor,
			envelope_id: None,
		}]
	} else {
		draft.lines
	};
	for (index, line) in lines.into_iter().enumerate() {
		let line_base = fx::convert(line.amount_minor, &quote.rate, &account.currency_code, base)?;
		NewTransactionLine {
			transaction_id: row.id,
			amount_minor: line.amount_minor,
			base_amount_minor: line_base,
			envelope_id: line.envelope_id,
			ledger_account_id: None,
			tax_category_code: None,
			business_use_percent: None,
			sales_tax_minor: None,
			memo: None,
			sort_order: i32::try_from(index).unwrap_or(i32::MAX),
		}
		.insert(conn)
		.await?;
	}
	move_balance(conn, account.id, draft.amount_minor).await?;
	Ok(row)
}

/// What deleting an account reaches through its transfers.
#[derive(Default)]
pub(super) struct Reach {
	/// This account's transactions that are a transfer leg.
	pub(super) legs: Vec<Id<Transaction>>,
	/// Every account on either side of those transfers, this one included.
	pub(super) accounts: BTreeSet<uuid::Uuid>,
	/// The books of those accounts.
	pub(super) books: BTreeSet<Id<Entity>>,
}

/// Finds the transfers touching `account_id` and every account and book on
/// their other side. Account deletion reads it once to know what to lock,
/// then again under the locks to see whether a transfer landed meanwhile.
pub(super) async fn transfer_reach(
	conn: &impl Connection,
	account_id: Id<Account>,
) -> Result<Reach, ApiError> {
	let mut reach = Reach::default();
	reach.accounts.insert(account_id.uuid());
	let own: Vec<Id<Transaction>> = Transaction::query()
		.filter(|t| t.account_id.eq(account_id))
		.all(conn)
		.await?
		.into_iter()
		.map(|t| t.id)
		.collect();
	if own.is_empty() {
		return Ok(reach);
	}
	let mut links = Vec::new();
	for batch in own.chunks(400) {
		links.extend(
			Transfer::query()
				.filter(|t| t.from_transaction_id.in_list(batch.to_vec()) | t.to_transaction_id.in_list(batch.to_vec()))
				.all(conn)
				.await?,
		);
	}
	let own: HashSet<Id<Transaction>> = own.into_iter().collect();
	let leg_ids: Vec<Id<Transaction>> = links
		.iter()
		.flat_map(|l| [l.from_transaction_id, l.to_transaction_id])
		.collect();
	for batch in leg_ids.chunks(400) {
		for leg in Transaction::query().filter(|t| t.id.in_list(batch.to_vec())).all(conn).await? {
			reach.accounts.insert(leg.account_id.uuid());
			reach.books.insert(leg.entity_id);
			if own.contains(&leg.id) && !reach.legs.contains(&leg.id) {
				reach.legs.push(leg.id);
			}
		}
	}
	reach.legs.sort_by_key(|id| id.uuid());
	Ok(reach)
}


/// Writes one audit row, used for ledger-mode envelope reassignments.
pub(super) async fn audit(
	conn: &impl Connection,
	entity_id: Id<Entity>,
	actor: Id<AuthAccount>,
	action: &str,
	subject_type: &str,
	subject_id: uuid::Uuid,
	payload: serde_json::Value,
) -> Result<AuditEvent, ApiError> {
	Ok(NewAuditEvent {
		entity_id,
		actor_id: actor,
		action: action.to_owned(),
		subject_type: Some(subject_type.to_owned()),
		subject_id: Some(subject_id),
		payload_json: payload.to_string(),
	}
	.insert(conn)
	.await?)
}
