//! The reader's meter on the Money guide's usage ledger, so a plan has one
//! allowance: reader jobs, guide turns and privacy-mode calls hold and
//! spend from the same period balance, as the earlier server's reader
//! usage route did.

use async_trait::async_trait;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentUsageReservation;
use openbudget_db::Db;
use openbudget_db::Id;
use openbudget_reader_types::ProblemCode;

use super::Attempt;
use super::Meter;
use super::Reservation;
use super::Settlement;
use crate::api::guide::completions::CompletionUsage;
use crate::api::guide::usage;
use crate::api::guide::usage::Charge;
use crate::api::guide::usage::Purpose;
use crate::api::guide::usage::ReservationFailure;
use crate::api::guide::usage::UsageError;

/// The reader's allowance meter, in process against the guide's ledger.
pub(crate) struct DbMeter {
	db: Db,
}

impl DbMeter {
	#[must_use]
	pub(crate) fn new(db: Db) -> Self {
		Self { db }
	}
}

/// The reader's problem for a ledger refusal, as the earlier usage route
/// answered it.
fn problem(error: UsageError) -> ProblemCode {
	match error {
		UsageError::Api(error) => match error.code {
			"AgentAllowanceExhaustedException" => ProblemCode::AllowanceExhausted,
			"EntitlementRequiredException" => ProblemCode::EntitlementRequired,
			_ => ProblemCode::MeteringUnavailable,
		},
		UsageError::Failure(ReservationFailure::ByoRequired) => ProblemCode::ByoRequired,
		UsageError::Failure(ReservationFailure::AttemptConflict) => ProblemCode::AttemptConflict,
		UsageError::Failure(ReservationFailure::ReservationMissing) => ProblemCode::ReservationMissing,
		UsageError::ChatInFlight => ProblemCode::Busy,
	}
}

fn owner(attempt: Attempt) -> Id<AuthAccount> {
	Id::from_uuid(attempt.owner)
}

fn already(row: &AgentUsageReservation) -> ProblemCode {
	if row.state == usage::SETTLED {
		ProblemCode::ReservationAlreadySettled
	} else {
		ProblemCode::ReservationAlreadyReleased
	}
}

#[async_trait]
impl Meter for DbMeter {
	async fn reserve(&self, attempt: Attempt) -> Result<Reservation, ProblemCode> {
		let now = Utc::now();
		let row = usage::reserve(&self.db, attempt.id, owner(attempt), Purpose::Reader, None, now)
			.await
			.map_err(problem)?;
		match row.state.as_str() {
			usage::RESERVED if row.expires_at > now => Ok(Reservation {
				attempt,
				expires_at: row.expires_at,
			}),
			usage::RESERVED => Err(ProblemCode::ReservationExpired),
			_ => Err(already(&row)),
		}
	}

	async fn settle(&self, attempt: Attempt, settlement: Settlement) -> Result<(), ProblemCode> {
		let (row, expected) = match settlement {
			Settlement::Released => (
				usage::release(&self.db, attempt.id, owner(attempt), Purpose::Reader)
					.await
					.map_err(problem)?,
				usage::RELEASED,
			),
			Settlement::Charged(reported) => {
				let reported = reported.checked().ok_or(ProblemCode::MeteringAnomaly)?;
				let charge = Charge::zen(
					CompletionUsage {
						prompt_tokens: i64::from(reported.prompt_tokens),
						cached_tokens: i64::from(reported.cached_tokens),
						completion_tokens: i64::from(reported.completion_tokens),
					},
					None,
				);
				(
					usage::settle(&self.db, attempt.id, owner(attempt), Purpose::Reader, charge, Utc::now())
						.await
						.map_err(problem)?,
					usage::SETTLED,
				)
			}
			// The hold stays until it expires, so usage the provider may
			// have billed keeps the allowance covered; reconciliation uses
			// the attempt id.
			Settlement::UnreportedUsage => return Ok(()),
		};
		if row.state == expected {
			Ok(())
		} else {
			Err(already(&row))
		}
	}
}

#[cfg(test)]
mod tests {
	use openbudget_db::AgentUsageRecord;
	use openbudget_db::AgentUsageReservation;
	use uuid::Uuid;

	use super::*;
	use crate::api::guide::tests::support;
	use crate::reader::meter::Usage;

	const USAGE: Usage = Usage {
		prompt_tokens: 12_000,
		cached_tokens: 0,
		completion_tokens: 400,
	};

	async fn subscriber() -> (crate::api::state::BackendState, Uuid) {
		let state = support::state().await;
		let user = support::user(&state, "reader-meter@openbudget.test").await;
		support::subscribe(&state, user, crate::billing::PLUS_PLAN_ID).await;
		(state, user.uuid())
	}

	fn attempt(owner: Uuid) -> Attempt {
		Attempt {
			owner,
			id: Uuid::new_v4(),
		}
	}

	#[tokio::test]
	async fn a_reader_job_holds_and_settles_on_the_guide_ledger() {
		let (state, owner) = subscriber().await;
		let meter = DbMeter::new(state.db.clone());
		let job = attempt(owner);
		let reservation = meter.reserve(job).await.expect("hold");
		assert!(!reservation.expired());
		// Replaying the same attempt returns the same lease.
		assert_eq!(meter.reserve(job).await.expect("replay").expires_at, reservation.expires_at);
		meter.settle(job, Settlement::Charged(USAGE)).await.expect("settle");
		let records = AgentUsageRecord::query().all(&state.db).await.unwrap();
		assert_eq!(records.len(), 1);
		assert_eq!(records[0].provider, "zen");
		// 12000 x $0.30/M + 400 x $1.20/M, rounded up.
		assert_eq!(records[0].cost_micro_usd, 4080);
		let hold = AgentUsageReservation::query().first(&state.db).await.unwrap().unwrap();
		assert_eq!((hold.purpose.as_str(), hold.state.as_str()), ("reader", usage::SETTLED));
		// Settling again with the same usage is idempotent; releasing a
		// settled job says so.
		meter.settle(job, Settlement::Charged(USAGE)).await.expect("replayed settle");
		assert_eq!(meter.settle(job, Settlement::Released).await, Err(ProblemCode::ReservationAlreadySettled));
		assert_eq!(meter.reserve(job).await.unwrap_err(), ProblemCode::ReservationAlreadySettled);
	}

	#[tokio::test]
	async fn a_released_or_unreported_job_charges_nothing() {
		let (state, owner) = subscriber().await;
		let meter = DbMeter::new(state.db.clone());
		let released = attempt(owner);
		meter.reserve(released).await.expect("hold");
		meter.settle(released, Settlement::Released).await.expect("release");
		let unreported = attempt(owner);
		meter.reserve(unreported).await.expect("hold");
		meter.settle(unreported, Settlement::UnreportedUsage).await.expect("kept");
		assert!(AgentUsageRecord::query().all(&state.db).await.unwrap().is_empty());
		let states: Vec<String> = AgentUsageReservation::query()
			.all(&state.db)
			.await
			.unwrap()
			.into_iter()
			.map(|h| h.state)
			.collect();
		assert!(states.contains(&usage::RELEASED.to_owned()));
		// Usage the provider may have billed keeps its hold until expiry.
		assert!(states.contains(&usage::RESERVED.to_owned()));
		assert_eq!(meter.settle(released, Settlement::Charged(USAGE)).await, Err(ProblemCode::AttemptConflict));
	}

	#[tokio::test]
	async fn a_reader_job_shares_the_plan_allowance_and_needs_a_plan() {
		let state = support::state().await;
		let user = support::user(&state, "reader-meter@openbudget.test").await;
		let meter = DbMeter::new(state.db.clone());
		assert_eq!(meter.reserve(attempt(user.uuid())).await.unwrap_err(), ProblemCode::EntitlementRequired);

		support::subscribe(&state, user, crate::billing::PLUS_PLAN_ID).await;
		// Guide turns and privacy-mode calls spent the whole allowance.
		openbudget_db::NewAgentUsageRecord {
			user_id: user,
			conversation_id: None,
			provider: "enclave".into(),
			model: "deepseek-v4-1-flash".into(),
			prompt_tokens: 0,
			cached_tokens: 0,
			completion_tokens: 0,
			cost_micro_usd: crate::billing::INCLUDED_AGENT_USAGE_MICRO_USD,
			allowance_period_start: None,
			allowance_period_end: None,
		}
		.insert(&state.db)
		.await
		.unwrap();
		assert_eq!(meter.reserve(attempt(user.uuid())).await.unwrap_err(), ProblemCode::AllowanceExhausted);
	}
}
