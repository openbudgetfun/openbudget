//! `entity/changes`: the budget's change counters, so open screens know when
//! to read again. Counters only, never content. See `openbudget_db::changes`
//! for how writes advance them.
//!
//! Clients poll this every few seconds, so it is one statement: the caller's
//! current role, read from the database rather than the role cache so a
//! removed member stops getting counters at once, and the counters, from the
//! same snapshot.

use leptoskit_auth::Account as AuthAccount;
use openbudget_api::BudgetChanges;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Value;
use openbudget_db::changes::counter_columns;
use openbudget_db::changes::waiting_counts;

use super::Args;
use super::access;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

pub(super) async fn read(
	state: &BackendState,
	user: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Option<BudgetChanges>, ApiError> {
	let id = args.id::<Entity>("entityId")?;
	let since: Option<BudgetChanges> = args
		.0
		.get("since")
		.cloned()
		.map(serde_json::from_value)
		.transpose()
		.map_err(|_| ApiError::validation("Invalid change counters."))?
		.flatten();
	let sql = format!(
		"SELECT CASE WHEN e.owner_id = $1 THEN 'owner' WHEN m.role = 'owner' THEN 'viewer' ELSE m.role END,
		{counters}
		FROM entity e
		LEFT JOIN entity_member m ON m.entity_id = e.id AND m.user_id = $1
		LEFT JOIN budget_revision r ON r.id = e.id
		LEFT JOIN ({waiting}) c ON c.budget_id = e.id
		WHERE e.id = $2",
		counters = counter_columns(),
		waiting = waiting_counts("$2"),
	);
	let rows = state
		.db
		.fetch(Statement {
			sql: match state.db.dialect() {
				Dialect::Sqlite => sql.replace('$', "?"),
				Dialect::Postgres => sql,
			},
			args: vec![Value::Uuid(user.uuid()), Value::Uuid(id.uuid())],
		})
		.await?;
	// The household answers: an unknown budget is not found, someone
	// else's is forbidden.
	let row = rows.first().ok_or_else(access::hidden)?;
	if !matches!(&row[0], Value::Text(role) if RoleLevel::Viewer.granted_by(role)) {
		return Err(ApiError::forbidden("You do not have access to this budget."));
	}
	let count = |index: usize| match &row[index] {
		Value::Int(value) => Ok(*value),
		_ => Err(ApiError::internal("Invalid change counter")),
	};
	let current = BudgetChanges {
		budget: count(1)?,
		accounts: count(2)?,
		register: count(3)?,
		plan: count(4)?,
		books: count(5)?,
		members: count(6)?,
		recurring: count(7)?,
		tax: count(8)?,
		planning: count(9)?,
		proposals: count(10)?,
	};
	Ok((since != Some(current)).then_some(current))
}

/// Registers [`fold`] on the job runner, which keeps two instances from
/// folding at once.
pub(super) fn spawn_background(state: &BackendState) {
	crate::background::start(
		state,
		crate::background::Job::new(
			"budget-change-fold",
			std::time::Duration::from_secs(2 * 60),
			std::time::Duration::from_secs(60),
			|state, _now| async move { fold(&state).await },
		),
	);
}

/// The job that folds committed notes into the counters (PostgreSQL only;
/// on SQLite there is nothing to fold). Every few minutes keeps the notes a
/// poll adds up short.
pub(crate) async fn fold(state: &BackendState) -> crate::background::Outcome {
	let mut report = crate::background::Report::default();
	// A few batches per run; whatever remains waits for the next tick.
	for _ in 0..20 {
		match openbudget_db::changes::fold_budget_changes(&state.db).await {
			Ok(0) => break,
			Ok(moved) => report.done += usize::try_from(moved).unwrap_or(usize::MAX),
			Err(_) => return Err("could not fold budget changes"),
		}
	}
	Ok(report)
}
