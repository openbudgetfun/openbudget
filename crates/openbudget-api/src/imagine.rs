//! Imagined futures: "What if I earned a million?", "What if I built my own
//! house?" and the whole budget, tax and years each would mean.
//!
//! Every figure is the server's arithmetic from `openbudget_core`: the app
//! only shows it. Amounts are base-currency minor units; rates are basis
//! points. Tax is an estimate with its assumptions, and reference figures
//! carry their sources.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;

/// What one imagined change does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImagineChangeKind {
	/// Pay becomes `amount_minor` a year before tax.
	Salary,
	/// Pay changes by `bps`; negative for less.
	Raise,
	/// `amount_minor` a month more before tax.
	ExtraIncome,
	/// No pay for `months`.
	Pause,
	/// `amount_minor` a month more spending.
	NewCost,
	/// Wants change by `bps`.
	Lifestyle,
	/// `amount_minor` once, wanted within `months`.
	BigCost,
}

/// How imagined pay is earned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImagineWorkKind {
	#[default]
	Employed,
	SelfEmployed,
}

/// One thing that is different in an imagined future.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImaginedChangeInput {
	pub kind: ImagineChangeKind,
	pub label: String,
	pub amount_minor: i64,
	pub bps: i64,
	pub start_month: i32,
	pub months: Option<i32>,
	pub work: ImagineWorkKind,
	pub essential: bool,
	pub keeps_value: bool,
}

impl ImaginedChangeInput {
	pub fn new(kind: ImagineChangeKind, label: impl Into<String>) -> Self {
		Self {
			kind,
			label: label.into(),
			amount_minor: 0,
			bps: 0,
			start_month: 0,
			months: None,
			work: ImagineWorkKind::Employed,
			essential: false,
			keeps_value: false,
		}
	}
}

/// A future to imagine: an idea's answers, changes given outright, or both.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagineRequest {
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub title: Option<String>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub idea_id: Option<String>,
	/// Idea answers by input id: money in minor units, percents in basis
	/// points, choices as an index.
	#[serde(default)]
	pub answers: BTreeMap<String, i64>,
	#[serde(default)]
	pub changes: Vec<ImaginedChangeInput>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub current_gross_annual_minor: Option<i64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub work: Option<ImagineWorkKind>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub years: Option<i32>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub growth_bps: Option<i32>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub scottish: Option<bool>,
}

/// One choice of an idea's input and the figure it stands for.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagineChoiceView {
	pub id: String,
	pub label: String,
	/// In the budget's currency, or none without a rate or a figure.
	pub amount_minor: Option<i64>,
	pub reference_minor: Option<i64>,
	pub reference_currency_code: Option<String>,
	pub source_id: Option<String>,
}

/// One figure an idea asks for.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagineInputView {
	pub id: String,
	pub label: String,
	/// `money`, `percent`, `count`, `months` or `choice`.
	pub kind: String,
	pub default_value: i64,
	pub choices: Vec<ImagineChoiceView>,
	pub hint: Option<String>,
}

/// A way to imagine a different future.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagineIdeaView {
	pub id: String,
	pub title: String,
	pub question: String,
	pub inputs: Vec<ImagineInputView>,
	pub source_ids: Vec<String>,
	pub caution: Option<String>,
}

/// A page an imagined future's figures come from.
pub type ImagineSourceView = crate::SourceView;

/// Everything the imagine screen opens with.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagineStartView {
	pub currency_code: String,
	pub country_code: String,
	pub tax_supported: bool,
	pub monthly_income_minor: i64,
	pub monthly_spending_minor: i64,
	pub cash_minor: i64,
	pub ideas: Vec<ImagineIdeaView>,
}

/// One deduction from pay, for a year.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeHomeLineView {
	pub label: String,
	/// `tax` or `contribution`.
	pub kind: String,
	pub annual_minor: i64,
}

/// Pay before tax, what comes off it and what is left, for a year.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeHomeView {
	/// Older futures supply the currency and guidance key on the enclosing view.
	pub currency_code: Option<String>,
	pub tax_year_label: String,
	pub net_annual_minor: i64,
	pub net_monthly_minor: i64,
	pub source_urls: Vec<String>,
	pub disclaimer_key: Option<String>,
	pub country_code: String,
	pub work: ImagineWorkKind,
	pub gross_annual_minor: i64,
	pub lines: Vec<TakeHomeLineView>,
	pub tax_minor: i64,
	pub contributions_minor: i64,
	pub effective_rate_bps: i64,
	pub marginal_rate_bps: i64,
	pub supported: bool,
	pub notes: Vec<String>,
}

/// One line of the month's budget, today and imagined.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImaginedBudgetLineView {
	/// `pay`, `deduction`, `otherIncome`, `takeHome`, `needs`, `wants`,
	/// `newCost`, `saving` or `leftOver`.
	pub section: String,
	pub label: String,
	pub today_minor: i64,
	pub imagined_minor: i64,
}

/// One year of today's path and the imagined one.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImaginedYearView {
	pub year: i32,
	pub today_net_worth_minor: i64,
	pub imagined_net_worth_minor: i64,
}

/// When a big cost could be met, and the pay it would take in time.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BigCostOutcomeView {
	pub label: String,
	pub amount_minor: i64,
	pub target_months: i32,
	pub month_on_todays_path: Option<i32>,
	pub month_on_imagined_path: Option<i32>,
	pub monthly_saving_needed_minor: i64,
	pub gross_annual_needed_minor: i64,
}

/// An imagined future beside today.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImaginedFutureView {
	pub title: String,
	pub idea_id: Option<String>,
	pub currency_code: String,
	pub country_code: String,
	pub changes: Vec<ImaginedChangeInput>,
	pub today_gross_annual_minor: i64,
	pub gross_estimated: bool,
	pub take_home_today: TakeHomeView,
	pub take_home_imagined: TakeHomeView,
	pub budget_month: i32,
	pub budget: Vec<ImaginedBudgetLineView>,
	pub years: Vec<ImaginedYearView>,
	pub big_costs: Vec<BigCostOutcomeView>,
	pub first_month_cash_below_zero: Option<i32>,
	pub notes: Vec<String>,
	pub sources: Vec<ImagineSourceView>,
}

impl ImaginedFutureView {
	fn section(&self, section: &str, imagined: bool) -> i64 {
		self.budget
			.iter()
			.filter(|line| line.section == section)
			.map(|line| {
				if imagined {
					line.imagined_minor
				} else {
					line.today_minor
				}
			})
			.sum()
	}

	pub fn take_home_today_minor(&self) -> i64 {
		self.section("takeHome", false)
	}

	pub fn take_home_imagined_minor(&self) -> i64 {
		self.section("takeHome", true)
	}

	pub fn left_over_today_minor(&self) -> i64 {
		self.section("leftOver", false)
	}

	pub fn left_over_imagined_minor(&self) -> i64 {
		self.section("leftOver", true)
	}
}

/// An imagined future the person kept.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImaginedScenario {
	pub id: Option<String>,
	pub entity_id: String,
	pub title: String,
	pub idea_id: Option<String>,
	pub request_json: String,
	pub take_home_monthly_minor: i64,
	pub left_over_monthly_minor: i64,
	pub currency_code: String,
}

impl ImaginedScenario {
	/// The request the future was made from, or none if it no longer reads.
	pub fn request(&self) -> Option<ImagineRequest> {
		serde_json::from_str(&self.request_json).ok()
	}
}

impl Client {
	pub async fn take_home(
		&self,
		token: &str,
		entity_id: &str,
		gross_annual_minor: i64,
		work: Option<ImagineWorkKind>,
	) -> Result<TakeHomeView, Error> {
		self.call(
			"imagine",
			"takeHome",
			&serde_json::json!({"entityId":entity_id,"grossAnnualMinor":gross_annual_minor,"work":work}),
			Some(token),
		)
		.await
	}

	/// Every idea, with choices in the budget's currency.
	pub async fn imagine_start(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<ImagineStartView, Error> {
		self.call(
			"imagine",
			"start",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Today's budget beside the future `request` imagines.
	pub async fn imagine_future(
		&self,
		token: &str,
		entity_id: &str,
		request: &ImagineRequest,
	) -> Result<ImaginedFutureView, Error> {
		self.call(
			"imagine",
			"future",
			&serde_json::json!({"entityId": entity_id, "request": request}),
			Some(token),
		)
		.await
	}

	pub async fn list_imagined(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<ImaginedScenario>, Error> {
		self.call(
			"imagine",
			"list",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Keeps an imagined future, or changes `id`.
	pub async fn save_imagined(
		&self,
		token: &str,
		entity_id: &str,
		request: &ImagineRequest,
		id: Option<&str>,
	) -> Result<ImaginedScenario, Error> {
		self.call(
			"imagine",
			"save",
			&serde_json::json!({"entityId": entity_id, "request": request, "id": id}),
			Some(token),
		)
		.await
	}

	pub async fn delete_imagined(
		&self,
		token: &str,
		entity_id: &str,
		id: &str,
	) -> Result<(), Error> {
		self.call(
			"imagine",
			"delete",
			&serde_json::json!({"entityId": entity_id, "id": id}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_request_round_trips_and_leaves_out_what_is_unset() {
		let mut request = ImagineRequest {
			idea_id: Some("raise".into()),
			..ImagineRequest::default()
		};
		request.answers.insert("raise".into(), 1_000);
		let mut change = ImaginedChangeInput::new(ImagineChangeKind::BigCost, "a cabin");
		change.amount_minor = 15_000_000;
		change.months = Some(120);
		change.keeps_value = true;
		request.changes.push(change);
		let json = serde_json::to_value(&request).unwrap();
		assert_eq!(
			json,
			serde_json::json!({
				"ideaId": "raise",
				"answers": {"raise": 1000},
				"changes": [{
					"kind": "bigCost", "label": "a cabin", "amountMinor": 15_000_000,
					"bps": 0, "startMonth": 0, "months": 120, "work": "employed",
					"essential": false, "keepsValue": true,
				}],
			})
		);
		let back: ImagineRequest = serde_json::from_value(json).unwrap();
		assert_eq!(back, request);
	}
}
