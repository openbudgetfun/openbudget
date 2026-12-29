//! Tax coding: an envelope's default category and one line's tax fields.
//!
//! A line edit changes only the three tax fields. It follows the register's
//! lock order and guards (entity lock, posting account, reconciled, transfer,
//! posted journal, period lock), writes the same audit snapshot in ledger mode
//! and bumps the revision, but never re-runs the transaction writer.

use openbudget_db::Account;
use openbudget_db::Envelope;
use openbudget_db::Journal;
use openbudget_db::LedgerPeriodLock;
use openbudget_db::NewAuditEvent;
use openbudget_db::Payee;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::Transfer;
use openbudget_db::Tx;
use serde_json::Value;
use serde_json::json;

use super::Result;
use super::User;
use super::lock_entity;
use super::optional_int;
use super::optional_str;
use super::profile;
use super::require_writable;
use crate::api::budget::envelope_json;
use crate::api::budget::transaction_json;
use crate::api::budget::transaction_line_json;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::envelope_in;
use crate::api::state::parse_id;

const CONCURRENT: &str = "The transaction changed concurrently; retry the edit";

pub(super) async fn set_envelope(state: &BackendState, user: User, v: &Value) -> Result<Value> {
	let id = parse_id::<Envelope>(v["envelopeId"].as_str().unwrap_or_default(), "envelopeId")?;
	let discovered = Envelope::query()
		.filter(|e| e.id.eq(id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Envelope not found."))?;
	let (entity, _) = state
		.require_entity(user, discovered.entity_id, RoleLevel::Books)
		.await?;
	// Before anyone has said where the budget pays tax there is no profile to
	// have, and the codes offered are the universal ones, which hold anywhere.
	if entity.tax_country().is_some() {
		profile::require(&state.db, &entity).await?;
	}
	let code = profile::normalise(optional_str(v, "code")?);
	let tx = state.db.begin().await?;
	let entity = require_writable(lock_entity(&tx, user, entity.id, RoleLevel::Books).await?)?;
	profile::require_code(&entity, code.as_deref())?;
	let mut envelope = Envelope::query()
		.filter(|e| e.id.eq(id) & e.entity_id.eq(entity.id))
		.first(&tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Envelope not found."))?;
	if envelope.tax_category_code != code {
		envelope.tax_category_code = code;
		envelope.save(&tx).await?;
	}
	tx.commit().await?;
	let envelope = envelope_in(&state.db, entity.id, id).await?;
	Ok(json!(envelope_json(&envelope)))
}

pub(super) async fn set_line(state: &BackendState, user: User, v: &Value) -> Result<Value> {
	let clear = match &v["clearTaxCategoryCode"] {
		Value::Null => false,
		Value::Bool(b) => *b,
		_ => return Err(ApiError::validation("clearTaxCategoryCode must be a bool")),
	};
	let code = profile::normalise(optional_str(v, "taxCategoryCode")?);
	if clear && code.is_some() {
		return Err(ApiError::validation(
			"clearTaxCategoryCode cannot be combined with taxCategoryCode",
		));
	}
	let business = optional_int(v, "businessUsePercent")?;
	if business.is_some_and(|n| !(0..=100).contains(&n)) {
		return Err(ApiError::validation(
			"businessUsePercent must be between 0 and 100",
		));
	}
	let sales = optional_int(v, "salesTaxMinor")?;
	let line_id = parse_id::<TransactionLine>(
		v["transactionLineId"].as_str().unwrap_or_default(),
		"transactionLineId",
	)?;

	// Discover the owning entity first, then lock it before reading anything
	// that will be written, exactly as the register does.
	let discovered = TransactionLine::query()
		.filter(|l| l.id.eq(line_id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Transaction line not found"))?;
	let discovered_header = Transaction::query()
		.filter(|t| t.id.eq(discovered.transaction_id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Transaction not found"))?;
	state
		.require_entity(user, discovered_header.entity_id, RoleLevel::Books)
		.await?;

	let tx = state.db.begin().await?;
	let entity = require_writable(
		lock_entity(&tx, user, discovered_header.entity_id, RoleLevel::Books).await?,
	)?;
	let account = Account::query()
		.filter(|a| a.id.eq(discovered_header.account_id) & a.entity_id.eq(entity.id))
		.first(&tx)
		.await?
		.ok_or_else(|| ApiError::validation(CONCURRENT))?;
	let mut header = Transaction::query()
		.filter(|t| t.id.eq(discovered.transaction_id))
		.first(&tx)
		.await?
		.filter(|t| t.entity_id == entity.id && t.account_id == account.id)
		.ok_or_else(|| ApiError::validation(CONCURRENT))?;
	posting(&account)?;
	let lines = TransactionLine::query()
		.filter(|l| l.transaction_id.eq(header.id))
		.order_by(|l| l.sort_order.asc())
		.order_by(|l| l.id.asc())
		.all(&tx)
		.await?;
	let Some(target) = lines.iter().find(|l| l.id == line_id).cloned() else {
		return Err(ApiError::not_found("Transaction line not found"));
	};

	let next_code = if clear {
		None
	} else {
		code.or_else(|| target.tax_category_code.clone())
	};
	let next_business = business.map(|n| n as i32).or(target.business_use_percent);
	let next_sales = sales.or(target.sales_tax_minor);
	if let Some(n) = next_sales
		&& n != 0
		&& (n.signum() != target.amount_minor.signum()
			|| n.unsigned_abs() > target.amount_minor.unsigned_abs())
	{
		return Err(ApiError::validation(
			"salesTaxMinor must share the line sign and fit inside it",
		));
	}
	if next_code != target.tax_category_code {
		profile::require_code(&entity, next_code.as_deref())?;
	}
	let changed = next_code != target.tax_category_code
		|| next_business != target.business_use_percent
		|| next_sales != target.sales_tax_minor;
	if changed {
		material_guards(&tx, &entity, &header).await?;
		if entity.accounting_mode == "ledger" {
			audit(&tx, user, &header, &lines).await?;
			header.revision += 1;
		}
		let mut row = target;
		row.tax_category_code = next_code;
		row.business_use_percent = next_business;
		row.sales_tax_minor = next_sales;
		row.save(&tx).await?;
		header.save(&tx).await?;
	}
	let out = view(&tx, &header).await?;
	tx.commit().await?;
	Ok(out)
}

/// The register writes only through a transaction-backed account.
fn posting(account: &Account) -> Result<()> {
	if !matches!(account.balance_source.as_str(), "transactions" | "manual") {
		return Err(ApiError {
			code: "StateError",
			..ApiError::validation("Transaction writes require a transactions account")
		});
	}
	Ok(())
}

/// The checks the register applies to any material change of a movement.
async fn material_guards(tx: &Tx, entity: &openbudget_db::Entity, t: &Transaction) -> Result<()> {
	if t.status == "reconciled" {
		return Err(ApiError::validation(
			"A reconciled transaction unlocks before money can change",
		));
	}
	if Transfer::query()
		.filter(|p| p.from_transaction_id.eq(t.id) | p.to_transaction_id.eq(t.id))
		.first(tx)
		.await?
		.is_some()
	{
		return Err(ApiError::validation(
			"A transfer leg changes only through updateTransfer",
		));
	}
	if t.external_id.is_some()
		&& Journal::query()
			.filter(|j| {
				j.entity_id.eq(t.entity_id)
					& j.source_transaction_id.eq(Some(t.id))
					& j.status.eq("posted".to_owned())
			})
			.first(tx)
			.await?
			.is_some()
	{
		return Err(ApiError::validation(
			"Reverse the linked book entry before changing this movement.",
		));
	}
	if entity.accounting_mode == "ledger"
		&& LedgerPeriodLock::query()
			.filter(|l| l.entity_id.eq(entity.id) & l.lock_date.gte(t.date))
			.first(tx)
			.await?
			.is_some()
	{
		return Err(ApiError::validation(
			"The entity period lock rejects this date",
		));
	}
	Ok(())
}

fn full_header(t: &Transaction) -> Value {
	let mut header = json!(transaction_json(t));
	header["externalId"] = json!(t.external_id);
	header["recurringTransactionId"] = json!(t.recurring_transaction_id);
	header
}

/// The register's ledger-mode audit snapshot of the movement before the edit.
async fn audit(tx: &Tx, user: User, t: &Transaction, lines: &[TransactionLine]) -> Result<()> {
	let before = json!({
		"transaction": full_header(t),
		"lines": lines.iter().map(transaction_line_json).collect::<Vec<_>>(),
	});
	NewAuditEvent {
		entity_id: t.entity_id,
		actor_id: user,
		action: "transactionEdited".into(),
		subject_type: Some("transaction".into()),
		subject_id: Some(t.id.uuid()),
		payload_json: json!({ "before": before }).to_string(),
	}
	.insert(tx)
	.await?;
	Ok(())
}

/// The register's transaction view: header, lines, account, payee, peer.
async fn view(tx: &Tx, t: &Transaction) -> Result<Value> {
	let lines = TransactionLine::query()
		.filter(|l| l.transaction_id.eq(t.id))
		.order_by(|l| l.sort_order.asc())
		.order_by(|l| l.id.asc())
		.all(tx)
		.await?;
	let account = Account::query()
		.filter(|a| a.id.eq(t.account_id) & a.entity_id.eq(t.entity_id))
		.first(tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Account not found"))?;
	let payee = match t.payee_id {
		Some(id) => Payee::query()
			.filter(|p| p.id.eq(id) & p.entity_id.eq(t.entity_id))
			.first(tx)
			.await?
			.map(|p| p.name),
		None => None,
	};
	let mut peer = Value::Null;
	if let Some(link) = Transfer::query()
		.filter(|p| p.from_transaction_id.eq(t.id) | p.to_transaction_id.eq(t.id))
		.first(tx)
		.await?
	{
		let other = if link.from_transaction_id == t.id {
			link.to_transaction_id
		} else {
			link.from_transaction_id
		};
		if let Some(p) = Transaction::query()
			.filter(|x| x.id.eq(other))
			.first(tx)
			.await?
		{
			if let Some(acc) = Account::query()
				.filter(|a| a.id.eq(p.account_id) & a.entity_id.eq(p.entity_id))
				.first(tx)
				.await?
			{
				peer = json!({
					"transferId": link.id,
					"transactionId": p.id,
					"accountId": acc.id,
					"accountName": acc.name,
					"entityId": p.entity_id,
					"amountMinor": p.amount_minor,
					"currencyCode": acc.currency_code,
				});
			}
		}
	}
	Ok(json!({
		"transaction": full_header(t),
		"lines": lines.iter().map(transaction_line_json).collect::<Vec<_>>(),
		"accountCurrencyCode": account.currency_code,
		"accountName": account.name,
		"payeeName": payee,
		"transferPeer": peer,
	}))
}
