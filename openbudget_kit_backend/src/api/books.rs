//! Native LeptosKit accounting, invoicing, receipts, document links, object
//! blob storage, and high-throughput data import API endpoints.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::Query;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::StatusCode;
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
use openbudget_core::migration::parse_statement_csv;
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
use openbudget_db::NewTransaction;
use openbudget_db::ObjectBlob;
use openbudget_db::ReceiptAttachment;
use openbudget_db::Transaction;
use openbudget_db::insert_many_fast;
use serde::Deserialize;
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
use crate::api::state::document_in;
use crate::api::state::journal_in;
use crate::api::state::parse_id;
use crate::api::state::transaction_in;
use crate::mail::template::Brand;
use crate::mail::template::InvoiceEmail;
use crate::mail::template::Kind as InvoiceEmailKind;
use crate::mail::template::Summary as InvoiceSummary;

mod history;

const BLOB_PATH: &str = "/api/storage/v1/blob";
const MAX_BLOB_BYTES: usize = 12 * 1024 * 1024;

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

use authority::*;
pub(crate) use chart::attach_money_account;
pub use invoice::handle_invoice;
pub use journal::handle_ledger;

fn build_blob_capability_url(state: &BackendState, method: &str, storage_path: &str) -> String {
	let exp = (Utc::now() + Duration::minutes(15)).timestamp();
	let payload = format!("{method}|{storage_path}|{exp}");
	let sig = state.sign_capability(&payload);
	format!(
		"{}{BLOB_PATH}?method={method}&storage=private&path={}&exp={exp}&sig={sig}",
		state.public_origin,
		urlencoding_simple(storage_path),
	)
}

fn urlencoding_simple(s: &str) -> String {
	let mut out = String::with_capacity(s.len());
	for b in s.bytes() {
		if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
			out.push(b as char);
		} else {
			use std::fmt::Write;
			let _ = write!(&mut out, "%{b:02X}");
		}
	}
	out
}

fn inbox_receipt_json(r: &ReceiptAttachment, link_count: usize) -> Value {
	json!({
		"id": r.id.to_string(),
		"fileName": r.file_name,
		"mimeType": r.mime_type,
		"sizeBytes": r.size_bytes,
		"keptAt": r.inbox_kept_at.unwrap_or(r.created_at).to_rfc3339(),
		"title": r.title,
		"pageCount": r.page_count,
		"linkCount": link_count,
	})
}

/// Dispatches `receipt/*` and `document/*` endpoints.
pub async fn handle_receipt_or_document(
	state: &BackendState,
	endpoint: &str,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user_id = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;

	match (endpoint, method) {
		("receipt", "beginUpload" | "beginInboxUpload") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			// A receipt for a journal is a books record; the inbox is not.
			let needed = if method == "beginUpload" {
				RoleLevel::Books
			} else {
				RoleLevel::Editor
			};
			let _ = state.require_entity(user_id, eid, needed).await?;
			let file_name = s_opt(&args, "fileName").unwrap_or("receipt.bin").to_owned();
			let mime_type = s_opt(&args, "mimeType")
				.unwrap_or("application/octet-stream")
				.to_owned();
			let size_bytes = args.get("sizeBytes").and_then(Value::as_i64).unwrap_or(0);
			if size_bytes <= 0 || size_bytes > MAX_BLOB_BYTES as i64 {
				return Err(ApiError::validation("File size exceeds limit."));
			}
			let inbox_upload = method == "beginInboxUpload";
			let storage_path = format!("receipts/{eid}/{}", Uuid::new_v4());
			let row = NewReceiptAttachment {
				entity_id: eid,
				journal_id: None,
				file_name,
				mime_type,
				size_bytes,
				expires_at: Some(Utc::now() + Duration::hours(1)),
				inbox_upload,
				inbox_kept_at: None,
				digest: None,
				storage_path: Some(storage_path.clone()),
				optimized: false,
				original_size_bytes: None,
				review: None,
				title: None,
				page_count: None,
				read_date: None,
				read: false,
			}
			.insert(&state.db)
			.await?;
			let upload_url = build_blob_capability_url(state, "upload", &storage_path);
			let desc = json!({ "url": upload_url, "type": "binary", "method": "POST" }).to_string();
			Ok(encode_response(
				fmt,
				&json!({
					"receiptId": row.id.to_string(),
					"uploadDescription": desc,
				}),
			))
		}
		("receipt", "keepInInbox") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let rid: Id<ReceiptAttachment> =
				parse_id(s_opt(&args, "receiptId").unwrap_or_default(), "receiptId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let mut row = ReceiptAttachment::query()
				.filter(|r| r.id.eq(rid) & r.entity_id.eq(eid))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Receipt not found."))?;
			row.inbox_upload = true;
			row.inbox_kept_at = Some(Utc::now());
			row.expires_at = None;
			if let Some(t) = s_opt(&args, "title") {
				row.title = Some(t.to_owned());
			}
			if let Some(p) = args.get("pageCount").and_then(Value::as_i64) {
				row.page_count = Some(p as i32);
			}
			row.save(&state.db).await?;
			Ok(encode_response(fmt, &inbox_receipt_json(&row, 0)))
		}
		("receipt", "discardUpload" | "discardInboxUpload") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let rid: Id<ReceiptAttachment> =
				parse_id(s_opt(&args, "receiptId").unwrap_or_default(), "receiptId")?;
			let needed = if method == "discardUpload" {
				RoleLevel::Books
			} else {
				RoleLevel::Editor
			};
			let _ = state.require_entity(user_id, eid, needed).await?;
			if let Some(row) = ReceiptAttachment::query()
				.filter(|r| r.id.eq(rid) & r.entity_id.eq(eid))
				.first(&state.db)
				.await?
			{
				if let Some(path) = &row.storage_path
					&& let Some(blob) = ObjectBlob::query()
						.filter(|b| b.storage_path.eq(path.clone()))
						.first(&state.db)
						.await?
				{
					let _ = blob.destroy(&state.db).await;
				}
				row.destroy(&state.db).await?;
			}
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		("receipt", "listInbox") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let (mut rows, links) = tokio::try_join!(
				ReceiptAttachment::query()
					.filter(|r| r.entity_id.eq(eid) & r.inbox_upload.eq(true))
					.all(&state.db),
				DocumentLink::query().filter(|l| l.entity_id.eq(eid)).all(&state.db),
			)?;
			rows.retain(|r| r.inbox_kept_at.is_some());
			rows.sort_by(|a, b| b.inbox_kept_at.cmp(&a.inbox_kept_at));
			let mut counts: HashMap<Id<ReceiptAttachment>, usize> = HashMap::new();
			for l in links {
				*counts.entry(l.document_id).or_default() += 1;
			}
			let out: Vec<Value> = rows
				.iter()
				.take(50)
				.map(|r| inbox_receipt_json(r, counts.get(&r.id).copied().unwrap_or(0)))
				.collect();
			Ok(encode_response(fmt, &out))
		}
		("receipt", "getInboxDownload" | "getDownload") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let rid: Id<ReceiptAttachment> =
				parse_id(s_opt(&args, "receiptId").unwrap_or_default(), "receiptId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let row = ReceiptAttachment::query()
				.filter(|r| r.id.eq(rid) & r.entity_id.eq(eid))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Receipt not found."))?;
			let path = row
				.storage_path
				.ok_or_else(|| ApiError::not_found("Receipt file missing."))?;
			let url = build_blob_capability_url(state, "temporaryFile", &path);
			Ok(encode_response(fmt, &url))
		}
		("receipt", "listForJournal") => {
			let jid: Id<Journal> =
				parse_id(s_opt(&args, "journalId").unwrap_or_default(), "journalId")?;
			let journal = Journal::query()
				.filter(|j| j.id.eq(jid))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Journal not found."))?;
			let _ = state
				.require_entity(user_id, journal.entity_id, RoleLevel::Viewer)
				.await?;
			let rows = ReceiptAttachment::query()
				.filter(|r| r.journal_id.eq(Some(jid)) & r.entity_id.eq(journal.entity_id))
				.all(&state.db)
				.await?;
			let out: Vec<Value> = rows
				.iter()
				.map(|r| {
					json!({
						"id": r.id.to_string(),
						"fileName": r.file_name,
						"mimeType": r.mime_type,
						"sizeBytes": r.size_bytes,
						"optimized": r.optimized,
						"originalSizeBytes": r.original_size_bytes,
						"review": r.review.as_ref().map(|j| &j.0),
					})
				})
				.collect();
			Ok(encode_response(fmt, &out))
		}
		("receipt", "attach") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let rid: Id<ReceiptAttachment> =
				parse_id(s_opt(&args, "receiptId").unwrap_or_default(), "receiptId")?;
			let jid: Id<Journal> =
				parse_id(s_opt(&args, "journalId").unwrap_or_default(), "journalId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Books).await?;
			journal_in(&state.db, eid, jid).await?;
			let mut row = ReceiptAttachment::query()
				.filter(|r| r.id.eq(rid) & r.entity_id.eq(eid))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Receipt not found."))?;
			row.journal_id = Some(jid);
			row.expires_at = None;
			row.save(&state.db).await?;
			Ok(encode_response(fmt, &inbox_receipt_json(&row, 0)))
		}
		("receipt", "extract" | "saveDraft") => {
			Ok(encode_response(
				fmt,
				&json!({
					"details": {},
					"date": null,
					"rawText": null,
					"message": "Document processed.",
				}),
			))
		}
		("document", "rename") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let did: Id<ReceiptAttachment> =
				parse_id(s_opt(&args, "documentId").unwrap_or_default(), "documentId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let mut doc = ReceiptAttachment::query()
				.filter(|r| r.id.eq(did) & r.entity_id.eq(eid))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Document not found."))?;
			doc.title = s_opt(&args, "title").map(str::to_owned);
			doc.save(&state.db).await?;
			Ok(encode_response(fmt, &inbox_receipt_json(&doc, 0)))
		}
		("document", "delete") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let did: Id<ReceiptAttachment> =
				parse_id(s_opt(&args, "documentId").unwrap_or_default(), "documentId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			if let Some(doc) = ReceiptAttachment::query()
				.filter(|r| r.id.eq(did) & r.entity_id.eq(eid))
				.first(&state.db)
				.await?
			{
				if let Some(path) = &doc.storage_path
					&& let Some(blob) = ObjectBlob::query()
						.filter(|b| b.storage_path.eq(path.clone()))
						.first(&state.db)
						.await?
				{
					let _ = blob.destroy(&state.db).await;
				}
				doc.destroy(&state.db).await?;
			}
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		("document", "link") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let did: Id<ReceiptAttachment> =
				parse_id(s_opt(&args, "documentId").unwrap_or_default(), "documentId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let tx_id: Option<Id<Transaction>> = s_opt(&args, "transactionId")
				.map(|s| parse_id(s, "transactionId"))
				.transpose()?;
			let acc_id: Option<Id<Account>> = s_opt(&args, "accountId")
				.map(|s| parse_id(s, "accountId"))
				.transpose()?;
			// The document and whatever it is attached to must all be in this
			// budget; an id from another budget answers as missing.
			document_in(&state.db, eid, did).await?;
			if let Some(tid) = tx_id {
				transaction_in(&state.db, eid, tid).await?;
			}
			if let Some(aid) = acc_id {
				account_in(&state.db, eid, aid).await?;
			}
			let link = NewDocumentLink {
				entity_id: eid,
				document_id: did,
				transaction_id: tx_id,
				account_id: acc_id,
				suggested: args.get("suggested").and_then(Value::as_bool).unwrap_or(false),
			}
			.insert(&state.db)
			.await?;
			Ok(encode_response(
				fmt,
				&json!({
					"id": link.id.to_string(),
					"documentId": link.document_id.to_string(),
					"transactionId": link.transaction_id.map(|id| id.to_string()),
					"accountId": link.account_id.map(|id| id.to_string()),
					"label": "Linked record",
					"date": null,
					"amountMinor": null,
					"currencyCode": null,
					"suggested": link.suggested,
				}),
			))
		}
		("document", "unlink") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let lid: Id<DocumentLink> =
				parse_id(s_opt(&args, "linkId").unwrap_or_default(), "linkId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			if let Some(l) = DocumentLink::query()
				.filter(|x| x.id.eq(lid) & x.entity_id.eq(eid))
				.first(&state.db)
				.await?
			{
				l.destroy(&state.db).await?;
			}
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		("document", "listLinks") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let did: Id<ReceiptAttachment> =
				parse_id(s_opt(&args, "documentId").unwrap_or_default(), "documentId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let links = DocumentLink::query()
				.filter(|x| x.entity_id.eq(eid) & x.document_id.eq(did))
				.all(&state.db)
				.await?;
			let out: Vec<Value> = links
				.into_iter()
				.map(|l| {
					json!({
						"id": l.id.to_string(),
						"documentId": l.document_id.to_string(),
						"transactionId": l.transaction_id.map(|id| id.to_string()),
						"accountId": l.account_id.map(|id| id.to_string()),
						"label": "Attachment",
						"date": null,
						"amountMinor": null,
						"currencyCode": null,
						"suggested": l.suggested,
					})
				})
				.collect();
			Ok(encode_response(fmt, &out))
		}
		("document", "listForTransaction" | "listForAccount") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let links = if method == "listForTransaction" {
				let tid: Id<Transaction> = parse_id(
					s_opt(&args, "transactionId").unwrap_or_default(),
					"transactionId",
				)?;
				DocumentLink::query()
					.filter(|l| l.entity_id.eq(eid) & l.transaction_id.eq(Some(tid)))
					.all(&state.db)
					.await?
			} else {
				let aid: Id<Account> =
					parse_id(s_opt(&args, "accountId").unwrap_or_default(), "accountId")?;
				DocumentLink::query()
					.filter(|l| l.entity_id.eq(eid) & l.account_id.eq(Some(aid)))
					.all(&state.db)
					.await?
			};
			let doc_ids: Vec<Id<ReceiptAttachment>> =
				links.iter().map(|l| l.document_id).collect();
			let mut out = Vec::with_capacity(doc_ids.len());
			if !doc_ids.is_empty() {
				let docs = ReceiptAttachment::query()
					.filter(|r| r.id.in_list(doc_ids) & r.entity_id.eq(eid))
					.all(&state.db)
					.await?;
				let by_id: HashMap<Id<ReceiptAttachment>, ReceiptAttachment> =
					docs.into_iter().map(|d| (d.id, d)).collect();
				for l in links {
					if let Some(doc) = by_id.get(&l.document_id) {
						out.push(inbox_receipt_json(doc, 1));
					}
				}
			}
			Ok(encode_response(fmt, &out))
		}
		("document", "suggest") => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			Ok(encode_response(
				fmt,
				&json!({
					"supplier": null,
					"date": null,
					"totalMinor": null,
					"currencyCode": null,
					"suggestions": [],
				}),
			))
		}
		_ => Err(ApiError::not_found(format!(
			"Unknown {endpoint} method: {method}"
		))),
	}
}

#[derive(Deserialize)]
pub struct BlobQuery {
	pub method: String,
	pub storage: String,
	pub path: String,
	pub exp: i64,
	pub sig: String,
}

fn verify_blob_query(state: &BackendState, q: &BlobQuery, expected_method: &str) -> Result<(), ApiError> {
	if q.storage != "private" || q.method != expected_method {
		return Err(ApiError::forbidden("Invalid storage capability."));
	}
	if Utc::now().timestamp() > q.exp {
		return Err(ApiError::forbidden("Storage capability expired."));
	}
	let payload = format!("{}|{}|{}", q.method, q.path, q.exp);
	if !state.verify_capability(&payload, &q.sig) {
		return Err(ApiError::forbidden("Invalid storage signature."));
	}
	Ok(())
}

/// `POST /api/storage/v1/blob` — native LeptosKit signed blob upload.
pub async fn handle_blob_upload(
	State(state): State<BackendState>,
	Query(q): Query<BlobQuery>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	verify_blob_query(&state, &q, "upload")?;
	if body.is_empty() || body.len() > MAX_BLOB_BYTES {
		return Err(ApiError::validation("Blob size out of bounds."));
	}
	let content_type = headers
		.get(header::CONTENT_TYPE)
		.and_then(|v| v.to_str().ok())
		.unwrap_or("application/octet-stream")
		.to_owned();
	let sha256 = BackendState::sha256_hex(&body);
	if let Some(mut existing) = ObjectBlob::query()
		.filter(|b| b.storage_path.eq(q.path.clone()))
		.first(&state.db)
		.await?
	{
		existing.content_type = content_type;
		existing.sha256 = sha256;
		existing.bytes = body.to_vec();
		existing.save(&state.db).await?;
	} else {
		NewObjectBlob {
			storage_path: q.path,
			content_type,
			sha256,
			bytes: body.to_vec(),
			expires_at: None,
		}
		.insert(&state.db)
		.await?;
	}
	Ok(StatusCode::OK.into_response())
}

/// `GET /api/storage/v1/blob` — native LeptosKit signed blob download.
pub async fn handle_blob_download(
	State(state): State<BackendState>,
	Query(q): Query<BlobQuery>,
) -> Result<Response, ApiError> {
	verify_blob_query(&state, &q, "temporaryFile")?;
	let blob = ObjectBlob::query()
		.filter(|b| b.storage_path.eq(q.path))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Blob not found."))?;
	let ct = HeaderValue::from_str(&blob.content_type)
		.unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
	Ok((
		StatusCode::OK,
		[
			(header::CONTENT_TYPE, ct),
			(header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
			(
				header::X_CONTENT_TYPE_OPTIONS,
				HeaderValue::from_static("nosniff"),
			),
		],
		blob.bytes,
	)
		.into_response())
}

fn data_import_json(imp: &DataImport) -> Value {
	json!({
		"id": imp.id.to_string(),
		"entityId": imp.entity_id.to_string(),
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

/// Dispatches `dataImport/*` endpoints using `openbudget_core::migration` and
/// high-throughput `insert_many_fast` chunked batch inserts.
pub async fn handle_data_import(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user_id = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;

	match method {
		"start" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Owner).await?;
			let source = s_opt(&args, "source").unwrap_or("otherCsv").to_owned();
			let row = NewDataImport {
				entity_id: eid,
				user_id,
				source,
				status: "collecting".to_owned(),
				file_names: Json(Vec::new()),
				summary: None,
				progress: None,
				error: None,
				applied_at: None,
			}
			.insert(&state.db)
			.await?;
			Ok(encode_response(fmt, &data_import_json(&row)))
		}
		"addFilePart" => {
			let iid: Id<DataImport> =
				parse_id(s_opt(&args, "importId").unwrap_or_default(), "importId")?;
			let mut imp = DataImport::query()
				.filter(|x| x.id.eq(iid))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Import not found."))?;
			let _ = state
				.require_entity(user_id, imp.entity_id, RoleLevel::Owner)
				.await?;
			let file_name = s_opt(&args, "fileName").unwrap_or("import.csv").to_owned();
			let part_index = args.get("partIndex").and_then(Value::as_i64).unwrap_or(0) as i32;
			let content = s_opt(&args, "base64Part").unwrap_or_default().to_owned();
			NewDataImportBlob {
				data_import_id: iid,
				name: file_name.clone(),
				part_index,
				content,
			}
			.insert(&state.db)
			.await?;
			if !imp.file_names.0.contains(&file_name) {
				imp.file_names.0.push(file_name);
				imp.save(&state.db).await?;
			}
			Ok(encode_response(fmt, &data_import_json(&imp)))
		}
		"preview" | "previewYnab" => {
			let iid: Id<DataImport> =
				parse_id(s_opt(&args, "importId").unwrap_or_default(), "importId")?;
			let mut imp = DataImport::query()
				.filter(|x| x.id.eq(iid))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Import not found."))?;
			let (entity, _) = state
				.require_entity(user_id, imp.entity_id, RoleLevel::Owner)
				.await?;
			let mut blobs = DataImportBlob::query()
				.filter(|b| b.data_import_id.eq(iid))
				.all(&state.db)
				.await?;
			blobs.sort_by_key(|b| (b.name.clone(), b.part_index));
			let mut combined = String::new();
			for b in blobs {
				if let Ok(decoded) = BASE64.decode(b.content.as_bytes())
					&& let Ok(text) = String::from_utf8(decoded)
				{
					combined.push_str(&text);
					combined.push('\n');
				}
			}
			let day_first = args.get("dayFirst").and_then(Value::as_bool).unwrap_or(false);
			let parsed = parse_statement_csv(&combined, 2, day_first)
				.map_err(ApiError::validation)?;
			let first_date = parsed.iter().map(|r| r.date).min().map(|d| d.to_string());
			let last_date = parsed.iter().map(|r| r.date).max().map(|d| d.to_string());
			let summary = json!({
				"title": format!("Import from {}", imp.source),
				"planCurrencyCode": entity.base_currency_code,
				"accounts": [{
					"name": "Imported account",
					"kind": "checking",
					"currencyCode": entity.base_currency_code,
					"onBudget": true,
					"closed": false,
					"transactionCount": parsed.len(),
					"sourceBalanceMinor": null,
					"alreadyImported": false,
				}],
				"categoryCount": 0,
				"envelopeCount": 0,
				"transactionCount": parsed.len(),
				"transferCount": 0,
				"allocationCount": 0,
				"goalCount": 0,
				"contactCount": 0,
				"invoiceCount": 0,
				"firstDate": first_date,
				"lastDate": last_date,
				"alreadyImportedCount": 0,
				"notes": [],
			});
			imp.status = "previewed".to_owned();
			imp.summary = Some(Json(summary));
			imp.save(&state.db).await?;
			Ok(encode_response(fmt, &data_import_json(&imp)))
		}
		"applyStep" => {
			let iid: Id<DataImport> =
				parse_id(s_opt(&args, "importId").unwrap_or_default(), "importId")?;
			let mut imp = DataImport::query()
				.filter(|x| x.id.eq(iid))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Import not found."))?;
			let (entity, _) = state
				.require_entity(user_id, imp.entity_id, RoleLevel::Owner)
				.await?;
			let mut blobs = DataImportBlob::query()
				.filter(|b| b.data_import_id.eq(iid))
				.all(&state.db)
				.await?;
			blobs.sort_by_key(|b| (b.name.clone(), b.part_index));
			let mut combined = String::new();
			for b in blobs {
				if let Ok(decoded) = BASE64.decode(b.content.as_bytes())
					&& let Ok(text) = String::from_utf8(decoded)
				{
					combined.push_str(&text);
					combined.push('\n');
				}
			}
			let parsed = parse_statement_csv(&combined, 2, false)
				.map_err(ApiError::validation)?;
			let account = match Account::query()
				.filter(|a| a.entity_id.eq(imp.entity_id))
				.first(&state.db)
				.await?
			{
				Some(a) => a,
				None => NewAccount {
					entity_id: imp.entity_id,
					name: "Imported account".to_owned(),
					kind: "checking".to_owned(),
					currency_code: entity.base_currency_code.clone(),
					balance_source: "transactions".to_owned(),
					balance_minor: 0,
					on_budget: true,
					institution_id: None,
					plaid_connection_id: None,
					plaid_account_id: None,
					reported_balance_minor: None,
					reported_balance_at: None,
					ledger_account_id: None,
					reconciled_through_date: None,
					note: None,
					sort_order: 0,
					closed_at: None,
				}
				.insert(&state.db)
				.await?,
			};

			let rows: Vec<Transaction> = parsed
				.iter()
				.map(|r| {
					let dt = r.date.and_hms_opt(12, 0, 0).unwrap().and_utc();
					NewTransaction {
						entity_id: imp.entity_id,
						account_id: account.id,
						date: dt,
						amount_minor: r.amount_minor,
						base_amount_minor: r.amount_minor,
						fx_rate: "1".to_owned(),
						fx_rate_date: dt,
						fx_rate_source: "identity".to_owned(),
						kind: "standard".to_owned(),
						status: "cleared".to_owned(),
						flag: None,
						payee_id: None,
						description: r.payee.clone(),
						memo: r.memo.clone(),
						external_id: r.external_id.clone(),
						recurring_transaction_id: None,
						revision: 0,
					}
					.into_row()
				})
				.collect();
			let inserted = insert_many_fast(&state.db, rows).await?;
			imp.status = "applied".to_owned();
			imp.applied_at = Some(Utc::now());
			imp.progress = Some(Json(json!({
				"phase": "done",
				"done": inserted.len(),
				"total": inserted.len(),
				"accountsCreated": 0,
				"envelopesCreated": 0,
				"transactionsCreated": inserted.len(),
				"transfersCreated": 0,
				"allocationsCreated": 0,
				"goalsCreated": 0,
				"skippedDuplicates": 0,
				"contactsCreated": 0,
				"invoicesCreated": 0,
				"errors": [],
				"errorCount": 0,
			})));
			imp.save(&state.db).await?;
			Ok(encode_response(fmt, &data_import_json(&imp)))
		}
		"list" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let mut rows = DataImport::query()
				.filter(|x| x.entity_id.eq(eid))
				.all(&state.db)
				.await?;
			rows.sort_by(|a, b| b.created_at.cmp(&a.created_at));
			let out: Vec<Value> = rows.iter().map(data_import_json).collect();
			Ok(encode_response(fmt, &out))
		}
		"discard" => {
			let iid: Id<DataImport> =
				parse_id(s_opt(&args, "importId").unwrap_or_default(), "importId")?;
			if let Some(mut imp) = DataImport::query()
				.filter(|x| x.id.eq(iid))
				.first(&state.db)
				.await?
			{
				let _ = state
					.require_entity(user_id, imp.entity_id, RoleLevel::Owner)
					.await?;
				imp.status = "discarded".to_owned();
				imp.save(&state.db).await?;
			}
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		"ynabPlans" => Ok(encode_response(
			fmt,
			&json!({ "plans": [], "error": null }),
		)),
		_ => Err(ApiError::not_found(format!(
			"Unknown dataImport method: {method}"
		))),
	}
}

#[cfg(test)]
mod tests;
