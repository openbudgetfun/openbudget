//! Recurring schedule and occurrence wire contracts.

use serde::Deserialize;
use serde_json::json;

use crate::Client;
use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecurrenceFrequency {
	Daily,
	Weekly,
	Biweekly,
	Monthly,
	Yearly,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringTransaction {
	pub id: Option<String>,
	pub entity_id: String,
	pub account_id: String,
	pub description: String,
	/// Signed amount in the linked account's currency.
	pub amount_minor: i64,
	pub frequency: RecurrenceFrequency,
	/// Serverpod encodes the entity's civil date at UTC midnight.
	pub next_date: String,
	pub is_active: bool,
}

impl Client {
	pub async fn list_recurring(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<RecurringTransaction>, Error> {
		self.call(
			"recurringTransaction",
			"list",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Counts schedules due on the entity's local date.
	pub async fn count_recurring_due(&self, token: &str, entity_id: &str) -> Result<usize, Error> {
		self.call(
			"recurringTransaction",
			"countDue",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Returns the number of transactions created, including missed occurrences.
	pub async fn post_recurring_due(&self, token: &str, entity_id: &str) -> Result<usize, Error> {
		self.call(
			"recurringTransaction",
			"postDue",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Skips only the occurrence on the confirmed UTC civil date.
	pub async fn skip_recurring_occurrence(
		&self,
		token: &str,
		recurring_id: &str,
		expected_occurrence_date: &str,
	) -> Result<RecurringTransaction, Error> {
		self.call(
			"recurringTransaction",
			"skipOccurrence",
			&json!({
				"recurringTransactionId": recurring_id,
				"expectedOccurrenceDate": expected_occurrence_date,
			}),
			Some(token),
		)
		.await
	}
}
