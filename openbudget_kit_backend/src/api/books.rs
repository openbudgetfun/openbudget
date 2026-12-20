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
use openbudget_core::ledger::starter_chart_of_accounts;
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

fn parse_ts(raw: Option<&str>) -> DateTime<Utc> {
	let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
		return Utc::now();
	};
	if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
		return dt.with_timezone(&Utc);
	}
	if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
		return d.and_hms_opt(0, 0, 0).unwrap().and_utc();
	}
	Utc::now()
}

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

async fn ensure_starter_coa(
	state: &BackendState,
	entity_id: Id<openbudget_db::Entity>,
	country_code: &str,
	currency_code: &str,
) -> Result<Vec<LedgerAccount>, ApiError> {
	let existing = LedgerAccount::query()
		.filter(|a| a.entity_id.eq(entity_id))
		.all(&state.db)
		.await?;
	if !existing.is_empty() {
		return Ok(existing);
	}
	let rows: Vec<LedgerAccount> = starter_chart_of_accounts(country_code)
		.into_iter()
		.map(|s| {
			NewLedgerAccount {
				entity_id,
				code: s.code.to_owned(),
				name: s.name.to_owned(),
				kind: s.kind.to_owned(),
				system_role: s.system_role.map(str::to_owned),
				currency_code: Some(currency_code.to_owned()),
				tax_category_code: None,
				archived_at: None,
			}
			.into_row()
		})
		.collect();
	Ok(insert_many_fast(&state.db, rows).await?)
}

/// Dispatches `ledger/*` methods.
pub async fn handle_ledger(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user_id = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;

	match method {
		"listAccounts" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let mut accounts =
				ensure_starter_coa(state, eid, &entity.country_code, &entity.base_currency_code)
					.await?;
			if !args["includeArchived"].as_bool().unwrap_or(false) {
				accounts.retain(|a| a.archived_at.is_none());
			}
			accounts.sort_by(|a, b| a.code.cmp(&b.code));
			let out: Vec<LedgerAccountWire> = accounts.iter().map(ledger_account_json).collect();
			Ok(encode_response(fmt, &out))
		}
		"listJournals" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let page = history::page(state, eid, &args).await?;
			Ok(encode_response(fmt, &page))
		}
		"listJournalLines" => {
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
			let lines = JournalLine::query()
				.filter(|l| l.journal_id.eq(jid))
				.order_by(|l| l.line_number.asc())
				.all(&state.db)
				.await?;
			history::check_lines(state, journal.entity_id, lines.iter().map(|l| l.ledger_account_id)).await?;
			let out: Vec<JournalLineWire> = lines.iter().map(journal_line_json).collect();
			Ok(encode_response(fmt, &out))
		}
		"saveDraftJournal" | "postJournal" | "postReviewedJournal" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Books).await?;
			let date = parse_ts(s_opt(&args, "date"));
			let is_posting = method != "saveDraftJournal";

			if is_posting
				&& let Some(lock) = LedgerPeriodLock::query()
					.filter(|l| l.entity_id.eq(eid))
					.first(&state.db)
					.await?
				&& date <= lock.lock_date
			{
				return Err(ApiError::validation(format!(
					"Period is locked on or before {}.",
					lock.lock_date.date_naive()
				)));
			}

			let raw_lines = args
				.get("lines")
				.and_then(Value::as_array)
				.cloned()
				.unwrap_or_default();
			let mut parsed_lines = Vec::with_capacity(raw_lines.len());
			let mut core_lines = Vec::with_capacity(raw_lines.len());
			for (idx, l) in raw_lines.iter().enumerate() {
				let acc_id: Id<LedgerAccount> = parse_id(
					s_opt(l, "ledgerAccountId").unwrap_or_default(),
					"ledgerAccountId",
				)?;
				let debit = l.get("debitMinor").and_then(Value::as_i64).unwrap_or(0);
				let credit = l.get("creditMinor").and_then(Value::as_i64).unwrap_or(0);
				let base_debit = l.get("baseDebitMinor").and_then(Value::as_i64).unwrap_or(debit);
				let base_credit = l.get("baseCreditMinor").and_then(Value::as_i64).unwrap_or(credit);
				let cc = s_opt(l, "currencyCode")
					.unwrap_or(&entity.base_currency_code)
					.to_uppercase();
				core_lines.push(JournalLineDraft {
					ledger_account_id: acc_id.to_string(),
					base_debit_minor: base_debit,
					base_credit_minor: base_credit,
					currency_code: cc.clone(),
					debit_minor: debit,
					credit_minor: credit,
				});
				parsed_lines.push((idx as i32, acc_id, l.clone(), cc, debit, credit, base_debit, base_credit));
			}
			history::check_lines(state, eid, parsed_lines.iter().map(|line| line.1)).await?;

			if is_posting {
				validate_journal_lines(&core_lines).map_err(|e| ApiError::validation(e.to_string()))?;
			}

			let existing_id = s_opt(&args, "journalId")
				.map(|s| parse_id::<Journal>(s, "journalId"))
				.transpose()?;
			let source_transaction_id = s_opt(&args, "sourceTransactionId")
				.map(|s| parse_id::<Transaction>(s, "sourceTransactionId"))
				.transpose()?;
			if let Some(tid) = source_transaction_id {
				transaction_in(&state.db, eid, tid).await?;
			}
			let journal = if let Some(jid) = existing_id {
				let mut j = Journal::query()
					.filter(|x| x.id.eq(jid) & x.entity_id.eq(eid))
					.first(&state.db)
					.await?
					.ok_or_else(|| ApiError::not_found("Journal not found."))?;
				if j.status == "posted" {
					return Err(ApiError::validation(
						"Posted journals are immutable; reverse instead.",
					));
				}
				j.date = date;
				j.reference = s_opt(&args, "reference").unwrap_or(&j.reference).to_owned();
				j.narration = s_opt(&args, "narration").map(str::to_owned).or(j.narration);
				if is_posting {
					j.status = "posted".to_owned();
					j.posted_at = Some(Utc::now());
					j.posted_by = Some(user_id);
				}
				JournalLine::query()
					.filter(|l| l.journal_id.eq(jid))
					.delete(&state.db)
					.await?;
				j.save(&state.db).await?;
				j
			} else {
				NewJournal {
					entity_id: eid,
					date,
					reference: s_opt(&args, "reference").unwrap_or_default().to_owned(),
					narration: s_opt(&args, "narration").map(str::to_owned),
					status: if is_posting { "posted" } else { "draft" }.to_owned(),
					source: s_opt(&args, "source").unwrap_or("manual").to_owned(),
					source_transaction_id,
					source_revision: args.get("sourceRevision").and_then(Value::as_i64),
					posted_at: is_posting.then(Utc::now),
					posted_by: is_posting.then_some(user_id),
					reversal_of_journal_id: None,
				}
				.insert(&state.db)
				.await?
			};

			let new_lines: Vec<JournalLine> = parsed_lines
				.into_iter()
				.map(|(line_number, acc_id, raw, cc, debit, credit, base_debit, base_credit)| {
					NewJournalLine {
						journal_id: journal.id,
						ledger_account_id: acc_id,
						description: s_opt(&raw, "description").map(str::to_owned),
						line_number,
						debit_minor: debit,
						credit_minor: credit,
						currency_code: cc,
						base_debit_minor: base_debit,
						base_credit_minor: base_credit,
						fx_rate: s_opt(&raw, "fxRate").unwrap_or("1").to_owned(),
						fx_rate_date: date,
						fx_rate_source: s_opt(&raw, "fxRateSource").unwrap_or("identity").to_owned(),
						tax_code: s_opt(&raw, "taxCode").map(str::to_owned),
					}
					.into_row()
				})
				.collect();
			let _ = insert_many_fast(&state.db, new_lines).await?;
			Ok(encode_response(fmt, &journal_json(&journal)))
		}
		"reverseJournal" => {
			let jid: Id<Journal> =
				parse_id(s_opt(&args, "journalId").unwrap_or_default(), "journalId")?;
			let orig = Journal::query()
				.filter(|j| j.id.eq(jid))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Journal not found."))?;
			let _ = state
				.require_entity(user_id, orig.entity_id, RoleLevel::Books)
				.await?;
			let rev_date = parse_ts(s_opt(&args, "date"));
			let lines = JournalLine::query()
				.filter(|l| l.journal_id.eq(jid))
				.all(&state.db)
				.await?;
			let rev = NewJournal {
				entity_id: orig.entity_id,
				date: rev_date,
				reference: format!("REV-{}", orig.reference),
				narration: Some(
					s_opt(&args, "reason")
						.unwrap_or("Reversal journal")
						.to_owned(),
				),
				status: "posted".to_owned(),
				source: "reversal".to_owned(),
				source_transaction_id: orig.source_transaction_id,
				source_revision: orig.source_revision,
				posted_at: Some(Utc::now()),
				posted_by: Some(user_id),
				reversal_of_journal_id: Some(orig.id),
			}
			.insert(&state.db)
			.await?;
			let rev_lines: Vec<JournalLine> = lines
				.into_iter()
				.map(|l| {
					NewJournalLine {
						journal_id: rev.id,
						ledger_account_id: l.ledger_account_id,
						description: l.description,
						line_number: l.line_number,
						debit_minor: l.credit_minor,
						credit_minor: l.debit_minor,
						currency_code: l.currency_code,
						base_debit_minor: l.base_credit_minor,
						base_credit_minor: l.base_debit_minor,
						fx_rate: l.fx_rate,
						fx_rate_date: rev_date,
						fx_rate_source: l.fx_rate_source,
						tax_code: l.tax_code,
					}
					.into_row()
				})
				.collect();
			let _ = insert_many_fast(&state.db, rev_lines).await?;
			Ok(encode_response(fmt, &journal_json(&rev)))
		}
		"getLockDate" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let lock = LedgerPeriodLock::query()
				.filter(|l| l.entity_id.eq(eid))
				.first(&state.db)
				.await?;
			let out = lock.map(|l| json!({
				"entityId": eid.to_string(), "lockDate": l.lock_date.to_rfc3339(),
			}));
			Ok(encode_response(fmt, &out))
		}
		"setLockDate" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Books).await?;
			let existing = LedgerPeriodLock::query()
				.filter(|l| l.entity_id.eq(eid))
				.first(&state.db)
				.await?;
			if let Some(raw_date) = s_opt(&args, "lockDate") {
				let dt = parse_ts(Some(raw_date));
				if let Some(mut l) = existing {
					l.lock_date = dt;
					l.set_by = user_id;
					l.save(&state.db).await?;
				} else {
					NewLedgerPeriodLock {
						entity_id: eid,
						lock_date: dt,
						set_by: user_id,
					}
					.insert(&state.db)
					.await?;
				}
				Ok(encode_response(fmt, &Some(dt.to_rfc3339())))
			} else {
				if let Some(l) = existing {
					l.destroy(&state.db).await?;
				}
				Ok(encode_response(fmt, &Option::<String>::None))
			}
		}
		"trialBalance" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let as_of = history::boundary(&args, "asOf")?.unwrap_or_else(Utc::now);
			let (accounts, totals) = tokio::try_join!(
				LedgerAccount::query().filter(|a| a.entity_id.eq(eid)).all(&state.db),
				crate::api::sql_agg::trial_balance_totals(&state.db, eid, Some(as_of)),
			)?;
			let acc_map: HashMap<Id<LedgerAccount>, &LedgerAccount> =
				accounts.iter().map(|a| (a.id, a)).collect();
			let mut entries = Vec::with_capacity(totals.len());
			let mut by_code = HashMap::new();
			let mut sum = [0i64; 2];
			for (acc_id, debit_minor, credit_minor) in totals {
				let acc = acc_map.get(&acc_id)
					.ok_or_else(|| ApiError::validation("Journal references another ledger."))?;
				for (side, value) in sum.iter_mut().zip([debit_minor, credit_minor]) {
					*side = side.checked_add(value).filter(|_| value >= 0)
						.ok_or_else(|| ApiError::validation("Invalid trial balance total."))?;
				}
				by_code.insert(&acc.code, acc);
				entries.push(TrialBalanceEntry {
					account_code: acc.code.clone(),
					account_name: acc.name.clone(),
					account_type: LedgerAccountType::parse(&acc.kind)
						.ok_or_else(|| ApiError::validation("Invalid ledger account type."))?,
					functional_debit_minor: debit_minor,
					functional_credit_minor: credit_minor,
				});
			}
			let tb = compute_trial_balance(&entries);
			let rows = tb.rows.into_iter().map(|row| {
				let account = by_code[&row.account_code];
				TrialBalanceRowWire {
					ledger_account_id: account.id.to_string(),
					system_role: account.system_role.clone(),
					row,
				}
			}).collect();
			Ok(encode_response(
				fmt,
				&TrialBalanceWire {
					entity_id: eid.to_string(),
					as_of: as_of.to_rfc3339(),
					currency_code: entity.base_currency_code,
					rows,
					total_debit_minor: tb.total_debit_minor,
					total_credit_minor: tb.total_credit_minor,
					is_balanced: tb.is_balanced,
				},
			))
		}
		"bankJournal" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let tid: Id<Transaction> = parse_id(
				s_opt(&args, "transactionId").unwrap_or_default(),
				"transactionId",
			)?;
			let j = Journal::query()
				.filter(|x| x.entity_id.eq(eid) & x.source_transaction_id.eq(Some(tid)))
				.first(&state.db)
				.await?;
			Ok(encode_response(fmt, &j.as_ref().map(journal_json)))
		}
		"listBankTransactions" => {
			#[derive(Serialize)]
			#[serde(rename_all = "camelCase")]
			struct BankTransactionWire {
				id: String,
				entity_id: String,
				account_id: String,
				date: String,
				amount_minor: i64,
				currency_code: String,
				description: String,
				status: String,
			}

			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let (txs, accounts) = tokio::try_join!(
				Transaction::query()
					.filter(|t| t.entity_id.eq(eid))
					.order_by(|t| t.date.desc())
					.limit(200)
					.all(&state.db),
				Account::query().filter(|a| a.entity_id.eq(eid)).all(&state.db),
			)?;
			let acc_ccy: HashMap<Id<Account>, &str> = accounts
				.iter()
				.map(|a| (a.id, a.currency_code.as_str()))
				.collect();
			let out: Vec<BankTransactionWire> = txs
				.into_iter()
				.map(|t| {
					let ccy = acc_ccy
						.get(&t.account_id)
						.copied()
						.unwrap_or(&entity.base_currency_code)
						.to_owned();
					BankTransactionWire {
						id: t.id.to_string(),
						entity_id: t.entity_id.to_string(),
						account_id: t.account_id.to_string(),
						date: t.date.to_rfc3339(),
						amount_minor: t.amount_minor,
						currency_code: ccy,
						description: t.description,
						status: t.status,
					}
				})
				.collect();
			Ok(encode_response(fmt, &out))
		}
		_ => Err(ApiError::not_found(format!("Unknown ledger method: {method}"))),
	}
}

fn invoice_profile_json(p: &InvoiceProfile) -> Value {
	json!({
		"id": p.id.to_string(),
		"entityId": p.entity_id.to_string(),
		"tradingName": p.trading_name,
		"legalName": p.legal_name,
		"address": p.address,
		"email": p.email,
		"phone": p.phone,
		"website": p.website,
		"taxRegistered": p.tax_registered,
		"taxNumber": p.tax_number,
		"companyNumber": p.company_number,
		"paymentDetails": p.payment_details,
		"footer": p.footer,
		"accentColor": p.accent_color,
		"logoPath": p.logo_path,
		"logoMimeType": p.logo_mime_type,
		"logoToken": p.logo_token,
		"paymentTermsDays": p.payment_terms_days,
		"defaultTaxRateBasisPoints": p.default_tax_rate_basis_points,
		"taxRounding": p.tax_rounding,
		"numberPrefix": p.number_prefix,
		"numberWidth": p.number_width,
		"nextNumber": p.next_number,
		"remindersEnabled": p.reminders_enabled,
	})
}

fn contact_json(c: &Contact) -> Value {
	json!({
		"id": c.id.to_string(),
		"entityId": c.entity_id.to_string(),
		"name": c.name,
		"email": c.email,
		"phone": c.phone,
		"taxNumber": c.tax_number,
		"addressLines": c.address_lines,
		"city": c.city,
		"region": c.region,
		"postalCode": c.postal_code,
		"countryCode": c.country_code,
		"isCustomer": c.is_customer,
		"isSupplier": c.is_supplier,
		"archivedAt": c.archived_at.map(|t| t.to_rfc3339()),
	})
}

fn invoice_json(inv: &Invoice, lines: &[InvoiceLine], payments: &[InvoicePayment], deliveries: &[InvoiceDelivery]) -> Value {
	let derived = derive_invoice_status(
		&inv.status,
		inv.total_minor,
		inv.paid_minor,
		inv.due_date.date_naive(),
		Utc::now().date_naive(),
	);
	json!({
		"id": inv.id.to_string(),
		"entityId": inv.entity_id.to_string(),
		"contactId": inv.contact_id.map(|id| id.to_string()),
		"status": inv.status,
		"derivedStatus": derived,
		"number": inv.number,
		"reference": inv.reference,
		"currencyCode": inv.currency_code,
		"issueDate": inv.issue_date.to_rfc3339(),
		"supplyDate": inv.supply_date.map(|t| t.to_rfc3339()),
		"dueDate": inv.due_date.to_rfc3339(),
		"taxInclusive": inv.tax_inclusive,
		"taxRounding": inv.tax_rounding,
		"taxRegistered": inv.tax_registered,
		"subtotalMinor": inv.subtotal_minor,
		"taxMinor": inv.tax_minor,
		"totalMinor": inv.total_minor,
		"paidMinor": inv.paid_minor,
		"amountDueMinor": (inv.total_minor - inv.paid_minor).max(0),
		"customerName": inv.customer_name,
		"customerEmail": inv.customer_email,
		"customerAddress": inv.customer_address,
		"customerTaxNumber": inv.customer_tax_number,
		"notes": inv.notes,
		"supplierName": inv.supplier_name,
		"supplierAddress": inv.supplier_address,
		"supplierTaxNumber": inv.supplier_tax_number,
		"remindersEnabled": inv.reminders_enabled,
		"remindersSent": inv.reminders_sent,
		"lastReminderAt": inv.last_reminder_at.map(|t| t.to_rfc3339()),
		"publicToken": inv.public_token,
		"issuedAt": inv.issued_at.map(|t| t.to_rfc3339()),
		"firstSentAt": inv.first_sent_at.map(|t| t.to_rfc3339()),
		"voidedAt": inv.voided_at.map(|t| t.to_rfc3339()),
		"voidReason": inv.void_reason,
		"createdAt": inv.created_at.to_rfc3339(),
		"lines": lines.iter().map(|l| json!({
			"id": l.id.to_string(),
			"invoiceId": l.invoice_id.to_string(),
			"position": l.position,
			"description": l.description,
			"quantityThousandths": l.quantity_thousandths,
			"unitPriceMinor": l.unit_price_minor,
			"discountBasisPoints": l.discount_basis_points,
			"taxKind": l.tax_kind,
			"taxRateBasisPoints": l.tax_rate_basis_points,
			"netMinor": l.net_minor,
			"taxMinor": l.tax_minor,
			"grossMinor": l.gross_minor,
		})).collect::<Vec<_>>(),
		"payments": payments.iter().map(|p| json!({
			"id": p.id.to_string(),
			"invoiceId": p.invoice_id.to_string(),
			"amountMinor": p.amount_minor,
			"paidOn": p.paid_on.to_rfc3339(),
			"transactionId": p.transaction_id.map(|id| id.to_string()),
			"note": p.note,
		})).collect::<Vec<_>>(),
		"deliveries": deliveries.iter().map(|d| json!({
			"id": d.id.to_string(),
			"kind": d.kind,
			"toEmail": d.to_email,
			"subject": d.subject,
			"succeeded": d.succeeded,
			"failure": d.failure,
			"createdAt": d.created_at.to_rfc3339(),
		})).collect::<Vec<_>>(),
	})
}

/// Dispatches `invoice/*` methods.
pub async fn handle_invoice(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user_id = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;

	match method {
		"profile" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let profile = InvoiceProfile::query()
				.filter(|p| p.entity_id.eq(eid))
				.first(&state.db)
				.await?;
			let out = match profile {
				Some(p) => invoice_profile_json(&p),
				None => json!({
					"entityId": eid.to_string(),
					"tradingName": entity.name,
					"taxRegistered": false,
					"accentColor": "#0F766E",
					"paymentTermsDays": 30,
					"defaultTaxRateBasisPoints": 0,
					"taxRounding": "perLine",
					"numberPrefix": "INV-",
					"numberWidth": 4,
					"nextNumber": 1,
					"remindersEnabled": true,
				}),
			};
			Ok(encode_response(fmt, &out))
		}
		"saveProfile" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Books).await?;
			let existing = InvoiceProfile::query()
				.filter(|p| p.entity_id.eq(eid))
				.first(&state.db)
				.await?;
			let saved = if let Some(mut p) = existing {
				if let Some(v) = s_opt(&args, "tradingName") {
					p.trading_name = v.to_owned();
				}
				p.legal_name = s_opt(&args, "legalName").map(str::to_owned).or(p.legal_name);
				p.address = s_opt(&args, "address").map(str::to_owned).or(p.address);
				p.email = s_opt(&args, "email").map(str::to_owned).or(p.email);
				p.phone = s_opt(&args, "phone").map(str::to_owned).or(p.phone);
				p.website = s_opt(&args, "website").map(str::to_owned).or(p.website);
				if let Some(b) = args.get("taxRegistered").and_then(Value::as_bool) {
					p.tax_registered = b;
				}
				p.tax_number = s_opt(&args, "taxNumber").map(str::to_owned).or(p.tax_number);
				p.company_number = s_opt(&args, "companyNumber").map(str::to_owned).or(p.company_number);
				p.payment_details = s_opt(&args, "paymentDetails").map(str::to_owned).or(p.payment_details);
				p.footer = s_opt(&args, "footer").map(str::to_owned).or(p.footer);
				if let Some(c) = s_opt(&args, "accentColor") {
					p.accent_color = c.to_owned();
				}
				if let Some(days) = args.get("paymentTermsDays").and_then(Value::as_i64) {
					p.payment_terms_days = days as i32;
				}
				if let Some(rate) = args.get("defaultTaxRateBasisPoints").and_then(Value::as_i64) {
					p.default_tax_rate_basis_points = rate as i32;
				}
				if let Some(r) = s_opt(&args, "taxRounding") {
					p.tax_rounding = r.to_owned();
				}
				if let Some(pref) = s_opt(&args, "numberPrefix") {
					p.number_prefix = pref.to_owned();
				}
				if let Some(rem) = args.get("remindersEnabled").and_then(Value::as_bool) {
					p.reminders_enabled = rem;
				}
				p.save(&state.db).await?;
				p
			} else {
				NewInvoiceProfile {
					entity_id: eid,
					trading_name: s_opt(&args, "tradingName").unwrap_or(&entity.name).to_owned(),
					legal_name: s_opt(&args, "legalName").map(str::to_owned),
					address: s_opt(&args, "address").map(str::to_owned),
					email: s_opt(&args, "email").map(str::to_owned),
					phone: s_opt(&args, "phone").map(str::to_owned),
					website: s_opt(&args, "website").map(str::to_owned),
					tax_registered: args.get("taxRegistered").and_then(Value::as_bool).unwrap_or(false),
					tax_number: s_opt(&args, "taxNumber").map(str::to_owned),
					company_number: s_opt(&args, "companyNumber").map(str::to_owned),
					payment_details: s_opt(&args, "paymentDetails").map(str::to_owned),
					footer: s_opt(&args, "footer").map(str::to_owned),
					accent_color: s_opt(&args, "accentColor").unwrap_or("#0F766E").to_owned(),
					logo_path: None,
					logo_mime_type: None,
					logo_token: None,
					payment_terms_days: args
						.get("paymentTermsDays")
						.and_then(Value::as_i64)
						.unwrap_or(30) as i32,
					default_tax_rate_basis_points: args
						.get("defaultTaxRateBasisPoints")
						.and_then(Value::as_i64)
						.unwrap_or(0) as i32,
					tax_rounding: s_opt(&args, "taxRounding").unwrap_or("perLine").to_owned(),
					number_prefix: s_opt(&args, "numberPrefix").unwrap_or("INV-").to_owned(),
					number_width: args.get("numberWidth").and_then(Value::as_i64).unwrap_or(4) as i32,
					next_number: args.get("nextNumber").and_then(Value::as_i64).unwrap_or(1),
					reminders_enabled: args
						.get("remindersEnabled")
						.and_then(Value::as_bool)
						.unwrap_or(true),
				}
				.insert(&state.db)
				.await?
			};
			Ok(encode_response(fmt, &invoice_profile_json(&saved)))
		}
		"setLogo" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Books).await?;
			let b64 = s_opt(&args, "bytesBase64")
				.or_else(|| s_opt(&args, "bytes"))
				.ok_or_else(|| ApiError::validation("Logo bytes required."))?;
			let raw = BASE64
				.decode(b64)
				.map_err(|_| ApiError::validation("Invalid base64 logo."))?;
			let mime = s_opt(&args, "mimeType").unwrap_or("image/png").to_owned();
			let path = format!("logos/{eid}/{}", Uuid::new_v4());
			let sha = BackendState::sha256_hex(&raw);
			NewObjectBlob {
				storage_path: path.clone(),
				content_type: mime.clone(),
				sha256: sha,
				bytes: raw,
				expires_at: None,
			}
			.insert(&state.db)
			.await?;
			let token = Uuid::new_v4().to_string();
			let mut p = match InvoiceProfile::query()
				.filter(|x| x.entity_id.eq(eid))
				.first(&state.db)
				.await?
			{
				Some(p) => p,
				None => NewInvoiceProfile {
					entity_id: eid,
					trading_name: entity.name,
					legal_name: None,
					address: None,
					email: None,
					phone: None,
					website: None,
					tax_registered: false,
					tax_number: None,
					company_number: None,
					payment_details: None,
					footer: None,
					accent_color: "#0F766E".into(),
					logo_path: None,
					logo_mime_type: None,
					logo_token: None,
					payment_terms_days: 30,
					default_tax_rate_basis_points: 0,
					tax_rounding: "perLine".into(),
					number_prefix: "INV-".into(),
					number_width: 4,
					next_number: 1,
					reminders_enabled: true,
				}
				.insert(&state.db)
				.await?,
			};
			p.logo_path = Some(path);
			p.logo_mime_type = Some(mime);
			p.logo_token = Some(token);
			p.save(&state.db).await?;
			Ok(encode_response(fmt, &invoice_profile_json(&p)))
		}
		"clearLogo" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Books).await?;
			if let Some(mut p) = InvoiceProfile::query()
				.filter(|x| x.entity_id.eq(eid))
				.first(&state.db)
				.await?
			{
				p.logo_path = None;
				p.logo_mime_type = None;
				p.logo_token = None;
				p.save(&state.db).await?;
				return Ok(encode_response(fmt, &invoice_profile_json(&p)));
			}
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		"contacts" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let mut rows = Contact::query()
				.filter(|c| c.entity_id.eq(eid))
				.all(&state.db)
				.await?;
			rows.sort_by(|a, b| a.name.cmp(&b.name));
			let out: Vec<Value> = rows.iter().map(contact_json).collect();
			Ok(encode_response(fmt, &out))
		}
		"saveContact" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Books).await?;
			let name = s_opt(&args, "name")
				.ok_or_else(|| ApiError::validation("Contact name is required."))?;
			let existing_id = s_opt(&args, "contactId")
				.or_else(|| s_opt(&args, "id"))
				.map(|s| parse_id::<Contact>(s, "contactId"))
				.transpose()?;
			let saved = if let Some(cid) = existing_id {
				let mut c = Contact::query()
					.filter(|x| x.id.eq(cid) & x.entity_id.eq(eid))
					.first(&state.db)
					.await?
					.ok_or_else(|| ApiError::not_found("Contact not found."))?;
				c.name = name.to_owned();
				c.email = s_opt(&args, "email").map(str::to_owned).or(c.email);
				c.phone = s_opt(&args, "phone").map(str::to_owned).or(c.phone);
				c.tax_number = s_opt(&args, "taxNumber").map(str::to_owned).or(c.tax_number);
				c.address_lines = s_opt(&args, "addressLines").map(str::to_owned).or(c.address_lines);
				c.save(&state.db).await?;
				c
			} else {
				NewContact {
					entity_id: eid,
					name: name.to_owned(),
					email: s_opt(&args, "email").map(str::to_owned),
					phone: s_opt(&args, "phone").map(str::to_owned),
					tax_number: s_opt(&args, "taxNumber").map(str::to_owned),
					address_lines: s_opt(&args, "addressLines").map(str::to_owned),
					city: s_opt(&args, "city").map(str::to_owned),
					region: s_opt(&args, "region").map(str::to_owned),
					postal_code: s_opt(&args, "postalCode").map(str::to_owned),
					country_code: s_opt(&args, "countryCode").map(str::to_owned),
					is_customer: args.get("isCustomer").and_then(Value::as_bool).unwrap_or(true),
					is_supplier: args.get("isSupplier").and_then(Value::as_bool).unwrap_or(false),
					source_id: None,
					archived_at: None,
				}
				.insert(&state.db)
				.await?
			};
			Ok(encode_response(fmt, &contact_json(&saved)))
		}
		"list" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let mut invs = Invoice::query()
				.filter(|i| i.entity_id.eq(eid))
				.all(&state.db)
				.await?;
			invs.sort_by(|a, b| b.issue_date.cmp(&a.issue_date));
			let out: Vec<Value> = invs
				.iter()
				.map(|i| invoice_json(i, &[], &[], &[]))
				.collect();
			Ok(encode_response(fmt, &out))
		}
		"get" => {
			let inv_id: Id<Invoice> =
				parse_id(s_opt(&args, "invoiceId").unwrap_or_default(), "invoiceId")?;
			let inv = Invoice::query()
				.filter(|i| i.id.eq(inv_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Invoice not found."))?;
			let _ = state
				.require_entity(user_id, inv.entity_id, RoleLevel::Viewer)
				.await?;
			let (lines, payments, deliveries) = tokio::try_join!(
				InvoiceLine::query().filter(|l| l.invoice_id.eq(inv_id)).all(&state.db),
				InvoicePayment::query().filter(|p| p.invoice_id.eq(inv_id)).all(&state.db),
				InvoiceDelivery::query().filter(|d| d.invoice_id.eq(inv_id)).all(&state.db),
			)?;
			let mut detail = invoice_json(&inv, &lines, &payments, &deliveries);
			// Keep the existing top-level fields while supplying the typed invoice detail.
			let mut invoice = detail.clone();
			for key in ["lines", "payments", "deliveries"] {
				invoice.as_object_mut().unwrap().remove(key);
			}
			detail["invoice"] = invoice;
			// The free-form note belongs to the invoice. Detail notes are a list.
			detail["notes"] = json!([]);
			detail["state"] = match detail["derivedStatus"].as_str() {
				Some("issued") if inv.first_sent_at.is_some() => json!("sent"),
				Some("issued") => json!("awaitingPayment"),
				_ => detail["derivedStatus"].clone(),
			};
			Ok(encode_response(fmt, &detail))
		}
		"saveDraft" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Books).await?;
			let tax_inclusive = args.get("taxInclusive").and_then(Value::as_bool).unwrap_or(false);
			let tax_rounding_str = s_opt(&args, "taxRounding").unwrap_or("perLine");
			let tax_rounding = InvoiceTaxRounding::parse(tax_rounding_str);
			let raw_lines = args
				.get("lines")
				.and_then(Value::as_array)
				.cloned()
				.unwrap_or_default();
			let inputs: Vec<InvoiceLineInput> = raw_lines
				.iter()
				.map(|l| InvoiceLineInput {
					quantity_thousandths: l.get("quantityThousandths").and_then(Value::as_i64).unwrap_or(1_000),
					unit_price_minor: l.get("unitPriceMinor").and_then(Value::as_i64).unwrap_or(0),
					discount_basis_points: l.get("discountBasisPoints").and_then(Value::as_i64).unwrap_or(0) as i32,
					tax_rate_basis_points: l.get("taxRateBasisPoints").and_then(Value::as_i64).unwrap_or(0) as i32,
					tax_kind: InvoiceTaxKind::parse(s_opt(l, "taxKind").unwrap_or("standard")),
				})
				.collect();
			let totals = compute_invoice_totals(&inputs, tax_inclusive, tax_rounding)
				.map_err(ApiError::validation)?;
			let existing_id = s_opt(&args, "invoiceId")
				.map(|s| parse_id::<Invoice>(s, "invoiceId"))
				.transpose()?;
			let issue_date = parse_ts(s_opt(&args, "issueDate"));
			let due_date = s_opt(&args, "dueDate")
				.map(|s| parse_ts(Some(s)))
				.unwrap_or_else(|| issue_date + Duration::days(30));

			let inv = if let Some(iid) = existing_id {
				let mut inv = Invoice::query()
					.filter(|i| i.id.eq(iid) & i.entity_id.eq(eid))
					.first(&state.db)
					.await?
					.ok_or_else(|| ApiError::not_found("Invoice not found."))?;
				if inv.status != "draft" {
					return Err(ApiError::validation("Only draft invoices can be edited."));
				}
				inv.issue_date = issue_date;
				inv.due_date = due_date;
				inv.reference = s_opt(&args, "reference").map(str::to_owned).or(inv.reference);
				inv.customer_name = s_opt(&args, "customerName").map(str::to_owned).or(inv.customer_name);
				inv.customer_email = s_opt(&args, "customerEmail").map(str::to_owned).or(inv.customer_email);
				inv.notes = s_opt(&args, "notes").map(str::to_owned).or(inv.notes);
				inv.tax_inclusive = tax_inclusive;
				inv.tax_rounding = tax_rounding_str.to_owned();
				inv.subtotal_minor = totals.subtotal_minor;
				inv.tax_minor = totals.tax_minor;
				inv.total_minor = totals.total_minor;
				InvoiceLine::query()
					.filter(|l| l.invoice_id.eq(iid))
					.delete(&state.db)
					.await?;
				inv.save(&state.db).await?;
				inv
			} else {
				let contact_id = s_opt(&args, "contactId")
					.map(|s| parse_id::<Contact>(s, "contactId"))
					.transpose()?;
				if let Some(cid) = contact_id {
					contact_in(&state.db, eid, cid).await?;
				}
				NewInvoice {
					entity_id: eid,
					contact_id,
					status: "draft".to_owned(),
					number: None,
					reference: s_opt(&args, "reference").map(str::to_owned),
					currency_code: s_opt(&args, "currencyCode")
						.unwrap_or(&entity.base_currency_code)
						.to_uppercase(),
					issue_date,
					supply_date: s_opt(&args, "supplyDate").map(|s| parse_ts(Some(s))),
					due_date,
					tax_inclusive,
					tax_rounding: tax_rounding_str.to_owned(),
					tax_registered: args.get("taxRegistered").and_then(Value::as_bool).unwrap_or(false),
					subtotal_minor: totals.subtotal_minor,
					tax_minor: totals.tax_minor,
					total_minor: totals.total_minor,
					paid_minor: 0,
					tax_in_tax_currency_minor: None,
					tax_currency_rate: None,
					tax_currency_rate_date: None,
					customer_name: s_opt(&args, "customerName").map(str::to_owned),
					customer_email: s_opt(&args, "customerEmail").map(str::to_owned),
					customer_address: s_opt(&args, "customerAddress").map(str::to_owned),
					customer_tax_number: s_opt(&args, "customerTaxNumber").map(str::to_owned),
					notes: s_opt(&args, "notes").map(str::to_owned),
					supplier_name: Some(entity.name.clone()),
					supplier_address: None,
					supplier_tax_number: None,
					reminders_enabled: true,
					reminders_sent: 0,
					last_reminder_at: None,
					public_token: None,
					pdf_path: None,
					pdf_sha256: None,
					source: "created".to_owned(),
					source_id: None,
					issued_at: None,
					first_sent_at: None,
					voided_at: None,
					void_reason: None,
				}
				.insert(&state.db)
				.await?
			};

			let new_lines: Vec<InvoiceLine> = raw_lines
				.iter()
				.zip(totals.lines.iter())
				.enumerate()
				.map(|(pos, (raw, calc))| {
					NewInvoiceLine {
						invoice_id: inv.id,
						position: pos as i32,
						description: s_opt(raw, "description").unwrap_or("Item").to_owned(),
						quantity_thousandths: raw
							.get("quantityThousandths")
							.and_then(Value::as_i64)
							.unwrap_or(1_000),
						unit_price_minor: raw
							.get("unitPriceMinor")
							.and_then(Value::as_i64)
							.unwrap_or(0),
						discount_basis_points: raw
							.get("discountBasisPoints")
							.and_then(Value::as_i64)
							.unwrap_or(0) as i32,
						tax_kind: s_opt(raw, "taxKind").unwrap_or("standard").to_owned(),
						tax_rate_basis_points: raw
							.get("taxRateBasisPoints")
							.and_then(Value::as_i64)
							.unwrap_or(0) as i32,
						net_minor: calc.net_minor,
						tax_minor: calc.tax_minor,
						gross_minor: calc.gross_minor,
					}
					.into_row()
				})
				.collect();
			let saved_lines = insert_many_fast(&state.db, new_lines).await?;
			Ok(encode_response(fmt, &invoice_json(&inv, &saved_lines, &[], &[])))
		}
		"deleteDraft" => {
			let inv_id: Id<Invoice> =
				parse_id(s_opt(&args, "invoiceId").unwrap_or_default(), "invoiceId")?;
			let inv = Invoice::query()
				.filter(|i| i.id.eq(inv_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Invoice not found."))?;
			let _ = state
				.require_entity(user_id, inv.entity_id, RoleLevel::Books)
				.await?;
			if inv.status != "draft" {
				return Err(ApiError::validation("Only draft invoices can be deleted."));
			}
			inv.destroy(&state.db).await?;
			Ok(encode_response(fmt, &json!({"ok": true})))
		}
		"issue" => {
			let inv_id: Id<Invoice> =
				parse_id(s_opt(&args, "invoiceId").unwrap_or_default(), "invoiceId")?;
			let mut inv = Invoice::query()
				.filter(|i| i.id.eq(inv_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Invoice not found."))?;
			let _ = state
				.require_entity(user_id, inv.entity_id, RoleLevel::Books)
				.await?;
			let (prefix, width, seq) = if let Some(mut p) = InvoiceProfile::query()
				.filter(|x| x.entity_id.eq(inv.entity_id))
				.first(&state.db)
				.await?
			{
				let s = p.next_number;
				p.next_number += 1;
				let pref = p.number_prefix.clone();
				let w = p.number_width;
				p.save(&state.db).await?;
				(pref, w, s)
			} else {
				("INV-".to_owned(), 4, 1)
			};
			inv.number = Some(format_invoice_number(&prefix, width, seq));
			inv.status = "issued".to_owned();
			inv.issued_at = Some(Utc::now());
			inv.public_token = Some(Uuid::new_v4().to_string());
			inv.save(&state.db).await?;
			let lines = InvoiceLine::query()
				.filter(|l| l.invoice_id.eq(inv_id))
				.all(&state.db)
				.await?;
			Ok(encode_response(fmt, &invoice_json(&inv, &lines, &[], &[])))
		}
		"send" | "markSent" => {
			let inv_id: Id<Invoice> =
				parse_id(s_opt(&args, "invoiceId").unwrap_or_default(), "invoiceId")?;
			let mut inv = Invoice::query()
				.filter(|i| i.id.eq(inv_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Invoice not found."))?;
			let _ = state
				.require_entity(user_id, inv.entity_id, RoleLevel::Books)
				.await?;
			let to_email = s_opt(&args, "toEmail")
				.map(str::to_owned)
				.or_else(|| inv.customer_email.clone());
			let mut succeeded = true;
			let mut failure = None;

			if method == "send"
				&& let (Some(mailer), Some(to)) = (&state.mail, to_email.as_deref())
			{
				let number = inv.number.clone().unwrap_or_else(|| "DRAFT".to_owned());
				let brand_name = inv.supplier_name.clone().unwrap_or_else(|| "OpenBudget".to_owned());
				let subject = format!("Invoice {number} from {brand_name}");
				let total_str = format!("{} {:.2}", inv.currency_code, (inv.total_minor as f64) / 100.0);
				let due_str = format!(
					"{} {:.2}",
					inv.currency_code,
					((inv.total_minor - inv.paid_minor).max(0) as f64) / 100.0
				);
				let view_url = format!(
					"{}/invoices/{}",
					state.public_origin,
					inv.public_token.clone().unwrap_or_else(|| inv.id.to_string())
				);
				let email = InvoiceEmail {
					kind_of_message: "invoice_email".to_owned(),
					kind: InvoiceEmailKind::Invoice,
					to: to.to_owned(),
					reply_to: None,
					subject: subject.clone(),
					preview: format!("{due_str} due on {}", inv.due_date.format("%d %b %Y")),
					brand: Brand {
						name: brand_name,
						accent: "#0F766E".to_owned(),
						logo_url: None,
					},
					invoice: InvoiceSummary {
						number,
						customer_name: inv.customer_name.clone().unwrap_or_else(|| "Customer".to_owned()),
						total: total_str,
						amount_due: due_str,
						due_date: inv.due_date.format("%d %b %Y").to_string(),
						late: Utc::now() > inv.due_date,
						view_url,
					},
					message: s_opt(&args, "message").map(str::to_owned),
					payment_details: None,
					footer: None,
				};
				if let Err(err) = mailer.send_direct(&email).await {
					succeeded = false;
					failure = Some(err);
				}
			}

			inv.status = "sent".to_owned();
			if inv.first_sent_at.is_none() {
				inv.first_sent_at = Some(Utc::now());
			}
			inv.save(&state.db).await?;
			NewInvoiceDelivery {
				invoice_id: inv_id,
				kind: if method == "send" { "email" } else { "markedSent" }.to_owned(),
				to_email,
				subject: inv.number.as_ref().map(|n| format!("Invoice {n}")),
				succeeded,
				failure,
				pdf_sha256: inv.pdf_sha256.clone(),
			}
			.insert(&state.db)
			.await?;
			Ok(encode_response(fmt, &invoice_json(&inv, &[], &[], &[])))
		}
		"recordPayment" => {
			let inv_id: Id<Invoice> =
				parse_id(s_opt(&args, "invoiceId").unwrap_or_default(), "invoiceId")?;
			let mut inv = Invoice::query()
				.filter(|i| i.id.eq(inv_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Invoice not found."))?;
			let _ = state
				.require_entity(user_id, inv.entity_id, RoleLevel::Books)
				.await?;
			let amount = args
				.get("amountMinor")
				.and_then(Value::as_i64)
				.ok_or_else(|| ApiError::validation("amountMinor is required."))?;
			let transaction_id = s_opt(&args, "transactionId")
				.map(|s| parse_id::<Transaction>(s, "transactionId"))
				.transpose()?;
			if let Some(tid) = transaction_id {
				transaction_in(&state.db, inv.entity_id, tid).await?;
			}
			NewInvoicePayment {
				invoice_id: inv_id,
				amount_minor: amount,
				paid_on: parse_ts(s_opt(&args, "paidOn")),
				transaction_id,
				note: s_opt(&args, "note").map(str::to_owned),
			}
			.insert(&state.db)
			.await?;
			inv.paid_minor += amount;
			inv.save(&state.db).await?;
			Ok(encode_response(fmt, &invoice_json(&inv, &[], &[], &[])))
		}
		"removePayment" => {
			let pid: Id<InvoicePayment> =
				parse_id(s_opt(&args, "paymentId").unwrap_or_default(), "paymentId")?;
			let p = InvoicePayment::query()
				.filter(|x| x.id.eq(pid))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Payment not found."))?;
			let mut inv = Invoice::query()
				.filter(|i| i.id.eq(p.invoice_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Invoice not found."))?;
			let _ = state
				.require_entity(user_id, inv.entity_id, RoleLevel::Books)
				.await?;
			inv.paid_minor = (inv.paid_minor - p.amount_minor).max(0);
			p.destroy(&state.db).await?;
			inv.save(&state.db).await?;
			Ok(encode_response(fmt, &invoice_json(&inv, &[], &[], &[])))
		}
		"voidInvoice" => {
			let inv_id: Id<Invoice> =
				parse_id(s_opt(&args, "invoiceId").unwrap_or_default(), "invoiceId")?;
			let mut inv = Invoice::query()
				.filter(|i| i.id.eq(inv_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Invoice not found."))?;
			let _ = state
				.require_entity(user_id, inv.entity_id, RoleLevel::Books)
				.await?;
			inv.status = "voided".to_owned();
			inv.voided_at = Some(Utc::now());
			inv.void_reason = s_opt(&args, "reason").map(str::to_owned);
			inv.save(&state.db).await?;
			Ok(encode_response(fmt, &invoice_json(&inv, &[], &[], &[])))
		}
		"setReminders" => {
			let inv_id: Id<Invoice> =
				parse_id(s_opt(&args, "invoiceId").unwrap_or_default(), "invoiceId")?;
			let mut inv = Invoice::query()
				.filter(|i| i.id.eq(inv_id))
				.first(&state.db)
				.await?
				.ok_or_else(|| ApiError::not_found("Invoice not found."))?;
			let _ = state
				.require_entity(user_id, inv.entity_id, RoleLevel::Books)
				.await?;
			inv.reminders_enabled = args
				.get("enabled")
				.and_then(Value::as_bool)
				.unwrap_or(inv.reminders_enabled);
			inv.save(&state.db).await?;
			Ok(encode_response(fmt, &invoice_json(&inv, &[], &[], &[])))
		}
		"expectedIncome" => {
			let eid = parse_id(s_opt(&args, "entityId").unwrap_or_default(), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let invs = Invoice::query()
				.filter(|i| {
					i.entity_id.eq(eid)
						& i.status
							.in_list(vec!["issued".to_owned(), "sent".to_owned()])
				})
				.all(&state.db)
				.await?;
			let mut due_minor = 0i64;
			let mut overdue_minor = 0i64;
			let today = Utc::now().date_naive();
			for i in &invs {
				let rem = (i.total_minor - i.paid_minor).max(0);
				due_minor += rem;
				if i.due_date.date_naive() < today {
					overdue_minor += rem;
				}
			}
			Ok(encode_response(
				fmt,
				&json!({
					"currencyCode": entity.base_currency_code,
					"totalDueMinor": due_minor,
					"overdueMinor": overdue_minor,
				}),
			))
		}
		_ => Err(ApiError::not_found(format!("Unknown invoice method: {method}"))),
	}
}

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
