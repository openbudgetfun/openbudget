//! Reserved Solana charges: at most one transfer per subscription period.
//!
//! Every charge starts as a `solana_billing_payment` row, written in a
//! database transaction before anything is signed:
//!
//! - `(subscription_address, period_start)` is unique, so one period is
//!   charged at most once, whichever server instance gets there first.
//! - `open_key` holds the subscription address while a charge is unresolved
//!   and is unique, so a subscription has at most one unresolved charge. The
//!   row also records the account the charge is for, so a second account
//!   presenting the same wallet is refused before any transfer.
//! - Whoever works on a charge first takes its lease (`lease_holder`,
//!   `lease_until`) with a conditional update; nobody else touches it until
//!   the lease is released or expires.
//! - The signed transaction and its signature are stored before submission.
//!   From then on the charge is only ever resolved by looking that signature
//!   up, or by resubmitting the same signed bytes, which the chain accepts
//!   at most once. Only a definite failure (the transfer failed on chain, or
//!   its blockhash expired without it landing) closes the charge as failed
//!   and allows a new transfer for the period.
//!
//! A charge whose outcome is unknown, including one that landed while the
//! database was unavailable, stays `submitted`; the hourly collector looks
//! its signature up and finishes it.

use chrono::Duration;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Db;
use openbudget_db::DbError;
use openbudget_db::Entitlement;
use openbudget_db::Id;
use openbudget_db::NewEntitlement;
use openbudget_db::NewSolanaBillingPayment;
use openbudget_db::SolanaBillingPayment;
use openbudget_db::Timestamp;

use super::chain::PreparedTransfer;
use super::chain::SolanaBillingChain;
use super::chain::TransferRequest;
use super::chain::TransferStatus;
use crate::api::codec::ApiError;
use crate::billing::entitlements::EntitlementSource;
use crate::billing::entitlements::EntitlementStatus;
use crate::billing::errors;
use crate::billing::plan::solana as terms;

/// How long one worker may hold a charge before another may take it over.
/// Longer than a submission's confirmation wait.
pub const LEASE_MINUTES: i64 = 10;

/// How long before a paid period ends its renewal is charged. The program
/// allows one payment per period counted from when the wallet subscribed, so
/// the first paid period runs this much longer. Each renewal then falls due
/// just after the program allows it, with this long to retry before the plan
/// would lapse.
pub(crate) const COLLECTION_HOURS: i64 = 24;

/// When a subscription first charged at `start` has to be paid again.
fn first_period_end(start: Timestamp) -> Timestamp {
	start + Duration::seconds(terms::PERIOD_SECONDS) + Duration::hours(COLLECTION_HOURS)
}

pub(crate) const RESERVED: &str = "reserved";
pub(crate) const SUBMITTED: &str = "submitted";
pub(crate) const CONFIRMED: &str = "confirmed";
pub(crate) const FAILED: &str = "failed";

pub(crate) const FIRST: &str = "first";
pub(crate) const RENEWAL: &str = "renewal";

fn open_statuses() -> Vec<String> {
	vec![RESERVED.to_owned(), SUBMITTED.to_owned()]
}

/// The plan and mint every charge pulls.
#[derive(Clone, Debug)]
pub(crate) struct Rail<'a> {
	pub plan_address: &'a str,
	pub usdc_mint: &'a str,
}

/// How working on a charge ended.
#[derive(Clone)]
pub(crate) enum Settlement {
	/// The transfer landed and the entitlement covers its period.
	Confirmed(Entitlement),
	/// The transfer definitely did not move money; the period may be
	/// charged again.
	Failed,
	/// The outcome is not known yet. Nothing new will be sent for this
	/// period until the stored signature has been looked up.
	Pending,
	/// Another worker holds the charge.
	Busy,
}

/// What reserving a subscription's first charge found.
pub(crate) enum FirstCharge {
	/// The subscription's current period is already paid.
	AlreadyPaid(Entitlement),
	/// The reserved (or still unresolved) charge to work on.
	Payment(SolanaBillingPayment),
}

enum ReserveFailure {
	Api(ApiError),
	Raced,
}

impl From<DbError> for ReserveFailure {
	fn from(error: DbError) -> Self {
		Self::Api(error.into())
	}
}

impl From<ApiError> for ReserveFailure {
	fn from(error: ApiError) -> Self {
		Self::Api(error)
	}
}

fn belongs_to_another() -> ApiError {
	ApiError::forbidden("This subscription belongs to a different user")
}

/// Refuses when another account already pays with `subscription`, so its
/// wallet is not asked to approve something [`reserve_first`] would refuse.
///
/// # Errors
///
/// `ForbiddenException` when it belongs to another account.
pub(crate) async fn require_unclaimed(
	db: &Db,
	user_id: Id<AuthAccount>,
	subscription: &str,
) -> Result<(), ApiError> {
	let external_id = subscription.to_owned();
	let taken = Entitlement::query()
		.filter(|t| {
			t.source.eq(EntitlementSource::Solana.as_str().to_owned())
				& t.external_id.eq(external_id)
				& t.user_id.ne(user_id)
		})
		.count(db)
		.await?;
	if taken > 0 {
		return Err(belongs_to_another());
	}
	Ok(())
}

/// Reserves the first charge of `subscription` for `user_id`, establishing
/// in one database transaction that the subscription is theirs. One they had
/// cancelled renews again. The caller has checked that the chain says it does.
///
/// # Errors
///
/// `ForbiddenException` when the subscription, or its unresolved charge,
/// belongs to another account; `BillingPaymentInProgressException` when a
/// concurrent confirmation reserved it first.
pub(crate) async fn reserve_first(
	db: &Db,
	user_id: Id<AuthAccount>,
	subscription: &str,
	subscriber: &str,
	now: Timestamp,
) -> Result<FirstCharge, ApiError> {
	let reserved = db
		.transaction(async |tx| {
			let external_id = subscription.to_owned();
			let entitlement = Entitlement::query()
				.filter(|t| {
					t.source.eq(EntitlementSource::Solana.as_str().to_owned())
						& t.external_id.eq(external_id)
				})
				.first(tx)
				.await?;
			if let Some(mut entitlement) = entitlement {
				if entitlement.user_id != user_id {
					return Err(ReserveFailure::Api(belongs_to_another()));
				}
				let granting =
					EntitlementStatus::parse(&entitlement.status).is_some_and(|status| {
						matches!(
							status,
							EntitlementStatus::Active
								| EntitlementStatus::PastDue
								| EntitlementStatus::Canceled
						)
					});
				if granting && entitlement.current_period_end > now {
					// Resumed on chain before its paid period ended.
					if entitlement.status == EntitlementStatus::Canceled.as_str() {
						entitlement.status = EntitlementStatus::Active.as_str().to_owned();
						entitlement.save(tx).await?;
					}
					return Ok(FirstCharge::AlreadyPaid(entitlement));
				}
			}
			let open_key = subscription.to_owned();
			let open = SolanaBillingPayment::query()
				.filter(|t| t.open_key.eq(open_key))
				.first(tx)
				.await?;
			if let Some(mut open) = open {
				if open.user_id != user_id {
					return Err(ReserveFailure::Api(belongs_to_another()));
				}
				if open.kind != FIRST {
					return Err(ReserveFailure::Api(errors::payment_in_progress()));
				}
				// Nothing has been signed for it yet: start its period now.
				if open.status == RESERVED && open.signature.is_none() && lease_free(&open, now) {
					open.period_start = now;
					open.period_end = first_period_end(now);
					open.save(tx).await?;
				}
				return Ok(FirstCharge::Payment(open));
			}
			// A charge that failed definitely at this same instant holds the
			// period's key: reopen it rather than depend on the clock moving.
			let key = subscription.to_owned();
			let failed = SolanaBillingPayment::query()
				.filter(|t| {
					t.subscription_address.eq(key) & t.period_start.eq(now) & t.status.eq(FAILED.to_owned())
				})
				.first(tx)
				.await?;
			if let Some(mut failed) = failed {
				failed.user_id = user_id;
				failed.kind = FIRST.to_owned();
				failed.subscriber_address = subscriber.to_owned();
				failed.period_end = first_period_end(now);
				failed.status = RESERVED.to_owned();
				failed.open_key = Some(subscription.to_owned());
				failed.signature = None;
				failed.transaction_base64 = None;
				failed.last_valid_block_height = None;
				failed.lease_holder = None;
				failed.lease_until = None;
				return match failed.save(tx).await {
					Ok(()) => Ok(FirstCharge::Payment(failed)),
					Err(DbError::Conflict { .. }) => Err(ReserveFailure::Raced),
					Err(error) => Err(error.into()),
				};
			}
			let inserted = NewSolanaBillingPayment {
				user_id,
				kind: FIRST.to_owned(),
				subscription_address: subscription.to_owned(),
				subscriber_address: subscriber.to_owned(),
				period_start: now,
				period_end: first_period_end(now),
				status: RESERVED.to_owned(),
				open_key: Some(subscription.to_owned()),
				signature: None,
				transaction_base64: None,
				last_valid_block_height: None,
				lease_holder: None,
				lease_until: None,
			}
			.insert(tx)
			.await;
			match inserted {
				Ok(row) => Ok(FirstCharge::Payment(row)),
				Err(DbError::Conflict { .. }) => Err(ReserveFailure::Raced),
				Err(error) => Err(error.into()),
			}
		})
		.await;
	match reserved {
		Ok(charge) => Ok(charge),
		Err(ReserveFailure::Raced) => Err(errors::payment_in_progress()),
		Err(ReserveFailure::Api(error)) => Err(error),
	}
}

/// Reserves the renewal of `entitlement`'s next period, which starts when
/// the current one ends. Returns `None` when that period is already paid.
/// A charge for the period that failed definitely is reopened; an
/// unresolved one is returned as it is, signature and all.
///
/// # Errors
///
/// When the database cannot be read or written.
pub(crate) async fn reserve_renewal(
	db: &Db,
	entitlement: &Entitlement,
	subscriber: &str,
) -> Result<Option<SolanaBillingPayment>, ApiError> {
	let period_start = entitlement.current_period_end;
	let reserved = db
		.transaction(async |tx| {
			let subscription = entitlement.external_id.clone();
			let existing = SolanaBillingPayment::query()
				.filter(|t| {
					t.subscription_address.eq(subscription) & t.period_start.eq(period_start)
				})
				.first(tx)
				.await?;
			if let Some(mut existing) = existing {
				if existing.status == CONFIRMED {
					return Ok(None);
				}
				if existing.status == FAILED {
					existing.status = RESERVED.to_owned();
					existing.open_key = Some(existing.subscription_address.clone());
					existing.subscriber_address = subscriber.to_owned();
					existing.signature = None;
					existing.transaction_base64 = None;
					existing.last_valid_block_height = None;
					existing.lease_holder = None;
					existing.lease_until = None;
					match existing.save(tx).await {
						Ok(()) => {}
						Err(DbError::Conflict { .. }) => return Err(ReserveFailure::Raced),
						Err(error) => return Err(error.into()),
					}
				}
				return Ok(Some(existing));
			}
			let inserted = NewSolanaBillingPayment {
				user_id: entitlement.user_id,
				kind: RENEWAL.to_owned(),
				subscription_address: entitlement.external_id.clone(),
				subscriber_address: subscriber.to_owned(),
				period_start,
				period_end: period_start + Duration::seconds(terms::PERIOD_SECONDS),
				status: RESERVED.to_owned(),
				open_key: Some(entitlement.external_id.clone()),
				signature: None,
				transaction_base64: None,
				last_valid_block_height: None,
				lease_holder: None,
				lease_until: None,
			}
			.insert(tx)
			.await;
			match inserted {
				Ok(row) => Ok(Some(row)),
				Err(DbError::Conflict { .. }) => Err(ReserveFailure::Raced),
				Err(error) => Err(error.into()),
			}
		})
		.await;
	match reserved {
		Ok(payment) => Ok(payment),
		// Another instance reserved this period, or another charge of the
		// subscription is unresolved; it is that worker's to finish.
		Err(ReserveFailure::Raced) => Ok(None),
		Err(ReserveFailure::Api(error)) => Err(error),
	}
}

fn lease_free(payment: &SolanaBillingPayment, now: Timestamp) -> bool {
	payment.lease_until.is_none_or(|until| until <= now)
}

/// Takes the charge's lease for `holder` if nobody holds it. Returns whether
/// this call took it.
///
/// # Errors
///
/// When the database cannot be written.
pub(crate) async fn take_lease(
	db: &Db,
	id: Id<SolanaBillingPayment>,
	holder: &str,
	now: Timestamp,
) -> Result<bool, ApiError> {
	let taken = SolanaBillingPayment::update()
		.filter(|t| {
			t.id.eq(id)
				& t.status.in_list(open_statuses())
				& (t.lease_until.is_null() | t.lease_until.lte(now))
		})
		.set(|t| t.lease_holder, Some(holder.to_owned()))
		.set(
			|t| t.lease_until,
			Some(now + Duration::minutes(LEASE_MINUTES)),
		)
		.run(db)
		.await?;
	Ok(taken == 1)
}

async fn release_lease(
	db: &Db,
	id: Id<SolanaBillingPayment>,
	holder: &str,
) -> Result<(), ApiError> {
	SolanaBillingPayment::update()
		.filter(|t| t.id.eq(id) & t.lease_holder.eq(holder.to_owned()))
		.set(|t| t.lease_holder, None::<String>)
		.set(|t| t.lease_until, None::<Timestamp>)
		.run(db)
		.await?;
	Ok(())
}

/// Unresolved charges nobody is working on, oldest first.
///
/// # Errors
///
/// When the database cannot be read.
pub(crate) async fn unresolved(
	db: &Db,
	now: Timestamp,
) -> Result<Vec<SolanaBillingPayment>, ApiError> {
	Ok(SolanaBillingPayment::query()
		.filter(|t| {
			t.status.in_list(open_statuses()) & (t.lease_until.is_null() | t.lease_until.lte(now))
		})
		.order_by(|t| t.created_at.asc())
		.all(db)
		.await?)
}

fn stored(payment: &SolanaBillingPayment) -> Option<PreparedTransfer> {
	Some(PreparedTransfer {
		signature: payment.signature.clone()?,
		transaction_base64: payment.transaction_base64.clone()?,
		last_valid_block_height: u64::try_from(payment.last_valid_block_height?).ok()?,
	})
}

/// Works a charge whose lease `holder` holds to an end: confirmed, failed,
/// or still unknown. A stored signature is always looked up before anything
/// is sent, and only the stored bytes are ever resubmitted for it.
///
/// # Errors
///
/// When the database cannot be read or written. A charge whose transfer
/// landed stays `submitted` with its signature, for the collector to finish.
pub(crate) async fn settle(
	db: &Db,
	chain: &dyn SolanaBillingChain,
	rail: &Rail<'_>,
	payment_id: Id<SolanaBillingPayment>,
	holder: &str,
) -> Result<Settlement, ApiError> {
	let Some(payment) = SolanaBillingPayment::query()
		.filter(|t| t.id.eq(payment_id))
		.first(db)
		.await?
	else {
		return Ok(Settlement::Busy);
	};
	if payment.lease_holder.as_deref() != Some(holder) {
		return Ok(Settlement::Busy);
	}
	let prepared = if payment.signature.is_some() {
		let Some(prepared) = stored(&payment) else {
			// A signature without its transaction cannot be resubmitted; it
			// can still be looked up, so it never gets a fresh transfer.
			eprintln!(
				"billing: Solana charge {} has a signature but no transaction",
				payment.id
			);
			release_lease(db, payment.id, holder).await?;
			return Ok(Settlement::Pending);
		};
		match chain.transfer_status(&prepared).await {
			Ok(TransferStatus::Confirmed) => {
				return finalize(db, &payment).await.map(Settlement::Confirmed);
			}
			Ok(TransferStatus::Failed) => {
				close_failed(db, &payment).await?;
				return Ok(Settlement::Failed);
			}
			Ok(TransferStatus::Pending) => prepared,
			Err(_) => {
				release_lease(db, payment.id, holder).await?;
				return Ok(Settlement::Pending);
			}
		}
	} else {
		let request = TransferRequest {
			subscription_address: payment.subscription_address.clone(),
			plan_address: rail.plan_address.to_owned(),
			subscriber_address: payment.subscriber_address.clone(),
			mint_address: rail.usdc_mint.to_owned(),
			amount_base_units: terms::AMOUNT_BASE_UNITS,
		};
		let Ok(prepared) = chain.prepare_transfer(&request).await else {
			// Nothing was signed or sent; the reservation is kept for a retry.
			release_lease(db, payment.id, holder).await?;
			return Ok(Settlement::Pending);
		};
		let Ok(block_height) = i64::try_from(prepared.last_valid_block_height) else {
			release_lease(db, payment.id, holder).await?;
			return Ok(Settlement::Pending);
		};
		// Stored before submission, and only while this worker still holds
		// the charge; otherwise nothing is sent.
		let persisted = SolanaBillingPayment::update()
			.filter(|t| {
				t.id.eq(payment.id)
					& t.lease_holder.eq(holder.to_owned())
					& t.status.eq(RESERVED.to_owned())
					& t.signature.is_null()
			})
			.set(|t| t.status, SUBMITTED.to_owned())
			.set(|t| t.signature, Some(prepared.signature.clone()))
			.set(
				|t| t.transaction_base64,
				Some(prepared.transaction_base64.clone()),
			)
			.set(|t| t.last_valid_block_height, Some(block_height))
			.run(db)
			.await?;
		if persisted != 1 {
			return Ok(Settlement::Busy);
		}
		prepared
	};
	match chain.send_transfer(&prepared).await {
		Ok(TransferStatus::Confirmed) => finalize(db, &payment).await.map(Settlement::Confirmed),
		Ok(TransferStatus::Failed) => {
			close_failed(db, &payment).await?;
			Ok(Settlement::Failed)
		}
		Ok(TransferStatus::Pending) | Err(_) => {
			release_lease(db, payment.id, holder).await?;
			Ok(Settlement::Pending)
		}
	}
}

async fn close_failed(db: &Db, payment: &SolanaBillingPayment) -> Result<(), ApiError> {
	SolanaBillingPayment::update()
		.filter(|t| t.id.eq(payment.id) & t.status.in_list(open_statuses()))
		.set(|t| t.status, FAILED.to_owned())
		.set(|t| t.open_key, None::<String>)
		.set(|t| t.lease_holder, None::<String>)
		.set(|t| t.lease_until, None::<Timestamp>)
		.run(db)
		.await?;
	Ok(())
}

/// Marks the charge confirmed and extends the entitlement to its period in
/// one transaction. The entitlement only moves forward: a period that has
/// already been extended past this charge's is left as it is.
async fn finalize(db: &Db, payment: &SolanaBillingPayment) -> Result<Entitlement, ApiError> {
	db.transaction(async |tx| {
		SolanaBillingPayment::update()
			.filter(|t| t.id.eq(payment.id) & t.status.in_list(open_statuses()))
			.set(|t| t.status, CONFIRMED.to_owned())
			.set(|t| t.open_key, None::<String>)
			.set(|t| t.lease_holder, None::<String>)
			.set(|t| t.lease_until, None::<Timestamp>)
			.run(tx)
			.await?;
		let external_id = payment.subscription_address.clone();
		let existing = Entitlement::query()
			.filter(|t| {
				t.source.eq(EntitlementSource::Solana.as_str().to_owned())
					& t.external_id.eq(external_id)
			})
			.first(tx)
			.await?;
		let Some(mut row) = existing else {
			return Ok(NewEntitlement {
				user_id: payment.user_id,
				source: EntitlementSource::Solana.as_str().to_owned(),
				external_id: payment.subscription_address.clone(),
				status: EntitlementStatus::Active.as_str().to_owned(),
				plan_id: None,
				current_period_start: payment.period_start,
				current_period_end: payment.period_end,
				provider_event_at: None,
			}
			.insert(tx)
			.await?);
		};
		if row.user_id != payment.user_id {
			eprintln!(
				"billing: confirmed Solana charge {} names another account",
				payment.id
			);
			return Err(belongs_to_another());
		}
		if row.current_period_end < payment.period_end {
			row.status = EntitlementStatus::Active.as_str().to_owned();
			row.current_period_start = payment.period_start;
			row.current_period_end = payment.period_end;
			row.plan_id = None;
			row.save(tx).await?;
		}
		Ok(row)
	})
	.await
}
