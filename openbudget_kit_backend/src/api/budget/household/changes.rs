//! `entity/changes`: the budget's change counters, so open screens know when
//! to read again. Counters only, never content. See `openbudget_db::changes`
//! for how writes advance them.
//!
//! Clients poll this every few seconds, so it is one statement: the caller's
//! current role, read from the database rather than the role cache so a
//! removed member stops getting counters at once, and the counters, from the
//! same snapshot.

use std::collections::HashMap;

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
use uuid::Uuid;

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
	let current = versions(state, user, Some(id)).await?;
	// The household answers: an unknown budget is not found, someone
	// else's is forbidden.
	let current = current.into_iter().next().ok_or_else(access::hidden)?;
	if !current.readable() {
		return Err(ApiError::forbidden("You do not have access to this budget."));
	}
	let current = current.changes;
	Ok((since != Some(current)).then_some(current))
}

/// A budget as one statement saw it: the caller's role, the counters, and
/// the currency the caller's reports are in, which is their own setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::api) struct BudgetVersion {
	id: Uuid,
	role: Option<String>,
	currency: Option<String>,
	changes: BudgetChanges,
}

impl BudgetVersion {
	/// Whether the caller's role lets them read the budget.
	pub(in crate::api) fn readable(&self) -> bool {
		self.role.as_deref().is_some_and(|role| RoleLevel::Viewer.granted_by(role))
	}
}

/// The version of the budget `only`, whether or not the caller has a role on
/// it, or of every budget they do have one on. One statement, straight from
/// the database.
pub(in crate::api) async fn versions(
	state: &BackendState,
	user: Id<AuthAccount>,
	only: Option<Id<Entity>>,
) -> Result<Vec<BudgetVersion>, ApiError> {
	let mut args = vec![Value::Uuid(user.uuid())];
	let which = if let Some(id) = only {
		args.push(Value::Uuid(id.uuid()));
		"= $2"
	} else {
		"IN (SELECT id FROM entity WHERE owner_id = $1 UNION SELECT entity_id FROM entity_member WHERE user_id = $1)"
	};
	let sql = format!(
		"SELECT CASE WHEN e.owner_id = $1 THEN 'owner' WHEN m.role = 'owner' THEN 'viewer' ELSE m.role END,
		{counters}, e.id, (SELECT s.reporting_currency_code FROM user_settings s WHERE s.user_id = $1)
		FROM entity e
		LEFT JOIN entity_member m ON m.entity_id = e.id AND m.user_id = $1
		LEFT JOIN budget_revision r ON r.id = e.id
		LEFT JOIN ({waiting}) c ON c.budget_id = e.id
		WHERE e.id {which} ORDER BY e.id",
		counters = counter_columns(),
		waiting = waiting_counts(&format!("budget_id {which}")),
	);
	let rows = state
		.db
		.fetch(Statement {
			sql: match state.db.dialect() {
				Dialect::Sqlite => sql.replace('$', "?"),
				Dialect::Postgres => sql,
			},
			args,
		})
		.await?;
	let text = |value: &Value| match value {
		Value::Text(text) => Some(text.clone()),
		_ => None,
	};
	rows.iter()
		.map(|row| {
			let count = |index: usize| match &row[index] {
				Value::Int(value) => Ok(*value),
				_ => Err(ApiError::internal("Invalid change counter")),
			};
			Ok(BudgetVersion {
				id: super::facts::uuid(&row[11])?,
				role: text(&row[0]),
				currency: text(&row[12]),
				changes: BudgetChanges {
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
				},
			})
		})
		.collect()
}

/// How often each budget that is not archived changed in a way its plan can
/// show: its accounts, its register or the plan itself. It only goes up.
pub(crate) async fn plan_changes(db: &impl Read) -> Result<HashMap<Id<Entity>, i64>, ApiError> {
	let rows = db
		.fetch(Statement {
			sql: format!(
				"SELECT e.id, {counters} FROM entity e
				LEFT JOIN budget_revision r ON r.id = e.id
				LEFT JOIN ({waiting}) c ON c.budget_id = e.id
				WHERE e.archived_at IS NULL",
				counters = counter_columns(),
				waiting = waiting_counts("1 = 1"),
			),
			args: vec![],
		})
		.await?;
	rows.iter()
		.map(|row| {
			// After the id, in the order of `openbudget_db::changes::AREAS`.
			let [accounts, register, plan] = [2, 3, 4].map(|index| match &row[index] {
				Value::Int(count) => Ok(*count),
				_ => Err(ApiError::internal("Invalid change counter")),
			});
			Ok((Id::from_uuid(super::facts::uuid(&row[0])?), accounts? + register? + plan?))
		})
		.collect()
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

/// The job that folds committed notes into the counters, and removes notes
/// of changed months nobody can still need (PostgreSQL only; on SQLite there
/// is nothing to fold). Every few minutes keeps the notes a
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
	match openbudget_db::months::forget_month_changes(&state.db).await {
		Ok(forgotten) => report.done += usize::try_from(forgotten).unwrap_or(usize::MAX),
		Err(_) => return Err("could not remove old month notes"),
	}
	Ok(report)
}
