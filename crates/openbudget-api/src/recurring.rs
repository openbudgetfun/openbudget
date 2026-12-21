//! Recurring schedule and occurrence wire contracts.

use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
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
	/// The API encodes the entity's civil date at UTC midnight.
	pub next_date: String,
	pub payee_id: Option<String>,
	pub envelope_id: Option<String>,
	pub memo: Option<String>,
	pub end_date: Option<String>,
	pub is_active: bool,
	/// When the schedule was made, so a date before it was never posted.
	#[serde(default)]
	pub created_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRecurring {
	pub account_id: String,
	pub description: String,
	pub amount_minor: i64,
	pub frequency: RecurrenceFrequency,
	pub next_date: String,
	pub payee_id: Option<String>,
	pub envelope_id: Option<String>,
	pub memo: Option<String>,
	pub end_date: Option<String>,
}

/// Distinguishes an unchanged schedule field from a value or an explicit clear.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum RecurringField<T> {
	#[default]
	Keep,
	Set(T),
	Clear,
}

impl<T> RecurringField<T> {
	fn value(&self) -> Option<&T> {
		match self {
			Self::Set(value) => Some(value),
			_ => None,
		}
	}

	fn clear(&self) -> Option<bool> {
		matches!(self, Self::Clear).then_some(true)
	}
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct UpdateRecurring {
	pub description: Option<String>,
	pub amount_minor: Option<i64>,
	pub frequency: Option<RecurrenceFrequency>,
	pub next_date: Option<String>,
	pub payee: RecurringField<String>,
	pub envelope: RecurringField<String>,
	pub memo: Option<String>,
	pub end_date: RecurringField<String>,
}

/// The fields needed to show an existing payee or envelope in a schedule form.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringReference {
	pub id: Option<String>,
	pub entity_id: String,
	pub name: String,
}

impl Client {
	pub async fn create_recurring(
		&self,
		token: &str,
		input: &CreateRecurring,
	) -> Result<RecurringTransaction, Error> {
		self.call("recurringTransaction", "create", input, Some(token))
			.await
	}

	/// Moves a schedule to another account of the same book. Its future
	/// occurrences post there; past ones stay where they were posted.
	pub async fn move_recurring_to_account(
		&self,
		token: &str,
		recurring_id: &str,
		account_id: &str,
	) -> Result<RecurringTransaction, Error> {
		self.call(
			"recurringTransaction",
			"update",
			&json!({"recurringTransactionId": recurring_id, "accountId": account_id}),
			Some(token),
		)
		.await
	}

	/// Pauses (`false`) or resumes (`true`) a schedule. A paused schedule
	/// is never posted by the hourly sweep.
	pub async fn set_recurring_active(
		&self,
		token: &str,
		recurring_id: &str,
		active: bool,
	) -> Result<RecurringTransaction, Error> {
		self.call(
			"recurringTransaction",
			"update",
			&json!({"recurringTransactionId": recurring_id, "isActive": active}),
			Some(token),
		)
		.await
	}

	pub async fn update_recurring(
		&self,
		token: &str,
		recurring_id: &str,
		input: &UpdateRecurring,
	) -> Result<RecurringTransaction, Error> {
		self.call(
			"recurringTransaction",
			"update",
			&json!({
				"recurringTransactionId": recurring_id,
				"description": input.description,
				"amountMinor": input.amount_minor,
				"frequency": input.frequency,
				"nextDate": input.next_date,
				"payeeId": input.payee.value(),
				"clearPayee": input.payee.clear(),
				"envelopeId": input.envelope.value(),
				"clearEnvelope": input.envelope.clear(),
				"memo": input.memo,
				"endDate": input.end_date.value(),
				"clearEndDate": input.end_date.clear(),
			}),
			Some(token),
		)
		.await
	}

	pub async fn list_payees(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<RecurringReference>, Error> {
		self.call(
			"payee",
			"list",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	pub async fn list_envelopes(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<RecurringReference>, Error> {
		self.call(
			"envelope",
			"list",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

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

	/// Loads one schedule.
	pub async fn recurring(&self, token: &str, recurring_id: &str) -> Result<RecurringTransaction, Error> {
		self.call(
			"recurringTransaction",
			"get",
			&json!({"recurringTransactionId": recurring_id}),
			Some(token),
		)
		.await
	}

	/// Deletes a schedule. Transactions it already posted stay, unlinked.
	pub async fn delete_recurring(&self, token: &str, recurring_id: &str) -> Result<RecurringTransaction, Error> {
		self.call(
			"recurringTransaction",
			"delete",
			&json!({"recurringTransactionId": recurring_id}),
			Some(token),
		)
		.await
	}
}
