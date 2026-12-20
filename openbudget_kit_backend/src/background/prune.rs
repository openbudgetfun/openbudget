//! Removes metering reservations (usage holds) after their retention
//! window, as the earlier server's hourly `agent-usage-prune` job did. A
//! reservation only matters while it holds allowance (minutes) and while a
//! retried attempt may replay it; after 30 days neither applies, so keeping
//! it only grows the table.

use chrono::Duration;
use openbudget_db::AgentUsageReservation;

use super::Now;
use super::Outcome;
use super::Report;
use crate::BackendState;

/// How long a reservation is kept after it expires, as before.
pub(crate) const RETENTION_DAYS: i64 = 30;

/// One sweep at `now`: deletes reservations that expired more than
/// [`RETENTION_DAYS`] ago. `done` counts the rows removed.
pub(crate) async fn run(state: &BackendState, now: Now) -> Outcome {
	let cutoff = now - Duration::days(RETENTION_DAYS);
	let removed = AgentUsageReservation::query()
		.filter(|r| r.expires_at.lt(cutoff))
		.delete(&state.db)
		.await
		.map_err(|_| "database unavailable")?;
	Ok(Report {
		done: usize::try_from(removed).unwrap_or(usize::MAX),
		..Report::default()
	})
}
