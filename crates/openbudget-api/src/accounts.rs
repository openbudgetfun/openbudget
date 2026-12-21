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
	/// Last balance supplied by a linked bank, when available.
	pub reported_balance_minor: Option<i64>,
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

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountValuation {
	pub id: String,
	pub account_id: String,
	pub valuation_date: String,
	pub value_minor: i64,
	pub source: String,
	pub note: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Institution {
	pub id: String,
	pub name: String,
	pub website: Option<String>,
}

/// The whole account as `account/get` answers it.
///
/// The bank link's identifiers are not part of it: a linked bank is
/// managed, refreshed and removed through the bank-link calls, which name
/// the connection themselves, and an account shows only what the bank
/// last reported (`reported_balance_minor`, `reported_balance_at`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
	pub id: String,
	pub entity_id: String,
	pub name: String,
	pub kind: AccountKind,
	pub currency_code: String,
	pub balance_source: AccountBalanceSource,
	/// Account minor units.
	pub balance_minor: i64,
	pub on_budget: bool,
	pub institution_id: Option<String>,
	pub reported_balance_minor: Option<i64>,
	pub reported_balance_at: Option<String>,
	pub ledger_account_id: Option<String>,
	pub reconciled_through_date: Option<String>,
	pub note: Option<String>,
	pub sort_order: i32,
	pub closed_at: Option<String>,
	pub created_at: String,
	pub updated_at: String,
}

/// Fetch notes only when editing, keeping the register's lightweight rows.
#[derive(Clone, Debug, Deserialize)]
pub struct AccountNote {
	pub id: String,
	pub note: Option<String>,
}

impl Client {
	pub async fn closed_accounts(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<Account>, Error> {
		let mut rows: Vec<Account> = self
			.call(
				"account",
				"list",
				&serde_json::json!({"entityId":entity_id,"includeClosed":true}),
				Some(token),
			)
			.await?;
		rows.retain(|row| row.closed_at.is_some() && row.entity_id == entity_id);
		Ok(rows)
	}

	/// Loads one account in full.
	pub async fn account(&self, token: &str, id: &str) -> Result<AccountView, Error> {
		let row: AccountView = self
			.call("account", "get", &serde_json::json!({"accountId": id}), Some(token))
			.await?;
		if row.id != id {
			return Err(Error::InvalidPayload);
		}
		Ok(row)
	}

	/// Sets the order of a book's accounts. Supply every open account of
	/// the book exactly once.
	pub async fn reorder_accounts(
		&self,
		token: &str,
		entity_id: &str,
		account_ids: &[&str],
	) -> Result<Vec<AccountView>, Error> {
		self.call(
			"account",
			"reorder",
			&serde_json::json!({"entityId": entity_id, "accountIds": account_ids}),
			Some(token),
		)
		.await
	}

	pub async fn account_note(&self, token: &str, id: &str) -> Result<AccountNote, Error> {
		let row: AccountNote = self
			.call(
				"account",
				"get",
				&serde_json::json!({"accountId":id}),
				Some(token),
			)
			.await?;
		if row.id != id {
			return Err(Error::InvalidPayload);
		}
		Ok(row)
	}

	pub async fn institutions(
		&self,
		token: &str,
		country: &str,
		query: &str,
	) -> Result<Vec<Institution>, Error> {
		let method = if query.trim().is_empty() {
			"list"
		} else {
			"search"
		};
		self.call(
			"institution",
			method,
			&serde_json::json!({"locationCode":country,"query":query.trim()}),
			Some(token),
		)
		.await
	}

	pub async fn list_valuations(
		&self,
		token: &str,
		id: &str,
	) -> Result<Vec<AccountValuation>, Error> {
		let rows: Vec<AccountValuation> = self
			.call(
				"account",
				"listValuations",
				&serde_json::json!({"accountId":id}),
				Some(token),
			)
			.await?;
		if rows.iter().any(|row| row.account_id != id) {
			return Err(Error::InvalidPayload);
		}
		Ok(rows)
	}

	pub async fn set_valuation(
		&self,
		token: &str,
		id: &str,
		date: &str,
		value_minor: i64,
		note: Option<&str>,
	) -> Result<AccountValuation, Error> {
		self.call(
			"account",
			"setValuation",
			&serde_json::json!({"accountId":id,"valuationDate":date,"valueMinor":value_minor,"note":note}),
			Some(token),
		)
		.await
	}

	pub async fn delete_valuation(&self, token: &str, id: &str) -> Result<(), Error> {
		self.account_delete_result(
			token,
			"deleteValuation",
			serde_json::json!({"valuationId":id}),
		)
		.await
	}

	pub async fn delete_account(&self, token: &str, id: &str) -> Result<(), Error> {
		self.account_delete_result(token, "delete", serde_json::json!({"accountId":id}))
			.await
	}

	async fn account_delete_result(
		&self,
		token: &str,
		method: &str,
		body: serde_json::Value,
	) -> Result<(), Error> {
		let reply: serde_json::Value = self.call("account", method, &body, Some(token)).await?;
		if !reply.is_null() && reply["ok"] != true {
			return Err(Error::InvalidPayload);
		}
		Ok(())
	}
}
