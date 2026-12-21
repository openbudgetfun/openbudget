//! Usage accounting for the built-in provider: per-call holds taken before
//! dispatch, settled once against the period that funded them or released,
//! pruned after a retention window, and the usage view the app shows.
//!
//! The built-in provider and the privacy enclave are metered against the
//! included allowance of the active plan period. Bring-your-own calls are
//! recorded at zero for display and never count.
//!
//! The document reader (`reader::meter::db::DbMeter`) and the privacy relay
//! (`private_ai::relay`) hold and settle here too, so one plan has one
//! allowance. Rows an earlier native reader meter left in its `active`
//! state still count as live holds until they expire.

use std::time::Duration as StdDuration;

use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Connection;
use openbudget_db::AgentConversation;
use openbudget_db::AgentProviderSettings;
use openbudget_db::AgentUsageRecord;
use openbudget_db::AgentUsageReservation;
use openbudget_db::Db;
use openbudget_db::Dialect;
use openbudget_db::Entitlement;
use openbudget_db::Id;
use openbudget_db::NewAgentUsageRecord;
use openbudget_db::NewAgentUsageReservation;
use openbudget_db::Statement;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use super::completions::CompletionUsage;
use super::context::CEILING_TOKENS;
use super::errors;
use super::pricing;
use crate::api::codec::ApiError;
use crate::billing::INCLUDED_AGENT_USAGE_MICRO_USD;

/// Provider request estimates. Settlement accepts separately bounded usage.
pub const MAX_ZEN_PROMPT_TOKENS: i64 = 1_000_000;
pub const MAX_ZEN_COMPLETION_TOKENS: i64 = 16_384;

/// Sealed privacy requests one person may have in flight at once.
pub const MAX_PRIVATE_HOLDS: usize = 4;

/// The hold for a sealed request when the relay cannot size it: $0.25.
pub const PRIVATE_RESERVATION_MICRO_USD: i64 = 250_000;

/// Longer than the reader's 210-second provider deadline.
pub const RESERVATION_LIFETIME_MINUTES: i64 = 5;

/// How long a finished attempt id stays for replay before pruning.
pub const RESERVATION_RETENTION_DAYS: i64 = 30;

/// Metered conversations needed before the view estimates how many are left.
pub const MIN_CONVERSATIONS_FOR_ESTIMATE: usize = 3;

/// How many of the most recent metered conversations the median reads.
pub const CONVERSATIONS_IN_MEDIAN: usize = 20;

/// Rows one prune transaction deletes.
pub const PRUNE_BATCH: usize = 1000;

/// Expired holds one sweep charges.
pub const EXPIRED_HOLD_BATCH: usize = 500;

/// The model recorded for an expired hold charged without a report.
pub const UNREPORTED_MODEL: &str = "unreported";

/// The live state of a hold. The reader's own meter writes `active`.
pub const RESERVED: &str = "reserved";
pub const SETTLED: &str = "settled";
pub const RELEASED: &str = "released";
const LIVE_STATES: [&str; 2] = [RESERVED, "active"];

/// Providers whose usage counts against the allowance.
const METERED_PROVIDERS: [&str; 2] = ["zen", "enclave"];

/// Uncached input and maximum output: the most one reader job can report.
#[must_use]
pub fn reader_reservation_micro_usd() -> i64 {
	pricing::cost_micro_usd(MAX_ZEN_PROMPT_TOKENS, 0, MAX_ZEN_COMPLETION_TOKENS).unwrap_or(i64::MAX)
}

/// The context estimator works in characters per token; four times its
/// ceiling leaves room for a byte-heavy prompt and provider tokenization.
#[must_use]
pub fn chat_reservation_micro_usd() -> i64 {
	#[allow(clippy::cast_possible_wrap)]
	let prompt = (CEILING_TOKENS * 4) as i64;
	pricing::cost_micro_usd(prompt, 0, MAX_ZEN_COMPLETION_TOKENS).unwrap_or(i64::MAX)
}

/// Caps active reader jobs across a renewal as well as within one period.
fn max_reader_holds() -> usize {
	let hold = reader_reservation_micro_usd();
	usize::try_from((INCLUDED_AGENT_USAGE_MICRO_USD + hold - 1) / hold).unwrap_or(1)
}

/// What a hold pays for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
	Chat,
	Reader,
	PrivateAi,
}

impl Purpose {
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Chat => "chat",
			Self::Reader => "reader",
			Self::PrivateAi => "privateAi",
		}
	}
}

/// Refusals specific to the reservation lifecycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReservationFailure {
	/// The reader refuses a person with their own provider.
	ByoRequired,
	/// An attempt id reused across owners or purposes, or a replay that
	/// does not match the settled charge.
	AttemptConflict,
	ReservationMissing,
}

/// Why a usage operation stopped.
#[derive(Debug)]
pub enum UsageError {
	Api(ApiError),
	Failure(ReservationFailure),
	/// Another chat call from this owner holds the allowance.
	ChatInFlight,
}

impl From<ApiError> for UsageError {
	fn from(error: ApiError) -> Self {
		Self::Api(error)
	}
}

impl From<openbudget_db::DbError> for UsageError {
	fn from(error: openbudget_db::DbError) -> Self {
		Self::Api(error.into())
	}
}

impl From<UsageError> for ApiError {
	fn from(error: UsageError) -> Self {
		match error {
			UsageError::Api(error) => error,
			UsageError::Failure(_) | UsageError::ChatInFlight => {
				ApiError::internal("Agent usage could not be recorded.")
			}
		}
	}
}

type Result<T, E = UsageError> = std::result::Result<T, E>;

/// Serializes metering per owner and per attempt id. Postgres takes
/// transaction advisory locks; SQLite serializes writers, so reserving its
/// write lock first is enough.
async fn lock(tx: &openbudget_db::Tx, key: &str) -> Result<()> {
	let statement = match tx.dialect() {
		Dialect::Postgres => Statement {
			sql: "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))".into(),
			args: vec![openbudget_db::Value::Text(key.to_owned())],
		},
		_ => Statement {
			sql: "UPDATE agent_usage_reservation SET state=state WHERE 0".into(),
			args: vec![],
		},
	};
	tx.execute(statement).await?;
	Ok(())
}

/// The advisory lock key that serializes one owner's metering. Account
/// deletion takes it first too.
pub(crate) fn owner_lock_key(user_id: Id<AuthAccount>) -> String {
	format!("agent-usage-owner:{user_id}")
}

async fn lock_owner(tx: &openbudget_db::Tx, user_id: Id<AuthAccount>) -> Result<bool> {
	lock(tx, &owner_lock_key(user_id)).await?;
	// The auth pack's account table is not readable from an app connection.
	// Account deletion takes this same lock before it erases anything, so a
	// reserve, settle or release either finishes before the deletion starts
	// or runs after it: then the hold is gone with the account, a settle
	// answers that the reservation is missing, and a reserve finds no plan
	// (its foreign key would refuse the row in any case).
	Ok(true)
}

/// Total metered spend overlapping the entitlement's period, or all
/// metered spend without one. Legacy rows carry no period and count by
/// creation time.
pub async fn metered_micro_usd(
	connection: &impl openbudget_db::Read,
	user_id: Id<AuthAccount>,
	entitlement: Option<&Entitlement>,
) -> Result<i64, ApiError> {
	let rows = AgentUsageRecord::query()
		.filter(|r| r.user_id.eq(user_id) & r.provider.in_list(METERED_PROVIDERS.map(str::to_owned).to_vec()))
		.all(connection)
		.await?;
	Ok(rows
		.iter()
		.filter(|r| match entitlement {
			None => true,
			Some(e) => match (r.allowance_period_start, r.allowance_period_end) {
				(None, _) | (_, None) => r.created_at >= e.current_period_start,
				(Some(start), Some(end)) => end > e.current_period_start && start < e.current_period_end,
			},
		})
		.map(|r| r.cost_micro_usd)
		.sum())
}

fn remaining_after_spend(spent: i64) -> Result<i64, ApiError> {
	let remaining = INCLUDED_AGENT_USAGE_MICRO_USD - spent;
	if remaining <= 0 {
		return Err(errors::allowance_exhausted());
	}
	Ok(remaining)
}

/// A preflight for chat before it creates a conversation or stores a
/// message. Admission itself happens in [`reserve`] just before dispatch.
///
/// # Errors
///
/// `AgentAllowanceExhaustedException` when nothing is left.
pub async fn require_chat_allowance(db: &Db, user_id: Id<AuthAccount>, entitlement: &Entitlement) -> Result<(), ApiError> {
	remaining_after_spend(metered_micro_usd(db, user_id, Some(entitlement)).await?)?;
	Ok(())
}

/// Records a bring-your-own call for display, at zero cost.
///
/// # Errors
///
/// When the row cannot be written.
pub async fn record_byo(
	db: &Db,
	user_id: Id<AuthAccount>,
	conversation_id: Id<AgentConversation>,
	model: &str,
	usage: CompletionUsage,
) -> Result<AgentUsageRecord, ApiError> {
	Ok(NewAgentUsageRecord {
		user_id,
		conversation_id: Some(conversation_id),
		provider: "byo".to_owned(),
		model: model.to_owned(),
		prompt_tokens: usage.prompt_tokens,
		cached_tokens: usage.cached_tokens,
		completion_tokens: usage.completion_tokens,
		cost_micro_usd: 0,
		allowance_period_start: None,
		allowance_period_end: None,
	}
	.insert(db)
	.await?)
}

async fn find_attempt(
	tx: &openbudget_db::Tx,
	attempt_id: Uuid,
	user_id: Id<AuthAccount>,
	purpose: Purpose,
) -> Result<Option<AgentUsageReservation>> {
	let row = AgentUsageReservation::query()
		.filter(|r| r.attempt_id.eq(attempt_id))
		.first(tx)
		.await?;
	if let Some(row) = &row
		&& (row.user_id != user_id || row.purpose != purpose.as_str())
	{
		return Err(UsageError::Failure(ReservationFailure::AttemptConflict));
	}
	Ok(row)
}

struct LiveHolds {
	period_micro_usd: i64,
	chat: usize,
	reader: usize,
	private: usize,
}

async fn live_holds(
	tx: &openbudget_db::Tx,
	user_id: Id<AuthAccount>,
	entitlement: &Entitlement,
	at: DateTime<Utc>,
) -> Result<LiveHolds> {
	let rows = AgentUsageReservation::query()
		.filter(|r| {
			r.user_id.eq(user_id) & r.state.in_list(LIVE_STATES.map(str::to_owned).to_vec()) & r.expires_at.gt(at)
		})
		.all(tx)
		.await?;
	let count = |purpose: Purpose| rows.iter().filter(|r| r.purpose == purpose.as_str()).count();
	Ok(LiveHolds {
		period_micro_usd: rows
			.iter()
			.filter(|r| r.period_start < entitlement.current_period_end && r.period_end > entitlement.current_period_start)
			.map(|r| r.reserved_micro_usd)
			.sum(),
		chat: count(Purpose::Chat),
		reader: count(Purpose::Reader),
		private: count(Purpose::PrivateAi),
	})
}

/// Holds allowance before dispatch. Replaying an attempt returns its row.
///
/// A [`Purpose::PrivateAi`] hold is `hold_micro_usd`, the most the sealed
/// request can cost, capped by what is left. As on the earlier server, any
/// positive balance allows one more call, charged what it actually cost,
/// so the last call of a period can spend past the allowance; reader holds
/// never block chat.
///
/// # Errors
///
/// `EntitlementRequiredException` without a plan,
/// `AgentAllowanceExhaustedException` when nothing is left,
/// [`UsageError::ChatInFlight`] while another chat call holds the
/// allowance, and the lifecycle refusals.
pub async fn reserve(
	db: &Db,
	attempt_id: Uuid,
	user_id: Id<AuthAccount>,
	purpose: Purpose,
	hold_micro_usd: Option<i64>,
	now: DateTime<Utc>,
) -> Result<AgentUsageReservation> {
	let tx = db.begin().await?;
	if !lock_owner(&tx, user_id).await? {
		return Err(UsageError::Api(crate::billing::entitlement_required()));
	}
	lock(&tx, &format!("agent-usage-attempt:{attempt_id}")).await?;
	if let Some(existing) = find_attempt(&tx, attempt_id, user_id, purpose).await? {
		tx.commit().await?;
		return Ok(existing);
	}
	if purpose == Purpose::Reader
		&& AgentProviderSettings::query().filter(|s| s.user_id.eq(user_id)).count(&tx).await? > 0
	{
		return Err(UsageError::Failure(ReservationFailure::ByoRequired));
	}
	let entitlement = crate::billing::require_active(&tx, user_id, now).await?;
	let spent = metered_micro_usd(&tx, user_id, Some(&entitlement)).await?;
	let balance = remaining_after_spend(spent)?;
	let holds = live_holds(&tx, user_id, &entitlement, now).await?;
	let reserved = match purpose {
		Purpose::Chat => {
			if holds.chat > 0 {
				return Err(UsageError::ChatInFlight);
			}
			balance.min(chat_reservation_micro_usd())
		}
		Purpose::PrivateAi => {
			let remaining = balance - holds.period_micro_usd;
			if holds.private >= MAX_PRIVATE_HOLDS || remaining <= 0 {
				return Err(errors::allowance_exhausted().into());
			}
			remaining.min(hold_micro_usd.unwrap_or(PRIVATE_RESERVATION_MICRO_USD).max(1))
		}
		Purpose::Reader => {
			let remaining = balance - holds.period_micro_usd;
			let hold = reader_reservation_micro_usd();
			if holds.reader >= max_reader_holds() || remaining <= 0 || (remaining < hold && holds.period_micro_usd > 0) {
				return Err(errors::allowance_exhausted().into());
			}
			remaining.min(hold)
		}
	};
	let row = NewAgentUsageReservation {
		attempt_id,
		user_id,
		purpose: purpose.as_str().to_owned(),
		period_start: entitlement.current_period_start,
		period_end: entitlement.current_period_end,
		reserved_micro_usd: reserved,
		state: RESERVED.to_owned(),
		reserved_at: now,
		expires_at: now + Duration::minutes(RESERVATION_LIFETIME_MINUTES),
		usage_record_id: None,
	}
	.insert(&tx)
	.await?;
	tx.commit().await?;
	Ok(row)
}

/// Waits for an earlier chat call from this owner to finish or expire, then
/// holds allowance; actual spend is read again after every wait.
///
/// # Errors
///
/// As [`reserve`], except that a chat in flight is waited out.
pub async fn reserve_chat(db: &Db, attempt_id: Uuid, user_id: Id<AuthAccount>) -> Result<AgentUsageReservation> {
	loop {
		match reserve(db, attempt_id, user_id, Purpose::Chat, None, Utc::now()).await {
			Err(UsageError::ChatInFlight) => tokio::time::sleep(StdDuration::from_millis(250)).await,
			other => return other,
		}
	}
}

/// What one settlement charges.
#[derive(Clone, Debug)]
pub struct Charge<'a> {
	pub usage: CompletionUsage,
	pub conversation_id: Option<Id<AgentConversation>>,
	/// `zen` unless the privacy enclave reports its own cost.
	pub provider: &'a str,
	pub model: Option<&'a str>,
	/// The cost to record. The built-in provider is priced here when this is
	/// `None`; an expired hold is charged its reserved amount.
	pub cost_micro_usd: Option<i64>,
}

impl Charge<'_> {
	#[must_use]
	pub fn zen(usage: CompletionUsage, conversation_id: Option<Id<AgentConversation>>) -> Self {
		Charge {
			usage,
			conversation_id,
			provider: "zen",
			model: None,
			cost_micro_usd: None,
		}
	}
}

/// Charges a completion once, in the period that funded its hold.
/// Settling again with the same token counts returns the settled row.
///
/// # Errors
///
/// [`ReservationFailure::ReservationMissing`] without a hold and
/// [`ReservationFailure::AttemptConflict`] for a released hold or a replay
/// with other counts.
pub async fn settle(
	db: &Db,
	attempt_id: Uuid,
	user_id: Id<AuthAccount>,
	purpose: Purpose,
	charge: Charge<'_>,
	now: DateTime<Utc>,
) -> Result<AgentUsageReservation> {
	settle_once(db, attempt_id, user_id, purpose, charge, now).await.map(|(row, _)| row)
}

/// As [`settle`], and whether this call wrote the charge (`false` for a
/// replay of a charge already recorded). The hold is read again under the
/// owner's lock in the transaction that charges it, so of several calls
/// racing to settle one hold exactly one returns `true`.
///
/// # Errors
///
/// As [`settle`].
pub async fn settle_once(
	db: &Db,
	attempt_id: Uuid,
	user_id: Id<AuthAccount>,
	purpose: Purpose,
	charge: Charge<'_>,
	now: DateTime<Utc>,
) -> Result<(AgentUsageReservation, bool)> {
	let tx = db.begin().await?;
	if !lock_owner(&tx, user_id).await? {
		return Err(UsageError::Failure(ReservationFailure::ReservationMissing));
	}
	let Some(mut reservation) = find_attempt(&tx, attempt_id, user_id, purpose).await? else {
		return Err(UsageError::Failure(ReservationFailure::ReservationMissing));
	};
	if reservation.state == SETTLED {
		let record = match reservation.usage_record_id {
			Some(id) => AgentUsageRecord::query().filter(|r| r.id.eq(id)).first(&tx).await?,
			None => None,
		};
		let same = record.is_some_and(|r| {
			r.prompt_tokens == charge.usage.prompt_tokens
				&& r.cached_tokens == charge.usage.cached_tokens
				&& r.completion_tokens == charge.usage.completion_tokens
		});
		if !same {
			return Err(UsageError::Failure(ReservationFailure::AttemptConflict));
		}
		tx.commit().await?;
		return Ok((reservation, false));
	}
	if reservation.state == RELEASED {
		return Err(UsageError::Failure(ReservationFailure::AttemptConflict));
	}
	// A deleted conversation can no longer own the record, but the provider
	// has already billed this user: keep the charge as ungrouped usage.
	let conversation_id = match charge.conversation_id {
		Some(id) => AgentConversation::query().filter(|c| c.id.eq(id)).first(&tx).await?.map(|c| c.id),
		None => None,
	};
	let cost = match charge.provider {
		"zen" => match charge.cost_micro_usd {
			Some(cost) => cost,
			None => charge
				.usage
				.cost_micro_usd()
				.map_err(|_| errors::provider_failed("The provider reported invalid usage."))?,
		},
		"enclave" => charge.cost_micro_usd.unwrap_or(0),
		_ => 0,
	};
	let record = NewAgentUsageRecord {
		user_id,
		conversation_id,
		provider: charge.provider.to_owned(),
		model: charge.model.unwrap_or(pricing::ZEN_MODEL).to_owned(),
		prompt_tokens: charge.usage.prompt_tokens,
		cached_tokens: charge.usage.cached_tokens,
		completion_tokens: charge.usage.completion_tokens,
		cost_micro_usd: cost,
		allowance_period_start: Some(reservation.period_start),
		allowance_period_end: Some(reservation.period_end),
	}
	.insert(&tx)
	.await?;
	reservation.state = SETTLED.to_owned();
	reservation.usage_record_id = Some(record.id);
	let _ = now;
	reservation.save(&tx).await?;
	tx.commit().await?;
	Ok((reservation, true))
}

/// Discards an unused hold without affecting a completed charge.
///
/// # Errors
///
/// [`ReservationFailure::ReservationMissing`] without a hold.
pub async fn release(db: &Db, attempt_id: Uuid, user_id: Id<AuthAccount>, purpose: Purpose) -> Result<AgentUsageReservation> {
	let tx = db.begin().await?;
	if !lock_owner(&tx, user_id).await? {
		return Err(UsageError::Failure(ReservationFailure::ReservationMissing));
	}
	let Some(mut reservation) = find_attempt(&tx, attempt_id, user_id, purpose).await? else {
		return Err(UsageError::Failure(ReservationFailure::ReservationMissing));
	};
	if reservation.state != RESERVED {
		tx.commit().await?;
		return Ok(reservation);
	}
	reservation.state = RELEASED.to_owned();
	reservation.save(&tx).await?;
	tx.commit().await?;
	Ok(reservation)
}

/// Charges privacy and reader holds that expired unsettled at their whole
/// reserved amount, so work the provider may have done is never free: a
/// call whose settlement kept failing, or a reader job that reported no
/// usage. Chat holds are not swept: a chat turn settles or releases its own
/// hold before it answers.
///
/// Each hold is charged through [`settle`], under the owner's lock and only
/// while still reserved, so a sweep racing a late settlement, or another
/// sweep, charges it once. Returns how many holds this run itself charged:
/// a hold another call charged first is not counted.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn charge_expired_holds(db: &Db, now: DateTime<Utc>) -> Result<usize, ApiError> {
	let expired = AgentUsageReservation::query()
		.filter(|r| {
			r.state.eq(RESERVED.to_owned())
				& r.expires_at.lt(now)
				& r.purpose.in_list(vec![Purpose::PrivateAi.as_str().to_owned(), Purpose::Reader.as_str().to_owned()])
		})
		.order_by(|r| r.expires_at.asc())
		.limit(EXPIRED_HOLD_BATCH as u64)
		.all(db)
		.await?;
	let mut charged = 0;
	for hold in expired {
		let purpose = if hold.purpose == Purpose::PrivateAi.as_str() {
			Purpose::PrivateAi
		} else {
			Purpose::Reader
		};
		let charge = Charge {
			usage: CompletionUsage::default(),
			conversation_id: None,
			provider: if purpose == Purpose::PrivateAi { "enclave" } else { "zen" },
			model: Some(UNREPORTED_MODEL),
			cost_micro_usd: Some(hold.reserved_micro_usd),
		};
		// The list was read before waiting on the owner's lock; `settle_once`
		// reads the hold again under it and says whether this call charged.
		match settle_once(db, hold.attempt_id, hold.user_id, purpose, charge, now).await {
			Ok((_, true)) => charged += 1,
			// Settled or released meanwhile, by its call or another sweep.
			Ok((_, false)) | Err(UsageError::Failure(_) | UsageError::ChatInFlight) => {}
			Err(UsageError::Api(error)) => return Err(error),
		}
	}
	Ok(charged)
}

/// Removes attempt ids that expired more than the retention window ago, in
/// bounded transactions. Charges stay: only the hold rows go.
///
/// # Errors
///
/// When the database cannot be written.
pub async fn prune_reservations(db: &Db, now: DateTime<Utc>) -> Result<u64, ApiError> {
	let cutoff = now - Duration::days(RESERVATION_RETENTION_DAYS);
	let mut total = 0;
	loop {
		let tx = db.begin().await?;
		let batch = AgentUsageReservation::query()
			.filter(|r| r.expires_at.lt(cutoff))
			.order_by(|r| r.expires_at.asc())
			.limit(PRUNE_BATCH as u64)
			.all(&tx)
			.await?;
		let count = batch.len();
		for row in batch {
			row.destroy(&tx).await?;
		}
		tx.commit().await?;
		total += count as u64;
		if count < PRUNE_BATCH {
			return Ok(total);
		}
	}
}

/// The total metered cost of each of the user's most recent built-in
/// conversations, newest first, at most [`CONVERSATIONS_IN_MEDIAN`]. A
/// deleted conversation keeps its rows without a conversation, so it no
/// longer counts.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn recent_conversation_costs(db: &Db, user_id: Id<AuthAccount>) -> Result<Vec<i64>, ApiError> {
	let rows = AgentUsageRecord::query()
		.filter(|r| r.user_id.eq(user_id) & r.provider.eq("zen".to_owned()))
		.all(db)
		.await?;
	let mut groups: std::collections::HashMap<Id<AgentConversation>, (i64, DateTime<Utc>)> =
		std::collections::HashMap::new();
	for row in rows {
		let Some(conversation) = row.conversation_id else { continue };
		let entry = groups.entry(conversation).or_insert((0, row.created_at));
		entry.0 += row.cost_micro_usd;
		entry.1 = entry.1.max(row.created_at);
	}
	let mut ordered: Vec<_> = groups.into_iter().collect();
	ordered.sort_by(|(a_id, (_, a_at)), (b_id, (_, b_at))| b_at.cmp(a_at).then_with(|| b_id.uuid().cmp(&a_id.uuid())));
	Ok(ordered.into_iter().take(CONVERSATIONS_IN_MEDIAN).map(|(_, (cost, _))| cost).collect())
}

/// About how many typical conversations `remaining` covers, or `None` with
/// fewer than three conversations or a typical conversation that costs
/// nothing. "Typical" is the median, the floored mean of the two middle
/// costs for an even count; the result rounds down.
#[must_use]
pub fn conversations_left(costs: &[i64], remaining: i64) -> Option<i64> {
	if costs.len() < MIN_CONVERSATIONS_FOR_ESTIMATE {
		return None;
	}
	let mut sorted = costs.to_vec();
	sorted.sort_unstable();
	let n = sorted.len();
	let median = if n % 2 == 1 {
		sorted[n / 2]
	} else {
		(sorted[n / 2 - 1] + sorted[n / 2]).div_euclid(2)
	};
	if median <= 0 {
		return None;
	}
	Some(if remaining <= 0 { 0 } else { remaining / median })
}

/// How much of this period's allowance the user has left.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn view(db: &Db, user_id: Id<AuthAccount>, now: DateTime<Utc>) -> Result<Value, ApiError> {
	let byo = AgentProviderSettings::query().filter(|s| s.user_id.eq(user_id)).first(db).await?;
	let entitlement = crate::billing::active_for(db, user_id, now).await?;
	let period_end = entitlement.as_ref().map(|e| e.current_period_end.to_rfc3339());
	if byo.is_some() {
		return Ok(json!({
			"provider": "byo",
			"allowanceMicroUsd": 0,
			"usedMicroUsd": 0,
			"periodEnd": period_end,
			"conversationsLeft": null,
		}));
	}
	let used = metered_micro_usd(db, user_id, entitlement.as_ref()).await?;
	let left = conversations_left(&recent_conversation_costs(db, user_id).await?, INCLUDED_AGENT_USAGE_MICRO_USD - used);
	Ok(json!({
		"provider": "zen",
		"allowanceMicroUsd": INCLUDED_AGENT_USAGE_MICRO_USD,
		"usedMicroUsd": used,
		"periodEnd": period_end,
		"conversationsLeft": left,
	}))
}
