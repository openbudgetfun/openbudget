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
//! 1. Lock every budget the person owns (`FOR UPDATE`, so no row can be added
//!    to it) or belongs to (`FOR NO KEY UPDATE`, so a write they started
//!    there finishes first and a later one re-checks their role and finds
//!    none), in id order, the order every budget write takes.
//! 2. Lock the account row, so nothing new can name the person, and re-read
//!    the budgets in case one was created or joined in between.
//! 3. Refuse while a subscription renews, with its rows locked so a renewal
//!    cannot land in between.
//! 4. Queue a revocation for every linked bank of an owned budget (the
//!    sealed token is kept only until the provider confirms the removal).
//! 5. Remove stored files of owned budgets, Money guide views others made of
//!    them, and the person's name from invitations and memberships in other
//!    people's budgets.
//! 6. Delete journals and transactions of owned budgets, then the budgets.
//!
//! After the commit the linked banks are disconnected at the provider. A
//! provider that is down leaves the revocation queued for the hourly retry
//! job; it never holds up or undoes the deletion.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;

use axum::http::HeaderMap;
use leptoskit_auth::Account as AuthAccount;
use leptoskit_auth::AuthError;
use openbudget_db::AgentView;
use openbudget_db::Connection;
use openbudget_db::DbError;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::EntityInvite;
use openbudget_db::EntityMember;
use openbudget_db::Id;
use openbudget_db::Journal;
use openbudget_db::PlaidConnection;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Transaction;
use openbudget_db::Tx;
use openbudget_db::Value;
use uuid::Uuid;

use crate::api::auth::request_info_from_headers;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;

/// What the person is told while a subscription renews: the payment rail
/// would keep charging someone whose account no longer exists.
pub const RENEWING_SUBSCRIPTION: &str =
	"Cancel your OpenBudget Plus subscription before deleting your account.";

/// The reason given to a caller of `Auth::delete_account` when the account
/// was already deleted, for example by a deletion that raced this one.
const ALREADY_DELETED: &str = "This account was already deleted.";

/// The reason given when the account's data could not be removed.
const NOT_REMOVED: &str = "The account's data could not be removed. Nothing was deleted.";

/// Path prefixes of the files a budget stores in `object_blob`. The rows
/// that point at them cascade with the budget; the files do not.
const FILE_PREFIXES: &[&str] = &["receipts", "invoice-logos", "invoices"];

/// `leptoskit_auth`'s deletion hook for OpenBudget's rows.
pub struct AccountErasure;

impl leptoskit_auth::OnDeleteAccount for AccountErasure {
	async fn on_delete_account(tx: &Tx, account: Id<AuthAccount>) -> leptoskit_auth::Result<()> {
		let outcome = erase(tx, account).await;
		let reason = match &outcome {
			Ok(_) => None,
			Err(Stop::Renewing) => Some(RENEWING_SUBSCRIPTION),
			Err(Stop::Gone) => Some(ALREADY_DELETED),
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
	pub(crate) connections: Vec<PlaidConnection>,
	pub(crate) files: u64,
}

/// Why the hook stopped the deletion.
enum Stop {
	Renewing,
	Gone,
	Failed(ApiError),
}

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

/// Deletes `user`'s account and data, then disconnects their banks.
///
/// Succeeds when the account is already gone, so a retry after a lost reply
/// and a second deletion racing the first both end with the account deleted.
pub(crate) async fn delete_account(
	state: &BackendState,
	user: Id<AuthAccount>,
	headers: &HeaderMap,
) -> Result<(), ApiError> {
	let info = request_info_from_headers(headers);
	let slot = Arc::new(Mutex::new(None));
	let result = OUTCOME
		.scope(slot.clone(), state.auth.delete_account(user, &info))
		.await;
	let outcome = slot.lock().ok().and_then(|mut slot| slot.take());
	match (result, outcome) {
		(Ok(()), outcome) => {
			let erased = match outcome {
				Some(Ok(erased)) => erased,
				_ => Erased::default(),
			};
			state.forget_account(user, &erased.budgets);
			crate::plaid::revoke_items(state, &erased.connections).await;
			eprintln!(
				"account deleted: budgets={} bank_links={} files={}",
				erased.budgets.len(),
				erased.connections.len(),
				erased.files
			);
			Ok(())
		}
		(Err(_), Some(Err(Stop::Gone))) => {
			state.forget_account(user, &[]);
			eprintln!("account deletion: already deleted");
			Ok(())
		}
		(Err(_), Some(Err(Stop::Renewing))) => {
			eprintln!("account deletion refused: renewing subscription");
			Err(ApiError::validation(RENEWING_SUBSCRIPTION))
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

/// Removes everything of `user`'s that the account row's own cascades do
/// not, inside the deletion's transaction.
async fn erase(tx: &Tx, user: Id<AuthAccount>) -> Result<Erased, Stop> {
	let mut held = BTreeMap::new();
	lock_budgets(tx, user, &mut held).await?;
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
	// Nothing new can name the account now; take any budget created or
	// joined before the lock was granted.
	lock_budgets(tx, user, &mut held).await?;

	if tx.dialect() == Dialect::Postgres {
		tx.fetch(Statement {
			sql: "SELECT true FROM \"entitlement\" WHERE \"user_id\" = $1 ORDER BY \"id\" FOR UPDATE"
				.to_owned(),
			args: vec![Value::Uuid(user.uuid())],
		})
		.await?;
	}
	if crate::billing::has_renewing_subscription(tx, user).await? {
		return Err(Stop::Renewing);
	}

	let budgets: Vec<Id<Entity>> = Entity::query()
		.filter(|e| e.owner_id.eq(user))
		.all(tx)
		.await?
		.into_iter()
		.map(|e| e.id)
		.collect();

	// The sealed tokens are queued in this transaction and revoked only
	// after it commits: a rolled-back deletion never breaks a bank link.
	let connections = crate::plaid::items_for_deletion(tx, user).await?;

	let mut files = 0;
	for budget in &budgets {
		for prefix in FILE_PREFIXES {
			files += tx
				.execute(Statement {
					sql: "DELETE FROM \"object_blob\" WHERE \"storage_path\" LIKE $1".to_owned(),
					args: vec![Value::Text(format!("{prefix}/{budget}/%"))],
				})
				.await?;
		}
		// The earlier schema cascaded these from the budget.
		AgentView::query()
			.filter(|v| v.entity_id.eq(Some(*budget)))
			.delete(tx)
			.await?;
		Entity::update()
			.filter(|e| e.linked_personal_entity_id.eq(Some(*budget)))
			.set(|e| e.linked_personal_entity_id, None)
			.run(tx)
			.await?;
	}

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

	if !budgets.is_empty() {
		// Journal lines restrict the deletion of the ledger accounts they
		// post to, so the movements go before the budgets do; deleting a
		// journal or a transaction cascades its own lines.
		Journal::query()
			.filter(|j| j.entity_id.in_list(budgets.clone()))
			.delete(tx)
			.await?;
		Transaction::query()
			.filter(|t| t.entity_id.in_list(budgets.clone()))
			.delete(tx)
			.await?;
		Entity::query()
			.filter(|e| e.owner_id.eq(user))
			.delete(tx)
			.await?;
	}

	Ok(Erased {
		budgets,
		connections,
		files,
	})
}

/// Locks every budget `user` owns or belongs to that is not yet in `held`,
/// in id order. PostgreSQL only: SQLite runs one writer at a time.
async fn lock_budgets(
	tx: &Tx,
	user: Id<AuthAccount>,
	held: &mut BTreeMap<Uuid, &'static str>,
) -> Result<(), DbError> {
	if tx.dialect() != Dialect::Postgres {
		return Ok(());
	}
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
	}
	Ok(())
}
