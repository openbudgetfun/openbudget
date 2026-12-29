//! Spending-cut targets, life goals, preferences, imagined scenarios, fines &
//! penalty notices, and tax profile tables.

use leptoskit_auth::Account as AuthAccount;
use leptoskit_db::Id;
use leptoskit_db::Json;
use leptoskit_db::Timestamp;
use leptoskit_db::table;

use crate::budgeting::Entity;
use crate::budgeting::Envelope;

/// Monthly spending-reduction target ("saved from spending") anchored to a
/// baseline monthly spending snapshot for an entity.
#[table(name = "spending_cut_target")]
#[derive(Clone)]
pub struct SpendingCutTarget {
	pub id: Id<Self>,
	#[db(unique, on_delete = cascade)]
	pub entity_id: Id<Entity>,
	/// Target monthly spending cut in the entity's base currency minor units (> 0).
	pub monthly_target_minor: i64,
	pub currency_code: String,
	/// Baseline average monthly spending when the target was set or reset.
	pub baseline_monthly_spend_minor: i64,
	/// Lookback window in days used to compute the baseline (default 90).
	#[db(default = 90)]
	pub baseline_window_days: i32,
	pub baseline_set_at: Timestamp,
	pub note: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Long-term life goal (emergency fund, home deposit, debt payoff, etc.).
#[table(name = "life_goal", index(entity_id))]
#[derive(Clone)]
pub struct LifeGoal {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(no_foreign_key)]
	pub envelope_id: Option<Id<Envelope>>,
	pub kind: String,
	pub title: String,
	pub target_minor: i64,
	pub currency_code: String,
	pub target_date: Timestamp,
	pub answers_json: String,
	#[db(default = 0)]
	pub growth_bps: i32,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Stated user preference ("Do you enjoy this?" / priorities / constraints).
#[table(
	name = "life_preference",
	index(entity_id, topic),
	index(entity_id, question_key)
)]
#[derive(Clone)]
pub struct LifePreference {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub topic: String,
	pub statement: String,
	pub importance: i32,
	pub question_key: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Saved "Imagine future" income / lifestyle scenario.
#[table(name = "imagined_scenario", index(entity_id))]
#[derive(Clone)]
pub struct ImaginedScenario {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub title: String,
	pub idea_id: Option<String>,
	pub request_json: String,
	pub take_home_monthly_minor: i64,
	pub left_over_monthly_minor: i64,
	pub currency_code: String,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Tracked parking ticket, speeding notice, late fee, or penalty deadline.
#[table(name = "notice", index(entity_id, status))]
#[derive(Clone)]
pub struct Notice {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub kind: String,
	#[db(default = "open")]
	pub status: String,
	pub issuer: String,
	pub reference: Option<String>,
	pub currency_code: String,
	pub full_amount_minor: i64,
	pub issued_on: Timestamp,
	pub offence_on: Option<Timestamp>,
	pub stages: Json<serde_json::Value>,
	pub deadlines: Json<serde_json::Value>,
	pub appeal_to: Option<String>,
	pub steps: Option<Json<serde_json::Value>>,
	pub paid_minor: Option<i64>,
	pub paid_on: Option<Timestamp>,
	#[db(default = true)]
	pub remind_by_email: bool,
	pub last_reminded_on: Option<Timestamp>,
	pub note: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// A country a budget pays tax in, and how. The main one is the budget's own
/// `country_code`; a budget with none has not said yet.
///
/// A row is one stay in a country's tax system, so someone who leaves a
/// country, or stops living there but still owes tax on a house in it, can
/// have two. What belongs to the country rather than the stay (its tax
/// profile, a year's report) goes by budget and country code.
#[table(name = "tax_country", index(entity_id, country_code))]
#[derive(Clone)]
pub struct TaxCountry {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	/// ISO 3166-1 alpha-2.
	pub country_code: String,
	/// `resident`, or `liable` for tax owed without being resident; `None`
	/// until asked. The person says which: it is never worked out.
	pub basis: Option<String>,
	/// The first day it applies, at UTC midnight; `None` for as long as the
	/// budget goes back.
	pub starts_on: Option<Timestamp>,
	/// The last day it applies, at UTC midnight; `None` while it still does.
	pub ends_on: Option<Timestamp>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// A budget's saved tax profile answers for one country, as JSON.
#[table(name = "tax_profile", unique(entity_id, country_code))]
#[derive(Clone)]
pub struct TaxProfile {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	/// The country the answers are for. `None` only for a row an earlier
	/// release wrote: it is for the budget's own country.
	pub country_code: Option<String>,
	pub profile_json: String,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Owner-private dated project forecast draft. Views expire independently.
#[table(
	name = "project_draft",
	index(user_id, entity_id, updated_at)
)]
#[derive(Clone)]
pub struct ProjectDraft {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub title: String,
	pub plan_json: String,
	pub revision: i32,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Private comparison, independent of any expiring interactive report.
/// A linked decision and its project's scenario are updated atomically.
#[table(name = "purchase_decision", index(user_id, entity_id, updated_at))]
#[derive(Clone)]
pub struct PurchaseDecision {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(on_delete = cascade)]
	pub project_id: Option<Id<ProjectDraft>>,
	pub title: String,
	pub plan_json: String,
	pub selected_plan: Option<String>,
	pub revision: i32,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// User-defined IDs are reusable only for the same product, variant or offer.
/// A price change requires a new offer ID, even after editing a draft.
/// Two owners can use the same ID for different snapshots. An account
/// merge must reconcile those IDs and their decision inputs together.
#[table(
	name = "purchase_reference",
	on_account_merge = custom,
	unique(user_id, entity_id, reference)
)]
#[derive(Clone)]
pub struct PurchaseReference {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub reference: String,
	pub details_json: String,
}

#[cfg(test)]
mod tests {
	use super::{AuthAccount, PurchaseReference};
	use leptoskit_db::merge::{MergeStrategy, account_data};
	use leptoskit_db::{Dialect, Table};

	#[test]
	fn shared_budget_offer_ids_require_explicit_reconciliation() {
		let schema = leptoskit_db::schema(Dialect::Postgres).unwrap();
		let data = account_data(&schema, &AuthAccount::table_name());
		let owner = data
			.references
			.iter()
			.find(|r| r.table == PurchaseReference::table_name() && r.column == "user_id")
			.expect("purchase references belong to an owner");
		assert!(!owner.unique_with.is_empty());
		assert_eq!(owner.strategy, MergeStrategy::Custom);
	}
}
