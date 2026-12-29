//! Leaving Monzo: when the person disconnects, when their budget or account
//! is deleted, and when they can no longer edit the budget.
//!
//! The connection goes in the same database transaction as whatever ended
//! it, and what is needed to log out goes into a queue, still sealed. Monzo
//! is told after that commits. If it cannot be reached it is told later, and
//! after a week the queue lets go: the secrets are not kept for longer.

use openbudget_db::Db;
use openbudget_db::NewObjectBlob;
use openbudget_db::ObjectBlob;

use super::client::Accounts;
use super::client::Config;
use super::client::Fault;
use super::held::seal;
use super::held::unseal;
use super::*;
use crate::api::bank_feed::Intake;
use crate::api::bank_feed::release_connection;
use crate::api::sql_agg::monzo_without_editor;

const TYPE: &str = "application/vnd.openbudget.monzo-logout";
const PREFIX: &str = "internal/monzo-logouts/";

/// How long Monzo is tried for.
const PATIENCE: chrono::Duration = chrono::Duration::days(7);

/// What is needed to log out, all of it still sealed.
#[derive(serde::Deserialize, serde::Serialize)]
struct Leaving {
	client: (String, String),
	tokens: (String, String),
	access_until: Option<Day>,
}

/// Queues the logout of every connection in `budget`, before the budget and
/// its rows go in the same transaction.
///
/// # Errors
///
/// The database's, and then nothing may be deleted.
pub(crate) async fn enqueue_budget(
	tx: &openbudget_db::Tx,
	budget: Id<Entity>,
) -> std::result::Result<Vec<Id<MonzoConnection>>, openbudget_db::DbError> {
	let rows = MonzoConnection::query()
		.filter(|c| c.entity_id.eq(budget))
		.all(tx)
		.await?;
	queue(tx, rows).await
}

/// Queues the logout of every connection `user` still has, before their
/// account and its rows go in the same transaction. Their own budgets must
/// be gone by then, so these are in other people's, which keep what the
/// connections brought.
///
/// # Errors
///
/// As [`enqueue_budget`].
pub(crate) async fn enqueue_person(
	tx: &openbudget_db::Tx,
	user: User,
) -> std::result::Result<Vec<Id<MonzoConnection>>, openbudget_db::DbError> {
	let rows = MonzoConnection::query()
		.filter(|c| c.user_id.eq(user))
		.all(tx)
		.await?;
	for row in &rows {
		release_connection(tx, row.id.uuid()).await?;
	}
	queue(tx, rows).await
}

async fn queue(
	tx: &openbudget_db::Tx,
	rows: Vec<MonzoConnection>,
) -> std::result::Result<Vec<Id<MonzoConnection>>, openbudget_db::DbError> {
	let mut queued = Vec::new();
	for row in rows {
		let (Some(cipher), Some(nonce)) = (row.tokens_ciphertext, row.tokens_nonce) else {
			continue;
		};
		let bytes = json!(Leaving {
			client: (row.client_ciphertext, row.client_nonce),
			tokens: (cipher, nonce),
			access_until: row.access_until,
		})
		.to_string()
		.into_bytes();
		NewObjectBlob {
			storage_path: format!("{PREFIX}{}", row.id),
			content_type: TYPE.into(),
			sha256: BackendState::sha256_hex(&bytes),
			bytes,
			expires_at: None,
		}
		.insert(tx)
		.await?;
		queued.push(row.id);
	}
	Ok(queued)
}

/// Logs out what was queued, once that has committed.
pub(crate) async fn after_commit(state: &BackendState, queued: &[Id<MonzoConnection>]) {
	if queued.is_empty() {
		return;
	}
	let Ok(config) = Config::load(state) else {
		eprintln!("Monzo logout deferred: configuration unavailable");
		return;
	};
	for id in queued {
		let entry = ObjectBlob::query()
			.filter(|b| b.storage_path.eq(format!("{PREFIX}{id}")))
			.first(&state.db)
			.await;
		if let Ok(Some(entry)) = entry {
			attempt(&state.db, &config, entry).await;
		}
	}
}

/// Ends the connection `row` as `user`, who may edit its budget. Everything
/// it imported stays.
pub(super) async fn disconnect(
	state: &BackendState,
	user: User,
	row: &MonzoConnection,
) -> Result<()> {
	let mut intake = Intake::begin(state, user, row.entity_id).await?;
	// As it is now: a reader may have new tokens since `row` was read.
	let rows = MonzoConnection::query()
		.filter(|c| c.id.eq(row.id))
		.all(intake.tx())
		.await?;
	let queued = queue(intake.tx(), rows).await?;
	intake.disconnect(row.id.uuid()).await?;
	MonzoConnection::query()
		.filter(|c| c.id.eq(row.id))
		.delete(intake.tx())
		.await?;
	intake.finish(state).await?;
	after_commit(state, &queued).await;
	Ok(())
}

/// Ends every connection whose person can no longer edit its budget,
/// whatever became of it. A read finds that out too, but one that has ended,
/// is in an archived budget or may not use Monzo here is never read, and only
/// this takes the person's client out of someone else's budget.
pub(super) async fn sweep(state: &BackendState) -> std::result::Result<(), openbudget_db::DbError> {
	let left = monzo_without_editor(&state.db).await?;
	if left.is_empty() {
		return Ok(());
	}
	let rows = MonzoConnection::query()
		.filter(|c| c.id.in_list(left))
		.all(&state.db)
		.await?;
	for row in rows {
		abandon(state, &row).await;
	}
	Ok(())
}

/// Ends a connection whose person can no longer edit the budget.
pub(super) async fn abandon(state: &BackendState, row: &MonzoConnection) {
	let owner = Entity::query()
		.filter(|e| e.id.eq(row.entity_id))
		.first(&state.db)
		.await;
	if let Ok(Some(entity)) = owner
		&& disconnect(state, entity.owner_id, row).await.is_err()
	{
		eprintln!("Monzo connection {} could not be ended yet", row.id);
	}
}

/// Lets go of every logout Monzo could not be told about in a week. It needs
/// no Monzo settings, so a server that stops offering Monzo keeps no secret
/// for longer either.
pub(super) async fn give_up(
	state: &BackendState,
	now: Day,
) -> std::result::Result<(), openbudget_db::DbError> {
	let gone = ObjectBlob::query()
		.filter(|b| b.content_type.eq(TYPE.to_owned()) & b.created_at.lt(now - PATIENCE))
		.delete(&state.db)
		.await?;
	if gone > 0 {
		eprintln!("Monzo logouts given up after a week: {gone}");
	}
	Ok(())
}

/// Tries every queued logout again.
pub(super) async fn retry(
	state: &BackendState,
	config: &Config,
) -> std::result::Result<(), openbudget_db::DbError> {
	let queued = ObjectBlob::query()
		.filter(|b| b.content_type.eq(TYPE.to_owned()))
		.order_by(|b| b.id.asc())
		.limit(200)
		.all(&state.db)
		.await?;
	for entry in queued {
		attempt(&state.db, config, entry).await;
	}
	Ok(())
}

async fn attempt(db: &Db, config: &Config, mut entry: ObjectBlob) {
	let done = match serde_json::from_slice::<Leaving>(&entry.bytes) {
		Ok(leaving) => log_out(db, config, &mut entry, leaving).await,
		Err(_) => Ok(()),
	};
	match done {
		// Already logged out, or never logged in, is as good.
		Ok(()) | Err(Fault::Unauthorized) => {
			if entry.destroy(db).await.is_err() {
				eprintln!("Monzo logout done: its queue entry could not be removed yet");
			}
		}
		Err(_) => eprintln!("Monzo logout deferred: Monzo or its credentials unavailable"),
	}
}

async fn log_out(
	db: &Db,
	config: &Config,
	entry: &mut ObjectBlob,
	mut leaving: Leaving,
) -> std::result::Result<(), Fault> {
	let open = |(cipher, nonce): &(String, String)| {
		unseal(cipher, nonce, &config.key).map_err(|_| Fault::Down)
	};
	let (mut access, refresh) = open(&leaving.tokens)?;
	if leaving
		.access_until
		.is_none_or(|until| until <= leptoskit_db::now())
	{
		// Only a working access token can log out, and the refresh token
		// would otherwise outlive the connection.
		let (client, secret) = open(&leaving.client)?;
		let granted = config
			.grant(&[
				("grant_type", "refresh_token"),
				("client_id", &client),
				("client_secret", &secret),
				("refresh_token", &refresh),
			])
			.await
			.map_err(|fault| {
				if fault == Fault::Refused {
					Fault::Unauthorized
				} else {
					fault
				}
			})?;
		access = granted.access_token;
		// Saved before it is used, as the old one is spent.
		let sealed = seal(
			&(access.clone(), granted.refresh_token.unwrap_or_default()),
			&config.key,
		)
		.map_err(|_| Fault::Down)?;
		leaving.tokens = (sealed.ciphertext, sealed.nonce);
		leaving.access_until = Some(
			leptoskit_db::now() + chrono::Duration::seconds(granted.expires_in.clamp(0, 86_400)),
		);
		entry.bytes = json!(leaving).to_string().into_bytes();
		entry.sha256 = BackendState::sha256_hex(&entry.bytes);
		if entry.save(db).await.is_err() {
			eprintln!("Monzo logout: its new token could not be saved, so it is used at once");
		}
	}
	// Monzo goes on calling an address nobody answers otherwise.
	if let Ok(accounts) = config.get::<Accounts>(&access, "/accounts", &[]).await {
		for account in accounts.accounts {
			let _ = config.unhook(&access, &account.id).await;
		}
	}
	config.log_out(&access).await
}
