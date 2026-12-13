//! OpenBudget's complete database schema built natively on `leptoskit_db`.
//!
//! Includes LeptosKit's `auth`, `idp`, and `mcp` schema packs alongside all
//! OpenBudget budgeting, spending-cuts, planning, ledger, invoicing, agent,
//! billing, and wallet tables. Works identically against Postgres (production)
//! and SQLite (in-memory tests and local development).

#![forbid(unsafe_code)]

pub mod agent;
pub mod billing_wallets;
pub mod budgeting;
pub mod ledger;
pub mod planning;

pub use agent::*;
pub use billing_wallets::*;
pub use budgeting::*;
pub use ledger::*;
pub use leptoskit_db::Connection;
pub use leptoskit_db::Db;
pub use leptoskit_db::DbError;
pub use leptoskit_db::Dialect;
pub use leptoskit_db::Id;
pub use leptoskit_db::Json;
pub use leptoskit_db::PoolOptions;
pub use leptoskit_db::Read;
pub use leptoskit_db::Statement;
pub use leptoskit_db::Table;
pub use leptoskit_db::Timestamp;
pub use leptoskit_db::Tx;
pub use leptoskit_db::Value;
pub use planning::*;

leptoskit_db::packs!(leptoskit_auth, leptoskit_idp, leptoskit_mcp);
leptoskit_db::export_schema!();

/// Error returned while migrating or connecting OpenBudget's database.
#[derive(Debug, thiserror::Error)]
pub enum OpenBudgetDbError {
	#[error("database error: {0}")]
	Db(#[from] DbError),
	#[error("schema diff error: {0}")]
	Schema(String),
}

/// Generates the full SQL DDL to bring an empty database to the current
/// OpenBudget + LeptosKit (`auth`, `idp`, `mcp`) schema for `dialect`.
pub fn initial_migration_sql(dialect: Dialect) -> Result<String, OpenBudgetDbError> {
	let empty = leptoskit_db_schema::Schema::empty(dialect);
	let schema = leptoskit_db::schema(dialect)
		.map_err(|e| OpenBudgetDbError::Schema(e.to_string()))?
		.without_rename_hints();
	let plan = leptoskit_db_schema::diff(&empty, &schema, &mut leptoskit_db_schema::RequireHints)
		.map_err(|e| OpenBudgetDbError::Schema(e.to_string()))?;
	let migration = leptoskit_db_schema::render(&plan, &empty, &schema);
	Ok(migration.sql().to_owned())
}

/// Applies OpenBudget's schema idempotently onto `db` using `CREATE TABLE IF NOT EXISTS`
/// / `CREATE INDEX IF NOT EXISTS` statements, and tunes SQLite performance PRAGMAs
/// when running on SQLite.
pub async fn ensure_schema(db: &Db) -> Result<(), OpenBudgetDbError> {
	let dialect = db.dialect();
	if dialect == Dialect::Sqlite {
		// Tune SQLite for high-throughput analytical reads & writes (spending cuts,
		// budget month fold, trial balance, register imports).
		let _ = db
			.run_script(
				"PRAGMA foreign_keys = ON;
				 PRAGMA temp_store = MEMORY;
				 PRAGMA cache_size = -16000;",
			)
			.await;
	}

	let raw_sql = initial_migration_sql(dialect)?;
	let idempotent_sql = make_ddl_idempotent(&raw_sql, dialect);
	db.run_script(&idempotent_sql).await?;
	Ok(())
}

/// Creates a fresh in-memory SQLite database already migrated with the full
/// OpenBudget + LeptosKit schema (ideal for fast zero-Docker unit/integration tests
/// and benchmarks).
#[cfg(feature = "sqlite")]
pub async fn open_in_memory() -> Result<Db, OpenBudgetDbError> {
	let db = Db::connect("sqlite::memory:").await?;
	ensure_schema(&db).await?;
	Ok(db)
}

/// Connects to `url` (`postgres://...`, `sqlite://...`, or `sqlite::memory:`)
/// with tuned pool sizing and ensures the schema is installed.
pub async fn connect_and_migrate(url: &str, max_connections: usize) -> Result<Db, OpenBudgetDbError> {
	let options = PoolOptions {
		max_connections: max_connections.max(1),
	};
	let db = Db::connect_with(url, options).await?;
	ensure_schema(&db).await?;
	Ok(db)
}

/// High-throughput transactional chunked multi-row batch insert powered by
/// upstream `leptoskit_db::insert_many` (LeptosKit 0.5.0).
///
/// Reduces N round-trips to `ceil(N / chunk_size)` multi-row `INSERT ... VALUES`
/// statements while respecting SQLite (~900) and Postgres (~60,000) bind limits
/// and preserving hooks, audit logging, and access policies atomically.
pub async fn insert_many_fast<T: Table>(
	connection: &impl Connection,
	rows: Vec<T>,
) -> Result<Vec<T>, DbError> {
	leptoskit_db::insert_many(connection, rows).await
}

fn make_ddl_idempotent(sql: &str, dialect: Dialect) -> String {
	let s = sql
		.replace("CREATE SCHEMA \"", "CREATE SCHEMA IF NOT EXISTS \"")
		.replace("CREATE TABLE \"", "CREATE TABLE IF NOT EXISTS \"")
		.replace("CREATE UNIQUE INDEX \"", "CREATE UNIQUE INDEX IF NOT EXISTS \"")
		.replace("CREATE INDEX \"", "CREATE INDEX IF NOT EXISTS \"");
	match dialect {
		Dialect::Sqlite => s.replace("CREATE TRIGGER \"", "CREATE TRIGGER IF NOT EXISTS \""),
		Dialect::Postgres => s
			.replace("CREATE FUNCTION ", "CREATE OR REPLACE FUNCTION ")
			.replace("CREATE TRIGGER ", "CREATE OR REPLACE TRIGGER "),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn schema_renders_cleanly_for_both_postgres_and_sqlite() {
		let pg_sql = initial_migration_sql(Dialect::Postgres).expect("postgres ddl");
		let sqlite_sql = initial_migration_sql(Dialect::Sqlite).expect("sqlite ddl");
		assert!(pg_sql.contains("\"spending_cut_target\""));
		assert!(pg_sql.contains("\"transaction\""));
		assert!(pg_sql.contains("\"accounts\"")); // leptoskit_auth pack
		assert!(sqlite_sql.contains("\"spending_cut_target\""));
		assert!(sqlite_sql.contains("\"transaction\""));
		assert!(sqlite_sql.contains("\"auth_accounts\""));
	}

	#[tokio::test]
	async fn sqlite_in_memory_migrates_and_runs_fast_batch_insert() {
		let db = open_in_memory().await.expect("in-memory db");
		// Calling ensure_schema twice is idempotent.
		ensure_schema(&db).await.expect("idempotent ensure_schema");

		let now = leptoskit_db::now();
		let email = leptoskit_db::Email::parse("tester@example.com").expect("valid email");
		let account_id =
			leptoskit_auth::ensure_verified_email_account(&db.system("openbudget-test"), &email)
				.await
				.expect("ensure auth account");

		let entity = NewEntity {
			owner_id: account_id,
			name: "Personal".into(),
			kind: "individual".into(),
			country_code: "GB".into(),
			base_currency_code: "GBP".into(),
			time_zone: "Europe/London".into(),
			accounting_mode: "envelope".into(),
			fiscal_year_end_month: 4,
			fiscal_year_end_day: 5,
			include_in_net_worth: true,
			linked_personal_entity_id: None,
			sort_order: 0,
			archived_at: None,
		}
		.insert(&db)
		.await
		.expect("insert entity");

		let target = NewSpendingCutTarget {
			entity_id: entity.id,
			monthly_target_minor: 20_000,
			currency_code: "GBP".into(),
			baseline_monthly_spend_minor: 145_000,
			baseline_window_days: 90,
			baseline_set_at: now,
			note: Some("Trim coffee & duplicate streams".into()),
		}
		.insert(&db)
		.await
		.expect("insert spending cut target");
		assert_eq!(target.monthly_target_minor, 20_000);

		let payees: Vec<Payee> = (0..150)
			.map(|i| {
				NewPayee {
					entity_id: entity.id,
					name: format!("Merchant {i}"),
				}
				.into_row()
			})
			.collect();
		let inserted = insert_many_fast(&db, payees)
			.await
			.expect("batch insert 150 payees");
		assert_eq!(inserted.len(), 150);
	}
}
