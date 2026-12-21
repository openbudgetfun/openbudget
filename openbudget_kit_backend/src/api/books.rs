//! Native LeptosKit accounting, invoicing, receipts, document links, object
//! blob storage, and high-throughput data import API endpoints.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::DateTime;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Utc;
use openbudget_core::invoicing::InvoiceLineInput;
use openbudget_core::invoicing::InvoiceTaxKind;
use openbudget_core::invoicing::InvoiceTaxRounding;
use openbudget_core::invoicing::compute_invoice_totals;
use openbudget_core::invoicing::derive_invoice_status;
use openbudget_core::invoicing::format_invoice_number;
use openbudget_core::ledger::JournalLineDraft;
use openbudget_core::ledger::LedgerAccountType;
use openbudget_core::ledger::TrialBalanceEntry;
use openbudget_core::ledger::compute_trial_balance;
use openbudget_db::Entity;
use openbudget_db::Tx;
use openbudget_core::ledger::validate_journal_lines;
use openbudget_db::Account;
use openbudget_db::Contact;
use openbudget_db::DataImport;
use openbudget_db::DataImportBlob;
use openbudget_db::DocumentLink;
use openbudget_db::Id;
use openbudget_db::Invoice;
use openbudget_db::InvoiceDelivery;
use openbudget_db::InvoiceLine;
use openbudget_db::InvoicePayment;
use openbudget_db::InvoiceProfile;
use openbudget_db::Journal;
use openbudget_db::JournalLine;
use openbudget_db::Json;
use openbudget_db::LedgerAccount;
use openbudget_db::LedgerPeriodLock;
#[cfg(test)]
use openbudget_db::NewAccount;
use openbudget_db::NewContact;
use openbudget_db::NewDataImport;
use openbudget_db::NewDataImportBlob;
use openbudget_db::NewDocumentLink;
use openbudget_db::NewInvoice;
use openbudget_db::NewInvoiceDelivery;
use openbudget_db::NewInvoiceLine;
use openbudget_db::NewInvoicePayment;
use openbudget_db::NewInvoiceProfile;
use openbudget_db::NewJournal;
use openbudget_db::NewJournalLine;
use openbudget_db::NewLedgerAccount;
use openbudget_db::NewLedgerPeriodLock;
use openbudget_db::NewObjectBlob;
use openbudget_db::NewReceiptAttachment;
use openbudget_db::ObjectBlob;
use openbudget_db::ReceiptAttachment;
use openbudget_db::Transaction;
use openbudget_db::insert_many_fast;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::account_in;
use crate::api::state::contact_in;
use crate::api::state::journal_in;
use crate::api::state::parse_id;
use crate::api::state::transaction_in;
use crate::mail::template::Brand;
use crate::mail::template::InvoiceEmail;
use crate::mail::template::Kind as InvoiceEmailKind;
use crate::mail::template::Summary as InvoiceSummary;

mod history;

fn s_opt<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
	v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LedgerAccountWire {
	id: String,
	entity_id: String,
	code: String,
	name: String,
	kind: String,
	#[serde(rename = "type")]
	account_type: String,
	system_role: Option<String>,
	currency_code: Option<String>,
	tax_category_code: Option<String>,
	archived_at: Option<String>,
	created_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JournalWire {
	id: String,
	entity_id: String,
	date: String,
	reference: String,
	narration: Option<String>,
	status: String,
	source: String,
	source_transaction_id: Option<String>,
	source_revision: Option<i64>,
	posted_at: Option<String>,
	posted_by: Option<String>,
	reversal_of_journal_id: Option<String>,
	created_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JournalLineWire {
	id: String,
	journal_id: String,
	ledger_account_id: String,
	description: Option<String>,
	line_number: i32,
	debit_minor: i64,
	credit_minor: i64,
	currency_code: String,
	base_debit_minor: i64,
	base_credit_minor: i64,
	fx_rate: String,
	fx_rate_date: String,
	fx_rate_source: String,
	tax_code: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrialBalanceRowWire {
	ledger_account_id: String,
	system_role: Option<String>,
	#[serde(flatten)]
	row: openbudget_core::ledger::TrialBalanceRow,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TrialBalanceWire {
	entity_id: String,
	as_of: String,
	currency_code: String,
	rows: Vec<TrialBalanceRowWire>,
	total_debit_minor: i64,
	total_credit_minor: i64,
	is_balanced: bool,
}

fn ledger_account_json(a: &LedgerAccount) -> LedgerAccountWire {
	LedgerAccountWire {
		id: a.id.to_string(),
		entity_id: a.entity_id.to_string(),
		code: a.code.clone(),
		name: a.name.clone(),
		kind: a.kind.clone(),
		account_type: a.kind.clone(),
		system_role: a.system_role.clone(),
		currency_code: a.currency_code.clone(),
		tax_category_code: a.tax_category_code.clone(),
		archived_at: a.archived_at.map(|t| t.to_rfc3339()),
		created_at: a.created_at.to_rfc3339(),
	}
}

fn journal_json(j: &Journal) -> JournalWire {
	JournalWire {
		id: j.id.to_string(),
		entity_id: j.entity_id.to_string(),
		date: j.date.to_rfc3339(),
		reference: j.reference.clone(),
		narration: j.narration.clone(),
		status: j.status.clone(),
		source: j.source.clone(),
		source_transaction_id: j.source_transaction_id.map(|id| id.to_string()),
		source_revision: j.source_revision,
		posted_at: j.posted_at.map(|t| t.to_rfc3339()),
		posted_by: j.posted_by.map(|id| id.to_string()),
		reversal_of_journal_id: j.reversal_of_journal_id.map(|id| id.to_string()),
		created_at: j.created_at.to_rfc3339(),
	}
}

fn journal_line_json(l: &JournalLine) -> JournalLineWire {
	JournalLineWire {
		id: l.id.to_string(),
		journal_id: l.journal_id.to_string(),
		ledger_account_id: l.ledger_account_id.to_string(),
		description: l.description.clone(),
		line_number: l.line_number,
		debit_minor: l.debit_minor,
		credit_minor: l.credit_minor,
		currency_code: l.currency_code.clone(),
		base_debit_minor: l.base_debit_minor,
		base_credit_minor: l.base_credit_minor,
		fx_rate: l.fx_rate.clone(),
		fx_rate_date: l.fx_rate_date.to_rfc3339(),
		fx_rate_source: l.fx_rate_source.clone(),
		tax_code: l.tax_code.clone(),
	}
}

mod authority;
mod chart;
mod journal;
mod bank;
pub(crate) mod delivery;
pub(crate) mod invoice;
mod receipts;
mod documents;

use authority::*;
pub(crate) use chart::attach_money_account;
pub(crate) use documents::unlink_for_account;
pub(crate) use documents::unlink_for_transactions;
pub use invoice::handle_invoice;
pub use journal::handle_ledger;
pub use receipts::announce_receipt_reading;
pub use receipts::handle_blob_download;
pub use receipts::handle_blob_upload;
pub use receipts::handle_receipt_or_document;

fn data_import_json(imp: &DataImport) -> Value {
	json!({
		"id": imp.id.to_string(),
		"entityId": imp.entity_id.to_string(),
		"userId": imp.user_id.to_string(),
		"updatedAt": imp.updated_at.to_rfc3339(),
		"source": imp.source,
		"status": imp.status,
		"fileNames": imp.file_names.0,
		"summary": imp.summary.as_ref().map(|j| &j.0),
		"progress": imp.progress.as_ref().map(|j| &j.0),
		"error": imp.error,
		"createdAt": imp.created_at.to_rfc3339(),
		"appliedAt": imp.applied_at.map(|t| t.to_rfc3339()),
	})
}

mod data_import;
pub use data_import::handle_data_import;

#[cfg(test)]
mod tests;
