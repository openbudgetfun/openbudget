//! Native LeptosKit database meter backed directly by `AgentUsageReservation`
//! and `AgentUsageRecord` in `openbudget_db` — zero HTTP metering round-trips.

use async_trait::async_trait;
use chrono::TimeDelta;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentUsageRecord;
use openbudget_db::AgentUsageReservation;
use openbudget_db::Db;
use openbudget_db::Id;
use openbudget_db::NewAgentUsageRecord;
use openbudget_db::NewAgentUsageReservation;
use openbudget_reader_types::ProblemCode;

use super::Attempt;
use super::Meter;
use super::Reservation;
use super::Settlement;
use super::Usage;

/// Default monthly allowance in micro-USD ($5.00 = 5_000_000 micro-USD).
const DEFAULT_MONTHLY_ALLOWANCE_MICRO_USD: i64 = 5_000_000;
const RESERVATION_MICRO_USD: i64 = 250_000;

/// In-process allowance meter persisted in OpenBudget's native LeptosKit DB.
pub(crate) struct DbMeter {
	db: Db,
	allowance_micro_usd: i64,
}

impl DbMeter {
	#[must_use]
	pub(crate) fn new(db: Db) -> Self {
		Self {
			db,
			allowance_micro_usd: DEFAULT_MONTHLY_ALLOWANCE_MICRO_USD,
		}
	}

	fn usage_cost(usage: Usage) -> i64 {
		let cached = u64::from(usage.cached_tokens.min(usage.prompt_tokens));
		let uncached = u64::from(usage.prompt_tokens) - cached;
		let output = u64::from(usage.completion_tokens);
		(300_000 * uncached + 6_000 * cached + 1_200_000 * output).div_ceil(1_000_000) as i64
	}
}

#[async_trait]
impl Meter for DbMeter {
	async fn reserve(&self, attempt: Attempt) -> Result<Reservation, ProblemCode> {
		let now = Utc::now();
		let period_start = now - TimeDelta::days(30);
		let period_end = now + TimeDelta::days(30);
		let expires_at = now + TimeDelta::minutes(5);
		let owner: Id<AuthAccount> = Id::from_uuid(attempt.owner);

		let (spent_opt, active_res) = tokio::try_join!(
			AgentUsageRecord::query()
				.filter(|r| r.user_id.eq(owner) & r.created_at.gte(period_start))
				.aggregate(|r| leptoskit_db::Sum(r.cost_micro_usd), &self.db),
			AgentUsageReservation::query()
				.filter(|r| {
					r.user_id.eq(owner)
						& r.state.eq("active".to_owned())
						& (r.expires_at.gt(now) | r.attempt_id.eq(attempt.id))
				})
				.all(&self.db),
		)
		.map_err(|_| ProblemCode::MeteringUnavailable)?;

		let spent = spent_opt.unwrap_or(0);
		let reserved: i64 = active_res
			.iter()
			.filter(|r| r.expires_at > now && r.attempt_id != attempt.id)
			.map(|r| r.reserved_micro_usd)
			.sum();

		if spent + reserved >= self.allowance_micro_usd {
			return Err(ProblemCode::AllowanceExhausted);
		}

		if let Some(existing) = active_res.iter().find(|r| r.attempt_id == attempt.id) {
			return Ok(Reservation {
				attempt,
				expires_at: existing.expires_at,
			});
		}

		let _ = NewAgentUsageReservation {
			attempt_id: attempt.id,
			user_id: owner,
			purpose: "reader".to_owned(),
			period_start,
			period_end,
			reserved_micro_usd: RESERVATION_MICRO_USD,
			state: "active".to_owned(),
			reserved_at: now,
			expires_at,
			usage_record_id: None,
		}
		.insert(&self.db)
		.await
		.map_err(|_| ProblemCode::MeteringUnavailable)?;

		Ok(Reservation {
			attempt,
			expires_at,
		})
	}

	async fn settle(&self, attempt: Attempt, settlement: Settlement) -> Result<(), ProblemCode> {
		let owner: Id<AuthAccount> = Id::from_uuid(attempt.owner);
		let Some(mut res) = AgentUsageReservation::query()
			.filter(|r| r.attempt_id.eq(attempt.id) & r.user_id.eq(owner))
			.first(&self.db)
			.await
			.map_err(|_| ProblemCode::MeteringUnavailable)?
		else {
			// As before: an attempt with no hold (never reserved, or pruned
			// after its retention window) cannot be charged or released.
			return Err(ProblemCode::ReservationMissing);
		};
		if res.state != "active" {
			return Ok(());
		}

		match settlement {
			Settlement::Released => {
				res.state = "released".to_owned();
			}
			Settlement::UnreportedUsage => {
				res.state = "anomaly".to_owned();
			}
			Settlement::Charged(usage) => {
				let cost = Self::usage_cost(usage);
				let rec = NewAgentUsageRecord {
					user_id: owner,
					conversation_id: None,
					provider: "zen".to_owned(),
					model: "reader".to_owned(),
					prompt_tokens: i64::from(usage.prompt_tokens),
					cached_tokens: i64::from(usage.cached_tokens),
					completion_tokens: i64::from(usage.completion_tokens),
					cost_micro_usd: cost,
					allowance_period_start: Some(res.period_start),
					allowance_period_end: Some(res.period_end),
				}
				.insert(&self.db)
				.await
				.map_err(|_| ProblemCode::MeteringUnavailable)?;
				res.usage_record_id = Some(rec.id);
				res.state = "settled".to_owned();
			}
		}

		let _ = res
			.save(&self.db)
			.await
			.map_err(|_| ProblemCode::MeteringUnavailable)?;
		Ok(())
	}
}
