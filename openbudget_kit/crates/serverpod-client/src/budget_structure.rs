//! Wire calls for Plan groups, envelopes and their goals.
//!
//! A server category is a Plan group. A server envelope is a Plan category.

use serde::Serialize;

use crate::Category;
use crate::Client;
use crate::Envelope;
use crate::EnvelopeGoal;
use crate::EnvelopeGoalKind;
use crate::Error;

/// Fields for a new Plan category (server envelope).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateEnvelope<'a> {
	pub category_id: &'a str,
	pub name: &'a str,
	pub note: Option<&'a str>,
	pub tax_category_code: Option<&'a str>,
}

/// Changes to a Plan category (server envelope). Optional nulls leave the
/// corresponding values alone unless the matching clear flag is true.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEnvelope<'a> {
	pub envelope_id: &'a str,
	pub name: Option<&'a str>,
	/// Moves the envelope to the end of this group within the same entity.
	pub category_id: Option<&'a str>,
	/// Pass an empty string to clear a note.
	pub note: Option<&'a str>,
	pub is_hidden: Option<bool>,
	pub tax_category_code: Option<&'a str>,
	/// Must be null or false when supplying a tax category code.
	pub clear_tax_category_code: Option<bool>,
	pub default_ledger_account_id: Option<&'a str>,
	/// Must be null or false when supplying a default ledger account.
	pub clear_default_ledger_account: Option<bool>,
}

impl<'a> UpdateEnvelope<'a> {
	pub fn new(envelope_id: &'a str) -> Self {
		Self {
			envelope_id,
			name: None,
			category_id: None,
			note: None,
			is_hidden: None,
			tax_category_code: None,
			clear_tax_category_code: None,
			default_ledger_account_id: None,
			clear_default_ledger_account: None,
		}
	}
}

impl Client {
	/// Appends a Plan group (server category) to the entity's group list.
	pub async fn create_category(
		&self,
		token: &str,
		entity_id: &str,
		name: &str,
	) -> Result<Category, Error> {
		self.call(
			"category",
			"create",
			&serde_json::json!({"entityId": entity_id, "name": name}),
			Some(token),
		)
		.await
	}

	/// Lists all Plan groups, including hidden groups.
	pub async fn list_categories(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<Category>, Error> {
		self.call(
			"category",
			"list",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Loads one Plan group by its server category ID.
	pub async fn get_category(&self, token: &str, category_id: &str) -> Result<Category, Error> {
		self.call(
			"category",
			"get",
			&serde_json::json!({"categoryId": category_id}),
			Some(token),
		)
		.await
	}

	/// Renames, hides or shows a Plan group. `None` keeps the current value.
	pub async fn update_category(
		&self,
		token: &str,
		category_id: &str,
		name: Option<&str>,
		is_hidden: Option<bool>,
	) -> Result<Category, Error> {
		self.call(
			"category",
			"update",
			&serde_json::json!({"categoryId": category_id, "name": name, "isHidden": is_hidden}),
			Some(token),
		)
		.await
	}

	/// Sets the Plan group order. Supply every group ID exactly once, including
	/// hidden groups.
	pub async fn reorder_categories(
		&self,
		token: &str,
		entity_id: &str,
		category_ids: &[&str],
	) -> Result<Vec<Category>, Error> {
		self.call(
			"category",
			"reorder",
			&serde_json::json!({"entityId": entity_id, "categoryIds": category_ids}),
			Some(token),
		)
		.await
	}

	/// Deletes a Plan group. It must contain zero envelopes, including hidden ones.
	pub async fn delete_category(&self, token: &str, category_id: &str) -> Result<(), Error> {
		self.call(
			"category",
			"delete",
			&serde_json::json!({"categoryId": category_id}),
			Some(token),
		)
		.await
	}

	/// Appends a Plan category (server envelope) to its group.
	pub async fn create_envelope(
		&self,
		token: &str,
		input: &CreateEnvelope<'_>,
	) -> Result<Envelope, Error> {
		self.call("envelope", "create", input, Some(token)).await
	}

	/// Loads one Plan category by its server envelope ID.
	pub async fn get_envelope(&self, token: &str, envelope_id: &str) -> Result<Envelope, Error> {
		self.call(
			"envelope",
			"get",
			&serde_json::json!({"envelopeId": envelope_id}),
			Some(token),
		)
		.await
	}

	/// Renames, moves, hides, shows or recodes a Plan category.
	pub async fn update_envelope(
		&self,
		token: &str,
		input: &UpdateEnvelope<'_>,
	) -> Result<Envelope, Error> {
		self.call("envelope", "update", input, Some(token)).await
	}

	/// Sets the order within one Plan group. Supply every envelope ID in that
	/// group exactly once, including hidden envelopes.
	pub async fn reorder_envelopes(
		&self,
		token: &str,
		category_id: &str,
		envelope_ids: &[&str],
	) -> Result<Vec<Envelope>, Error> {
		self.call(
			"envelope",
			"reorder",
			&serde_json::json!({"categoryId": category_id, "envelopeIds": envelope_ids}),
			Some(token),
		)
		.await
	}

	/// Deletes a Plan category, optionally moving its references to another
	/// envelope first. A locked line or a conflicting goal or rule rejects the
	/// whole reassignment.
	pub async fn delete_envelope(
		&self,
		token: &str,
		envelope_id: &str,
		reassign_to_envelope_id: Option<&str>,
	) -> Result<(), Error> {
		self.call(
			"envelope",
			"delete",
			&serde_json::json!({"envelopeId": envelope_id, "reassignToEnvelopeId": reassign_to_envelope_id}),
			Some(token),
		)
		.await
	}

	/// Creates or replaces the one goal for an envelope. Use a positive amount
	/// in base minor units. A UTC ISO 8601 target date is required only for
	/// `TargetByDate`.
	pub async fn upsert_envelope_goal(
		&self,
		token: &str,
		envelope_id: &str,
		kind: EnvelopeGoalKind,
		amount_minor: i64,
		target_date: Option<&str>,
	) -> Result<EnvelopeGoal, Error> {
		self.call(
			"envelopeGoal",
			"upsert",
			&serde_json::json!({
				"envelopeId": envelope_id, "kind": kind,
				"amountMinor": amount_minor, "targetDate": target_date,
			}),
			Some(token),
		)
		.await
	}

	/// Lists the goals for an entity.
	pub async fn list_envelope_goals(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<EnvelopeGoal>, Error> {
		self.call(
			"envelopeGoal",
			"list",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Removes one goal by its goal ID.
	pub async fn delete_envelope_goal(&self, token: &str, goal_id: &str) -> Result<(), Error> {
		self.call(
			"envelopeGoal",
			"delete",
			&serde_json::json!({"goalId": goal_id}),
			Some(token),
		)
		.await
	}
}
