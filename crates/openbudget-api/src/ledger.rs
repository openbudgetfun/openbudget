//! Wire types and calls for the ledger endpoint.
use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;
use crate::TransactionPage;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerAccount {
	pub id: Option<String>,
	pub entity_id: String,
	pub code: String,
	pub name: String,
	#[serde(rename = "type")]
	pub account_type: String,
	pub system_role: Option<String>,
	pub currency_code: Option<String>,
	pub archived_at: Option<String>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Journal {
	pub id: Option<String>,
	pub entity_id: String,
	pub date: String,
	pub reference: String,
	pub narration: Option<String>,
	pub status: String,
	pub source: String,
	pub reversal_of_journal_id: Option<String>,
	/// The sum of the journal's base-currency debits, sent with list
	/// pages; absent from older servers and single reads.
	#[serde(default)]
	pub base_total_minor: Option<i64>,
	/// The accounts its debit and credit lines use, sent with list pages.
	#[serde(default)]
	pub debit_account_names: Option<Vec<String>>,
	#[serde(default)]
	pub credit_account_names: Option<Vec<String>>,
	/// Whether the entry paid for something, so its paperwork is a receipt;
	/// false for income and transfers. Sent with list pages.
	#[serde(default)]
	pub receipt_expected: Option<bool>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalLine {
	pub journal_id: String,
	pub ledger_account_id: String,
	pub description: Option<String>,
	pub line_number: i64,
	pub debit_minor: i64,
	pub credit_minor: i64,
	pub currency_code: String,
	pub base_debit_minor: i64,
	pub base_credit_minor: i64,
	pub fx_rate: String,
	pub fx_rate_date: String,
	pub fx_rate_source: String,
	pub tax_code: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalLineInput {
	pub ledger_account_id: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub description: Option<String>,
	pub debit_minor: i64,
	pub credit_minor: i64,
	pub currency_code: String,
	pub base_debit_minor: i64,
	pub base_credit_minor: i64,
	pub fx_rate: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub fx_rate_date: Option<String>,
	pub fx_rate_source: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub tax_code: Option<String>,
}

/// The journal sources the ledger endpoint accepts from callers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DraftJournalSource {
	Manual,
	Opening,
	Imported,
}

impl DraftJournalSource {
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Manual => "manual",
			Self::Opening => "opening",
			Self::Imported => "imported",
		}
	}
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveDraftJournal<'a> {
	pub entity_id: &'a str,
	pub date: &'a str,
	pub lines: &'a [JournalLineInput],
	pub journal_id: Option<&'a str>,
	pub reference: &'a str,
	pub narration: Option<&'a str>,
	pub source: DraftJournalSource,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalDraftConfirmation<'a> {
	pub date: &'a str,
	pub reference: &'a str,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub narration: Option<&'a str>,
	pub source: DraftJournalSource,
	pub lines: &'a [JournalLineInput],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerPeriodLock {
	pub entity_id: String,
	pub lock_date: String,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrialBalance {
	pub entity_id: String,
	pub currency_code: String,
	pub as_of: String,
	pub rows: Vec<TrialBalanceRow>,
	pub total_debit_minor: i64,
	pub total_credit_minor: i64,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrialBalanceRow {
	pub ledger_account_id: String,
	pub account_code: String,
	pub account_name: String,
	pub account_type: String,
	pub system_role: Option<String>,
	pub debit_minor: i64,
	pub credit_minor: i64,
	pub net_minor: i64,
}

/// The register identity the user reviewed before recording it in Books.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BankJournalSelection<'a> {
	pub entity_id: &'a str,
	pub account_id: &'a str,
	pub transaction_id: &'a str,
	pub revision: i64,
	pub category_id: Option<&'a str>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEvent {
	pub id: String,
	pub entity_id: String,
	pub actor_id: String,
	pub action: String,
	pub subject_type: Option<String>,
	pub subject_id: Option<String>,
	pub payload_json: String,
	pub created_at: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateLedgerAccount<'a> {
	pub entity_id: &'a str,
	pub name: &'a str,
	pub code: &'a str,
	#[serde(rename = "type")]
	pub account_type: &'a str,
	pub system_role: Option<&'a str>,
	pub currency_code: Option<&'a str>,
	pub tax_category_code: Option<&'a str>,
}
impl Client {
	pub async fn create_ledger_account(
		&self,
		token: &str,
		input: &CreateLedgerAccount<'_>,
	) -> Result<LedgerAccount, Error> {
		self.call("ledger", "createAccount", input, Some(token))
			.await
	}
	pub async fn list_audit_events(
		&self,
		token: &str,
		entity_id: &str,
		before: Option<&str>,
		limit: Option<u32>,
	) -> Result<Vec<AuditEvent>, Error> {
		self.call(
			"ledger",
			"listAuditEvents",
			&serde_json::json!({"entityId":entity_id,"before":before,"limit":limit}),
			Some(token),
		)
		.await
	}
	pub async fn set_lock_date(
		&self,
		token: &str,
		entity_id: &str,
		lock_date: &str,
	) -> Result<LedgerPeriodLock, Error> {
		self.call(
			"ledger",
			"setLockDate",
			&serde_json::json!({"entityId":entity_id,"lockDate":lock_date}),
			Some(token),
		)
		.await
	}
	pub async fn enable_ledger(&self, token: &str, id: &str) -> Result<crate::Entity, Error> {
		self.call(
			"ledger",
			"enableLedger",
			&serde_json::json!({"entityId":id}),
			Some(token),
		)
		.await
	}
	pub async fn archive_ledger_account(
		&self,
		token: &str,
		id: &str,
	) -> Result<LedgerAccount, Error> {
		self.call(
			"ledger",
			"archiveAccount",
			&serde_json::json!({"accountId":id}),
			Some(token),
		)
		.await
	}
	pub async fn delete_draft_journal(&self, token: &str, id: &str) -> Result<(), Error> {
		self.call(
			"ledger",
			"deleteDraftJournal",
			&serde_json::json!({"journalId":id}),
			Some(token),
		)
		.await
	}
	pub async fn post_journal(&self, token: &str, id: &str) -> Result<Journal, Error> {
		self.call(
			"ledger",
			"postJournal",
			&serde_json::json!({"journalId":id}),
			Some(token),
		)
		.await
	}

	pub async fn bank_transactions(
		&self,
		token: &str,
		entity_id: &str,
		account_id: &str,
		cursor: Option<&str>,
	) -> Result<TransactionPage, Error> {
		self.call(
			"ledger",
			"listBankTransactions",
			&serde_json::json!({"entityId": entity_id, "accountId": account_id, "cursor": cursor}),
			Some(token),
		)
		.await
	}

	pub async fn bank_journal(
		&self,
		token: &str,
		selection: &BankJournalSelection<'_>,
	) -> Result<Option<Journal>, Error> {
		self.call("ledger", "bankJournal", selection, Some(token))
			.await
	}

	pub async fn ledger_accounts(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<LedgerAccount>, Error> {
		self.call(
			"ledger",
			"listAccounts",
			&serde_json::json!({"entityId": entity_id, "includeArchived": false}),
			Some(token),
		)
		.await
	}

	pub async fn ledger_accounts_including_archived(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<LedgerAccount>, Error> {
		self.call(
			"ledger",
			"listAccounts",
			&serde_json::json!({"entityId": entity_id, "includeArchived": true}),
			Some(token),
		)
		.await
	}

	pub async fn journals(
		&self,
		token: &str,
		entity_id: &str,
		cursor: Option<&str>,
	) -> Result<Vec<Journal>, Error> {
		self.journal_page(token, entity_id, 100, cursor).await
	}

	pub async fn journal_page(
		&self,
		token: &str,
		entity_id: &str,
		limit: usize,
		cursor: Option<&str>,
	) -> Result<Vec<Journal>, Error> {
		self.call(
			"ledger",
			"listJournals",
			&serde_json::json!({"entityId": entity_id, "limit": limit, "cursor": cursor}),
			Some(token),
		)
		.await
	}

	pub async fn journal_lines(
		&self,
		token: &str,
		journal_id: &str,
	) -> Result<Vec<JournalLine>, Error> {
		self.call(
			"ledger",
			"listJournalLines",
			&serde_json::json!({"journalId": journal_id}),
			Some(token),
		)
		.await
	}

	pub async fn ledger_lock(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Option<LedgerPeriodLock>, Error> {
		self.call(
			"ledger",
			"getLockDate",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	pub async fn trial_balance(
		&self,
		token: &str,
		entity_id: &str,
		as_of: &str,
	) -> Result<TrialBalance, Error> {
		self.call(
			"ledger",
			"trialBalance",
			&serde_json::json!({"entityId": entity_id, "asOf": as_of}),
			Some(token),
		)
		.await
	}

	pub async fn save_journal(
		&self,
		token: &str,
		draft: &SaveDraftJournal<'_>,
	) -> Result<Journal, Error> {
		self.call("ledger", "saveDraftJournal", draft, Some(token))
			.await
	}

	pub async fn post_reviewed_journal(
		&self,
		token: &str,
		journal_id: &str,
		confirmation: &JournalDraftConfirmation<'_>,
	) -> Result<Journal, Error> {
		self.call(
			"ledger",
			"postReviewedJournal",
			&serde_json::json!({"journalId": journal_id, "confirmation": confirmation}),
			Some(token),
		)
		.await
	}

	pub async fn reverse_journal(
		&self,
		token: &str,
		journal_id: &str,
		date: &str,
	) -> Result<Journal, Error> {
		self.call(
			"ledger",
			"reverseJournal",
			&serde_json::json!({"journalId": journal_id, "date": date}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn line_input_matches_wire_shape() {
		let input = JournalLineInput {
			ledger_account_id: "account".into(),
			description: None,
			debit_minor: 123,
			credit_minor: 0,
			currency_code: "GBP".into(),
			base_debit_minor: 123,
			base_credit_minor: 0,
			fx_rate: "1".into(),
			fx_rate_date: None,
			fx_rate_source: "identity".into(),
			tax_code: None,
		};
		assert_eq!(
			serde_json::to_value(input).unwrap(),
			serde_json::json!({
				"ledgerAccountId": "account",
				"debitMinor": 123, "creditMinor": 0, "currencyCode": "GBP",
				"baseDebitMinor": 123, "baseCreditMinor": 0, "fxRate": "1", "fxRateSource": "identity"
			})
		);
	}
}

/// Recognised validation reasons only. Never retain a customer name, journal
/// reference, invoice address or arbitrary response text in an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BooksIssue {
	InvoiceState,
	Series,
	VatNumber,
	Colour,
	InvoiceLine,
	LineLimit,
	PaymentLink,
	Pdf,
	Currency,
	Rate,
	Calendar,
	AmountLimit,
	MissingLines,

	InvalidEmail,
	EmailDelivery,
	Name,
	Range,
	Locked,
	BooksLocked,
	JournalLocked,
	Archived,
	Code,
	Structural,
	Linked,
	Chart,
	Email,
	Address,
	Details,
	Missing,
	Due,
	Payment,
	Void,
	Number,
	Logo,
	Country,
	BankChanged,
	Booked,
	Register,
	Imported,
	Fx,
	Transfer,
	Split,
	Category,
	Control,
	Account,
	Manual,
	Reversed,
	Journal,
}
impl BooksIssue {
	pub(crate) fn recognize(message: &str) -> Option<Self> {
		[
			("This invoice is already issued", Self::InvoiceState),
			("Only a draft can be deleted", Self::InvoiceState),
			("An issued invoice cannot be edited", Self::InvoiceState),
			("Only an issued invoice can be paid", Self::InvoiceState),
			("A void invoice cannot be sent", Self::InvoiceState),
			("Invalid invoice series", Self::Series),
			("Number series exhausted", Self::Series),
			("Add your VAT number", Self::VatNumber),
			("Pick a colour", Self::Colour),
			("Invalid tax kind or line", Self::InvoiceLine),
			("An invoice can have", Self::LineLimit),
			("Link to money coming in", Self::PaymentLink),
			("This invoice has no public PDF", Self::Pdf),
			("Unsupported currency", Self::Currency),
			("FX rate must", Self::Rate),
			("Invalid rate date", Self::Rate),
			("functionalMismatch", Self::Rate),
			("Invalid due date", Self::Calendar),
			("Journal total overflow", Self::AmountLimit),
			("Invoice total overflow", Self::AmountLimit),
			("Invalid amount.", Self::AmountLimit),
			("Invalid payment balance", Self::AmountLimit),
			("Missing journal lines", Self::MissingLines),
			("Invoice email is not configured", Self::Email),
			("The email could not be sent.", Self::EmailDelivery),
			("Ambiguous transfer", Self::Transfer),
			("That email address", Self::InvalidEmail),
			("A name is required", Self::Name),
			("The period on or before", Self::Locked),
			("Books are locked.", Self::BooksLocked),
			("Journal is locked.", Self::JournalLocked),
			("An archived", Self::Archived),
			("Account code ", Self::Code),
			("Structural account", Self::Structural),
			("Linked account", Self::Linked),
			("No chart of accounts", Self::Chart),
			("Invoice email is not set up", Self::Email),
			("Add the customer", Self::Address),
			("Add your business", Self::Details),
			("This invoice still needs", Self::Missing),
			("The due date", Self::Due),
			("Payment must", Self::Payment),
			("Only an issued invoice without", Self::Void),
			("The next invoice number", Self::Number),
			("A logo", Self::Logo),
			("Invalid logo", Self::Logo),
			("Use a two-letter", Self::Country),
			("This bank transaction changed", Self::BankChanged),
			("An earlier revision", Self::Booked),
			("Link this register", Self::Register),
			("Only imported", Self::Imported),
			("This bank transaction needs", Self::Fx),
			("A bank transfer", Self::Transfer),
			("Bank transactions with splits", Self::Split),
			("Choose an income", Self::Category),
			("Manual journals cannot", Self::Control),
			("Account ", Self::Account),
			("Only manual drafts", Self::Manual),
			("Only posted journals", Self::Reversed),
			("Journal ", Self::Journal),
		]
		.into_iter()
		.find_map(|(prefix, issue)| message.starts_with(prefix).then_some(issue))
		.or_else(|| {
			message
				.ends_with("must be a UTC calendar date.")
				.then_some(Self::Calendar)
		})
		.or_else(|| {
			(message.ends_with("is out of range.") || message.ends_with("is too long."))
				.then_some(Self::Range)
		})
	}
}
#[test]
fn books_refusals_discard_dynamic_values() {
	assert_eq!(
		BooksIssue::recognize("Account code 1234 is already in use."),
		Some(BooksIssue::Code)
	);
	assert_eq!(
		BooksIssue::recognize("Invoice email is not set up yet."),
		Some(BooksIssue::Email)
	);
	assert_eq!(
		BooksIssue::recognize("The email could not be sent."),
		Some(BooksIssue::EmailDelivery)
	);
	assert_eq!(BooksIssue::recognize("untrusted"), None);
}
