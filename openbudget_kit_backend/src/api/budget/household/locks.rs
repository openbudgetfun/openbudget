//! Row locks that order concurrent writers of one book.
//!
//! The retired server took `FOR NO KEY UPDATE` on the entity row before any
//! book write, then `FOR UPDATE` on the rows it changed, always in UUID
//! order, so two writers queue instead of deadlocking. Postgres gets the same
//! statements here. SQLite already runs one writer at a time (every
//! transaction begins `IMMEDIATE`), so the locks are no-ops there.

use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Statement;
use openbudget_db::Value;
use uuid::Uuid;

use crate::api::codec::ApiError;

/// How strongly a row is locked.
#[derive(Clone, Copy)]
pub(super) enum Mode {
	/// Blocks other writers of the row but still admits child inserts'
	/// foreign-key checks.
	NoKeyUpdate,
	/// Blocks child inserts too, for a change that must count them.
	Update,
}

/// Locks `ids` of `table` in UUID order. Rows that do not exist are skipped;
/// the caller re-reads them and decides.
pub(super) async fn rows(
	conn: &impl Connection,
	table: &str,
	ids: &[Uuid],
	mode: Mode,
) -> Result<(), ApiError> {
	if conn.dialect() != Dialect::Postgres || ids.is_empty() {
		return Ok(());
	}
	let mut ordered = ids.to_vec();
	ordered.sort_unstable();
	ordered.dedup();
	let placeholders: Vec<String> = (1..=ordered.len()).map(|i| format!("${i}")).collect();
	let clause = match mode {
		Mode::NoKeyUpdate => "FOR NO KEY UPDATE",
		Mode::Update => "FOR UPDATE",
	};
	let sql = format!(
		"SELECT \"id\" FROM \"{table}\" WHERE \"id\" IN ({}) ORDER BY \"id\" {clause}",
		placeholders.join(", ")
	);
	conn.fetch(Statement {
		sql,
		args: ordered.into_iter().map(Value::Uuid).collect(),
	})
	.await?;
	Ok(())
}

/// Locks the entity row, the first lock of every book write.
pub(super) async fn entity(
	conn: &impl Connection,
	entity_id: Id<Entity>,
	mode: Mode,
) -> Result<(), ApiError> {
	rows(conn, "entity", &[entity_id.uuid()], mode).await
}

/// Serialises work on a key that has no row yet, such as a user's first
/// settings read, until the transaction ends.
pub(super) async fn advisory(conn: &impl Connection, key: &str) -> Result<(), ApiError> {
	if conn.dialect() != Dialect::Postgres {
		return Ok(());
	}
	conn.fetch(Statement {
		sql: "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))".to_owned(),
		args: vec![Value::Text(key.to_owned())],
	})
	.await?;
	Ok(())
}
