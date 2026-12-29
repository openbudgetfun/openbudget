//! Letting go of a connection: when the person disconnects, when their budget
//! or account is deleted, and when they can no longer edit the budget.
//!
//! The provider takes no request to end access, so there is nobody to tell
//! and nothing to queue. The sealed address goes in the same database
//! transaction as whatever ended the connection, and the person can switch
//! OpenBudget off at the provider.

use openbudget_db::DbError;

use super::*;
use crate::api::bank_feed::Intake;
use crate::api::bank_feed::release_connection;
use crate::api::sql_agg::simplefin_without_editor;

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
	for id in simplefin_without_editor(&state.db).await? {
		if let Ok(row) = find(state, id).await {
			abandon(state, &row).await;
		}
	}
	Ok(())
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
