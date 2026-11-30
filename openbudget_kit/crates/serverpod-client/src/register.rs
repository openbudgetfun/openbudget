//! Account and transaction register wire contracts.

use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
	pub id: Option<String>,
	pub entity_id: String,
	pub name: String,
	pub kind: String,
	pub currency_code: String,
	pub balance_source: String,
	pub balance_minor: i64,
	pub on_budget: bool,
	pub closed_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
	pub id: Option<String>,
	pub account_id: String,
	pub date: String,
	pub amount_minor: i64,
	pub description: String,
	pub memo: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionView {
	pub transaction: Transaction,
	pub account_currency_code: String,
	pub account_name: String,
	pub payee_name: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionPage {
	pub items: Vec<TransactionView>,
	pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionLineInput {
	#[serde(rename = "__className__")]
	class_name: &'static str,
	pub amount_minor: i64,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub envelope_id: Option<String>,
}

impl TransactionLineInput {
	pub fn new(amount_minor: i64, envelope_id: Option<String>) -> Self {
		Self {
			class_name: "TransactionLineInput",
			amount_minor,
			envelope_id,
		}
	}
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionInput {
	#[serde(rename = "__className__")]
	class_name: &'static str,
	pub account_id: String,
	pub date: String,
	pub amount_minor: i64,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub fx_rate: Option<String>,
	pub description: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub memo: Option<String>,
	pub status: &'static str,
	pub lines: Vec<TransactionLineInput>,
}

impl TransactionInput {
	pub fn new(
		account_id: String,
		date: String,
		amount_minor: i64,
		description: String,
		lines: Vec<TransactionLineInput>,
	) -> Self {
		Self {
			class_name: "TransactionInput",
			account_id,
			date,
			amount_minor,
			fx_rate: None,
			description,
			memo: None,
			status: "uncleared",
			lines,
		}
	}
}

impl Client {
	pub async fn list_accounts(&self, token: &str, entity_id: &str) -> Result<Vec<Account>, Error> {
		self.call(
			"account",
			"list",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	pub async fn create_on_budget_account(
		&self,
		token: &str,
		entity_id: &str,
		name: &str,
		kind: &str,
		currency_code: &str,
	) -> Result<Account, Error> {
		self.call("account", "create", &serde_json::json!({"entityId": entity_id, "name": name, "kind": kind, "currencyCode": currency_code, "balanceSource": "transactions", "onBudget": true, "openingBalanceMinor": null, "openingDate": null, "institutionId": null, "note": null}), Some(token)).await
	}

	pub async fn transaction_page(
		&self,
		token: &str,
		entity_id: &str,
		account_id: &str,
		cursor: Option<&str>,
	) -> Result<TransactionPage, Error> {
		let mut query = serde_json::json!({"__className__": "TransactionQuery", "entityId": entity_id, "accountId": account_id, "uncategorizedOnly": false, "limit": 50});
		if let Some(cursor) = cursor {
			query["cursor"] = cursor.into();
		}
		self.call(
			"transaction",
			"list",
			&serde_json::json!({"query": query}),
			Some(token),
		)
		.await
	}

	pub async fn find_duplicates(
		&self,
		token: &str,
		account_id: &str,
		date: &str,
		amount_minor: i64,
	) -> Result<Vec<TransactionView>, Error> {
		self.call(
			"transaction",
			"findDuplicates",
			&serde_json::json!({"accountId": account_id, "date": date, "amountMinor": amount_minor}),
			Some(token),
		)
		.await
	}

	pub async fn create_transaction(
		&self,
		token: &str,
		input: &TransactionInput,
	) -> Result<TransactionView, Error> {
		self.call(
			"transaction",
			"create",
			&serde_json::json!({"input": input}),
			Some(token),
		)
		.await
	}
}
