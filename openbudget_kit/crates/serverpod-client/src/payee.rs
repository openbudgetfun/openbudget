//! Payee management and category memory.

use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", tag = "__className__")]
pub struct Payee {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub id: Option<String>,
	pub entity_id: String,
	pub name: String,
	pub created_at: String,
}

impl Client {
	/// Creates a payee or returns the entity's existing payee with the same name.
	pub async fn create_payee(
		&self,
		token: &str,
		entity_id: &str,
		name: &str,
	) -> Result<Payee, Error> {
		self.call(
			"payee",
			"create",
			&serde_json::json!({"entityId": entity_id, "name": name}),
			Some(token),
		)
		.await
	}

	/// Loads one owned payee.
	pub async fn get_payee(&self, token: &str, payee_id: &str) -> Result<Payee, Error> {
		self.call(
			"payee",
			"get",
			&serde_json::json!({"payeeId": payee_id}),
			Some(token),
		)
		.await
	}

	/// Renames a payee. The server rejects names already used by another payee
	/// in the entity.
	pub async fn rename_payee(
		&self,
		token: &str,
		payee_id: &str,
		name: &str,
	) -> Result<Payee, Error> {
		self.call(
			"payee",
			"update",
			&serde_json::json!({"payeeId": payee_id, "name": name}),
			Some(token),
		)
		.await
	}

	/// Returns the most recent coded envelope for this payee, if any. For a
	/// split, the largest absolute coded line wins, then envelope and line ID.
	pub async fn last_used_envelope_id(
		&self,
		token: &str,
		entity_id: &str,
		payee_id: &str,
	) -> Result<Option<String>, Error> {
		self.call(
			"payee",
			"lastUsedEnvelopeId",
			&serde_json::json!({"entityId": entity_id, "payeeId": payee_id}),
			Some(token),
		)
		.await
	}

	/// Moves the source's transactions, recurring schedules and rules to the
	/// target, then deletes the source. Returns the number of transactions moved.
	pub async fn merge_payees(
		&self,
		token: &str,
		source_payee_id: &str,
		target_payee_id: &str,
	) -> Result<usize, Error> {
		self.call(
			"payee",
			"merge",
			&serde_json::json!({"sourcePayeeId": source_payee_id, "targetPayeeId": target_payee_id}),
			Some(token),
		)
		.await
	}

	/// Deletes a payee, clears its references and returns the deleted payee.
	pub async fn delete_payee(&self, token: &str, payee_id: &str) -> Result<Payee, Error> {
		self.call(
			"payee",
			"delete",
			&serde_json::json!({"payeeId": payee_id}),
			Some(token),
		)
		.await
	}
}
