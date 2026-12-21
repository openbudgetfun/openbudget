//! Leaving OpenBudget: deleting the signed-in account and exporting all of
//! its budgets first.

use serde_json::json;

use crate::Client;
use crate::Error;
use crate::ServerException;

/// Why the server did not delete the account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountDeletionRefusal {
	/// An OpenBudget Plus subscription still renews.
	SubscriptionRenews,
	/// Anything else: the connection, the server or the session.
	Other,
}

/// Why the server did not delete a budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetDeletionRefusal {
	/// The typed name does not match the budget's name.
	NameMismatch,
	/// Only the budget's owner can delete it.
	NotOwner,
	/// The budget is already gone.
	Gone,
	/// Anything else.
	Other,
}

impl AccountDeletionRefusal {
	/// Sorts a failed `delete_my_account` call.
	pub fn of(error: &Error) -> Self {
		match error {
			Error::Server {
				exception: Some(ServerException::Validation),
				..
			} => Self::SubscriptionRenews,
			_ => Self::Other,
		}
	}
}

impl BudgetDeletionRefusal {
	/// Sorts a failed `delete_entity` call.
	pub fn of(error: &Error) -> Self {
		match error {
			Error::Server {
				exception: Some(ServerException::Validation),
				..
			} => Self::NameMismatch,
			Error::Server {
				exception: Some(ServerException::Forbidden),
				..
			} => Self::NotOwner,
			Error::Server {
				exception: Some(ServerException::NotFound),
				..
			} => Self::Gone,
			_ => Self::Other,
		}
	}
}

impl Client {
	/// Deletes the signed-in account and every budget it owns. The session
	/// stops working once this returns.
	pub async fn delete_my_account(&self, token: &str) -> Result<(), Error> {
		self.call("settings", "deleteAccount", &json!({}), Some(token)).await
	}

	/// Returns a short-lived link that downloads every budget the account
	/// owns as one JSON file.
	pub async fn create_account_export_link(&self, token: &str) -> Result<String, Error> {
		self.call("settings", "createExportLink", &json!({}), Some(token))
			.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn server(exception: Option<ServerException>) -> Error {
		Error::Server { status: 400, exception }
	}

	#[test]
	fn account_refusals_are_sorted() {
		assert_eq!(
			AccountDeletionRefusal::of(&server(Some(ServerException::Validation))),
			AccountDeletionRefusal::SubscriptionRenews
		);
		assert_eq!(AccountDeletionRefusal::of(&server(None)), AccountDeletionRefusal::Other);
		assert_eq!(AccountDeletionRefusal::of(&Error::Transport), AccountDeletionRefusal::Other);
	}

	#[test]
	fn budget_refusals_are_sorted() {
		let cases = [
			(Some(ServerException::Validation), BudgetDeletionRefusal::NameMismatch),
			(Some(ServerException::Forbidden), BudgetDeletionRefusal::NotOwner),
			(Some(ServerException::NotFound), BudgetDeletionRefusal::Gone),
			(Some(ServerException::Other), BudgetDeletionRefusal::Other),
			(None, BudgetDeletionRefusal::Other),
		];
		for (exception, expected) in cases {
			assert_eq!(BudgetDeletionRefusal::of(&server(exception)), expected);
		}
	}
}
