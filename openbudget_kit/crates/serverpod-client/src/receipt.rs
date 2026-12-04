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

/// An original kept in a personal budget's receipt inbox.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxReceipt {
	pub id: String,
	pub file_name: String,
	pub mime_type: String,
	pub size_bytes: usize,
	pub kept_at: String,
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

		let method = match destination {
			Destination::Books => "beginUpload",
			Destination::Inbox => "beginInboxUpload",
		};
		let upload: ReceiptUpload = self.call(
			"receipt", method,
			&json!({"entityId": entity_id, "fileName": file_name, "mimeType": mime_type, "sizeBytes": bytes.len()}),
			Some(token),
		).await?;
		if let Err(upload_error) = self
			.transfer_receipt(&upload.upload_description, bytes)
			.await
		{
			// The keep or journal RPC has not run. The server also expires
			// abandoned stages if cleanup cannot reach it.
			let _ = self
				.discard_stage(token, entity_id, &upload.receipt_id, destination)
				.await;
			return Err(upload_error);
		}

		Ok(upload.receipt_id)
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

	async fn transfer_receipt(&self, description: &str, bytes: &[u8]) -> Result<(), Error> {
		let details: UploadDescription =
			serde_json::from_str(description).map_err(|_| Error::InvalidPayload)?;
		if details.kind != "binary"
			|| details
				.method
				.as_deref()
				.is_some_and(|method| method != "POST")
		{
			return Err(Error::InvalidPayload);
		}
		let url = self.receipt_capability_url(&details.url, "upload")?;

		#[cfg(not(target_arch = "wasm32"))]
		let status = self
			.http
			.post(url)
			.header("content-type", "application/octet-stream")
			.body(bytes.to_vec())
			.send()
			.await
			.map_err(|_| Error::Transport)?
			.status()
			.as_u16();

		#[cfg(target_arch = "wasm32")]
		let status = {
			use leptoskit_plugin_http::Header;
			use leptoskit_plugin_http::Method;
			use leptoskit_plugin_http::Request;
			let request = Request {
				method: Method::Post,
				url: url.to_string(),
				headers: vec![Header {
					name: "content-type".into(),
					value: b"application/octet-stream".to_vec(),
				}],
				body: bytes.to_vec(),
			};
			#[cfg(feature = "leptoskit-guest")]
			let response = match &self.guest {
				Some(guest) => guest.execute(request).await.map_err(|_| Error::Transport)?,
				None => {
					self.http
						.execute(request)
						.await
						.map_err(|_| Error::Transport)?
				}
			};
			#[cfg(not(feature = "leptoskit-guest"))]
			let response = self
				.http
				.execute(request)
				.await
				.map_err(|_| Error::Transport)?;
			response.status
		};

		if !matches!(status, 200 | 204) {
			// A storage capability's authorization is independent of the login
			// token. Keep this out of Session's token refresh and replay path.
			return Err(Error::Transport);
		}
		Ok(())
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
		Ok(self
			.receipt_capability_url(&raw, "temporaryFile")?
			.to_string())
	}

	fn receipt_capability_url(&self, raw: &str, method: &str) -> Result<url::Url, Error> {
		let capability = url::Url::parse(raw).map_err(|_| Error::InvalidPayload)?;
		if capability.path() != "/serverpod_cloud_storage"
			|| !capability
				.query_pairs()
				.any(|(key, value)| key == "method" && value == method)
			|| !capability
				.query_pairs()
				.any(|(key, value)| key == "storage" && value == "private")
		{
			return Err(Error::InvalidPayload);
		}
		// The configured API may be behind a reverse proxy or a local forward.
		// Transfer only to that origin and retain the server's capability query.
		let mut destination = self.base_url.clone();
		destination.set_path(capability.path());
		destination.set_query(capability.query());
		Ok(destination)
	}
}
