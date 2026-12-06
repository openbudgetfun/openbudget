//! Life goals: "Set a new goal", plans against the budget's own money,
//! saved goals backed by envelopes, and ideas for earning more.
//!
//! Every figure is the server's arithmetic from `openbudget_core`: the app
//! only shows it. Amounts are base-currency minor units; rates and shares
//! are basis points. Pay figures and income ideas are general information
//! with their sources, never a recommendation.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;

/// What a life goal is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LifeGoalKind {
	Travel,
	Invest,
	SavingsTarget,
	HomeForFamily,
	FirstHome,
	EmergencyFund,
	Custom,
}

impl LifeGoalKind {
	pub const ALL: [Self; 7] = [
		Self::Travel,
		Self::Invest,
		Self::SavingsTarget,
		Self::HomeForFamily,
		Self::FirstHome,
		Self::EmergencyFund,
		Self::Custom,
	];

	/// The name sent in a query string: `travel`, `savingsTarget`.
	pub fn key(self) -> &'static str {
		match self {
			Self::Travel => "travel",
			Self::Invest => "invest",
			Self::SavingsTarget => "savingsTarget",
			Self::HomeForFamily => "homeForFamily",
			Self::FirstHome => "firstHome",
			Self::EmergencyFund => "emergencyFund",
			Self::Custom => "custom",
		}
	}

	pub fn from_key(key: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|kind| kind.key() == key)
	}
}

/// One figure a goal template asks for.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalInputView {
	pub id: String,
	pub label: String,
	/// `money` (minor units), `count`, or `percent` (basis points).
	pub kind: String,
	pub default_value: Option<i64>,
	pub optional: bool,
	pub help: Option<String>,
}

/// A built-in goal.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalTemplateView {
	pub kind: LifeGoalKind,
	pub title: String,
	pub example: String,
	pub default_months: i32,
	pub inputs: Vec<GoalInputView>,
}

/// A goal the budget's own spending points to.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalSuggestionView {
	pub kind: LifeGoalKind,
	pub reason: String,
	pub sentence: String,
	pub amount_minor: Option<i64>,
}

/// Every template and the goals the budget's spending points to.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalStartView {
	pub currency_code: String,
	pub templates: Vec<GoalTemplateView>,
	pub suggestions: Vec<GoalSuggestionView>,
	pub essentials_monthly_minor: i64,
}

/// A goal to plan or save.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalPlanRequest {
	pub kind: LifeGoalKind,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub title: Option<String>,
	/// Template answers by input id.
	pub answers: BTreeMap<String, i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub target_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub months: Option<i32>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub saved_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub growth_bps: Option<i32>,
}

impl GoalPlanRequest {
	pub fn new(kind: LifeGoalKind) -> Self {
		Self {
			kind,
			title: None,
			answers: BTreeMap::new(),
			target_minor: None,
			months: None,
			saved_minor: None,
			growth_bps: None,
		}
	}
}

/// One spending line and how much of it could go to the goal.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalAdjustmentView {
	pub envelope_id: Option<String>,
	pub name: String,
	pub monthly_minor: i64,
	pub trim_minor: i64,
	pub enjoyed: bool,
}

/// "Do you enjoy this?" about one flexible spending line.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingQuestionView {
	pub question_key: String,
	pub envelope_id: Option<String>,
	pub name: String,
	pub monthly_minor: i64,
	pub question: String,
	pub enjoys: Option<bool>,
}

/// What the monthly saving might come to at one FCA projection rate.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalIllustrationView {
	pub rate_bps: i32,
	pub value_minor: i64,
}

/// A page a goal cites or signposts.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalSourceView {
	pub id: String,
	pub title: String,
	pub url: String,
	/// `primary`, or `secondary` when read through someone's summary.
	pub grade: String,
}

/// What a goal asks each month and where it could come from.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalPlanView {
	pub currency_code: String,
	pub kind: LifeGoalKind,
	pub title: String,
	pub target_minor: i64,
	pub saved_minor: i64,
	pub months: i32,
	pub target_date: String,
	pub growth_bps: i32,
	pub monthly_needed_minor: i64,
	pub surplus_now_minor: i64,
	pub gap_minor: i64,
	pub adjustments: Vec<GoalAdjustmentView>,
	pub trims_minor: i64,
	pub income_needed_minor: i64,
	pub months_at_current_pace: Option<i32>,
	/// `reached`, `onTrack`, `needsTrims` or `needsIncome`.
	pub pace: String,
	pub workings: Vec<String>,
	pub illustrations: Vec<GoalIllustrationView>,
	pub spending_questions: Vec<SpendingQuestionView>,
	pub baseline_notes: Vec<String>,
	pub assumptions: Vec<String>,
	pub sources: Vec<GoalSourceView>,
	pub signposts: Vec<GoalSourceView>,
	pub disclaimer_key: String,
}

/// A saved goal row.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifeGoal {
	pub id: Option<String>,
	pub entity_id: String,
	pub envelope_id: Option<String>,
	pub kind: LifeGoalKind,
	pub title: String,
	pub target_minor: i64,
	pub currency_code: String,
	pub target_date: String,
	pub answers_json: String,
	pub growth_bps: i32,
}

/// A saved goal and how far along it is.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifeGoalView {
	pub goal: LifeGoal,
	pub envelope_name: Option<String>,
	pub saved_minor: i64,
	pub monthly_needed_minor: i64,
	pub months_left: i32,
	pub pace: String,
}

/// One way to bring more money in.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomeIdeaView {
	pub id: String,
	pub category: String,
	pub title: String,
	pub question: String,
	pub question_key: String,
	pub earnings: String,
	pub first_steps: Vec<String>,
	pub watch_out: String,
	pub tax_note: Option<String>,
	pub enjoys: Option<bool>,
	pub source_ids: Vec<String>,
}

/// The median pay for one kind of work or industry.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayBenchmarkView {
	pub id: String,
	pub country_code: String,
	/// `occupation` or `industry`.
	pub group: String,
	pub label: String,
	pub median_annual_minor: i64,
	pub hourly_minor: Option<i64>,
	pub currency_code: String,
	pub period: String,
	pub basis: String,
	pub source_id: String,
}

/// Ways to earn more, ranked by what the person enjoys, and median pay.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomeIdeasView {
	pub country_code: String,
	pub ideas: Vec<IncomeIdeaView>,
	pub pay_benchmarks: Vec<PayBenchmarkView>,
	pub sector_id: Option<String>,
	pub sources: Vec<GoalSourceView>,
	pub disclaimer_key: String,
}

impl Client {
	/// Every template and the goals the budget's spending points to.
	pub async fn goal_start(&self, token: &str, entity_id: &str) -> Result<GoalStartView, Error> {
		self.call(
			"goal",
			"start",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// What a goal asks each month against the budget's own money.
	pub async fn plan_goal(
		&self,
		token: &str,
		entity_id: &str,
		request: &GoalPlanRequest,
	) -> Result<GoalPlanView, Error> {
		self.call(
			"goal",
			"plan",
			&serde_json::json!({"entityId": entity_id, "request": request}),
			Some(token),
		)
		.await
	}

	pub async fn list_goals(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<LifeGoalView>, Error> {
		self.call(
			"goal",
			"list",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Saves a goal with an envelope to hold its money, or changes `id`.
	pub async fn save_goal(
		&self,
		token: &str,
		entity_id: &str,
		request: &GoalPlanRequest,
		id: Option<&str>,
	) -> Result<LifeGoalView, Error> {
		self.call(
			"goal",
			"save",
			&serde_json::json!({"entityId": entity_id, "request": request, "id": id}),
			Some(token),
		)
		.await
	}

	/// Forgets a goal. Its envelope and money stay.
	pub async fn delete_goal(&self, token: &str, entity_id: &str, id: &str) -> Result<(), Error> {
		self.call(
			"goal",
			"delete",
			&serde_json::json!({"entityId": entity_id, "id": id}),
			Some(token),
		)
		.await
	}

	pub async fn income_ideas(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<IncomeIdeasView, Error> {
		self.call(
			"goal",
			"incomeIdeas",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Remembers a yes or no to "Do you enjoy this?".
	pub async fn answer_goal_question(
		&self,
		token: &str,
		entity_id: &str,
		question_key: &str,
		yes: bool,
	) -> Result<crate::LifePreference, Error> {
		self.call(
			"goal",
			"answer",
			&serde_json::json!({"entityId": entity_id, "questionKey": question_key, "yes": yes}),
			Some(token),
		)
		.await
	}

	/// Remembers which pay figure the person's work sits under, or forgets it.
	pub async fn set_goal_sector(
		&self,
		token: &str,
		entity_id: &str,
		benchmark_id: Option<&str>,
	) -> Result<(), Error> {
		self.call(
			"goal",
			"setSector",
			&serde_json::json!({"entityId": entity_id, "benchmarkId": benchmark_id}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_plan_request_sends_answers_as_an_object_and_skips_blanks() {
		let mut request = GoalPlanRequest::new(LifeGoalKind::HomeForFamily);
		request.answers.insert("price".into(), 20_000_000);
		request.months = Some(60);
		let json = serde_json::to_value(&request).unwrap();
		assert_eq!(json["kind"], "homeForFamily");
		assert_eq!(json["answers"]["price"], 20_000_000);
		assert_eq!(json["months"], 60);
		assert!(json.get("title").is_none());
		assert!(json.get("growthBps").is_none());
	}

	#[test]
	fn kinds_round_trip_through_their_keys() {
		for kind in LifeGoalKind::ALL {
			assert_eq!(LifeGoalKind::from_key(kind.key()), Some(kind));
			assert_eq!(
				serde_json::to_value(kind).unwrap(),
				serde_json::Value::String(kind.key().into())
			);
		}
		assert_eq!(LifeGoalKind::from_key("yacht"), None);
	}

	#[test]
	fn reads_a_plan_with_server_class_names() {
		let body = serde_json::json!({
			"__className__": "GoalPlanView",
			"currencyCode": "GBP", "kind": "travel", "title": "Visit 10 countries",
			"targetMinor": 800000, "savedMinor": 0, "months": 12,
			"targetDate": "2027-12-31T00:00:00.000Z", "growthBps": 0,
			"monthlyNeededMinor": 66667, "surplusNowMinor": 100000, "gapMinor": 0,
			"adjustments": [{"__className__": "GoalAdjustmentView", "envelopeId": null,
				"name": "Eating out", "monthlyMinor": 30000, "trimMinor": 7500, "enjoyed": false}],
			"trimsMinor": 7500, "incomeNeededMinor": 0, "monthsAtCurrentPace": 8,
			"pace": "onTrack", "workings": ["10 trips"], "illustrations": [],
			"spendingQuestions": [{"__className__": "SpendingQuestionView",
				"questionKey": "spending.x", "envelopeId": "x", "name": "Holidays",
				"monthlyMinor": 20000, "question": "Do you enjoy what you spend on Holidays?",
				"enjoys": true}],
			"baselineNotes": [], "assumptions": ["a"],
			"sources": [{"__className__": "GoalSourceView", "id": "s", "title": "S",
				"url": "https://example.org", "grade": "primary", "checkedOn": "2026-12-06T00:00:00.000Z"}],
			"signposts": [], "disclaimerKey": "gb"
		});
		let plan: GoalPlanView = serde_json::from_value(body).unwrap();
		assert_eq!(plan.kind, LifeGoalKind::Travel);
		assert_eq!(plan.spending_questions[0].enjoys, Some(true));
		assert_eq!(plan.months_at_current_pace, Some(8));
		assert_eq!(plan.sources[0].grade, "primary");
	}
}
