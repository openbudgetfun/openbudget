//! Charges due Solana subscriptions and advances or expires their periods.
//!
//! Runs hourly from the server's background work. A subscription is due when
//! its period ends within the next 24 hours. A failed charge marks it past
//! due; one still failing three days after its period ended expires.

use chrono::Duration;
use openbudget_db::Db;
use openbudget_db::Entitlement;
use openbudget_db::Timestamp;

use super::chain::SolanaBillingChain;
use super::chain::TransferRequest;
use crate::api::codec::ApiError;
use crate::billing::entitlements;
use crate::billing::entitlements::EntitlementSource;
use crate::billing::entitlements::EntitlementStatus;
use crate::billing::entitlements::SubscriptionUpdate;
use crate::billing::plan::solana as terms;

const LOOK_AHEAD_HOURS: i64 = 24;
const GRACE_DAYS: i64 = 3;

/// Counts for one collector sweep.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CollectionReport {
	pub processed: usize,
	pub collected: usize,
	pub failed: usize,
}

/// Collects every subscription whose period ends within the next 24 hours.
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
	now: Timestamp,
) -> Result<CollectionReport, ApiError> {
	let granting = vec![
		EntitlementStatus::Active.as_str().to_owned(),
		EntitlementStatus::PastDue.as_str().to_owned(),
	];
	let horizon = now + Duration::hours(LOOK_AHEAD_HOURS);
	let due = Entitlement::query()
		.filter(|t| {
			t.source.eq(EntitlementSource::Solana.as_str().to_owned())
				& t.status.in_list(granting)
				& t.current_period_end.lte(horizon)
		})
		.order_by(|t| t.current_period_end.asc())
		.all(db)
		.await?;
	let mut report = CollectionReport {
		processed: due.len(),
		..CollectionReport::default()
	};
	for entitlement in &due {
		if collect(db, chain, plan_address, usdc_mint, entitlement, now).await? {
			report.collected += 1;
		} else {
			report.failed += 1;
		}
	}
	Ok(report)
}

async fn collect(
	db: &Db,
	chain: &dyn SolanaBillingChain,
	plan_address: &str,
	usdc_mint: &str,
	entitlement: &Entitlement,
	now: Timestamp,
) -> Result<bool, ApiError> {
	let snapshot = chain
		.fetch_subscription(&entitlement.external_id)
		.await
		.ok()
		.flatten();
	let Some(snapshot) = snapshot.filter(|snapshot| {
		snapshot.subscription_address == entitlement.external_id
			&& snapshot.plan_active
			&& snapshot.subscription_active
			&& snapshot.plan_address == plan_address
			&& snapshot.amount_base_units == terms::AMOUNT_BASE_UNITS
			&& snapshot.period_seconds == terms::PERIOD_SECONDS
	}) else {
		mark_failed(db, entitlement, now).await?;
		return Ok(false);
	};

	let transfer = TransferRequest {
		subscription_address: entitlement.external_id.clone(),
		plan_address: plan_address.to_owned(),
		subscriber_address: snapshot.subscriber_address,
		mint_address: usdc_mint.to_owned(),
		amount_base_units: terms::AMOUNT_BASE_UNITS,
	};
	if chain.transfer_subscription(&transfer).await.is_err() {
		mark_failed(db, entitlement, now).await?;
		return Ok(false);
	}

	let base = entitlement.current_period_end.max(now);
	entitlements::record(
		db,
		&SubscriptionUpdate {
			user_id: entitlement.user_id,
			source: EntitlementSource::Solana,
			external_id: entitlement.external_id.clone(),
			status: EntitlementStatus::Active,
			current_period_start: base,
			current_period_end: base + Duration::seconds(terms::PERIOD_SECONDS),
			plan_id: None,
		},
	)
	.await?;
	Ok(true)
}

async fn mark_failed(db: &Db, entitlement: &Entitlement, now: Timestamp) -> Result<(), ApiError> {
	let expired = now > entitlement.current_period_end + Duration::days(GRACE_DAYS);
	entitlements::record(
		db,
		&SubscriptionUpdate {
			user_id: entitlement.user_id,
			source: EntitlementSource::Solana,
			external_id: entitlement.external_id.clone(),
			status: if expired {
				EntitlementStatus::Expired
			} else {
				EntitlementStatus::PastDue
			},
			current_period_start: entitlement.current_period_start,
			current_period_end: entitlement.current_period_end,
			plan_id: None,
		},
	)
	.await?;
	Ok(())
}
