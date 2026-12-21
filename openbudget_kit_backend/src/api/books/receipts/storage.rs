//! Private storage for receipt and document originals.
//!
//! Bytes live in `object_blob` beside their rows, so a keep, a compaction and
//! a delete change the row and its objects in one database transaction. A
//! client never names a path: every path is built from two server-made ids.
//!
//! A capability is a signed URL for one object, one method and a short
//! lifetime. An upload capability also binds the exact byte count, and the
//! upload is accepted only while its stage is pending and only once. A
//! download capability binds the media type and, for a PDF, the file name it
//! is saved under, so the response never takes either from stored bytes.

use axum::body::Bytes;
use axum::extract::Query;
use axum::extract::State;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use chrono::Duration;
use chrono::Utc;
use openbudget_db::Dialect;
use openbudget_db::Id;
use openbudget_db::NewObjectBlob;
use openbudget_db::ObjectBlob;
use openbudget_db::Read;
use openbudget_db::ReceiptAttachment;
use openbudget_db::Statement;
use openbudget_db::Tx;
use openbudget_db::Value;
use serde::Deserialize;
use uuid::Uuid;

use super::media;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;

const BLOB_PATH: &str = "/api/storage/v1/blob";
const UPLOAD_LIFETIME_MINUTES: i64 = 5;
const DOWNLOAD_LIFETIME_MINUTES: i64 = 2;

/// Where a stage's uploaded bytes live: `receipts/{entity}/{receipt}`.
pub(crate) fn upload_path(row: &ReceiptAttachment) -> String {
	format!("receipts/{}/{}", row.entity_id, row.id)
}

/// The compact photo kept in place of a large upload. One stable path per
/// receipt, so a retry replaces its own object instead of adding another.
pub(crate) fn compact_path(row: &ReceiptAttachment, extension: &str) -> String {
	format!("{}.{extension}", upload_path(row))
}

/// The object a row reads from.
pub(crate) fn stored_path(row: &ReceiptAttachment) -> String {
	row.storage_path.clone().unwrap_or_else(|| upload_path(row))
}

/// Every object a receipt may have left: its stored object, its upload and
/// any compact candidate (including the earlier server's WebP).
pub(crate) fn every_path(row: &ReceiptAttachment) -> Vec<String> {
	let mut paths = vec![
		stored_path(row),
		upload_path(row),
		compact_path(row, media::Compact::EXTENSION),
		compact_path(row, "webp"),
	];
	paths.sort();
	paths.dedup();
	paths
}

pub(crate) async fn blob(db: &impl Read, path: &str) -> Result<Option<ObjectBlob>, ApiError> {
	Ok(ObjectBlob::query()
		.filter(|b| b.storage_path.eq(path.to_owned()))
		.first(db)
		.await?)
}

/// Writes `bytes` at `path`, replacing whatever an abandoned attempt left.
pub(crate) async fn put(tx: &Tx, path: &str, mime: &str, bytes: &[u8]) -> Result<(), ApiError> {
	remove(tx, &[path.to_owned()]).await?;
	NewObjectBlob {
		storage_path: path.to_owned(),
		content_type: mime.to_owned(),
		sha256: BackendState::sha256_hex(bytes),
		bytes: bytes.to_vec(),
		expires_at: None,
	}
	.insert(tx)
	.await?;
	Ok(())
}

pub(crate) async fn remove(tx: &Tx, paths: &[String]) -> Result<(), ApiError> {
	if paths.is_empty() {
		return Ok(());
	}
	ObjectBlob::query()
		.filter(|b| b.storage_path.in_list(paths.to_vec()))
		.delete(tx)
		.await?;
	Ok(())
}

fn encode(s: &str) -> String {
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

/// The signed fields of one capability, in a fixed order.
fn payload(method: &str, path: &str, exp: i64, bound: &[&str]) -> String {
	let mut payload = format!("{method}|{path}|{exp}");
	for value in bound {
		payload.push('|');
		payload.push_str(value);
	}
	payload
}

/// The upload description for one stage: a URL that accepts exactly
/// `size` bytes for `path`, for five minutes.
pub(crate) fn upload_description(state: &BackendState, path: &str, size: i64) -> String {
	let exp = (Utc::now() + Duration::minutes(UPLOAD_LIFETIME_MINUTES)).timestamp();
	let size = size.to_string();
	let sig = state.sign_capability(&payload("upload", path, exp, &[&size]));
	let url = format!(
		"{}{BLOB_PATH}?method=upload&storage=private&path={}&exp={exp}&size={size}&sig={sig}",
		state.public_origin,
		encode(path),
	);
	serde_json::json!({ "url": url, "type": "binary", "method": "POST" }).to_string()
}

/// A two-minute private download. Images open inline; a PDF downloads under
/// its file name for the system document viewer.
pub(crate) fn download_url(state: &BackendState, row: &ReceiptAttachment) -> String {
	let exp = (Utc::now() + Duration::minutes(DOWNLOAD_LIFETIME_MINUTES)).timestamp();
	let path = stored_path(row);
	let name = if row.mime_type == "application/pdf" {
		row.file_name.as_str()
	} else {
		""
	};
	let sig = state.sign_capability(&payload(
		"temporaryFile",
		&path,
		exp,
		&[&row.mime_type, name],
	));
	format!(
		"{}{BLOB_PATH}?method=temporaryFile&storage=private&path={}&exp={exp}&type={}&name={}&sig={sig}",
		state.public_origin,
		encode(&path),
		encode(&row.mime_type),
		encode(name),
	)
}

#[derive(Deserialize)]
pub struct BlobQuery {
	pub method: String,
	pub storage: String,
	pub path: String,
	pub exp: i64,
	pub sig: String,
	#[serde(default)]
	pub size: Option<String>,
	#[serde(default, rename = "type")]
	pub media_type: Option<String>,
	#[serde(default)]
	pub name: Option<String>,
}

fn verify(state: &BackendState, q: &BlobQuery, method: &str, bound: &[&str]) -> Result<(), ApiError> {
	if q.storage != "private" || q.method != method {
		return Err(ApiError::forbidden("Invalid storage capability."));
	}
	if Utc::now().timestamp() > q.exp {
		return Err(ApiError::forbidden("Storage capability expired."));
	}
	if !state.verify_capability(&payload(method, &q.path, q.exp, bound), &q.sig) {
		return Err(ApiError::forbidden("Invalid storage signature."));
	}
	Ok(())
}

/// The stage an upload path names, when it is still pending.
async fn pending_stage(db: &impl Read, path: &str) -> Result<ReceiptAttachment, ApiError> {
	let gone = || ApiError::not_found("Receipt not found.");
	let mut parts = path.split('/');
	let (Some("receipts"), Some(entity), Some(receipt), None) =
		(parts.next(), parts.next(), parts.next(), parts.next())
	else {
		return Err(gone());
	};
	let entity = Uuid::parse_str(entity).map_err(|_| gone())?;
	let receipt = Uuid::parse_str(receipt).map_err(|_| gone())?;
	let row = ReceiptAttachment::query()
		.filter(|r| r.id.eq(Id::from_uuid(receipt)) & r.entity_id.eq(Id::from_uuid(entity)))
		.first(db)
		.await?
		.ok_or_else(gone)?;
	if upload_path(&row) != path || row.expires_at.is_none_or(|at| at <= Utc::now()) {
		return Err(gone());
	}
	Ok(row)
}

/// Holds the budget's row as every book write does (`FOR NO KEY UPDATE` on
/// PostgreSQL; SQLite runs one writer at a time).
async fn lock_budget(tx: &Tx, budget: Id<openbudget_db::Entity>) -> Result<(), ApiError> {
	if tx.dialect() != Dialect::Postgres {
		return Ok(());
	}
	tx.fetch(Statement {
		sql: r#"SELECT "id" FROM "entity" WHERE "id" = $1 FOR NO KEY UPDATE"#.into(),
		args: vec![Value::Uuid(budget.uuid())],
	})
	.await?;
	Ok(())
}

/// `POST /api/storage/v1/blob`: one upload of one pending stage, exactly
/// the size it was begun with, never over an existing object.
pub async fn handle_blob_upload(
	State(state): State<BackendState>,
	Query(q): Query<BlobQuery>,
	body: Bytes,
) -> Result<Response, ApiError> {
	let size = q.size.clone().unwrap_or_default();
	verify(&state, &q, "upload", &[&size])?;
	let expected: usize = size
		.parse()
		.map_err(|_| ApiError::forbidden("Invalid storage capability."))?;
	if body.is_empty() || body.len() > media::MAX_RECEIPT_BYTES || body.len() != expected {
		return Err(ApiError::validation(
			"The upload does not match the size it was begun with.",
		));
	}
	let row = pending_stage(&state.db, &q.path).await?;
	if usize::try_from(row.size_bytes).ok() != Some(body.len()) {
		return Err(ApiError::validation(
			"The upload does not match the size it was begun with.",
		));
	}
	let already = || ApiError {
		status: StatusCode::CONFLICT,
		..ApiError::validation("This receipt was already uploaded.")
	};
	if blob(&state.db, &q.path).await?.is_some() {
		return Err(already());
	}
	let inserted = state
		.db
		.transaction(async |tx| {
			// Deleting the budget holds its row until its files are gone, so
			// this upload either lands first and is deleted with them, or
			// finds its stage gone and stores nothing.
			lock_budget(tx, row.entity_id).await?;
			pending_stage(tx, &q.path).await?;
			// The unique storage path decides between two uploads that race
			// here.
			NewObjectBlob {
				storage_path: q.path.clone(),
				content_type: row.mime_type.clone(),
				sha256: BackendState::sha256_hex(&body),
				bytes: body.to_vec(),
				// The stage row, not the object, carries the expiry; cleanup
				// on the next upload removes an abandoned stage and its object
				// together.
				expires_at: None,
			}
			.insert(tx)
			.await?;
			Ok::<_, ApiError>(())
		})
		.await;
	if let Err(error) = inserted {
		if blob(&state.db, &q.path).await?.is_some() {
			return Err(already());
		}
		return Err(error);
	}
	Ok(StatusCode::OK.into_response())
}

/// `GET /api/storage/v1/blob`: the signed object with the signed media type
/// and disposition.
pub async fn handle_blob_download(
	State(state): State<BackendState>,
	Query(q): Query<BlobQuery>,
) -> Result<Response, ApiError> {
	let media_type = q.media_type.clone().unwrap_or_default();
	let name = q.name.clone().unwrap_or_default();
	verify(&state, &q, "temporaryFile", &[&media_type, &name])?;
	let blob = blob(&state.db, &q.path)
		.await?
		.ok_or_else(|| ApiError::not_found("Blob not found."))?;
	let content_type = HeaderValue::from_str(&media_type)
		.unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
	let mut response = (
		StatusCode::OK,
		[
			(header::CONTENT_TYPE, content_type),
			(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store")),
			(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
		],
		blob.bytes,
	)
		.into_response();
	if !name.is_empty()
		&& let Ok(value) = HeaderValue::from_str(&format!(
			"attachment; filename*=UTF-8''{}",
			encode(&name)
		)) {
		response
			.headers_mut()
			.insert(header::CONTENT_DISPOSITION, value);
	}
	Ok(response)
}
