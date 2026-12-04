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
	/// The product and terms, stored with the account in one write.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub terms: Option<crate::AccountTermsInput>,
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

/// The account model with its editing, ordering and connection metadata.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename = "Account", rename_all = "camelCase", tag = "__className__")]
pub struct AccountDetails {
	#[serde(flatten)]
	pub account: Account,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub institution_id: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub plaid_connection_id: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub plaid_account_id: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reported_balance_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reported_balance_at: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub ledger_account_id: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reconciled_through_date: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub note: Option<String>,
	pub sort_order: i32,
	pub created_at: String,
	pub updated_at: String,
}

/// Current account balances and the date of the last completed reconciliation.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", tag = "__className__")]
pub struct AccountBalancesView {
	pub account_id: String,
	pub currency_code: String,
	/// Cached working balance, or latest valuation for a valuations account.
	pub balance_minor: i64,
	/// Includes reconciled transactions.
	pub cleared_minor: i64,
	pub uncleared_minor: i64,
	/// The institution's reported balance, when available.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reported_balance_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reported_balance_at: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reconciled_through_date: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ValuationSource {
	Manual,
	Plaid,
	Wallet,
	Imported,
}

/// The value of an account starting on a calendar date.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", tag = "__className__")]
pub struct AccountValuation {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub id: Option<String>,
	pub account_id: String,
	pub valuation_date: String,
	pub value_minor: i64,
	pub source: ValuationSource,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub note: Option<String>,
	pub created_at: String,
	pub updated_at: String,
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

	/// Loads one owned account with its editing metadata.
	pub async fn get_account(
		&self,
		token: &str,
		account_id: &str,
	) -> Result<AccountDetails, Error> {
		self.call(
			"account",
			"get",
			&serde_json::json!({"accountId": account_id}),
			Some(token),
		)
		.await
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

	/// Replaces the display order. Supply every account ID in the entity once.
	pub async fn reorder_accounts(
		&self,
		token: &str,
		entity_id: &str,
		account_ids: &[&str],
	) -> Result<Vec<AccountDetails>, Error> {
		self.call(
			"account",
			"reorder",
			&serde_json::json!({"entityId": entity_id, "accountIds": account_ids}),
			Some(token),
		)
		.await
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

	/// Deletes the account, its transactions and its valuations. Restrictions on
	/// deleting reconciled and period-locked transactions also apply here.
	pub async fn delete_account(&self, token: &str, account_id: &str) -> Result<(), Error> {
		self.call(
			"account",
			"delete",
			&serde_json::json!({"accountId": account_id}),
			Some(token),
		)
		.await
	}

	/// Loads working, cleared and uncleared balances in account minor units,
	/// plus the reported balance and latest reconciliation date if present.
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

	/// Lists an account's valuations newest first.
	pub async fn list_account_valuations(
		&self,
		token: &str,
		account_id: &str,
	) -> Result<Vec<AccountValuation>, Error> {
		self.call(
			"account",
			"listValuations",
			&serde_json::json!({"accountId": account_id}),
			Some(token),
		)
		.await
	}

	/// Sets one manual valuation for the UTC ISO 8601 calendar date and
	/// recomputes the account's cached balance.
	pub async fn set_account_valuation(
		&self,
		token: &str,
		account_id: &str,
		valuation_date: &str,
		value_minor: i64,
		note: Option<&str>,
	) -> Result<AccountValuation, Error> {
		self.call(
			"account",
			"setValuation",
			&serde_json::json!({
				"accountId": account_id, "valuationDate": valuation_date,
				"valueMinor": value_minor, "note": note,
			}),
			Some(token),
		)
		.await
	}

	/// Removes a valuation and recomputes the account's cached balance.
	pub async fn delete_account_valuation(
		&self,
		token: &str,
		valuation_id: &str,
	) -> Result<(), Error> {
		self.call(
			"account",
			"deleteValuation",
			&serde_json::json!({"valuationId": valuation_id}),
			Some(token),
		)
		.await
	}
}
