//! Letting go of a connection: when the person disconnects, when their budget
//! or account is deleted, and when they can no longer edit the budget.
//!
//! The provider takes no request to end access, so there is nobody to tell
//! and nothing to queue. The sealed address goes in the same database
//! transaction as whatever ended the connection, and the person can switch
//! OpenBudget off at the provider.

use openbudget_db::DbError;
use openbudget_db::Read as _;
use openbudget_db::Statement;

use super::*;
use crate::api::bank_feed::Intake;
use crate::api::bank_feed::release_connection;

/// Lets go of every connection `user` still has, before their account goes in
/// the same transaction. Their own budgets must be gone by then, so these are
/// in other people's, which keep what the connections brought.
///
/// # Errors
///
/// The database's, and then nothing may be deleted.
pub(crate) async fn release_person(
	tx: &openbudget_db::Tx,
	user: User,
) -> std::result::Result<(), DbError> {
	let mine = SimplefinConnection::query().filter(|c| c.user_id.eq(user));
	for row in mine.clone().all(tx).await? {
		release_connection(tx, row.id.uuid()).await?;
	}
	mine.delete(tx).await?;
	Ok(())
}

/// Ends the connection `row` as `user`, who may edit its budget. Everything
/// it imported stays.
pub(super) async fn disconnect(
	state: &BackendState,
	user: User,
	row: &SimplefinConnection,
) -> Result<()> {
	let mut intake = Intake::begin(state, user, row.entity_id).await?;
	intake.disconnect(row.id.uuid()).await?;
	SimplefinConnection::query()
		.filter(|c| c.id.eq(row.id))
		.delete(intake.tx())
		.await?;
	intake.finish(state).await?;
	Ok(())
}

/// Ends every connection whose person can no longer edit its budget,
/// whatever became of it. A read finds that out too, but one that has ended
/// or is in an archived budget is never read. Only keys are looked at, so the
/// sealed address of a connection that stays is never loaded.
pub(super) async fn sweep(state: &BackendState) -> std::result::Result<(), DbError> {
	// As `BackendState::require_entity` decides who is an editor. A test holds
	// the two together.
	let left = state
		.db
		.fetch(Statement {
			sql: "SELECT c.\"id\" FROM \"simplefin_connection\" c \
			 INNER JOIN \"entity\" e ON e.\"id\" = c.\"entity_id\" \
			 WHERE e.\"owner_id\" <> c.\"user_id\" AND NOT EXISTS (SELECT 1 FROM \"entity_member\" m \
			 WHERE m.\"entity_id\" = c.\"entity_id\" AND m.\"user_id\" = c.\"user_id\" \
			 AND m.\"role\" IN ('admin', 'editor'))"
				.into(),
			args: Vec::new(),
		})
		.await?;
	for id in left.iter().filter_map(|row| row.first().and_then(row_id)) {
		if let Ok(row) = find(state, id).await {
			abandon(state, &row).await;
		}
	}
	Ok(())
}

fn row_id(value: &openbudget_db::Value) -> Option<Id<SimplefinConnection>> {
	match value {
		openbudget_db::Value::Uuid(id) => Some(Id::from_uuid(*id)),
		openbudget_db::Value::Bytes(id) => Uuid::from_slice(id).ok().map(Id::from_uuid),
		openbudget_db::Value::Text(id) => id.parse().ok().map(Id::from_uuid),
		_ => None,
	}
}

/// Ends a connection whose person can no longer edit the budget.
pub(super) async fn abandon(state: &BackendState, row: &SimplefinConnection) {
	let owner = Entity::query()
		.filter(|e| e.id.eq(row.entity_id))
		.first(&state.db)
		.await;
	if let Ok(Some(entity)) = owner
		&& disconnect(state, entity.owner_id, row).await.is_err()
	{
		eprintln!("SimpleFIN connection {} could not be ended yet", row.id);
	}
}
