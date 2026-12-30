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
pub mod changes;
pub mod ledger;
pub mod months;
pub mod notifications;
pub mod planning;
pub mod sign_in;
pub mod widgets;

pub use agent::*;
pub use billing_wallets::*;
pub use budgeting::*;
pub use changes::*;
pub use ledger::*;
pub use months::BudgetMonthChange;
pub use months::NewBudgetMonthChange;
pub use notifications::*;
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
pub use sign_in::*;
pub use widgets::*;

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

/// Generated from this native schema. Use a new migration for later changes.
#[cfg(feature = "postgres")]
pub static MIGRATIONS: &[leptoskit_db::Migration] = leptoskit_db::migrations!("../../migrations");

/// The schema the last migration in `registry.txt` produces. A new migration
/// moves this to its own `schema.json`; a test checks it is the last one.
#[cfg(feature = "postgres")]
const STARTUP_CHECKPOINT: &str =
	include_str!("../../../migrations/20261230T205224_notification_read_at/schema.json");

/// Use Kit's transactional migration history on PostgreSQL. A repeat of the
/// initial DDL would recreate sequences, foreign keys and constraint triggers.
/// A pre-existing untracked database must be reconciled separately.
pub async fn ensure_schema(db: &Db) -> Result<(), OpenBudgetDbError> {
	if db.dialect() == Dialect::Postgres {
		#[cfg(feature = "postgres")]
		return migrate_postgres(db).await;
		#[cfg(not(feature = "postgres"))]
		return Err(OpenBudgetDbError::Schema(
			"PostgreSQL support is disabled".into(),
		));
	}

	let _ = db
		.run_script(
			"PRAGMA foreign_keys = ON;
			 PRAGMA temp_store = MEMORY;
			 PRAGMA cache_size = -16000;",
		)
		.await;
	add_sqlite_columns(db).await?;
	let raw_sql = initial_migration_sql(Dialect::Sqlite)?;
	db.run_script(&sqlite_ddl(&raw_sql)).await?;
	db.run_script(&changes::sqlite_triggers()).await?;
	answer_saved_profiles(db).await?;
	Ok(())
}

/// Columns added to tables a SQLite file may already have.
const SQLITE_COLUMNS: [(&str, &str, &str); 3] = [
	("entity", "tax_country_known", "INTEGER NOT NULL DEFAULT 0"),
	("tax_profile", "country_code", "TEXT"),
	("transaction_line", "filing", "TEXT"),
];

/// Brings a SQLite file an earlier release made up to this schema. The DDL
/// after it creates what is missing but never changes a table that exists.
async fn add_sqlite_columns(db: &Db) -> Result<(), DbError> {
	for (table, column, definition) in SQLITE_COLUMNS {
		let columns = db
			.fetch(Statement {
				sql: format!("SELECT \"name\" FROM pragma_table_info('{table}')"),
				args: vec![],
			})
			.await?;
		let has = |row: &Vec<Value>| matches!(row.first(), Some(Value::Text(name)) if name == column);
		if !columns.is_empty() && !columns.iter().any(has) {
			db.run_script(&format!("ALTER TABLE \"{table}\" ADD COLUMN \"{column}\" {definition};"))
				.await?;
		}
	}
	// One profile for each tax country now, not one for each budget.
	db.run_script("DROP INDEX IF EXISTS \"tax_profile_entity_id_key\";").await
}

/// What the `tax_countries` migration does on PostgreSQL: a budget with a
/// saved tax profile has said where it pays tax. A profile an earlier release
/// saved is the one that names no country.
async fn answer_saved_profiles(db: &Db) -> Result<(), DbError> {
	let profiles = TaxProfile::query()
		.filter(|p| p.country_code.is_null())
		.all(db)
		.await?;
	for mut profile in profiles {
		db.transaction(async |tx| {
			let mut entity = Entity::query().filter(|e| e.id.eq(profile.entity_id)).one(tx).await?;
			profile.country_code = Some(entity.country_code.to_uppercase());
			profile.save(tx).await?;
			if !entity.tax_country_known {
				NewTaxCountry {
					entity_id: entity.id,
					country_code: entity.country_code.clone(),
					basis: None,
					starts_on: None,
					ends_on: None,
				}
				.insert(tx)
				.await?;
				entity.tax_country_known = true;
				entity.save(tx).await?;
			}
			Ok::<_, DbError>(())
		})
		.await?;
	}
	Ok(())
}

/// How many times startup tries a migration that gave way to running
/// writes before it stops.
#[cfg(feature = "postgres")]
const MIGRATION_ATTEMPTS: u32 = 20;

/// Applies pending migrations, trying again when one gave way to running
/// writes. A migration that changes busy tables (the budget change triggers)
/// limits how long it waits for their locks, rolls back if it cannot get
/// them all, and is tried again here after a pause.
#[cfg(feature = "postgres")]
async fn migrate_postgres(db: &Db) -> Result<(), OpenBudgetDbError> {
	let mut pause = std::time::Duration::from_millis(250);
	for attempt in 1.. {
		match db.migrate_startup(MIGRATIONS, Some(STARTUP_CHECKPOINT)).await {
			Ok(_) => return Ok(()),
			Err(error) if attempt < MIGRATION_ATTEMPTS && gave_way(&error) => {
				tracing::warn!(attempt, "a migration waited too long for table locks; trying again");
				tokio::time::sleep(pause).await;
				pause = (pause * 2).min(std::time::Duration::from_secs(5));
			}
			Err(error) => return Err(OpenBudgetDbError::Schema(error.to_string())),
		}
	}
	unreachable!("the loop returns")
}

/// Whether a migration stopped because a lock it needed was busy: its lock
/// wait ran out, or PostgreSQL picked it to break a deadlock. Both roll it
/// back whole.
#[cfg(feature = "postgres")]
fn gave_way(error: &leptoskit_db::MigrationError) -> bool {
	let leptoskit_db::MigrationError::Failed { source, .. } = error else {
		return false;
	};
	if source.is_contended() {
		return true;
	}
	let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(source);
	while let Some(error) = cause {
		if error.to_string().contains("lock timeout") {
			return true;
		}
		cause = error.source();
	}
	false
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

fn sqlite_ddl(sql: &str) -> String {
	sql.replace("CREATE TABLE \"", "CREATE TABLE IF NOT EXISTS \"")
		.replace(
			"CREATE UNIQUE INDEX \"",
			"CREATE UNIQUE INDEX IF NOT EXISTS \"",
		)
		.replace("CREATE INDEX \"", "CREATE INDEX IF NOT EXISTS \"")
		.replace("CREATE TRIGGER \"", "CREATE TRIGGER IF NOT EXISTS \"")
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

	#[test]
	fn unique_account_data_requires_operator_reconciliation() {
		use leptoskit_db::merge::{MergeStrategy, account_data};
		let schema = leptoskit_db::schema(Dialect::Postgres).unwrap();
		let data = account_data(&schema, &leptoskit_auth::Account::table_name());
		// No Auth OnMerge hook is installed. Kit therefore refuses automatic
		// data movement instead of picking a winning role or billing identity.
		assert!(data.is_covered() && data.has_custom());
		let mut sensitive = data
			.references
			.iter()
			.filter(|r| r.table.namespace.is_none() && !r.unique_with.is_empty())
			.map(|r| {
				assert_eq!(r.strategy, MergeStrategy::Custom);
				r.table.name.as_str()
			})
			.collect::<Vec<_>>();
		sensitive.sort();
		assert_eq!(
			sensitive,
			[
				"agent_connect_handoff",
				"agent_connection_budget",
				"agent_provider_settings",
				"entity_member",
				"gallery_block",
				"gallery_block",
				"gallery_report",
				"notification",
				"notification_choice",
				"purchase_reference",
				"stripe_customer",
				"user_settings",
				"wallet_preview_rate_window"
			]
		);
	}

	#[test]
	#[cfg(feature = "postgres")]
	fn postgres_checkpoint_matches_the_typed_schema() {
		use leptoskit_db_schema::Schema;
		let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
		let registry = std::fs::read_to_string(directory.join("registry.txt")).unwrap();
		let names: Vec<&str> = registry
			.lines()
			.map(str::trim)
			.filter(|line| !line.is_empty() && !line.starts_with('#'))
			.collect();
		let embedded: Vec<&str> = MIGRATIONS.iter().map(|m| m.name.as_ref()).collect();
		assert_eq!(embedded, names, "the embedded migrations follow registry.txt");
		let schemas: Vec<Schema> = names
			.iter()
			.map(|name| {
				let json = std::fs::read_to_string(directory.join(name).join("schema.json")).unwrap();
				serde_json::from_str(&json).unwrap()
			})
			.collect();
		// SQL without its comment lines, which Kit and hand edits both use.
		let uncommented = |sql: &str| -> String {
			sql.lines()
				.filter(|line| !line.trim_start().starts_with("--"))
				.collect::<Vec<_>>()
				.join("\n")
		};
		// Kit's DDL for one step, as fragments that a migration applied as
		// written must still contain.
		let generated = |from: &Schema, to: &Schema| -> Vec<String> {
			let plan = leptoskit_db_schema::diff(from, to, &mut leptoskit_db_schema::RequireHints).unwrap();
			uncommented(&leptoskit_db_schema::render(&plan, from, to).sql())
				.split(';')
				.map(|fragment| fragment.trim().to_owned())
				.filter(|fragment| !fragment.is_empty())
				.collect()
		};
		// The baseline is frozen as shipped and produces its own schema.json.
		let empty = Schema::empty(Dialect::Postgres);
		let baseline = uncommented(&MIGRATIONS[0].sql);
		for fragment in generated(&empty, &schemas[0]) {
			assert!(baseline.contains(&fragment), "{}: missing {fragment}", names[0]);
		}
		// Every later migration carries the change from the schema before it
		// to its own schema.json; hand edits may add statements, not drop them.
		for (index, window) in schemas.windows(2).enumerate() {
			let migration = &MIGRATIONS[index + 1];
			let sql = uncommented(&migration.sql);
			for fragment in generated(&window[0], &window[1]) {
				assert!(sql.contains(&fragment), "{}: missing {fragment}", migration.name);
			}
		}
		let schema = leptoskit_db::schema(Dialect::Postgres).unwrap().without_rename_hints();
		assert!(
			schemas.last().unwrap() == &schema,
			"generate a new Kit migration: the last schema.json differs from the typed schema"
		);
		let checkpoint: Schema = serde_json::from_str(STARTUP_CHECKPOINT).unwrap();
		assert!(
			schemas.last().unwrap() == &checkpoint,
			"point STARTUP_CHECKPOINT at the last migration's schema.json"
		);
	}

	/// A SQLite file the release before tax countries made: opening it adds
	/// what is missing, and carries over what a saved tax profile already
	/// says. The earlier release can still write to the file afterwards.
	#[tokio::test]
	async fn a_sqlite_file_from_before_tax_countries_is_brought_up_to_date() {
		let db = open_in_memory().await.unwrap();
		db.run_script(
			"DROP TABLE tax_country;
			 DROP INDEX tax_profile_entity_id_country_code_key;
			 ALTER TABLE tax_profile DROP COLUMN country_code;
			 ALTER TABLE entity DROP COLUMN tax_country_known;
			 CREATE UNIQUE INDEX tax_profile_entity_id_key ON tax_profile (entity_id);",
		)
		.await
		.unwrap();
		let email = leptoskit_db::Email::parse("before@example.com").unwrap();
		let owner = leptoskit_auth::ensure_verified_email_account(&db.system("openbudget-test"), &email)
			.await
			.unwrap();
		// Both statements are the earlier release's own.
		let write_budget = async |country: &str| {
			let id = uuid::Uuid::new_v4();
			db.execute(Statement {
				sql: "INSERT INTO entity (id, owner_id, name, kind, country_code, base_currency_code, time_zone, fiscal_year_end_month, fiscal_year_end_day, created_at, updated_at) VALUES (?1, ?2, 'Home', 'individual', ?3, 'GBP', 'Europe/London', 4, 5, ?4, ?4)".into(),
				args: vec![Value::Uuid(id), Value::Uuid(owner.uuid()), Value::Text(country.into()), Value::Timestamp(leptoskit_db::now())],
			})
			.await
			.unwrap();
			id
		};
		let write_profile = async |budget: uuid::Uuid, json: &str| {
			db.execute(Statement {
				sql: "INSERT INTO tax_profile (id, entity_id, profile_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)".into(),
				args: vec![Value::Uuid(uuid::Uuid::new_v4()), Value::Uuid(budget), Value::Text(json.into()), Value::Timestamp(leptoskit_db::now())],
			})
			.await
			.unwrap();
		};
		let (guessed, answered) = (write_budget("US").await, write_budget("GB").await);
		write_profile(answered, "kept").await;

		// Twice: every start runs it.
		for _ in 0..2 {
			ensure_schema(&db).await.unwrap();
			let entity = async |id: uuid::Uuid| {
				Entity::query().filter(|e| e.id.eq(Id::from_uuid(id))).one(&db).await.unwrap()
			};
			assert_eq!(entity(guessed).await.tax_country(), None);
			assert_eq!(entity(answered).await.tax_country(), Some("GB"));
			let countries = TaxCountry::query().all(&db).await.unwrap();
			assert_eq!(countries.len(), 1);
			assert_eq!((countries[0].entity_id.uuid(), &*countries[0].country_code), (answered, "GB"));
			assert_eq!(countries[0].basis, None);
			let profiles = TaxProfile::query().all(&db).await.unwrap();
			assert_eq!(profiles.len(), 1);
			assert_eq!((profiles[0].country_code.as_deref(), &*profiles[0].profile_json), (Some("GB"), "kept"));
		}

		// Back on the earlier release: its writes still land.
		let later = write_budget("DE").await;
		write_profile(later, "later").await;
		assert_eq!(TaxProfile::query().all(&db).await.unwrap().len(), 2);
	}

	/// The earlier server's unique keys that
	/// `20261221T011329_restore_earlier_unique_keys` restores: a second row
	/// with the same key is refused as a conflict, and rows with no value for
	/// the key (NULL) never collide.
	#[tokio::test]
	async fn restored_unique_keys_refuse_a_second_row_and_let_empty_keys_repeat() {
		use leptoskit_db::Value;
		let db = open_in_memory().await.unwrap();
		let email = leptoskit_db::Email::parse("unique-keys@example.com").unwrap();
		let owner = leptoskit_auth::ensure_verified_email_account(&db.system("openbudget-test"), &email)
			.await
			.unwrap();
		let mut budgets = Vec::new();
		for n in 0..5 {
			let e = NewEntity {
				owner_id: owner,
				name: format!("Budget {n}"),
				kind: "soleTrader".into(),
				country_code: "GB".into(),
				base_currency_code: "GBP".into(),
				time_zone: "Europe/London".into(),
				accounting_mode: "ledger".into(),
				fiscal_year_end_month: 4,
				fiscal_year_end_day: 5,
				include_in_net_worth: true,
				linked_personal_entity_id: None,
				sort_order: 0,
				archived_at: None,
				tax_country_known: true,
			}
			.insert(&db)
			.await
			.unwrap();
			budgets.push(e.id.uuid());
		}
		// ?1 a fresh id, ?2 a fresh uuid, ?3 the shared budget, ?4 a budget of
		// its own, ?5 now, then the key's own values.
		let cases: [(&str, &str, Vec<Value>, Vec<Value>); 10] = [
			(
				"account (plaid_connection_id, plaid_account_id)",
				"INSERT INTO account (id, entity_id, name, kind, currency_code, balance_source, created_at, updated_at, plaid_connection_id, plaid_account_id) VALUES (?1, ?3, 'A', 'checking', 'GBP', 'transactions', ?5, ?5, ?6, ?7)",
				vec![Value::Uuid(uuid::Uuid::from_u128(1)), Value::Text("plaid-a".into())],
				vec![Value::Null, Value::Null],
			),
			(
				"account (ledger_account_id)",
				"INSERT INTO account (id, entity_id, name, kind, currency_code, balance_source, created_at, updated_at, ledger_account_id) VALUES (?1, ?3, 'A', 'checking', 'GBP', 'transactions', ?5, ?5, ?6)",
				vec![Value::Uuid(uuid::Uuid::from_u128(2))],
				vec![Value::Null],
			),
			(
				"agent_usage_reservation (usage_record_id)",
				"INSERT INTO agent_usage_reservation (id, attempt_id, user_id, purpose, period_start, period_end, reserved_micro_usd, state, reserved_at, expires_at, updated_at, usage_record_id) VALUES (?1, ?2, ?8, 'reader', ?5, ?5, 1, 'settled', ?5, ?5, ?5, ?6)",
				vec![Value::Uuid(uuid::Uuid::from_u128(3)), Value::Null, Value::Uuid(owner.uuid())],
				vec![Value::Null, Value::Null, Value::Uuid(owner.uuid())],
			),
			(
				"contact (entity_id, source_id)",
				"INSERT INTO contact (id, entity_id, name, created_at, updated_at, source_id) VALUES (?1, ?3, 'C', ?5, ?5, ?6)",
				vec![Value::Text("contact-1".into())],
				vec![Value::Null],
			),
			(
				"invoice (entity_id, number)",
				"INSERT INTO invoice (id, entity_id, currency_code, issue_date, due_date, created_at, updated_at, number) VALUES (?1, ?3, 'GBP', ?5, ?5, ?5, ?5, ?6)",
				vec![Value::Text("INV-0001".into())],
				vec![Value::Null],
			),
			(
				"invoice (public_token)",
				"INSERT INTO invoice (id, entity_id, currency_code, issue_date, due_date, created_at, updated_at, public_token) VALUES (?1, ?4, 'GBP', ?5, ?5, ?5, ?5, ?6)",
				vec![Value::Text("token-1".into())],
				vec![Value::Null],
			),
			(
				"invoice (entity_id, source_id)",
				"INSERT INTO invoice (id, entity_id, currency_code, issue_date, due_date, created_at, updated_at, source_id) VALUES (?1, ?3, 'GBP', ?5, ?5, ?5, ?5, ?6)",
				vec![Value::Text("invoice-1".into())],
				vec![Value::Null],
			),
			(
				"invoice_profile (logo_token)",
				"INSERT INTO invoice_profile (id, entity_id, trading_name, created_at, updated_at, logo_token) VALUES (?1, ?4, 'T', ?5, ?5, ?6)",
				vec![Value::Text("logo-1".into())],
				vec![Value::Null],
			),
			(
				"journal (source_transaction_id, source_revision)",
				"INSERT INTO journal (id, entity_id, date, created_at, source_transaction_id, source_revision) VALUES (?1, ?3, ?5, ?5, ?6, ?7)",
				vec![Value::Uuid(uuid::Uuid::from_u128(4)), Value::Int(0)],
				vec![Value::Null, Value::Null],
			),
			(
				"ledger_account (entity_id, system_role)",
				"INSERT INTO ledger_account (id, entity_id, code, name, kind, created_at, system_role) VALUES (?1, ?3, ?7, 'L', 'asset', ?5, ?6)",
				vec![Value::Text("bank".into()), Value::Null],
				vec![Value::Null, Value::Null],
			),
		];
		let mut own = budgets[1..].iter().cycle();
		let mut code = 0;
		for (key, sql, taken, empty) in cases {
			let mut write = |values: &[Value]| {
				code += 1;
				let mut args = vec![
					Value::Uuid(uuid::Uuid::new_v4()),
					Value::Uuid(uuid::Uuid::new_v4()),
					Value::Uuid(budgets[0]),
					Value::Uuid(*own.next().unwrap()),
					Value::Timestamp(leptoskit_db::now()),
				];
				args.extend(values.iter().cloned());
				// A distinct ledger code for each row, wherever ?7 is the code.
				if key.starts_with("ledger_account") {
					args[6] = Value::Text(format!("{}", 9000 + code));
				}
				let db = db.clone();
				let sql = sql.to_owned();
				async move { db.execute(Statement { sql, args }).await }
			};
			write(&taken).await.unwrap_or_else(|e| panic!("{key}: {e}"));
			let error = write(&taken).await.expect_err(key);
			assert!(error.is_conflict(), "{key}: {error}");
			write(&empty).await.unwrap_or_else(|e| panic!("{key} empty: {e}"));
			write(&empty).await.unwrap_or_else(|e| panic!("{key} empty again: {e}"));
		}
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
			tax_country_known: true,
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
