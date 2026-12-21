//! Row locks that order concurrent writers of one book.
//!
//! The retired server took `FOR NO KEY UPDATE` on the entity row before any
//! book write, then `FOR UPDATE` on the rows it changed, always in UUID
//! order, so two writers queue instead of deadlocking. Postgres gets the same
//! statements here. SQLite already runs one writer at a time (every
//! transaction begins `IMMEDIATE`), so the locks are no-ops there.

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Statement;
use openbudget_db::Value;
use uuid::Uuid;

use crate::api::codec::ApiError;
use crate::api::state::RoleLevel;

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

/// Whom a write acts for.
#[derive(Clone, Copy)]
pub(super) enum Actor {
	/// A signed-in caller who needs at least this role.
	User(Id<AuthAccount>, RoleLevel),
	/// A server job, such as the hourly recurring sweep, acting for the owner.
	System,
}

/// Locks the entity row, the first lock of every book write, then re-reads
/// the entity and, for a user, their role.
///
/// The check before the transaction can be stale by the time the lock is
/// granted: a write that queued behind a member's removal or demotion must
/// not land. A deleted entity, or one the caller can no longer see, is
/// `NotFound`.
pub(super) async fn entity(
	conn: &impl Connection,
	entity_id: Id<Entity>,
	mode: Mode,
	actor: Actor,
) -> Result<Entity, ApiError> {
	rows(conn, "entity", &[entity_id.uuid()], mode).await?;
	let entity = Entity::query()
		.filter(|e| e.id.eq(entity_id))
		.first(conn)
		.await?
		.ok_or_else(super::access::hidden)?;
	if let Actor::User(user_id, level) = actor {
		super::access::check(conn, &entity, user_id, level).await?;
	}
	Ok(entity)
}

/// Locks only those of `ids` that belong to `entity_id`, so a write never
/// holds a row of a book its caller was not checked against.
pub(super) async fn rows_in(
	conn: &impl Connection,
	table: &str,
	entity_id: Id<Entity>,
	ids: &[Uuid],
	mode: Mode,
) -> Result<(), ApiError> {
	if conn.dialect() != Dialect::Postgres || ids.is_empty() {
		return Ok(());
	}
	let mut ordered = ids.to_vec();
	ordered.sort_unstable();
	ordered.dedup();
	let placeholders: Vec<String> = (2..=ordered.len() + 1).map(|i| format!("${i}")).collect();
	let clause = match mode {
		Mode::NoKeyUpdate => "FOR NO KEY UPDATE",
		Mode::Update => "FOR UPDATE",
	};
	let sql = format!(
		"SELECT \"id\" FROM \"{table}\" WHERE \"entity_id\" = $1 AND \"id\" IN ({}) ORDER BY \"id\" {clause}",
		placeholders.join(", ")
	);
	let mut args = vec![Value::Uuid(entity_id.uuid())];
	args.extend(ordered.into_iter().map(Value::Uuid));
	conn.fetch(Statement { sql, args }).await?;
	Ok(())
}

/// Serialises work on a key that has no row yet, such as a user's first
/// settings read, until the transaction ends.
pub(super) async fn advisory(conn: &impl Connection, key: &str) -> Result<(), ApiError> {
	if conn.dialect() != Dialect::Postgres {
		return Ok(());
	}
	// Selected from the function so the reply is a readable column: the
	// function itself returns `void`.
	conn.fetch(Statement {
		sql: "SELECT true FROM pg_advisory_xact_lock(hashtextextended($1, 0))".to_owned(),
		args: vec![Value::Text(key.to_owned())],
	})
	.await?;
	Ok(())
}
