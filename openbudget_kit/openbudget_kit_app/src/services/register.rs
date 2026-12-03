//! Shared write boundary for quick spending and the full register.
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::TransactionInput;
use openbudget_serverpod_client::TransactionView;

use super::session::Session;
use super::session::SessionError;

/// Whether the account can receive a manually recorded transaction.
pub(crate) fn is_writable(account: &Account, entity_id: &str) -> bool {
	account.entity_id == entity_id
		&& account.balance_source == "transactions"
		&& account.closed_at.is_none()
		&& account.id.is_some()
}

/// Posts the exact minor units and lines entered for the chosen account.
pub(crate) async fn save(
	session: &Session,
	generation: u64,
	input: TransactionInput,
) -> Result<TransactionView, SessionError> {
	if session.generation() != generation {
		return Err(SessionError::Changed);
	}

	session
		.request(move |client, token| {
			let input = input.clone();
			async move { client.create_transaction(&token, &input).await }
		})
		.await
}
