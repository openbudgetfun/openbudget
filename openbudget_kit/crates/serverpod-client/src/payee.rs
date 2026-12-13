//! Payee category memory.

use crate::Client;
use crate::Error;

impl Client {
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
}
