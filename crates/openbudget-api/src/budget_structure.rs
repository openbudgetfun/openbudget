//! Wire calls for Plan groups, envelopes and their goals.
//!
//! A server category is a Plan group. A server envelope is a Plan category.

use serde::Deserialize;
use serde::Serialize;

use crate::BudgetMonth;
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

/// A saved set of allocations that can fill any month.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetTemplate {
	pub id: String,
	pub entity_id: String,
	pub name: String,
}

/// One envelope's amount in a template, in base minor units.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetTemplateLine {
	pub id: String,
	pub template_id: String,
	pub envelope_id: String,
	pub allocated_minor: i64,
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

	/// Loads one Plan group.
	pub async fn category(&self, token: &str, category_id: &str) -> Result<Category, Error> {
		self.call(
			"category",
			"get",
			&serde_json::json!({"categoryId": category_id}),
			Some(token),
		)
		.await
	}

	/// Sets the order of the entity's Plan groups. Supply every group ID of
	/// the entity exactly once, including hidden groups.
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

	/// Deletes an empty Plan group. A group that still holds envelopes is
	/// refused; move or delete them first.
	pub async fn delete_category(&self, token: &str, category_id: &str) -> Result<(), Error> {
		self.call(
			"category",
			"delete",
			&serde_json::json!({"categoryId": category_id}),
			Some(token),
		)
		.await
	}

	/// Loads one Plan category (server envelope).
	pub async fn envelope(&self, token: &str, envelope_id: &str) -> Result<Envelope, Error> {
		self.call(
			"envelope",
			"get",
			&serde_json::json!({"envelopeId": envelope_id}),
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

	/// Lists the entity's envelope goals.
	pub async fn list_envelope_goals(&self, token: &str, entity_id: &str) -> Result<Vec<EnvelopeGoal>, Error> {
		self.call(
			"envelopeGoal",
			"list",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Replaces `to_month`'s allocations with `from_month`'s and returns the
	/// target month.
	pub async fn copy_month(
		&self,
		token: &str,
		entity_id: &str,
		from_month: i32,
		to_month: i32,
	) -> Result<BudgetMonth, Error> {
		self.call(
			"budget",
			"copyMonth",
			&serde_json::json!({"entityId": entity_id, "fromMonth": from_month, "toMonth": to_month}),
			Some(token),
		)
		.await
	}

	/// Lists the entity's saved templates by name.
	pub async fn list_budget_templates(&self, token: &str, entity_id: &str) -> Result<Vec<BudgetTemplate>, Error> {
		self.call(
			"budget",
			"listTemplates",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Loads one template's lines.
	pub async fn budget_template_lines(&self, token: &str, template_id: &str) -> Result<Vec<BudgetTemplateLine>, Error> {
		self.call(
			"budget",
			"getTemplateLines",
			&serde_json::json!({"templateId": template_id}),
			Some(token),
		)
		.await
	}

	/// Saves `month`'s non-zero allocations as a new template. A name already
	/// in use makes a second template rather than replacing the first.
	pub async fn save_budget_template(
		&self,
		token: &str,
		entity_id: &str,
		month: i32,
		name: &str,
	) -> Result<BudgetTemplate, Error> {
		self.call(
			"budget",
			"saveTemplate",
			&serde_json::json!({"entityId": entity_id, "month": month, "name": name}),
			Some(token),
		)
		.await
	}

	/// Replaces `month`'s allocations with the template's and returns the month.
	pub async fn apply_budget_template(
		&self,
		token: &str,
		template_id: &str,
		month: i32,
	) -> Result<BudgetMonth, Error> {
		self.call(
			"budget",
			"applyTemplate",
			&serde_json::json!({"templateId": template_id, "month": month}),
			Some(token),
		)
		.await
	}

	/// Deletes a template and its lines.
	pub async fn delete_budget_template(&self, token: &str, template_id: &str) -> Result<(), Error> {
		self.call(
			"budget",
			"deleteTemplate",
			&serde_json::json!({"templateId": template_id}),
			Some(token),
		)
		.await
	}
}
