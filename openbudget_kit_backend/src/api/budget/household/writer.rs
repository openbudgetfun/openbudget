//! The few register writes the household slice makes itself: opening
//! balances, recurring posts and account deletion's transfer clean-up.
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

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Account;
use openbudget_db::AuditEvent;
use openbudget_db::Connection;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::LedgerAccount;
use openbudget_db::LedgerPeriodLock;
use openbudget_db::NewAuditEvent;
use openbudget_db::NewLedgerAccount;
use openbudget_db::NewTransaction;
use openbudget_db::NewTransactionLine;
use openbudget_db::Payee;
use openbudget_db::RecurringTransaction;
use openbudget_db::Timestamp;
use openbudget_db::Transaction;
use openbudget_db::Transfer;
use serde_json::json;

use super::fx;
use super::locks;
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
	let mut account = Account::query().filter(|a| a.id.eq(account_id)).one(conn).await?;
	let next = account
		.balance_minor
		.checked_add(delta)
		.filter(|b| (-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(b))
		.ok_or_else(|| ApiError::validation("The account balance exceeds the safe minor-unit range"))?;
	account.balance_minor = next;
	account.save(conn).await?;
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
	let quote = fx::require_rate(conn, &account.currency_code, base, draft.date).await?;
	let base_amount = fx::convert(draft.amount_minor, &quote.rate, &account.currency_code, base)?;
	let row = NewTransaction {
		entity_id: entity.id,
		account_id: account.id,
		date: draft.date,
		amount_minor: draft.amount_minor,
		base_amount_minor: base_amount,
		fx_rate: quote.rate.clone(),
		fx_rate_date: quote.rate_date,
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

/// Deletes every transfer touching `account_id`, both legs, reversing the
/// surviving peer's cached balance. A reconciled or period-locked leg fails
/// the whole call.
pub(super) async fn delete_transfers_for_account(
	conn: &impl Connection,
	entity: &Entity,
	account_id: Id<Account>,
) -> Result<(), ApiError> {
	let own: Vec<Id<Transaction>> = Transaction::query()
		.filter(|t| t.account_id.eq(account_id))
		.all(conn)
		.await?
		.into_iter()
		.map(|t| t.id)
		.collect();
	if own.is_empty() {
		return Ok(());
	}
	let links = Transfer::query()
		.filter(|t| t.from_transaction_id.in_list(own.clone()) | t.to_transaction_id.in_list(own.clone()))
		.all(conn)
		.await?;
	if links.is_empty() {
		return Ok(());
	}
	let leg_ids: Vec<Id<Transaction>> = links
		.iter()
		.flat_map(|l| [l.from_transaction_id, l.to_transaction_id])
		.collect();
	let legs = Transaction::query().filter(|t| t.id.in_list(leg_ids.clone())).all(conn).await?;
	let mut accounts: Vec<uuid::Uuid> = legs.iter().map(|t| t.account_id.uuid()).collect();
	accounts.push(account_id.uuid());
	locks::rows(conn, "account", &accounts, locks::Mode::NoKeyUpdate).await?;
	let ids: Vec<uuid::Uuid> = legs.iter().map(|t| t.id.uuid()).collect();
	locks::rows(conn, "transaction", &ids, locks::Mode::Update).await?;
	let lock = period_lock(conn, entity).await?;
	for leg in &legs {
		if leg.status == "reconciled" {
			return Err(ApiError::validation("A reconciled transfer unlocks before money can change"));
		}
		if lock.is_some_and(|lock| leg.date <= lock) {
			return Err(ApiError::validation("The entity period lock rejects this date"));
		}
	}
	for leg in legs {
		if leg.account_id != account_id {
			move_balance(conn, leg.account_id, -leg.amount_minor).await?;
		}
		leg.destroy(conn).await?;
	}
	Ok(())
}

/// Creates the ledger account that mirrors a transactions-sourced money
/// account in a ledger-mode book and links the two, as the earlier
/// server's `LedgerAccountLinker` did. The caller holds the entity lock,
/// so two writers never allocate the same code.
///
/// PARITY-SEAM: replaced by books::attach_money_account once books lands.
pub(super) async fn attach_ledger_account(
	conn: &impl Connection,
	entity: &Entity,
	account: &mut Account,
	actor: Id<AuthAccount>,
) -> Result<(), ApiError> {
	if account.balance_source != "transactions" || account.ledger_account_id.is_some() {
		return Ok(());
	}
	let used: std::collections::HashSet<String> = LedgerAccount::query()
		.filter(|l| l.entity_id.eq(entity.id))
		.all(conn)
		.await?
		.into_iter()
		.map(|l| l.code)
		.collect();
	let code = (1000_u32..)
		.map(|c| c.to_string())
		.find(|c| !used.contains(c))
		.expect("an unused code exists");
	let kind = if LIABILITIES.contains(&account.kind.as_str()) { "liability" } else { "asset" };
	let currency = (account.currency_code != entity.base_currency_code).then(|| account.currency_code.clone());
	let ledger = NewLedgerAccount {
		entity_id: entity.id,
		code: code.clone(),
		name: account.name.clone(),
		kind: kind.to_owned(),
		system_role: None,
		currency_code: currency.clone(),
		tax_category_code: None,
		archived_at: None,
	}
	.insert(conn)
	.await?;
	NewAuditEvent {
		entity_id: entity.id,
		actor_id: actor,
		action: "ledgerAccountCreated".to_owned(),
		subject_type: Some("ledgerAccount".to_owned()),
		subject_id: Some(ledger.id.uuid()),
		payload_json: json!({
			"before": null,
			"after": {
				"code": code,
				"name": account.name,
				"type": kind,
				"systemRole": null,
				"currencyCode": currency,
				"accountId": account.id.to_string(),
			},
		})
		.to_string(),
	}
	.insert(conn)
	.await?;
	account.ledger_account_id = Some(ledger.id.uuid());
	account.save(conn).await?;
	Ok(())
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
