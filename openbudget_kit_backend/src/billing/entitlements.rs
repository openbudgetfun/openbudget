//! Reads and records paid subscriptions.
//!
//! Payment rails (Stripe, RevenueCat, Solana) call [`record`] when their
//! webhooks or collectors learn about a change. Features that need a paid
//! plan call [`active_for`], [`require_active`] or [`includes_privacy`].

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::BillingEvent;
use openbudget_db::Connection;
use openbudget_db::Db;
use openbudget_db::Entitlement;
use openbudget_db::Id;
use openbudget_db::NewBillingEvent;
use openbudget_db::NewEntitlement;
use openbudget_db::Read;
use openbudget_db::Timestamp;
use openbudget_db::Tx;
use serde::Serialize;

use super::errors;
use super::plan::PRIVATE_PLAN_ID;
use crate::api::codec::ApiError;

/// The payment rail that granted an entitlement. Stored by name, as the old
/// server did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntitlementSource {
	Stripe,
	AppStore,
	PlayStore,
	Solana,
}

impl EntitlementSource {
	/// The stored and wire name.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Stripe => "stripe",
			Self::AppStore => "appStore",
			Self::PlayStore => "playStore",
			Self::Solana => "solana",
		}
	}

	/// Reads a stored name.
	#[must_use]
	pub fn parse(name: &str) -> Option<Self> {
		match name {
			"stripe" => Some(Self::Stripe),
			"appStore" => Some(Self::AppStore),
			"playStore" => Some(Self::PlayStore),
			"solana" => Some(Self::Solana),
			_ => None,
		}
	}
}

/// Where a subscription is in its lifecycle on its payment rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntitlementStatus {
	/// Paid through the end of the current period.
	Active,
	/// A renewal failed and the rail is retrying; access continues meanwhile.
	PastDue,
	/// The subscriber cancelled; access continues until the period ends.
	Canceled,
	/// The period ended without renewal; no access.
	Expired,
}

impl EntitlementStatus {
	/// The stored and wire name.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Active => "active",
			Self::PastDue => "pastDue",
			Self::Canceled => "canceled",
			Self::Expired => "expired",
		}
	}

	/// Reads a stored name.
	#[must_use]
	pub fn parse(name: &str) -> Option<Self> {
		match name {
			"active" => Some(Self::Active),
			"pastDue" => Some(Self::PastDue),
			"canceled" => Some(Self::Canceled),
			"expired" => Some(Self::Expired),
			_ => None,
		}
	}
}

/// Statuses that still grant access until the period ends.
const GRANTING: [EntitlementStatus; 3] = [
	EntitlementStatus::Active,
	EntitlementStatus::PastDue,
	EntitlementStatus::Canceled,
];

/// Statuses whose subscription will charge again.
const RENEWING: [EntitlementStatus; 2] = [EntitlementStatus::Active, EntitlementStatus::PastDue];

fn names(statuses: &[EntitlementStatus]) -> Vec<String> {
	statuses.iter().map(|s| s.as_str().to_owned()).collect()
}

/// One rail's parsed subscription state, ready for [`record`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubscriptionUpdate {
	pub user_id: Id<AuthAccount>,
	pub source: EntitlementSource,
	/// The rail's subscription id: a Stripe subscription, a store's original
	/// transaction, or a Solana subscription account address.
	pub external_id: String,
	pub status: EntitlementStatus,
	pub current_period_start: Timestamp,
	pub current_period_end: Timestamp,
	/// The plan the rail reported, when it named a known one. `None` is Plus.
	pub plan_id: Option<String>,
}

/// Returns the entitlement that grants access at `now`, or `None`.
///
/// When several rails grant access, the one whose period ends last wins.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn active_for(
	db: &impl Read,
	user_id: Id<AuthAccount>,
	now: Timestamp,
) -> Result<Option<Entitlement>, ApiError> {
	let granting = names(&GRANTING);
	Ok(Entitlement::query()
		.filter(|t| {
			t.user_id.eq(user_id) & t.status.in_list(granting) & t.current_period_end.gt(now)
		})
		.order_by(|t| t.current_period_end.desc())
		.limit(1)
		.first(db)
		.await?)
}

/// Returns the granting entitlement for `user_id`.
///
/// # Errors
///
/// `EntitlementRequiredException` when the person has none.
pub async fn require_active(
	db: &impl Read,
	user_id: Id<AuthAccount>,
	now: Timestamp,
) -> Result<Entitlement, ApiError> {
	active_for(db, user_id, now)
		.await?
		.ok_or_else(errors::entitlement_required)
}

/// Whether `user_id` holds a plan at `now` that includes privacy mode.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn includes_privacy(
	db: &impl Read,
	user_id: Id<AuthAccount>,
	now: Timestamp,
) -> Result<bool, ApiError> {
	let granting = names(&GRANTING);
	let count = Entitlement::query()
		.filter(|t| {
			t.user_id.eq(user_id)
				& t.status.in_list(granting)
				& t.current_period_end.gt(now)
				& t.plan_id.eq(PRIVATE_PLAN_ID.to_owned())
		})
		.count(db)
		.await?;
	Ok(count > 0)
}

/// Whether `user_id` has a subscription that will charge again (active or
/// past due). A cancelled plan running to the end of its period does not
/// count. Account deletion refuses while this is true.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn has_renewing_subscription(
	db: &impl Read,
	user_id: Id<AuthAccount>,
) -> Result<bool, ApiError> {
	let renewing = names(&RENEWING);
	let count = Entitlement::query()
		.filter(|t| t.user_id.eq(user_id) & t.status.in_list(renewing))
		.count(db)
		.await?;
	Ok(count > 0)
}

/// The subscription from `source` that will charge `user_id` again.
///
/// # Errors
///
/// When the database cannot be read.
pub(crate) async fn renewing_from(
	db: &impl Read,
	user_id: Id<AuthAccount>,
	source: EntitlementSource,
) -> Result<Option<Entitlement>, ApiError> {
	let renewing = names(&RENEWING);
	Ok(Entitlement::query()
		.filter(|t| {
			t.user_id.eq(user_id)
				& t.source.eq(source.as_str().to_owned())
				& t.status.in_list(renewing)
		})
		.order_by(|t| t.current_period_end.desc())
		.limit(1)
		.first(db)
		.await?)
}

/// Creates or updates the row for one rail subscription.
///
/// Idempotent: replaying the same event writes the same values. Every rail
/// names the plan on every event, so an update without one is Plus and a move
/// from Private to Plus takes privacy away.
///
/// # Errors
///
/// `ValidationException` for an empty external id or a period that does not
/// end after it starts; `ForbiddenException` when the subscription already
/// belongs to someone else.
pub async fn record(db: &Db, update: &SubscriptionUpdate) -> Result<Entitlement, ApiError> {
	validate(update)?;
	db.transaction(async |tx| apply(tx, update, None).await)
		.await
}

/// One provider webhook delivery: its provider, its unique id and when the
/// provider created it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderEvent {
	pub provider: &'static str,
	pub id: String,
	pub created_at: Timestamp,
}

/// What [`record_event`] did with a delivery.
#[derive(Clone)]
pub enum EventOutcome {
	/// The update was applied.
	Applied(Entitlement),
	/// This event id was applied before; nothing changed.
	Duplicate,
	/// A newer event was already applied to the subscription; nothing changed.
	Stale,
}

enum EventFailure {
	Api(ApiError),
	Duplicate,
}

impl From<openbudget_db::DbError> for EventFailure {
	fn from(error: openbudget_db::DbError) -> Self {
		Self::Api(error.into())
	}
}

impl From<ApiError> for EventFailure {
	fn from(error: ApiError) -> Self {
		Self::Api(error)
	}
}

/// Records a webhook delivery: the event id is stored with the change in one
/// transaction, a redelivered id changes nothing, and an event created before
/// the one already applied to the subscription changes nothing, so a late
/// cancellation cannot undo a renewal and a late activation cannot restore
/// access.
///
/// # Errors
///
/// As [`record`].
pub async fn record_event(
	db: &Db,
	update: &SubscriptionUpdate,
	event: &ProviderEvent,
) -> Result<EventOutcome, ApiError> {
	validate(update)?;
	if event.id.is_empty() {
		return Err(ApiError::validation("The event has no id"));
	}
	let outcome = db
		.transaction(async |tx| {
			let provider = event.provider.to_owned();
			let event_id = event.id.clone();
			let seen = BillingEvent::query()
				.filter(|t| t.provider.eq(provider) & t.event_id.eq(event_id))
				.count(tx)
				.await?;
			if seen > 0 {
				return Err(EventFailure::Duplicate);
			}
			match (NewBillingEvent {
				provider: event.provider.to_owned(),
				event_id: event.id.clone(),
			})
			.insert(tx)
			.await
			{
				Ok(_) => {}
				// A concurrent delivery of the same event stored it first.
				Err(openbudget_db::DbError::Conflict { .. }) => return Err(EventFailure::Duplicate),
				Err(error) => return Err(error.into()),
			}
			let source = update.source.as_str().to_owned();
			let external_id = update.external_id.clone();
			let newer = Entitlement::query()
				.filter(|t| {
					t.source.eq(source)
						& t.external_id.eq(external_id)
						& t.provider_event_at.gt(event.created_at)
				})
				.count(tx)
				.await?;
			if newer > 0 {
				// Keep the event id so a redelivery is answered the same way.
				return Ok(EventOutcome::Stale);
			}
			Ok(EventOutcome::Applied(
				apply(tx, update, Some(event.created_at)).await?,
			))
		})
		.await;
	match outcome {
		Ok(outcome) => Ok(outcome),
		Err(EventFailure::Duplicate) => Ok(EventOutcome::Duplicate),
		Err(EventFailure::Api(error)) => Err(error),
	}
}

fn validate(update: &SubscriptionUpdate) -> Result<(), ApiError> {
	if update.external_id.is_empty() {
		return Err(ApiError::validation("externalId must not be empty"));
	}
	if update.current_period_end <= update.current_period_start {
		return Err(ApiError::validation(
			"currentPeriodEnd must follow the start",
		));
	}
	Ok(())
}

/// Creates or updates the row inside an open transaction. `event_at` is
/// stored when a webhook event caused the change.
pub(crate) async fn apply(
	tx: &Tx,
	update: &SubscriptionUpdate,
	event_at: Option<Timestamp>,
) -> Result<Entitlement, ApiError> {
	let source = update.source.as_str().to_owned();
	let external_id = update.external_id.clone();
	let existing = Entitlement::query()
		.filter(|t| t.source.eq(source) & t.external_id.eq(external_id))
		.first(tx)
		.await?;
	let Some(mut row) = existing else {
		let row = NewEntitlement {
			user_id: update.user_id,
			source: update.source.as_str().to_owned(),
			external_id: update.external_id.clone(),
			status: update.status.as_str().to_owned(),
			plan_id: update.plan_id.clone(),
			current_period_start: update.current_period_start,
			current_period_end: update.current_period_end,
			provider_event_at: event_at,
		}
		.insert(tx)
		.await?;
		return Ok(row);
	};
	if row.user_id != update.user_id {
		return Err(ApiError::forbidden(
			"This subscription belongs to a different user",
		));
	}
	row.status = update.status.as_str().to_owned();
	row.current_period_start = update.current_period_start;
	row.current_period_end = update.current_period_end;
	row.plan_id = update.plan_id.clone();
	if event_at.is_some() {
		row.provider_event_at = event_at;
	}
	row.save(tx).await?;
	Ok(row)
}

/// Sets the status of a rail subscription, but only while its period still
/// ends at `period_end` and it still renews. A status computed for a period
/// that has since been renewed changes nothing. Returns whether it changed.
///
/// # Errors
///
/// When the database cannot be written.
pub(crate) async fn set_status_for_period(
	db: &impl Connection,
	source: EntitlementSource,
	external_id: &str,
	period_end: Timestamp,
	status: EntitlementStatus,
) -> Result<bool, ApiError> {
	let renewing = names(&RENEWING);
	let external_id = external_id.to_owned();
	let changed = Entitlement::update()
		.filter(|t| {
			t.source.eq(source.as_str().to_owned())
				& t.external_id.eq(external_id)
				& t.current_period_end.eq(period_end)
				& t.status.in_list(renewing)
		})
		.set(|t| t.status, status.as_str().to_owned())
		.run(db)
		.await?;
	Ok(changed > 0)
}

/// The wire shape of an entitlement, matching the old protocol's fields.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntitlementView {
	pub id: String,
	pub user_id: String,
	pub source: String,
	pub external_id: String,
	pub status: String,
	pub plan_id: Option<String>,
	pub current_period_start: Timestamp,
	pub current_period_end: Timestamp,
	pub created_at: Timestamp,
	pub updated_at: Timestamp,
}

impl From<&Entitlement> for EntitlementView {
	fn from(row: &Entitlement) -> Self {
		Self {
			id: row.id.to_string(),
			user_id: row.user_id.to_string(),
			source: row.source.clone(),
			external_id: row.external_id.clone(),
			status: row.status.clone(),
			plan_id: row.plan_id.clone(),
			current_period_start: row.current_period_start,
			current_period_end: row.current_period_end,
			created_at: row.created_at,
			updated_at: row.updated_at,
		}
	}
}
