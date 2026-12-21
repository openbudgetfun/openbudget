//! Leaving OpenBudget: deleting the signed-in account and exporting all of
//! its budgets first.

use serde_json::json;

use crate::Client;
use crate::Error;
use crate::ServerException;

/// The scope a sign-in carries when its server lets people delete their own
/// account. Without it the app sends a deletion request to support instead.
pub const SELF_SERVE_DELETION_SCOPE: &str = "account.deleteSelf";

impl crate::AuthSuccess {
	/// Whether the server that signed this in lets people delete their own
	/// account.
	pub fn allows_self_serve_deletion(&self) -> bool {
		self.scope_names
			.iter()
			.any(|scope| scope == SELF_SERVE_DELETION_SCOPE)
	}
}

/// Why the server did not delete the account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountDeletionRefusal {
	/// An OpenBudget Plus subscription still renews.
	SubscriptionRenews,
	/// A payment the person started may still complete.
	PaymentInProgress,
	/// The session's sign-in is too old: sign in again, then retry.
	SignInAgain,
	/// This server does not let people delete their own account; a deletion
	/// request to support is the way.
	Unavailable,
	/// No answer came back, so the account may or may not be deleted.
	NoAnswer,
	/// Anything else: the server refused or failed, and nothing changed.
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
			Error::Server {
				exception: Some(ServerException::PaymentInProgress),
				..
			} => Self::PaymentInProgress,
			Error::Server {
				exception: Some(ServerException::ReauthenticationRequired),
				..
			} => Self::SignInAgain,
			Error::Server {
				exception: Some(ServerException::SelfServeDeletionUnavailable),
				..
			} => Self::Unavailable,
			// The request may have reached the server and the reply been
			// lost on the way back, or a gateway gave up waiting.
			Error::Transport | Error::InvalidPayload => Self::NoAnswer,
			Error::Server {
				status: 502..=504,
				exception: None,
			} => Self::NoAnswer,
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
		assert_eq!(
			AccountDeletionRefusal::of(&server(Some(ServerException::PaymentInProgress))),
			AccountDeletionRefusal::PaymentInProgress
		);
		assert_eq!(
			AccountDeletionRefusal::of(&server(Some(ServerException::ReauthenticationRequired))),
			AccountDeletionRefusal::SignInAgain
		);
		assert_eq!(
			AccountDeletionRefusal::of(&server(Some(ServerException::SelfServeDeletionUnavailable))),
			AccountDeletionRefusal::Unavailable
		);
		assert_eq!(AccountDeletionRefusal::of(&server(None)), AccountDeletionRefusal::Other);
		assert_eq!(
			AccountDeletionRefusal::of(&Error::Server {
				status: 500,
				exception: Some(ServerException::Other)
			}),
			AccountDeletionRefusal::Other
		);
		assert_eq!(AccountDeletionRefusal::of(&Error::Transport), AccountDeletionRefusal::NoAnswer);
		assert_eq!(
			AccountDeletionRefusal::of(&Error::Server { status: 504, exception: None }),
			AccountDeletionRefusal::NoAnswer
		);
	}

	#[test]
	fn the_deletion_scope_turns_self_serve_on() {
		let mut auth: crate::AuthSuccess = serde_json::from_value(json!({
			"authStrategy": "jwt", "token": "t", "authUserId": "u", "scopeNames": [],
		}))
		.unwrap();
		assert!(!auth.allows_self_serve_deletion());
		auth.scope_names.push(SELF_SERVE_DELETION_SCOPE.to_owned());
		assert!(auth.allows_self_serve_deletion());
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
