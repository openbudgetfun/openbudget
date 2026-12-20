//! Charges due Solana subscriptions and advances or expires their periods.
//!
//! Runs hourly from the server's background work. A subscription is due when
//! its period ends within the next 24 hours. Each sweep:
//!
//! 1. deletes challenges that can no longer be confirmed;
//! 2. finishes unresolved charges nobody holds, by looking their stored
//!    signatures up, so a transfer that landed while the database was
//!    unavailable still extends its subscription;
//! 3. reserves and charges each due period, at most once per period across
//!    every server instance (see [`super::payments`]).
//!
//! Only a confirmed payment failure (the delegation is gone or no longer
//! matches the plan, or the transfer failed on chain) marks a subscription
//! past due, and three days after its period ended, expired. An unreachable
//! RPC or a malformed reply changes nothing; the next sweep tries again.
//! Every status change names the period it was computed for, so a stale
//! failure never overwrites a renewal.

use std::collections::HashSet;

use chrono::Duration;
use openbudget_db::Db;
use openbudget_db::Entitlement;
use openbudget_db::Timestamp;

use super::chain::SolanaBillingChain;
use super::payments;
use super::payments::Rail;
use super::payments::Settlement;
use super::service;
use crate::api::codec::ApiError;
use crate::billing::entitlements;
use crate::billing::entitlements::EntitlementSource;
use crate::billing::entitlements::EntitlementStatus;
use crate::billing::plan::solana as terms;

const LOOK_AHEAD_HOURS: i64 = 24;
const GRACE_DAYS: i64 = 3;

/// Counts for one collector sweep.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CollectionReport {
	/// Due subscriptions looked at.
	pub processed: usize,
	/// Periods paid, including unresolved charges found to have landed.
	pub collected: usize,
	/// Confirmed payment failures.
	pub failed: usize,
	/// Left for a later sweep: the chain was unreachable or answered
	/// malformed data, a charge's outcome is still unknown, or another
	/// instance holds it.
	pub deferred: usize,
	/// Expired challenges deleted.
	pub challenges_deleted: u64,
}

/// Collects every subscription whose period ends within the next 24 hours.
/// `holder` names this server instance in the charges' leases.
///
/// # Errors
///
/// When the database cannot be read or written. Chain failures are counted,
/// never returned.
pub async fn run(
	db: &Db,
	chain: &dyn SolanaBillingChain,
	plan_address: &str,
	usdc_mint: &str,
	holder: &str,
	now: Timestamp,
) -> Result<CollectionReport, ApiError> {
	let rail = Rail {
		plan_address,
		usdc_mint,
	};
	let mut report = CollectionReport {
		challenges_deleted: service::delete_expired_challenges(db, now).await?,
		..CollectionReport::default()
	};

	// Subscriptions whose unresolved charge was worked on in this sweep are
	// not charged again in it.
	let mut handled = HashSet::new();
	for payment in payments::unresolved(db, now).await? {
		if !payments::take_lease(db, payment.id, holder, now).await? {
			continue;
		}
		handled.insert(payment.subscription_address.clone());
		match payments::settle(db, chain, &rail, payment.id, holder).await? {
			Settlement::Confirmed(_) => report.collected += 1,
			Settlement::Failed => {
				report.failed += 1;
				if payment.kind == payments::RENEWAL {
					mark_failed(db, &payment.subscription_address, payment.period_start, now).await?;
				}
			}
			Settlement::Pending | Settlement::Busy => report.deferred += 1,
		}
	}

	let renewing = vec![
		EntitlementStatus::Active.as_str().to_owned(),
		EntitlementStatus::PastDue.as_str().to_owned(),
	];
	let horizon = now + Duration::hours(LOOK_AHEAD_HOURS);
	let due = Entitlement::query()
		.filter(|t| {
			t.source.eq(EntitlementSource::Solana.as_str().to_owned())
				& t.status.in_list(renewing)
				& t.current_period_end.lte(horizon)
		})
		.order_by(|t| t.current_period_end.asc())
		.all(db)
		.await?;
	report.processed = due.len();
	for entitlement in &due {
		if handled.contains(&entitlement.external_id) {
			continue;
		}
		match collect(db, chain, &rail, entitlement, holder, now).await? {
			Outcome::Collected => report.collected += 1,
			Outcome::Failed => report.failed += 1,
			Outcome::Deferred => report.deferred += 1,
		}
	}
	Ok(report)
}

enum Outcome {
	Collected,
	Failed,
	Deferred,
}

async fn collect(
	db: &Db,
	chain: &dyn SolanaBillingChain,
	rail: &Rail<'_>,
	entitlement: &Entitlement,
	holder: &str,
	now: Timestamp,
) -> Result<Outcome, ApiError> {
	let period_end = entitlement.current_period_end;
	let snapshot = match chain.fetch_subscription(&entitlement.external_id).await {
		Ok(snapshot) => snapshot,
		// The chain could not be read: nothing is known about the payment.
		Err(_) => return Ok(Outcome::Deferred),
	};
	let Some(snapshot) = snapshot.filter(|snapshot| {
		snapshot.subscription_address == entitlement.external_id
			&& snapshot.plan_active
			&& snapshot.subscription_active
			&& snapshot.plan_address == rail.plan_address
			&& snapshot.amount_base_units == terms::AMOUNT_BASE_UNITS
			&& snapshot.period_seconds == terms::PERIOD_SECONDS
	}) else {
		mark_failed(db, &entitlement.external_id, period_end, now).await?;
		return Ok(Outcome::Failed);
	};

	let Some(payment) = payments::reserve_renewal(db, entitlement, &snapshot.subscriber_address).await? else {
		// Already paid, or another instance's charge for this subscription
		// is unresolved: it finishes that one.
		return Ok(Outcome::Deferred);
	};
	if !payments::take_lease(db, payment.id, holder, now).await? {
		return Ok(Outcome::Deferred);
	}
	match payments::settle(db, chain, rail, payment.id, holder).await? {
		Settlement::Confirmed(_) => Ok(Outcome::Collected),
		Settlement::Failed => {
			mark_failed(db, &entitlement.external_id, period_end, now).await?;
			Ok(Outcome::Failed)
		}
		Settlement::Pending | Settlement::Busy => Ok(Outcome::Deferred),
	}
}

/// Marks the subscription past due, or expired once the grace period has
/// passed, only while its period still ends at `period_end`.
async fn mark_failed(
	db: &Db,
	subscription: &str,
	period_end: Timestamp,
	now: Timestamp,
) -> Result<(), ApiError> {
	let status = if now > period_end + Duration::days(GRACE_DAYS) {
		EntitlementStatus::Expired
	} else {
		EntitlementStatus::PastDue
	};
	entitlements::set_status_for_period(db, EntitlementSource::Solana, subscription, period_end, status)
		.await?;
	Ok(())
}
