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
	pub description: Option<String>,
	pub memo: Option<String>,
	#[serde(default)]
	pub revision: i64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionView {
	pub transaction: Transaction,
	pub account_currency_code: String,
	pub account_name: String,
	pub payee_name: Option<String>,
	pub transfer_peer: Option<TransferPeer>,
	#[serde(default)]
	pub lines: Vec<TransactionLine>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionLine {
	pub ledger_account_id: Option<String>,
}

/// The other account's display name on a linked transfer leg.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferPeer {
	pub account_name: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionPage {
	pub items: Vec<TransactionView>,
	pub next_cursor: Option<String>,
}

/// A CSV posting in the target account's minor units.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRow {
	#[serde(rename = "__className__")]
	class_name: &'static str,
	pub date: String,
	pub amount_minor: i64,
	pub description: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub external_id: Option<String>,
}

impl ImportRow {
	pub fn new(
		date: String,
		amount_minor: i64,
		description: String,
		external_id: Option<String>,
	) -> Self {
		Self {
			class_name: "ImportRow",
			date,
			amount_minor,
			description,
			external_id,
		}
	}
}

/// Serverpod returns aggregate counts and errors indexed into the submitted batch.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
	pub inserted_count: usize,
	pub skipped_duplicate_count: usize,
	pub errors: Vec<String>,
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

/// How the receiving leg of a transfer is priced.
#[derive(Clone, Copy, Debug)]
pub enum TransferReceipt {
	SameCurrency,
	Explicit(i64),
	MarketRate,
}

/// Transfer details as accepted by Serverpod. Amounts are positive minor units.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferInput {
	#[serde(rename = "__className__")]
	class_name: &'static str,
	from_account_id: String,
	to_account_id: String,
	date: String,
	from_amount_minor: i64,
	#[serde(skip_serializing_if = "Option::is_none")]
	to_amount_minor: Option<i64>,
	use_market_rate: bool,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub envelope_id: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub memo: Option<String>,
	status: &'static str,
}

impl TransferInput {
	pub fn new(
		from_account_id: String,
		to_account_id: String,
		date: String,
		from_amount_minor: i64,
		receipt: TransferReceipt,
	) -> Self {
		Self {
			class_name: "TransferInput",
			from_account_id,
			to_account_id,
			date,
			from_amount_minor,
			to_amount_minor: match receipt {
				TransferReceipt::Explicit(amount) => Some(amount),
				_ => None,
			},
			use_market_rate: matches!(receipt, TransferReceipt::MarketRate),
			envelope_id: None,
			memo: None,
			status: "uncleared",
		}
	}
}

/// The stored rate the server would use for this currency pair and date.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FxQuoteView {
	pub from_currency_code: String,
	pub to_currency_code: String,
	pub rate: String,
	pub rate_date: String,
	pub source: String,
	pub is_stale: bool,
}

impl Client {
	/// Imports one ordered batch. Missing external IDs are derived by Serverpod.
	pub async fn import_rows(
		&self,
		token: &str,
		account_id: &str,
		rows: &[ImportRow],
	) -> Result<ImportResult, Error> {
		self.call(
			"transaction",
			"importRows",
			&serde_json::json!({"accountId": account_id, "rows": rows}),
			Some(token),
		)
		.await
	}

	pub async fn list_accounts(&self, token: &str, entity_id: &str) -> Result<Vec<Account>, Error> {
		self.call(
			"account",
			"list",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Lists accounts across entities owned by the authenticated caller.
	pub async fn list_all_accounts(&self, token: &str) -> Result<Vec<Account>, Error> {
		self.call("account", "listAll", &serde_json::json!({}), Some(token))
			.await
	}

	/// Resolves the stored quote for an ISO 8601 UTC transfer date.
	pub async fn fx_quote(
		&self,
		token: &str,
		from_currency_code: &str,
		to_currency_code: &str,
		date: &str,
	) -> Result<FxQuoteView, Error> {
		self.call(
			"fxRate",
			"quote",
			&serde_json::json!({"fromCurrencyCode": from_currency_code, "toCurrencyCode": to_currency_code, "date": date}),
			Some(token),
		)
		.await
	}

	/// Creates the linked outgoing and incoming legs in one server transaction.
	pub async fn create_transfer(
		&self,
		token: &str,
		input: &TransferInput,
	) -> Result<[TransactionView; 2], Error> {
		self.call(
			"transaction",
			"createTransfer",
			&serde_json::json!({"input": input}),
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
