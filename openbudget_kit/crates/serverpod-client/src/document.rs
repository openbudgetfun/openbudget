//! A budget's Documents: naming kept originals, attaching them to
//! transactions and accounts, and the server's suggested attachments.
//!
//! Uploading and keeping a document use the receipt inbox calls in
//! [`crate::receipt`]; [`Client::keep_document`] adds the title and page
//! count a scan carries.

use serde::Deserialize;
use serde_json::json;

use crate::Client;
use crate::Error;
use crate::receipt::InboxReceipt;

/// What one document is attached to.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DocumentLink {
	pub id: String,
	pub document_id: String,
	pub transaction_id: Option<String>,
	pub account_id: Option<String>,
	/// The payee, description or account name.
	pub label: String,
	/// The transaction's calendar date, for a transaction link.
	pub date: Option<String>,
	/// The transaction's signed amount in minor units of `currency_code`.
	pub amount_minor: Option<i64>,
	pub currency_code: Option<String>,
	#[serde(default)]
	pub suggested: bool,
}

/// A transaction a document probably belongs to, and why.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSuggestion {
	pub transaction_id: String,
	pub label: String,
	pub date: String,
	pub amount_minor: i64,
	pub currency_code: String,
	pub amount_matches: bool,
	pub days_apart: Option<i64>,
	pub name_matches: bool,
}

/// What the server read from a document, and the transactions it suggests.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DocumentReading {
	pub supplier: Option<String>,
	pub date: Option<String>,
	pub total_minor: Option<i64>,
	pub currency_code: Option<String>,
	#[serde(default)]
	pub suggestions: Vec<DocumentSuggestion>,
}

/// What to attach a document to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attach<'a> {
	Transaction(&'a str),
	Account(&'a str),
}

impl Client {
	/// Keeps a transferred upload as a document, with its title and, for a
	/// scan, its page count. Retrying returns the same document.
	pub async fn keep_document(
		&self,
		token: &str,
		entity_id: &str,
		receipt_id: &str,
		title: Option<&str>,
		page_count: Option<u32>,
	) -> Result<InboxReceipt, Error> {
		let mut args = json!({"entityId": entity_id, "receiptId": receipt_id});
		if let Some(title) = title {
			args["title"] = json!(title);
		}
		if let Some(pages) = page_count {
			args["pageCount"] = json!(pages);
		}
		let kept: InboxReceipt = self
			.call("receipt", "keepInInbox", &args, Some(token))
			.await?;
		if kept.id != receipt_id {
			return Err(Error::InvalidPayload);
		}
		Ok(kept)
	}

	/// Renames a kept document. An empty title shows its file name again.
	pub async fn rename_document(
		&self,
		token: &str,
		entity_id: &str,
		document_id: &str,
		title: &str,
	) -> Result<InboxReceipt, Error> {
		self.call(
			"document",
			"rename",
			&json!({"entityId": entity_id, "documentId": document_id, "title": title}),
			Some(token),
		)
		.await
	}

	/// Forgets a kept document, its attachments and its stored file.
	pub async fn delete_document(
		&self,
		token: &str,
		entity_id: &str,
		document_id: &str,
	) -> Result<(), Error> {
		self.request(
			"document",
			"delete",
			&json!({"entityId": entity_id, "documentId": document_id}),
			Some(token),
		)
		.await?;
		Ok(())
	}

	/// Attaches a document. `suggested` records that the person accepted
	/// the server's suggestion rather than choosing it themselves.
	pub async fn link_document(
		&self,
		token: &str,
		entity_id: &str,
		document_id: &str,
		to: Attach<'_>,
		suggested: bool,
	) -> Result<DocumentLink, Error> {
		let mut args = json!({
			"entityId": entity_id,
			"documentId": document_id,
			"suggested": suggested,
		});
		match to {
			Attach::Transaction(id) => args["transactionId"] = json!(id),
			Attach::Account(id) => args["accountId"] = json!(id),
		}
		self.call("document", "link", &args, Some(token)).await
	}

	/// Removes one attachment; the document and the other side stay.
	pub async fn unlink_document(
		&self,
		token: &str,
		entity_id: &str,
		link_id: &str,
	) -> Result<(), Error> {
		self.request(
			"document",
			"unlink",
			&json!({"entityId": entity_id, "linkId": link_id}),
			Some(token),
		)
		.await?;
		Ok(())
	}

	/// What a document is attached to.
	pub async fn document_links(
		&self,
		token: &str,
		entity_id: &str,
		document_id: &str,
	) -> Result<Vec<DocumentLink>, Error> {
		self.call(
			"document",
			"listLinks",
			&json!({"entityId": entity_id, "documentId": document_id}),
			Some(token),
		)
		.await
	}

	/// The documents attached to one transaction.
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

	/// The documents attached to one account.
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

	/// Reads a document once on the server and suggests the transactions it
	/// belongs to.
	pub async fn suggest_document_links(
		&self,
		token: &str,
		entity_id: &str,
		document_id: &str,
	) -> Result<DocumentReading, Error> {
		self.call(
			"document",
			"suggest",
			&json!({"entityId": entity_id, "documentId": document_id}),
			Some(token),
		)
		.await
	}
}
