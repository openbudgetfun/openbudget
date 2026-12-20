//! UK rates for 2025/26 and 2026/27, and the calculators that read them.
//!
//! Ported unchanged from the earlier server's GB pack (verified 4 November
//! 2026). Each year is its own row; a later year is a new row, never an edit.

use chrono::NaiveDate;

use crate::tax::model::TaxBandSlice;
use crate::tax::model::TaxEvidenceGrade;
use crate::tax::model::TaxEvidenceGrade::Inferred;
use crate::tax::model::TaxEvidenceGrade::Primary;
use crate::tax::model::TaxEvidenceGrade::Secondary;
use crate::tax::model::TaxFigure;
use crate::tax::model::TaxFigureUnit;
use crate::tax::model::TaxRuleCaveat;
use crate::tax::model::TaxRuleSet;
use crate::tax::model::TaxSection::CompanyReturn;
use crate::tax::model::TaxSection::FilingCalendar;
use crate::tax::model::TaxSection::IndirectTax;
use crate::tax::model::TaxSection::Payroll;
use crate::tax::model::TaxSection::PersonalReturn;
use crate::tax::model::TaxSection::SelfEmployment;
use crate::tax::model::caveat;
use crate::tax::model::ymd;
use crate::tax::pack::TaxBand;
use crate::tax::pack::apply_tax_bands;
use crate::tax::pack::sum_band_tax;
use crate::tax::profile::GbStudentLoanPlan;

const POUND: i64 = 100;

#[derive(Clone, Copy, Debug)]
pub struct GbStudentLoanTerms {
	pub threshold_minor: Option<i64>,
	pub rate_basis_points: i64,
}

impl GbStudentLoanTerms {
	/// 9% (6%) above the threshold, rounded down to whole pounds.
	pub fn repayment_on(&self, income_minor: i64) -> i64 {
		let Some(threshold) = self.threshold_minor else {
			return 0;
		};
		if income_minor <= threshold {
			return 0;
		}
		let repayment = (income_minor - threshold) * self.rate_basis_points / 10_000;
		repayment - repayment.rem_euclid(POUND)
	}
}

#[derive(Clone, Debug)]
pub struct GbTaxYearRates {
	pub start_year: i32,
	pub label: &'static str,
	pub personal_allowance_minor: i64,
	pub personal_allowance_income_limit_minor: i64,
	pub ruk_bands: Vec<TaxBand>,
	pub scottish_bands: Vec<TaxBand>,
	pub savings_bands: Vec<TaxBand>,
	pub dividend_bands: Vec<TaxBand>,
	pub basic_rate_limit_minor: i64,
	pub higher_rate_limit_minor: i64,
	pub starting_rate_for_savings_minor: i64,
	pub personal_savings_allowance_basic_minor: i64,
	pub personal_savings_allowance_higher_minor: i64,
	pub dividend_allowance_minor: i64,
	pub capital_gains_annual_exempt_amount_minor: i64,
	pub capital_gains_basic_rate_basis_points: i64,
	pub capital_gains_higher_rate_basis_points: i64,
	pub class2_small_profits_threshold_minor: i64,
	pub class2_weekly_rate_minor: i64,
	pub class4_lower_profits_limit_minor: i64,
	pub class4_upper_profits_limit_minor: i64,
	pub class4_lower_rate_basis_points: i64,
	pub class4_upper_rate_basis_points: i64,
	pub class1_lower_earnings_limit_minor: i64,
	pub class1_primary_threshold_minor: i64,
	pub class1_secondary_threshold_minor: i64,
	pub class1_upper_earnings_limit_minor: i64,
	pub class1_employee_rate_basis_points: i64,
	pub class1_employee_upper_rate_basis_points: i64,
	pub class1_employer_rate_basis_points: i64,
	pub employment_allowance_minor: i64,
	pub student_loans: Vec<(GbStudentLoanPlan, GbStudentLoanTerms)>,
	pub trading_allowance_minor: i64,
	pub payments_on_account_minimum_minor: i64,
	pub payments_on_account_collected_share_percent: i64,
	pub payments_on_account_instalment_share_percent: i64,
	pub student_loan_unearned_income_threshold_minor: i64,
	pub pension_relief_at_source_basic_rate_basis_points: i64,
	pub annual_investment_allowance_cap_minor: i64,
	pub full_expensing_rate_basis_points: i64,
	pub special_rate_first_year_allowance_basis_points: i64,
	pub corporation_tax_small_profits_rate_basis_points: i64,
	pub corporation_tax_main_rate_basis_points: i64,
	pub corporation_tax_lower_limit_minor: i64,
	pub corporation_tax_upper_limit_minor: i64,
	pub corporation_tax_marginal_relief_basis_points: i64,
	pub vat_registration_threshold_minor: i64,
	pub vat_standard_rate_basis_points: i64,
	pub isa_allowance_minor: i64,
	pub pension_annual_allowance_minor: i64,
}

impl GbTaxYearRates {
	/// Lose £1 of allowance per £2 over the limit, in whole pounds.
	pub fn personal_allowance_for(&self, adjusted_net_income_minor: i64) -> i64 {
		if adjusted_net_income_minor <= self.personal_allowance_income_limit_minor {
			return self.personal_allowance_minor;
		}
		let excess = adjusted_net_income_minor - self.personal_allowance_income_limit_minor;
		let reduction = (excess / (2 * POUND)) * POUND;
		(self.personal_allowance_minor - reduction).max(0)
	}

	pub fn student_loan(&self, plan: GbStudentLoanPlan) -> Option<GbStudentLoanTerms> {
		self.student_loans
			.iter()
			.find(|(p, _)| *p == plan)
			.map(|(_, t)| *t)
	}

	pub fn additional_rate_basis_points(&self) -> i64 {
		self.ruk_bands.last().map_or(0, |b| b.rate_basis_points)
	}
}

fn ruk_bands() -> Vec<TaxBand> {
	vec![
		TaxBand::new("Basic rate", 2000, Some(37_700 * POUND)),
		TaxBand::new("Higher rate", 4000, Some(125_140 * POUND)),
		TaxBand::new("Additional rate", 4500, None),
	]
}

fn scottish_bands(starter: i64, basic: i64) -> Vec<TaxBand> {
	vec![
		TaxBand::new("Starter rate", 1900, Some(starter * POUND)),
		TaxBand::new("Basic rate", 2000, Some(basic * POUND)),
		TaxBand::new("Intermediate rate", 2100, Some(31_092 * POUND)),
		TaxBand::new("Higher rate", 4200, Some(62_430 * POUND)),
		TaxBand::new("Advanced rate", 4500, Some(125_140 * POUND)),
		TaxBand::new("Top rate", 4800, None),
	]
}

fn dividend_bands(basic: i64, higher: i64) -> Vec<TaxBand> {
	vec![
		TaxBand::new("Dividend basic rate", basic, Some(37_700 * POUND)),
		TaxBand::new("Dividend higher rate", higher, Some(125_140 * POUND)),
		TaxBand::new("Dividend additional rate", 3935, None),
	]
}

fn shared(start_year: i32, label: &'static str) -> GbTaxYearRates {
	GbTaxYearRates {
		start_year,
		label,
		personal_allowance_minor: 12_570 * POUND,
		personal_allowance_income_limit_minor: 100_000 * POUND,
		ruk_bands: ruk_bands(),
		scottish_bands: Vec::new(),
		savings_bands: ruk_bands(),
		dividend_bands: Vec::new(),
		basic_rate_limit_minor: 37_700 * POUND,
		higher_rate_limit_minor: 125_140 * POUND,
		starting_rate_for_savings_minor: 5_000 * POUND,
		personal_savings_allowance_basic_minor: 1_000 * POUND,
		personal_savings_allowance_higher_minor: 500 * POUND,
		dividend_allowance_minor: 500 * POUND,
		capital_gains_annual_exempt_amount_minor: 3_000 * POUND,
		capital_gains_basic_rate_basis_points: 1800,
		capital_gains_higher_rate_basis_points: 2400,
		class2_small_profits_threshold_minor: 0,
		class2_weekly_rate_minor: 0,
		class4_lower_profits_limit_minor: 12_570 * POUND,
		class4_upper_profits_limit_minor: 50_270 * POUND,
		class4_lower_rate_basis_points: 600,
		class4_upper_rate_basis_points: 200,
		class1_lower_earnings_limit_minor: 0,
		class1_primary_threshold_minor: 12_570 * POUND,
		class1_secondary_threshold_minor: 5_000 * POUND,
		class1_upper_earnings_limit_minor: 50_270 * POUND,
		class1_employee_rate_basis_points: 800,
		class1_employee_upper_rate_basis_points: 200,
		class1_employer_rate_basis_points: 1500,
		employment_allowance_minor: 10_500 * POUND,
		student_loans: Vec::new(),
		trading_allowance_minor: 1_000 * POUND,
		payments_on_account_minimum_minor: 1_000 * POUND,
		payments_on_account_collected_share_percent: 80,
		payments_on_account_instalment_share_percent: 50,
		student_loan_unearned_income_threshold_minor: 2_000 * POUND,
		pension_relief_at_source_basic_rate_basis_points: 2000,
		annual_investment_allowance_cap_minor: 1_000_000 * POUND,
		full_expensing_rate_basis_points: 10_000,
		special_rate_first_year_allowance_basis_points: 5000,
		corporation_tax_small_profits_rate_basis_points: 1900,
		corporation_tax_main_rate_basis_points: 2500,
		corporation_tax_lower_limit_minor: 50_000 * POUND,
		corporation_tax_upper_limit_minor: 250_000 * POUND,
		corporation_tax_marginal_relief_basis_points: 150,
		vat_registration_threshold_minor: 90_000 * POUND,
		vat_standard_rate_basis_points: 2000,
		isa_allowance_minor: 20_000 * POUND,
		pension_annual_allowance_minor: 60_000 * POUND,
	}
}

fn loan(threshold_pounds: Option<i64>, rate: i64) -> GbStudentLoanTerms {
	GbStudentLoanTerms {
		threshold_minor: threshold_pounds.map(|p| p * POUND),
		rate_basis_points: rate,
	}
}

fn rates_2025() -> GbTaxYearRates {
	GbTaxYearRates {
		scottish_bands: scottish_bands(2_827, 14_921),
		dividend_bands: dividend_bands(875, 3375),
		class2_small_profits_threshold_minor: 6_845 * POUND,
		class2_weekly_rate_minor: 350,
		class1_lower_earnings_limit_minor: 6_500 * POUND,
		student_loans: vec![
			(GbStudentLoanPlan::Plan1, loan(Some(26_065), 900)),
			(GbStudentLoanPlan::Plan2, loan(Some(28_470), 900)),
			(GbStudentLoanPlan::Plan4, loan(Some(32_745), 900)),
			(GbStudentLoanPlan::Plan5, loan(None, 900)),
			(GbStudentLoanPlan::Postgraduate, loan(Some(21_000), 600)),
		],
		..shared(2025, "2025/26")
	}
}

fn rates_2026() -> GbTaxYearRates {
	GbTaxYearRates {
		scottish_bands: scottish_bands(3_967, 16_956),
		dividend_bands: dividend_bands(1075, 3575),
		class2_small_profits_threshold_minor: 7_105 * POUND,
		class2_weekly_rate_minor: 365,
		class1_lower_earnings_limit_minor: 6_708 * POUND,
		student_loans: vec![
			(GbStudentLoanPlan::Plan1, loan(Some(26_900), 900)),
			(GbStudentLoanPlan::Plan2, loan(Some(29_385), 900)),
			(GbStudentLoanPlan::Plan4, loan(Some(33_795), 900)),
			(GbStudentLoanPlan::Plan5, loan(Some(25_000), 900)),
			(GbStudentLoanPlan::Postgraduate, loan(Some(21_000), 600)),
		],
		..shared(2026, "2026/27")
	}
}

pub const GB_SUPPORTED_START_YEARS: [i32; 2] = [2025, 2026];

pub fn gb_rates(start_year: i32) -> Option<GbTaxYearRates> {
	match start_year {
		2025 => Some(rates_2025()),
		2026 => Some(rates_2026()),
		_ => None,
	}
}

pub fn gb_rules_verified_on() -> NaiveDate {
	ymd(2026, 11, 4)
}

pub const GB_RATE_SOURCES: [&str; 34] = [
	"https://www.gov.uk/income-tax-rates",
	"https://www.gov.uk/government/publications/rates-and-allowances-income-tax/income-tax-rates-and-allowances-current-and-past",
	"https://www.gov.uk/scottish-income-tax",
	"https://www.gov.uk/scottish-income-tax/2025-to-2026-tax-year",
	"https://www.gov.uk/tax-on-dividends",
	"https://www.gov.uk/apply-tax-free-interest-on-savings/how-much-is-tax-free",
	"https://www.gov.uk/guidance/capital-gains-tax-rates-and-allowances",
	"https://www.gov.uk/government/publications/rates-and-allowances-national-insurance-contributions/rates-and-allowances-national-insurance-contributions",
	"https://www.gov.uk/self-employed-national-insurance-rates",
	"https://www.gov.uk/guidance/rates-and-thresholds-for-employers-2025-to-2026",
	"https://www.gov.uk/guidance/rates-and-thresholds-for-employers-2026-to-2027",
	"https://www.gov.uk/repaying-your-student-loan/what-you-pay",
	"https://www.gov.uk/guidance/previous-annual-repayment-thresholds",
	"https://www.gov.uk/government/publications/student-loans-a-guide-to-terms-and-conditions/student-loans-a-guide-to-terms-and-conditions-2025-to-2026",
	"https://www.gov.uk/guidance/tax-free-allowances-on-property-and-trading-income",
	"https://www.gov.uk/corporation-tax-rates",
	"https://www.gov.uk/guidance/corporation-tax-marginal-relief",
	"https://www.gov.uk/government/publications/rates-and-allowances-corporation-tax/rates-and-allowances-corporation-tax",
	"https://www.gov.uk/guidance/the-company-tax-return-guide",
	"https://www.gov.uk/vat-registration/when-to-register",
	"https://www.gov.uk/vat-rates",
	"https://www.gov.uk/capital-allowances/annual-investment-allowance",
	"https://www.gov.uk/capital-allowances/full-expensing",
	"https://www.gov.uk/capital-allowances/first-year-allowances",
	"https://www.gov.uk/government/publications/employment-allowance-more-detailed-guidance/single-director-companies-and-employment-allowance-further-employer-guidance",
	"https://www.gov.uk/tax-on-your-private-pension/annual-allowance",
	"https://www.gov.uk/tax-on-your-private-pension/pension-tax-relief",
	"https://www.gov.uk/government/publications/rates-and-allowances-pension-schemes/pension-schemes-rates",
	"https://www.gov.uk/individual-savings-accounts",
	"https://www.gov.uk/guidance/manage-isa-subscriptions-for-your-investors",
	"https://www.gov.uk/government/publications/changes-to-tax-rates-for-property-savings-dividend-income/changes-to-tax-rates-for-property-savings-dividend-income",
	"https://www.gov.uk/understand-self-assessment-bill/payments-on-account",
	"https://www.gov.uk/self-assessment-tax-returns/deadlines",
	"https://www.gov.uk/government/publications/self-assessment-self-employment-full-sa103f",
];

pub fn gb_figures_for(rates: &GbTaxYearRates) -> Vec<TaxFigure> {
	use TaxFigureUnit::CurrencyMinor;
	use TaxFigureUnit::RateBasisPoints;
	let verified_on = gb_rules_verified_on();
	let figure = |id, value, unit, source| TaxFigure {
		id,
		value,
		unit,
		source,
		grade: TaxEvidenceGrade::Primary,
		verified_on,
	};
	const RATES: &str = "https://www.gov.uk/income-tax-rates";
	vec![
		figure(
			"personalAllowance",
			rates.personal_allowance_minor,
			CurrencyMinor,
			RATES,
		),
		figure(
			"personalAllowanceTaperThreshold",
			rates.personal_allowance_income_limit_minor,
			CurrencyMinor,
			RATES,
		),
		figure(
			"basicRateLimit",
			rates.basic_rate_limit_minor,
			CurrencyMinor,
			RATES,
		),
		figure(
			"higherRateLimit",
			rates.higher_rate_limit_minor,
			CurrencyMinor,
			RATES,
		),
		figure(
			"additionalRate",
			rates.additional_rate_basis_points(),
			RateBasisPoints,
			RATES,
		),
		figure(
			"dividendAllowance",
			rates.dividend_allowance_minor,
			CurrencyMinor,
			"https://www.gov.uk/tax-on-dividends",
		),
		figure(
			"capitalGainsAnnualExemptAmount",
			rates.capital_gains_annual_exempt_amount_minor,
			CurrencyMinor,
			"https://www.gov.uk/guidance/capital-gains-tax-rates-and-allowances",
		),
		figure(
			"tradingAllowance",
			rates.trading_allowance_minor,
			CurrencyMinor,
			"https://www.gov.uk/guidance/tax-free-allowances-on-property-and-trading-income",
		),
		figure(
			"class2WeeklyRate",
			rates.class2_weekly_rate_minor,
			CurrencyMinor,
			"https://www.gov.uk/self-employed-national-insurance-rates",
		),
		figure(
			"vatRegistrationThreshold",
			rates.vat_registration_threshold_minor,
			CurrencyMinor,
			"https://www.gov.uk/vat-registration/when-to-register",
		),
		figure(
			"vatStandardRate",
			rates.vat_standard_rate_basis_points,
			RateBasisPoints,
			"https://www.gov.uk/vat-rates",
		),
		figure(
			"annualInvestmentAllowance",
			rates.annual_investment_allowance_cap_minor,
			CurrencyMinor,
			"https://www.gov.uk/capital-allowances/annual-investment-allowance",
		),
		figure(
			"corporationTaxMainRate",
			rates.corporation_tax_main_rate_basis_points,
			RateBasisPoints,
			"https://www.gov.uk/corporation-tax-rates",
		),
		figure(
			"corporationTaxSmallProfitsRate",
			rates.corporation_tax_small_profits_rate_basis_points,
			RateBasisPoints,
			"https://www.gov.uk/corporation-tax-rates",
		),
		figure(
			"isaAllowance",
			rates.isa_allowance_minor,
			CurrencyMinor,
			"https://www.gov.uk/individual-savings-accounts",
		),
		figure(
			"pensionAnnualAllowance",
			rates.pension_annual_allowance_minor,
			CurrencyMinor,
			"https://www.gov.uk/tax-on-your-private-pension/annual-allowance",
		),
	]
}

pub fn gb_rule_caveats() -> Vec<TaxRuleCaveat> {
	let jan27 = ymd(2027, 1, 30);
	let dec26 = ymd(2026, 12, 1);
	let apr27 = ymd(2027, 4, 5);
	vec![
		caveat(
			"gb.announced-2027-changes",
			"Savings and property rates of 24, 44 and 49 per cent from April 2027, a 3,000 pound trading allowance, a 500,000 pound BADR limit and several 2027/28 allowances are announced but not yet law.",
			Primary,
			jan27,
			&[PersonalReturn, SelfEmployment],
			&[],
			true,
		),
		caveat(
			"gb.sa-forms-2025-26",
			"Return box numbers follow the 2025/26 Self Assessment forms; the 2026/27 forms appear from April 2027 and may renumber them.",
			Primary,
			ymd(2027, 4, 30),
			&[PersonalReturn, SelfEmployment, FilingCalendar],
			&[],
			false,
		),
		caveat(
			"gb.welsh-and-scottish-2027",
			"The Welsh rate table and the 2027/28 Scottish property and savings rates were not researched; the pack applies rUK rates outside Scotland.",
			Inferred,
			jan27,
			&[PersonalReturn],
			&[],
			false,
		),
		caveat(
			"gb.student-loan-unearned-threshold",
			"The student-loan repayment base counts unearned income only above a threshold whose exact SA110 working-sheet mechanics need confirmation.",
			Inferred,
			jan27,
			&[],
			&["studentLoans"],
			false,
		),
		caveat(
			"gb.hmrc-rounding-inferences",
			"HMRC does not publish its per-slice rounding, the exact adjusted net income definition or the HICBC rounding convention, so the pack infers each from guidance.",
			Inferred,
			jan27,
			&[PersonalReturn],
			&[],
			false,
		),
		caveat(
			"gb.class4-annual-maximum",
			"The Class 4 maximum for people who also pay Class 1 National Insurance was not researched, so the pack does not cap Class 4.",
			Inferred,
			jan27,
			&[SelfEmployment],
			&[],
			false,
		),
		caveat(
			"gb.mtd-and-penalties",
			"Making Tax Digital thresholds, the penalty regime for a non-MTD filer and the interest day-count basis were not confirmed, and the 7.75 per cent late-payment interest rate is only dated to late 2026.",
			Secondary,
			jan27,
			&[FilingCalendar],
			&[],
			false,
		),
		caveat(
			"gb.ct-announced-allowances",
			"Budget 2026 announced a 12 per cent writing-down allowance and a 50 per cent special-rate first-year allowance; they are not law yet, and their interaction with the AIA is unstated.",
			Primary,
			dec26,
			&[CompanyReturn],
			&[],
			true,
		),
		caveat(
			"gb.ct-unmodelled-reliefs",
			"Pre-trading expenses, the full disallowable-expense list, loss relief beyond the restriction, group relief and the R&D PAYE cap step order were not sourced and are not modelled.",
			Inferred,
			dec26,
			&[CompanyReturn],
			&[],
			false,
		),
		caveat(
			"gb.ct600-boxes",
			"CT600 box references cover only the boxes the research read; boxes 170 and 205 that filings use were not in the research notes.",
			Inferred,
			dec26,
			&[CompanyReturn],
			&[],
			false,
		),
		caveat(
			"gb.ct-associates-and-distributions",
			"Whether dormant associates count in the associates divisor, the leap-year days denominator and exempt-distribution treatment are not confirmed.",
			Inferred,
			dec26,
			&[CompanyReturn],
			&[],
			false,
		),
		caveat(
			"gb.companies-house-deadlines",
			"The nine-month Companies House accounts deadline (21 months for first accounts) is user-stated, and the accounting reference date rules were not read.",
			Inferred,
			dec26,
			&[FilingCalendar],
			&[],
			false,
		),
		caveat(
			"gb.vat-mechanics",
			"VAT registration timing, the partial exemption de minimis, fuel scale charges, bad debt relief timing, blocked VAT in box 7 and box 6 to 9 rounding follow Notices that were read only in part.",
			Inferred,
			apr27,
			&[IndirectTax],
			&[],
			false,
		),
		caveat(
			"gb.vat-rates-and-schemes",
			"The effective date of the 3 and 10 per cent VAT late-payment rates differs between GOV.UK and secondary summaries, and the flat-rate sector table stored in the research is only partial.",
			Secondary,
			apr27,
			&[IndirectTax],
			&[],
			false,
		),
		caveat(
			"gb.payroll-spec-gaps",
			"HMRC publishes no vectors for the 50 per cent regulatory limit, payrolled benefits, negative pay or week 53, and the per-band NIC truncation and half-down rounding were inferred from test data.",
			Inferred,
			apr27,
			&[Payroll],
			&[],
			false,
		),
		caveat(
			"gb.payroll-admin",
			"RTI field-level rules, P45 handling, National Living Wage figures, the SMP recovery rate (sources differ between 108.5 and 109 per cent), SSP criteria and auto-enrolment details were not sourced.",
			Secondary,
			apr27,
			&[Payroll],
			&[],
			false,
		),
	]
}

pub fn gb_rule_set(start_year: i32) -> Option<TaxRuleSet> {
	let rates = gb_rates(start_year)?;
	let mut set = TaxRuleSet::new(
		start_year,
		1,
		gb_rules_verified_on(),
		GB_RATE_SOURCES.iter().map(|s| (*s).to_string()).collect(),
	)
	.with_figures(gb_figures_for(&rates));
	set.caveats = gb_rule_caveats();
	Some(set)
}

/// Income tax on the stack: non-savings, then savings, then dividends.
#[derive(Clone, Debug)]
pub struct GbIncomeTaxComputation {
	pub total_income_minor: i64,
	pub adjusted_net_income_minor: i64,
	pub personal_allowance_minor: i64,
	pub taxable_income_minor: i64,
	pub taxable_non_savings_minor: i64,
	pub taxable_savings_minor: i64,
	pub taxable_dividends_minor: i64,
	pub non_savings_slices: Vec<TaxBandSlice>,
	pub savings_slices: Vec<TaxBandSlice>,
	pub dividend_slices: Vec<TaxBandSlice>,
}

impl GbIncomeTaxComputation {
	pub fn non_savings_tax_minor(&self) -> i64 {
		sum_band_tax(&self.non_savings_slices)
	}

	pub fn savings_tax_minor(&self) -> i64 {
		sum_band_tax(&self.savings_slices)
	}

	pub fn dividend_tax_minor(&self) -> i64 {
		sum_band_tax(&self.dividend_slices)
	}

	pub fn total_tax_minor(&self) -> i64 {
		self.non_savings_tax_minor() + self.savings_tax_minor() + self.dividend_tax_minor()
	}
}

fn zero_slice(label: &str, base: i64) -> TaxBandSlice {
	TaxBandSlice {
		label: label.to_string(),
		base_minor: base,
		rate_basis_points: 0,
		tax_minor: 0,
	}
}

pub fn compute_gb_income_tax(
	rates: &GbTaxYearRates,
	scottish_taxpayer: bool,
	non_savings_minor: i64,
	savings_minor: i64,
	dividends_minor: i64,
	pension_contributions_minor: i64,
	gift_aid_minor: i64,
) -> GbIncomeTaxComputation {
	let mut non_savings = non_savings_minor;
	let mut savings = savings_minor;
	let mut dividends = dividends_minor;
	// A trading loss is set against savings, then dividends, of the year.
	if non_savings < 0 {
		let loss = -non_savings;
		let against_savings = loss.min(savings);
		savings -= against_savings;
		let against_dividends = (loss - against_savings).min(dividends);
		dividends -= against_dividends;
		non_savings = 0;
	}
	let total_income = non_savings + savings + dividends;
	let adjusted_net_income = (total_income - pension_contributions_minor - gift_aid_minor).max(0);
	let allowance = rates.personal_allowance_for(adjusted_net_income);
	let mut allowance_left = allowance;
	let non_savings_after = (non_savings - allowance_left).max(0);
	allowance_left = (allowance_left - non_savings).max(0);
	let savings_after = (savings - allowance_left).max(0);
	allowance_left = (allowance_left - savings).max(0);
	let dividends_after = (dividends - allowance_left).max(0);
	let (taxable_non_savings, taxable_savings, taxable_dividends) =
		whole_pounds(non_savings_after, savings_after, dividends_after);
	let total_taxable = taxable_non_savings + taxable_savings + taxable_dividends;
	let bands = if scottish_taxpayer {
		&rates.scottish_bands
	} else {
		&rates.ruk_bands
	};
	let non_savings_slices = apply_tax_bands(taxable_non_savings, bands, 0);
	let savings_allowance = if total_taxable > rates.higher_rate_limit_minor {
		0
	} else if total_taxable > rates.basic_rate_limit_minor {
		rates.personal_savings_allowance_higher_minor
	} else {
		rates.personal_savings_allowance_basic_minor
	};
	let starting_rate_available =
		(rates.starting_rate_for_savings_minor - taxable_non_savings).max(0);
	let starting_slice = taxable_savings.min(starting_rate_available);
	let after_starting = taxable_savings - starting_slice;
	let relief_slice = after_starting.min(savings_allowance);
	let taxed_savings = after_starting - relief_slice;
	let mut savings_slices = Vec::new();
	if starting_slice > 0 {
		savings_slices.push(zero_slice("Starting rate for savings", starting_slice));
	}
	if relief_slice > 0 {
		savings_slices.push(zero_slice("Personal Savings Allowance", relief_slice));
	}
	savings_slices.extend(apply_tax_bands(
		taxed_savings,
		&rates.savings_bands,
		taxable_non_savings + starting_slice + relief_slice,
	));
	let allowance_slice = taxable_dividends.min(rates.dividend_allowance_minor);
	let taxed_dividends = taxable_dividends - allowance_slice;
	let mut dividend_slices = Vec::new();
	if allowance_slice > 0 {
		dividend_slices.push(zero_slice("Dividend allowance", allowance_slice));
	}
	dividend_slices.extend(apply_tax_bands(
		taxed_dividends,
		&rates.dividend_bands,
		taxable_non_savings + taxable_savings + allowance_slice,
	));
	GbIncomeTaxComputation {
		total_income_minor: total_income,
		adjusted_net_income_minor: adjusted_net_income,
		personal_allowance_minor: allowance,
		taxable_income_minor: total_taxable,
		taxable_non_savings_minor: taxable_non_savings,
		taxable_savings_minor: taxable_savings,
		taxable_dividends_minor: taxable_dividends,
		non_savings_slices,
		savings_slices,
		dividend_slices,
	}
}

/// Round the taxable total down to whole pounds, taking the pence from
/// dividends first, then savings, then non-savings.
fn whole_pounds(non_savings: i64, savings: i64, dividends: i64) -> (i64, i64, i64) {
	let mut pence = (non_savings + savings + dividends).rem_euclid(100);
	if pence == 0 {
		return (non_savings, savings, dividends);
	}
	let mut take_from = |amount: i64| {
		let taken = amount.min(pence);
		pence -= taken;
		taken
	};
	let dividends = dividends - take_from(dividends);
	let savings = savings - take_from(savings);
	let non_savings = non_savings - take_from(non_savings);
	(non_savings, savings, dividends)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GbCapitalAllowanceAdditions {
	pub other_qualifying_minor: i64,
	pub new_main_rate_plant_minor: i64,
	pub new_special_rate_plant_minor: i64,
	pub car_minor: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct GbCapitalAllowances {
	pub annual_investment_allowance_minor: i64,
	pub full_expensing_minor: i64,
	pub special_rate_first_year_allowance_minor: i64,
	pub unrelieved_minor: i64,
	pub aia_cap_minor: i64,
}

impl GbCapitalAllowances {
	pub fn total_minor(&self) -> i64 {
		self.annual_investment_allowance_minor
			+ self.full_expensing_minor
			+ self.special_rate_first_year_allowance_minor
	}
}

pub fn compute_gb_capital_allowances(
	rates: &GbTaxYearRates,
	aia_cap_minor: i64,
	additions: GbCapitalAllowanceAdditions,
	company: bool,
) -> GbCapitalAllowances {
	let full_expensing = if company {
		additions.new_main_rate_plant_minor * rates.full_expensing_rate_basis_points / 10_000
	} else {
		0
	};
	let special_rate_fya = if company {
		additions.new_special_rate_plant_minor
			* rates.special_rate_first_year_allowance_basis_points
			/ 10_000
	} else {
		0
	};
	let aia_qualifying = if company {
		additions.other_qualifying_minor
	} else {
		additions.other_qualifying_minor
			+ additions.new_main_rate_plant_minor
			+ additions.new_special_rate_plant_minor
	};
	let aia = aia_qualifying.min(aia_cap_minor);
	let unrelieved = (aia_qualifying - aia)
		+ additions.car_minor
		+ (additions.new_main_rate_plant_minor - full_expensing)
		+ (additions.new_special_rate_plant_minor - special_rate_fya);
	GbCapitalAllowances {
		annual_investment_allowance_minor: aia,
		full_expensing_minor: full_expensing,
		special_rate_first_year_allowance_minor: special_rate_fya,
		unrelieved_minor: unrelieved,
		aia_cap_minor,
	}
}

#[derive(Clone, Copy, Debug)]
pub struct GbPaymentsOnAccount {
	pub base_minor: i64,
	pub collected_share_percent: i64,
	pub required: bool,
	pub instalment_minor: i64,
	pub first_due: NaiveDate,
	pub second_due: NaiveDate,
}

impl GbPaymentsOnAccount {
	pub fn total_minor(&self) -> i64 {
		if self.required {
			self.instalment_minor * 2
		} else {
			0
		}
	}
}

pub fn compute_gb_payments_on_account(
	rates: &GbTaxYearRates,
	start_year: i32,
	income_tax_and_class4_minor: i64,
	tax_collected_at_source_minor: i64,
) -> GbPaymentsOnAccount {
	let base = (income_tax_and_class4_minor - tax_collected_at_source_minor).max(0);
	let above_collected_share = income_tax_and_class4_minor
		* (100 - rates.payments_on_account_collected_share_percent)
		<= base * 100;
	let required = base >= rates.payments_on_account_minimum_minor && above_collected_share;
	let instalment = base * rates.payments_on_account_instalment_share_percent / 100;
	GbPaymentsOnAccount {
		base_minor: base,
		collected_share_percent: if income_tax_and_class4_minor <= 0 {
			0
		} else {
			tax_collected_at_source_minor * 100 / income_tax_and_class4_minor
		},
		required,
		instalment_minor: instalment,
		first_due: ymd(start_year + 2, 1, 31),
		second_due: ymd(start_year + 2, 7, 31),
	}
}
