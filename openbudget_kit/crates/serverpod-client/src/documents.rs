//! Originals kept with an account, such as a signed credit agreement. The
//! bytes go to private storage through a one-file capability and never
//! enter JSON, as receipts do.

use serde::Deserialize;
use serde_json::json;

use crate::Client;
use crate::Error;

/// The largest document an account keeps.
pub const MAX_DOCUMENT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccountDocument {
	pub id: String,
	pub account_id: String,
	pub file_name: String,
	pub mime_type: String,
	pub size_bytes: usize,
	pub created_at: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DocumentUpload {
	document_id: String,
	upload_description: String,
}

impl Client {
	/// Uploads `bytes` and keeps them with `account_id`.
	pub async fn keep_account_document(
		&self,
		token: &str,
		account_id: &str,
		file_name: &str,
		mime_type: &str,
		bytes: &[u8],
	) -> Result<AccountDocument, Error> {
		if bytes.is_empty() || bytes.len() > MAX_DOCUMENT_BYTES {
			return Err(Error::InvalidPayload);
		}
		let upload: DocumentUpload = self
			.call(
				"account",
				"beginDocumentUpload",
				&json!({"accountId": account_id, "fileName": file_name, "mimeType": mime_type, "sizeBytes": bytes.len()}),
				Some(token),
			)
			.await?;
		if let Err(error) = self
			.transfer_receipt(&upload.upload_description, bytes)
			.await
		{
			let _ = self
				.delete_account_document(token, &upload.document_id)
				.await;
			return Err(error);
		}
		self.call(
			"account",
			"keepDocument",
			&json!({"documentId": upload.document_id}),
			Some(token),
		)
		.await
	}

	pub async fn list_account_documents(
		&self,
		token: &str,
		account_id: &str,
	) -> Result<Vec<AccountDocument>, Error> {
		self.call(
			"account",
			"listDocuments",
			&json!({"accountId": account_id}),
			Some(token),
		)
		.await
	}

	pub async fn account_document_url(
		&self,
		token: &str,
		document_id: &str,
	) -> Result<String, Error> {
		let raw: String = self
			.call(
				"account",
				"getDocumentDownload",
				&json!({"documentId": document_id}),
				Some(token),
			)
			.await?;
		Ok(self
			.receipt_capability_url(&raw, "temporaryFile")?
			.to_string())
	}

	pub async fn delete_account_document(
		&self,
		token: &str,
		document_id: &str,
	) -> Result<(), Error> {
		self.request(
			"account",
			"deleteDocument",
			&json!({"documentId": document_id}),
			Some(token),
		)
		.await?;
		Ok(())
	}
}
