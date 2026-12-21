//! The whole-account export: every budget the person owns, as one JSON
//! document streamed from a short-lived signed link.
//!
//! # Format (`openbudget.accountExport`, version 1)
//!
//! ```text
//! {
//!   "format": "openbudget.accountExport",
//!   "exportVersion": 1,
//!   "exportedAt": "2026-12-21T09:30:00.000Z",
//!   "budgets": [ <budget>, ... ]
//! }
//! ```
//!
//! Each `<budget>` is exactly the earlier server's per-budget export
//! (`entity/exportData`, `exportVersion` 2): `entity`, `categories`,
//! `envelopes`, `accounts`, `payees`, `recurringTransactions`,
//! `monthlyAllocations` and `transactions`, each transaction carrying its
//! `lines`. Amounts are integer minor units in the row's own currency
//! (transactions in the account currency with the stored base amount;
//! allocations in the budget's base currency). Transactions are ordered by
//! date, then id. Budgets shared with the person but owned by someone else
//! are not included: only an owner may export a budget, as before.
//!
//! # Limits
//!
//! The document is built for the one response and never stored. It is
//! written in pages of [`PAGE`] transactions, so a large budget never sits in
//! memory whole, and at most [`CONCURRENT`] exports run at once on a server,
//! one per account; another request is told to try again shortly. An export
//! still running after [`DEADLINE_MINUTES`] ends early, so a stalled download
//! cannot keep its place. Each page is read on its own,
//! so a write made during a long download may appear in a later page.
//!
//! The link names the person and an expiry ten minutes ahead, signed with a
//! key derived from the server signing key for this purpose alone. The
//! download re-reads which budgets the person owns, so a deleted account or
//! budget is never exported.

use std::collections::HashMap;
use std::collections::HashSet;
use std::io;
use std::sync::Arc;
use std::sync::LazyLock;

use axum::body::Body;
use axum::body::Bytes;
use axum::extract::Path;
use axum::extract::State;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::Response;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use hmac::Hmac;
use hmac::Mac;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Account;
use openbudget_db::Category;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::MonthlyAllocation;
use openbudget_db::Payee;
use openbudget_db::RecurringTransaction;
use openbudget_db::Timestamp;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;
use sha2::Sha256;
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::api::state::BackendState;

type HmacSha256 = Hmac<Sha256>;

/// The document's `format` field.
pub const FORMAT: &str = "openbudget.accountExport";
/// The document's `exportVersion`.
pub const EXPORT_VERSION: i64 = 1;
/// The per-budget documents keep the earlier server's export version.
pub const BUDGET_EXPORT_VERSION: i64 = 2;
/// Transactions read and written per page.
pub(crate) const PAGE: usize = 500;
/// Exports one server runs at once.
pub(crate) const CONCURRENT: usize = 4;
/// How long a signed link stays valid.
const LINK_TTL_MINUTES: i64 = 10;
/// Separates this key from every other use of the server signing key.
const KEY_CONTEXT: &[u8] = b"openbudget.account-export.v1";

/// The longest one export may run.
pub(crate) const DEADLINE_MINUTES: i64 = 15;

static SLOTS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(CONCURRENT)));

/// Accounts with an export running on this server.
static RUNNING: LazyLock<std::sync::Mutex<HashSet<Uuid>>> =
	LazyLock::new(|| std::sync::Mutex::new(HashSet::new()));

/// One account's running export; the account is free again when it drops.
struct Running(Uuid);

impl Running {
	fn claim(user: Id<AuthAccount>) -> Option<Self> {
		let mut running = RUNNING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
		running.insert(user.uuid()).then(|| Self(user.uuid()))
	}
}

impl Drop for Running {
	fn drop(&mut self) {
		RUNNING
			.lock()
			.unwrap_or_else(std::sync::PoisonError::into_inner)
			.remove(&self.0);
	}
}

/// A link to the caller's export, valid for ten minutes from `now`.
pub(crate) fn create_link(state: &BackendState, user: Id<AuthAccount>, now: DateTime<Utc>) -> String {
	let token = Payload {
		user,
		expires_at: now + Duration::minutes(LINK_TTL_MINUTES),
	}
	.mint(&signing_key(state));
	format!(
		"{}/account/export/{token}.json",
		state.public_origin.trim_end_matches('/')
	)
}

/// `GET /account/export/{token}`: the export, or a bare 404 for every
/// refusal so a probe learns nothing about which check failed.
pub async fn download(State(state): State<BackendState>, Path(token): Path<String>) -> Response {
	download_at(&state, &token, Utc::now(), SLOTS.clone()).await
}

pub(crate) async fn download_at(
	state: &BackendState,
	raw: &str,
	now: DateTime<Utc>,
	slots: Arc<Semaphore>,
) -> Response {
	let token = raw.strip_suffix(".json").unwrap_or(raw);
	let Some(payload) = Payload::verify(token, &signing_key(state), now) else {
		return plain(StatusCode::NOT_FOUND, "Not found");
	};
	let system = state.db.system("openbudget-account-export");
	match AuthAccount::query()
		.filter(|a| a.id.eq(payload.user))
		.count(&system)
		.await
	{
		Ok(0) => return plain(StatusCode::NOT_FOUND, "Not found"),
		Ok(_) => {}
		Err(_) => return unavailable(),
	}
	let Some(running) = Running::claim(payload.user) else {
		eprintln!("account export deferred: already running");
		return busy("Your export is already downloading. Try again once it finishes.");
	};
	let Ok(permit) = slots.try_acquire_owned() else {
		eprintln!("account export deferred: busy");
		return busy("Other exports are running. Try again in a minute.");
	};
	let budgets = match Entity::query()
		.filter(|e| e.owner_id.eq(payload.user))
		.order_by(|e| e.sort_order.asc())
		.all(&state.db)
		.await
	{
		Ok(rows) => rows.into_iter().map(|e| e.id).collect(),
		Err(_) => return unavailable(),
	};
	let run = Run {
		state: state.clone(),
		user: payload.user,
		budgets,
		exported_at: iso(now),
		step: Step::Open,
		written: 0,
		deadline: now + Duration::minutes(DEADLINE_MINUTES),
		_permit: permit,
		_running: running,
	};
	let body = Body::from_stream(futures_util::stream::unfold(run, |mut run| async move {
		let chunk = run.advance().await?;
		Some((chunk, run))
	}));
	let mut response = Response::new(body);
	let headers = response.headers_mut();
	headers.insert(
		header::CONTENT_TYPE,
		HeaderValue::from_static("application/json; charset=utf-8"),
	);
	if let Ok(value) = HeaderValue::from_str(&format!(
		"attachment; filename=\"openbudget-export-{}.json\"",
		now.format("%Y-%m-%d")
	)) {
		headers.insert(header::CONTENT_DISPOSITION, value);
	}
	headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	headers.insert(
		header::X_CONTENT_TYPE_OPTIONS,
		HeaderValue::from_static("nosniff"),
	);
	response
}

fn busy(text: &'static str) -> Response {
	let mut response = plain(StatusCode::SERVICE_UNAVAILABLE, text);
	response
		.headers_mut()
		.insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
	response
}

fn plain(status: StatusCode, text: &'static str) -> Response {
	let mut response = Response::new(Body::from(text));
	*response.status_mut() = status;
	response
		.headers_mut()
		.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
	response
		.headers_mut()
		.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
	response
}

fn unavailable() -> Response {
	eprintln!("account export failed: database unavailable");
	plain(
		StatusCode::SERVICE_UNAVAILABLE,
		"The export could not be prepared. Try again.",
	)
}

/// Where the stream is.
enum Step {
	Open,
	Budget(usize),
	Transactions {
		budget: usize,
		after: Option<(Timestamp, Id<Transaction>)>,
	},
	Close,
	Done,
}

/// One export in progress. The permit is released when the response body
/// is dropped, finished or not.
struct Run {
	state: BackendState,
	user: Id<AuthAccount>,
	budgets: Vec<Id<Entity>>,
	exported_at: String,
	step: Step,
	/// Budgets written so far.
	written: usize,
	/// When the export gives up its place and ends unfinished.
	deadline: DateTime<Utc>,
	_permit: OwnedSemaphorePermit,
	_running: Running,
}

impl Run {
	/// The next piece of the document, or `None` once it is complete. A
	/// database failure ends the body early, which the client sees as an
	/// incomplete download.
	async fn advance(&mut self) -> Option<Result<Bytes, io::Error>> {
		if !matches!(self.step, Step::Done) && Utc::now() > self.deadline {
			self.step = Step::Done;
			eprintln!("account export ended: over time after {} budgets", self.written);
			return Some(Err(io::Error::new(io::ErrorKind::TimedOut, "export ran too long")));
		}
		loop {
			match std::mem::replace(&mut self.step, Step::Done) {
				Step::Open => {
					self.step = Step::Budget(0);
					let head = json!({
						"format": FORMAT,
						"exportVersion": EXPORT_VERSION,
						"exportedAt": self.exported_at,
					})
					.to_string();
					let open = format!("{},\"budgets\":[", head.strip_suffix('}').unwrap_or(&head));
					return Some(Ok(Bytes::from(open)));
				}
				Step::Budget(index) => {
					let Some(&id) = self.budgets.get(index) else {
						self.step = Step::Close;
						continue;
					};
					match budget_head(&self.state, self.user, id, &self.exported_at).await {
						Ok(Some(head)) => {
							let mut text = if self.written > 0 { ",".to_owned() } else { String::new() };
							text.push_str(head.strip_suffix('}').unwrap_or(&head));
							text.push_str(",\"transactions\":[");
							self.written += 1;
							self.step = Step::Transactions {
								budget: index,
								after: None,
							};
							return Some(Ok(Bytes::from(text)));
						}
						// Deleted or given away since the download began.
						Ok(None) => {
							self.step = Step::Budget(index + 1);
						}
						Err(()) => return Some(Err(self.failed())),
					}
				}
				Step::Transactions { budget, after } => {
					let id = self.budgets[budget];
					let Ok(page) = transactions_page(&self.state, id, after).await else {
						return Some(Err(self.failed()));
					};
					let Some(last) = page.last().map(|(t, _)| (t.date, t.id)) else {
						self.step = Step::Budget(budget + 1);
						return Some(Ok(Bytes::from_static(b"]}")));
					};
					let full = page.len() == PAGE;
					let mut text = String::new();
					for (transaction, lines) in &page {
						if after.is_some() || !text.is_empty() {
							text.push(',');
						}
						text.push_str(&transaction_json(transaction, lines).to_string());
					}
					if full {
						self.step = Step::Transactions {
							budget,
							after: Some(last),
						};
					} else {
						text.push_str("]}");
						self.step = Step::Budget(budget + 1);
					}
					return Some(Ok(Bytes::from(text)));
				}
				Step::Close => {
					self.step = Step::Done;
					eprintln!("account export completed: budgets={}", self.written);
					return Some(Ok(Bytes::from_static(b"]}")));
				}
				Step::Done => return None,
			}
		}
	}

	fn failed(&mut self) -> io::Error {
		self.step = Step::Done;
		eprintln!(
			"account export stopped: database unavailable after budgets={}",
			self.written
		);
		io::Error::other("the export could not be completed")
	}
}

/// The budget's export without its transactions, or `None` when `user` no
/// longer owns it.
async fn budget_head(
	state: &BackendState,
	user: Id<AuthAccount>,
	id: Id<Entity>,
	exported_at: &str,
) -> Result<Option<String>, ()> {
	let db = &state.db;
	let entity = Entity::query()
		.filter(|e| e.id.eq(id))
		.first(db)
		.await
		.map_err(|_| ())?;
	let Some(entity) = entity.filter(|e| e.owner_id == user) else {
		return Ok(None);
	};
	let accounts = Account::query()
		.filter(|a| a.entity_id.eq(id))
		.order_by(|a| a.sort_order.asc())
		.all(db)
		.await
		.map_err(|_| ())?;
	let categories = Category::query()
		.filter(|c| c.entity_id.eq(id))
		.order_by(|c| c.sort_order.asc())
		.all(db)
		.await
		.map_err(|_| ())?;
	let envelopes = Envelope::query()
		.filter(|e| e.entity_id.eq(id))
		.order_by(|e| e.category_id.asc())
		.all(db)
		.await
		.map_err(|_| ())?;
	let payees = Payee::query()
		.filter(|p| p.entity_id.eq(id))
		.order_by(|p| p.name.asc())
		.all(db)
		.await
		.map_err(|_| ())?;
	let recurring = RecurringTransaction::query()
		.filter(|r| r.entity_id.eq(id))
		.order_by(|r| r.next_date.asc())
		.all(db)
		.await
		.map_err(|_| ())?;
	let mut allocations = MonthlyAllocation::query()
		.filter(|a| a.entity_id.eq(id))
		.all(db)
		.await
		.map_err(|_| ())?;
	allocations.sort_by(|a, b| {
		a.month
			.cmp(&b.month)
			.then_with(|| a.envelope_id.uuid().cmp(&b.envelope_id.uuid()))
	});
	let document = json!({
		"exportVersion": BUDGET_EXPORT_VERSION,
		"exportedAt": exported_at,
		"entity": {
			"id": entity.id.to_string(),
			"name": entity.name,
			"kind": entity.kind,
			"countryCode": entity.country_code,
			"baseCurrencyCode": entity.base_currency_code,
			"timeZone": entity.time_zone,
			"fiscalYearEndMonth": entity.fiscal_year_end_month,
			"fiscalYearEndDay": entity.fiscal_year_end_day,
			"createdAt": iso(entity.created_at),
		},
		"categories": categories.iter().map(|c| json!({
			"id": c.id.to_string(),
			"name": c.name,
			"sortOrder": c.sort_order,
			"isHidden": c.is_hidden,
		})).collect::<Vec<_>>(),
		"envelopes": envelopes.iter().map(|e| json!({
			"id": e.id.to_string(),
			"name": e.name,
			"categoryId": e.category_id.to_string(),
			"note": e.note,
			"taxCategoryCode": e.tax_category_code,
			"isHidden": e.is_hidden,
		})).collect::<Vec<_>>(),
		"accounts": accounts.iter().map(|a| json!({
			"id": a.id.to_string(),
			"name": a.name,
			"kind": a.kind,
			"currencyCode": a.currency_code,
			"balanceSource": a.balance_source,
			"balanceMinor": a.balance_minor,
			"onBudget": a.on_budget,
			"closedAt": a.closed_at.map(iso),
		})).collect::<Vec<_>>(),
		"payees": payees.iter().map(|p| json!({
			"id": p.id.to_string(),
			"name": p.name,
		})).collect::<Vec<_>>(),
		"recurringTransactions": recurring.iter().map(|r| json!({
			"id": r.id.to_string(),
			"accountId": r.account_id.to_string(),
			"description": r.description,
			"amountMinor": r.amount_minor,
			"frequency": r.frequency,
			"nextDate": iso(r.next_date),
			"endDate": r.end_date.map(iso),
			"isActive": r.is_active,
		})).collect::<Vec<_>>(),
		"monthlyAllocations": allocations.iter().map(|a| json!({
			"envelopeId": a.envelope_id.to_string(),
			"month": a.month,
			"allocatedMinor": a.allocated_minor,
		})).collect::<Vec<_>>(),
	});
	Ok(Some(document.to_string()))
}

/// Up to [`PAGE`] transactions after `after` in (date, id) order, each with
/// its lines.
async fn transactions_page(
	state: &BackendState,
	budget: Id<Entity>,
	after: Option<(Timestamp, Id<Transaction>)>,
) -> Result<Vec<(Transaction, Vec<TransactionLine>)>, ()> {
	let mut query = Transaction::query().filter(|t| t.entity_id.eq(budget));
	if let Some((date, id)) = after {
		query = query.filter(|t| t.date.gt(date) | (t.date.eq(date) & t.id.gt(id)));
	}
	let rows = query
		.order_by(|t| t.date.asc())
		.order_by(|t| t.id.asc())
		.limit(PAGE as u64)
		.all(&state.db)
		.await
		.map_err(|_| ())?;
	if rows.is_empty() {
		return Ok(Vec::new());
	}
	let ids: Vec<Id<Transaction>> = rows.iter().map(|t| t.id).collect();
	let mut by_header: HashMap<Id<Transaction>, Vec<TransactionLine>> = HashMap::new();
	for line in TransactionLine::query()
		.filter(|l| l.transaction_id.in_list(ids))
		.order_by(|l| l.sort_order.asc())
		.all(&state.db)
		.await
		.map_err(|_| ())?
	{
		by_header.entry(line.transaction_id).or_default().push(line);
	}
	Ok(rows
		.into_iter()
		.map(|t| {
			let lines = by_header.remove(&t.id).unwrap_or_default();
			(t, lines)
		})
		.collect())
}

fn transaction_json(t: &Transaction, lines: &[TransactionLine]) -> Value {
	json!({
		"id": t.id.to_string(),
		"accountId": t.account_id.to_string(),
		"date": iso(t.date),
		"amountMinor": t.amount_minor,
		"baseAmountMinor": t.base_amount_minor,
		"fxRate": t.fx_rate,
		"fxRateDate": iso(t.fx_rate_date),
		"fxRateSource": t.fx_rate_source,
		"kind": t.kind,
		"status": t.status,
		"description": t.description,
		"memo": t.memo,
		"payeeId": t.payee_id.map(|id| id.to_string()),
		"lines": lines.iter().map(|l| json!({
			"amountMinor": l.amount_minor,
			"baseAmountMinor": l.base_amount_minor,
			"envelopeId": l.envelope_id.map(|id| id.to_string()),
			"ledgerAccountId": l.ledger_account_id.map(|id| id.to_string()),
			"taxCategoryCode": l.tax_category_code,
			"businessUsePercent": l.business_use_percent,
			"salesTaxMinor": l.sales_tax_minor,
			"memo": l.memo,
			"sortOrder": l.sort_order,
		})).collect::<Vec<_>>(),
	})
}

/// The earlier server's instant format: RFC 3339, milliseconds, `Z`.
fn iso(at: Timestamp) -> String {
	at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn signing_key(state: &BackendState) -> [u8; 32] {
	let mut mac =
		HmacSha256::new_from_slice(&*state.signing_key).expect("HMAC accepts any key size");
	mac.update(KEY_CONTEXT);
	mac.finalize().into_bytes().into()
}

/// The signed fields: 16 bytes account id and a big-endian i64 expiry in
/// epoch milliseconds.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Payload {
	pub(crate) user: Id<AuthAccount>,
	pub(crate) expires_at: DateTime<Utc>,
}

impl Payload {
	fn encode(&self) -> [u8; 24] {
		let mut bytes = [0u8; 24];
		bytes[..16].copy_from_slice(self.user.uuid().as_bytes());
		bytes[16..].copy_from_slice(&self.expires_at.timestamp_millis().to_be_bytes());
		bytes
	}

	fn decode(bytes: &[u8]) -> Option<Self> {
		if bytes.len() != 24 {
			return None;
		}
		let millis = i64::from_be_bytes(bytes[16..24].try_into().ok()?);
		Some(Self {
			user: Id::from_uuid(Uuid::from_slice(&bytes[..16]).ok()?),
			expires_at: DateTime::from_timestamp_millis(millis)?,
		})
	}

	pub(crate) fn mint(&self, key: &[u8; 32]) -> String {
		let bytes = self.encode();
		let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key size");
		mac.update(&bytes);
		format!(
			"{}.{}",
			URL_SAFE_NO_PAD.encode(bytes),
			URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
		)
	}

	/// The payload, when the signature matches in constant time and the link
	/// has not expired.
	fn verify(token: &str, key: &[u8; 32], now: DateTime<Utc>) -> Option<Self> {
		let (body, signature) = token.split_once('.')?;
		if signature.contains('.') {
			return None;
		}
		let bytes = URL_SAFE_NO_PAD.decode(body.trim_end_matches('=')).ok()?;
		let signature = URL_SAFE_NO_PAD.decode(signature.trim_end_matches('=')).ok()?;
		let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key size");
		mac.update(&bytes);
		mac.verify_slice(&signature).ok()?;
		let payload = Self::decode(&bytes)?;
		(now <= payload.expires_at).then_some(payload)
	}
}

#[cfg(test)]
pub(crate) mod testing {
	//! Hooks the tests use to mint links with chosen keys and times.
	use super::*;

	pub(crate) fn key(state: &BackendState) -> [u8; 32] {
		signing_key(state)
	}
}
