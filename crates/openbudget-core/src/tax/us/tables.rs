//! US federal figures for calendar tax years 2025 and 2026, with sources.
//!
//! A port of the earlier pack's tables. Amounts are integer cents; rates are
//! basis points. Every figure here is versioned per tax year so a later year
//! is added as new data, never by changing these rows.

use chrono::NaiveDate;

use crate::tax::model::TaxEvidenceGrade;
use crate::tax::model::TaxFigure;
use crate::tax::model::TaxFigureUnit;
use crate::tax::model::TaxRuleCaveat;
use crate::tax::model::TaxRuleSet;
use crate::tax::model::TaxSection;
use crate::tax::model::caveat;
use crate::tax::model::ymd;
use crate::tax::pack::TaxBand;
use crate::tax::pack::apply_tax_bands;
use crate::tax::pack::sum_band_tax;
use crate::tax::profile::UsFilingStatus;

/// The day the tables were last checked against their sources.
pub fn us_rules_verified_on() -> NaiveDate {
	ymd(2026, 11, 5)
}

pub const US_TAX_SOURCES: &[&str] = &[
	"https://www.irs.gov/pub/irs-drop/rp-24-40.pdf",
	"https://www.irs.gov/pub/irs-drop/rp-25-32.pdf",
	"https://www.irs.gov/pub/irs-pdf/i1040gi.pdf",
	"https://www.irs.gov/pub/irs-pdf/f1040.pdf",
	"https://www.irs.gov/pub/irs-pdf/f1040s1.pdf",
	"https://www.irs.gov/pub/irs-pdf/f1040sc.pdf",
	"https://www.irs.gov/pub/irs-pdf/f1040sse.pdf",
	"https://www.irs.gov/pub/irs-prior/f1040sse--2025.pdf",
	"https://www.irs.gov/pub/irs-pdf/f1040sa.pdf",
	"https://www.irs.gov/instructions/i1040sca",
	"https://www.irs.gov/newsroom/schedule-1-a-additional-deductions-what-to-know-about-the-new-form",
	"https://www.irs.gov/pub/irs-pdf/f8995.pdf",
	"https://www.irs.gov/pub/irs-pdf/f8995a.pdf",
	"https://www.irs.gov/pub/irs-pdf/f8959.pdf",
	"https://www.irs.gov/pub/irs-pdf/f8960.pdf",
	"https://www.irs.gov/taxtopics/tc559",
	"https://www.irs.gov/credits-deductions/individuals/child-tax-credit",
	"https://www.irs.gov/businesses/small-businesses-self-employed/questions-and-answers-for-the-additional-medicare-tax",
	"https://www.irs.gov/publications/p587",
	"https://www.irs.gov/pub/irs-pdf/p505.pdf",
	"https://www.irs.gov/publications/p560",
	"https://www.irs.gov/publications/p969",
	"https://www.irs.gov/individuals/net-investment-income-tax",
	"https://www.irs.gov/businesses/small-businesses-self-employed/self-employment-tax-social-security-and-medicare-taxes",
	"https://www.irs.gov/businesses/small-businesses-self-employed/estimated-taxes",
	"https://www.irs.gov/businesses/small-businesses-self-employed/simplified-option-for-home-office-deduction",
	"https://www.irs.gov/taxtopics/tc409",
	"https://www.irs.gov/newsroom/qualified-business-income-deduction",
	"https://www.irs.gov/retirement-plans/cola-increases-for-dollar-limitations-on-benefits-and-contributions",
	"https://www.irs.gov/pub/irs-drop/n-24-80.pdf",
	"https://www.irs.gov/pub/irs-drop/n-25-67.pdf",
	"https://www.irs.gov/newsroom/401k-limit-increases-to-24500-for-2026-ira-limit-increases-to-7500",
];

/// A value per filing status; qualifying surviving spouse shares the joint
/// figures unless a table says otherwise.
#[derive(Clone, Copy, Debug)]
pub struct ByStatus<T: Copy> {
	pub single: T,
	pub joint: T,
	pub surviving_spouse: T,
	pub separate: T,
	pub household: T,
}

impl<T: Copy> ByStatus<T> {
	pub const fn new(single: T, joint: T, separate: T, household: T) -> Self {
		Self {
			single,
			joint,
			surviving_spouse: joint,
			separate,
			household,
		}
	}

	pub fn of(&self, status: UsFilingStatus) -> T {
		match status {
			UsFilingStatus::Single => self.single,
			UsFilingStatus::MarriedFilingJointly => self.joint,
			UsFilingStatus::QualifyingSurvivingSpouse => self.surviving_spouse,
			UsFilingStatus::MarriedFilingSeparately => self.separate,
			UsFilingStatus::HeadOfHousehold => self.household,
		}
	}
}

/// One calendar year of federal figures.
#[derive(Clone, Debug)]
pub struct UsTaxYearTable {
	pub start_year: i32,
	pub ordinary_brackets: ByStatus<&'static [TaxBand]>,
	pub standard_deduction: ByStatus<i64>,
	pub long_term_capital_gains_bands: ByStatus<&'static [TaxBand]>,
	pub qualified_business_income_threshold: ByStatus<i64>,
	pub qbi_phase_in_range: ByStatus<i64>,
	pub net_investment_income_threshold: ByStatus<i64>,
	pub additional_medicare_threshold: ByStatus<i64>,
	pub salt_cap_minor: i64,
	pub salt_phase_down_threshold: i64,
	pub salt_floor_minor: i64,
	pub child_tax_credit_per_child_minor: i64,
	pub child_tax_credit_phase_out_threshold: ByStatus<i64>,
	pub other_dependent_credit_minor: i64,
	pub qualified_tips_cap_minor: i64,
	pub qualified_overtime_cap: ByStatus<i64>,
	pub vehicle_loan_interest_cap_minor: i64,
	pub senior_deduction_per_person_minor: i64,
	pub tips_overtime_phase_out_threshold: ByStatus<i64>,
	pub vehicle_loan_phase_out_threshold: ByStatus<i64>,
	pub senior_phase_out_threshold: ByStatus<i64>,
	pub social_security_wage_base_minor: i64,
	pub sep_contribution_limit_minor: i64,
	pub deferral_limit_minor: i64,
	pub ira_limit_minor: i64,
	pub hsa_self_only_limit_minor: i64,
	pub hsa_family_limit_minor: i64,
	pub qbi_minimum_deduction_minor: Option<i64>,
	pub qbi_minimum_income_minor: Option<i64>,
}

impl UsTaxYearTable {
	pub fn ordinary_brackets_for(&self, status: UsFilingStatus) -> &'static [TaxBand] {
		self.ordinary_brackets.of(status)
	}

	pub fn standard_deduction_for(&self, status: UsFilingStatus) -> i64 {
		self.standard_deduction.of(status)
	}

	pub fn long_term_capital_gains_bands_for(&self, status: UsFilingStatus) -> &'static [TaxBand] {
		self.long_term_capital_gains_bands.of(status)
	}

	pub fn qualified_business_income_threshold_for(&self, status: UsFilingStatus) -> i64 {
		self.qualified_business_income_threshold.of(status)
	}

	pub fn qbi_phase_in_range_for(&self, status: UsFilingStatus) -> i64 {
		self.qbi_phase_in_range.of(status)
	}

	pub fn net_investment_income_threshold_for(&self, status: UsFilingStatus) -> i64 {
		self.net_investment_income_threshold.of(status)
	}

	pub fn additional_medicare_threshold_for(&self, status: UsFilingStatus) -> i64 {
		self.additional_medicare_threshold.of(status)
	}

	pub fn child_tax_credit_phase_out_threshold_for(&self, status: UsFilingStatus) -> i64 {
		self.child_tax_credit_phase_out_threshold.of(status)
	}

	pub fn qualified_overtime_cap_for(&self, status: UsFilingStatus) -> i64 {
		self.qualified_overtime_cap.of(status)
	}

	pub fn tips_overtime_phase_out_threshold_for(&self, status: UsFilingStatus) -> i64 {
		self.tips_overtime_phase_out_threshold.of(status)
	}

	pub fn vehicle_loan_phase_out_threshold_for(&self, status: UsFilingStatus) -> i64 {
		self.vehicle_loan_phase_out_threshold.of(status)
	}

	pub fn senior_phase_out_threshold_for(&self, status: UsFilingStatus) -> i64 {
		self.senior_phase_out_threshold.of(status)
	}
}

const fn band(label: &'static str, rate_basis_points: i64, ceiling_minor: i64) -> TaxBand {
	TaxBand::new(label, rate_basis_points, Some(ceiling_minor))
}

const fn top(label: &'static str, rate_basis_points: i64) -> TaxBand {
	TaxBand::new(label, rate_basis_points, None)
}

const BRACKETS_2025_SINGLE: &[TaxBand] = &[
	band("10%", 1000, 1_192_500),
	band("12%", 1200, 4_847_500),
	band("22%", 2200, 10_335_000),
	band("24%", 2400, 19_730_000),
	band("32%", 3200, 25_052_500),
	band("35%", 3500, 62_635_000),
	top("37%", 3700),
];
const BRACKETS_2025_JOINT: &[TaxBand] = &[
	band("10%", 1000, 2_385_000),
	band("12%", 1200, 9_695_000),
	band("22%", 2200, 20_670_000),
	band("24%", 2400, 39_460_000),
	band("32%", 3200, 50_105_000),
	band("35%", 3500, 75_160_000),
	top("37%", 3700),
];
const BRACKETS_2025_SEPARATE: &[TaxBand] = &[
	band("10%", 1000, 1_192_500),
	band("12%", 1200, 4_847_500),
	band("22%", 2200, 10_335_000),
	band("24%", 2400, 19_730_000),
	band("32%", 3200, 25_052_500),
	band("35%", 3500, 37_580_000),
	top("37%", 3700),
];
const BRACKETS_2025_HOUSEHOLD: &[TaxBand] = &[
	band("10%", 1000, 1_700_000),
	band("12%", 1200, 6_485_000),
	band("22%", 2200, 10_335_000),
	band("24%", 2400, 19_730_000),
	band("32%", 3200, 25_050_000),
	band("35%", 3500, 62_635_000),
	top("37%", 3700),
];
const BRACKETS_2026_SINGLE: &[TaxBand] = &[
	band("10%", 1000, 1_240_000),
	band("12%", 1200, 5_040_000),
	band("22%", 2200, 10_570_000),
	band("24%", 2400, 20_177_500),
	band("32%", 3200, 25_622_500),
	band("35%", 3500, 64_060_000),
	top("37%", 3700),
];
const BRACKETS_2026_JOINT: &[TaxBand] = &[
	band("10%", 1000, 2_480_000),
	band("12%", 1200, 10_080_000),
	band("22%", 2200, 21_140_000),
	band("24%", 2400, 40_355_000),
	band("32%", 3200, 51_245_000),
	band("35%", 3500, 76_870_000),
	top("37%", 3700),
];
const BRACKETS_2026_SEPARATE: &[TaxBand] = &[
	band("10%", 1000, 1_240_000),
	band("12%", 1200, 5_040_000),
	band("22%", 2200, 10_570_000),
	band("24%", 2400, 20_177_500),
	band("32%", 3200, 25_622_500),
	band("35%", 3500, 38_435_000),
	top("37%", 3700),
];
const BRACKETS_2026_HOUSEHOLD: &[TaxBand] = &[
	band("10%", 1000, 1_770_000),
	band("12%", 1200, 6_745_000),
	band("22%", 2200, 10_570_000),
	band("24%", 2400, 20_175_000),
	band("32%", 3200, 25_620_000),
	band("35%", 3500, 64_060_000),
	top("37%", 3700),
];
const GAINS_2025_SINGLE: &[TaxBand] = &[
	band("0%", 0, 4_835_000),
	band("15%", 1500, 53_340_000),
	top("20%", 2000),
];
const GAINS_2025_JOINT: &[TaxBand] = &[
	band("0%", 0, 9_670_000),
	band("15%", 1500, 60_005_000),
	top("20%", 2000),
];
const GAINS_2025_SEPARATE: &[TaxBand] = &[
	band("0%", 0, 4_835_000),
	band("15%", 1500, 30_000_000),
	top("20%", 2000),
];
const GAINS_2025_HOUSEHOLD: &[TaxBand] = &[
	band("0%", 0, 6_475_000),
	band("15%", 1500, 56_670_000),
	top("20%", 2000),
];
const GAINS_2026_SINGLE: &[TaxBand] = &[
	band("0%", 0, 4_945_000),
	band("15%", 1500, 54_550_000),
	top("20%", 2000),
];
const GAINS_2026_JOINT: &[TaxBand] = &[
	band("0%", 0, 9_890_000),
	band("15%", 1500, 61_370_000),
	top("20%", 2000),
];
const GAINS_2026_SEPARATE: &[TaxBand] = &[
	band("0%", 0, 4_945_000),
	band("15%", 1500, 30_685_000),
	top("20%", 2000),
];
const GAINS_2026_HOUSEHOLD: &[TaxBand] = &[
	band("0%", 0, 6_620_000),
	band("15%", 1500, 57_960_000),
	top("20%", 2000),
];

const NIIT_AND_MEDICARE: ByStatus<i64> =
	ByStatus::new(20_000_000, 25_000_000, 12_500_000, 20_000_000);
const CTC_PHASE_OUT: ByStatus<i64> = ByStatus::new(20_000_000, 40_000_000, 20_000_000, 20_000_000);
const OVERTIME_CAPS: ByStatus<i64> = ByStatus::new(1_250_000, 2_500_000, 1_250_000, 1_250_000);
const TIPS_OVERTIME_PHASE_OUT: ByStatus<i64> =
	ByStatus::new(15_000_000, 30_000_000, 15_000_000, 15_000_000);
const VEHICLE_LOAN_PHASE_OUT: ByStatus<i64> =
	ByStatus::new(10_000_000, 20_000_000, 5_000_000, 10_000_000);
const SENIOR_PHASE_OUT: ByStatus<i64> = ByStatus::new(7_500_000, 15_000_000, 7_500_000, 7_500_000);

pub fn us_tax_year_2025() -> UsTaxYearTable {
	UsTaxYearTable {
		start_year: 2025,
		ordinary_brackets: ByStatus::new(
			BRACKETS_2025_SINGLE,
			BRACKETS_2025_JOINT,
			BRACKETS_2025_SEPARATE,
			BRACKETS_2025_HOUSEHOLD,
		),
		standard_deduction: ByStatus::new(1_575_000, 3_150_000, 1_575_000, 2_362_500),
		long_term_capital_gains_bands: ByStatus::new(
			GAINS_2025_SINGLE,
			GAINS_2025_JOINT,
			GAINS_2025_SEPARATE,
			GAINS_2025_HOUSEHOLD,
		),
		qualified_business_income_threshold: ByStatus::new(
			19_730_000, 39_460_000, 19_730_000, 19_730_000,
		),
		qbi_phase_in_range: ByStatus::new(5_000_000, 10_000_000, 5_000_000, 5_000_000),
		net_investment_income_threshold: NIIT_AND_MEDICARE,
		additional_medicare_threshold: NIIT_AND_MEDICARE,
		salt_cap_minor: 4_000_000,
		salt_phase_down_threshold: 50_000_000,
		salt_floor_minor: 1_000_000,
		child_tax_credit_per_child_minor: 220_000,
		child_tax_credit_phase_out_threshold: CTC_PHASE_OUT,
		other_dependent_credit_minor: 50_000,
		qualified_tips_cap_minor: 2_500_000,
		qualified_overtime_cap: OVERTIME_CAPS,
		vehicle_loan_interest_cap_minor: 1_000_000,
		senior_deduction_per_person_minor: 600_000,
		tips_overtime_phase_out_threshold: TIPS_OVERTIME_PHASE_OUT,
		vehicle_loan_phase_out_threshold: VEHICLE_LOAN_PHASE_OUT,
		senior_phase_out_threshold: SENIOR_PHASE_OUT,
		social_security_wage_base_minor: 17_610_000,
		sep_contribution_limit_minor: 7_000_000,
		deferral_limit_minor: 2_350_000,
		ira_limit_minor: 700_000,
		hsa_self_only_limit_minor: 430_000,
		hsa_family_limit_minor: 855_000,
		qbi_minimum_deduction_minor: None,
		qbi_minimum_income_minor: None,
	}
}

pub fn us_tax_year_2026() -> UsTaxYearTable {
	UsTaxYearTable {
		start_year: 2026,
		ordinary_brackets: ByStatus::new(
			BRACKETS_2026_SINGLE,
			BRACKETS_2026_JOINT,
			BRACKETS_2026_SEPARATE,
			BRACKETS_2026_HOUSEHOLD,
		),
		standard_deduction: ByStatus::new(1_610_000, 3_220_000, 1_610_000, 2_415_000),
		long_term_capital_gains_bands: ByStatus::new(
			GAINS_2026_SINGLE,
			GAINS_2026_JOINT,
			GAINS_2026_SEPARATE,
			GAINS_2026_HOUSEHOLD,
		),
		qualified_business_income_threshold: ByStatus::new(
			20_175_000, 40_350_000, 20_177_500, 20_175_000,
		),
		qbi_phase_in_range: ByStatus::new(7_500_000, 15_000_000, 7_500_000, 7_500_000),
		net_investment_income_threshold: NIIT_AND_MEDICARE,
		additional_medicare_threshold: NIIT_AND_MEDICARE,
		salt_cap_minor: 4_040_000,
		salt_phase_down_threshold: 50_500_000,
		salt_floor_minor: 1_000_000,
		child_tax_credit_per_child_minor: 220_000,
		child_tax_credit_phase_out_threshold: CTC_PHASE_OUT,
		other_dependent_credit_minor: 50_000,
		qualified_tips_cap_minor: 2_500_000,
		qualified_overtime_cap: OVERTIME_CAPS,
		vehicle_loan_interest_cap_minor: 1_000_000,
		senior_deduction_per_person_minor: 600_000,
		tips_overtime_phase_out_threshold: TIPS_OVERTIME_PHASE_OUT,
		vehicle_loan_phase_out_threshold: VEHICLE_LOAN_PHASE_OUT,
		senior_phase_out_threshold: SENIOR_PHASE_OUT,
		social_security_wage_base_minor: 18_450_000,
		sep_contribution_limit_minor: 7_200_000,
		deferral_limit_minor: 2_450_000,
		ira_limit_minor: 750_000,
		hsa_self_only_limit_minor: 440_000,
		hsa_family_limit_minor: 875_000,
		qbi_minimum_deduction_minor: Some(40_000),
		qbi_minimum_income_minor: Some(100_000),
	}
}

pub const US_SUPPORTED_START_YEARS: [i32; 2] = [2025, 2026];

/// The table for a supported calendar year.
pub fn us_table(start_year: i32) -> Option<UsTaxYearTable> {
	match start_year {
		2025 => Some(us_tax_year_2025()),
		2026 => Some(us_tax_year_2026()),
		_ => None,
	}
}

fn us_figures_for(table: &UsTaxYearTable) -> Vec<TaxFigure> {
	use TaxEvidenceGrade::Inferred;
	use TaxEvidenceGrade::Primary;
	use TaxFigureUnit::CurrencyMinor;
	use TaxFigureUnit::RateBasisPoints;
	let verified_on = us_rules_verified_on();
	let figure = |id, value, unit, source, grade| TaxFigure {
		id,
		value,
		unit,
		source,
		grade,
		verified_on,
	};
	const RP: &str = "https://www.irs.gov/pub/irs-drop/rp-25-32.pdf";
	vec![
		figure(
			"standardDeductionSingle",
			table.standard_deduction_for(UsFilingStatus::Single),
			CurrencyMinor,
			RP,
			Primary,
		),
		figure(
			"standardDeductionJoint",
			table.standard_deduction_for(UsFilingStatus::MarriedFilingJointly),
			CurrencyMinor,
			RP,
			Primary,
		),
		figure(
			"saltCap",
			table.salt_cap_minor,
			CurrencyMinor,
			"https://www.irs.gov/pub/irs-pdf/i1040gi.pdf",
			Primary,
		),
		figure(
			"socialSecurityWageBase",
			table.social_security_wage_base_minor,
			CurrencyMinor,
			"https://www.irs.gov/taxtopics/tc559",
			Primary,
		),
		figure(
			"childTaxCreditPerChild",
			table.child_tax_credit_per_child_minor,
			CurrencyMinor,
			"https://www.irs.gov/credits-deductions/individuals/child-tax-credit",
			Primary,
		),
		figure(
			"qbiThresholdJoint",
			table.qualified_business_income_threshold_for(UsFilingStatus::MarriedFilingJointly),
			CurrencyMinor,
			"https://www.irs.gov/pub/irs-pdf/f8995.pdf",
			Primary,
		),
		figure(
			"iraContributionLimit",
			table.ira_limit_minor,
			CurrencyMinor,
			"https://www.irs.gov/newsroom/401k-limit-increases-to-24500-for-2026-ira-limit-increases-to-7500",
			Primary,
		),
		figure(
			"corporateTaxRate",
			2100,
			RateBasisPoints,
			"https://www.irs.gov/pub/irs-pdf/f1120.pdf",
			Inferred,
		),
	]
}

pub fn us_rule_caveats() -> Vec<TaxRuleCaveat> {
	use TaxEvidenceGrade::Inferred;
	use TaxEvidenceGrade::Secondary;
	use TaxSection::CompanyReturn;
	use TaxSection::PersonalReturn;
	use TaxSection::SelfEmployment;
	let recheck = ymd(2027, 1, 31);
	vec![
		caveat(
			"us.2027-inflation-adjustments",
			"The 2027 inflation-adjusted figures are not published; the 2027 Social Security wage base of 192,300 dollars was seen only in a search result.",
			Inferred,
			ymd(2026, 12, 1),
			&[PersonalReturn, SelfEmployment],
			&[],
			false,
		),
		caveat(
			"us.schedule-1a-mechanics",
			"The Schedule 1-A line mechanics, including whether the senior phase-out applies per person or on the couple\u{2019}s aggregate and how \"or portion thereof\" rounds, were not retrieved from IRS pages.",
			Inferred,
			recheck,
			&[PersonalReturn],
			&[],
			false,
		),
		caveat(
			"us.ctc-actc-formula",
			"The child tax credit phase-out rate and the additional child tax credit earned-income formula rest on statute that was not read.",
			Inferred,
			recheck,
			&[PersonalReturn],
			&[],
			false,
		),
		caveat(
			"us.itemized-reduction",
			"The 5.4 per cent itemized-deduction reduction base and the 35 per cent cap rest on IRS forms found through search summaries and a CRS report, not on pages read directly.",
			Secondary,
			recheck,
			&[PersonalReturn],
			&[],
			false,
		),
		caveat(
			"us.international-mechanics",
			"The foreign earned income exclusion stacking rule, the Form 1116 limitation formula and carryover periods, and the housing base amount were not confirmed from IRS pages.",
			Inferred,
			recheck,
			&[PersonalReturn],
			&[],
			false,
		),
		caveat(
			"us.unread-thresholds",
			"The Schedule B interest threshold, Form 8949 box codes, the 27.5-year rental depreciation, the QBI rental safe harbour, the de minimis safe harbour, Form 7004 and the late-filing penalties were not read.",
			Inferred,
			recheck,
			&[PersonalReturn, CompanyReturn],
			&[],
			false,
		),
		caveat(
			"us.mileage-and-hsa",
			"The 2025 standard mileage rate was derived from the 2026 notice and Schedule E instructions, and the HSA limits were not in the research notes.",
			Inferred,
			recheck,
			&[SelfEmployment],
			&[],
			false,
		),
		caveat(
			"us.estimated-tax-and-forms",
			"The 2026 excess business loss threshold, Form 2210 and Schedule AI mechanics, FBAR penalty amounts, FUTA credit-reduction states and deposit schedules were not researched.",
			Inferred,
			recheck,
			&[PersonalReturn],
			&[],
			false,
		),
		caveat(
			"us.state-data-secondary",
			"The state data behind state-return detection, such as the nine no-wage-tax states and the flat-rate list, is from the Tax Foundation and not from each state revenue department.",
			Secondary,
			recheck,
			&[PersonalReturn],
			&[],
			false,
		),
		caveat(
			"us.information-return-penalties",
			"Information-return penalty amounts, 1099-K payee reporting and the 2026 1099-K form revision were not read.",
			Inferred,
			recheck,
			&[SelfEmployment, CompanyReturn],
			&[],
			false,
		),
	]
}

pub fn us_rule_set(start_year: i32) -> Option<TaxRuleSet> {
	let table = us_table(start_year)?;
	let mut set = TaxRuleSet::new(
		start_year,
		1,
		us_rules_verified_on(),
		US_TAX_SOURCES.iter().map(|s| (*s).to_string()).collect(),
	)
	.with_figures(us_figures_for(&table));
	set.caveats = us_rule_caveats();
	Some(set)
}

/// Taxable income at or above this many dollars uses the Tax Computation
/// Worksheet; below it, the IRS Tax Table.
pub const US_TAX_TABLE_THRESHOLD_DOLLARS: i64 = 100_000;

/// Rounds cents to whole dollars, 50 cents and up rounding up.
pub fn us_round_to_dollars(cents: i64) -> i64 {
	(cents + 50) / 100 * 100
}

/// Ordinary income tax as the IRS Tax Table gives it below $100,000 (the
/// bracket formula at the midpoint of the table row, rounded to dollars),
/// and as the worksheet gives it at or above.
pub fn us_income_tax_from_table(
	taxable_income_cents: i64,
	status: UsFilingStatus,
	year: i32,
) -> Option<i64> {
	let table = us_table(year)?;
	let dollars = us_round_to_dollars(taxable_income_cents) / 100;
	let brackets = table.ordinary_brackets_for(status);
	if dollars >= US_TAX_TABLE_THRESHOLD_DOLLARS {
		return Some(sum_band_tax(&apply_tax_bands(dollars * 100, brackets, 0)));
	}
	Some(us_round_to_dollars(sum_band_tax(&apply_tax_bands(
		tax_table_row_midpoint_cents(dollars),
		brackets,
		0,
	))))
}

fn tax_table_row_midpoint_cents(dollars: i64) -> i64 {
	if dollars < 5 {
		return 250;
	}
	if dollars < 15 {
		return 1000;
	}
	if dollars < 25 {
		return 2000;
	}
	if dollars < 3000 {
		let row_start = 25 + ((dollars - 25) / 25) * 25;
		return row_start * 100 + 1250;
	}
	let row_start = 3000 + ((dollars - 3000) / 50) * 50;
	row_start * 100 + 2500
}
