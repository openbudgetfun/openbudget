//! The US federal rule pack: Form 1040 with Schedule C, SE, 1-A and QBI, and
//! Form 1120 for a C corporation.
//!
//! A port of the earlier pack. Every amount is integer cents and every rate
//! basis points; integer division truncates as the earlier engine's did, so
//! the old fixtures keep their figures.

pub mod calendar;
pub mod categories;
pub mod tables;

use std::collections::BTreeMap;

use chrono::NaiveDate;

use self::categories::US_COMPANY_CATEGORIES;
use self::categories::US_INDIVIDUAL_CATEGORIES;
use self::categories::US_SCHEDULE_C_CATEGORIES;
use self::categories::us_universal_map;
use self::tables::US_SUPPORTED_START_YEARS;
use self::tables::US_TAX_SOURCES;
use self::tables::US_TAX_TABLE_THRESHOLD_DOLLARS;
use self::tables::UsTaxYearTable;
use self::tables::us_income_tax_from_table;
use self::tables::us_round_to_dollars;
use self::tables::us_rule_set;
use self::tables::us_rules_verified_on;
use self::tables::us_table;
use super::model::EntityKind;
use super::model::TaxBandSlice;
use super::model::TaxCategory;
use super::model::TaxCategoryKind;
use super::model::TaxDeadline;
use super::model::TaxEntry;
use super::model::TaxJurisdiction;
use super::model::TaxLiability;
use super::model::TaxOpportunity;
use super::model::TaxPackManifest;
use super::model::TaxPackMaturity;
use super::model::TaxReport;
use super::model::TaxReportLine;
use super::model::TaxRuleSet;
use super::model::TaxSection;
use super::model::TaxSectionCoverage;
use super::model::TaxYear;
use super::model::ymd;
use super::pack::PackResult;
use super::pack::TaxBand;
use super::pack::TaxInput;
use super::pack::TaxRulePack;
use super::pack::UnsupportedTaxYear;
use super::pack::apply_tax_bands;
use super::pack::english_month_name;
use super::pack::require_tax_deadline_input;
use super::pack::sum_band_tax;
use super::profile::TaxProfile;
use super::profile::UsFilingStatus;
use super::profile::UsHomeOfficeMethod;
use super::profile::UsTaxProfile;
use super::universal::lookup_map;

pub fn us_tax_manifest() -> TaxPackManifest {
	use TaxSection::*;
	use TaxSectionCoverage::*;
	TaxPackManifest::new(
		TaxPackMaturity::Preview,
		&[
			(PersonalReturn, Partial),
			(SelfEmployment, Full),
			(CompanyReturn, Partial),
			(IndirectTax, NotApplicable),
			(CapitalGains, Partial),
			(DigitalAssets, NotBuilt),
			(FilingCalendar, Partial),
			(Payroll, NotBuilt),
		],
	)
}

fn all_us_categories() -> impl Iterator<Item = &'static TaxCategory> {
	US_INDIVIDUAL_CATEGORIES
		.iter()
		.chain(US_SCHEDULE_C_CATEGORIES)
		.chain(US_COMPANY_CATEGORIES)
}

pub fn us_category(code: &str) -> Option<&'static TaxCategory> {
	all_us_categories().find(|c| c.code == code)
}

fn categories_of(kind: EntityKind) -> &'static [TaxCategory] {
	match kind {
		EntityKind::Individual => US_INDIVIDUAL_CATEGORIES,
		EntityKind::SoleTrader => US_SCHEDULE_C_CATEGORIES,
		EntityKind::Company => US_COMPANY_CATEGORIES,
	}
}

/// Calendar year, labelled `2026`. Any year has a period; only supported
/// years have rule data.
pub fn us_tax_year(start_year: i32) -> TaxYear {
	TaxYear {
		jurisdiction: TaxJurisdiction::Us,
		start_year,
		start: ymd(start_year, 1, 1),
		end: ymd(start_year + 1, 1, 1),
		label: start_year.to_string(),
	}
}

fn unsupported(start_year: i32) -> UnsupportedTaxYear {
	UnsupportedTaxYear {
		jurisdiction: TaxJurisdiction::Us,
		start_year,
	}
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UsTaxRules;

impl TaxRulePack for UsTaxRules {
	fn jurisdiction(&self) -> TaxJurisdiction {
		TaxJurisdiction::Us
	}

	fn manifest(&self) -> TaxPackManifest {
		us_tax_manifest()
	}

	fn supported_start_years(&self) -> Vec<i32> {
		US_SUPPORTED_START_YEARS.to_vec()
	}

	fn tax_year_for(&self, date: NaiveDate) -> TaxYear {
		use chrono::Datelike;
		us_tax_year(date.year())
	}

	fn tax_year(&self, start_year: i32) -> PackResult<TaxYear> {
		Ok(us_tax_year(start_year))
	}

	fn rule_set(&self, start_year: i32) -> PackResult<TaxRuleSet> {
		us_rule_set(start_year).ok_or_else(|| unsupported(start_year))
	}

	fn categories_for(&self, kind: EntityKind) -> Vec<TaxCategory> {
		categories_of(kind).to_vec()
	}

	fn category(&self, code: &str) -> Option<TaxCategory> {
		us_category(code).cloned()
	}

	fn map_universal_category(&self, universal_code: &str, kind: EntityKind) -> Option<String> {
		lookup_map(us_universal_map(kind), universal_code)
	}

	fn report(&self, input: &TaxInput) -> PackResult<TaxReport> {
		let profile = require_us_input(input);
		let table = table_for(input.year.start_year)?;
		Ok(match profile.common.entity_kind {
			EntityKind::Individual => individual_report(input, &table, profile.filing_status),
			EntityKind::SoleTrader => sole_trader_report(input),
			EntityKind::Company => company_report(input),
		})
	}

	fn opportunities(&self, input: &TaxInput, report: &TaxReport) -> Vec<TaxOpportunity> {
		let profile = require_us_input(input);
		let Ok(table) = table_for(input.year.start_year) else {
			return Vec::new();
		};
		match profile.common.entity_kind {
			EntityKind::Individual => individual_opportunities(input, report, &table),
			EntityKind::Company => company_opportunities(report),
			EntityKind::SoleTrader => Vec::new(),
		}
	}

	fn deadlines(&self, period: &TaxYear, profile: &TaxProfile) -> PackResult<Vec<TaxDeadline>> {
		require_tax_deadline_input(self, period, profile)?;
		let TaxProfile::Us(profile) = profile else {
			unreachable!("checked by require_tax_deadline_input");
		};
		Ok(calendar::us_deadlines(period, profile))
	}
}

fn table_for(start_year: i32) -> PackResult<UsTaxYearTable> {
	us_table(start_year).ok_or_else(|| unsupported(start_year))
}

fn require_us_input(input: &TaxInput) -> &UsTaxProfile {
	assert_eq!(
		input.year.jurisdiction,
		TaxJurisdiction::Us,
		"UsTaxRules only supports US tax years"
	);
	match &input.profile {
		TaxProfile::Us(profile) => profile,
		_ => panic!("UsTaxRules only supports US profiles"),
	}
}

fn sources() -> Vec<String> {
	US_TAX_SOURCES.iter().map(|s| (*s).to_string()).collect()
}

const SOCIAL_SECURITY_RATE_BP: i64 = 1240;
const MEDICARE_RATE_BP: i64 = 290;
const ADDITIONAL_MEDICARE_RATE_BP: i64 = 90;
const NIIT_RATE_BP: i64 = 380;
const QBI_RATE_BP: i64 = 2000;
const SELF_EMPLOYED_SEP_RATE_BP: i64 = 2000;
const CORPORATE_RATE_BP: i64 = 2100;
const SELF_EMPLOYMENT_THRESHOLD_MINOR: i64 = 40_000;
const CAPITAL_LOSS_LIMIT_MINOR: i64 = 300_000;
const MARRIED_SEPARATE_CAPITAL_LOSS_LIMIT_MINOR: i64 = 150_000;
const HOME_OFFICE_CAP_MINOR: i64 = 150_000;
const SALT_PHASE_DOWN_RATE_BP: i64 = 3000;
const TIPS_OVERTIME_PHASE_OUT_PER_THOUSAND_MINOR: i64 = 10_000;
const VEHICLE_INTEREST_PHASE_OUT_PER_THOUSAND_MINOR: i64 = 20_000;
const SENIOR_PHASE_OUT_RATE_BP: i64 = 600;
const CTC_PHASE_OUT_PER_THOUSAND_MINOR: i64 = 5_000;
const WAGE_LIMIT_RATE_BP: i64 = 5000;
const WAGE_UBIA_WAGE_RATE_BP: i64 = 2500;
const WAGE_UBIA_PROPERTY_RATE_BP: i64 = 250;

#[derive(Clone, Debug, Default)]
struct CategoryTotals {
	amounts: BTreeMap<String, i64>,
	counts: BTreeMap<String, i64>,
	uncategorized_count: i64,
}

impl CategoryTotals {
	fn get(&self, code: &str) -> i64 {
		self.amounts.get(code).copied().unwrap_or(0)
	}

	fn count(&self, code: &str) -> i64 {
		self.counts.get(code).copied().unwrap_or(0)
	}
}

/// Entries inside the year, by the kind's own codes; anything else counts as
/// uncategorized.
fn totals_for(input: &TaxInput, kind: EntityKind) -> CategoryTotals {
	let known = categories_of(kind);
	let mut totals = CategoryTotals::default();
	for entry in &input.entries {
		if !input.year.contains(entry.date) {
			continue;
		}
		if !known.iter().any(|c| c.code == entry.category_code) {
			totals.uncategorized_count += 1;
			continue;
		}
		*totals
			.amounts
			.entry(entry.category_code.clone())
			.or_insert(0) += entry_amount(entry);
		*totals
			.counts
			.entry(entry.category_code.clone())
			.or_insert(0) += 1;
	}
	totals
}

/// Business meals are 50% deductible.
fn entry_amount(entry: &TaxEntry) -> i64 {
	let allowable = entry.allowable_minor();
	if entry.category_code == "us.sch_c.meals" {
		allowable * 50 / 100
	} else {
		allowable
	}
}

fn home_office_method(input: &TaxInput) -> UsHomeOfficeMethod {
	match &input.profile {
		TaxProfile::Us(profile) => profile.home_office_method,
		_ => UsHomeOfficeMethod::Simplified,
	}
}

struct ScheduleC {
	totals: CategoryTotals,
	gross_profit: i64,
	gross_income: i64,
	total_expenses: i64,
	tentative_profit: i64,
	net_profit: i64,
}

fn schedule_c(input: &TaxInput) -> ScheduleC {
	let mut totals = totals_for(input, EntityKind::SoleTrader);
	let raw_home_office = totals.get("us.sch_c.home_office");
	let home_office = if home_office_method(input) == UsHomeOfficeMethod::Simplified {
		raw_home_office.min(HOME_OFFICE_CAP_MINOR)
	} else {
		raw_home_office
	};
	if home_office != raw_home_office {
		totals
			.amounts
			.insert("us.sch_c.home_office".to_string(), home_office);
	}
	let gross_profit = totals.get("us.sch_c.gross_receipts")
		- totals.get("us.sch_c.returns_and_allowances")
		- totals.get("us.sch_c.cost_of_goods_sold");
	let gross_income = gross_profit + totals.get("us.sch_c.other_income");
	let total_expenses: i64 = US_SCHEDULE_C_CATEGORIES
		.iter()
		.filter(|c| {
			c.kind == TaxCategoryKind::Expense
				&& c.code != "us.sch_c.returns_and_allowances"
				&& c.code != "us.sch_c.cost_of_goods_sold"
				&& c.code != "us.sch_c.home_office"
		})
		.map(|c| totals.get(c.code))
		.sum();
	let tentative_profit = gross_income - total_expenses;
	ScheduleC {
		net_profit: tentative_profit - home_office,
		totals,
		gross_profit,
		gross_income,
		total_expenses,
		tentative_profit,
	}
}

struct Company {
	totals: CategoryTotals,
	gross_profit: i64,
	total_income: i64,
	total_deductions: i64,
	taxable_income: i64,
	tax: i64,
	already_paid: i64,
}

fn company(input: &TaxInput) -> Company {
	let t = totals_for(input, EntityKind::Company);
	let gross_profit = t.get("us.co.gross_receipts")
		- t.get("us.co.returns_and_allowances")
		- t.get("us.co.cost_of_goods_sold");
	let total_income = gross_profit
		+ t.get("us.co.dividends")
		+ t.get("us.co.interest")
		+ t.get("us.co.gross_rents")
		+ t.get("us.co.gross_royalties")
		+ t.get("us.co.capital_gain_net_income")
		- t.get("us.co.capital_loss")
		+ t.get("us.co.net_gain")
		- t.get("us.co.net_loss")
		+ t.get("us.co.other_income");
	let total_deductions: i64 = US_COMPANY_CATEGORIES
		.iter()
		.filter(|c| {
			c.kind == TaxCategoryKind::Expense
				&& c.code != "us.co.returns_and_allowances"
				&& c.code != "us.co.cost_of_goods_sold"
				&& c.code != "us.co.capital_loss"
				&& c.code != "us.co.net_loss"
		})
		.map(|c| t.get(c.code))
		.sum();
	let taxable_income = total_income - total_deductions;
	Company {
		tax: taxable_income.max(0) * CORPORATE_RATE_BP / 10_000,
		already_paid: t.get("us.co.estimated_tax_payments"),
		totals: t,
		gross_profit,
		total_income,
		total_deductions,
		taxable_income,
	}
}

#[derive(Clone, Copy, Default)]
struct SeTax {
	tax: i64,
	half: i64,
	social_security_base: i64,
	social_security_tax: i64,
	medicare_base: i64,
	medicare_tax: i64,
	additional_medicare_base: i64,
}

fn self_employment_tax(
	business_profit: i64,
	wages: i64,
	table: &UsTaxYearTable,
	status: UsFilingStatus,
) -> SeTax {
	let net_earnings = business_profit.max(0) * 9235 / 10_000;
	if net_earnings < SELF_EMPLOYMENT_THRESHOLD_MINOR {
		return SeTax::default();
	}
	let room = (table.social_security_wage_base_minor - wages).max(0);
	let social_security_base = net_earnings.min(room);
	let social_security_tax = social_security_base * SOCIAL_SECURITY_RATE_BP / 10_000;
	let medicare_tax = net_earnings * MEDICARE_RATE_BP / 10_000;
	let tax = social_security_tax + medicare_tax;
	let additional_medicare_base =
		(net_earnings - (table.additional_medicare_threshold_for(status) - wages).max(0)).max(0);
	SeTax {
		tax,
		half: tax / 2,
		social_security_base,
		social_security_tax,
		medicare_base: net_earnings,
		medicare_tax,
		additional_medicare_base,
	}
}

struct Individual {
	totals: CategoryTotals,
	filing_status: UsFilingStatus,
	linked_business_profit: i64,
	linked_business_count: i64,
	linked_uncategorized_count: i64,
	se: SeTax,
	ordinary_taxable: i64,
	preferential_taxable: i64,
	ordinary_slices: Vec<TaxBandSlice>,
	capital_gains_slices: Vec<TaxBandSlice>,
	income_tax: i64,
	net_investment_income_tax: i64,
	additional_medicare_base: i64,
	additional_medicare_tax: i64,
	total_income: i64,
	adjustments: i64,
	adjusted_gross_income: i64,
	standard_deduction: i64,
	itemized_claimed: i64,
	salt_claimed: i64,
	salt_allowed: i64,
	using_itemized: bool,
	schedule_1a_total: i64,
	qbi_deduction: i64,
	taxable_income: i64,
	credits_applied: i64,
	dependents_without_ssn: i64,
	claimants_have_ssn: bool,
	total_tax: i64,
	already_paid: i64,
	short_term_net: i64,
	long_term_net: i64,
	hsa_contribution: i64,
	ira_contribution: i64,
	self_employed_retirement: i64,
}

fn individual(input: &TaxInput, table: &UsTaxYearTable) -> Individual {
	let profile = require_us_input(input);
	let status = profile.filing_status;
	let year = input.year.start_year;
	let totals = totals_for(input, EntityKind::Individual);

	let mut linked_business_profit = 0;
	let mut linked_business_wages = 0;
	let mut linked_business_ubia = 0;
	let mut linked_sstb_count = 0;
	let mut linked_business_count = 0;
	let mut linked_uncategorized = 0;
	for linked in &input.linked {
		if linked.profile.entity_kind() != EntityKind::SoleTrader
			|| linked.profile.jurisdiction() != TaxJurisdiction::Us
			|| linked.year.start_year != input.year.start_year
		{
			continue;
		}
		let business = schedule_c(linked);
		linked_business_profit += business.net_profit;
		linked_business_wages += business.totals.get("us.sch_c.wages");
		linked_business_ubia += business.totals.get("us.sch_c.ubia_of_qualified_property");
		if matches!(&linked.profile, TaxProfile::Us(p) if p.specified_service_trade) {
			linked_sstb_count += 1;
		}
		linked_business_count += 1;
		linked_uncategorized += business.totals.uncategorized_count;
	}
	let linked_is_sstb = linked_business_count > 0 && linked_sstb_count > 0;

	let wages = totals.get("us.ind.wages");
	let short_term_gains = totals.get("us.ind.short_term_capital_gains");
	let long_term_gains = totals.get("us.ind.long_term_capital_gains");
	let distributions = totals.get("us.ind.capital_gain_distributions");
	let mut remaining_loss = totals.get("us.ind.capital_losses");
	let short_term_loss_applied = short_term_gains.min(remaining_loss);
	remaining_loss -= short_term_loss_applied;
	let short_term_net = short_term_gains - short_term_loss_applied;
	let long_term_gross = long_term_gains + distributions;
	let long_term_loss_applied = long_term_gross.min(remaining_loss);
	remaining_loss -= long_term_loss_applied;
	let long_term_net = long_term_gross - long_term_loss_applied;
	let capital_loss_limit = if status == UsFilingStatus::MarriedFilingSeparately {
		MARRIED_SEPARATE_CAPITAL_LOSS_LIMIT_MINOR
	} else {
		CAPITAL_LOSS_LIMIT_MINOR
	};
	let allowed_capital_loss = remaining_loss.min(capital_loss_limit);
	let ordinary_income = wages
		+ totals.get("us.ind.taxable_interest")
		+ totals.get("us.ind.dividends")
		+ short_term_net
		+ totals.get("us.ind.other_income")
		+ linked_business_profit
		- allowed_capital_loss;
	let preferential_income = totals.get("us.ind.qualified_dividends") + long_term_net;
	let total_income = ordinary_income + preferential_income;

	let se = self_employment_tax(linked_business_profit, wages, table, status);
	let hsa_contribution = totals.get("us.ind.hsa_contribution");
	let ira_contribution = totals.get("us.ind.ira_contribution");
	let self_employed_retirement = totals.get("us.ind.self_employed_retirement");
	let adjustments = se.half + hsa_contribution + ira_contribution + self_employed_retirement;
	let adjusted_gross_income = total_income - adjustments;
	let magi = adjusted_gross_income + profile.foreign_earned_income_exclusion_minor;

	let itemized_claimed = totals.get("us.ind.itemized_deductions");
	let salt_claimed = totals.get("us.ind.state_local_taxes");
	let salt_allowed = salt_allowed_amount(salt_claimed, itemized_claimed, magi, status, table);
	let allowed_itemized = itemized_claimed - salt_claimed + salt_allowed;
	let standard_deduction = table.standard_deduction_for(status);
	let using_itemized = allowed_itemized > standard_deduction;
	let deduction = if using_itemized {
		allowed_itemized
	} else {
		standard_deduction
	};

	let senior_persons = match status {
		UsFilingStatus::MarriedFilingJointly => {
			i64::from(profile.taxpayer_65_or_older) + i64::from(profile.spouse_65_or_older)
		}
		_ => i64::from(profile.taxpayer_65_or_older),
	};
	let schedule_1a_total =
		schedule_1a_tips(totals.get("us.ind.qualified_tips"), magi, status, table)
			+ schedule_1a_overtime(
				totals.get("us.ind.qualified_overtime_premium"),
				magi,
				status,
				table,
			) + schedule_1a_vehicle_interest(
			totals.get("us.ind.vehicle_loan_interest"),
			magi,
			status,
			table,
		) + schedule_1a_senior(senior_persons, magi, status, table);
	let pre_qbi_taxable = (adjusted_gross_income - deduction - schedule_1a_total).max(0);
	let qbi_deduction = qbi_deduction(
		QbiInput {
			qbi_base: (linked_business_profit - se.half - self_employed_retirement).max(0),
			pre_qbi_taxable,
			preferential_income,
			w2_wages: linked_business_wages,
			ubia: linked_business_ubia,
			is_sstb: linked_is_sstb,
		},
		status,
		table,
	);
	let taxable_income = (pre_qbi_taxable - qbi_deduction).max(0);
	let preferential_taxable = preferential_income.min(taxable_income);
	let ordinary_taxable = taxable_income - preferential_taxable;
	let ordinary_slices = apply_tax_bands(ordinary_taxable, table.ordinary_brackets_for(status), 0);
	let capital_gains_slices = apply_tax_bands(
		preferential_taxable,
		table.long_term_capital_gains_bands_for(status),
		ordinary_taxable,
	);
	let income_tax = income_tax(taxable_income, ordinary_taxable, status, year, table);

	let investment_income = totals.get("us.ind.taxable_interest")
		+ totals.get("us.ind.dividends")
		+ totals.get("us.ind.qualified_dividends")
		+ short_term_net
		+ long_term_net
		- allowed_capital_loss;
	let excess_magi = (magi - table.net_investment_income_threshold_for(status)).max(0);
	let net_investment_income_tax =
		investment_income.max(0).min(excess_magi) * NIIT_RATE_BP / 10_000;
	let wage_medicare_base = (wages - table.additional_medicare_threshold_for(status)).max(0);
	let additional_medicare_base = wage_medicare_base + se.additional_medicare_base;
	let additional_medicare_tax = additional_medicare_base * ADDITIONAL_MEDICARE_RATE_BP / 10_000;

	let mut qualifying_children = 0;
	let mut other_dependents = 0;
	let mut dependents_without_ssn = 0;
	for dependent in &profile.dependents {
		if !dependent.has_valid_ssn {
			dependents_without_ssn += 1;
		} else if dependent.under_seventeen {
			qualifying_children += 1;
		} else {
			other_dependents += 1;
		}
	}
	let gross_credit = qualifying_children * table.child_tax_credit_per_child_minor
		+ other_dependents * table.other_dependent_credit_minor;
	let credit_excess_magi = (magi - table.child_tax_credit_phase_out_threshold_for(status)).max(0);
	let credit_phase_out =
		((credit_excess_magi + 99_999) / 100_000) * CTC_PHASE_OUT_PER_THOUSAND_MINOR;
	let child_tax_credit = (gross_credit - gross_credit.min(credit_phase_out)).max(0);
	let claimants_have_ssn = match status {
		UsFilingStatus::MarriedFilingJointly => profile.taxpayer_has_ssn && profile.spouse_has_ssn,
		_ => profile.taxpayer_has_ssn,
	};
	let already_paid =
		totals.get("us.ind.federal_withholding") + totals.get("us.ind.estimated_tax_payments");
	let total_before_credits =
		income_tax + net_investment_income_tax + additional_medicare_tax + se.tax;
	let credits_applied = child_tax_credit.min(total_before_credits);

	Individual {
		totals,
		filing_status: status,
		linked_business_profit,
		linked_business_count,
		linked_uncategorized_count: linked_uncategorized,
		se,
		ordinary_taxable,
		preferential_taxable,
		ordinary_slices,
		capital_gains_slices,
		income_tax,
		net_investment_income_tax,
		additional_medicare_base,
		additional_medicare_tax,
		total_income,
		adjustments,
		adjusted_gross_income,
		standard_deduction,
		itemized_claimed,
		salt_claimed,
		salt_allowed,
		using_itemized,
		schedule_1a_total,
		qbi_deduction,
		taxable_income,
		credits_applied,
		dependents_without_ssn,
		claimants_have_ssn,
		total_tax: total_before_credits - credits_applied,
		already_paid,
		short_term_net,
		long_term_net,
		hsa_contribution,
		ira_contribution,
		self_employed_retirement,
	}
}

fn salt_allowed_amount(
	salt_claimed: i64,
	itemized_claimed: i64,
	magi: i64,
	status: UsFilingStatus,
	table: &UsTaxYearTable,
) -> i64 {
	if salt_claimed <= 0 {
		return 0;
	}
	let mfs = status == UsFilingStatus::MarriedFilingSeparately;
	let halve = |v: i64| if mfs { v / 2 } else { v };
	let mut cap = halve(table.salt_cap_minor);
	let threshold = halve(table.salt_phase_down_threshold);
	let floor = halve(table.salt_floor_minor);
	if magi > threshold {
		let reduction = (magi - threshold) * SALT_PHASE_DOWN_RATE_BP / 10_000;
		cap = floor.max(cap - reduction);
	}
	salt_claimed.min(itemized_claimed).min(cap)
}

/// Each $1,000 of MAGI over the threshold, or portion of it, removes
/// `per_thousand`.
fn schedule_1a_phase_out(magi: i64, threshold: i64, per_thousand: i64) -> i64 {
	let over = magi - threshold;
	if over <= 0 {
		return 0;
	}
	((over + 99_999) / 100_000) * per_thousand
}

fn schedule_1a_tips(
	claimed: i64,
	magi: i64,
	status: UsFilingStatus,
	table: &UsTaxYearTable,
) -> i64 {
	if claimed <= 0 || status == UsFilingStatus::MarriedFilingSeparately {
		return 0;
	}
	let phase_out = schedule_1a_phase_out(
		magi,
		table.tips_overtime_phase_out_threshold_for(status),
		TIPS_OVERTIME_PHASE_OUT_PER_THOUSAND_MINOR,
	);
	claimed.min((table.qualified_tips_cap_minor - phase_out).max(0))
}

fn schedule_1a_overtime(
	claimed: i64,
	magi: i64,
	status: UsFilingStatus,
	table: &UsTaxYearTable,
) -> i64 {
	if claimed <= 0 || status == UsFilingStatus::MarriedFilingSeparately {
		return 0;
	}
	let phase_out = schedule_1a_phase_out(
		magi,
		table.tips_overtime_phase_out_threshold_for(status),
		TIPS_OVERTIME_PHASE_OUT_PER_THOUSAND_MINOR,
	);
	claimed.min((table.qualified_overtime_cap_for(status) - phase_out).max(0))
}

fn schedule_1a_vehicle_interest(
	claimed: i64,
	magi: i64,
	status: UsFilingStatus,
	table: &UsTaxYearTable,
) -> i64 {
	if claimed <= 0 {
		return 0;
	}
	let phase_out = schedule_1a_phase_out(
		magi,
		table.vehicle_loan_phase_out_threshold_for(status),
		VEHICLE_INTEREST_PHASE_OUT_PER_THOUSAND_MINOR,
	);
	claimed.min((table.vehicle_loan_interest_cap_minor - phase_out).max(0))
}

fn schedule_1a_senior(
	persons: i64,
	magi: i64,
	status: UsFilingStatus,
	table: &UsTaxYearTable,
) -> i64 {
	if persons <= 0 || status == UsFilingStatus::MarriedFilingSeparately {
		return 0;
	}
	let over = (magi - table.senior_phase_out_threshold_for(status)).max(0);
	(persons * table.senior_deduction_per_person_minor - over * SENIOR_PHASE_OUT_RATE_BP / 10_000)
		.max(0)
}

struct QbiInput {
	qbi_base: i64,
	pre_qbi_taxable: i64,
	preferential_income: i64,
	w2_wages: i64,
	ubia: i64,
	is_sstb: bool,
}

fn qbi_deduction(q: QbiInput, status: UsFilingStatus, table: &UsTaxYearTable) -> i64 {
	if q.qbi_base <= 0 {
		return 0;
	}
	let qbi_amount = q.qbi_base * QBI_RATE_BP / 10_000;
	let income_limit = (q.pre_qbi_taxable - q.preferential_income).max(0) * QBI_RATE_BP / 10_000;
	let full_deduction = qbi_amount.min(income_limit);
	let threshold = table.qualified_business_income_threshold_for(status);
	if q.pre_qbi_taxable <= threshold {
		if let (Some(minimum_deduction), Some(minimum_income)) = (
			table.qbi_minimum_deduction_minor,
			table.qbi_minimum_income_minor,
		) {
			if q.qbi_base >= minimum_income {
				return full_deduction.max(minimum_deduction.min(q.pre_qbi_taxable));
			}
		}
		return full_deduction;
	}
	let over = q.pre_qbi_taxable - threshold;
	let applicable_bp = (over * 10_000 / table.qbi_phase_in_range_for(status)).min(10_000);
	if q.is_sstb {
		return full_deduction * (10_000 - applicable_bp) / 10_000;
	}
	let wage_limit = (q.w2_wages * WAGE_LIMIT_RATE_BP / 10_000)
		.max(
			q.w2_wages * WAGE_UBIA_WAGE_RATE_BP / 10_000
				+ q.ubia * WAGE_UBIA_PROPERTY_RATE_BP / 10_000,
		)
		.min(income_limit);
	let reduction_base = (qbi_amount - wage_limit)
		.max(0)
		.min((income_limit - wage_limit).max(0));
	(full_deduction - applicable_bp * reduction_base / 10_000).max(0)
}

/// The filed tax: the Tax Table below $100,000, the worksheet above it, and
/// the capital-gain worksheet's lesser-of comparison on whole dollars.
fn income_tax(
	taxable_income: i64,
	ordinary_taxable: i64,
	status: UsFilingStatus,
	year: i32,
	table: &UsTaxYearTable,
) -> i64 {
	let whole = us_round_to_dollars(taxable_income);
	let whole_ordinary = us_round_to_dollars(ordinary_taxable);
	let whole_preferential = (whole - whole_ordinary).max(0);
	let brackets = table.ordinary_brackets_for(status);
	let ordinary_tax_on = |amount: i64| -> i64 {
		if amount / 100 >= US_TAX_TABLE_THRESHOLD_DOLLARS {
			sum_band_tax(&apply_tax_bands(amount, brackets, 0))
		} else {
			us_income_tax_from_table(amount, status, year)
				.expect("a supported year has a Tax Table")
		}
	};
	if whole_preferential == 0 {
		return ordinary_tax_on(whole);
	}
	let preferential_part = us_round_to_dollars(sum_band_tax(&apply_tax_bands(
		whole_preferential,
		table.long_term_capital_gains_bands_for(status),
		whole_ordinary,
	)));
	(ordinary_tax_on(whole_ordinary) + preferential_part).min(ordinary_tax_on(whole))
}

fn line_ref(label: &str, amount: i64, reference: &str) -> TaxReportLine {
	TaxReportLine {
		report_reference: Some(reference.to_string()),
		..TaxReportLine::new(label, amount)
	}
}

/// One line per category with entries or an amount, in table order.
fn category_lines(totals: &CategoryTotals, categories: &[TaxCategory]) -> Vec<TaxReportLine> {
	categories
		.iter()
		.filter_map(|category| {
			let entry_count = totals.count(category.code);
			let amount = totals.get(category.code);
			if entry_count == 0 && amount == 0 {
				return None;
			}
			Some(TaxReportLine {
				label: category.label.to_string(),
				amount_minor: amount,
				code: Some(category.code.to_string()),
				report_reference: category.report_reference.map(str::to_string),
				entry_count,
				figure_id: None,
			})
		})
		.collect()
}

fn slice(label: &str, base: i64, rate: i64, tax: i64) -> TaxBandSlice {
	TaxBandSlice {
		label: label.to_string(),
		base_minor: base,
		rate_basis_points: rate,
		tax_minor: tax,
	}
}

fn report_shell(
	input: &TaxInput,
	kind: EntityKind,
	lines: Vec<TaxReportLine>,
	liabilities: Vec<TaxLiability>,
	already_paid: i64,
	assumptions: Vec<String>,
	sections: &[TaxSection],
	uncategorized_count: i64,
) -> TaxReport {
	let rules = us_rule_set(input.year.start_year).expect("a supported year has a rule set");
	let manifest = us_tax_manifest();
	TaxReport {
		year: input.year.clone(),
		entity_kind: kind,
		lines,
		liabilities,
		already_paid_minor: already_paid,
		assumptions,
		sources: sources(),
		rules_verified_on: us_rules_verified_on(),
		rules_version: rules.version_for(TaxJurisdiction::Us),
		maturity: manifest.maturity,
		coverage: manifest.sections,
		caveats: rules.caveats_touching(sections, &[]),
		uncategorized_count,
	}
}

fn individual_report(
	input: &TaxInput,
	table: &UsTaxYearTable,
	status: UsFilingStatus,
) -> TaxReport {
	let c = individual(input, table);
	let uncategorized_count = c.totals.uncategorized_count + c.linked_uncategorized_count;
	let balance_due = c.total_tax - c.already_paid;
	let mut lines = category_lines(&c.totals, US_INDIVIDUAL_CATEGORIES);
	if c.linked_business_count > 0 {
		lines.push(line_ref(
			"Schedule C net profit",
			c.linked_business_profit,
			"Schedule 1 (Form 1040), line 3",
		));
	}
	lines.push(line_ref(
		"Total income",
		c.total_income,
		"Form 1040, line 9",
	));
	if c.se.half > 0 {
		lines.push(line_ref(
			"Deductible part of self-employment tax",
			c.se.half,
			"Schedule 1 (Form 1040), line 15",
		));
	}
	if c.adjustments > 0 {
		lines.push(line_ref(
			"Adjustments to income",
			c.adjustments,
			"Schedule 1 (Form 1040), line 26",
		));
	}
	lines.push(line_ref(
		"Adjusted gross income",
		c.adjusted_gross_income,
		"Form 1040, line 11a",
	));
	if !c.using_itemized {
		let figure_id = match status {
			UsFilingStatus::MarriedFilingJointly | UsFilingStatus::QualifyingSurvivingSpouse => {
				Some("standardDeductionJoint")
			}
			UsFilingStatus::Single => Some("standardDeductionSingle"),
			_ => None,
		};
		lines.push(TaxReportLine {
			figure_id: figure_id.map(str::to_string),
			..line_ref(
				"Standard deduction",
				c.standard_deduction,
				"Form 1040, line 12e",
			)
		});
	}
	if c.using_itemized && c.salt_claimed > 0 {
		lines.push(line_ref(
			"State and local taxes allowed after the SALT cap",
			c.salt_allowed,
			"Schedule A (Form 1040), line 5e",
		));
	}
	if c.schedule_1a_total > 0 {
		lines.push(line_ref(
			"Schedule 1-A additional deductions",
			c.schedule_1a_total,
			"Form 1040, line 13b",
		));
	}
	if c.qbi_deduction > 0 {
		lines.push(line_ref(
			"Qualified business income deduction",
			c.qbi_deduction,
			"Form 1040, line 13a",
		));
	}
	lines.push(line_ref(
		"Taxable income",
		c.taxable_income,
		"Form 1040, line 15",
	));
	if c.income_tax > 0 {
		lines.push(line_ref(
			"Federal income tax",
			c.income_tax,
			"Form 1040, line 16",
		));
	}
	if c.net_investment_income_tax > 0 {
		lines.push(line_ref(
			"Net investment income tax",
			c.net_investment_income_tax,
			"Form 8960, line 17",
		));
	}
	if c.additional_medicare_tax > 0 {
		lines.push(line_ref(
			"Additional Medicare tax",
			c.additional_medicare_tax,
			"Form 8959",
		));
	}
	if c.se.tax > 0 {
		lines.push(line_ref(
			"Self-employment tax",
			c.se.tax,
			"Schedule SE (Form 1040), line 12",
		));
	}
	if c.credits_applied > 0 {
		lines.push(line_ref(
			"Child tax credit and credit for other dependents",
			c.credits_applied,
			"Form 1040, line 19",
		));
	}
	lines.push(line_ref("Total tax", c.total_tax, "Form 1040, line 24"));
	lines.push(line_ref(
		"Total payments",
		c.already_paid,
		"Form 1040, line 33",
	));
	if balance_due >= 0 {
		lines.push(line_ref(
			"Amount you owe",
			balance_due,
			"Form 1040, line 37",
		));
	} else {
		lines.push(line_ref(
			"Amount overpaid",
			-balance_due,
			"Form 1040, line 34",
		));
	}

	let mut liabilities = Vec::new();
	if c.income_tax > 0 {
		liabilities.push(TaxLiability {
			bands: c
				.ordinary_slices
				.iter()
				.chain(&c.capital_gains_slices)
				.cloned()
				.collect(),
			..TaxLiability::new("Federal income tax", c.income_tax)
		});
	}
	if c.net_investment_income_tax > 0 {
		liabilities.push(TaxLiability::new(
			"Net investment income tax",
			c.net_investment_income_tax,
		));
	}
	if c.additional_medicare_tax > 0 {
		liabilities.push(TaxLiability {
			bands: vec![slice(
				"Additional Medicare 0.9%",
				c.additional_medicare_base,
				ADDITIONAL_MEDICARE_RATE_BP,
				c.additional_medicare_tax,
			)],
			..TaxLiability::new("Additional Medicare tax", c.additional_medicare_tax)
		});
	}
	if c.se.tax > 0 {
		let mut bands = Vec::new();
		if c.se.social_security_tax > 0 {
			bands.push(slice(
				"Social Security 12.4%",
				c.se.social_security_base,
				SOCIAL_SECURITY_RATE_BP,
				c.se.social_security_tax,
			));
		}
		if c.se.medicare_tax > 0 {
			bands.push(slice(
				"Medicare 2.9%",
				c.se.medicare_base,
				MEDICARE_RATE_BP,
				c.se.medicare_tax,
			));
		}
		liabilities.push(TaxLiability {
			bands,
			..TaxLiability::new("Self-employment tax", c.se.tax)
		});
	}
	if c.credits_applied > 0 {
		liabilities.push(TaxLiability::new(
			"Child tax credit and credit for other dependents",
			-c.credits_applied,
		));
	}

	let mut sections = vec![TaxSection::PersonalReturn];
	if c.se.tax > 0 || c.linked_business_count > 0 {
		sections.push(TaxSection::SelfEmployment);
	}
	if !c.capital_gains_slices.is_empty() {
		sections.push(TaxSection::CapitalGains);
	}
	let assumptions = individual_assumptions(table, &c, uncategorized_count);
	report_shell(
		input,
		EntityKind::Individual,
		lines,
		liabilities,
		c.already_paid,
		assumptions,
		&sections,
		uncategorized_count,
	)
}

fn sole_trader_report(input: &TaxInput) -> TaxReport {
	let c = schedule_c(input);
	let mut lines = category_lines(&c.totals, US_SCHEDULE_C_CATEGORIES);
	lines.extend([
		line_ref(
			"Gross profit",
			c.gross_profit,
			"Schedule C (Form 1040), line 5",
		),
		line_ref(
			"Gross income",
			c.gross_income,
			"Schedule C (Form 1040), line 7",
		),
		line_ref(
			"Total expenses before expenses for business use of home",
			c.total_expenses,
			"Schedule C (Form 1040), line 28",
		),
		line_ref(
			"Tentative profit or (loss)",
			c.tentative_profit,
			"Schedule C (Form 1040), line 29",
		),
		line_ref(
			"Net profit or (loss)",
			c.net_profit,
			"Schedule C (Form 1040), line 31",
		),
	]);
	let uncategorized = c.totals.uncategorized_count;
	report_shell(
		input,
		EntityKind::SoleTrader,
		lines,
		Vec::new(),
		0,
		sole_trader_assumptions(home_office_method(input), uncategorized),
		&[TaxSection::SelfEmployment],
		uncategorized,
	)
}

fn company_report(input: &TaxInput) -> TaxReport {
	let c = company(input);
	let balance_due = c.tax - c.already_paid;
	let mut lines = category_lines(&c.totals, US_COMPANY_CATEGORIES);
	lines.extend([
		line_ref("Gross profit", c.gross_profit, "Form 1120, line 3"),
		line_ref("Total income", c.total_income, "Form 1120, line 11"),
		line_ref("Total deductions", c.total_deductions, "Form 1120, line 27"),
		line_ref("Taxable income", c.taxable_income, "Form 1120, line 30"),
		line_ref("Total tax", c.tax, "Form 1120, line 31"),
		line_ref("Total payments", c.already_paid, "Form 1120, line 33"),
	]);
	if balance_due >= 0 {
		lines.push(line_ref("Amount owed", balance_due, "Form 1120, line 35"));
	} else {
		lines.push(line_ref(
			"Amount overpaid",
			-balance_due,
			"Form 1120, line 36",
		));
	}
	let mut liabilities = Vec::new();
	if c.tax > 0 {
		liabilities.push(TaxLiability {
			bands: vec![slice("21%", c.taxable_income, CORPORATE_RATE_BP, c.tax)],
			..TaxLiability::new("Federal income tax (21%)", c.tax)
		});
	}
	let uncategorized = c.totals.uncategorized_count;
	report_shell(
		input,
		EntityKind::Company,
		lines,
		liabilities,
		c.already_paid,
		company_assumptions(uncategorized),
		&[TaxSection::CompanyReturn],
		uncategorized,
	)
}

const A_FEDERAL_ONLY: &str = "Federal only; no state income tax return.";
const A_CALENDAR_YEAR: &str = "Calendar tax year, January 1 to December 31.";
const A_CENTS: &str = "Amounts are computed in cents. Below $100,000 of taxable income the filed tax uses the IRS Tax Table and is rounded to whole dollars; the Tax Computation Worksheet above that keeps cents.";
const A_NO_AMT: &str =
	"No alternative minimum tax, net operating loss deduction, or loss carryforward is computed.";
const A_OPPORTUNITY_ESTIMATES: &str = "Opportunity savings are estimates at the top marginal income tax rate and ignore interactions with the net investment income tax, QBI deduction, self-employment tax, and credits.";
const A_TAX_TABLE: &str = "Below $100,000 of taxable income the filed tax reproduces the IRS Tax Table: the bracket formula on the midpoint of the row containing the taxable income, rounded to whole dollars. The method is derived from IRS practice and must be checked against the printed 2025 and 2026 Tax Table; the band breakdown shown with this report lists the statutory brackets, not the Table midpoint.";
const A_STANDARD_VS_ITEMIZED: &str = "The standard deduction and the itemized total are compared; itemized deductions are not recomputed line by line except for the SALT cap.";
const A_SALT: &str = "State and local taxes are capped for itemizers at $40,000 (2025) or $40,400 (2026), reduced by 30% of modified AGI over $500,000 ($505,000 for 2026) to a $10,000 floor; married filing separately halves the cap, threshold, and floor. Other Schedule A limits (medical, charitable, mortgage interest) are not recomputed.";
const A_SCHEDULE_1A_SCOPE: &str = "Schedule 1-A conditions are not verified: the tipped-occupation list, employer evidence for tips and overtime, the vehicle loan rules (new vehicle, first lien, VIN, United States assembly), and the self-employed tips limits are taken as entered.";
const A_SCHEDULE_1A_ROUNDING: &str = "The Schedule 1-A phase-outs remove $100 or $200 for each $1,000 (or portion of $1,000) of modified AGI over the threshold. The statute confirms \"or portion thereof\" only for vehicle loan interest; the same treatment for tips, overtime, and senior is inferred until the Schedule 1-A instructions are read.";
const A_SCHEDULE_1A_MFS: &str =
	"Married filing separately cannot claim the tips, overtime, or senior deductions.";
const A_SCHEDULE_1A_SENIOR_PHASE_OUT: &str = "The senior deduction phase-out applies the 6% reduction once to the combined amount above the filing-status threshold; whether the IRS applies it per person instead is not confirmed.";
const A_MISSING_SSN: &str = "A Schedule 1-A deduction was computed without an SSN on file for everyone claiming it; the IRS requires an SSN that is valid for employment.";
const A_CTC_PHASE_OUT: &str = "The child tax credit phase-out of $50 per $1,000 of modified AGI over the threshold, rounded up to the next $1,000, is general knowledge not read from the IRS sources; verify against the Form 1040 instructions.";
const A_NO_ACTC: &str = "The refundable additional child tax credit (Form 8812) is not computed; the credit here is nonrefundable and limited to the tax.";
const A_NO_AGE_DEDUCTIONS: &str = "The additional standard deduction for age 65 or blind is not computed; the Schedule 1-A senior deduction uses the age-65 profile flags.";
const A_QBI_BASE: &str = "Qualified business income is linked-business profit less the deductible part of self-employment tax and self-employed retirement contributions entered in the books.";
const A_MULTIPLE_BUSINESSES: &str = "Multiple linked businesses are combined for the QBI computation; the per-business Form 8995-A worksheets and QBI loss carryforwards are not modeled.";
const A_SE_ONLY_LINKED: &str = "Self-employment tax is computed only on the net profit of linked sole-proprietor businesses. All wages are assumed to be subject to Social Security and Medicare up to the wage base.";
const A_HALF_SE_DEDUCTION: &str = "The deduction for one-half of self-employment tax excludes the Additional Medicare Tax, which is not deductible.";
const A_ADDITIONAL_MEDICARE: &str = "The Additional Medicare Tax applies to Medicare wages plus self-employment income above the filing-status threshold, computed together on Form 8959; the self-employment part uses the 92.35% figure, and Additional Medicare Tax already withheld from wages is not credited.";
const A_NIIT: &str = "Net investment income tax is 3.8% of the lesser of net investment income or modified adjusted gross income above the filing-status threshold. Modified adjusted gross income is adjusted gross income plus the foreign earned income exclusion; tax-exempt interest is not added back.";
const A_NIIT_SCOPE: &str = "Net investment income is limited to interest, dividends, and capital gains in these books; rental, royalty, annuity, and passive business income are not modeled.";
const A_CAPITAL_LOSSES: &str = "Capital losses offset short-term gains first, then long-term gains and capital gain distributions. Up to $3,000 ($1,500 if married filing separately) of excess loss is allowed against ordinary income; carryforwards are not tracked.";
const A_QUALIFIED_DIVIDENDS: &str = "Qualified dividends must be entered only in the qualified-dividend category and not repeated in ordinary dividends.";
const A_RELIEF_AS_ENTERED: &str = "Health savings account, traditional IRA, and self-employed retirement deductions are taken as entered; the pack does not verify eligibility, coverage, age, or contribution limits.";
const A_OTHER_ADJUSTMENTS: &str = "No other above-the-line adjustments, such as self-employed health insurance, educator expenses, or student loan interest, are computed.";
const A_LINKED_ONLY: &str = "Only linked US inputs whose entity kind is soleTrader and whose tax year matches the individual report are included.";
const A_SCH_C_ONLY: &str = "Schedule C profit only. Income tax and self-employment tax are computed on the owner's individual report.";
const A_MEALS: &str = "Business meals are reduced by 50%; enter the full business-use meal cost. Exceptions for fully deductible meals are not modeled.";
const A_HOME_OFFICE_SIMPLIFIED: &str = "The home office deduction uses the simplified method and is capped at $1,500 (300 square feet at $5 per square foot).";
const A_HOME_OFFICE_REGULAR: &str = "The home office deduction uses the regular Form 8829 method; the $1,500 simplified-method cap does not apply.";
const A_HOME_OFFICE_GROSS_INCOME: &str = "The home office deduction is not limited to gross income from the business use, and no Form 8829 carryover is tracked.";
const A_SECTION_179: &str = "Section 179 and depreciation are taken as entered; annual limits and depreciation schedules are not recomputed.";
const A_VEHICLE: &str = "Car and truck expenses are taken as entered; standard mileage rates and vehicle depreciation limits are not computed.";
const A_COGS: &str =
	"Cost of goods sold is taken as entered; inventory accounting is not recomputed.";
const A_C_ONLY: &str = "C corporation only; no S corporation election.";
const A_CORPORATE_RATE: &str =
	"The corporate rate is a flat 21% of taxable income (Form 1120, Schedule J, line 1a).";
const A_NO_CORPORATE_EXTRAS: &str = "No dividends-received deduction, net operating loss deduction, alternative minimum tax, or credits are computed.";
const A_COMPANY_LOSSES: &str = "Capital and Form 4797 losses are entered in their own loss categories; other negative income items are not modeled.";
const A_COMPANY_DEDUCTION_LIMITS: &str =
	"Deduction limits for charitable contributions, interest, and depreciation are not recomputed.";
const A_NET_LOSS: &str = "A net loss produces no current tax; loss carryforwards are not tracked.";
const A_ESTIMATED_PAYMENTS: &str =
	"Estimated tax payments are credited as entered; no underpayment penalty is computed.";

const COMMON_ASSUMPTIONS: [&str; 5] = [
	A_FEDERAL_ONLY,
	A_NO_AMT,
	A_CALENDAR_YEAR,
	A_CENTS,
	A_OPPORTUNITY_ESTIMATES,
];

fn uncategorized_assumption(count: i64) -> String {
	format!(
		"{count} entries use categories this pack does not know and are excluded from the figures."
	)
}

fn individual_assumptions(
	table: &UsTaxYearTable,
	c: &Individual,
	uncategorized_count: i64,
) -> Vec<String> {
	let status = c.filing_status;
	let mut out: Vec<String> = COMMON_ASSUMPTIONS
		.iter()
		.map(|s| (*s).to_string())
		.collect();
	let mut push = |s: &str| out.push(s.to_string());
	push(A_TAX_TABLE);
	push(A_STANDARD_VS_ITEMIZED);
	push(A_SALT);
	push(A_SCHEDULE_1A_SCOPE);
	push(A_SCHEDULE_1A_ROUNDING);
	if status == UsFilingStatus::MarriedFilingSeparately {
		push(A_SCHEDULE_1A_MFS);
	}
	push(A_SCHEDULE_1A_SENIOR_PHASE_OUT);
	if c.schedule_1a_total > 0 && !c.claimants_have_ssn {
		push(A_MISSING_SSN);
	}
	if c.dependents_without_ssn > 0 {
		push(&format!(
			"{} dependent(s) without an SSN valid for employment earn no child tax credit or credit for other dependents.",
			c.dependents_without_ssn
		));
	}
	push(A_CTC_PHASE_OUT);
	push(A_NO_ACTC);
	push(A_NO_AGE_DEDUCTIONS);
	push(&format!(
		"The qualified business income deduction is 20% of qualified business income, limited to 20% of taxable income before the deduction minus net capital gain. At or below the {} threshold this is the Form 8995 computation.",
		dollar_amount(table.qualified_business_income_threshold_for(status))
	));
	push(&format!(
		"Above the threshold the deduction phases in over the {} range with the W-2 wage and unadjusted-basis limitation; a specified service trade or business phases out across the range instead. The 2026 minimum deduction interaction above the threshold is not modeled.",
		dollar_amount(table.qbi_phase_in_range_for(status))
	));
	if let (Some(deduction), Some(income)) = (
		table.qbi_minimum_deduction_minor,
		table.qbi_minimum_income_minor,
	) {
		push(&format!(
			"For {}, the {} minimum deduction for active qualified business income is applied when QBI is at least {}.",
			table.start_year,
			dollar_amount(deduction),
			dollar_amount(income)
		));
	}
	for s in [
		A_QBI_BASE,
		A_MULTIPLE_BUSINESSES,
		A_SE_ONLY_LINKED,
		A_HALF_SE_DEDUCTION,
		A_ADDITIONAL_MEDICARE,
		A_NIIT,
		A_NIIT_SCOPE,
		A_CAPITAL_LOSSES,
		A_QUALIFIED_DIVIDENDS,
		A_RELIEF_AS_ENTERED,
		A_OTHER_ADJUSTMENTS,
		A_LINKED_ONLY,
	] {
		push(s);
	}
	if uncategorized_count > 0 {
		out.push(uncategorized_assumption(uncategorized_count));
	}
	out
}

fn sole_trader_assumptions(method: UsHomeOfficeMethod, uncategorized_count: i64) -> Vec<String> {
	let home_office = match method {
		UsHomeOfficeMethod::Simplified => A_HOME_OFFICE_SIMPLIFIED,
		UsHomeOfficeMethod::Regular => A_HOME_OFFICE_REGULAR,
	};
	let mut out: Vec<String> = [
		A_FEDERAL_ONLY,
		A_SCH_C_ONLY,
		A_CALENDAR_YEAR,
		A_CENTS,
		A_MEALS,
		home_office,
		A_HOME_OFFICE_GROSS_INCOME,
		A_SECTION_179,
		A_VEHICLE,
		A_COGS,
	]
	.iter()
	.map(|s| (*s).to_string())
	.collect();
	if uncategorized_count > 0 {
		out.push(uncategorized_assumption(uncategorized_count));
	}
	out
}

fn company_assumptions(uncategorized_count: i64) -> Vec<String> {
	let mut out: Vec<String> = [
		A_FEDERAL_ONLY,
		A_C_ONLY,
		A_CALENDAR_YEAR,
		A_CENTS,
		A_CORPORATE_RATE,
		A_NO_CORPORATE_EXTRAS,
		A_COMPANY_DEDUCTION_LIMITS,
		A_COMPANY_LOSSES,
		A_NET_LOSS,
		A_COGS,
		A_ESTIMATED_PAYMENTS,
	]
	.iter()
	.map(|s| (*s).to_string())
	.collect();
	if uncategorized_count > 0 {
		out.push(uncategorized_assumption(uncategorized_count));
	}
	out
}

/// `$1234`: whole dollars, truncated, no separators, as the earlier pack
/// printed them.
fn dollar_amount(minor: i64) -> String {
	format!("${}", minor / 100)
}

/// `April 15, 2026`.
fn us_date(date: NaiveDate) -> String {
	use chrono::Datelike;
	format!(
		"{} {}, {}",
		english_month_name(date.month()),
		date.day(),
		date.year()
	)
}

fn date_list(dates: &[NaiveDate]) -> String {
	let (last, rest) = dates.split_last().expect("at least one date");
	let head: Vec<String> = rest.iter().copied().map(us_date).collect();
	format!("{}, and {}", head.join(", "), us_date(*last))
}

/// Individual estimate due dates after the weekend roll.
fn estimated_tax_dates(year: i32) -> Option<[NaiveDate; 4]> {
	match year {
		2025 => Some([
			ymd(2025, 4, 15),
			ymd(2025, 6, 16),
			ymd(2025, 9, 15),
			ymd(2026, 1, 15),
		]),
		2026 => Some([
			ymd(2026, 4, 15),
			ymd(2026, 6, 15),
			ymd(2026, 9, 15),
			ymd(2027, 1, 15),
		]),
		_ => None,
	}
}

fn strings(items: &[&str]) -> Vec<String> {
	items.iter().map(|s| (*s).to_string()).collect()
}

fn opportunity(
	id: &str,
	title: &str,
	explanation: String,
	saving: Option<i64>,
	rule_year: &str,
	deadline: Option<NaiveDate>,
	source: &str,
	assumptions: &[&str],
) -> TaxOpportunity {
	TaxOpportunity {
		estimated_saving_minor: saving,
		deadline,
		assumptions: strings(assumptions),
		..TaxOpportunity::new(id, title, explanation, source, rule_year)
	}
}

fn individual_opportunities(
	input: &TaxInput,
	report: &TaxReport,
	table: &UsTaxYearTable,
) -> Vec<TaxOpportunity> {
	let c = individual(input, table);
	let mut out = Vec::new();
	let year = input.year.start_year;
	let label = input.year.label.as_str();
	let deadline = ymd(year + 1, 4, 15);

	if c.linked_business_profit > 0 {
		let net_earnings = (c.linked_business_profit - c.se.half).max(0);
		let sep_room = (net_earnings * SELF_EMPLOYED_SEP_RATE_BP / 10_000)
			.min(table.sep_contribution_limit_minor);
		let deferral_room = table.deferral_limit_minor.min(net_earnings);
		let maximum_room = table
			.sep_contribution_limit_minor
			.min(sep_room + deferral_room);
		let room = (maximum_room - c.self_employed_retirement).max(0);
		if room > 0 {
			out.push(opportunity(
				"us.sep_ira_or_solo_401k",
				"SEP-IRA or Solo 401(k) contribution room",
				format!(
					"A SEP-IRA allows 20% of net self-employment earnings, up to {} for {year}. A Solo 401(k) can add an employee deferral of up to {}, with total additions capped at {}. This assumes no employees, no other plan contributions, and no age-50 catch-up. Estimated room: {}.",
					dollar_amount(table.sep_contribution_limit_minor),
					dollar_amount(table.deferral_limit_minor),
					dollar_amount(table.sep_contribution_limit_minor),
					dollar_amount(room),
				),
				Some(saving_for_deduction(room, &c, table)),
				label,
				Some(deadline),
				"https://www.irs.gov/publications/p560",
				&[
					"The business has no employees other than the owner and their spouse.",
					"No other retirement plan contributions were made this year.",
					"The age-50 catch-up is not modeled.",
				],
			));
		}
	}

	if c.qbi_deduction > 0 {
		out.push(opportunity(
			"us.qbi",
			"Qualified business income deduction",
			format!(
				"A 20% deduction for qualified business income is applied in this report, phased in above the {} threshold with the W-2 wage and UBIA limitation. Raising the business's W-2 wages or the unadjusted basis of qualified property can lift the limitation; a specified service trade or business phases out instead. These are planning estimates; Form 8995-A computes each business separately.",
				dollar_amount(table.qualified_business_income_threshold_for(c.filing_status)),
			),
			Some(saving_for_deduction(c.qbi_deduction, &c, table)),
			label,
			None,
			"https://www.irs.gov/newsroom/qualified-business-income-deduction",
			&[
				"The deduction shown is the one this report already applied; the saving values it at the marginal rate.",
				"W-2 wages and unadjusted basis of qualified property are the recorded totals across all linked businesses.",
				"Each business is computed together here, not on separate Form 8995-A worksheets.",
			],
		));
	}

	let self_employment_compensation =
		(c.linked_business_profit - c.se.half - c.self_employed_retirement).max(0);
	let earned_income = (c.totals.get("us.ind.wages") + self_employment_compensation).max(0);
	let ira_room = (table.ira_limit_minor.min(earned_income) - c.ira_contribution).max(0);
	if ira_room > 0 && c.total_tax > 0 {
		out.push(opportunity(
			"us.traditional_ira",
			"Traditional IRA contribution",
			format!(
				"The annual IRA contribution limit is {} for {year}, and the contribution cannot exceed taxable compensation. The deduction phases out if you or your spouse are covered by a workplace retirement plan; OpenBudget assumes neither of you is covered. Age-50 catch-up is not modeled. Estimated room: {}.",
				dollar_amount(table.ira_limit_minor),
				dollar_amount(ira_room),
			),
			Some(saving_for_deduction(ira_room, &c, table)),
			label,
			Some(deadline),
			"https://www.irs.gov/retirement-plans/cola-increases-for-dollar-limitations-on-benefits-and-contributions",
			&[
				"Neither you nor your spouse is covered by a workplace retirement plan; coverage would phase the deduction out.",
				"Taxable compensation is at least the contribution room shown.",
				"The age-50 catch-up is not modeled.",
			],
		));
	}

	let hsa_room = (table.hsa_self_only_limit_minor - c.hsa_contribution).max(0);
	if hsa_room > 0 && c.total_tax > 0 {
		out.push(opportunity(
			"us.hsa",
			"Health savings account contribution",
			format!(
				"Requires high-deductible health plan coverage and no disqualifying coverage. The {year} self-only limit is {}; the family limit is {}. Employer contributions and the age-55 catch-up are not modeled. Estimated room uses the self-only limit: {}.",
				dollar_amount(table.hsa_self_only_limit_minor),
				dollar_amount(table.hsa_family_limit_minor),
				dollar_amount(hsa_room),
			),
			Some(saving_for_deduction(hsa_room, &c, table)),
			label,
			Some(deadline),
			"https://www.irs.gov/publications/p969",
			&[
				"High-deductible health plan coverage for all of December, with no disqualifying coverage, is not verified.",
				"Employer contributions and the age-55 catch-up are not modeled.",
				"The self-only limit is used for the room estimate.",
			],
		));
	}

	if c.itemized_claimed > 0 && c.itemized_claimed != c.standard_deduction {
		let itemizing = c.using_itemized && c.itemized_claimed > c.standard_deduction;
		let difference = if itemizing {
			c.itemized_claimed - c.standard_deduction
		} else {
			c.standard_deduction - c.itemized_claimed
		};
		let (title, explanation) = if itemizing {
			(
				"Itemized deductions above the standard deduction",
				format!(
					"Your itemized total exceeds the standard deduction by {}. This report already uses the itemized amount after the SALT cap.",
					dollar_amount(difference)
				),
			)
		} else {
			(
				"Standard deduction compared with itemized",
				format!(
					"The standard deduction exceeds your itemized total by {}. This report already uses the standard deduction.",
					dollar_amount(difference)
				),
			)
		};
		out.push(opportunity(
			"us.standard_vs_itemized",
			title,
			explanation,
			Some(saving_for_deduction(difference, &c, table)),
			label,
			None,
			"https://www.irs.gov/pub/irs-pdf/f1040sa.pdf",
			&[
				"The report already deducts the larger of the two totals, so the amount shown is the difference, not an extra saving.",
				"Itemized deductions are taken as entered; only the SALT cap is recomputed.",
			],
		));
	}

	if c.short_term_net + c.long_term_net > 0 {
		let ordinary_rate = marginal_ordinary_rate(
			c.ordinary_taxable,
			table.ordinary_brackets_for(c.filing_status),
		);
		let capital_gains_rate = marginal_capital_gains_rate(&c, table);
		let saving = c.short_term_net * ordinary_rate / 10_000
			+ c.long_term_net * capital_gains_rate / 10_000;
		out.push(opportunity(
			"us.tax_loss_harvesting",
			"Capital losses and your net gains",
			"A loss equal to your net capital gains would offset them. Losses must be realized by December 31. If losses exceed gains, up to $3,000 ($1,500 if married filing separately) can offset ordinary income and the excess carries forward.".to_string(),
			Some(saving),
			label,
			Some(ymd(year, 12, 31)),
			"https://www.irs.gov/taxtopics/tc409",
			&[
				"The wash sale rule disallows a loss on securities repurchased within 30 days; no specific security is identified here.",
				"The estimate values the offset at your marginal rates; state tax is outside it.",
				"Which asset, if any, to sell is a choice this guidance does not make.",
			],
		));
	}

	if report.balance_due_minor() >= 100_000 {
		if let Some(dates) = estimated_tax_dates(year) {
			out.push(opportunity(
				"us.estimated_tax",
				"Quarterly estimated tax payments",
				format!(
					"This report shows {} still due. To avoid an underpayment penalty, pay at least 90% of {year}'s tax or 100% of the prior year's tax, whichever is smaller; use 110% of the prior year tax if prior-year AGI was more than {} ({} if married filing separately). Payments are due {}.",
					dollar_amount(report.balance_due_minor()),
					dollar_amount(15_000_000),
					dollar_amount(7_500_000),
					date_list(&dates),
				),
				None,
				label,
				Some(dates[3]),
				"https://www.irs.gov/businesses/small-businesses-self-employed/estimated-taxes",
				&[
					"The safe-harbor percentages are the federal ones; state estimated tax is separate.",
					"The prior year\u{2019}s tax is outside these books, so no prior-year safe harbor is computed here.",
				],
			));
		}
	}
	out
}

fn company_opportunities(report: &TaxReport) -> Vec<TaxOpportunity> {
	if report.balance_due_minor() < 50_000 {
		return Vec::new();
	}
	vec![opportunity(
		"us.company_estimated_tax",
		"Corporate estimated tax payments",
		"A corporation generally must pay estimated tax if it expects to owe $500 or more when the return is filed. Payments are due on the 15th day of the 4th, 6th, 9th, and 12th months of the tax year.".to_string(),
		None,
		&report.year.label,
		Some(ymd(report.year.start_year, 12, 15)),
		"https://www.irs.gov/businesses/small-businesses-self-employed/estimated-taxes",
		&[
			"The rule of thumb is the federal one: expected tax of $500 or more when the return is filed.",
			"No underpayment penalty is computed.",
		],
	)]
}

/// A deduction's value at the marginal rates: ordinary room first, then
/// preferential.
fn saving_for_deduction(amount: i64, c: &Individual, table: &UsTaxYearTable) -> i64 {
	if amount <= 0 {
		return 0;
	}
	let ordinary_room = amount.min(c.ordinary_taxable);
	let preferential_room = (amount - ordinary_room).min(c.preferential_taxable);
	let ordinary_rate = marginal_ordinary_rate(
		c.ordinary_taxable,
		table.ordinary_brackets_for(c.filing_status),
	);
	let capital_gains_rate = marginal_capital_gains_rate(c, table);
	ordinary_room * ordinary_rate / 10_000 + preferential_room * capital_gains_rate / 10_000
}

fn marginal_ordinary_rate(taxable_income: i64, bands: &[TaxBand]) -> i64 {
	if taxable_income <= 0 {
		return 0;
	}
	bands
		.iter()
		.find(|band| {
			band.ceiling_minor
				.is_none_or(|ceiling| taxable_income <= ceiling)
		})
		.or(bands.last())
		.map_or(0, |band| band.rate_basis_points)
}

fn marginal_capital_gains_rate(c: &Individual, table: &UsTaxYearTable) -> i64 {
	if c.preferential_taxable <= 0 {
		return 0;
	}
	apply_tax_bands(
		c.preferential_taxable,
		table.long_term_capital_gains_bands_for(c.filing_status),
		c.ordinary_taxable,
	)
	.last()
	.map_or(0, |s| s.rate_basis_points)
}
