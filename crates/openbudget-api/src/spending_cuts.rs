//! Wire types and API methods for the Spending Cuts ("Saved from spending")
//! review, monthly cut target, and inline "Do you enjoy this?" envelope
//! preferences.
//!
//! Types mirror `openbudget_core::spending_cuts` directly without pulling
//! `openbudget-core` (and its `regex` dependency) into WASM client bundles.

use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;
use crate::LifePreference;
use crate::LifePreferenceTopic;

/// User's "Do you enjoy this?" preference for an envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnjoyPreference {
	Enjoy,
	Neutral,
	CutFirst,
}

impl EnjoyPreference {
	/// Importance score sent to `purchase/savePreference` so the backend maps
	/// `>= 4` to `Enjoy`, `<= 2` to `CutFirst`, and `3` to `Neutral`.
	pub const fn importance(self) -> i32 {
		match self {
			Self::Enjoy => 5,
			Self::Neutral => 3,
			Self::CutFirst => 1,
		}
	}
}

/// Optional active spending-cut target anchored to a baseline snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSpendingCutTarget {
	pub monthly_target_minor: i64,
	pub currency_code: String,
	pub baseline_monthly_spend_minor: i64,
	pub baseline_window_days: i32,
	pub baseline_set_at: String,
	pub note: Option<String>,
}

/// Progress against the user's monthly spending-reduction target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingCutProgress {
	pub target: Option<ActiveSpendingCutTarget>,
	pub baseline_monthly_spend_minor: i64,
	pub recent_monthly_spend_minor: i64,
	pub saved_per_month_minor: i64,
	pub change_vs_baseline_minor: i64,
	pub remaining_gap_minor: i64,
	pub target_met: bool,
	pub potential_monthly_cuts_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingReductionItem {
	pub name: String,
	pub id: Option<String>,
	pub prior_monthly_minor: i64,
	pub recent_monthly_minor: i64,
	pub saved_per_month_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringChargeFinding {
	pub merchant_key: String,
	pub merchant_name: String,
	pub cadence: String,
	pub source: String,
	pub latest_amount_minor: i64,
	pub estimated_monthly_minor: i64,
	pub charge_count: usize,
	pub last_charged_on: String,
	pub price_increased: bool,
	pub price_increase_minor: i64,
	pub account_names: Vec<String>,
	pub envelope_name: Option<String>,
	pub email_search_terms: Vec<String>,
	pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PossibleDuplicateFinding {
	pub kind: String,
	pub title: String,
	pub merchants: Vec<String>,
	pub accounts: Vec<String>,
	pub dates: Vec<String>,
	pub amount_minor: i64,
	pub estimated_monthly_saving_minor: i64,
	pub email_search_terms: Vec<String>,
	pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RisingCategoryFinding {
	pub envelope_id: Option<String>,
	pub envelope_name: String,
	pub prior_monthly_minor: i64,
	pub recent_monthly_minor: i64,
	pub increase_monthly_minor: i64,
	pub increase_bps: i64,
	pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrequentSpendFinding {
	pub merchant_key: String,
	pub merchant_name: String,
	pub visit_count: usize,
	pub average_visit_minor: i64,
	pub monthly_spend_minor: i64,
	pub trim_quarter_monthly_minor: i64,
	pub envelope_name: Option<String>,
	pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeTrimFinding {
	pub envelope_id: String,
	pub envelope_name: String,
	pub category_name: Option<String>,
	pub monthly_spend_minor: i64,
	pub suggested_trim_monthly_minor: i64,
	pub preference: EnjoyPreference,
	pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvoidableFeesSummary {
	pub currency_code: String,
	pub total_spent_minor: i64,
	pub could_have_saved_up_to_minor: i64,
	pub monthly_up_to_minor: i64,
	pub has_saved_minor: i64,
	pub explanation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailCrossCheckPrompt {
	pub label: String,
	pub query_hint: String,
	pub reason: String,
}

/// Complete spending-cuts review returned by `POST /spendingCut/*`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingCutsReview {
	pub entity_id: String,
	pub entity_name: String,
	pub currency_code: String,
	pub as_of_date: String,
	pub lookback_days: i32,
	pub progress: SpendingCutProgress,
	pub already_reduced_envelopes: Vec<SpendingReductionItem>,
	pub already_reduced_merchants: Vec<SpendingReductionItem>,
	pub recurring_charges: Vec<RecurringChargeFinding>,
	pub possible_duplicates: Vec<PossibleDuplicateFinding>,
	pub rising_categories: Vec<RisingCategoryFinding>,
	pub frequent_spend: Vec<FrequentSpendFinding>,
	pub envelope_trims: Vec<EnvelopeTrimFinding>,
	pub avoidable_fees: Option<AvoidableFeesSummary>,
	pub suggested_email_queries: Vec<EmailCrossCheckPrompt>,
	pub assumptions: Vec<String>,
	pub disclaimer: String,
	pub email_privacy_note: String,
}

impl Client {
	/// Reviews monthly spending reductions, recurring charges, possible
	/// duplicates, rising categories, frequent habits, and trim options.
	pub async fn review_spending_cuts(
		&self,
		token: &str,
		entity_id: &str,
		lookback_days: Option<i32>,
	) -> Result<SpendingCutsReview, Error> {
		let mut body = serde_json::json!({ "entityId": entity_id });
		if let Some(days) = lookback_days {
			body["lookbackDays"] = serde_json::json!(days);
		}
		self.call("spendingCut", "review", &body, Some(token)).await
	}

	/// Sets or updates the monthly spending-cut target for an entity and
	/// returns the refreshed review.
	pub async fn set_spending_cut_target(
		&self,
		token: &str,
		entity_id: &str,
		monthly_target_minor: i64,
		baseline_window_days: Option<i32>,
		reset_baseline: bool,
		note: Option<&str>,
	) -> Result<SpendingCutsReview, Error> {
		let mut body = serde_json::json!({
			"entityId": entity_id,
			"monthlyTargetMinor": monthly_target_minor,
			"resetBaseline": reset_baseline,
		});
		if let Some(days) = baseline_window_days {
			body["baselineWindowDays"] = serde_json::json!(days);
		}
		if let Some(note) = note {
			body["note"] = serde_json::json!(note);
		}
		self.call("spendingCut", "setTarget", &body, Some(token))
			.await
	}

	/// Clears the active monthly spending-cut target for an entity and returns
	/// the refreshed review.
	pub async fn clear_spending_cut_target(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<SpendingCutsReview, Error> {
		self.call(
			"spendingCut",
			"clearTarget",
			&serde_json::json!({ "entityId": entity_id }),
			Some(token),
		)
		.await
	}

	/// Records a "Do you enjoy this?" preference for one envelope via
	/// `purchase/savePreference` using the `enjoy_envelope:{id}` key.
	pub async fn save_envelope_enjoy_preference(
		&self,
		token: &str,
		entity_id: &str,
		envelope_id: &str,
		envelope_name: &str,
		preference: EnjoyPreference,
	) -> Result<LifePreference, Error> {
		let statement = match preference {
			EnjoyPreference::Enjoy => format!("I enjoy spending on {envelope_name}"),
			EnjoyPreference::Neutral => format!("Neutral about spending on {envelope_name}"),
			EnjoyPreference::CutFirst => format!("Willing to trim {envelope_name} first"),
		};
		self.call(
			"purchase",
			"savePreference",
			&serde_json::json!({
				"entityId": entity_id,
				"topic": LifePreferenceTopic::Enjoyment,
				"statement": statement,
				"importance": preference.importance(),
				"questionKey": format!("enjoy_envelope:{envelope_id}"),
			}),
			Some(token),
		)
		.await
	}
}
