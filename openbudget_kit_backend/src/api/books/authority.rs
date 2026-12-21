use super::*;
use chrono::Datelike;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::EntityMember;
use openbudget_db::NewAuditEvent;
use openbudget_db::Statement;

pub(super) type User = Id<AuthAccount>;
pub(super) type Day = DateTime<Utc>;
pub(super) type Outcome<T> = Result<T, ApiError>;
pub(super) type Error = ApiError;

pub(super) fn id<T>(a: &Value, k: &str) -> Outcome<Id<T>> {
	parse_id(a[k].as_str().unwrap_or_default(), k)
}
pub(super) fn optional<T>(a: &Value, k: &str) -> Outcome<Option<Id<T>>> {
	(!a[k].is_null()).then(|| id(a, k)).transpose()
}
pub(super) fn text(a: &Value, k: &str) -> Option<String> {
	s_opt(a, k).map(str::to_owned)
}
pub(super) fn number(a: &Value, k: &str) -> Outcome<i64> {
	a[k].as_i64()
		.ok_or_else(|| Error::validation(format!("{k} must be an integer")))
}
pub(super) fn currency(s: &str) -> Outcome<String> {
	let c = s.trim().to_ascii_uppercase();
	openbudget_money::currency_for_code(&c)
		.map(|_| c)
		.ok_or_else(|| Error::validation("Unsupported currency."))
}
pub(super) fn date(a: &Value, k: &str) -> Outcome<Day> {
	let raw = a[k].as_str().unwrap_or_default();
	let bad = || Error::validation(format!("{k} must be a UTC calendar date."));
	let d = crate::api::budget::parse_timestamp(raw).map_err(|_| bad())?;
	if d.year() < 1900
		|| d.time() != chrono::NaiveTime::MIN
		|| !(raw == d.date_naive().to_string() || raw.ends_with('Z') || raw.ends_with("+00:00"))
	{
		return Err(bad());
	}
	Ok(d)
}
pub(super) fn ledger(e: &Entity) -> Outcome<()> {
	if e.accounting_mode != "ledger" {
		return Err(Error::validation(
			"This entity is in envelope mode; enable the ledger on it first.",
		));
	}
	Ok(())
}

pub(super) enum Operation {
	Ledger,
	Invoice,
	Import,
	Bank,
}
pub(super) fn writable(e: &Entity, op: Operation) -> Outcome<()> {
	if e.archived_at.is_none() {
		return Ok(());
	}
	Err(Error::validation(match op {
		Operation::Ledger | Operation::Bank => "An archived entity rejects new ledger writes.",
		Operation::Invoice => "An archived budget cannot change its invoices.",
		Operation::Import => "An archived budget cannot import invoices.",
	}))
}
/// Match the register's entity-first lock order. Recheck membership after waiting.
pub(super) async fn write(
	state: &BackendState,
	user: User,
	eid: Id<Entity>,
	role: RoleLevel,
	op: Operation,
) -> Outcome<(Tx, Entity)> {
	state.require_entity(user, eid, role).await?;
	let tx = begin_locked(state, eid).await?;
	let e = Entity::query().filter(|e| e.id.eq(eid)).one(&tx).await?;
	if !crate::api::state::budget_granted(eid) {
		return Err(crate::api::state::outside_reach().into());
	}
	if e.owner_id != user
		&& !EntityMember::query()
			.filter(|r| r.user_id.eq(user) & r.entity_id.eq(eid))
			.first(&tx)
			.await?
			.is_some_and(|r| role.granted_to_member(&r.role))
	{
		return Err(Error::forbidden("Access denied."));
	}
	// A bank lookup checks the archive flag only after looking for a prior posting.
	if !matches!(op, Operation::Bank) {
		writable(&e, op)?;
	}
	Ok((tx, e))
}

/// Answers a write a unique key refused with `message` (a validation error
/// the person can act on) instead of a server error. Every caller checks the
/// key first under the budget lock; this keeps the answer clear if a stored
/// row or another writer gets there first anyway.
pub(crate) fn taken(message: impl Into<String>) -> impl FnOnce(openbudget_db::DbError) -> Error {
	move |error| {
		if error.is_conflict() {
			Error::validation(message)
		} else {
			error.into()
		}
	}
}

pub(super) async fn lock(tx: &Tx, table: &'static str, key: Uuid) -> Outcome<()> {
	if tx.dialect() == Dialect::Postgres {
		tx.execute(Statement {
			sql: format!("SELECT id FROM \"{table}\" WHERE id=$1 FOR UPDATE"),
			args: vec![openbudget_db::Value::Uuid(key)],
		})
		.await?;
	}
	Ok(())
}

pub(super) async fn audit(
	tx: &Tx,
	e: &Entity,
	user: User,
	action: &str,
	kind: &str,
	key: Uuid,
	payload: Value,
) -> Outcome<()> {
	NewAuditEvent {
		entity_id: e.id,
		actor_id: user,
		action: action.into(),
		subject_type: Some(kind.into()),
		subject_id: Some(key),
		payload_json: payload.to_string(),
	}
	.insert(tx)
	.await?;
	Ok(())
}

/// Match the database timestamp precision so that a repeated request and
/// its first response describe the same stored posting or archive time.
pub(super) fn stamp() -> Day {
	DateTime::from_timestamp_millis(Utc::now().timestamp_millis()).expect("valid UTC clock")
}

/// Entity-first write lock for authorized changes and internal delivery receipts.
pub(super) async fn begin_locked(state: &BackendState, eid: Id<Entity>) -> Outcome<Tx> {
	let tx = state.db.begin().await?;
	if tx.dialect() == Dialect::Sqlite {
		tx.execute(Statement {
			sql: "UPDATE entity SET sort_order=sort_order WHERE 0".into(),
			args: vec![],
		})
		.await?;
	} else {
		lock(&tx, "entity", eid.uuid()).await?
	}
	Ok(tx)
}
