//! The nightly balance check, ported from the earlier server's
//! `AccountBalanceService.verify` (daily at 03:00 UTC).
//!
//! The register writes cached balances as deltas, so a crash or a bug can
//! leave `balance_minor` apart from the movements that explain it. This
//! finds such accounts and repairs them from their rows. Only balances the
//! register derives are touched: an account whose source is not
//! `transactions` (valuations, wallets) or whose balance a linked bank
//! reports is someone else's to keep, and is never overwritten here.
//!
//! Each repair locks the account's book, then the account, and recomputes
//! under both, as every register write takes them in that order. A write
//! that lands while the check runs either commits first (and is counted in
//! the sum) or waits and then adds its delta to the repaired figure, so no
//! movement is lost.

use chrono::Timelike;
use openbudget_db::Account;
use openbudget_db::HISTORY;
use openbudget_db::NewAuditEvent;
use openbudget_db::Value as Sql;

use super::*;
use crate::background::Now as Timestamp;

/// Counts of one check, for the log line. Counts only: never names,
/// amounts or ids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BalanceCheck {
	/// Accounts whose balance the register derives.
	pub checked: usize,
	/// Accounts whose cached balance was repaired.
	pub repaired: usize,
	/// Accounts whose repair failed; the next night tries again.
	pub failed: usize,
}

/// The hour of the day, in UTC, the check runs, as the earlier server did.
const HOUR_UTC: u32 = 3;

fn mark(dialect: Dialect, n: usize) -> String {
	match dialect {
		Dialect::Postgres => format!("${n}"),
		Dialect::Sqlite => format!("?{n}"),
	}
}

fn uuid_of(value: &Sql) -> Option<uuid::Uuid> {
	match value {
		Sql::Uuid(id) => Some(*id),
		Sql::Bytes(bytes) => uuid::Uuid::from_slice(bytes).ok(),
		Sql::Text(text) => uuid::Uuid::parse_str(text).ok(),
		_ => None,
	}
}

fn int_of(value: &Sql) -> Option<i64> {
	match value {
		Sql::Int(n) => Some(*n),
		Sql::Text(text) => text.parse().ok(),
		_ => None,
	}
}

/// The sum the register's balance of `account` must equal: every movement
/// but the history its opening balance already holds.
async fn movements(conn: &impl Read, account: Id<Account>) -> Result<i64> {
	let sql = format!(
		"SELECT CAST(COALESCE(SUM(\"amount_minor\"), 0) AS BIGINT) FROM \"transaction\" WHERE \"account_id\" = {} AND \"kind\" <> '{HISTORY}'",
		mark(conn.dialect(), 1)
	);
	let rows = conn
		.fetch(Statement {
			sql,
			args: vec![Sql::Uuid(account.uuid())],
		})
		.await?;
	rows.first()
		.and_then(|row| row.first())
		.and_then(int_of)
		.ok_or_else(|| ApiError::internal("The account's movements did not sum"))
}

/// The job runner's entry: runs the check in the 03:00 UTC hour and does
/// nothing in the others, so an hourly tick runs it once a day.
pub(crate) async fn nightly(state: &BackendState, now: Timestamp) -> crate::background::Outcome {
	if now.hour() != HOUR_UTC {
		return Ok(crate::background::Report::default());
	}
	let check = verify_balances(state, now).await.map_err(|_| "database unavailable")?;
	Ok(crate::background::Report {
		done: check.repaired,
		skipped: 0,
		failed: check.failed,
	})
}

/// Finds every register-derived balance that differs from its movements
/// and repairs it, one account per transaction.
pub(crate) async fn verify_balances(state: &BackendState, now: Timestamp) -> Result<BalanceCheck> {
	let db = &state.db;
	let sql = format!(
		"SELECT a.\"id\", a.\"balance_minor\", \
		CAST(COALESCE((SELECT SUM(t.\"amount_minor\") FROM \"transaction\" t \
		WHERE t.\"account_id\" = a.\"id\" AND t.\"kind\" <> '{HISTORY}'), 0) AS BIGINT) \
		FROM \"account\" a \
		WHERE a.\"balance_source\" = 'transactions' AND a.\"plaid_connection_id\" IS NULL"
	);
	let rows = db.fetch(Statement { sql, args: vec![] }).await?;
	let mut check = BalanceCheck::default();
	let mut drifted = Vec::new();
	for row in &rows {
		check.checked += 1;
		let (Some(id), Some(cached), Some(actual)) = (uuid_of(&row[0]), int_of(&row[1]), int_of(&row[2])) else {
			check.failed += 1;
			continue;
		};
		if cached != actual {
			drifted.push(Id::<Account>::from_uuid(id));
		}
	}
	for id in drifted {
		match repair(state, id, now).await {
			Ok(true) => check.repaired += 1,
			Ok(false) => {}
			Err(_) => check.failed += 1,
		}
	}
	Ok(check)
}

/// Repairs one account under its book's lock and its own; answers whether
/// it changed. A write that fixed it, or a source that changed, since the
/// scan leaves it alone.
async fn repair(state: &BackendState, id: Id<Account>, now: Timestamp) -> Result<bool> {
	state
		.db
		.transaction(async |tx| {
			let Some(seen) = Account::query().filter(|a| a.id.eq(id)).first(tx).await? else {
				return Ok(false);
			};
			if tx.dialect() == Dialect::Postgres {
				for (sql, key) in [
					("SELECT \"id\" FROM \"entity\" WHERE \"id\" = $1 FOR NO KEY UPDATE", seen.entity_id.uuid()),
					("SELECT \"id\" FROM \"account\" WHERE \"id\" = $1 FOR UPDATE", id.uuid()),
				] {
					tx.fetch(Statement {
						sql: sql.to_owned(),
						args: vec![Sql::Uuid(key)],
					})
					.await?;
				}
			}
			let Some(account) = Account::query().filter(|a| a.id.eq(id)).first(tx).await? else {
				return Ok(false);
			};
			if account.entity_id != seen.entity_id
				|| account.balance_source != "transactions"
				|| account.plaid_connection_id.is_some()
			{
				return Ok(false);
			}
			let actual = movements(tx, id).await?;
			if actual == account.balance_minor {
				return Ok(false);
			}
			if actual.unsigned_abs() > MAX_SAFE_MINOR.unsigned_abs() {
				return Err(invalid("Balance exceeds safe minor unit range"));
			}
			let dialect = tx.dialect();
			tx.execute(Statement {
				sql: format!(
					"UPDATE \"account\" SET \"balance_minor\" = {}, \"updated_at\" = {} WHERE \"id\" = {}",
					mark(dialect, 1),
					mark(dialect, 2),
					mark(dialect, 3)
				),
				args: vec![Sql::Int(actual), Sql::Timestamp(Utc::now()), Sql::Uuid(id.uuid())],
			})
			.await?;
			// The earlier server's record: the system actor (the nil id), the
			// cached and the true figure.
			NewAuditEvent {
				entity_id: account.entity_id,
				actor_id: Id::from_uuid(uuid::Uuid::nil()),
				action: "balanceRepaired".to_owned(),
				subject_type: Some("account".to_owned()),
				subject_id: Some(id.uuid()),
				payload_json: serde_json::json!({
					"cached": account.balance_minor,
					"actual": actual,
					"checkedAt": now.to_rfc3339(),
				})
				.to_string(),
			}
			.insert(tx)
			.await?;
			Ok(true)
		})
		.await
}
