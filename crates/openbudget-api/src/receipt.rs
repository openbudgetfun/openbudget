//! Receipt metadata goes through authenticated RPC. Originals use the private
//! storage capability issued for that one receipt and never enter JSON.

use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Error;
use crate::ledger::Journal;
use crate::ledger::JournalLineInput;

pub const MAX_RECEIPT_BYTES: usize = 12 * 1024 * 1024;
pub const INBOX_PAGE_SIZE: usize = 50;
/// Enough of a refused upload's reply to read its error code.
const MAX_UPLOAD_ERROR_BYTES: usize = 4096;

/// What a storage capability's reply means. A refusal is a server error
/// with its status, so a caller can tell a capability that expired or was
/// refused (403), a stage that already holds its bytes (409) and a size
/// that does not match (400) from a network failure.
///
/// A 401 stays a transport failure: the capability's authorization is
/// independent of the login token, so it must not start Session's token
/// refresh and replay.
fn upload_outcome(status: u16, body: &[u8]) -> Result<(), Error> {
	match status {
		200 | 204 => Ok(()),
		401 => Err(Error::Transport),
		_ => Err(Error::Server {
			status,
			exception: crate::parse_server_exception("receipt", None, body),
		}),
	}
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptReview {
	pub supplier: Option<String>,
	pub currency_code: Option<String>,
	pub net_minor: Option<i64>,
	pub tax_minor: Option<i64>,
	pub total_minor: Option<i64>,
	pub lines: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptSuggestions {
	pub details: ReceiptReview,
	pub date: Option<String>,
	pub raw_text: Option<String>,
	pub message: Option<String>,
}

/// The note the server sends instead of suggestions when both of its
/// reading slots are taken. Matched whole, so other notes are never shown.
const READER_BUSY: &str = "Receipt reading is busy. Try again or enter the details yourself.";

impl ReceiptSuggestions {
	/// True when the server did not read the receipt because its reader was
	/// busy: trying again shortly can succeed, unlike an unreadable file.
	pub fn reader_busy(&self) -> bool {
		self.message.as_deref() == Some(READER_BUSY)
	}
}

/// Why a storage capability refused a file's bytes, read from its status.
/// Only meaningful for an error from [`Client::send_upload`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadRefusal {
	/// The capability or its stage expired, or was not accepted (403, 404).
	Expired,
	/// The stage already holds a file (409).
	AlreadyUploaded,
	/// The bytes do not match the size the stage was begun with (400).
	SizeChanged,
	/// The bytes are larger than the server takes (413).
	TooLarge,
}

impl UploadRefusal {
	pub fn of(error: &Error) -> Option<Self> {
		let Error::Server { status, .. } = error else {
			return None;
		};
		Some(match status {
			403 | 404 => Self::Expired,
			409 => Self::AlreadyUploaded,
			400 => Self::SizeChanged,
			413 => Self::TooLarge,
			_ => return None,
		})
	}
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptSummary {
	pub id: String,
	pub file_name: String,
	pub mime_type: String,
	pub size_bytes: usize,
	/// True when the server normalised a new photo to a compact image.
	#[serde(default)]
	pub optimized: bool,
	/// The uploaded size before normalisation, when `optimized` is true.
	pub original_size_bytes: Option<usize>,
	pub review: Option<ReceiptReview>,
}

/// An original kept in a budget's Documents: a receipt photo, a letter or a
/// multi-page scan.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxReceipt {
	pub id: String,
	pub file_name: String,
	pub mime_type: String,
	pub size_bytes: usize,
	pub kept_at: String,
	/// The name the person gave it, shown instead of the file name.
	#[serde(default)]
	pub title: Option<String>,
	/// Pages in a scanned PDF, when the scanner counted them.
	#[serde(default)]
	pub page_count: Option<u32>,
	/// How many transactions and accounts it is attached to.
	#[serde(default)]
	pub link_count: Option<u32>,
	/// True when the server kept a compact copy of a large photo.
	#[serde(default)]
	pub optimized: bool,
	/// The uploaded size before the compact copy, when `optimized` is true.
	#[serde(default)]
	pub original_size_bytes: Option<usize>,
}

impl InboxReceipt {
	/// The title when there is one, otherwise the file name.
	pub fn name(&self) -> &str {
		self.title
			.as_deref()
			.map(str::trim)
			.filter(|title| !title.is_empty())
			.unwrap_or(&self.file_name)
	}
}

#[derive(Clone, Copy)]
enum Destination {
	Books,
	Inbox,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReceiptUpload {
	receipt_id: String,
	upload_description: String,
}

/// A staged original and the private capability that accepts its bytes.
///
/// The URL is already rewritten to the configured API origin. It is secret:
/// it authorises exactly one upload of the stage that `receipt_id` names.
#[derive(Clone, Debug)]
pub struct ReceiptStaging {
	pub receipt_id: String,
	pub upload_url: String,
}

#[derive(Deserialize)]
struct UploadDescription {
	url: String,
	#[serde(rename = "type")]
	kind: String,
	method: Option<String>,
}

impl Client {
	pub async fn upload_receipt(
		&self,
		token: &str,
		entity_id: &str,
		file_name: &str,
		mime_type: &str,
		bytes: &[u8],
	) -> Result<String, Error> {
		self.stage_receipt(
			token,
			entity_id,
			file_name,
			mime_type,
			bytes,
			Destination::Books,
		)
		.await
	}

	/// Transfers an inbox original into private storage and returns its stage ID.
	pub async fn upload_inbox_receipt(
		&self,
		token: &str,
		entity_id: &str,
		file_name: &str,
		mime_type: &str,
		bytes: &[u8],
	) -> Result<String, Error> {
		self.stage_receipt(
			token,
			entity_id,
			file_name,
			mime_type,
			bytes,
			Destination::Inbox,
		)
		.await
	}

	/// Asks the server for one private upload capability, before any bytes
	/// leave the device. Used by the native picker's bounded stream.
	pub async fn begin_upload(
		&self,
		token: &str,
		entity_id: &str,
		file_name: &str,
		mime_type: &str,
		size_bytes: usize,
	) -> Result<ReceiptStaging, Error> {
		self.begin_receipt(
			token,
			entity_id,
			file_name,
			mime_type,
			size_bytes,
			Destination::Books,
		)
		.await
	}

	/// As above, for a personal receipt inbox.
	pub async fn begin_inbox_upload(
		&self,
		token: &str,
		entity_id: &str,
		file_name: &str,
		mime_type: &str,
		size_bytes: usize,
	) -> Result<ReceiptStaging, Error> {
		self.begin_receipt(
			token,
			entity_id,
			file_name,
			mime_type,
			size_bytes,
			Destination::Inbox,
		)
		.await
	}

	async fn begin_receipt(
		&self,
		token: &str,
		entity_id: &str,
		file_name: &str,
		mime_type: &str,
		size_bytes: usize,
		destination: Destination,
	) -> Result<ReceiptStaging, Error> {
		if size_bytes == 0 || size_bytes > MAX_RECEIPT_BYTES {
			return Err(Error::InvalidPayload);
		}
		let method = match destination {
			Destination::Books => "beginUpload",
			Destination::Inbox => "beginInboxUpload",
		};
		let upload: ReceiptUpload = self
			.call(
				"receipt",
				method,
				&json!({"entityId": entity_id, "fileName": file_name, "mimeType": mime_type, "sizeBytes": size_bytes}),
				Some(token),
			)
			.await?;
		if upload.receipt_id.is_empty() {
			return Err(Error::InvalidPayload);
		}
		let details: UploadDescription =
			serde_json::from_str(&upload.upload_description).map_err(|_| Error::InvalidPayload)?;
		if details.kind != "binary"
			|| details
				.method
				.as_deref()
				.is_some_and(|method| method != "POST")
		{
			return Err(Error::InvalidPayload);
		}
		let upload_url = self.base_url.capability_url(&details.url, "upload")?;
		Ok(ReceiptStaging {
			receipt_id: upload.receipt_id,
			upload_url,
		})
	}

	async fn stage_receipt(
		&self,
		token: &str,
		entity_id: &str,
		file_name: &str,
		mime_type: &str,
		bytes: &[u8],
		destination: Destination,
	) -> Result<String, Error> {
		if bytes.is_empty() || bytes.len() > MAX_RECEIPT_BYTES {
			return Err(Error::InvalidPayload);
		}
		let staging = self
			.begin_receipt(
				token,
				entity_id,
				file_name,
				mime_type,
				bytes.len(),
				destination,
			)
			.await?;
		if let Err(upload_error) = self.transfer_receipt_url(&staging.upload_url, bytes).await {
			// The keep or journal RPC has not run. The server also expires
			// abandoned stages if cleanup cannot reach it.
			let _ = self
				.discard_stage(token, entity_id, &staging.receipt_id, destination)
				.await;
			return Err(upload_error);
		}

		Ok(staging.receipt_id)
	}

	/// Keeps a transferred original. Retrying with the same stage ID addresses the same receipt.
	pub async fn keep_inbox_receipt(
		&self,
		token: &str,
		entity_id: &str,
		receipt_id: &str,
	) -> Result<InboxReceipt, Error> {
		let receipt: InboxReceipt = self
			.call(
				"receipt",
				"keepInInbox",
				&json!({"entityId": entity_id, "receiptId": receipt_id}),
				Some(token),
			)
			.await?;

		if receipt.id != receipt_id {
			return Err(Error::InvalidPayload);
		}

		Ok(receipt)
	}

	/// Reads the most recent originals, or the next page before a receipt ID.
	pub async fn list_inbox_receipts(
		&self,
		token: &str,
		entity_id: &str,
		before_receipt_id: Option<&str>,
	) -> Result<Vec<InboxReceipt>, Error> {
		let mut params = json!({"entityId": entity_id});
		if let Some(id) = before_receipt_id {
			params["beforeReceiptId"] = json!(id);
		}
		self.call("receipt", "listInbox", &params, Some(token))
			.await
	}

	/// Gets a verified, short-lived private capability for a kept original.
	pub async fn inbox_receipt_download_url(
		&self,
		token: &str,
		entity_id: &str,
		receipt_id: &str,
	) -> Result<String, Error> {
		self.download_url(token, entity_id, receipt_id, "getInboxDownload")
			.await
	}

	/// The configured API origin, without a path, query or credentials.
	pub fn api_origin(&self) -> String {
		self.base_url.origin().to_owned()
	}

	/// Cleans up a verified stage before asking the server to keep it.
	pub async fn discard_inbox_upload(
		&self,
		token: &str,
		entity_id: &str,
		receipt_id: &str,
	) -> Result<(), Error> {
		self.discard_stage(token, entity_id, receipt_id, Destination::Inbox)
			.await
	}

	async fn transfer_receipt_url(&self, url: &str, bytes: &[u8]) -> Result<(), Error> {
		let parsed = crate::url_parse::ParsedUrl::parse(url).map_err(|()| Error::InvalidPayload)?;
		if !parsed.is_https_or_local_http() {
			return Err(Error::InvalidPayload);
		}
		let (status, body) = self
			.send_post(
				url.to_owned(),
				"application/octet-stream",
				bytes.to_vec(),
				None,
				MAX_UPLOAD_ERROR_BYTES,
			)
			.await?;
		upload_outcome(status, &body)
	}

	/// Sends a file's bytes to the capability [`Client::begin_upload`] or
	/// [`Client::begin_inbox_upload`] returned. Kept apart from the begin
	/// call so a caller can tell a refused file ([`UploadRefusal`]) from a
	/// refused request; the caller discards the stage when this fails.
	pub async fn send_upload(&self, staging: &ReceiptStaging, bytes: &[u8]) -> Result<(), Error> {
		if bytes.is_empty() || bytes.len() > MAX_RECEIPT_BYTES {
			return Err(Error::InvalidPayload);
		}
		self.transfer_receipt_url(&staging.upload_url, bytes).await
	}

	/// The documents attached to one transaction, oldest attachment first.
	pub async fn transaction_documents(
		&self,
		token: &str,
		entity_id: &str,
		transaction_id: &str,
	) -> Result<Vec<InboxReceipt>, Error> {
		self.call(
			"document",
			"listForTransaction",
			&json!({"entityId": entity_id, "transactionId": transaction_id}),
			Some(token),
		)
		.await
	}

	/// The documents attached to one account, oldest attachment first.
	pub async fn account_documents(
		&self,
		token: &str,
		entity_id: &str,
		account_id: &str,
	) -> Result<Vec<InboxReceipt>, Error> {
		self.call(
			"document",
			"listForAccount",
			&json!({"entityId": entity_id, "accountId": account_id}),
			Some(token),
		)
		.await
	}

	pub async fn extract_receipt(
		&self,
		token: &str,
		entity_id: &str,
		receipt_id: &str,
	) -> Result<ReceiptSuggestions, Error> {
		self.call(
			"receipt",
			"extract",
			&json!({"entityId": entity_id, "receiptId": receipt_id}),
			Some(token),
		)
		.await
	}

	pub async fn save_receipt_draft(
		&self,
		token: &str,
		entity_id: &str,
		receipt_id: &str,
		date: &str,
		lines: &[JournalLineInput],
		review: &ReceiptReview,
	) -> Result<Journal, Error> {
		self.call("receipt", "saveDraft", &json!({"entityId": entity_id, "receiptId": receipt_id, "date": date, "lines": lines, "review": review}), Some(token)).await
	}

	pub async fn attach_receipt(
		&self,
		token: &str,
		entity_id: &str,
		receipt_id: &str,
		journal_id: &str,
	) -> Result<ReceiptSummary, Error> {
		self.call(
			"receipt",
			"attach",
			&json!({"entityId": entity_id, "receiptId": receipt_id, "journalId": journal_id}),
			Some(token),
		)
		.await
	}

	pub async fn discard_receipt(
		&self,
		token: &str,
		entity_id: &str,
		receipt_id: &str,
	) -> Result<(), Error> {
		self.discard_stage(token, entity_id, receipt_id, Destination::Books)
			.await
	}

	async fn discard_stage(
		&self,
		token: &str,
		entity_id: &str,
		receipt_id: &str,
		destination: Destination,
	) -> Result<(), Error> {
		let method = match destination {
			Destination::Books => "discard",
			Destination::Inbox => "discardInboxUpload",
		};
		self.request(
			"receipt",
			method,
			&json!({"entityId": entity_id, "receiptId": receipt_id}),
			Some(token),
		)
		.await?;
		Ok(())
	}

	pub async fn journal_receipts(
		&self,
		token: &str,
		entity_id: &str,
		journal_id: &str,
	) -> Result<Vec<ReceiptSummary>, Error> {
		self.call(
			"receipt",
			"listForJournal",
			&json!({"entityId": entity_id, "journalId": journal_id}),
			Some(token),
		)
		.await
	}

	pub async fn receipt_download_url(
		&self,
		token: &str,
		entity_id: &str,
		receipt_id: &str,
	) -> Result<String, Error> {
		self.download_url(token, entity_id, receipt_id, "getDownload")
			.await
	}

	async fn download_url(
		&self,
		token: &str,
		entity_id: &str,
		receipt_id: &str,
		method: &str,
	) -> Result<String, Error> {
		let raw: String = self
			.call(
				"receipt",
				method,
				&json!({"entityId": entity_id, "receiptId": receipt_id}),
				Some(token),
			)
			.await?;
		self.base_url.capability_url(&raw, "temporaryFile")
	}
}
