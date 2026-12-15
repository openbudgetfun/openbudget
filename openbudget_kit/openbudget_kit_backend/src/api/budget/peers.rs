//! Resolve both transfer legs in bounded batches. Never look up a peer account
//! outside the entity the caller was authorized to read.
use super::*;
use openbudget_db::{Db, Transfer};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TransferPeerWire {
	transfer_id: String,
	transaction_id: String,
	account_id: String,
	account_name: String,
	entity_id: String,
	amount_minor: i64,
	currency_code: String,
}

pub(super) async fn for_register(
	db: &Db,
	eid: Id<Entity>,
	ids: &[Id<Transaction>],
) -> Result<HashMap<Id<Transaction>, TransferPeerWire>, ApiError> {
	let mut result = HashMap::new();
	for batch in ids.chunks(400) {
		let pairs = Transfer::query()
			.filter(|p| {
				p.from_transaction_id.in_list(batch.to_vec())
					| p.to_transaction_id.in_list(batch.to_vec())
			})
			.all(db)
			.await?;
		if pairs.is_empty() {
			continue;
		}
		let mut legs = HashMap::new();
		for pair in pairs {
			let (a, b) = (pair.from_transaction_id, pair.to_transaction_id);
			for (id, peer) in [(a, b), (b, a)] {
				if batch.contains(&id) && (id == peer || legs.insert(id, (peer, pair.id)).is_some())
				{
					return Err(ApiError::validation("Ambiguous transfer link."));
				}
			}
		}
		let peers = Transaction::query()
			.filter(|t| {
				t.entity_id.eq(eid)
					& t.id
						.in_list(legs.values().map(|(id, _)| *id).collect::<Vec<_>>())
			})
			.all(db)
			.await?;
		let accounts = Account::query()
			.filter(|a| {
				a.entity_id.eq(eid)
					& a.id
						.in_list(peers.iter().map(|p| p.account_id).collect::<Vec<_>>())
			})
			.all(db)
			.await?;
		let accounts: HashMap<_, _> = accounts.into_iter().map(|a| (a.id, a)).collect();
		let peers: HashMap<_, _> = peers.into_iter().map(|p| (p.id, p)).collect();
		for (id, (peer, transfer)) in legs {
			// A transfer can span private books. Do not expose even an ID
			// from another book in this entity-scoped response.
			let Some(t) = peers.get(&peer) else { continue };
			let account = accounts
				.get(&t.account_id)
				.ok_or_else(|| ApiError::validation("Invalid transfer account."))?;
			result.insert(
				id,
				TransferPeerWire {
					transfer_id: transfer.to_string(),
					transaction_id: peer.to_string(),
					account_id: account.id.to_string(),
					account_name: account.name.clone(),
					entity_id: eid.to_string(),
					amount_minor: t.amount_minor,
					currency_code: account.currency_code.clone(),
				},
			);
		}
	}
	Ok(result)
}
