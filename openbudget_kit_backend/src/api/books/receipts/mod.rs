//! Receipts and kept documents: private originals staged by a client, kept
//! in a budget's Documents, or attached to one journal of its books.
//!
//! A stage is a row with an expiry and an upload capability for exactly its
//! bytes. Keeping or attaching checks the stored bytes against their declared
//! size and framing, may replace a large photo with a compact one, and clears
//! the expiry, all in one transaction that holds the budget's write lock.
//! Every budget keeps documents; only a budget with books can attach a
//! receipt to a journal.

pub(super) mod extract;
pub(super) mod media;
pub(super) mod ocr;
pub(super) mod storage;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use openbudget_db::Read;
use openbudget_db::Tx;
pub use storage::handle_blob_download;
pub use storage::handle_blob_upload;
pub use ocr::announce as announce_receipt_reading;

use super::*;

const MAX_PENDING: u64 = 8;
const MAX_PER_JOURNAL: u64 = 25;
const INBOX_PAGE: u64 = 50;
const MAX_TEXT_LENGTH: usize = 16_000;
/// The most pages one scan may keep. The reader reads at most 20 pages, and
/// a 12 MB file holds about 40 phone-camera pages.
pub(crate) const MAX_SCAN_PAGES: i64 = 40;
/// How long a stage waits for review before its next cleanup may remove it.
const REVIEW_LIFETIME_HOURS: i64 = 2;
/// A stage whose capability may still be writing is kept this long past its
/// creation, twice the upload capability's lifetime.
const CLEANUP_GRACE_MINUTES: i64 = 10;

/// Dispatches `receipt/*` and `document/*`.
pub async fn handle_receipt_or_document(
	state: &BackendState,
	endpoint: &str,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;
	let value = if endpoint == "receipt" {
		Box::pin(dispatch(state, user, method, &args)).await?
	} else {
		Box::pin(super::documents::dispatch(state, user, method, &args)).await?
	};
	Ok(encode_response(fmt, &value))
}

pub(super) async fn dispatch(state: &BackendState, user: User, m: &str, v: &Value) -> Outcome<Value> {
	match m {
		"beginUpload" => begin(state, user, v, false).await,
		"beginInboxUpload" => begin(state, user, v, true).await,
		"keepInInbox" => keep(state, user, v).await,
		"listInbox" => list_inbox(state, user, v).await,
		"getInboxDownload" => {
			let eid = id(v, "entityId")?;
			read_entity(state, user, eid, RoleLevel::Viewer, false).await?;
			let row = kept(&state.db, eid, id(v, "receiptId")?).await?;
			download(state, &row).await
		}
		"discardInboxUpload" => discard(state, user, v, true).await,
		"discard" => discard(state, user, v, false).await,
		"extract" => Box::pin(extract(state, user, v)).await,
		"saveDraft" => Box::pin(save_draft(state, user, v)).await,
		"attach" => attach(state, user, v).await,
		"listForJournal" => {
			let eid = id(v, "entityId")?;
			let jid: Id<Journal> = id(v, "journalId")?;
			read_entity(state, user, eid, RoleLevel::Viewer, true).await?;
			journal_of(&state.db, eid, jid).await?;
			let rows = ReceiptAttachment::query()
				.filter(|r| r.entity_id.eq(eid) & r.journal_id.eq(Some(jid)))
				.order_by(|r| r.created_at.asc())
				.order_by(|r| r.id.asc())
				.limit(MAX_PER_JOURNAL)
				.all(&state.db)
				.await?;
			Ok(json!(rows.iter().map(summary).collect::<Vec<_>>()))
		}
		"getDownload" => {
			let eid = id(v, "entityId")?;
			read_entity(state, user, eid, RoleLevel::Viewer, true).await?;
			let row = receipt(&state.db, eid, id(v, "receiptId")?, false).await?;
			if row.journal_id.is_none() {
				return Err(Error::not_found("Receipt not found."));
			}
			download(state, &row).await
		}
		_ => Err(Error::not_found(format!("Unknown receipt method: {m}"))),
	}
}

fn has_books(e: &Entity) -> Outcome<()> {
	if e.accounting_mode != "ledger" {
		return Err(Error::validation("This entity does not have books."));
	}
	Ok(())
}

/// A read: the caller's role, and books when the call is about books.
pub(super) async fn read_entity(
	state: &BackendState,
	user: User,
	eid: Id<Entity>,
	role: RoleLevel,
	books: bool,
) -> Outcome<Entity> {
	let (e, _) = state.require_entity(user, eid, role).await?;
	if books {
		has_books(&e)?;
	}
	Ok(e)
}

/// A write: the budget's write lock, the caller's role checked again under
/// it, books when needed, and no writes to an archived budget.
pub(super) async fn write_entity(
	state: &BackendState,
	user: User,
	eid: Id<Entity>,
	role: RoleLevel,
	books: bool,
) -> Outcome<(Tx, Entity)> {
	// `Bank` leaves the archive check to this module's own message.
	let (tx, e) = write(state, user, eid, role, Operation::Bank).await?;
	if books {
		has_books(&e)?;
	}
	if e.archived_at.is_some() {
		return Err(Error::validation("This entity is archived."));
	}
	Ok((tx, e))
}

/// A receipt of `eid`, staged for the inbox (`inbox`) or for the books.
/// A missing row, a row of another budget and a row of the other kind all
/// answer the same.
pub(super) async fn receipt(
	db: &impl Read,
	eid: Id<Entity>,
	rid: Id<ReceiptAttachment>,
	inbox: bool,
) -> Outcome<ReceiptAttachment> {
	ReceiptAttachment::query()
		.filter(|r| r.id.eq(rid) & r.entity_id.eq(eid) & r.inbox_upload.eq(inbox))
		.first(db)
		.await?
		.ok_or_else(|| Error::not_found("Receipt not found."))
}

/// A document kept in the Documents of `eid`.
pub(super) async fn kept(
	db: &impl Read,
	eid: Id<Entity>,
	rid: Id<ReceiptAttachment>,
) -> Outcome<ReceiptAttachment> {
	let row = receipt(db, eid, rid, true).await?;
	if row.inbox_kept_at.is_none() {
		return Err(Error::not_found("Receipt not found."));
	}
	Ok(row)
}

async fn journal_of(db: &impl Read, eid: Id<Entity>, jid: Id<Journal>) -> Outcome<Journal> {
	Journal::query()
		.filter(|j| j.id.eq(jid) & j.entity_id.eq(eid))
		.first(db)
		.await?
		.ok_or_else(|| Error::not_found("Journal not found."))
}

fn require_pending(row: &ReceiptAttachment) -> Outcome<()> {
	if row.expires_at.is_none_or(|at| at <= Utc::now()) {
		return Err(Error::validation(
			"This receipt was already saved or expired.",
		));
	}
	Ok(())
}

/// The stored bytes, checked against the size the stage was begun with and
/// against the framing of its declared type.
pub(super) async fn validated_bytes(db: &impl Read, row: &ReceiptAttachment) -> Outcome<Vec<u8>> {
	let blob = storage::blob(db, &storage::stored_path(row))
		.await?
		.ok_or_else(|| Error::validation("Upload the receipt before continuing."))?;
	if i64::try_from(blob.bytes.len()).ok() != Some(row.size_bytes)
		|| !media::is_receipt_media(&blob.bytes, &row.mime_type)
	{
		return Err(Error::validation(
			"This file is not a supported JPEG, PNG or PDF.",
		));
	}
	Ok(blob.bytes)
}

/// A file name of 1 to 150 characters with no path separator or control
/// character.
fn file_name(v: &Value) -> Outcome<String> {
	let name = v["fileName"].as_str().unwrap_or_default().trim();
	if name.is_empty()
		|| extract::utf16_len(name) > 150
		|| name
			.chars()
			.any(|c| matches!(c, '/' | '\\' | '\u{0}'..='\u{1f}' | '\u{7f}'))
	{
		return Err(Error::validation(
			"Use a file name with 1 to 150 characters.",
		));
	}
	Ok(name.to_owned())
}

/// A trimmed document title, or `None` to show the file name.
pub(super) fn document_title(v: &Value) -> Outcome<Option<String>> {
	let Some(title) = v.as_str().map(str::trim).filter(|t| !t.is_empty()) else {
		return Ok(None);
	};
	if extract::utf16_len(title) > 150
		|| title
			.chars()
			.any(|c| matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}'))
	{
		return Err(Error::validation("Use a title with 1 to 150 characters."));
	}
	Ok(Some(title.to_owned()))
}

async fn begin(state: &BackendState, user: User, v: &Value, inbox: bool) -> Outcome<Value> {
	let eid = id(v, "entityId")?;
	let role = if inbox {
		RoleLevel::Editor
	} else {
		RoleLevel::Books
	};
	let (tx, _) = write_entity(state, user, eid, role, !inbox).await?;
	let name = file_name(v)?;
	let mime = v["mimeType"].as_str().unwrap_or_default();
	if !media::STAGED_TYPES.contains(&mime) {
		return Err(Error::validation("Choose a JPEG, PNG or PDF."));
	}
	let size = v["sizeBytes"].as_i64().unwrap_or(0);
	if size < 1 || size > media::MAX_RECEIPT_BYTES as i64 {
		return Err(Error::validation("Choose a receipt up to 12 MB."));
	}

	let now = stamp();
	let expired = ReceiptAttachment::query()
		.filter(|r| r.entity_id.eq(eid) & r.expires_at.lt(Some(now)))
		.all(&tx)
		.await?;
	for row in expired {
		// Wait beyond the capability lifetime in case a transfer started
		// near expiry.
		if now - row.created_at < Duration::minutes(CLEANUP_GRACE_MINUTES) {
			continue;
		}
		storage::remove(&tx, &storage::every_path(&row)).await?;
		row.destroy(&tx).await?;
	}
	let pending = ReceiptAttachment::query()
		.filter(|r| r.entity_id.eq(eid) & r.expires_at.gt(Some(now)))
		.count(&tx)
		.await?;
	if pending >= MAX_PENDING {
		return Err(Error::validation(
			"Finish or discard a pending receipt before choosing another.",
		));
	}

	let row = NewReceiptAttachment {
		entity_id: eid,
		journal_id: None,
		file_name: name,
		mime_type: mime.to_owned(),
		size_bytes: size,
		expires_at: Some(now + Duration::hours(REVIEW_LIFETIME_HOURS)),
		inbox_upload: inbox,
		inbox_kept_at: None,
		digest: None,
		storage_path: None,
		optimized: false,
		original_size_bytes: None,
		review: None,
		title: None,
		page_count: None,
		read_date: None,
		read: false,
	}
	.insert(&tx)
	.await?;
	tx.commit().await?;
	Ok(json!({
		"receiptId": row.id.to_string(),
		"uploadDescription": storage::upload_description(state, &storage::upload_path(&row), size),
	}))
}

async fn keep(state: &BackendState, user: User, v: &Value) -> Outcome<Value> {
	let eid = id(v, "entityId")?;
	let rid = id(v, "receiptId")?;
	let title = document_title(&v["title"])?;
	let pages = if v["pageCount"].is_null() {
		None
	} else {
		Some(
			v["pageCount"]
				.as_i64()
				.filter(|n| (1..=MAX_SCAN_PAGES).contains(n))
				.ok_or_else(|| {
					Error::validation(format!("A scan can have 1 to {MAX_SCAN_PAGES} pages."))
				})?,
		)
	};
	let (tx, _) = write_entity(state, user, eid, RoleLevel::Editor, false).await?;
	let row = receipt(&tx, eid, rid, true).await?;
	if row.inbox_kept_at.is_some() {
		// A retry: the same receipt, unchanged.
		let counts = super::documents::link_counts(&tx, eid, &[row.id]).await?;
		tx.commit().await?;
		return Ok(inbox_summary(&row, &counts));
	}
	require_pending(&row)?;
	if pages.is_some() && row.mime_type != "application/pdf" {
		return Err(Error::validation("Only a PDF scan has pages."));
	}
	let bytes = validated_bytes(&tx, &row).await?;
	let mut row = row;
	row.title = title;
	row.page_count = pages.map(|n| n as i32);
	let row = store_durable(
		&tx,
		row,
		&bytes,
		Durable {
			journal_id: None,
			review: None,
			inbox_kept_at: Some(stamp()),
		},
	)
	.await?;
	tx.commit().await?;
	Ok(inbox_summary(&row, &HashMap::new()))
}

async fn list_inbox(state: &BackendState, user: User, v: &Value) -> Outcome<Value> {
	let eid = id(v, "entityId")?;
	read_entity(state, user, eid, RoleLevel::Viewer, false).await?;
	let before = match optional::<ReceiptAttachment>(v, "beforeReceiptId")? {
		Some(key) => Some(kept(&state.db, eid, key).await?),
		None => None,
	};
	let mut query = ReceiptAttachment::query().filter(|r| {
		r.entity_id.eq(eid) & r.inbox_upload.eq(true) & r.inbox_kept_at.is_not_null()
	});
	if let Some(before) = &before {
		let (at, key) = (before.inbox_kept_at, before.id);
		query = query.filter(|r| r.inbox_kept_at.lt(at) | (r.inbox_kept_at.eq(at) & r.id.lt(key)));
	}
	let rows = query
		.order_by(|r| r.inbox_kept_at.desc())
		.order_by(|r| r.id.desc())
		.limit(INBOX_PAGE)
		.all(&state.db)
		.await?;
	summaries(&state.db, eid, &rows).await
}

/// `rows` as Documents shows them, each with how many things it is attached
/// to.
pub(super) async fn summaries(
	db: &impl Read,
	eid: Id<Entity>,
	rows: &[ReceiptAttachment],
) -> Outcome<Value> {
	let ids: Vec<_> = rows.iter().map(|r| r.id).collect();
	let counts = super::documents::link_counts(db, eid, &ids).await?;
	Ok(json!(
		rows.iter()
			.map(|r| inbox_summary(r, &counts))
			.collect::<Vec<_>>()
	))
}

async fn download(state: &BackendState, row: &ReceiptAttachment) -> Outcome<Value> {
	if storage::blob(&state.db, &storage::stored_path(row))
		.await?
		.is_none()
	{
		return Err(Error::not_found("Receipt not found."));
	}
	Ok(json!(storage::download_url(state, row)))
}

async fn discard(state: &BackendState, user: User, v: &Value, inbox: bool) -> Outcome<Value> {
	let eid = id(v, "entityId")?;
	let rid = id(v, "receiptId")?;
	let role = if inbox {
		RoleLevel::Editor
	} else {
		RoleLevel::Books
	};
	let (tx, _) = write_entity(state, user, eid, role, !inbox).await?;
	let mut row = receipt(&tx, eid, rid, inbox).await?;
	// Kept and attached originals are unaffected.
	if row.expires_at.is_some() {
		// A cancelled stage is never linkable again. Its row stays as a
		// tombstone until a later cleanup, so a capability used just before
		// expiry cannot leave an object nobody owns.
		storage::remove(&tx, &storage::every_path(&row)).await?;
		row.expires_at = Some(stamp());
		row.save(&tx).await?;
	}
	tx.commit().await?;
	Ok(Value::Null)
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct Review {
	pub supplier: Option<String>,
	pub currency_code: Option<String>,
	pub net_minor: Option<i64>,
	pub tax_minor: Option<i64>,
	pub total_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub lines: Option<Vec<String>>,
}

impl Review {
	fn parse(v: &Value) -> Outcome<Self> {
		let bad = || Error::validation("Check the receipt details and amounts.");
		if !v.is_object() {
			return Err(bad());
		}
		let text = |k: &str| match &v[k] {
			Value::Null => Ok(None),
			Value::String(s) => Ok(Some(s.clone())),
			_ => Err(bad()),
		};
		let minor = |k: &str| match &v[k] {
			Value::Null => Ok(None),
			n => n.as_i64().map(Some).ok_or_else(bad),
		};
		let lines = match &v["lines"] {
			Value::Null => None,
			Value::Array(items) => Some(
				items
					.iter()
					.map(|l| l.as_str().map(str::to_owned).ok_or_else(bad))
					.collect::<Outcome<Vec<_>>>()?,
			),
			_ => return Err(bad()),
		};
		Ok(Self {
			supplier: text("supplier")?,
			currency_code: text("currencyCode")?,
			net_minor: minor("netMinor")?,
			tax_minor: minor("taxMinor")?,
			total_minor: minor("totalMinor")?,
			lines,
		})
	}

	/// The reviewed total, currency and the two lines that pay it, then the
	/// details' own bounds.
	fn require(&self, lines: &Value) -> Outcome<()> {
		let confirm = || {
			Error::validation("Confirm the paid total, currency, account and category.")
		};
		let (Some(total), Some(currency)) = (self.total_minor, self.currency_code.as_deref())
		else {
			return Err(confirm());
		};
		let lines = lines.as_array().ok_or_else(confirm)?;
		let sum = |k: &str| {
			lines.iter().try_fold(0i64, |sum, line| {
				let n = if line[k].is_null() {
					0
				} else {
					line[k].as_i64()?
				};
				sum.checked_add(n)
			})
		};
		if total <= 0
			|| lines.len() != 2
			|| lines.iter().any(|line| line["currencyCode"].as_str() != Some(currency))
			|| sum("debitMinor") != Some(total)
			|| sum("creditMinor") != Some(total)
		{
			return Err(confirm());
		}
		let (net, tax) = (self.net_minor.unwrap_or(0), self.tax_minor.unwrap_or(0));
		if self.supplier.as_deref().map_or(0, extract::utf16_len) > 200
			|| self.lines.as_ref().map_or(0, Vec::len) > 50
			|| self
				.lines
				.iter()
				.flatten()
				.any(|line| extract::utf16_len(line) > 240)
			|| net < 0
			|| tax < 0
			|| net > total
			|| tax > total
		{
			return Err(Error::validation("Check the receipt details and amounts."));
		}
		if let (Some(net), Some(tax)) = (self.net_minor, self.tax_minor)
			&& net != total - tax
		{
			return Err(Error::validation(
				"The net amount and tax must add up to the total.",
			));
		}
		Ok(())
	}
}

async fn extract(state: &BackendState, user: User, v: &Value) -> Outcome<Value> {
	let eid = id(v, "entityId")?;
	let e = read_entity(state, user, eid, RoleLevel::Books, true).await?;
	let row = receipt(&state.db, eid, id(v, "receiptId")?, false).await?;
	require_pending(&row)?;
	let empty = |message: &str| {
		json!({
			"details": Review::default(),
			"date": null,
			"rawText": null,
			"message": message,
		})
	};
	let Some(_slot) = extract::Slot::take(&extract::ACTIVE_EXTRACTIONS) else {
		return Ok(empty(
			"Receipt reading is busy. Try again or enter the details yourself.",
		));
	};
	let bytes = validated_bytes(&state.db, &row).await?;
	match extract::extract_receipt(bytes, &row.mime_type, &e.base_currency_code).await {
		Ok(read) => {
			Ok(json!({
				"details": Review {
					supplier: read.supplier.map(|s| extract::clip(&s, 200)),
					currency_code: read.currency_code,
					net_minor: read.net_minor,
					tax_minor: read.tax_minor,
					total_minor: read.total_minor,
					lines: Some(read.lines.iter().take(50).map(|l| extract::clip(l, 240)).collect()),
				},
				"date": read.date,
				"rawText": extract::clip(&read.raw_text, MAX_TEXT_LENGTH),
				"message": null,
			}))
		}
		Err(_) => {
			Ok(empty(
				"We could not read this receipt. You can enter the details yourself.",
			))
		}
	}
}

async fn save_draft(state: &BackendState, user: User, v: &Value) -> Outcome<Value> {
	let eid = id(v, "entityId")?;
	let rid = id(v, "receiptId")?;
	date(v, "date")?;
	let review = Review::parse(&v["review"])?;
	let (tx, e) = write_entity(state, user, eid, RoleLevel::Books, true).await?;
	let row = receipt(&tx, eid, rid, false).await?;
	if let Some(existing) = row.journal_id {
		// A retry returns the journal the first save made; a receipt merely
		// attached to a journal has no reviewed draft to return.
		let journal = journal_of(&tx, eid, existing).await?;
		if row.review.is_none() {
			return Err(Error::validation(
				"This receipt is already attached to a journal.",
			));
		}
		tx.commit().await?;
		return Ok(json!(journal_json(&journal)));
	}
	require_pending(&row)?;
	review.require(&v["lines"])?;
	let bytes = validated_bytes(&tx, &row).await?;
	let draft = json!({
		"date": v["date"],
		"lines": v["lines"],
		"narration": review.supplier,
		"source": "manual",
	});
	// The books module is the only writer of journals.
	let journal = Box::pin(journal::change(&tx, &e, user, "saveDraftJournal", &draft, None)).await?;
	let jid: Id<Journal> = id(&journal, "id")?;
	store_durable(
		&tx,
		row,
		&bytes,
		Durable {
			journal_id: Some(jid),
			review: Some(Json(json!(review))),
			inbox_kept_at: None,
		},
	)
	.await?;
	tx.commit().await?;
	Ok(journal)
}

async fn attach(state: &BackendState, user: User, v: &Value) -> Outcome<Value> {
	let eid = id(v, "entityId")?;
	let rid = id(v, "receiptId")?;
	let jid: Id<Journal> = id(v, "journalId")?;
	let (tx, _) = write_entity(state, user, eid, RoleLevel::Books, true).await?;
	let row = receipt(&tx, eid, rid, false).await?;
	journal_of(&tx, eid, jid).await?;
	if row.journal_id == Some(jid) {
		tx.commit().await?;
		return Ok(summary(&row));
	}
	require_pending(&row)?;
	let attached = ReceiptAttachment::query()
		.filter(|r| r.journal_id.eq(Some(jid)))
		.count(&tx)
		.await?;
	if attached >= MAX_PER_JOURNAL {
		return Err(Error::validation(
			"This journal has reached its receipt limit.",
		));
	}
	let bytes = validated_bytes(&tx, &row).await?;
	let row = store_durable(
		&tx,
		row,
		&bytes,
		Durable {
			journal_id: Some(jid),
			review: None,
			inbox_kept_at: None,
		},
	)
	.await?;
	tx.commit().await?;
	Ok(summary(&row))
}

/// What a stage becomes when it is kept or attached.
struct Durable {
	journal_id: Option<Id<Journal>>,
	review: Option<Json<Value>>,
	inbox_kept_at: Option<Day>,
}

/// How long one photo may take to prepare, including the wait for a turn.
#[cfg(not(test))]
const PREPARE_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);
/// Unoptimised test builds decode and encode photos many times slower.
#[cfg(test)]
const PREPARE_LIMIT: std::time::Duration = std::time::Duration::from_secs(600);

/// Bounds the photos decoded at once; each may hold a few hundred MB.
static COMPACTING: std::sync::LazyLock<tokio::sync::Semaphore> =
	std::sync::LazyLock::new(|| tokio::sync::Semaphore::new(2));

/// Stores the bytes that will live beside a journal or in Documents.
///
/// A large photo is written to its own compact object and the row is pointed
/// at it; the upload is removed in the same transaction. A failure anywhere
/// rolls all of it back and leaves the stage exactly as it arrived, so the
/// same call can be retried. A small photo or any PDF keeps its upload.
async fn store_durable(
	tx: &Tx,
	mut row: ReceiptAttachment,
	bytes: &[u8],
	durable: Durable,
) -> Outcome<ReceiptAttachment> {
	let optimized = if matches!(row.mime_type.as_str(), "image/jpeg" | "image/png") {
		let timed_out = || Error::validation("Preparing the receipt photo timed out. Try a smaller photo.");
		let _permit = tokio::time::timeout(PREPARE_LIMIT, COMPACTING.acquire())
			.await
			.map_err(|_| timed_out())?
			.map_err(|_| Error::internal("Photo preparation is unavailable."))?;
		let (owned, mime) = (bytes.to_vec(), row.mime_type.clone());
		let work = tokio::task::spawn_blocking(move || media::optimize(&owned, &mime));
		tokio::time::timeout(PREPARE_LIMIT, work)
			.await
			.map_err(|_| timed_out())?
			.map_err(|_| Error::internal("Photo preparation failed."))?
			.map_err(|problem| Error::validation(problem.0))?
	} else {
		None
	};

	let source = storage::stored_path(&row);
	if let Some(compact) = &optimized {
		let path = storage::compact_path(&row, media::Compact::EXTENSION);
		storage::put(tx, &path, media::Compact::MIME, &compact.bytes).await?;
		fault("afterDurableWrite")?;
		row.file_name = media::with_extension(&row.file_name, media::Compact::EXTENSION);
		row.mime_type = media::Compact::MIME.into();
		row.size_bytes = compact.bytes.len() as i64;
		row.storage_path = Some(path);
		row.original_size_bytes = Some(bytes.len() as i64);
		row.digest = Some(BackendState::sha256_hex(&compact.bytes));
	} else {
		row.original_size_bytes = None;
		row.digest = Some(BackendState::sha256_hex(bytes));
	}
	row.optimized = optimized.is_some();
	row.journal_id = durable.journal_id;
	row.review = durable.review;
	row.inbox_kept_at = durable.inbox_kept_at;
	row.expires_at = None;
	row.save(tx).await?;
	if optimized.is_some() {
		fault("beforeSourceDelete")?;
		storage::remove(tx, &[source]).await?;
	}
	Ok(row)
}

/// Fails at a named point in tests, standing in for a process stop or a
/// storage failure at the one place the earlier server could not undo.
#[cfg(not(test))]
fn fault(_: &str) -> Outcome<()> {
	Ok(())
}

#[cfg(test)]
fn fault(point: &str) -> Outcome<()> {
	tests::faults::hit(point)
}

pub(super) fn summary(r: &ReceiptAttachment) -> Value {
	json!({
		"id": r.id.to_string(),
		"fileName": r.file_name,
		"mimeType": r.mime_type,
		"sizeBytes": r.size_bytes,
		"optimized": r.optimized,
		"originalSizeBytes": r.original_size_bytes,
		"review": r.review.as_ref().map(|j| &j.0),
	})
}

pub(super) fn inbox_summary(
	r: &ReceiptAttachment,
	counts: &HashMap<Id<ReceiptAttachment>, usize>,
) -> Value {
	json!({
		"id": r.id.to_string(),
		"fileName": r.file_name,
		"mimeType": r.mime_type,
		"sizeBytes": r.size_bytes,
		"keptAt": r.inbox_kept_at.map(|t| t.to_rfc3339()),
		"optimized": r.optimized,
		"originalSizeBytes": r.original_size_bytes,
		"title": r.title,
		"pageCount": r.page_count,
		"linkCount": counts.get(&r.id).copied().unwrap_or(0),
	})
}
