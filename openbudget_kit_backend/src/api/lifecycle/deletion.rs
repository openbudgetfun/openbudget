//! Account deletion, ported from the earlier server's
//! `AccountDeletionService`.
//!
//! Everything happens in the one transaction `leptoskit_auth` opens to
//! delete the account: [`AccountErasure`] runs first inside it and removes
//! what the account's own cascades cannot reach, then the library deletes
//! the account row, whose foreign keys take the rest. A failure anywhere
//! rolls the whole deletion back, so the account stays usable and a retry
//! starts again from the beginning.
//!
//! Order inside the transaction:
//!
//! 0. Take the Money guide's usage lock for the person, the lock each of a
//!    turn's metering steps (reserve, settle, release) takes in its own
//!    short transaction, so none of those steps is part way through. The
//!    lock is not held across the model provider's call: a turn whose call
//!    is running when the deletion commits still costs what it costs, and
//!    its later settle finds the reservation gone and records nothing.
//! 1. Lock every budget the person owns (`FOR UPDATE`, so no row can be added
//!    to it) or belongs to (`FOR NO KEY UPDATE`, so a write they started
//!    there finishes first and a later one re-checks their role and finds
//!    none), in id order, the order every budget write takes.
//! 2. Lock the account row, so nothing new can name the person, and re-read
//!    the budgets in case one was created or joined in between.
//! 3. Refuse while a subscription renews, with its rows locked so a renewal
//!    cannot land in between, or while a checkout started recently may
//!    still complete (see [`renewing`] and [`checkout_open`]).
//! 4. Remove the person's name from invitations and memberships in other
//!    people's budgets.
//! 5. Erase each owned budget as `entity/delete` does
//!    ([`super::budget::erase_budget`]): queue its bank revocations, remove
//!    its stored files and saved views, then its rows.
//!
//! The request goes through `Auth::delete_own_account`, which first asks
//! for a recent sign-in (or a recent second factor on an account with one)
//! and refuses a session an operator opened as the person. A direct
//! `Auth::delete_account` call skips that check but still runs the erasure.
//!
//! After the commit the linked banks are disconnected at the provider and
//! the person's confirmed address is told the account was deleted. A
//! provider that is down leaves the revocation queued for the hourly retry
//! job; it never holds up or undoes the deletion.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;

use axum::http::HeaderMap;
use axum::http::StatusCode;
use leptoskit_auth::Account as AuthAccount;
use leptoskit_auth::AuthError;
use leptoskit_auth::SignedIn;
use openbudget_db::DbError;
use openbudget_db::Dialect;
use openbudget_db::Entitlement;
use openbudget_db::Entity;
use openbudget_db::EntityInvite;
use openbudget_db::EntityMember;
use openbudget_db::Id;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::StripeCheckout;
use openbudget_db::Tx;
use openbudget_db::Value;
use uuid::Uuid;

use crate::api::auth::request_info_from_headers;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::billing::EntitlementStatus;

/// What the person is told while a subscription renews: the payment rail
/// would keep charging someone whose account no longer exists.
pub const RENEWING_SUBSCRIPTION: &str =
	"Cancel your OpenBudget Plus subscription before deleting your account.";

/// What the person is told while a checkout they started may still
/// complete: a payment landing after the deletion would start a
/// subscription for an account that no longer exists.
pub const PAYMENT_IN_PROGRESS: &str = "A payment you started for OpenBudget Plus may still be in progress. \
	 Try again once it shows as paid, or in two hours.";

/// What the person is told when their last sign-in is too old to delete the
/// account.
pub const SIGN_IN_AGAIN: &str = "Sign in again to confirm it's you, then delete your account.";

/// A renewing row whose period ended longer ago than this no longer counts:
/// every rail moves the period on at each renewal (Stripe even while a
/// payment is retried), Apple's billing retry lasts at most 60 days and
/// Google's account hold at most 30, and webhook retries end within days.
/// A row this stale only lost its final event.
pub(crate) const RENEWAL_GRACE_DAYS: i64 = 60;

/// How long after a Stripe checkout starts a deletion waits for its
/// outcome: the session closes after [`crate::billing::stripe::CHECKOUT_OPEN_MINUTES`],
/// and the margin covers the completion webhook's delivery.
pub(crate) const CHECKOUT_WAIT_MINUTES: i64 = crate::billing::stripe::CHECKOUT_OPEN_MINUTES + 60;

/// The reason given to a caller of `Auth::delete_account` when the account
/// was already deleted, for example by a deletion that raced this one.
const ALREADY_DELETED: &str = "This account was already deleted.";

/// The reason given when the account's data could not be removed.
const NOT_REMOVED: &str = "The account's data could not be removed. Nothing was deleted.";

/// `leptoskit_auth`'s deletion hook for OpenBudget's rows.
pub struct AccountErasure;

impl leptoskit_auth::OnDeleteAccount for AccountErasure {
	async fn on_delete_account(tx: &Tx, account: Id<AuthAccount>) -> leptoskit_auth::Result<()> {
		let outcome = erase(tx, account).await;
		let reason = match &outcome {
			Ok(_) => None,
			Err(Stop::Renewing) => Some(RENEWING_SUBSCRIPTION),
			Err(Stop::PaymentInProgress) => Some(PAYMENT_IN_PROGRESS),
			Err(Stop::Gone) => Some(ALREADY_DELETED),
			Err(Stop::Changed) => Some(NOT_REMOVED),
			Err(Stop::Failed(_)) => Some(NOT_REMOVED),
		};
		let _ = OUTCOME.try_with(|slot| {
			if let Ok(mut slot) = slot.lock() {
				*slot = Some(outcome);
			}
		});
		match reason {
			None => Ok(()),
			Some(reason) => Err(AuthError::delete_refused(reason)),
		}
	}
}

tokio::task_local! {
	/// Carries what the hook did back to [`delete_account`], which runs it
	/// through `Auth::delete_account` and acts on it after the commit.
	static OUTCOME: Arc<Mutex<Option<Result<Erased, Stop>>>>;
}

/// What an erasure removed, for the after-commit work and the counts logged.
#[derive(Default)]
pub(crate) struct Erased {
	pub(crate) budgets: Vec<Id<Entity>>,
	pub(crate) connections: super::budget::Links,
	pub(crate) files: u64,
}

/// Why the hook stopped the deletion.
enum Stop {
	Renewing,
	PaymentInProgress,
	Gone,
	/// A budget appeared between the two locking passes; nothing was
	/// erased and the attempt runs again.
	Changed,
	Failed(ApiError),
}

/// Attempts a deletion makes when budgets keep appearing under it.
const ATTEMPTS: usize = 3;

impl From<DbError> for Stop {
	fn from(error: DbError) -> Self {
		Self::Failed(error.into())
	}
}

impl From<ApiError> for Stop {
	fn from(error: ApiError) -> Self {
		Self::Failed(error)
	}
}

/// Deletes the signed-in person's account and data, then disconnects their
/// banks and tells their confirmed address.
///
/// Refuses with [`reauthenticate`] unless `me` signed in recently. A retry
/// after a lost reply finds the session gone with the account.
pub(crate) async fn delete_account(
	state: &BackendState,
	me: &SignedIn,
	headers: &HeaderMap,
) -> Result<(), ApiError> {
	let user = me.account;
	let info = request_info_from_headers(headers);
	// Read before the deletion removes it; only a confirmed address is told.
	let notify = crate::mail::reminders::recipient(&state.db, user).await;
	let mut attempt = 0;
	let (result, outcome) = loop {
		attempt += 1;
		let slot = Arc::new(Mutex::new(None));
		let result = OUTCOME
			.scope(slot.clone(), state.auth.delete_own_account(me, &info))
			.await;
		let outcome = slot.lock().ok().and_then(|mut slot| slot.take());
		if matches!(outcome, Some(Err(Stop::Changed))) && attempt < ATTEMPTS {
			continue;
		}
		break (result, outcome);
	};
	match (result, outcome) {
		(Ok(()), outcome) => {
			let erased = match outcome {
				Some(Ok(erased)) => erased,
				_ => Erased::default(),
			};
			state.forget_account(user, &erased.budgets);
			super::budget::revoke_after_commit(state, &erased.connections).await;
			let told = match notify {
				Some(to) => tell(state, to).await,
				None => false,
			};
			eprintln!(
				"account deleted: budgets={} bank_links={} files={} notice_sent={told}",
				erased.budgets.len(),
				erased.connections.len(),
				erased.files
			);
			Ok(())
		}
		(Err(AuthError::Reauthenticate | AuthError::StepUpRequired), None) => {
			Err(reauthenticate())
		}
		(Err(AuthError::OperatorRefused(reason)), None) => Err(ApiError::forbidden(reason)),
		(Err(_), Some(Err(Stop::Gone))) => {
			state.forget_account(user, &[]);
			eprintln!("account deletion: already deleted");
			Ok(())
		}
		(Err(_), Some(Err(Stop::Renewing))) => {
			eprintln!("account deletion refused: renewing subscription");
			Err(ApiError::validation(RENEWING_SUBSCRIPTION))
		}
		(Err(_), Some(Err(Stop::PaymentInProgress))) => {
			eprintln!("account deletion refused: checkout may still complete");
			Err(payment_in_progress())
		}
		(Err(_), Some(Err(Stop::Changed))) => {
			eprintln!("account deletion failed: budgets kept changing");
			Err(ApiError::internal(
				"Something went wrong on the server. Try again.",
			))
		}
		(Err(_), Some(Err(Stop::Failed(error)))) => {
			eprintln!("account deletion failed: nothing was deleted");
			Err(error)
		}
		(Err(AuthError::Db(error)), _) => {
			eprintln!("account deletion failed: nothing was deleted");
			Err(error.into())
		}
		(Err(_), _) => {
			eprintln!("account deletion failed: nothing was deleted");
			Err(ApiError::internal(
				"Something went wrong on the server. Try again.",
			))
		}
	}
}

/// `ReauthenticationRequiredException`: the session's sign-in is too old to
/// delete the account. Not `AuthenticationRequiredException`, which would
/// sign the app out before it can explain why.
pub(crate) fn reauthenticate() -> ApiError {
	ApiError {
		status: StatusCode::FORBIDDEN,
		code: "ReauthenticationRequiredException",
		message: SIGN_IN_AGAIN.to_owned(),
		reason: None,
		details: None,
	}
}

/// `PaymentInProgressException`: a checkout may still complete.
pub(crate) fn payment_in_progress() -> ApiError {
	ApiError {
		status: StatusCode::CONFLICT,
		code: "PaymentInProgressException",
		message: PAYMENT_IN_PROGRESS.to_owned(),
		reason: None,
		details: None,
	}
}

/// Tells `to` that the account was deleted, through the server's mail
/// sender. A server without one, or a provider that refuses, leaves the
/// deletion standing; only the outcome is logged.
async fn tell(state: &BackendState, to: String) -> bool {
	let Some(mailer) = state.auth_mailer.as_ref() else {
		return false;
	};
	let mail = crate::mail::reminders::notice_reminder(to, NOTICE_SUBJECT, NOTICE_TEXT);
	mailer.send(mail).await.is_ok()
}

/// The deletion notice's subject.
pub(crate) const NOTICE_SUBJECT: &str = "Your OpenBudget account was deleted";

/// The deletion notice: fixed wording, nothing from the account.
pub(crate) const NOTICE_TEXT: &str = "Your OpenBudget account and every budget you owned were deleted, \
	 and every device signed in to it was signed out.\n\
	 If you did not delete it, someone else could sign in as you. Check that only you can read \
	 this email, and reply to this message to tell us.";

/// Removes everything of `user`'s that the account row's own cascades do
/// not, inside the deletion's transaction.
async fn erase(tx: &Tx, user: Id<AuthAccount>) -> Result<Erased, Stop> {
	// A Money guide turn meters under this lock: one in flight settles
	// first, and one after finds the account gone.
	if tx.dialect() == Dialect::Postgres {
		tx.fetch(Statement {
			sql: "SELECT true FROM pg_advisory_xact_lock(hashtextextended($1, 0))".to_owned(),
			args: vec![Value::Text(crate::api::guide::usage::owner_lock_key(user))],
		})
		.await?;
	}
	let mut held = BTreeMap::new();
	let _ = lock_budgets(tx, user, &mut held).await?;
	if tx.dialect() == Dialect::Postgres {
		tx.fetch(Statement {
			sql: "SELECT true FROM \"auth\".\"accounts\" WHERE \"id\" = $1 FOR UPDATE".to_owned(),
			args: vec![Value::Uuid(user.uuid())],
		})
		.await?;
	}
	let exists = AuthAccount::query()
		.filter(|a| a.id.eq(user))
		.count(tx)
		.await?;
	if exists == 0 {
		return Err(Stop::Gone);
	}
	// Nothing new can name the account now. A budget created or joined
	// before the lock was granted would be locked out of id order, so the
	// attempt starts again from the top instead.
	if lock_budgets(tx, user, &mut held).await? {
		return Err(Stop::Changed);
	}

	if tx.dialect() == Dialect::Postgres {
		tx.fetch(Statement {
			sql: "SELECT true FROM \"entitlement\" WHERE \"user_id\" = $1 ORDER BY \"id\" FOR UPDATE"
				.to_owned(),
			args: vec![Value::Uuid(user.uuid())],
		})
		.await?;
	}
	let now = chrono::Utc::now();
	if renewing(tx, user, now).await? {
		return Err(Stop::Renewing);
	}
	if checkout_open(tx, user, now).await? {
		return Err(Stop::PaymentInProgress);
	}

	let budgets: Vec<Id<Entity>> = Entity::query()
		.filter(|e| e.owner_id.eq(user))
		.all(tx)
		.await?
		.into_iter()
		.map(|e| e.id)
		.collect();

	// The earlier schema set these to null when the person was deleted; the
	// memberships and invitations themselves belong to other people's budgets.
	EntityMember::update()
		.filter(|m| m.invited_by_id.eq(Some(user)))
		.set(|m| m.invited_by_id, None)
		.run(tx)
		.await?;
	EntityInvite::update()
		.filter(|i| i.invited_by_id.eq(Some(user)))
		.set(|i| i.invited_by_id, None)
		.run(tx)
		.await?;
	EntityInvite::update()
		.filter(|i| i.accepted_by_id.eq(Some(user)))
		.set(|i| i.accepted_by_id, None)
		.run(tx)
		.await?;

	let mut connections = super::budget::Links::default();
	let mut files = 0;
	for budget in &budgets {
		let erased = super::budget::erase_budget(tx, *budget).await?;
		connections.extend(erased.connections);
		files += erased.files;
	}
	// A Monzo they linked to someone else's budget is theirs too, and goes
	// with them; what it brought stays with that budget. Those in their own
	// went with the budgets above.
	connections
		.monzo
		.extend(crate::monzo::enqueue_person(tx, user).await?);
	crate::simplefin::connection::release_person(tx, user).await?;

	Ok(Erased {
		budgets,
		connections,
		files,
	})
}

/// Locks every budget `user` owns or belongs to that is not yet in `held`,
/// in id order, and says whether it had to lock any. PostgreSQL only:
/// SQLite runs one writer at a time.
async fn lock_budgets(
	tx: &Tx,
	user: Id<AuthAccount>,
	held: &mut BTreeMap<Uuid, &'static str>,
) -> Result<bool, DbError> {
	if tx.dialect() != Dialect::Postgres {
		return Ok(false);
	}
	let mut added = false;
	let mut wanted: BTreeMap<Uuid, &'static str> = BTreeMap::new();
	for membership in EntityMember::query()
		.filter(|m| m.user_id.eq(user))
		.all(tx)
		.await?
	{
		wanted.insert(membership.entity_id.uuid(), "FOR NO KEY UPDATE");
	}
	for owned in Entity::query()
		.filter(|e| e.owner_id.eq(user))
		.all(tx)
		.await?
	{
		wanted.insert(owned.id.uuid(), "FOR UPDATE");
	}
	for (id, clause) in wanted {
		if held.get(&id) == Some(&clause) || held.get(&id) == Some(&"FOR UPDATE") {
			continue;
		}
		tx.fetch(Statement {
			sql: format!("SELECT true FROM \"entity\" WHERE \"id\" = $1 {clause}"),
			args: vec![Value::Uuid(id)],
		})
		.await?;
		held.insert(id, clause);
		added = true;
	}
	Ok(added)
}

/// Whether `user` holds a subscription that still renews: an `active` or
/// `pastDue` row whose period ended no more than [`RENEWAL_GRACE_DAYS`] ago.
pub(crate) async fn renewing(
	db: &impl Read,
	user: Id<AuthAccount>,
	now: chrono::DateTime<chrono::Utc>,
) -> Result<bool, DbError> {
	let cutoff = now - chrono::Duration::days(RENEWAL_GRACE_DAYS);
	let rows = Entitlement::query()
		.filter(|e| e.user_id.eq(user))
		.all(db)
		.await?;
	Ok(rows.iter().any(|row| {
		[EntitlementStatus::Active, EntitlementStatus::PastDue]
			.iter()
			.any(|status| status.as_str() == row.status)
			&& row.current_period_end >= cutoff
	}))
}

/// Whether a payment `user` started may still complete: a Solana charge
/// reserved or sent and not yet settled, or a Stripe checkout started in the
/// last [`CHECKOUT_WAIT_MINUTES`] with no outcome yet (no Stripe
/// subscription row of theirs was written since it started).
pub(crate) async fn checkout_open(
	db: &impl Read,
	user: Id<AuthAccount>,
	now: chrono::DateTime<chrono::Utc>,
) -> Result<bool, DbError> {
	use crate::billing::solana::payments;
	let charging = openbudget_db::SolanaBillingPayment::query()
		.filter(|p| {
			p.user_id.eq(user)
				& p.status.in_list(vec![payments::RESERVED.to_owned(), payments::SUBMITTED.to_owned()])
		})
		.count(db)
		.await?;
	if charging > 0 {
		return Ok(true);
	}
	let since = now - chrono::Duration::minutes(CHECKOUT_WAIT_MINUTES);
	let Some(latest) = StripeCheckout::query()
		.filter(|c| c.user_id.eq(user))
		.all(db)
		.await?
		.into_iter()
		.map(|c| c.created_at)
		.filter(|at| *at >= since)
		.max()
	else {
		return Ok(false);
	};
	let stripe = crate::billing::EntitlementSource::Stripe.as_str();
	let settled = Entitlement::query()
		.filter(|e| e.user_id.eq(user))
		.all(db)
		.await?
		.iter()
		.any(|e| e.source == stripe && e.updated_at >= latest);
	Ok(!settled)
}
