//! Account and transaction register wire contracts.

use std::collections::HashMap;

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
	/// The Books account this bank account posts to, on a budget that keeps
	/// books.
	#[serde(default)]
	pub ledger_account_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
	pub id: Option<String>,
	pub account_id: String,
	pub date: String,
	pub amount_minor: i64,
	pub base_amount_minor: Option<i64>,
	pub fx_rate: Option<String>,
	pub fx_rate_date: Option<String>,
	pub fx_rate_source: Option<FxRateSource>,
	pub kind: Option<TransactionKind>,
	/// Whether it is from before its account's opening balance: a record
	/// that changes no balance and no plan.
	#[serde(default)]
	pub history: bool,
	pub status: Option<TransactionStatus>,
	pub flag: Option<TransactionFlag>,
	pub payee_id: Option<String>,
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
	/// The linked bank's own category, as information. Never an envelope.
	#[serde(default)]
	pub bank_category: Option<String>,
	/// What the bank says was charged where it was spent, when that is
	/// another currency.
	#[serde(default)]
	pub original_amount_minor: Option<i64>,
	#[serde(default)]
	pub original_currency_code: Option<String>,
	pub transfer_peer: Option<TransferPeer>,
	#[serde(default)]
	pub lines: Vec<TransactionLine>,
	/// The book entry made from this bank line, when one exists. Only the
	/// Books bank list fills it.
	#[serde(default)]
	pub booked_journal_id: Option<String>,
	/// A posted entry booked by hand that is probably this line: same
	/// amount on this account within a week. Only the Books bank list
	/// fills it, for lines not yet booked.
	#[serde(default)]
	pub suggested_journal_id: Option<String>,
	#[serde(default)]
	pub suggested_journal_reference: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionLine {
	pub id: Option<String>,
	pub transaction_id: Option<String>,
	pub amount_minor: Option<i64>,
	pub base_amount_minor: Option<i64>,
	pub envelope_id: Option<String>,
	pub ledger_account_id: Option<String>,
	pub tax_category_code: Option<String>,
	pub business_use_percent: Option<i32>,
	pub sales_tax_minor: Option<i64>,
	pub memo: Option<String>,
}

/// The linked transfer leg, including its amount in the other account's currency.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferPeer {
	pub transfer_id: Option<String>,
	pub transaction_id: Option<String>,
	pub account_id: Option<String>,
	pub account_name: String,
	pub entity_id: Option<String>,
	pub amount_minor: Option<i64>,
	pub currency_code: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionPage {
	pub items: Vec<TransactionView>,
	pub next_cursor: Option<String>,
}

/// Transaction state, including the lock set by reconciliation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransactionStatus {
	Uncleared,
	Cleared,
	Reconciled,
}

/// States accepted by the bulk status action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClearanceStatus {
	Uncleared,
	Cleared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransactionFlag {
	Red,
	Orange,
	Yellow,
	Green,
	Blue,
	Purple,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransactionKind {
	Standard,
	OpeningBalance,
	BalanceAdjustment,
	FxRevaluation,
}

/// Provenance of the exact decimal rate on a transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FxRateSource {
	Identity,
	Market,
	Implied,
	Manual,
}

/// Filters for one page, ordered newest first by date and ID.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionQuery {
	pub entity_id: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub account_id: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub envelope_id: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub payee_id: Option<String>,
	/// Inclusive calendar date in UTC ISO 8601 format.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub from_date: Option<String>,
	/// Inclusive calendar date in UTC ISO 8601 format.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub to_date: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub status: Option<TransactionStatus>,
	/// Includes only transactions with an uncategorised on-budget outflow line.
	pub uncategorized_only: bool,
	/// Case-insensitive match on description, memo or payee name.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub search: Option<String>,
	/// Accepted range is 1–200.
	pub limit: i32,
	/// Pass the previous page's `next_cursor` unchanged.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub cursor: Option<String>,
}

impl TransactionQuery {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			account_id: None,
			envelope_id: None,
			payee_id: None,
			from_date: None,
			to_date: None,
			status: None,
			uncategorized_only: false,
			search: None,
			limit: 50,
			cursor: None,
		}
	}
}

/// Statement comparison and the writes performed by reconciliation.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileResult {
	/// Cleared and reconciled balance through the statement date, before adjustment.
	pub cleared_balance_minor: i64,
	/// Statement balance minus the cleared balance.
	pub difference_minor: i64,
	pub adjustment_transaction_id: Option<String>,
	pub reconciled_count: usize,
}

/// A CSV posting in the target account's minor units.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRow {
	pub date: String,
	pub amount_minor: i64,
	pub description: String,
	/// Creates or reuses a payee by exact name.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub payee_name: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub memo: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub external_id: Option<String>,
	/// The category chosen for the row, in place of its payee's rule.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub envelope_id: Option<String>,
	/// How many rows before this one in the whole statement have its day,
	/// amount and description. A statement sent in several batches says so
	/// where an earlier batch may hold them; otherwise the server counts
	/// within the batch.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub occurrence: Option<usize>,
}

impl ImportRow {
	pub fn new(
		date: String,
		amount_minor: i64,
		description: String,
		external_id: Option<String>,
	) -> Self {
		Self {
			date,
			amount_minor,
			description,
			payee_name: None,
			memo: None,
			external_id,
			envelope_id: None,
			occurrence: None,
		}
	}
}

/// The most rows, or payees, one import or review batch may hold.
pub const MAX_IMPORT_ROWS: usize = 1_000;

/// The API returns aggregate counts and errors indexed into the submitted batch.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
	pub inserted_count: usize,
	pub skipped_duplicate_count: usize,
	pub errors: Vec<String>,
	/// What each inserted row became.
	#[serde(default)]
	pub inserted: Vec<ImportedRow>,
}

/// A transaction an import added, and the place of its row in the batch.
#[derive(Clone, Debug, Deserialize)]
pub struct ImportedRow {
	pub row: usize,
	pub transaction: TransactionView,
}

/// What is already known about a batch of statement rows.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ImportReview {
	/// The places of the rows that look like movements the account has.
	pub duplicates: Vec<usize>,
	/// Each payee's category: its enabled rule's, or the last one used.
	pub categories: HashMap<String, String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionLineInput {
	pub amount_minor: i64,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub envelope_id: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub ledger_account_id: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub tax_category_code: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub business_use_percent: Option<i32>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub sales_tax_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub memo: Option<String>,
}

impl TransactionLineInput {
	pub fn new(amount_minor: i64, envelope_id: Option<String>) -> Self {
		Self {
			amount_minor,
			envelope_id,
			ledger_account_id: None,
			tax_category_code: None,
			business_use_percent: None,
			sales_tax_minor: None,
			memo: None,
		}
	}
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionInput {
	pub account_id: String,
	pub date: String,
	pub amount_minor: i64,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub fx_rate: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub payee_id: Option<String>,
	/// Creates or reuses a payee by exact name when no ID is supplied.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub payee_name: Option<String>,
	pub description: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub memo: Option<String>,
	pub status: &'static str,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub flag: Option<TransactionFlag>,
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
			account_id,
			date,
			amount_minor,
			fx_rate: None,
			payee_id: None,
			payee_name: None,
			description,
			memo: None,
			status: "uncleared",
			flag: None,
			lines,
		}
	}

	pub fn with_status(mut self, status: TransactionStatus) -> Self {
		self.status = match status {
			TransactionStatus::Uncleared => "uncleared",
			TransactionStatus::Cleared => "cleared",
			TransactionStatus::Reconciled => "reconciled",
		};
		self
	}
}

/// How the receiving leg of a transfer is priced.
#[derive(Clone, Copy, Debug)]
pub enum TransferReceipt {
	SameCurrency,
	Explicit(i64),
	MarketRate,
}

/// Transfer details accepted by the API. Amounts are positive minor units.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferInput {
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
	pub status: TransactionStatus,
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
			status: TransactionStatus::Uncleared,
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

/// Full wire response, including provider time. Identity quotes have no fetch.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FxQuoteResponse {
	#[serde(flatten)]
	pub quote: FxQuoteView,
	pub fetched_at: Option<String>,
}

impl Client {
	/// Imports one ordered batch. Missing external IDs are derived by the server.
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

	/// Checks up to [`MAX_IMPORT_ROWS`] rows against the account at once, as
	/// [`Client::find_duplicates`] does for one, and finds the category each
	/// of `payee_ids` files under. Only each row's date and amount is sent.
	pub async fn review_import(
		&self,
		token: &str,
		account_id: &str,
		rows: &[ImportRow],
		payee_ids: &[String],
	) -> Result<ImportReview, Error> {
		let rows: Vec<_> = rows
			.iter()
			.map(|row| serde_json::json!({"date": row.date, "amountMinor": row.amount_minor}))
			.collect();
		self.call(
			"transaction",
			"reviewImport",
			&serde_json::json!({"accountId": account_id, "rows": rows, "payeeIds": payee_ids}),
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
		Ok(self.fx_quote_with_metadata(token, from_currency_code, to_currency_code, date).await?.quote)
	}

	/// Includes the earlier fetch timestamp of the two legs of a market quote.
	pub async fn fx_quote_with_metadata(
		&self,
		token: &str,
		from_currency_code: &str,
		to_currency_code: &str,
		date: &str,
	) -> Result<FxQuoteResponse, Error> {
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

	/// Loads a transaction with its split lines and linked transfer leg.
	pub async fn get_transaction(
		&self,
		token: &str,
		transaction_id: &str,
	) -> Result<TransactionView, Error> {
		self.call(
			"transaction",
			"get",
			&serde_json::json!({"transactionId": transaction_id}),
			Some(token),
		)
		.await
	}

	/// Lists one keyset page of an entity's transactions using the full server filter.
	pub async fn list_transactions(
		&self,
		token: &str,
		query: &TransactionQuery,
	) -> Result<TransactionPage, Error> {
		self.call(
			"transaction",
			"list",
			&serde_json::json!({"query": query}),
			Some(token),
		)
		.await
	}

	/// Replaces a transaction and its lines. Reconciled rows must be unlocked
	/// before changing money. Use `update_transfer` for linked transfer legs.
	pub async fn update_transaction(
		&self,
		token: &str,
		transaction_id: &str,
		input: &TransactionInput,
	) -> Result<TransactionView, Error> {
		self.call(
			"transaction",
			"update",
			&serde_json::json!({"transactionId": transaction_id, "input": input}),
			Some(token),
		)
		.await
	}

	/// Deletes the transaction. Deleting either leg of a transfer deletes both.
	/// The server rejects deletion of reconciled or period-locked rows.
	pub async fn delete_transaction(&self, token: &str, transaction_id: &str) -> Result<(), Error> {
		self.call(
			"transaction",
			"delete",
			&serde_json::json!({"transactionId": transaction_id}),
			Some(token),
		)
		.await
	}

	/// Deletes up to 200 transactions, or none of them if any cannot be, and
	/// returns how many went.
	pub async fn delete_transactions(
		&self,
		token: &str,
		transaction_ids: &[String],
	) -> Result<usize, Error> {
		self.call(
			"transaction",
			"deleteMany",
			&serde_json::json!({"transactionIds": transaction_ids}),
			Some(token),
		)
		.await
	}

	/// Atomically marks the selected rows cleared or uncleared and returns the
	/// changed count. Either status unlocks a previously reconciled row.
	pub async fn set_transaction_status(
		&self,
		token: &str,
		transaction_ids: &[&str],
		status: ClearanceStatus,
	) -> Result<usize, Error> {
		self.call(
			"transaction",
			"setStatus",
			&serde_json::json!({"transactionIds": transaction_ids, "status": status}),
			Some(token),
		)
		.await
	}

	/// Replaces both linked legs and returns them in outgoing, incoming order.
	/// Reconciled legs must be unlocked before changing money.
	pub async fn update_transfer(
		&self,
		token: &str,
		transfer_id: &str,
		input: &TransferInput,
	) -> Result<[TransactionView; 2], Error> {
		self.call(
			"transaction",
			"updateTransfer",
			&serde_json::json!({"transferId": transfer_id, "input": input}),
			Some(token),
		)
		.await
	}

	/// Compares cleared and reconciled rows through the inclusive statement date
	/// (UTC ISO 8601) to the statement balance in account minor units. A match
	/// locks the cleared rows immediately. A mismatch returns the difference
	/// without changes unless `create_adjustment` posts it and completes reconciliation.
	pub async fn reconcile(
		&self,
		token: &str,
		account_id: &str,
		statement_date: &str,
		statement_balance_minor: i64,
		create_adjustment: bool,
	) -> Result<ReconcileResult, Error> {
		self.call(
			"transaction",
			"reconcile",
			&serde_json::json!({
				"accountId": account_id, "statementDate": statement_date,
				"statementBalanceMinor": statement_balance_minor, "createAdjustment": create_adjustment,
			}),
			Some(token),
		)
		.await
	}
}

/// A named counterparty within one budget.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Payee {
	pub id: String,
	pub entity_id: String,
	pub name: String,
	pub created_at: String,
}

/// The optional automatic category for a payee's single-line outflows.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionRule {
	pub id: String,
	pub entity_id: String,
	pub payee_id: String,
	pub envelope_id: String,
	pub enabled: bool,
	pub created_at: String,
}

/// One payee's last year: how many transactions, the money out and in in
/// the budget's own currency, and the latest date (`YYYY-MM-DD`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PayeeStats {
	pub payee_id: String,
	pub count: usize,
	pub out_minor: i64,
	pub in_minor: i64,
	pub last_date: String,
}

/// A rule the year's history points to: this payee's spending went to one
/// category `count` times.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RuleSuggestion {
	pub payee_id: String,
	pub envelope_id: String,
	pub count: usize,
}

impl Client {
	pub async fn set_transaction_flag(
		&self,
		token: &str,
		transaction_ids: &[&str],
		flag: Option<TransactionFlag>,
	) -> Result<usize, Error> {
		self.call(
			"transaction",
			"setFlag",
			&serde_json::json!({"transactionIds":transaction_ids,"flag":flag}),
			Some(token),
		)
		.await
	}
}
