//! Payments with no envelope: reading them payee by payee, filing them, and
//! putting one filing back.

use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use crate::Client;
use crate::Error;

/// What some payments come to in one account currency.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortingTotal {
	pub currency_code: String,
	pub amount_minor: i64,
}

/// One of a payee's payments, as an example.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortingSample {
	pub transaction_id: String,
	pub date: String,
	pub amount_minor: i64,
	pub currency_code: String,
	pub account_name: String,
	pub description: String,
}

/// Where a payee's payments may belong.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortingSuggestion {
	pub envelope_id: String,
	pub envelope_name: String,
	/// Why, in words for the person.
	pub reason: String,
	/// Whether the person's own rule or every earlier choice says so, rather
	/// than a similar name, the bank's category or a mixed history.
	#[serde(default)]
	pub steady: bool,
}

/// The rule a payee has already.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortingRule {
	/// `None` when its envelope is hidden or gone.
	pub envelope_id: Option<String>,
	pub envelope_name: Option<String>,
}

/// The payments to one payee that have no envelope.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsortedPayee {
	/// `None` for payments with no payee, which `description` names instead.
	pub payee_id: Option<String>,
	pub description: Option<String>,
	pub name: String,
	pub count: i64,
	/// How many more are in a closed or booked period.
	#[serde(default)]
	pub locked_count: i64,
	/// How many of these the budget's own rules and history place without
	/// asking: this payee's part of [`UnsortedPage::ready_count`].
	#[serde(default)]
	pub ready_count: i64,
	pub first_date: String,
	pub last_date: String,
	pub totals: Vec<SortingTotal>,
	#[serde(default)]
	pub rule: Option<SortingRule>,
	pub suggestion: Option<SortingSuggestion>,
	pub samples: Vec<SortingSample>,
}

/// One page of [`UnsortedPayee`]s, the most payments first.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsortedPage {
	pub items: Vec<UnsortedPayee>,
	pub next_cursor: Option<String>,
	pub group_count: i64,
	pub entry_count: i64,
	/// How many the budget's own rules and history place without asking.
	pub ready_count: i64,
	pub locked_count: i64,
	/// Splits and entries coded to the books, which are not filed from here.
	pub other_count: i64,
	/// How many were filed without asking, or by a connected AI app.
	pub filed_count: i64,
	/// When this was read. Sent back when filing, it leaves out a payment
	/// that arrived since.
	pub as_of: String,
}

/// How much waits for an envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsortedCount {
	pub group_count: i64,
	pub entry_count: i64,
}

/// Payments that were filed without the person choosing each one.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortedPile {
	pub payee_id: Option<String>,
	pub description: Option<String>,
	pub name: String,
	pub envelope_id: String,
	pub envelope_name: String,
	/// `rule`, `history`, or `app` for a connected AI app.
	pub filing: String,
	pub count: i64,
	pub last_date: String,
	pub totals: Vec<SortingTotal>,
}

/// The latest [`SortedPile`]s and how many there are in all.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortedPage {
	pub items: Vec<SortedPile>,
	pub group_count: i64,
	pub entry_count: i64,
}

/// What a filing changed, and what puts it back.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sorted {
	/// How many payments moved.
	#[serde(alias = "filedCount", alias = "undoneCount")]
	pub count: i64,
	#[serde(default)]
	pub locked_count: i64,
	/// Sent to [`Client::restore_sorting`] as it came.
	pub undo: Value,
}

/// What putting a filing back did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
	pub restored_count: i64,
	/// How many had changed since, and stay as they are.
	pub kept_count: i64,
}

/// Which payments go where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilePayments<'a> {
	pub payee_id: Option<&'a str>,
	/// For payments with no payee.
	pub description: Option<&'a str>,
	pub envelope_id: &'a str,
	/// Makes this the payee's rule, for later payments too.
	pub remember: bool,
	/// [`UnsortedPage::as_of`].
	pub as_of: &'a str,
}

impl Client {
	/// The payments with no envelope in every account, by payee.
	pub async fn unsorted_payments(
		&self,
		token: &str,
		entity_id: &str,
		cursor: Option<&str>,
	) -> Result<UnsortedPage, Error> {
		self.call(
			"sorting",
			"list",
			&json!({"entityId": entity_id, "cursor": cursor}),
			Some(token),
		)
		.await
	}

	/// How many payments wait, for the way in to the list.
	pub async fn count_unsorted_payments(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<UnsortedCount, Error> {
		self.call(
			"sorting",
			"count",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// The latest `limit` piles of what was filed without asking.
	pub async fn sorted_payments(
		&self,
		token: &str,
		entity_id: &str,
		limit: i64,
	) -> Result<SortedPage, Error> {
		self.call(
			"sorting",
			"sorted",
			&json!({"entityId": entity_id, "limit": limit}),
			Some(token),
		)
		.await
	}

	/// Puts one payee's waiting payments in an envelope.
	pub async fn file_payments(
		&self,
		token: &str,
		entity_id: &str,
		filing: &FilePayments<'_>,
	) -> Result<Sorted, Error> {
		self.call(
			"sorting",
			"file",
			&json!({
				"entityId": entity_id,
				"payeeId": filing.payee_id,
				"description": filing.description,
				"envelopeId": filing.envelope_id,
				"remember": filing.remember,
				"asOf": filing.as_of,
			}),
			Some(token),
		)
		.await
	}

	/// Files every payment the budget's own rules and history place.
	pub async fn file_known_payments(
		&self,
		token: &str,
		entity_id: &str,
		as_of: &str,
	) -> Result<Sorted, Error> {
		self.call(
			"sorting",
			"fileKnown",
			&json!({"entityId": entity_id, "asOf": as_of}),
			Some(token),
		)
		.await
	}

	/// Takes one pile back out of its envelope, or with `None` all of them.
	pub async fn take_back_payments(
		&self,
		token: &str,
		entity_id: &str,
		pile: Option<&SortedPile>,
	) -> Result<Sorted, Error> {
		self.call(
			"sorting",
			"undo",
			&json!({
				"entityId": entity_id,
				"payeeId": pile.and_then(|pile| pile.payee_id.as_deref()),
				"description": pile.and_then(|pile| pile.description.as_deref()),
				"envelopeId": pile.map(|pile| &pile.envelope_id),
				"filing": pile.map(|pile| &pile.filing),
			}),
			Some(token),
		)
		.await
	}

	/// Puts back what one of the calls above changed, a rule it made included.
	pub async fn restore_sorting(
		&self,
		token: &str,
		entity_id: &str,
		undo: &Value,
	) -> Result<Restored, Error> {
		self.call(
			"sorting",
			"restore",
			&json!({"entityId": entity_id, "undo": undo}),
			Some(token),
		)
		.await
	}
}
