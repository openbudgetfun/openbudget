//! How the connection behind each bank account is doing, whichever provider
//! it is through.

use std::collections::HashMap;

use openbudget_api::BankLinkHealth as Health;
use openbudget_db::MonzoConnection;
use openbudget_db::PlaidConnection;
use openbudget_db::SimplefinConnection;

use super::*;

#[derive(Clone)]
pub(super) struct Connection {
	pub(super) health: Health,
	/// Whether the person looking is the one who can connect it again.
	pub(super) mine: bool,
	pub(super) read_at: Option<Day>,
}

/// Every connection of the budget `entity`, by its id.
pub(super) async fn connections(
	state: &BackendState,
	user: User,
	entity: Id<Entity>,
) -> Result<HashMap<Uuid, Connection>> {
	let mut all = HashMap::new();
	for row in PlaidConnection::query()
		.filter(|c| c.entity_id.eq(entity))
		.all(&state.db)
		.await?
	{
		all.insert(
			row.id.uuid(),
			Connection {
				health: match row.sync_status.as_str() {
					"synced" => Health::Working,
					"pending" => Health::Waiting,
					_ => Health::Failing,
				},
				// Plaid has no way to connect one again in place.
				mine: false,
				read_at: row.last_synced_at,
			},
		);
	}
	for row in MonzoConnection::query()
		.filter(|c| c.entity_id.eq(entity))
		.all(&state.db)
		.await?
	{
		all.insert(
			row.id.uuid(),
			Connection {
				health: crate::monzo::health(&row),
				mine: row.user_id == user,
				read_at: row.last_synced_at,
			},
		);
	}
	for row in SimplefinConnection::query()
		.filter(|c| c.entity_id.eq(entity))
		.all(&state.db)
		.await?
	{
		all.insert(
			row.id.uuid(),
			Connection {
				health: crate::simplefin::connection::health(&row),
				mine: row.user_id == user,
				read_at: row.last_synced_at,
			},
		);
	}
	Ok(all)
}

/// Asks the bank behind `feed` for anything new, and waits for the answer.
///
/// # Errors
///
/// `ValidationException` when it is no longer connected, and whatever its
/// provider answers.
pub(super) async fn read_again(state: &BackendState, user: User, feed: &BankFeed) -> Result<()> {
	let Some(connection) = feed.connection_id else {
		return Err(invalid("This bank account is no longer connected."));
	};
	match feed.provider.as_str() {
		PLAID => crate::plaid::read_again(state, user, connection).await,
		MONZO => crate::monzo::read_again(state, user, connection).await,
		SIMPLEFIN => crate::simplefin::connection::read_again(state, user, connection).await,
		_ => Err(invalid("This bank account cannot be updated here.")),
	}
}
