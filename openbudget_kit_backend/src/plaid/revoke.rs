//! Persist only sealed credentials in the same transaction as the deletion.
//! This private namespace has no receipt, document or download capability.
use openbudget_db::Db;
use openbudget_db::DbError;
use openbudget_db::NewObjectBlob;
use openbudget_db::ObjectBlob;
use openbudget_db::PlaidConnection;
use openbudget_db::Tx;
use serde_json::json;

use super::BackendState;
use super::Provider;
use super::secret_box;

const TYPE: &str = "application/vnd.openbudget.plaid-revocation";
const PREFIX: &str = "internal/plaid-revocations/";

pub(super) async fn enqueue(tx: &Tx, row: &PlaidConnection) -> Result<(), DbError> {
	let bytes = json!([row.access_token_ciphertext, row.access_token_nonce])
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
	Ok(())
}

async fn attempt(db: &Db, provider: &dyn Provider, key: &str, entry: ObjectBlob) {
	let Some(id) = entry
		.storage_path
		.strip_prefix(PREFIX)
		.and_then(|s| s.parse::<uuid::Uuid>().ok())
	else {
		return;
	};
	let connection = openbudget_db::Id::from_uuid(id);
	match PlaidConnection::query()
		.filter(|r| r.id.eq(connection))
		.first(db)
		.await
	{
		Ok(None) => {}
		Ok(Some(_)) => return,
		Err(_) => {
			eprintln!("Plaid revoke deferred for connection {id}: database unavailable");
			return;
		}
	}
	let token = serde_json::from_slice::<(String, String)>(&entry.bytes)
		.ok()
		.and_then(|(cipher, nonce)| secret_box::open(&cipher, &nonce, key).ok());
	let Some(token) = token else {
		eprintln!("Plaid revoke deferred for connection {id}: sealed credentials unavailable");
		return;
	};
	if provider
		.post("/item/remove", json!({"access_token":token}))
		.await
		.is_err()
	{
		eprintln!("Plaid revoke deferred for connection {id}: provider unavailable");
		return;
	}
	if entry.destroy(db).await.is_err() {
		eprintln!("Plaid revoke completed for connection {id}: retry record cleanup failed");
	}
}

pub(super) async fn after_commit(
	db: &Db,
	provider: &dyn Provider,
	key: &str,
	rows: &[PlaidConnection],
) {
	for row in rows {
		match ObjectBlob::query()
			.filter(|b| b.storage_path.eq(format!("{PREFIX}{}", row.id)))
			.first(db)
			.await
		{
			Ok(Some(entry)) => attempt(db, provider, key, entry).await,
			Ok(None) => {}
			Err(_) => {
				eprintln!(
					"Plaid revoke deferred for connection {}: database unavailable",
					row.id
				)
			}
		}
	}
}

pub(super) async fn retry(db: &Db, provider: &dyn Provider, key: &str) -> Result<(), DbError> {
	let mut after = None;
	loop {
		let mut query = ObjectBlob::query().filter(|b| b.content_type.eq(TYPE.to_owned()));
		if let Some(id) = after {
			query = query.filter(|b| b.id.gt(id));
		}
		let rows = query.order_by(|b| b.id.asc()).limit(50).all(db).await?;
		if rows.is_empty() {
			return Ok(());
		}
		for row in rows {
			after = Some(row.id);
			attempt(db, provider, key, row).await;
		}
	}
}
