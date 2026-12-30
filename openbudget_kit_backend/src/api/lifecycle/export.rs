//! The whole-account export: every budget the person owns and their own
//! account records, as one JSON document streamed from a short-lived signed
//! link.
//!
//! # Format (`openbudget.accountExport`, version 2)
//!
//! ```text
//! {
//!   "format": "openbudget.accountExport",
//!   "exportVersion": 2,
//!   "exportedAt": "2026-12-21T09:30:00.000Z",
//!   "files": "<what is not in the file, and where to open it>",
//!   "account": { "<section>": [ <row>, ... ], ... },
//!   "budgets": [ <budget>, ... ]
//! }
//! ```
//!
//! Each `<budget>` starts with exactly the earlier server's per-budget
//! export (`entity/exportData`, `exportVersion` 2): `entity`, `categories`,
//! `envelopes`, `accounts`, `payees`, `recurringTransactions`,
//! `monthlyAllocations` and `transactions`, each transaction carrying its
//! `lines`, ordered by date then id. [`BUDGET_SECTIONS`] follow: the books,
//! contacts, invoices and bills, notices, goals, spending-cut targets, tax
//! profiles, payee rules, valuations, wallets, bank connection names and
//! what each linked bank reported, which payments OpenBudget or an AI app put
//! in their envelope (`filings`, so the earlier `lines` stay as they were),
//! document metadata and the owner's own plans. [`ACCOUNT_SECTIONS`] hold
//! the person's settings and their Money guide conversations, proposals and
//! usage. A row is an object of the listed columns in camelCase; child rows
//! name their parent (`journalId`, `invoiceId`, ...). Amounts are integer
//! minor units with their currency beside them.
//!
//! Only listed columns are read, so nothing sealed or secret is exported:
//! no access tokens, keys, descriptors or link tokens, and no other
//! member's saved views or plans. Stored files are not in the document; the
//! `files` field says where to open them. Budgets shared with the person
//! but owned by someone else are not included: only an owner may export a
//! budget. [`NOT_EXPORTED`] says why each remaining table stays out.
//!
//! # Limits
//!
//! The document is built for the one response and never stored. Every
//! section is read in pages of [`PAGE`] rows, so a large budget never sits
//! in memory whole. At most [`Limits::concurrent`] exports run at once on a
//! server, one per account; another request is told to try again shortly.
//! An export gives up its place once it has run for [`Limits::deadline`] or
//! written nothing for [`Limits::idle`], whether or not the client is still
//! reading: the next request finds the place free, and the abandoned
//! download ends unfinished. Each page is read on its own, so a write made
//! during a long download may appear in a later page.
//!
//! The link names the person and an expiry ten minutes ahead, signed with a
//! key derived from the server signing key for this purpose alone. The
//! download re-reads which budgets the person owns, so a deleted account or
//! budget is never exported.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Instant;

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
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;
use openbudget_db::RecurringTransaction;
use openbudget_db::Timestamp;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;
use sha2::Sha256;
use uuid::Uuid;

use crate::api::state::BackendState;

type HmacSha256 = Hmac<Sha256>;

/// The document's `format` field.
pub const FORMAT: &str = "openbudget.accountExport";
/// The document's `exportVersion`.
pub const EXPORT_VERSION: i64 = 2;
/// The per-budget documents keep the earlier server's export version.
pub const BUDGET_EXPORT_VERSION: i64 = 2;
/// Rows read and written per page.
pub(crate) const PAGE: usize = 500;
/// How long a signed link stays valid.
const LINK_TTL_MINUTES: i64 = 10;
/// Separates this key from every other use of the server signing key.
const KEY_CONTEXT: &[u8] = b"openbudget.account-export.v1";

/// What the document says about the files it leaves out.
pub const FILES_NOTE: &str = "Stored files are not in this export: receipts and scanned documents, \
	 invoice PDFs and invoice logos. Open them from each budget in the app: receipts and scans in \
	 Documents, and each issued invoice's PDF with Open PDF in Invoices.";

/// How many exports run at once and how long each may hold its place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
	/// Exports one server runs at once.
	pub(crate) concurrent: usize,
	/// The longest one export may run.
	pub(crate) deadline: std::time::Duration,
	/// The longest an export may go without writing.
	pub(crate) idle: std::time::Duration,
}

impl Limits {
	pub(crate) const SERVER: Self = Self {
		concurrent: 4,
		deadline: std::time::Duration::from_secs(15 * 60),
		idle: std::time::Duration::from_secs(2 * 60),
	};
}

/// The places exports run in. A place whose export ran past its deadline or
/// went idle is taken back when the next request asks for one, so a stalled
/// client holds nothing once its time is up.
pub(crate) struct Gate {
	limits: Limits,
	places: std::sync::Mutex<HashMap<Uuid, Place>>,
	tickets: std::sync::atomic::AtomicU64,
}

struct Place {
	ticket: u64,
	started: Instant,
	progress: Arc<Progress>,
}

/// Shared between a running export and the gate.
struct Progress {
	last: std::sync::Mutex<Instant>,
	stopped: AtomicBool,
}

/// Why a request got no place.
enum Refused {
	SameAccount,
	Full,
}

impl Gate {
	pub(crate) fn new(limits: Limits) -> Arc<Self> {
		Arc::new(Self {
			limits,
			places: std::sync::Mutex::new(HashMap::new()),
			tickets: std::sync::atomic::AtomicU64::new(0),
		})
	}

	fn places(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, Place>> {
		self.places.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
	}

	/// Exports holding a place now, after taking back any that are over time.
	#[cfg(test)]
	pub(crate) fn running(&self) -> usize {
		let mut places = self.places();
		self.reclaim(&mut places, Instant::now());
		places.len()
	}

	fn reclaim(&self, places: &mut HashMap<Uuid, Place>, now: Instant) {
		places.retain(|_, place| {
			let over = now.duration_since(place.started) > self.limits.deadline
				|| now.duration_since(place.progress.last()) > self.limits.idle;
			if over {
				place.progress.stopped.store(true, Ordering::SeqCst);
				eprintln!("account export ended: over time");
			}
			!over
		});
	}

	fn claim(self: &Arc<Self>, user: Id<AuthAccount>) -> Result<Pass, Refused> {
		let now = Instant::now();
		let mut places = self.places();
		self.reclaim(&mut places, now);
		if places.contains_key(&user.uuid()) {
			return Err(Refused::SameAccount);
		}
		if places.len() >= self.limits.concurrent {
			return Err(Refused::Full);
		}
		let ticket = self.tickets.fetch_add(1, Ordering::SeqCst);
		let progress = Arc::new(Progress {
			last: std::sync::Mutex::new(now),
			stopped: AtomicBool::new(false),
		});
		places.insert(
			user.uuid(),
			Place {
				ticket,
				started: now,
				progress: progress.clone(),
			},
		);
		Ok(Pass {
			gate: self.clone(),
			user: user.uuid(),
			ticket,
			progress,
		})
	}
}

impl Progress {
	fn last(&self) -> Instant {
		*self.last.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
	}
}

/// A running export's place; given back when the body ends or is dropped.
struct Pass {
	gate: Arc<Gate>,
	user: Uuid,
	ticket: u64,
	progress: Arc<Progress>,
}

impl Pass {
	/// Whether the gate took the place back, or the export is over time.
	fn over(&self) -> bool {
		if self.progress.stopped.load(Ordering::SeqCst) {
			return true;
		}
		let mut places = self.gate.places();
		self.gate.reclaim(&mut places, Instant::now());
		self.progress.stopped.load(Ordering::SeqCst)
	}

	fn wrote(&self) {
		*self
			.progress
			.last
			.lock()
			.unwrap_or_else(std::sync::PoisonError::into_inner) = Instant::now();
	}
}

impl Drop for Pass {
	fn drop(&mut self) {
		let mut places = self.gate.places();
		if places.get(&self.user).is_some_and(|place| place.ticket == self.ticket) {
			places.remove(&self.user);
		}
	}
}

static GATE: LazyLock<Arc<Gate>> = LazyLock::new(|| Gate::new(Limits::SERVER));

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
	download_at(&state, &token, Utc::now(), &GATE).await
}

pub(crate) async fn download_at(
	state: &BackendState,
	raw: &str,
	now: DateTime<Utc>,
	gate: &Arc<Gate>,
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
	let pass = match gate.claim(payload.user) {
		Ok(pass) => pass,
		Err(Refused::SameAccount) => {
			eprintln!("account export deferred: already running");
			return busy("Your export is already downloading. Try again once it finishes.");
		}
		Err(Refused::Full) => {
			eprintln!("account export deferred: busy");
			return busy("Other exports are running. Try again in a minute.");
		}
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
		pass,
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
	Account {
		section: usize,
		after: Option<Uuid>,
	},
	Budget(usize),
	Transactions {
		budget: usize,
		after: Option<(Timestamp, Id<Transaction>)>,
	},
	Sections {
		budget: usize,
		section: usize,
		after: Option<Uuid>,
	},
	Close,
	Done,
}

/// One export in progress. Its place is given back when the response body
/// is dropped, finished or not, or taken back by the gate when it is over
/// time.
struct Run {
	state: BackendState,
	user: Id<AuthAccount>,
	budgets: Vec<Id<Entity>>,
	exported_at: String,
	step: Step,
	/// Budgets written so far.
	written: usize,
	pass: Pass,
}

impl Run {
	/// The next piece of the document, or `None` once it is complete. A
	/// database failure or running over time ends the body early, which the
	/// client sees as an incomplete download.
	async fn advance(&mut self) -> Option<Result<Bytes, io::Error>> {
		let next = self.next().await;
		if matches!(next, Some(Ok(_))) {
			self.pass.wrote();
		}
		next
	}

	async fn next(&mut self) -> Option<Result<Bytes, io::Error>> {
		if !matches!(self.step, Step::Done) && self.pass.over() {
			self.step = Step::Done;
			eprintln!("account export ended: over time after {} budgets", self.written);
			return Some(Err(io::Error::new(io::ErrorKind::TimedOut, "export ran too long")));
		}
		loop {
			match std::mem::replace(&mut self.step, Step::Done) {
				Step::Open => {
					self.step = Step::Account {
						section: 0,
						after: None,
					};
					let head = json!({
						"format": FORMAT,
						"exportVersion": EXPORT_VERSION,
						"exportedAt": self.exported_at,
						"files": FILES_NOTE,
					})
					.to_string();
					let open = format!("{},\"account\":{{", head.strip_suffix('}').unwrap_or(&head));
					return Some(Ok(Bytes::from(open)));
				}
				Step::Account { section, after } => {
					let Some(spec) = ACCOUNT_SECTIONS.get(section) else {
						self.step = Step::Budget(0);
						return Some(Ok(Bytes::from_static(b"},\"budgets\":[")));
					};
					let scope = [Sql::Uuid(self.user.uuid())];
					let Ok(page) = section_page(&self.state, spec, &scope, after).await else {
						return Some(Err(self.failed()));
					};
					let (text, last) = page_text(spec, section == 0, after, &page);
					self.step = match last {
						Some(last) => Step::Account {
							section,
							after: Some(last),
						},
						None => Step::Account {
							section: section + 1,
							after: None,
						},
					};
					return Some(Ok(Bytes::from(text)));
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
					let sections = Step::Sections {
						budget,
						section: 0,
						after: None,
					};
					let Some(last) = page.last().map(|(t, _)| (t.date, t.id)) else {
						self.step = sections;
						return Some(Ok(Bytes::from_static(b"]")));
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
						text.push(']');
						self.step = sections;
					}
					return Some(Ok(Bytes::from(text)));
				}
				Step::Sections {
					budget,
					section,
					after,
				} => {
					let Some(spec) = BUDGET_SECTIONS.get(section) else {
						self.step = Step::Budget(budget + 1);
						return Some(Ok(Bytes::from_static(b"}")));
					};
					let scope = [Sql::Uuid(self.budgets[budget].uuid()), Sql::Uuid(self.user.uuid())];
					let Ok(page) = section_page(&self.state, spec, &scope, after).await else {
						return Some(Err(self.failed()));
					};
					let (text, last) = page_text(spec, false, after, &page);
					self.step = Step::Sections {
						budget,
						section: if last.is_some() { section } else { section + 1 },
						after: last,
					};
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

/// One page of a section as document text: the section's opening when
/// `after` is `None`, its rows, and its closing when the page is the last.
/// Answers the id to continue after, or `None` once the section is closed.
fn page_text(spec: &Section, first: bool, after: Option<Uuid>, page: &[(Uuid, Value)]) -> (String, Option<Uuid>) {
	let mut text = String::new();
	if after.is_none() {
		if !first {
			text.push(',');
		}
		text.push_str(&Value::String(spec.key.to_owned()).to_string());
		text.push_str(":[");
	}
	for (index, (_, row)) in page.iter().enumerate() {
		if after.is_some() || index > 0 {
			text.push(',');
		}
		text.push_str(&row.to_string());
	}
	if page.len() == PAGE {
		(text, page.last().map(|(id, _)| *id))
	} else {
		text.push(']');
		(text, None)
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

/// How a column is written.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
	Id,
	Text,
	Int,
	Bool,
	Time,
	/// A JSON document, whether stored as JSON or as text holding one.
	Json,
}

/// Which rows of a table a section holds.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Scope {
	/// The budget's rows (`entity_id`).
	Budget,
	/// The budget's rows that the owner made (`entity_id` and `user_id`):
	/// another member's are theirs.
	Owners,
	/// Rows whose `via` column names a row of `parent` in the budget.
	BudgetChild { parent: &'static str, via: &'static str },
	/// [`Scope::BudgetChild`], and only the rows where `mark` is set.
	BudgetChildMarked {
		parent: &'static str,
		via: &'static str,
		mark: &'static str,
	},
	/// The person's own rows (`user_id`).
	Person,
	/// Rows whose `via` column names a row of `parent` that is the person's.
	PersonChild { parent: &'static str, via: &'static str },
}

/// One array of the document: `key` holds the listed `columns` of the
/// table's rows in `scope`, by id. A column not listed is never read.
#[derive(Debug)]
pub(crate) struct Section {
	pub(crate) key: &'static str,
	pub(crate) table: &'static str,
	pub(crate) scope: Scope,
	pub(crate) columns: &'static [(&'static str, Kind)],
}

use Kind::Bool as B;
use Kind::Id as I;
use Kind::Int as N;
use Kind::Json as J;
use Kind::Text as T;
use Kind::Time as W;

/// The tables of the earlier per-budget export, written by
/// [`budget_head`] and [`transactions_page`].
#[cfg(test)]
pub(crate) const EARLIER_TABLES: &[&str] = &[
	"entity",
	"category",
	"envelope",
	"account",
	"payee",
	"recurring_transaction",
	"monthly_allocation",
	"transaction",
	"transaction_line",
];

/// What each budget holds after the earlier export's fields.
pub(crate) const BUDGET_SECTIONS: &[Section] = &[
	Section {
		key: "ledgerAccounts",
		table: "ledger_account",
		scope: Scope::Budget,
		columns: &[
			("code", T),
			("name", T),
			("kind", T),
			("system_role", T),
			("currency_code", T),
			("tax_category_code", T),
			("archived_at", W),
			("created_at", W),
		],
	},
	Section {
		key: "journals",
		table: "journal",
		scope: Scope::Budget,
		columns: &[
			("date", W),
			("reference", T),
			("narration", T),
			("status", T),
			("source", T),
			("source_transaction_id", I),
			("source_revision", N),
			("posted_at", W),
			("posted_by", I),
			("reversal_of_journal_id", I),
			("created_at", W),
		],
	},
	Section {
		key: "journalLines",
		table: "journal_line",
		scope: Scope::BudgetChild {
			parent: "journal",
			via: "journal_id",
		},
		columns: &[
			("journal_id", I),
			("ledger_account_id", I),
			("description", T),
			("line_number", N),
			("debit_minor", N),
			("credit_minor", N),
			("currency_code", T),
			("base_debit_minor", N),
			("base_credit_minor", N),
			("fx_rate", T),
			("fx_rate_date", W),
			("fx_rate_source", T),
			("tax_code", T),
		],
	},
	Section {
		key: "periodLocks",
		table: "ledger_period_lock",
		scope: Scope::Budget,
		columns: &[("lock_date", W), ("set_by", I), ("set_at", W)],
	},
	Section {
		key: "contacts",
		table: "contact",
		scope: Scope::Budget,
		columns: &[
			("name", T),
			("email", T),
			("phone", T),
			("tax_number", T),
			("address_lines", T),
			("city", T),
			("region", T),
			("postal_code", T),
			("country_code", T),
			("is_customer", B),
			("is_supplier", B),
			("source_id", T),
			("archived_at", W),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "invoiceProfiles",
		table: "invoice_profile",
		scope: Scope::Budget,
		columns: &[
			("trading_name", T),
			("legal_name", T),
			("address", T),
			("email", T),
			("phone", T),
			("website", T),
			("tax_registered", B),
			("tax_number", T),
			("company_number", T),
			("payment_details", T),
			("footer", T),
			("accent_color", T),
			("logo_mime_type", T),
			("payment_terms_days", N),
			("default_tax_rate_basis_points", N),
			("tax_rounding", T),
			("number_prefix", T),
			("number_width", N),
			("next_number", N),
			("reminders_enabled", B),
			("created_at", W),
			("updated_at", W),
		],
	},
	// Sales invoices and supplier bills share one table; `source` and the
	// supplier fields tell them apart.
	Section {
		key: "invoices",
		table: "invoice",
		scope: Scope::Budget,
		columns: &[
			("contact_id", I),
			("status", T),
			("number", T),
			("reference", T),
			("currency_code", T),
			("issue_date", W),
			("supply_date", W),
			("due_date", W),
			("tax_inclusive", B),
			("tax_rounding", T),
			("tax_registered", B),
			("subtotal_minor", N),
			("tax_minor", N),
			("total_minor", N),
			("paid_minor", N),
			("tax_in_tax_currency_minor", N),
			("tax_currency_rate", T),
			("tax_currency_rate_date", W),
			("customer_name", T),
			("customer_email", T),
			("customer_address", T),
			("customer_tax_number", T),
			("notes", T),
			("supplier_name", T),
			("supplier_address", T),
			("supplier_tax_number", T),
			("reminders_enabled", B),
			("reminders_sent", N),
			("last_reminder_at", W),
			("pdf_sha256", T),
			("source", T),
			("source_id", T),
			("issued_at", W),
			("first_sent_at", W),
			("voided_at", W),
			("void_reason", T),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "invoiceLines",
		table: "invoice_line",
		scope: Scope::BudgetChild {
			parent: "invoice",
			via: "invoice_id",
		},
		columns: &[
			("invoice_id", I),
			("position", N),
			("description", T),
			("quantity_thousandths", N),
			("unit_price_minor", N),
			("discount_basis_points", N),
			("tax_kind", T),
			("tax_rate_basis_points", N),
			("net_minor", N),
			("tax_minor", N),
			("gross_minor", N),
		],
	},
	Section {
		key: "invoicePayments",
		table: "invoice_payment",
		scope: Scope::BudgetChild {
			parent: "invoice",
			via: "invoice_id",
		},
		columns: &[
			("invoice_id", I),
			("amount_minor", N),
			("paid_on", W),
			("transaction_id", I),
			("note", T),
			("created_at", W),
		],
	},
	Section {
		key: "invoiceDeliveries",
		table: "invoice_delivery",
		scope: Scope::BudgetChild {
			parent: "invoice",
			via: "invoice_id",
		},
		columns: &[
			("invoice_id", I),
			("kind", T),
			("to_email", T),
			("subject", T),
			("succeeded", B),
			("failure", T),
			("pdf_sha256", T),
			("created_at", W),
		],
	},
	Section {
		key: "notices",
		table: "notice",
		scope: Scope::Budget,
		columns: &[
			("kind", T),
			("status", T),
			("issuer", T),
			("reference", T),
			("currency_code", T),
			("full_amount_minor", N),
			("issued_on", W),
			("offence_on", W),
			("stages", J),
			("deadlines", J),
			("appeal_to", T),
			("steps", J),
			("paid_minor", N),
			("paid_on", W),
			("remind_by_email", B),
			("last_reminded_on", W),
			("note", T),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "envelopeGoals",
		table: "envelope_goal",
		scope: Scope::Budget,
		columns: &[
			("envelope_id", I),
			("kind", T),
			("amount_minor", N),
			("target_date", W),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "lifeGoals",
		table: "life_goal",
		scope: Scope::Budget,
		columns: &[
			("envelope_id", I),
			("kind", T),
			("title", T),
			("target_minor", N),
			("currency_code", T),
			("target_date", W),
			("answers_json", J),
			("growth_bps", N),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "lifePreferences",
		table: "life_preference",
		scope: Scope::Budget,
		columns: &[
			("topic", T),
			("statement", T),
			("importance", N),
			("question_key", T),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "imaginedScenarios",
		table: "imagined_scenario",
		scope: Scope::Budget,
		columns: &[
			("title", T),
			("idea_id", T),
			("request_json", J),
			("take_home_monthly_minor", N),
			("left_over_monthly_minor", N),
			("currency_code", T),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "spendingCutTargets",
		table: "spending_cut_target",
		scope: Scope::Budget,
		columns: &[
			("monthly_target_minor", N),
			("currency_code", T),
			("baseline_monthly_spend_minor", N),
			("baseline_window_days", N),
			("baseline_set_at", W),
			("note", T),
			("created_at", W),
			("updated_at", W),
		],
	},
	// Tax coding travels on the rows it codes: envelopes and transaction
	// lines (`taxCategoryCode`), ledger accounts and journal lines.
	Section {
		key: "taxProfiles",
		table: "tax_profile",
		scope: Scope::Budget,
		columns: &[
			("country_code", T),
			("profile_json", J),
			("created_at", W),
			("updated_at", W),
		],
	},
	// Where the budget pays tax: empty until someone has said. The main one
	// is the budget's own `countryCode`.
	Section {
		key: "taxCountries",
		table: "tax_country",
		scope: Scope::Budget,
		columns: &[
			("country_code", T),
			("basis", T),
			("starts_on", W),
			("ends_on", W),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "payeeRules",
		table: "transaction_rule",
		scope: Scope::Budget,
		columns: &[
			("payee_id", I),
			("envelope_id", I),
			("enabled", B),
			("created_at", W),
		],
	},
	// `rule` or `history` for a payment OpenBudget filed without asking, `app`
	// for one a connected AI app filed, and `undone` for one the person took
	// back.
	Section {
		key: "filings",
		table: "transaction_line",
		scope: Scope::BudgetChildMarked {
			parent: "transaction",
			via: "transaction_id",
			mark: "filing",
		},
		columns: &[("transaction_id", I), ("envelope_id", I), ("filing", T)],
	},
	Section {
		key: "transfers",
		table: "transfer",
		scope: Scope::BudgetChild {
			parent: "transaction",
			via: "from_transaction_id",
		},
		columns: &[
			("from_transaction_id", I),
			("to_transaction_id", I),
			("created_at", W),
		],
	},
	Section {
		key: "budgetTemplates",
		table: "budget_template",
		scope: Scope::Budget,
		columns: &[("name", T), ("created_at", W), ("updated_at", W)],
	},
	Section {
		key: "budgetTemplateLines",
		table: "budget_template_line",
		scope: Scope::BudgetChild {
			parent: "budget_template",
			via: "template_id",
		},
		columns: &[
			("template_id", I),
			("envelope_id", I),
			("allocated_minor", N),
		],
	},
	Section {
		key: "valuations",
		table: "account_valuation",
		scope: Scope::BudgetChild {
			parent: "account",
			via: "account_id",
		},
		columns: &[
			("account_id", I),
			("valuation_date", W),
			("value_minor", N),
			("source", T),
			("note", T),
			("created_at", W),
			("updated_at", W),
		],
	},
	// Public addresses only: a wallet's sealed descriptor is never read.
	Section {
		key: "wallets",
		table: "wallet",
		scope: Scope::Budget,
		columns: &[
			("account_id", I),
			("network", T),
			("address", T),
			("scan_networks", J),
			("label", T),
			("sync_status", T),
			("last_synced_at", W),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "walletHoldings",
		table: "wallet_holding",
		scope: Scope::BudgetChild {
			parent: "wallet",
			via: "wallet_id",
		},
		columns: &[
			("wallet_id", I),
			("network", T),
			("asset_id", T),
			("position", T),
			("symbol", T),
			("name", T),
			("token_program", T),
			("decimals", N),
			("quantity_raw", T),
			("is_nft", B),
			("spam_verdict", T),
			("price_currency_code", T),
			("unit_price", T),
			("value_minor", N),
			("price_source", T),
			("price_quality", T),
			("price_as_of", W),
			("cost_basis_minor", N),
			("realized_pnl_minor", N),
			("pnl_as_of", W),
			("updated_at", W),
		],
	},
	Section {
		key: "walletTransactions",
		table: "wallet_transaction",
		scope: Scope::BudgetChild {
			parent: "wallet",
			via: "wallet_id",
		},
		columns: &[
			("wallet_id", I),
			("network", T),
			("signature", T),
			("slot", N),
			("occurred_at", W),
			("description", T),
			("tx_type", T),
			("source", T),
			("category", T),
			("tags", J),
			("memo", T),
			("pnl_currency_code", T),
			("cost_basis_minor", N),
			("proceeds_minor", N),
			("realized_pnl_minor", N),
			("created_at", W),
		],
	},
	// The bank's name and the link's state: never its tokens or cursor.
	Section {
		key: "bankConnections",
		table: "plaid_connection",
		scope: Scope::Budget,
		columns: &[
			("institution_name", T),
			("plaid_institution_id", T),
			("sync_status", T),
			("last_synced_at", W),
			("created_at", W),
		],
	},
	// That a Monzo was linked, and how it went: never the client or tokens.
	Section {
		key: "monzoConnections",
		table: "monzo_connection",
		scope: Scope::Budget,
		columns: &[("status", T), ("last_synced_at", W), ("created_at", W)],
	},
	// Which provider was asked, and how it went: never the address the banks
	// are read at.
	Section {
		key: "bankTokenConnections",
		table: "simplefin_connection",
		scope: Scope::Budget,
		columns: &[
			("host", T),
			("status", T),
			("last_synced_at", W),
			("created_at", W),
		],
	},
	// The bank accounts seen through those links, and what each bank said
	// of its transactions, with the row each became.
	Section {
		key: "bankAccounts",
		table: "bank_feed",
		scope: Scope::Budget,
		columns: &[
			("provider", T),
			("account_id", I),
			("institution_id", I),
			("name", T),
			("kind", T),
			("currency_code", T),
			("balance_minor", N),
			("balance_at", W),
			("aside_minor", N),
			("opens_on", W),
			("state", T),
			("created_at", W),
		],
	},
	Section {
		key: "bankTransactions",
		table: "bank_entry",
		scope: Scope::Budget,
		columns: &[
			("feed_id", I),
			("transaction_id", I),
			("external_id", T),
			("state", T),
			("reason", T),
			("date", W),
			("amount_minor", N),
			("description", T),
			("merchant", T),
			("category", T),
			("original_amount_minor", N),
			("original_currency_code", T),
			("pending", B),
			("removed", B),
			("created_at", W),
		],
	},
	// What each stored file is; the files themselves stay out.
	Section {
		key: "documents",
		table: "receipt_attachment",
		scope: Scope::Budget,
		columns: &[
			("journal_id", I),
			("file_name", T),
			("mime_type", T),
			("size_bytes", N),
			("original_size_bytes", N),
			("title", T),
			("page_count", N),
			("read_date", W),
			("read", B),
			("review", J),
			("inbox_upload", B),
			("inbox_kept_at", W),
			("created_at", W),
		],
	},
	Section {
		key: "documentLinks",
		table: "document_link",
		scope: Scope::Budget,
		columns: &[
			("document_id", I),
			("transaction_id", I),
			("account_id", I),
			("suggested", B),
			("created_at", W),
		],
	},
	Section {
		key: "projects",
		table: "project_draft",
		scope: Scope::Owners,
		columns: &[
			("title", T),
			("plan_json", J),
			("revision", N),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "purchaseDecisions",
		table: "purchase_decision",
		scope: Scope::Owners,
		columns: &[
			("project_id", I),
			("title", T),
			("plan_json", J),
			("selected_plan", T),
			("revision", N),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "purchaseReferences",
		table: "purchase_reference",
		scope: Scope::Owners,
		columns: &[("reference", T), ("details_json", J)],
	},
];

/// What the `account` object holds.
pub(crate) const ACCOUNT_SECTIONS: &[Section] = &[
	Section {
		key: "settings",
		table: "user_settings",
		scope: Scope::Person,
		columns: &[
			("reporting_currency_code", T),
			("private_guide", B),
			("updated_at", W),
		],
	},
	Section {
		key: "notificationChoices",
		table: "notification_choice",
		scope: Scope::Person,
		columns: &[("kind", T), ("is_on", B), ("created_at", W), ("updated_at", W)],
	},
	// What they were told, by topic: it holds no words. The key only repeats
	// the ids and the day.
	Section {
		key: "notifications",
		table: "notification",
		scope: Scope::Person,
		columns: &[("entity_id", I), ("topic", T), ("subject_id", I), ("created_at", W), ("read_at", W)],
	},
	// Which model the person's own guide provider uses: never its key.
	Section {
		key: "guideProvider",
		table: "agent_provider_settings",
		scope: Scope::Person,
		columns: &[("base_url", T), ("model", T), ("updated_at", W)],
	},
	Section {
		key: "subscriptions",
		table: "entitlement",
		scope: Scope::Person,
		columns: &[
			("source", T),
			("status", T),
			("plan_id", T),
			("current_period_start", W),
			("current_period_end", W),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "guideConversations",
		table: "agent_conversation",
		scope: Scope::Person,
		columns: &[
			("entity_id", I),
			("title", T),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "guideMessages",
		table: "agent_message",
		scope: Scope::PersonChild {
			parent: "agent_conversation",
			via: "conversation_id",
		},
		columns: &[
			("conversation_id", I),
			("role", T),
			("content", T),
			("tool_calls_json", J),
			("tool_call_id", T),
			("citations_json", J),
			("touches_tax_or_investment", B),
			("created_at", W),
		],
	},
	Section {
		key: "guideProposals",
		table: "agent_proposal",
		scope: Scope::Person,
		columns: &[
			("entity_id", I),
			("conversation_id", I),
			("kind", T),
			("payload_json", J),
			("summary", T),
			("status", T),
			("rules_version", T),
			("created_at", W),
			("resolved_at", W),
			("connection_id", T),
			("app_name", T),
		],
	},
	Section {
		key: "guideUsage",
		table: "agent_usage_record",
		scope: Scope::Person,
		columns: &[
			("conversation_id", I),
			("provider", T),
			("model", T),
			("prompt_tokens", N),
			("cached_tokens", N),
			("completion_tokens", N),
			("cost_micro_usd", N),
			("allowance_period_start", W),
			("allowance_period_end", W),
			("created_at", W),
		],
	},
	Section {
		key: "widgets",
		table: "widget",
		scope: Scope::Person,
		columns: &[
			("entity_id", I),
			("title", T),
			("spec_json", J),
			("settings_json", J),
			("revision", N),
			("from_gallery", B),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "widgetVersions",
		table: "widget_revision",
		scope: Scope::PersonChild {
			parent: "widget",
			via: "widget_id",
		},
		columns: &[
			("widget_id", I),
			("revision", N),
			("spec_json", J),
			("request", T),
			("created_at", W),
		],
	},
	Section {
		key: "widgetChanges",
		table: "widget_edit",
		scope: Scope::Person,
		columns: &[
			("entity_id", I),
			("widget_id", I),
			("action", T),
			("value_json", J),
			("summary", T),
			("status", T),
			("created_at", W),
			("applied_at", W),
		],
	},
	Section {
		key: "dashboards",
		table: "dashboard",
		scope: Scope::Person,
		columns: &[
			("entity_id", I),
			("title", T),
			("items_json", J),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "sharedWidgets",
		table: "gallery_listing",
		scope: Scope::Person,
		columns: &[
			("kind", T),
			("title", T),
			("summary", T),
			("publisher", T),
			("content_json", J),
			("version", N),
			("status", T),
			("added", N),
			("created_at", W),
			("updated_at", W),
		],
	},
	Section {
		key: "galleryReports",
		table: "gallery_report",
		scope: Scope::Person,
		columns: &[("listing_id", I), ("reason", T), ("note", T), ("created_at", W)],
	},
];

/// Tables with a budget or person column that the export leaves out, and
/// why. The sign-in library's own tables are named by their pack.
#[cfg(test)]
pub(crate) const NOT_EXPORTED: &[(&str, &str)] = &[
	("entity_member", "other people's access to a budget: who they are is theirs"),
	("entity_invite", "invitation links and the addresses they were sent to"),
	("audit_event", "the server's change log, which names other members"),
	("agent_view", "saved chart views expire within days and show data exported elsewhere; another member's are theirs"),
	("agent_access_token", "credentials for connected AI apps"),
	("agent_connection_budget", "which budgets a connected AI app reaches, part of the app's grant"),
	("agent_connect_handoff", "short-lived hand-offs while an AI app's access is approved"),
	("agent_usage_reservation", "short holds that settle into the exported usage records"),
	("data_import", "the record of an import; the rows it imported are exported"),
	("data_import_blob", "copies of files the person imported"),
	("data_import_link", "how imported rows map to their source; the rows are exported"),
	("over_budget_look", "which envelopes were over when the server last looked; the plan is exported"),
	("wallet_network_state", "read positions on public chains"),
	("wallet_preview_rate_window", "a rate limit counter"),
	("stripe_checkout", "payment provider session ids, kept to match a payment to the account"),
	("stripe_customer", "the payment provider's customer id"),
	("solana_billing_payment", "signed payment transactions kept to settle a charge"),
	("solana_billing_challenge", "one-time payment sign-in messages"),
	("gallery_block", "whose shared widgets the person hides, which would name someone else"),
	("auth", "sign-in records kept by the sign-in library: passwords, passkeys, sessions, codes and keys"),
	("idp", "connected apps' grants and tokens"),
	("mcp", "personal access tokens"),
	("rpc", "the server's own job queue"),
	("live", "the server's own change feed"),
];

/// Up to [`PAGE`] rows of `spec` after `after`, by id, each as its id and
/// its JSON object. `scope` is the budget then the owner, or the person.
async fn section_page(
	state: &BackendState,
	spec: &Section,
	scope: &[Sql],
	after: Option<Uuid>,
) -> Result<Vec<(Uuid, Value)>, ()> {
	let (statement, _) = section_statement(spec, scope, after);
	let rows = state.db.fetch(statement).await.map_err(|_| ())?;
	rows.iter()
		.map(|row| {
			let id = uuid_of(row.first().ok_or(())?).ok_or(())?;
			let mut object = serde_json::Map::new();
			object.insert("id".into(), Value::String(id.to_string()));
			for ((column, kind), value) in spec.columns.iter().zip(row.iter().skip(1)) {
				object.insert(camel(column), json_of(*kind, value));
			}
			Ok((id, Value::Object(object)))
		})
		.collect()
}

/// The statement for one page, and the columns it reads.
pub(crate) fn section_statement(spec: &Section, scope: &[Sql], after: Option<Uuid>) -> (Statement, Vec<&'static str>) {
	let columns: Vec<&'static str> = spec.columns.iter().map(|(c, _)| *c).collect();
	let list = std::iter::once("\"id\"".to_owned())
		.chain(columns.iter().map(|c| format!("\"{c}\"")))
		.collect::<Vec<_>>()
		.join(", ");
	let (filter, mut args) = match spec.scope {
		Scope::Budget => ("\"entity_id\" = $1".to_owned(), vec![scope[0].clone()]),
		Scope::Owners => (
			"\"entity_id\" = $1 AND \"user_id\" = $2".to_owned(),
			vec![scope[0].clone(), scope[1].clone()],
		),
		Scope::BudgetChild { parent, via } => (
			format!("\"{via}\" IN (SELECT \"id\" FROM \"{parent}\" WHERE \"entity_id\" = $1)"),
			vec![scope[0].clone()],
		),
		Scope::BudgetChildMarked { parent, via, mark } => (
			format!(
				"\"{mark}\" IS NOT NULL AND \"{via}\" IN (SELECT \"id\" FROM \"{parent}\" WHERE \"entity_id\" = $1)"
			),
			vec![scope[0].clone()],
		),
		Scope::Person => ("\"user_id\" = $1".to_owned(), vec![scope[0].clone()]),
		Scope::PersonChild { parent, via } => (
			format!("\"{via}\" IN (SELECT \"id\" FROM \"{parent}\" WHERE \"user_id\" = $1)"),
			vec![scope[0].clone()],
		),
	};
	let mut sql = format!("SELECT {list} FROM \"{}\" WHERE {filter}", spec.table);
	if let Some(after) = after {
		args.push(Sql::Uuid(after));
		sql.push_str(&format!(" AND \"id\" > ${}", args.len()));
	}
	sql.push_str(&format!(" ORDER BY \"id\" LIMIT {PAGE}"));
	(Statement { sql, args }, columns)
}

fn camel(column: &str) -> String {
	let mut out = String::with_capacity(column.len());
	let mut upper = false;
	for c in column.chars() {
		if c == '_' {
			upper = true;
		} else if upper {
			out.extend(c.to_uppercase());
			upper = false;
		} else {
			out.push(c);
		}
	}
	out
}

/// A UUID however the database returned it.
fn uuid_of(value: &Sql) -> Option<Uuid> {
	match value {
		Sql::Uuid(id) => Some(*id),
		Sql::Bytes(bytes) => Uuid::from_slice(bytes).ok(),
		Sql::Text(text) => Uuid::parse_str(text).ok(),
		_ => None,
	}
}

/// One column's value as the document writes it, the same from SQLite and
/// PostgreSQL.
fn json_of(kind: Kind, value: &Sql) -> Value {
	match (kind, value) {
		(_, Sql::Null) => Value::Null,
		(Kind::Id, value) => uuid_of(value).map_or(Value::Null, |id| Value::String(id.to_string())),
		(Kind::Time, Sql::Timestamp(at)) => Value::String(iso(*at)),
		(Kind::Time, Sql::Text(text)) => DateTime::parse_from_rfc3339(text)
			.map(|at| Value::String(iso(at.with_timezone(&Utc))))
			.unwrap_or_else(|_| Value::String(text.clone())),
		(Kind::Bool, Sql::Bool(b)) => Value::Bool(*b),
		(Kind::Bool, Sql::Int(n)) => Value::Bool(*n != 0),
		(Kind::Int, Sql::Int(n)) => Value::from(*n),
		(Kind::Json, Sql::Json(document)) => document.clone(),
		(Kind::Json, Sql::Text(text)) => {
			serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.clone()))
		}
		(_, Sql::Text(text)) => Value::String(text.clone()),
		(_, Sql::Int(n)) => Value::from(*n),
		(_, Sql::Bool(b)) => Value::Bool(*b),
		(_, Sql::Timestamp(at)) => Value::String(iso(*at)),
		(_, Sql::Json(document)) => document.clone(),
		// Never listed: bytes and floats have no place in the document.
		_ => Value::Null,
	}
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
