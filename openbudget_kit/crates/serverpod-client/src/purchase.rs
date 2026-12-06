//! Purchase plans for homes and cars, and the preferences that weigh them.
//!
//! Every plan is the server's arithmetic from `openbudget_core`: the app
//! only draws it. Amounts are base-currency minor units; rates are basis
//! points. A plan compares options and never picks a lender or agreement.

use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;

/// How a planned mortgage repays its capital.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MortgageRepayment {
	#[default]
	Repayment,
	InterestOnly,
	PartAndPart,
}

/// Who is buying, for property purchase tax.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HomeBuyerType {
	#[default]
	FirstTime,
	Mover,
	Additional,
}

/// How a planned car is paid for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CarFinanceType {
	Cash,
	HirePurchase,
	PersonalLoan,
	Pcp,
	Lease,
}

impl CarFinanceType {
	pub const ALL: [Self; 5] = [
		Self::Cash,
		Self::HirePurchase,
		Self::PersonalLoan,
		Self::Pcp,
		Self::Lease,
	];

	/// The plain name a person knows it by.
	pub fn label(self) -> &'static str {
		match self {
			Self::Cash => "Cash",
			Self::HirePurchase => "Hire purchase",
			Self::PersonalLoan => "Personal loan",
			Self::Pcp => "PCP",
			Self::Lease => "Lease",
		}
	}
}

/// What a remembered preference is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LifePreferenceTopic {
	Home,
	Travel,
	Family,
	Work,
	Enjoyment,
	Security,
	Freedom,
	Other,
}

impl LifePreferenceTopic {
	pub const ALL: [Self; 8] = [
		Self::Home,
		Self::Travel,
		Self::Family,
		Self::Work,
		Self::Enjoyment,
		Self::Security,
		Self::Freedom,
		Self::Other,
	];

	pub fn label(self) -> &'static str {
		match self {
			Self::Home => "Home",
			Self::Travel => "Getting around",
			Self::Family => "Family",
			Self::Work => "Work",
			Self::Enjoyment => "Enjoyment",
			Self::Security => "Security",
			Self::Freedom => "Freedom",
			Self::Other => "Other",
		}
	}
}

/// A home and mortgage to plan. `None` fields fall back to the ledger or
/// to typical market rates on the server.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomePlanRequest {
	pub price_minor: i64,
	pub deposit_minor: i64,
	pub term_months: i32,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub initial_rate_bps: Option<i32>,
	pub initial_months: i32,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reversion_rate_bps: Option<i32>,
	pub repayment: MortgageRepayment,
	pub buyer_type: HomeBuyerType,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub tax_region: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub market_region: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub growth_bps: Option<i32>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub legal_fees_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub monthly_running_costs_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub monthly_rent_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub cash_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub monthly_take_home_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub gross_annual_income_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub months: Option<i32>,
}

/// One way of paying for a car, as the quote states it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarOptionInput {
	pub label: String,
	#[serde(rename = "type")]
	pub kind: CarFinanceType,
	pub price_minor: i64,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub deposit_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub apr_bps: Option<i32>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub term_months: Option<i32>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub final_payment_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub monthly_rental_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub hand_back: Option<bool>,
}

/// A reason the person gives for a purchase.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseReasonInput {
	pub topic: LifePreferenceTopic,
	pub label: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub monthly_value_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub importance: Option<i32>,
}

/// A car to plan, each way of paying for it compared.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarPlanRequest {
	pub options: Vec<CarOptionInput>,
	pub used: bool,
	pub horizon_months: i32,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub insurance_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub fuel_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub reasons: Option<Vec<PurchaseReasonInput>>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub alternative_monthly_cost_minor: Option<i64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub what_if_option: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanCheckView {
	pub id: String,
	/// `met`, `notMet` or `unknown`.
	pub status: String,
	pub actual: Option<i64>,
	pub target: i64,
	pub gap_minor: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EquityPointView {
	pub year: i32,
	pub value_minor: i64,
	pub balance_minor: i64,
	pub equity_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrowthCaseView {
	pub id: String,
	pub annual_growth_bps: i32,
	pub years: Vec<EquityPointView>,
	pub first_negative_equity_year: Option<i32>,
	pub rent_buy_break_even_year: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RentBuyPointView {
	pub year: i32,
	pub buy_wealth_minor: i64,
	pub rent_wealth_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HousePriceTrendView {
	pub region_slug: String,
	pub region_name: String,
	pub month: String,
	pub average_price_minor: i64,
	pub annual_change_bps: i32,
	pub first_time_buyer_average_minor: Option<i64>,
	pub source_url: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanMonthView {
	pub month: i32,
	pub baseline_cash_minor: i64,
	pub scenario_cash_minor: i64,
	pub baseline_net_worth_minor: i64,
	pub scenario_net_worth_minor: i64,
	pub asset_minor: i64,
	pub liability_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanCutView {
	pub name: String,
	pub envelope_id: Option<String>,
	pub monthly_minor: i64,
	pub cut_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanSourceView {
	pub id: String,
	pub title: String,
	pub url: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseWhatIfView {
	pub months: Vec<PlanMonthView>,
	pub surplus_now_minor: i64,
	pub surplus_after_minor: i64,
	pub shortfall_minor: i64,
	pub cuts: Vec<PlanCutView>,
	pub cuts_cover_shortfall: bool,
	pub income_needed_minor: i64,
	pub first_month_cash_below_zero: Option<i32>,
	pub baseline_notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomePlanView {
	pub currency_code: String,
	pub loan_minor: i64,
	pub ltv_bps: i32,
	pub ltv_band_bps: Option<i32>,
	pub deposit_for_lower_band_minor: Option<i64>,
	pub initial_rate_bps: i32,
	pub rate_is_typical: bool,
	pub reversion_rate_bps: i32,
	pub initial_payment_minor: i64,
	pub reversion_payment_minor: Option<i64>,
	pub interest_only_payment_minor: i64,
	pub total_interest_minor: i64,
	pub balance_at_end_minor: i64,
	pub months_to_own: Option<i32>,
	pub property_tax_minor: Option<i64>,
	pub buying_costs_minor: i64,
	pub upfront_cash_minor: i64,
	pub monthly_owning_minor: i64,
	pub stressed_payment_minor: i64,
	pub loan_to_income_hundredths: Option<i32>,
	pub checks: Vec<PlanCheckView>,
	pub months_until_cash_ready: Option<i32>,
	pub growth_cases: Vec<GrowthCaseView>,
	pub rent_vs_buy: Vec<RentBuyPointView>,
	pub market_trend: Option<HousePriceTrendView>,
	pub what_if: PurchaseWhatIfView,
	pub assumptions: Vec<String>,
	pub sources: Vec<PlanSourceView>,
	pub signposts: Vec<PlanSourceView>,
	pub disclaimer_key: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CarOptionView {
	pub label: String,
	#[serde(rename = "type")]
	pub kind: CarFinanceType,
	pub owns: bool,
	pub monthly_payment_minor: i64,
	pub upfront_minor: i64,
	pub payments_minor: i64,
	pub final_payment_minor: i64,
	pub interest_minor: i64,
	pub running_minor: i64,
	pub value_at_end_minor: i64,
	pub balance_at_end_minor: i64,
	pub net_cost_minor: i64,
	pub net_monthly_cost_minor: i64,
	pub extra_over_alternative_minor: Option<i64>,
	pub value_by_year: Vec<i64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeighedReasonView {
	pub topic: LifePreferenceTopic,
	pub label: String,
	pub importance: i32,
	pub from_preference: bool,
	pub monthly_value_minor: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CarPlanView {
	pub currency_code: String,
	pub horizon_months: i32,
	pub options: Vec<CarOptionView>,
	pub reasons: Vec<WeighedReasonView>,
	pub alternative_monthly_cost_minor: Option<i64>,
	pub stated_monthly_value_minor: i64,
	pub what_if_label: String,
	pub what_if: PurchaseWhatIfView,
	pub assumptions: Vec<String>,
	pub sources: Vec<PlanSourceView>,
	pub signposts: Vec<PlanSourceView>,
	pub disclaimer_key: String,
}

/// Something the person told OpenBudget matters to them.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifePreference {
	pub id: Option<String>,
	pub entity_id: String,
	pub topic: LifePreferenceTopic,
	pub statement: String,
	pub importance: i32,
}

impl Client {
	/// Plans a home and mortgage against the entity's money.
	pub async fn plan_home(
		&self,
		token: &str,
		entity_id: &str,
		request: &HomePlanRequest,
	) -> Result<HomePlanView, Error> {
		self.call(
			"purchase",
			"planHome",
			&serde_json::json!({"entityId": entity_id, "request": request}),
			Some(token),
		)
		.await
	}

	/// Costs one to five ways of paying for a car.
	pub async fn plan_car(
		&self,
		token: &str,
		entity_id: &str,
		request: &CarPlanRequest,
	) -> Result<CarPlanView, Error> {
		self.call(
			"purchase",
			"planCar",
			&serde_json::json!({"entityId": entity_id, "request": request}),
			Some(token),
		)
		.await
	}

	/// The latest UK House Price Index for a region slug.
	pub async fn house_price_trend(
		&self,
		token: &str,
		region_slug: &str,
	) -> Result<HousePriceTrendView, Error> {
		self.call(
			"purchase",
			"housePriceTrend",
			&serde_json::json!({"regionSlug": region_slug}),
			Some(token),
		)
		.await
	}

	pub async fn list_preferences(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<LifePreference>, Error> {
		self.call(
			"purchase",
			"listPreferences",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Adds a preference, or changes the one named by `id`.
	pub async fn save_preference(
		&self,
		token: &str,
		entity_id: &str,
		topic: LifePreferenceTopic,
		statement: &str,
		importance: i32,
		id: Option<&str>,
	) -> Result<LifePreference, Error> {
		self.call(
			"purchase",
			"savePreference",
			&serde_json::json!({
				"entityId": entity_id,
				"topic": topic,
				"statement": statement,
				"importance": importance,
				"id": id,
			}),
			Some(token),
		)
		.await
	}

	pub async fn delete_preference(
		&self,
		token: &str,
		entity_id: &str,
		id: &str,
	) -> Result<(), Error> {
		self.call(
			"purchase",
			"deletePreference",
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
	fn home_request_skips_what_the_ledger_fills() {
		let request = HomePlanRequest {
			price_minor: 25_000_000,
			deposit_minor: 1_250_000,
			term_months: 300,
			initial_months: 24,
			repayment: MortgageRepayment::InterestOnly,
			buyer_type: HomeBuyerType::FirstTime,
			tax_region: Some("GB-ENG".into()),
			..HomePlanRequest::default()
		};
		let json = serde_json::to_value(&request).unwrap();
		assert_eq!(json["repayment"], "interestOnly");
		assert_eq!(json["buyerType"], "firstTime");
		assert_eq!(json["taxRegion"], "GB-ENG");
		assert!(json.get("initialRateBps").is_none());
		assert!(json.get("cashMinor").is_none());
	}

	#[test]
	fn car_option_sends_its_type_by_name() {
		let option = CarOptionInput {
			label: "PCP".into(),
			kind: CarFinanceType::Pcp,
			price_minor: 2_000_000,
			deposit_minor: Some(200_000),
			apr_bps: Some(990),
			term_months: Some(48),
			final_payment_minor: Some(800_000),
			monthly_rental_minor: None,
			hand_back: None,
		};
		let json = serde_json::to_value(&option).unwrap();
		assert_eq!(json["type"], "pcp");
		assert_eq!(json["finalPaymentMinor"], 800_000);
	}

	#[test]
	fn reads_a_car_plan_with_server_class_names() {
		let body = serde_json::json!({
			"__className__": "CarPlanView",
			"currencyCode": "GBP",
			"horizonMonths": 48,
			"options": [{
				"__className__": "CarOptionView",
				"label": "Cash", "type": "cash", "owns": true,
				"monthlyPaymentMinor": 0, "upfrontMinor": 2_000_000,
				"paymentsMinor": 0, "finalPaymentMinor": 0, "interestMinor": 0,
				"runningMinor": 768_000, "valueAtEndMinor": 900_000,
				"balanceAtEndMinor": 0, "netCostMinor": 1_868_000,
				"netMonthlyCostMinor": 38_916, "valueByYear": [2_000_000, 1_466_000]
			}],
			"reasons": [{"topic": "enjoyment", "label": "Weekend drives",
				"importance": 5, "fromPreference": true}],
			"statedMonthlyValueMinor": 0,
			"whatIfLabel": "Cash",
			"whatIf": {
				"months": [{"month": 0, "baselineCashMinor": 1, "scenarioCashMinor": 0,
					"baselineNetWorthMinor": 1, "scenarioNetWorthMinor": 1,
					"assetMinor": 0, "liabilityMinor": 0}],
				"surplusNowMinor": 1, "surplusAfterMinor": 0, "shortfallMinor": 0,
				"cuts": [], "cutsCoverShortfall": true, "incomeNeededMinor": 0,
				"baselineNotes": []
			},
			"assumptions": ["Illustration"],
			"sources": [], "signposts": [], "disclaimerKey": "gb"
		});
		let plan: CarPlanView = serde_json::from_value(body).unwrap();
		assert_eq!(plan.options[0].kind, CarFinanceType::Cash);
		assert!(plan.reasons[0].from_preference);
		assert_eq!(plan.what_if.months.len(), 1);
		assert!(plan.alternative_monthly_cost_minor.is_none());
	}
}
