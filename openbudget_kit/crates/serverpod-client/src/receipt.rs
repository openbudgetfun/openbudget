//! Receipt metadata goes through authenticated RPC. Originals use the private
//! storage capability issued for that one receipt and never enter JSON.

use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Error;
use crate::ledger::Journal;
use crate::ledger::JournalLineInput;

pub const MAX_RECEIPT_BYTES: usize = 4 * 1024 * 1024;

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
	pub review: Option<ReceiptReview>,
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
		if bytes.is_empty() || bytes.len() > MAX_RECEIPT_BYTES {
			return Err(Error::InvalidPayload);
		}

		let upload: ReceiptUpload = self.call(
			"receipt", "beginUpload",
			&json!({"entityId": entity_id, "fileName": file_name, "mimeType": mime_type, "sizeBytes": bytes.len()}),
			Some(token),
		).await?;
		if let Err(upload_error) = self
			.transfer_receipt(&upload.upload_description, bytes)
			.await
		{
			// A dropped upload response cannot create a journal. Discard this
			// stage when possible; the server also expires abandoned stages.
			let _ = self
				.discard_receipt(token, entity_id, &upload.receipt_id)
				.await;
			return Err(upload_error);
		}

		Ok(upload.receipt_id)
	}

	pub(crate) async fn transfer_receipt(&self, description: &str, bytes: &[u8]) -> Result<(), Error> {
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
		self.request(
			"receipt",
			"discard",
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
		let raw: String = self
			.call(
				"receipt",
				"getDownload",
				&json!({"entityId": entity_id, "receiptId": receipt_id}),
				Some(token),
			)
			.await?;
		Ok(self
			.receipt_capability_url(&raw, "temporaryFile")?
			.to_string())
	}

	pub(crate) fn receipt_capability_url(&self, raw: &str, method: &str) -> Result<url::Url, Error> {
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
