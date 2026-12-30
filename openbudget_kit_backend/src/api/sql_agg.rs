//! Dialect-safe SQL pushdown aggregates (`Dialect::Sqlite` `?1` and
//! `Dialect::Postgres` `$1`) for high-volume budgeting, reporting, ledger,
//! tax, and MCP queries.
//!
//! Avoids loading thousands of full ORM rows into Rust when the caller only
//! needs grouped integer minor-unit totals.

use std::collections::BTreeMap;
use std::collections::HashMap;

use chrono::DateTime;
use chrono::Utc;
use openbudget_db::Account;
use openbudget_db::Db;
use openbudget_db::DbError;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::HISTORY;
use openbudget_db::Id;
use openbudget_db::LedgerAccount;
use openbudget_db::MonzoConnection;
use openbudget_db::Read;
use openbudget_db::SimplefinConnection;
use openbudget_db::Statement;
use openbudget_db::Value;
use uuid::Uuid;

fn ph(dialect: Dialect, index: usize) -> String {
	match dialect {
		Dialect::Postgres => format!("${index}"),
		Dialect::Sqlite => format!("?{index}"),
	}
}

fn ym_expr(dialect: Dialect, qualified_col: &str) -> String {
	match dialect {
		Dialect::Postgres => format!("to_char({qualified_col} AT TIME ZONE 'UTC', 'YYYY-MM')"),
		Dialect::Sqlite => format!("substr({qualified_col}, 1, 7)"),
	}
}

/// Parses `"YYYY-MM"` into OpenBudget's `YYYYMM` integer month key.
fn parse_ym_key(raw: &str) -> Option<i32> {
	let b = raw.as_bytes();
	if b.len() < 7 || b[4] != b'-' {
		return None;
	}
	let y = raw[0..4].parse::<i32>().ok()?;
	let m = raw[5..7].parse::<i32>().ok()?;
	(1..=12).contains(&m).then_some(y * 100 + m)
}

fn decode_i64(val: &Value) -> Result<i64, DbError> {
	match val {
		Value::Int(n) => Ok(*n),
		_ => Err(leptoskit_db::DecodeError::unexpected("integer minor units", val).into()),
	}
}

#[test]
fn monetary_aggregates_require_integer_values() {
	assert_eq!(decode_i64(&Value::Int(-123)).unwrap(), -123);
	for invalid in [Value::Float(1.5), Value::Null, Value::Text("42".into())] {
		assert!(decode_i64(&invalid).is_err());
	}
}

fn decode_str(val: &Value) -> Option<&str> {
	match val {
		Value::Text(s) => Some(s.as_str()),
		_ => None,
	}
}

fn decode_id<T>(val: &Value) -> Option<Id<T>> {
	match val {
		Value::Uuid(u) => Some(Id::from_uuid(*u)),
		Value::Bytes(bytes) => Uuid::from_slice(bytes).ok().map(Id::from_uuid),
		Value::Text(s) => Uuid::parse_str(s).ok().map(Id::from_uuid),
		_ => None,
	}
}

fn build_envelope_activity_stmt(
	dialect: Dialect,
	entity_id: Id<Entity>,
	on_budget_only: bool,
	exclude_transfers: bool,
) -> Statement {
	let ym = ym_expr(dialect, "tx.\"date\"");
	let p1 = ph(dialect, 1);

	let mut args = vec![Value::Uuid(entity_id.uuid())];
	let (join_acc, on_budget_clause) = if on_budget_only {
		let p2 = ph(dialect, 2);
		args.push(Value::Bool(true));
		(
			"INNER JOIN \"account\" a ON a.\"id\" = tx.\"account_id\"",
			format!(" AND a.\"on_budget\" = {p2}"),
		)
	} else {
		("", String::new())
	};
	let transfer_clause = if exclude_transfers {
		" AND tx.\"kind\" <> 'transfer'"
	} else {
		""
	};

	let sql = format!(
		"SELECT tl.\"envelope_id\", {ym} AS ym, \
		 CAST(COALESCE(SUM(CASE WHEN tl.\"id\" IS NULL THEN tx.\"base_amount_minor\" ELSE tl.\"base_amount_minor\" END), 0) AS BIGINT) \
		 FROM \"transaction\" tx \
		 {join_acc} \
		 LEFT JOIN \"transaction_line\" tl ON tl.\"transaction_id\" = tx.\"id\" \
		 WHERE tx.\"entity_id\" = {p1}{on_budget_clause}{transfer_clause} \
		 GROUP BY tl.\"envelope_id\", ym"
	);

	Statement { sql, args }
}

/// Aggregates monthly envelope activity (`Some(envelope_id)`) and uncategorized /
/// unlined cash flows (`None`) in a single `LEFT JOIN` SQL query, replacing full
/// `Transaction` + chunked `TransactionLine` scans.
pub async fn envelope_activity_and_flows(
	db: &Db,
	entity_id: Id<Entity>,
	on_budget_only: bool,
	exclude_transfers: bool,
) -> Result<Vec<(Option<Id<Envelope>>, i32, i64)>, DbError> {
	let stmt =
		build_envelope_activity_stmt(db.dialect(), entity_id, on_budget_only, exclude_transfers);
	let rows = db.fetch(stmt).await?;

	let mut out = Vec::with_capacity(rows.len());
	for row in &rows {
		if row.len() >= 3
			&& let Some(month_key) = decode_str(&row[1]).and_then(parse_ym_key)
		{
			out.push((decode_id::<Envelope>(&row[0]), month_key, decode_i64(&row[2])?));
		}
	}

	Ok(out)
}

fn build_monthly_flows_stmt(dialect: Dialect, entity_id: Id<Entity>) -> Statement {
	let ym = ym_expr(dialect, "\"date\"");
	let p1 = ph(dialect, 1);
	Statement {
		sql: format!(
			"SELECT {ym} AS ym, CAST(COALESCE(SUM(\"base_amount_minor\"), 0) AS BIGINT) \
			 FROM \"transaction\" \
			 WHERE \"entity_id\" = {p1} \
			 GROUP BY ym"
		),
		args: vec![Value::Uuid(entity_id.uuid())],
	}
}

/// Sums `base_amount_minor` per `YYYYMM` month across an entity's transactions in SQL.
pub async fn monthly_flows_for_entity(
	db: &Db,
	entity_id: Id<Entity>,
) -> Result<BTreeMap<i32, i64>, DbError> {
	let rows = db
		.fetch(build_monthly_flows_stmt(db.dialect(), entity_id))
		.await?;
	let mut flows = BTreeMap::new();
	for row in &rows {
		if row.len() >= 2
			&& let Some(month_key) = decode_str(&row[0]).and_then(parse_ym_key)
		{
			*flows.entry(month_key).or_insert(0) += decode_i64(&row[1])?;
		}
	}
	Ok(flows)
}

fn build_account_balances_stmt(dialect: Dialect, account_id: Id<Account>) -> Statement {
	let p1 = ph(dialect, 1);
	Statement {
		sql: format!(
			"SELECT \
			 CAST(COALESCE(SUM(CASE WHEN \"status\" = 'uncleared' THEN 0 ELSE \"amount_minor\" END), 0) AS BIGINT), \
			 CAST(COALESCE(SUM(CASE WHEN \"status\" = 'uncleared' THEN \"amount_minor\" ELSE 0 END), 0) AS BIGINT) \
			 FROM \"transaction\" tx \
			 WHERE tx.\"account_id\" = {p1} AND tx.\"kind\" <> '{HISTORY}' AND EXISTS (SELECT 1 FROM \"account\" a \
			 WHERE a.\"id\" = tx.\"account_id\" AND a.\"entity_id\" = tx.\"entity_id\")"
		),
		args: vec![Value::Uuid(account_id.uuid())],
	}
}

/// Computes `(cleared_minor, uncleared_minor)` for one account in a single SQL query.
/// History is in neither: the opening balance already holds what it did.
pub async fn account_balances_by_status(
	db: &Db,
	account_id: Id<Account>,
) -> Result<(i64, i64), DbError> {
	let rows = db
		.fetch(build_account_balances_stmt(db.dialect(), account_id))
		.await?;
	if let Some(row) = rows.first()
		&& row.len() >= 2
	{
		return Ok((decode_i64(&row[0])?, decode_i64(&row[1])?));
	}
	Ok((0, 0))
}

fn build_account_totals_stmt(dialect: Dialect, entity_id: Id<Entity>) -> Statement {
	let p1 = ph(dialect, 1);
	Statement {
		sql: format!(
			"SELECT \"account_id\", CAST(COALESCE(SUM(\"amount_minor\"), 0) AS BIGINT) \
			 FROM \"transaction\" \
			 WHERE \"entity_id\" = {p1} \
			 GROUP BY \"account_id\""
		),
		args: vec![Value::Uuid(entity_id.uuid())],
	}
}

/// Sums `amount_minor` per `account_id` for an entity in SQL.
pub async fn account_totals_for_entity(
	db: &Db,
	entity_id: Id<Entity>,
) -> Result<HashMap<Id<Account>, i64>, DbError> {
	let rows = db
		.fetch(build_account_totals_stmt(db.dialect(), entity_id))
		.await?;
	let mut map = HashMap::with_capacity(rows.len());
	for row in &rows {
		if row.len() >= 2
			&& let Some(aid) = decode_id::<Account>(&row[0])
		{
			map.insert(aid, decode_i64(&row[1])?);
		}
	}
	Ok(map)
}

fn build_spending_totals_stmt(
	dialect: Dialect,
	entity_id: Id<Entity>,
	from: Option<DateTime<Utc>>,
	to: Option<DateTime<Utc>>,
	exclude_transfers: bool,
) -> Statement {
	let mut sql = format!(
		"SELECT \
		 CAST(COALESCE(SUM(CASE WHEN \"base_amount_minor\" > 0 THEN \"base_amount_minor\" ELSE 0 END), 0) AS BIGINT), \
		 CAST(COALESCE(SUM(CASE WHEN \"base_amount_minor\" < 0 THEN -\"base_amount_minor\" ELSE 0 END), 0) AS BIGINT) \
		 FROM \"transaction\" \
		 WHERE \"entity_id\" = {}",
		ph(dialect, 1)
	);
	let mut args = vec![Value::Uuid(entity_id.uuid())];
	if let Some(f) = from {
		args.push(Value::Timestamp(f));
		sql.push_str(&format!(" AND \"date\" >= {}", ph(dialect, args.len())));
	}
	if let Some(t) = to {
		args.push(Value::Timestamp(t));
		sql.push_str(&format!(" AND \"date\" <= {}", ph(dialect, args.len())));
	}
	if exclude_transfers {
		sql.push_str(" AND \"kind\" <> 'transfer'");
	}
	Statement { sql, args }
}

/// Sums `(total_inflow_minor, total_outflow_minor)` directly in SQL.
pub async fn spending_inflow_outflow(
	db: &Db,
	entity_id: Id<Entity>,
	from: Option<DateTime<Utc>>,
	to: Option<DateTime<Utc>>,
	exclude_transfers: bool,
) -> Result<(i64, i64), DbError> {
	let rows = db
		.fetch(build_spending_totals_stmt(
			db.dialect(),
			entity_id,
			from,
			to,
			exclude_transfers,
		))
		.await?;
	if let Some(row) = rows.first()
		&& row.len() >= 2
	{
		return Ok((decode_i64(&row[0])?, decode_i64(&row[1])?));
	}
	Ok((0, 0))
}

fn build_spending_by_envelope_stmt(
	dialect: Dialect,
	entity_id: Id<Entity>,
	from: Option<DateTime<Utc>>,
	to: Option<DateTime<Utc>>,
) -> Statement {
	let mut sql = format!(
		"SELECT tl.\"envelope_id\", CAST(COALESCE(SUM(-tl.\"base_amount_minor\"), 0) AS BIGINT) \
		 FROM \"transaction_line\" tl \
		 INNER JOIN \"transaction\" tx ON tx.\"id\" = tl.\"transaction_id\" \
		 WHERE tx.\"entity_id\" = {} AND tl.\"base_amount_minor\" < 0",
		ph(dialect, 1)
	);
	let mut args = vec![Value::Uuid(entity_id.uuid())];
	if let Some(f) = from {
		args.push(Value::Timestamp(f));
		sql.push_str(&format!(" AND tx.\"date\" >= {}", ph(dialect, args.len())));
	}
	if let Some(t) = to {
		args.push(Value::Timestamp(t));
		sql.push_str(&format!(" AND tx.\"date\" <= {}", ph(dialect, args.len())));
	}
	sql.push_str(" GROUP BY tl.\"envelope_id\"");
	Statement { sql, args }
}

/// Sums negative `transaction_line.base_amount_minor` per `envelope_id` in SQL.
pub async fn spending_by_envelope(
	db: &Db,
	entity_id: Id<Entity>,
	from: Option<DateTime<Utc>>,
	to: Option<DateTime<Utc>>,
) -> Result<Vec<(Option<Id<Envelope>>, i64)>, DbError> {
	let rows = db
		.fetch(build_spending_by_envelope_stmt(db.dialect(), entity_id, from, to))
		.await?;
	let mut out = Vec::with_capacity(rows.len());
	for row in &rows {
		if row.len() >= 2 {
			out.push((decode_id::<Envelope>(&row[0]), decode_i64(&row[1])?));
		}
	}
	Ok(out)
}

fn build_trial_balance_stmt(
	dialect: Dialect,
	entity_id: Id<Entity>,
	as_of: Option<DateTime<Utc>>,
) -> Statement {
	let mut sql = format!(
		"SELECT jl.\"ledger_account_id\", \
		 CAST(COALESCE(SUM(jl.\"base_debit_minor\"), 0) AS BIGINT), \
		 CAST(COALESCE(SUM(jl.\"base_credit_minor\"), 0) AS BIGINT) \
		 FROM \"journal_line\" jl \
		 INNER JOIN \"journal\" j ON j.\"id\" = jl.\"journal_id\" \
		 WHERE j.\"entity_id\" = {} AND j.\"status\" IN ('posted', 'reversed')",
		ph(dialect, 1)
	);
	let mut args = vec![Value::Uuid(entity_id.uuid())];
	if let Some(d) = as_of {
		args.push(Value::Timestamp(d));
		sql.push_str(&format!(" AND j.\"date\" <= {}", ph(dialect, args.len())));
	}
	sql.push_str(" GROUP BY jl.\"ledger_account_id\"");
	Statement { sql, args }
}

/// Count the original up to reversal and both postings afterwards.
/// Aggregates posted journal lines per `ledger_account_id` directly in SQL.
pub async fn trial_balance_totals(
	db: &impl Read,
	entity_id: Id<Entity>,
	as_of: Option<DateTime<Utc>>,
) -> Result<Vec<(Id<LedgerAccount>, i64, i64)>, DbError> {
	let rows = db
		.fetch(build_trial_balance_stmt(db.dialect(), entity_id, as_of))
		.await?;
	let mut out = Vec::with_capacity(rows.len());
	for row in &rows {
		if row.len() >= 3
			&& let Some(acc_id) = decode_id::<LedgerAccount>(&row[0])
		{
			out.push((acc_id, decode_i64(&row[1])?, decode_i64(&row[2])?));
		}
	}
	Ok(out)
}

/// The Monzo connections whose person may not edit their budget: neither its
/// owner, nor a member whose role `RoleLevel::Editor` is granted by. That is
/// how `BackendState::require_entity` decides, and a test holds the two
/// together. It reads keys only, so the sealed secrets of a connection that
/// stays are never loaded.
pub async fn monzo_without_editor(db: &impl Read) -> Result<Vec<Id<MonzoConnection>>, DbError> {
	without_editor(db, "monzo_connection").await
}

/// The same for the connections made with a pasted token.
pub async fn simplefin_without_editor(
	db: &impl Read,
) -> Result<Vec<Id<SimplefinConnection>>, DbError> {
	without_editor(db, "simplefin_connection").await
}

async fn without_editor<T>(db: &impl Read, table: &'static str) -> Result<Vec<Id<T>>, DbError> {
	let rows = db
		.fetch(Statement {
			sql: format!(
				"SELECT c.\"id\" FROM \"{table}\" c \
			 INNER JOIN \"entity\" e ON e.\"id\" = c.\"entity_id\" \
			 WHERE e.\"owner_id\" <> c.\"user_id\" AND NOT EXISTS (SELECT 1 FROM \"entity_member\" m \
			 WHERE m.\"entity_id\" = c.\"entity_id\" AND m.\"user_id\" = c.\"user_id\" \
			 AND m.\"role\" IN ('admin', 'editor'))"
			),
			args: Vec::new(),
		})
		.await?;
	Ok(rows
		.iter()
		.filter_map(|row| row.first().and_then(decode_id))
		.collect())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn sql_builders_emit_dialect_specific_placeholders_for_sqlite_and_postgres() {
		let eid = Id::<Entity>::from_uuid(Uuid::nil());
		let aid = Id::<Account>::from_uuid(Uuid::nil());
		let now = Utc::now();

		for dialect in [Dialect::Sqlite, Dialect::Postgres] {
			let expect_p1 = if dialect == Dialect::Postgres { "$1" } else { "?1" };
			let expect_p2 = if dialect == Dialect::Postgres { "$2" } else { "?2" };

			let act = build_envelope_activity_stmt(dialect, eid, true, false);
			assert!(act.sql.contains(expect_p1) && act.sql.contains(expect_p2));
			assert!(act.sql.contains("LEFT JOIN"));

			let tb = build_trial_balance_stmt(dialect, eid, Some(now));
			assert!(tb.sql.contains(expect_p1) && tb.sql.contains(expect_p2));

			let sp = build_spending_totals_stmt(dialect, eid, Some(now), Some(now), true);
			assert!(sp.sql.contains(expect_p1) && sp.sql.contains(expect_p2));

			let ab = build_account_balances_stmt(dialect, aid);
			assert!(ab.sql.contains(expect_p1));

		}

		assert_eq!(parse_ym_key("2026-12"), Some(202612));
		assert_eq!(parse_ym_key("2025-01"), Some(202501));
		assert_eq!(parse_ym_key("bad"), None);
	}

	#[tokio::test]
	async fn sql_aggregates_match_exact_integer_totals_on_sqlite() {
		use openbudget_db::{
			NewAccount, NewCategory, NewEntity, NewEnvelope, NewJournal, NewJournalLine,
			NewLedgerAccount, NewTransaction, NewTransactionLine,
		};

		let db = openbudget_db::open_in_memory().await.expect("in-memory db");
		let state = crate::api::state::BackendState::new(
			db.clone(),
			"https://app.openbudget.test",
			b"sql-agg-test-key",
			None,
		)
		.expect("state");
		let auth = crate::api::auth::register_email_password(
			&state,
			"sqlagg@openbudget.test",
			"CorrectHorseBatteryStaple1!",
			&leptoskit_auth::RequestInfo::default(),
		)
		.await
		.expect("register");
		let owner_id = Id::from_uuid(Uuid::parse_str(&auth.auth_user_id).unwrap());

		// Verify auth & entity caches hit and invalidate cleanly
		let resolved1 = state.resolve_user_token(&auth.token).await.expect("auth 1");
		let resolved2 = state.resolve_user_token(&auth.token).await.expect("auth 2 cached");
		assert_eq!(resolved1, owner_id);
		assert_eq!(resolved2, owner_id);
		state.invalidate_session_token(&auth.token);

		let entity = NewEntity {
			owner_id,
			name: "SQL Agg Test".into(),
			kind: "company".into(),
			country_code: "GB".into(),
			base_currency_code: "GBP".into(),
			time_zone: "Europe/London".into(),
			accounting_mode: "ledger".into(),
			fiscal_year_end_month: 3,
			fiscal_year_end_day: 31,
			include_in_net_worth: true,
			linked_personal_entity_id: None,
			sort_order: 0,
			archived_at: None,
			tax_country_known: true,
		}
		.insert(&db)
		.await
		.unwrap();

		let (e1, role1) = state
			.require_entity(owner_id, entity.id, crate::api::state::RoleLevel::Owner)
			.await
			.expect("require_entity");
		assert_eq!(e1.id, entity.id);
		assert_eq!(role1, "owner");
		state.invalidate_entity(entity.id);

		let on_acc = NewAccount {
			entity_id: entity.id,
			name: "Current".into(),
			kind: "checking".into(),
			currency_code: "GBP".into(),
			balance_source: "transactions".into(),
			balance_minor: 0,
			on_budget: true,
			institution_id: None,
			plaid_connection_id: None,
			plaid_account_id: None,
			reported_balance_minor: None,
			reported_balance_at: None,
			ledger_account_id: None,
			reconciled_through_date: None,
			note: None,
			sort_order: 0,
			closed_at: None,
		}
		.insert(&db)
		.await
		.unwrap();

		let off_acc = NewAccount {
			entity_id: entity.id,
			name: "Brokerage".into(),
			kind: "investment".into(),
			currency_code: "GBP".into(),
			balance_source: "manual".into(),
			balance_minor: 0,
			on_budget: false,
			institution_id: None,
			plaid_connection_id: None,
			plaid_account_id: None,
			reported_balance_minor: None,
			reported_balance_at: None,
			ledger_account_id: None,
			reconciled_through_date: None,
			note: None,
			sort_order: 1,
			closed_at: None,
		}
		.insert(&db)
		.await
		.unwrap();

		let cat = NewCategory {
			entity_id: entity.id,
			name: "Bills".into(),
			sort_order: 0,
			is_hidden: false,
		}
		.insert(&db)
		.await
		.unwrap();
		let env = NewEnvelope {
			entity_id: entity.id,
			category_id: cat.id,
			name: "Groceries".into(),
			sort_order: 0,
			note: None,
			tax_category_code: None,
			default_ledger_account_id: None,
			is_hidden: false,
		}
		.insert(&db)
		.await
		.unwrap();

		let d1 = chrono::NaiveDate::from_ymd_opt(2026, 11, 10)
			.unwrap()
			.and_hms_opt(12, 0, 0)
			.unwrap()
			.and_utc();
		let d2 = chrono::NaiveDate::from_ymd_opt(2026, 12, 5)
			.unwrap()
			.and_hms_opt(12, 0, 0)
			.unwrap()
			.and_utc();

		// 1. On-budget cleared inflow (no lines)
		let _t_in = NewTransaction {
			entity_id: entity.id,
			account_id: on_acc.id,
			date: d1,
			amount_minor: 100_000,
			base_amount_minor: 100_000,
			fx_rate: "1".into(),
			fx_rate_date: d1,
			fx_rate_source: "identity".into(),
			kind: "standard".into(),
			status: "cleared".into(),
			flag: None,
			payee_id: None,
			description: "Salary".into(),
			memo: None,
			external_id: None,
			recurring_transaction_id: None,
			revision: 0,
		}
		.insert(&db)
		.await
		.unwrap();

		// 2. On-budget uncleared expense with envelope line & tax code
		let t_exp = NewTransaction {
			entity_id: entity.id,
			account_id: on_acc.id,
			date: d2,
			amount_minor: -12_500,
			base_amount_minor: -12_500,
			fx_rate: "1".into(),
			fx_rate_date: d2,
			fx_rate_source: "identity".into(),
			kind: "standard".into(),
			status: "uncleared".into(),
			flag: None,
			payee_id: None,
			description: "Tesco".into(),
			memo: None,
			external_id: None,
			recurring_transaction_id: None,
			revision: 0,
		}
		.insert(&db)
		.await
		.unwrap();
		NewTransactionLine {
			transaction_id: t_exp.id,
			amount_minor: -12_500,
			base_amount_minor: -12_500,
			envelope_id: Some(env.id),
			ledger_account_id: None,
			tax_category_code: Some("business_expense".into()),
			business_use_percent: None,
			sales_tax_minor: None,
			memo: None,
			sort_order: 0,
			filing: None,
		}
		.insert(&db)
		.await
		.unwrap();

		// 3. Off-budget transfer (excluded from on-budget fold and from non-transfer spending)
		let _t_off = NewTransaction {
			entity_id: entity.id,
			account_id: off_acc.id,
			date: d2,
			amount_minor: 50_000,
			base_amount_minor: 50_000,
			fx_rate: "1".into(),
			fx_rate_date: d2,
			fx_rate_source: "identity".into(),
			kind: "transfer".into(),
			status: "cleared".into(),
			flag: None,
			payee_id: None,
			description: "Transfer".into(),
			memo: None,
			external_id: None,
			recurring_transaction_id: None,
			revision: 0,
		}
		.insert(&db)
		.await
		.unwrap();

		// Check envelope_activity_and_flows (on-budget only: combines lined + unlined in 1 query)
		let mut aggs = envelope_activity_and_flows(&db, entity.id, true, false)
			.await
			.unwrap();
		aggs.sort_by_key(|(e, m, _)| (e.is_some(), *m));
		assert_eq!(
			aggs,
			vec![(None, 202611, 100_000), (Some(env.id), 202612, -12_500)]
		);

		// Check account_balances_by_status
		assert_eq!(
			account_balances_by_status(&db, on_acc.id).await.unwrap(),
			(100_000, -12_500)
		);

		// Check account_totals_for_entity
		let totals = account_totals_for_entity(&db, entity.id).await.unwrap();
		assert_eq!(totals.get(&on_acc.id).copied(), Some(87_500));
		assert_eq!(totals.get(&off_acc.id).copied(), Some(50_000));

		// Check spending_inflow_outflow (exclude_transfers = true vs false)
		assert_eq!(
			spending_inflow_outflow(&db, entity.id, None, None, true)
				.await
				.unwrap(),
			(100_000, 12_500)
		);
		assert_eq!(
			spending_inflow_outflow(&db, entity.id, None, None, false)
				.await
				.unwrap(),
			(150_000, 12_500)
		);

		// Check spending_by_envelope
		assert_eq!(
			spending_by_envelope(&db, entity.id, None, None)
				.await
				.unwrap(),
			vec![(Some(env.id), 12_500)]
		);

		// Check monthly_flows_for_entity
		let mflows = monthly_flows_for_entity(&db, entity.id).await.unwrap();
		assert_eq!(mflows.get(&202611).copied(), Some(100_000));
		assert_eq!(mflows.get(&202612).copied(), Some(37_500));

		// Check trial_balance_totals (posted vs draft & as_of filter)
		let cash = NewLedgerAccount {
			entity_id: entity.id,
			code: "1000".into(),
			name: "Cash".into(),
			kind: "asset".into(),
			system_role: None,
			currency_code: Some("GBP".into()),
			tax_category_code: None,
			archived_at: None,
		}
		.insert(&db)
		.await
		.unwrap();
		let rev = NewLedgerAccount {
			entity_id: entity.id,
			code: "4000".into(),
			name: "Revenue".into(),
			kind: "income".into(),
			system_role: None,
			currency_code: Some("GBP".into()),
			tax_category_code: None,
			archived_at: None,
		}
		.insert(&db)
		.await
		.unwrap();
		let j_posted = NewJournal {
			entity_id: entity.id,
			date: d1,
			reference: "J1".into(),
			narration: None,
			status: "posted".into(),
			source: "manual".into(),
			source_transaction_id: None,
			source_revision: None,
			posted_at: Some(d1),
			posted_by: Some(owner_id),
			reversal_of_journal_id: None,
		}
		.insert(&db)
		.await
		.unwrap();
		let j_draft = NewJournal {
			entity_id: entity.id,
			date: d1,
			reference: "J2".into(),
			narration: None,
			status: "draft".into(),
			source: "manual".into(),
			source_transaction_id: None,
			source_revision: None,
			posted_at: None,
			posted_by: None,
			reversal_of_journal_id: None,
		}
		.insert(&db)
		.await
		.unwrap();
		for (jid, aid, dr, cr, ln) in [
			(j_posted.id, cash.id, 25_000, 0, 0),
			(j_posted.id, rev.id, 0, 25_000, 1),
			(j_draft.id, cash.id, 99_999, 0, 0),
		] {
			NewJournalLine {
				journal_id: jid,
				ledger_account_id: aid,
				description: None,
				line_number: ln,
				debit_minor: dr,
				credit_minor: cr,
				currency_code: "GBP".into(),
				base_debit_minor: dr,
				base_credit_minor: cr,
				fx_rate: "1".into(),
				fx_rate_date: d1,
				fx_rate_source: "identity".into(),
				tax_code: None,
			}
			.insert(&db)
			.await
			.unwrap();
		}

		let tb = trial_balance_totals(&db, entity.id, Some(d2)).await.unwrap();
		let tb_map: HashMap<Id<LedgerAccount>, (i64, i64)> =
			tb.into_iter().map(|(id, dr, cr)| (id, (dr, cr))).collect();
		assert_eq!(tb_map.get(&cash.id).copied(), Some((25_000, 0)));
		assert_eq!(tb_map.get(&rev.id).copied(), Some((0, 25_000)));
	}
}
