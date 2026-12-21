//! Double-entry general ledger, invoicing, receipts, document links, data
//! imports, and binary blob storage tables.

use leptoskit_auth::Account as AuthAccount;
use leptoskit_db::Id;
use leptoskit_db::Json;
use leptoskit_db::Timestamp;
use leptoskit_db::table;

use crate::budgeting::Account;
use crate::budgeting::Entity;
use crate::budgeting::Transaction;

/// Chart-of-accounts entry for a business double-entry ledger.
#[table(
	name = "ledger_account",
	unique(entity_id, code),
	unique(entity_id, system_role)
)]
#[derive(Clone)]
pub struct LedgerAccount {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub code: String,
	pub name: String,
	pub kind: String,
	pub system_role: Option<String>,
	pub currency_code: Option<String>,
	pub tax_category_code: Option<String>,
	pub archived_at: Option<Timestamp>,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Double-entry journal header (append-only once posted).
#[table(
	name = "journal",
	index(entity_id, date),
	index(entity_id, status),
	index(entity_id, status, date),
	unique(source_transaction_id, source_revision),
	index(reversal_of_journal_id)
)]
#[derive(Clone)]
pub struct Journal {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub date: Timestamp,
	#[db(default = "")]
	pub reference: String,
	pub narration: Option<String>,
	#[db(default = "draft")]
	pub status: String,
	#[db(default = "manual")]
	pub source: String,
	#[db(no_foreign_key)]
	pub source_transaction_id: Option<Id<Transaction>>,
	pub source_revision: Option<i64>,
	pub posted_at: Option<Timestamp>,
	#[db(no_foreign_key)]
	pub posted_by: Option<Id<AuthAccount>>,
	#[db(no_foreign_key)]
	pub reversal_of_journal_id: Option<Id<Journal>>,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Individual debit or credit line within a journal.
#[table(
	name = "journal_line",
	index(journal_id),
	index(ledger_account_id),
	unique(journal_id, line_number)
)]
#[derive(Clone)]
pub struct JournalLine {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub journal_id: Id<Journal>,
	#[db(on_delete = restrict)]
	pub ledger_account_id: Id<LedgerAccount>,
	pub description: Option<String>,
	#[db(default = 0)]
	pub line_number: i32,
	#[db(default = 0)]
	pub debit_minor: i64,
	#[db(default = 0)]
	pub credit_minor: i64,
	pub currency_code: String,
	#[db(default = 0)]
	pub base_debit_minor: i64,
	#[db(default = 0)]
	pub base_credit_minor: i64,
	#[db(default = "1")]
	pub fx_rate: String,
	pub fx_rate_date: Timestamp,
	#[db(default = "identity")]
	pub fx_rate_source: String,
	pub tax_code: Option<String>,
}

/// Period lock preventing posting/editing/voiding on or before `lock_date`.
#[table(name = "ledger_period_lock")]
#[derive(Clone)]
pub struct LedgerPeriodLock {
	pub id: Id<Self>,
	#[db(unique, on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub lock_date: Timestamp,
	#[db(no_foreign_key)]
	pub set_by: Id<AuthAccount>,
	#[db(created_at)]
	pub set_at: Timestamp,
}

/// Customer or supplier contact for invoicing and AP/AR.
#[table(
	name = "contact",
	index(entity_id, name),
	unique(entity_id, source_id)
)]
#[derive(Clone)]
pub struct Contact {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub name: String,
	pub email: Option<String>,
	pub phone: Option<String>,
	pub tax_number: Option<String>,
	pub address_lines: Option<String>,
	pub city: Option<String>,
	pub region: Option<String>,
	pub postal_code: Option<String>,
	pub country_code: Option<String>,
	#[db(default = true)]
	pub is_customer: bool,
	#[db(default = false)]
	pub is_supplier: bool,
	pub source_id: Option<String>,
	pub archived_at: Option<Timestamp>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Business invoicing branding, numbering series, and default terms.
#[table(name = "invoice_profile", unique(logo_token))]
#[derive(Clone)]
pub struct InvoiceProfile {
	pub id: Id<Self>,
	#[db(unique, on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub trading_name: String,
	pub legal_name: Option<String>,
	pub address: Option<String>,
	pub email: Option<String>,
	pub phone: Option<String>,
	pub website: Option<String>,
	#[db(default = false)]
	pub tax_registered: bool,
	pub tax_number: Option<String>,
	pub company_number: Option<String>,
	pub payment_details: Option<String>,
	pub footer: Option<String>,
	#[db(default = "#0F766E")]
	pub accent_color: String,
	pub logo_path: Option<String>,
	pub logo_mime_type: Option<String>,
	pub logo_token: Option<String>,
	#[db(default = 30)]
	pub payment_terms_days: i32,
	#[db(default = 0)]
	pub default_tax_rate_basis_points: i32,
	#[db(default = "perLine")]
	pub tax_rounding: String,
	#[db(default = "INV-")]
	pub number_prefix: String,
	#[db(default = 4)]
	pub number_width: i32,
	#[db(default = 1)]
	pub next_number: i64,
	#[db(default = true)]
	pub reminders_enabled: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Sales invoice (draft, issued, sent, voided; paid/overdue derived).
#[table(
	name = "invoice",
	index(entity_id, status, due_date),
	unique(entity_id, number),
	unique(public_token),
	unique(entity_id, source_id),
	index(contact_id)
)]
#[derive(Clone)]
pub struct Invoice {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(no_foreign_key)]
	pub contact_id: Option<Id<Contact>>,
	#[db(default = "draft")]
	pub status: String,
	pub number: Option<String>,
	pub reference: Option<String>,
	pub currency_code: String,
	pub issue_date: Timestamp,
	pub supply_date: Option<Timestamp>,
	pub due_date: Timestamp,
	#[db(default = false)]
	pub tax_inclusive: bool,
	#[db(default = "perLine")]
	pub tax_rounding: String,
	#[db(default = false)]
	pub tax_registered: bool,
	#[db(default = 0)]
	pub subtotal_minor: i64,
	#[db(default = 0)]
	pub tax_minor: i64,
	#[db(default = 0)]
	pub total_minor: i64,
	#[db(default = 0)]
	pub paid_minor: i64,
	pub tax_in_tax_currency_minor: Option<i64>,
	pub tax_currency_rate: Option<String>,
	pub tax_currency_rate_date: Option<Timestamp>,
	pub customer_name: Option<String>,
	pub customer_email: Option<String>,
	pub customer_address: Option<String>,
	pub customer_tax_number: Option<String>,
	pub notes: Option<String>,
	pub supplier_name: Option<String>,
	pub supplier_address: Option<String>,
	pub supplier_tax_number: Option<String>,
	#[db(default = true)]
	pub reminders_enabled: bool,
	#[db(default = 0)]
	pub reminders_sent: i32,
	pub last_reminder_at: Option<Timestamp>,
	pub public_token: Option<String>,
	pub pdf_path: Option<String>,
	pub pdf_sha256: Option<String>,
	#[db(default = "created")]
	pub source: String,
	pub source_id: Option<String>,
	pub issued_at: Option<Timestamp>,
	pub first_sent_at: Option<Timestamp>,
	pub voided_at: Option<Timestamp>,
	pub void_reason: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Line item on a sales invoice.
#[table(name = "invoice_line", index(invoice_id, position))]
#[derive(Clone)]
pub struct InvoiceLine {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub invoice_id: Id<Invoice>,
	pub position: i32,
	pub description: String,
	pub quantity_thousandths: i64,
	pub unit_price_minor: i64,
	#[db(default = 0)]
	pub discount_basis_points: i32,
	#[db(default = "standard")]
	pub tax_kind: String,
	#[db(default = 0)]
	pub tax_rate_basis_points: i32,
	pub net_minor: i64,
	pub tax_minor: i64,
	pub gross_minor: i64,
}

/// Payment allocation applied to an invoice.
#[table(
	name = "invoice_payment",
	index(invoice_id),
	index(transaction_id)
)]
#[derive(Clone)]
pub struct InvoicePayment {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub invoice_id: Id<Invoice>,
	pub amount_minor: i64,
	pub paid_on: Timestamp,
	#[db(no_foreign_key)]
	pub transaction_id: Option<Id<Transaction>>,
	pub note: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Delivery / reminder email audit row for an invoice.
#[table(name = "invoice_delivery", index(invoice_id, created_at))]
#[derive(Clone)]
pub struct InvoiceDelivery {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub invoice_id: Id<Invoice>,
	pub kind: String,
	pub to_email: Option<String>,
	pub subject: Option<String>,
	pub succeeded: bool,
	pub failure: Option<String>,
	pub pdf_sha256: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Uploaded receipt, bill, statement, or kept scan document.
#[table(
	name = "receipt_attachment",
	index(journal_id, created_at),
	index(entity_id, expires_at),
	index(entity_id, inbox_upload, inbox_kept_at, id)
)]
#[derive(Clone)]
pub struct ReceiptAttachment {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(no_foreign_key)]
	pub journal_id: Option<Id<Journal>>,
	pub file_name: String,
	pub mime_type: String,
	pub size_bytes: i64,
	pub expires_at: Option<Timestamp>,
	#[db(default = false)]
	pub inbox_upload: bool,
	pub inbox_kept_at: Option<Timestamp>,
	pub digest: Option<String>,
	pub storage_path: Option<String>,
	#[db(default = false)]
	pub optimized: bool,
	pub original_size_bytes: Option<i64>,
	pub review: Option<Json<serde_json::Value>>,
	pub title: Option<String>,
	pub page_count: Option<i32>,
	pub read_date: Option<Timestamp>,
	#[db(default = false)]
	pub read: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Link associating a kept document with a transaction or account.
#[table(
	name = "document_link",
	index(entity_id),
	index(document_id, created_at),
	index(transaction_id),
	index(account_id)
)]
#[derive(Clone)]
pub struct DocumentLink {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(on_delete = cascade)]
	pub document_id: Id<ReceiptAttachment>,
	#[db(no_foreign_key)]
	pub transaction_id: Option<Id<Transaction>>,
	#[db(no_foreign_key)]
	pub account_id: Option<Id<Account>>,
	#[db(default = false)]
	pub suggested: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Staged or applied migration / bank-statement import job.
#[table(name = "data_import", index(entity_id, created_at))]
#[derive(Clone)]
pub struct DataImport {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(no_foreign_key)]
	pub user_id: Id<AuthAccount>,
	pub source: String,
	pub status: String,
	pub file_names: Json<Vec<String>>,
	pub summary: Option<Json<serde_json::Value>>,
	pub progress: Option<Json<serde_json::Value>>,
	pub error: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
	pub applied_at: Option<Timestamp>,
}

/// Chunked raw upload content belonging to a `data_import`.
#[table(
	name = "data_import_blob",
	unique(data_import_id, name, part_index)
)]
#[derive(Clone)]
pub struct DataImportBlob {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub data_import_id: Id<DataImport>,
	pub name: String,
	pub part_index: i32,
	pub content: String,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Idempotency link mapping an external import source ID to a local row ID.
#[table(
	name = "data_import_link",
	unique(entity_id, scope, kind, source_id),
	index(data_import_id)
)]
#[derive(Clone)]
pub struct DataImportLink {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub scope: String,
	pub kind: String,
	pub source_id: String,
	pub target_id: Option<uuid::Uuid>,
	#[db(on_delete = cascade)]
	pub data_import_id: Id<DataImport>,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Native LeptosKit binary blob storage for receipt scans, invoice PDFs, and
/// company logos.
#[table(name = "object_blob", unique(storage_path), index(expires_at))]
#[derive(Clone)]
pub struct ObjectBlob {
	pub id: Id<Self>,
	pub storage_path: String,
	pub content_type: String,
	pub sha256: String,
	pub bytes: Vec<u8>,
	pub expires_at: Option<Timestamp>,
	#[db(created_at)]
	pub created_at: Timestamp,
}
