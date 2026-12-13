//! Account editing and balances in account-currency minor units.

use serde::Deserialize;
use serde::Serialize;

use crate::Account;
use crate::Client;
use crate::Error;

/// What an account holds or owes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountKind {
	Cash,
	Checking,
	Savings,
	CreditCard,
	Loan,
	Mortgage,
	Investment,
	Crypto,
	Property,
	Vehicle,
	OtherAsset,
	OtherLiability,
}

/// How the server calculates an account's cached balance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountBalanceSource {
	Transactions,
	Valuations,
}

/// The arguments to create an account and its opening balance.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAccount<'a> {
	pub entity_id: &'a str,
	pub name: &'a str,
	pub kind: AccountKind,
	pub currency_code: &'a str,
	pub balance_source: Option<AccountBalanceSource>,
	pub on_budget: Option<bool>,
	/// Signed amount in account minor units.
	pub opening_balance_minor: Option<i64>,
	/// UTC ISO 8601 calendar date. `None` uses today in the entity's time zone.
	pub opening_date: Option<&'a str>,
	pub institution_id: Option<&'a str>,
	pub note: Option<&'a str>,
}

/// Mutable account fields. A null field normally preserves its value.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAccount<'a> {
	pub account_id: &'a str,
	pub name: Option<&'a str>,
	pub kind: Option<AccountKind>,
	pub on_budget: Option<bool>,
	pub institution_id: Option<&'a str>,
	/// When true, removes the institution even if an ID is supplied.
	pub clear_institution: Option<bool>,
	/// Pass an empty string to clear the note.
	pub note: Option<&'a str>,
	pub sort_order: Option<i32>,
}

impl<'a> UpdateAccount<'a> {
	pub fn new(account_id: &'a str) -> Self {
		Self {
			account_id,
			name: None,
			kind: None,
			on_budget: None,
			institution_id: None,
			clear_institution: None,
			note: None,
			sort_order: None,
		}
	}
}

/// The account model returned by account write endpoints.
#[derive(Clone, Debug, Deserialize)]
#[serde(transparent)]
pub struct AccountDetails {
	pub account: Account,
}

/// Current account balances in account minor units.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountBalancesView {
	/// Cached working balance, or latest valuation for a valuations account.
	pub balance_minor: i64,
	/// Includes reconciled transactions.
	pub cleared_minor: i64,
	pub uncleared_minor: i64,
}

impl Client {
	/// Creates the account and its opening transaction or valuation atomically.
	/// A zero opening balance creates no opening transaction.
	pub async fn create_account(
		&self,
		token: &str,
		input: &CreateAccount<'_>,
	) -> Result<AccountDetails, Error> {
		self.call("account", "create", input, Some(token)).await
	}

	/// Updates account metadata. The server validates kind changes and fixes
	/// budget membership once the account has non-opening transactions.
	pub async fn update_account(
		&self,
		token: &str,
		input: &UpdateAccount<'_>,
	) -> Result<AccountDetails, Error> {
		self.call("account", "update", input, Some(token)).await
	}

	/// Closes an account whose cached balance is zero.
	pub async fn close_account(
		&self,
		token: &str,
		account_id: &str,
	) -> Result<AccountDetails, Error> {
		self.call(
			"account",
			"close",
			&serde_json::json!({"accountId": account_id}),
			Some(token),
		)
		.await
	}

	/// Reopens a closed account.
	pub async fn reopen_account(
		&self,
		token: &str,
		account_id: &str,
	) -> Result<AccountDetails, Error> {
		self.call(
			"account",
			"reopen",
			&serde_json::json!({"accountId": account_id}),
			Some(token),
		)
		.await
	}

	/// Loads working, cleared and uncleared balances in account minor units.
	pub async fn account_balances(
		&self,
		token: &str,
		account_id: &str,
	) -> Result<AccountBalancesView, Error> {
		self.call(
			"account",
			"getBalances",
			&serde_json::json!({"accountId": account_id}),
			Some(token),
		)
		.await
	}
}
