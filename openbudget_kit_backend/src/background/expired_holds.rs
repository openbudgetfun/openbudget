//! Charges privacy and reader holds that expired without being settled, at
//! their whole reserved amount, so a call whose charge could not be
//! recorded, or a reader job that reported no usage, is never free. See
//! [`crate::api::guide::usage::charge_expired_holds`].

use std::time::Duration;

use super::Now;
use super::Outcome;
use super::Report;
use crate::BackendState;
use crate::api::guide::usage;

/// How often expired holds are looked for: twice a hold's lifetime.
pub(crate) const EVERY: Duration = Duration::from_secs(10 * 60);

/// One sweep at `now`. `done` counts the holds charged.
pub(crate) async fn run(state: &BackendState, now: Now) -> Outcome {
	let charged = usage::charge_expired_holds(&state.db, now)
		.await
		.map_err(|_| "database unavailable")?;
	Ok(Report {
		done: charged,
		..Report::default()
	})
}
