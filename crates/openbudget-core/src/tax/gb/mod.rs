//! The United Kingdom rule pack: Self Assessment for individuals and sole
//! traders, Corporation Tax for companies, VAT summaries and deadlines.
//!
//! A line-for-line port of the earlier server's GB pack. Figures, wording,
//! rounding and line order match it so reports read the same.

pub mod calendar;
pub mod categories;
pub mod corporation_tax;
pub mod rates;

use std::collections::BTreeMap;

use chrono::NaiveDate;

use self::categories::GB_CATEGORIES;
use self::corporation_tax::GbAccountingPeriod;
use self::corporation_tax::GbCorporationTaxAssessment;
use self::corporation_tax::compute_gb_corporation_tax;
use self::corporation_tax::gb_accounting_period_for;
use self::corporation_tax::gb_accounting_period_months;
use self::rates::GB_RATE_SOURCES;
use self::rates::GB_SUPPORTED_START_YEARS;
use self::rates::GbCapitalAllowanceAdditions;
use self::rates::GbCapitalAllowances;
use self::rates::GbIncomeTaxComputation;
use self::rates::GbPaymentsOnAccount;
use self::rates::GbTaxYearRates;
use self::rates::compute_gb_capital_allowances;
use self::rates::compute_gb_income_tax;
use self::rates::compute_gb_payments_on_account;
use self::rates::gb_rates;
use self::rates::gb_rule_set;
use self::rates::gb_rules_verified_on;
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
use super::pack::english_tax_date;
use super::pack::require_tax_deadline_input;
use super::pack::sum_band_tax;
use super::profile::GbStudentLoanPlan;
use super::profile::GbTaxProfile;
use super::profile::TaxProfile;
use super::universal::lookup_map;

pub fn gb_tax_manifest() -> TaxPackManifest {
	use TaxSection::*;
	use TaxSectionCoverage::*;
	TaxPackManifest::new(
		TaxPackMaturity::Preview,
		&[
			(PersonalReturn, Full),
			(SelfEmployment, Full),
			(CompanyReturn, Partial),
			(IndirectTax, Partial),
			(CapitalGains, Partial),
			(DigitalAssets, NotBuilt),
			(FilingCalendar, Partial),
			(Payroll, NotBuilt),
		],
	)
}

pub fn gb_category(code: &str) -> Option<&'static TaxCategory> {
	GB_CATEGORIES.iter().find(|c| c.code == code)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GbTaxRules;

impl TaxRulePack for GbTaxRules {
	fn jurisdiction(&self) -> TaxJurisdiction {
		TaxJurisdiction::Gb
	}

	fn manifest(&self) -> TaxPackManifest {
		gb_tax_manifest()
	}

	fn supported_start_years(&self) -> Vec<i32> {
		GB_SUPPORTED_START_YEARS.to_vec()
	}

	fn tax_year_for(&self, date: NaiveDate) -> TaxYear {
		use chrono::Datelike;
		let starts_this_year = date >= ymd(date.year(), 4, 6);
		gb_tax_year(if starts_this_year {
			date.year()
		} else {
			date.year() - 1
		})
	}

	fn tax_year(&self, start_year: i32) -> PackResult<TaxYear> {
		if !GB_SUPPORTED_START_YEARS.contains(&start_year) {
			return Err(unsupported(start_year));
		}
		Ok(gb_tax_year(start_year))
	}

	fn rule_set(&self, start_year: i32) -> PackResult<TaxRuleSet> {
		gb_rule_set(start_year).ok_or_else(|| unsupported(start_year))
	}

	fn categories_for(&self, kind: EntityKind) -> Vec<TaxCategory> {
		GB_CATEGORIES
			.iter()
			.filter(|c| c.applies_to(kind))
			.cloned()
			.collect()
	}

	fn category(&self, code: &str) -> Option<TaxCategory> {
		gb_category(code).cloned()
	}

	fn map_universal_category(&self, universal_code: &str, kind: EntityKind) -> Option<String> {
		lookup_map(categories::gb_universal_map(kind), universal_code)
	}

	fn report(&self, input: &TaxInput) -> PackResult<TaxReport> {
		let rates = rates_for(input)?;
		let profile = profile_for(input);
		Ok(match profile.common.entity_kind {
			EntityKind::Individual => self.individual_report(profile, input, &rates),
			EntityKind::SoleTrader => self.sole_trader_report(profile, input, &rates),
			EntityKind::Company => self.company_report(profile, input, &rates),
		})
	}

	fn opportunities(&self, input: &TaxInput, report: &TaxReport) -> Vec<TaxOpportunity> {
		let Ok(rates) = rates_for(input) else {
			return Vec::new();
		};
		let profile = profile_for(input);
		match profile.common.entity_kind {
			EntityKind::Individual => individual_opportunities(profile, input, &rates, report),
			EntityKind::SoleTrader => vat_threshold_opportunities(
				input,
				&rates,
				&EntryTotals::of(&input.entries, EntityKind::SoleTrader),
				"gb.se.turnover",
				profile.common.sales_tax_registered,
			),
			EntityKind::Company => vat_threshold_opportunities(
				input,
				&rates,
				&EntryTotals::of(&input.entries, EntityKind::Company),
				"gb.co.turnover",
				profile.common.sales_tax_registered,
			),
		}
	}

	fn deadlines(&self, period: &TaxYear, profile: &TaxProfile) -> PackResult<Vec<TaxDeadline>> {
		require_tax_deadline_input(self, period, profile)?;
		let TaxProfile::Gb(profile) = profile else {
			unreachable!("checked by require_tax_deadline_input");
		};
		Ok(calendar::gb_deadlines(period, profile))
	}
}

fn unsupported(start_year: i32) -> UnsupportedTaxYear {
	UnsupportedTaxYear {
		jurisdiction: TaxJurisdiction::Gb,
		start_year,
	}
}

/// 6 April to 5 April, labelled `2026/27`.
pub fn gb_tax_year(start_year: i32) -> TaxYear {
	let next = start_year + 1;
	TaxYear {
		jurisdiction: TaxJurisdiction::Gb,
		start_year,
		start: ymd(start_year, 4, 6),
		end: ymd(next, 4, 6),
		label: format!("{start_year}/{:02}", next.rem_euclid(100)),
	}
}

fn rates_for(input: &TaxInput) -> PackResult<GbTaxYearRates> {
	assert_eq!(
		input.year.jurisdiction,
		TaxJurisdiction::Gb,
		"input.year is not a United Kingdom tax year"
	);
	gb_rates(input.year.start_year).ok_or_else(|| unsupported(input.year.start_year))
}

fn profile_for(input: &TaxInput) -> &GbTaxProfile {
	match &input.profile {
		TaxProfile::Gb(profile) => profile,
		_ => panic!("input.profile is not a United Kingdom tax profile"),
	}
}

fn gb_profile_of(input: &TaxInput) -> &GbTaxProfile {
	profile_for(input)
}

fn sources() -> Vec<String> {
	GB_RATE_SOURCES.iter().map(|s| (*s).to_string()).collect()
}

struct EntryTotals {
	amounts: BTreeMap<String, i64>,
	counts: BTreeMap<String, i64>,
	uncategorized_count: i64,
}

impl EntryTotals {
	fn of(entries: &[TaxEntry], kind: EntityKind) -> Self {
		let mut amounts = BTreeMap::new();
		let mut counts = BTreeMap::new();
		let mut uncategorized = 0;
		for entry in entries {
			let Some(category) = gb_category(&entry.category_code).filter(|c| c.applies_to(kind))
			else {
				uncategorized += 1;
				continue;
			};
			let amount = if category.kind == TaxCategoryKind::TaxPaid {
				entry.amount_minor
			} else {
				entry.allowable_minor()
			};
			*amounts.entry(entry.category_code.clone()).or_insert(0) += amount;
			*counts.entry(entry.category_code.clone()).or_insert(0) += 1;
		}
		Self {
			amounts,
			counts,
			uncategorized_count: uncategorized,
		}
	}

	fn get(&self, code: &str) -> i64 {
		self.amounts.get(code).copied().unwrap_or(0)
	}

	fn count(&self, code: &str) -> i64 {
		self.counts.get(code).copied().unwrap_or(0)
	}
}

fn category_line(totals: &EntryTotals, code: &str) -> TaxReportLine {
	let category = gb_category(code).expect("a GB category code");
	TaxReportLine {
		label: category.label.to_string(),
		amount_minor: totals.get(code),
		code: Some(code.to_string()),
		report_reference: category.report_reference.map(str::to_string),
		entry_count: totals.count(code),
		figure_id: None,
	}
}

fn line(label: impl Into<String>, amount: i64) -> TaxReportLine {
	TaxReportLine::new(label, amount)
}

fn line_ref(label: impl Into<String>, amount: i64, reference: &str) -> TaxReportLine {
	TaxReportLine {
		report_reference: Some(reference.to_string()),
		..TaxReportLine::new(label, amount)
	}
}

fn expense_codes(kind: EntityKind, depreciation: &str, allowances: &str) -> Vec<&'static str> {
	GB_CATEGORIES
		.iter()
		.filter(|c| {
			c.applies_to(kind)
				&& c.kind == TaxCategoryKind::Expense
				&& c.code != depreciation
				&& c.code != allowances
		})
		.map(|c| c.code)
		.collect()
}

fn sole_trader_expense_codes() -> Vec<&'static str> {
	expense_codes(
		EntityKind::SoleTrader,
		"gb.se.depreciation",
		"gb.se.capital_allowances",
	)
}

fn company_expense_codes() -> Vec<&'static str> {
	expense_codes(
		EntityKind::Company,
		"gb.co.depreciation",
		"gb.co.capital_allowances",
	)
}

struct IndividualFigures {
	totals: EntryTotals,
	linked_profit_minor: i64,
	linked_businesses: i64,
	linked_trading_allowance_used: bool,
	non_savings_minor: i64,
	savings_minor: i64,
	dividends_minor: i64,
	tax: GbIncomeTaxComputation,
	net_gains_minor: i64,
	taxable_gains_minor: i64,
	class4_tax_minor: i64,
	undergraduate_loan_minor: i64,
	postgraduate_loan_minor: i64,
	payments_on_account: GbPaymentsOnAccount,
	trade_profit_minor: i64,
	liabilities: Vec<TaxLiability>,
	total_tax_minor: i64,
}

struct SoleTraderFigures {
	totals: EntryTotals,
	total_expenses_minor: i64,
	depreciation_minor: i64,
	capital_allowances_minor: i64,
	capital_allowances_unrelieved_minor: i64,
	trading_allowance_used: bool,
	trading_allowance_minor: i64,
	net_profit_minor: i64,
	taxable_profit_minor: i64,
	uncategorized_count: i64,
}

struct CompanyFigures {
	totals: EntryTotals,
	depreciation_minor: i64,
	allowances: GbCapitalAllowances,
	accounting_period: GbAccountingPeriod,
	assessment: GbCorporationTaxAssessment,
	trading_profit_minor: i64,
	total_profits_minor: i64,
	chargeable_minor: i64,
	uncategorized_count: i64,
}

struct VatSummary {
	output_minor: i64,
	input_minor: i64,
	due_minor: i64,
	has_entries: bool,
}

impl GbTaxRules {
	fn individual_report(
		&self,
		profile: &GbTaxProfile,
		input: &TaxInput,
		rates: &GbTaxYearRates,
	) -> TaxReport {
		let rules = gb_rule_set(input.year.start_year).expect("rates exist");
		let figures = individual_figures(profile, input, rates);
		let totals = &figures.totals;
		let tax_paid = totals.get("gb.ind.tax_paid");
		let balance = figures.total_tax_minor - tax_paid;
		let mut lines = Vec::new();
		for code in [
			"gb.ind.employment",
			"gb.ind.self_employment",
			"gb.ind.property",
			"gb.ind.other_income",
		] {
			if totals.get(code) != 0 {
				lines.push(category_line(totals, code));
			}
		}
		if figures.linked_profit_minor != 0 {
			lines.push(line_ref(
				if figures.linked_businesses == 1 {
					"Profit from linked sole-trade business".to_string()
				} else {
					format!(
						"Profit from {} linked sole-trade businesses",
						figures.linked_businesses
					)
				},
				figures.linked_profit_minor,
				if figures.linked_trading_allowance_used {
					"SA103F box 76"
				} else {
					"SA103F box 64"
				},
			));
		}
		for code in ["gb.ind.savings", "gb.ind.dividends"] {
			if totals.get(code) != 0 {
				lines.push(category_line(totals, code));
			}
		}
		lines.push(line("Total income", figures.tax.total_income_minor));
		lines.push(TaxReportLine {
			figure_id: Some("personalAllowance".into()),
			..line("Personal allowance", figures.tax.personal_allowance_minor)
		});
		lines.push(line("Taxable income", figures.tax.taxable_income_minor));
		if figures.tax.taxable_non_savings_minor > 0 {
			lines.push(line(
				"Income tax on non-savings income",
				figures.tax.non_savings_tax_minor(),
			));
		}
		if figures.tax.taxable_savings_minor > 0 {
			lines.push(line(
				"Income tax on savings income",
				figures.tax.savings_tax_minor(),
			));
		}
		if figures.tax.taxable_dividends_minor > 0 {
			lines.push(line(
				"Income tax on dividend income",
				figures.tax.dividend_tax_minor(),
			));
		}
		if figures.net_gains_minor > 0 {
			lines.push(line("Chargeable gains", figures.net_gains_minor));
			lines.push(TaxReportLine {
				figure_id: Some("capitalGainsAnnualExemptAmount".into()),
				..line(
					"Capital Gains Tax annual exempt amount",
					figures
						.net_gains_minor
						.min(rates.capital_gains_annual_exempt_amount_minor),
				)
			});
			lines.push(line("Taxable gains", figures.taxable_gains_minor));
		}
		if figures.trade_profit_minor > 0 {
			lines.push(line(
				if figures.trade_profit_minor >= rates.class2_small_profits_threshold_minor {
					"Class 2 National Insurance (treated as paid)"
				} else {
					"Class 2 National Insurance (not payable)"
				},
				0,
			));
		}
		if figures.class4_tax_minor > 0 {
			lines.push(line("Class 4 National Insurance", figures.class4_tax_minor));
		}
		if figures.undergraduate_loan_minor > 0 {
			lines.push(line(
				format!(
					"Student loan repayments ({})",
					student_loan_label(profile.student_loan_plan.expect("a plan"))
				),
				figures.undergraduate_loan_minor,
			));
		}
		if figures.postgraduate_loan_minor > 0 {
			lines.push(line(
				"Student loan repayments (Postgraduate Loan)",
				figures.postgraduate_loan_minor,
			));
		}
		for code in ["gb.ind.pension_contributions", "gb.ind.gift_aid"] {
			if totals.get(code) != 0 {
				lines.push(category_line(totals, code));
			}
		}
		if tax_paid != 0 {
			lines.push(category_line(totals, "gb.ind.tax_paid"));
		}
		let poa = figures.payments_on_account;
		if poa.required {
			lines.push(line(
				format!(
					"First payment on account towards next year, due {}",
					date(poa.first_due)
				),
				poa.instalment_minor,
			));
			lines.push(line(
				format!(
					"Second payment on account towards next year, due {}",
					date(poa.second_due)
				),
				poa.instalment_minor,
			));
		}
		lines.push(line(
			if balance >= 0 {
				"Balance due"
			} else {
				"Refund due"
			},
			balance.abs(),
		));
		let mut sections = vec![TaxSection::PersonalReturn];
		if totals.get("gb.ind.self_employment") != 0 || figures.linked_businesses > 0 {
			sections.push(TaxSection::SelfEmployment);
		}
		if figures.net_gains_minor > 0 {
			sections.push(TaxSection::CapitalGains);
		}
		let keys: Vec<&str> = if profile.student_loan_plan.is_some() || profile.postgraduate_loan {
			vec!["studentLoans"]
		} else {
			Vec::new()
		};
		let manifest = gb_tax_manifest();
		TaxReport {
			year: input.year.clone(),
			entity_kind: EntityKind::Individual,
			lines,
			liabilities: figures.liabilities.clone(),
			already_paid_minor: tax_paid,
			assumptions: individual_assumptions(profile, &figures, rates),
			sources: sources(),
			rules_verified_on: gb_rules_verified_on(),
			rules_version: rules.version_for(TaxJurisdiction::Gb),
			maturity: manifest.maturity,
			coverage: manifest.sections,
			caveats: rules.caveats_touching(&sections, &keys),
			uncategorized_count: figures.totals.uncategorized_count,
		}
	}

	fn sole_trader_report(
		&self,
		profile: &GbTaxProfile,
		input: &TaxInput,
		rates: &GbTaxYearRates,
	) -> TaxReport {
		let rules = gb_rule_set(input.year.start_year).expect("rates exist");
		let figures = sole_trader_figures(&input.entries, rates);
		let totals = &figures.totals;
		let tax_paid = totals.get("gb.se.tax_paid");
		let vat = vat_summary(&input.entries);
		let vat_registered = profile.common.sales_tax_registered;
		let mut liabilities = Vec::new();
		if vat_registered && vat.due_minor != 0 {
			liabilities.push(TaxLiability::new("VAT", vat.due_minor));
		}
		let balance = liabilities.iter().map(|l| l.amount_minor).sum::<i64>() - tax_paid;
		let mut lines = vec![category_line(totals, "gb.se.turnover")];
		if totals.get("gb.se.other_income") != 0 {
			lines.push(category_line(totals, "gb.se.other_income"));
		}
		for code in sole_trader_expense_codes() {
			if totals.get(code) != 0 {
				lines.push(category_line(totals, code));
			}
		}
		if figures.depreciation_minor != 0 {
			lines.push(TaxReportLine {
				code: Some("gb.se.depreciation".into()),
				report_reference: Some("SA103F box 29".into()),
				entry_count: totals.count("gb.se.depreciation"),
				..line(
					"Depreciation (disallowable, added back)",
					figures.depreciation_minor,
				)
			});
		}
		if figures.trading_allowance_used {
			lines.push(line(
				"Allowable expenses recorded (not deducted)",
				figures.total_expenses_minor,
			));
			lines.push(line_ref(
				"Trading income allowance",
				figures.trading_allowance_minor,
				"SA103F box 73",
			));
		} else {
			lines.push(line_ref(
				"Total allowable expenses",
				figures.total_expenses_minor,
				"SA103F box 31",
			));
		}
		if figures.net_profit_minor >= 0 {
			lines.push(line_ref(
				"Net profit",
				figures.net_profit_minor,
				"SA103F box 47",
			));
		} else {
			lines.push(line_ref(
				"Net loss",
				-figures.net_profit_minor,
				"SA103F box 48",
			));
		}
		if figures.capital_allowances_minor != 0 {
			lines.push(TaxReportLine {
				code: Some("gb.se.capital_allowances".into()),
				report_reference: Some("SA103F box 49".into()),
				entry_count: totals.count("gb.se.capital_allowances"),
				figure_id: Some("annualInvestmentAllowance".into()),
				..line(
					"Annual Investment Allowance",
					figures.capital_allowances_minor,
				)
			});
		}
		if figures.capital_allowances_unrelieved_minor > 0 {
			lines.push(line(
				"Capital expenditure above the Annual Investment Allowance cap (no writing-down allowance modelled yet)",
				figures.capital_allowances_unrelieved_minor,
			));
		}
		if figures.taxable_profit_minor >= 0 {
			lines.push(line_ref(
				"Net business profit for tax purposes",
				figures.taxable_profit_minor,
				if figures.trading_allowance_used {
					"SA103F box 76"
				} else {
					"SA103F box 64"
				},
			));
		} else {
			lines.push(line_ref(
				"Net business loss for tax purposes",
				-figures.taxable_profit_minor,
				"SA103F box 65",
			));
		}
		if vat_registered && vat.has_entries {
			push_vat_lines(&mut lines, &vat);
		}
		if tax_paid != 0 {
			lines.push(category_line(totals, "gb.se.tax_paid"));
		}
		if !liabilities.is_empty() {
			lines.push(line(
				if balance >= 0 {
					"Balance due"
				} else {
					"Refund due"
				},
				balance.abs(),
			));
		}
		let mut sections = vec![TaxSection::SelfEmployment];
		if vat_registered && vat.has_entries {
			sections.push(TaxSection::IndirectTax);
		}
		let manifest = gb_tax_manifest();
		TaxReport {
			year: input.year.clone(),
			entity_kind: EntityKind::SoleTrader,
			lines,
			liabilities,
			already_paid_minor: tax_paid,
			assumptions: sole_trader_assumptions(profile, rates),
			sources: sources(),
			rules_verified_on: gb_rules_verified_on(),
			rules_version: rules.version_for(TaxJurisdiction::Gb),
			maturity: manifest.maturity,
			coverage: manifest.sections,
			caveats: rules.caveats_touching(&sections, &[]),
			uncategorized_count: figures.uncategorized_count,
		}
	}

	fn company_report(
		&self,
		profile: &GbTaxProfile,
		input: &TaxInput,
		rates: &GbTaxYearRates,
	) -> TaxReport {
		let rules = gb_rule_set(input.year.start_year).expect("rates exist");
		let figures = company_figures(input, rates);
		let totals = &figures.totals;
		let tax_paid = totals.get("gb.co.tax_paid");
		let vat = vat_summary(&input.entries);
		let vat_registered = profile.common.sales_tax_registered;
		let mut liabilities = Vec::new();
		if figures.chargeable_minor > 0 {
			liabilities.push(TaxLiability::new(
				"Corporation Tax",
				figures.assessment.tax_minor,
			));
		}
		if vat_registered && vat.due_minor != 0 {
			liabilities.push(TaxLiability::new("VAT", vat.due_minor));
		}
		let balance = liabilities.iter().map(|l| l.amount_minor).sum::<i64>() - tax_paid;
		let mut lines = vec![category_line(totals, "gb.co.turnover")];
		for code in company_expense_codes() {
			if totals.get(code) != 0 {
				lines.push(category_line(totals, code));
			}
		}
		if figures.depreciation_minor != 0 {
			lines.push(TaxReportLine {
				code: Some("gb.co.depreciation".into()),
				entry_count: totals.count("gb.co.depreciation"),
				..line(
					"Depreciation (disallowable, added back)",
					figures.depreciation_minor,
				)
			});
		}
		if figures.allowances.annual_investment_allowance_minor != 0 {
			lines.push(TaxReportLine {
				code: Some("gb.co.capital_allowances".into()),
				report_reference: Some("CT600 box 690".into()),
				entry_count: totals.count("gb.co.capital_allowances"),
				figure_id: Some("annualInvestmentAllowance".into()),
				..line(
					"Annual Investment Allowance",
					figures.allowances.annual_investment_allowance_minor,
				)
			});
		}
		if figures.allowances.unrelieved_minor > 0 {
			lines.push(line(
				"Capital expenditure with no allowance yet (pools and writing-down allowances are not modelled)",
				figures.allowances.unrelieved_minor,
			));
		}
		lines.push(line_ref(
			"Trading profit",
			figures.trading_profit_minor,
			"CT600 box 155",
		));
		for code in ["gb.co.other_income", "gb.co.interest_received"] {
			if totals.get(code) != 0 {
				lines.push(category_line(totals, code));
			}
		}
		lines.push(line_ref(
			"Total profits before deductions and reliefs",
			figures.total_profits_minor,
			"CT600 box 235",
		));
		lines.push(line_ref(
			"Profits chargeable to Corporation Tax",
			figures.chargeable_minor,
			"CT600 box 315",
		));
		if figures.chargeable_minor > 0 {
			let assessment = &figures.assessment;
			lines.push(line_ref(
				if assessment.marginal_relief_minor > 0 {
					"Corporation Tax at the main rate"
				} else {
					"Corporation Tax at the small profits rate"
				},
				assessment.gross_tax_minor,
				"CT600 box 430",
			));
			if assessment.marginal_relief_minor > 0 {
				lines.push(line_ref(
					"Marginal relief",
					assessment.marginal_relief_minor,
					"CT600 box 435",
				));
			}
			lines.push(line_ref(
				"Corporation Tax chargeable",
				assessment.tax_minor,
				"CT600 box 440",
			));
		}
		if vat_registered && vat.has_entries {
			push_vat_lines(&mut lines, &vat);
		}
		if tax_paid != 0 {
			lines.push(category_line(totals, "gb.co.tax_paid"));
		}
		if !liabilities.is_empty() {
			lines.push(line(
				if balance >= 0 {
					"Balance due"
				} else {
					"Refund due"
				},
				balance.abs(),
			));
		}
		let mut sections = vec![TaxSection::CompanyReturn];
		if vat_registered && vat.has_entries {
			sections.push(TaxSection::IndirectTax);
		}
		let manifest = gb_tax_manifest();
		TaxReport {
			year: input.year.clone(),
			entity_kind: EntityKind::Company,
			lines,
			liabilities,
			already_paid_minor: tax_paid,
			assumptions: company_assumptions(profile, &figures),
			sources: sources(),
			rules_verified_on: gb_rules_verified_on(),
			rules_version: rules.version_for(TaxJurisdiction::Gb),
			maturity: manifest.maturity,
			coverage: manifest.sections,
			caveats: rules.caveats_touching(&sections, &[]),
			uncategorized_count: figures.uncategorized_count,
		}
	}
}

fn push_vat_lines(lines: &mut Vec<TaxReportLine>, vat: &VatSummary) {
	lines.push(line("VAT charged on sales (output VAT)", vat.output_minor));
	lines.push(line("VAT paid on purchases (input VAT)", vat.input_minor));
	lines.push(line(
		if vat.due_minor >= 0 {
			"VAT due"
		} else {
			"VAT repayable"
		},
		vat.due_minor.abs(),
	));
}

fn individual_figures(
	profile: &GbTaxProfile,
	input: &TaxInput,
	rates: &GbTaxYearRates,
) -> IndividualFigures {
	let totals = EntryTotals::of(&input.entries, EntityKind::Individual);
	let mut linked_profit = 0;
	let mut linked_businesses = 0;
	let mut linked_trading_allowance_used = false;
	for linked in &input.linked {
		if linked.profile.entity_kind() != EntityKind::SoleTrader {
			continue;
		}
		let figures = sole_trader_figures(&linked.entries, rates);
		linked_profit += figures.taxable_profit_minor;
		linked_businesses += 1;
		linked_trading_allowance_used |= figures.trading_allowance_used;
	}
	let non_savings = totals.get("gb.ind.employment")
		+ totals.get("gb.ind.self_employment")
		+ totals.get("gb.ind.property")
		+ totals.get("gb.ind.other_income")
		+ linked_profit;
	let savings = totals.get("gb.ind.savings");
	let dividends = totals.get("gb.ind.dividends");
	let tax = compute_gb_income_tax(
		rates,
		profile.scottish_taxpayer,
		non_savings,
		savings,
		dividends,
		totals.get("gb.ind.pension_contributions"),
		totals.get("gb.ind.gift_aid"),
	);
	let proceeds = totals.get("gb.ind.capital_gains_proceeds");
	let cost = totals.get("gb.ind.capital_gains_cost");
	let net_gains = ((proceeds - cost).max(0) / 100) * 100;
	let taxable_gains = (net_gains - rates.capital_gains_annual_exempt_amount_minor).max(0);
	let remaining_basic_band = (rates.basic_rate_limit_minor - tax.taxable_income_minor).max(0);
	let cgt_slices = apply_tax_bands(
		taxable_gains,
		&[
			TaxBand::new(
				"Capital Gains Tax basic rate",
				rates.capital_gains_basic_rate_basis_points,
				Some(remaining_basic_band),
			),
			TaxBand::new(
				"Capital Gains Tax higher rate",
				rates.capital_gains_higher_rate_basis_points,
				None,
			),
		],
		0,
	);
	let cgt_tax = sum_band_tax(&cgt_slices);
	let trade_profit = (totals.get("gb.ind.self_employment") + linked_profit).max(0);
	let class4_slices = class4_slices(rates, trade_profit);
	let class4_tax = sum_band_tax(&class4_slices);
	let repayment_base = student_loan_repayment_base(rates, &totals, linked_profit);
	let undergraduate_loan = profile
		.student_loan_plan
		.and_then(|plan| rates.student_loan(plan))
		.map_or(0, |terms| terms.repayment_on(repayment_base));
	let postgraduate_loan = if profile.postgraduate_loan {
		rates
			.student_loan(GbStudentLoanPlan::Postgraduate)
			.map_or(0, |terms| terms.repayment_on(repayment_base))
	} else {
		0
	};
	let payments_on_account = compute_gb_payments_on_account(
		rates,
		input.year.start_year,
		tax.total_tax_minor() + class4_tax,
		totals.get("gb.ind.tax_paid"),
	);
	let mut liabilities = Vec::new();
	if tax.taxable_non_savings_minor > 0 {
		liabilities.push(TaxLiability {
			label: if profile.scottish_taxpayer {
				"Income Tax on non-savings income (Scottish rates)".into()
			} else {
				"Income Tax on non-savings income".into()
			},
			amount_minor: tax.non_savings_tax_minor(),
			bands: tax.non_savings_slices.clone(),
		});
	}
	if tax.taxable_savings_minor > 0 {
		liabilities.push(TaxLiability {
			label: "Income Tax on savings income".into(),
			amount_minor: tax.savings_tax_minor(),
			bands: tax.savings_slices.clone(),
		});
	}
	if tax.taxable_dividends_minor > 0 {
		liabilities.push(TaxLiability {
			label: "Income Tax on dividend income".into(),
			amount_minor: tax.dividend_tax_minor(),
			bands: tax.dividend_slices.clone(),
		});
	}
	if taxable_gains > 0 {
		liabilities.push(TaxLiability {
			label: "Capital Gains Tax".into(),
			amount_minor: cgt_tax,
			bands: cgt_slices,
		});
	}
	if class4_tax > 0 {
		liabilities.push(TaxLiability {
			label: "Class 4 National Insurance".into(),
			amount_minor: class4_tax,
			bands: class4_slices,
		});
	}
	if undergraduate_loan > 0 {
		liabilities.push(TaxLiability::new(
			format!(
				"Student loan repayments ({})",
				student_loan_label(profile.student_loan_plan.expect("a plan"))
			),
			undergraduate_loan,
		));
	}
	if postgraduate_loan > 0 {
		liabilities.push(TaxLiability::new(
			"Student loan repayments (Postgraduate Loan)",
			postgraduate_loan,
		));
	}
	let total_tax = liabilities.iter().map(|l| l.amount_minor).sum();
	IndividualFigures {
		totals,
		linked_profit_minor: linked_profit,
		linked_businesses,
		linked_trading_allowance_used,
		non_savings_minor: non_savings,
		savings_minor: savings,
		dividends_minor: dividends,
		tax,
		net_gains_minor: net_gains,
		taxable_gains_minor: taxable_gains,
		class4_tax_minor: class4_tax,
		undergraduate_loan_minor: undergraduate_loan,
		postgraduate_loan_minor: postgraduate_loan,
		payments_on_account,
		trade_profit_minor: trade_profit,
		liabilities,
		total_tax_minor: total_tax,
	}
}

fn class4_slices(rates: &GbTaxYearRates, profit_minor: i64) -> Vec<TaxBandSlice> {
	let profit = (profit_minor / 100) * 100;
	if profit <= rates.class4_lower_profits_limit_minor {
		return Vec::new();
	}
	let main_base =
		profit.min(rates.class4_upper_profits_limit_minor) - rates.class4_lower_profits_limit_minor;
	let mut slices = Vec::new();
	if main_base > 0 {
		slices.push(TaxBandSlice {
			label: "Class 4 main rate".into(),
			base_minor: main_base,
			rate_basis_points: rates.class4_lower_rate_basis_points,
			tax_minor: main_base * rates.class4_lower_rate_basis_points / 10_000,
		});
	}
	if profit > rates.class4_upper_profits_limit_minor {
		let base = profit - rates.class4_upper_profits_limit_minor;
		slices.push(TaxBandSlice {
			label: "Class 4 additional rate".into(),
			base_minor: base,
			rate_basis_points: rates.class4_upper_rate_basis_points,
			tax_minor: base * rates.class4_upper_rate_basis_points / 10_000,
		});
	}
	slices
}

fn student_loan_repayment_base(
	rates: &GbTaxYearRates,
	totals: &EntryTotals,
	linked_profit_minor: i64,
) -> i64 {
	let earned = totals.get("gb.ind.employment")
		+ totals.get("gb.ind.self_employment")
		+ totals.get("gb.ind.property")
		+ totals.get("gb.ind.other_income")
		+ linked_profit_minor;
	let unearned = totals.get("gb.ind.savings") + totals.get("gb.ind.dividends");
	(earned + (unearned - rates.student_loan_unearned_income_threshold_minor).max(0)
		- totals.get("gb.ind.pension_contributions"))
	.max(0)
}

fn sole_trader_figures(entries: &[TaxEntry], rates: &GbTaxYearRates) -> SoleTraderFigures {
	let totals = EntryTotals::of(entries, EntityKind::SoleTrader);
	let turnover = totals.get("gb.se.turnover");
	let other_income = totals.get("gb.se.other_income");
	let depreciation = totals.get("gb.se.depreciation");
	let capital_allowances = totals
		.get("gb.se.capital_allowances")
		.min(rates.annual_investment_allowance_cap_minor);
	let unrelieved = totals.get("gb.se.capital_allowances") - capital_allowances;
	let total_expenses: i64 = sole_trader_expense_codes()
		.iter()
		.map(|code| totals.get(code))
		.sum();
	let gross_income = turnover + other_income;
	let mut trading_allowance_used = false;
	let mut deduction = total_expenses;
	if capital_allowances == 0 && total_expenses < rates.trading_allowance_minor && gross_income > 0
	{
		let allowance = rates.trading_allowance_minor.min(gross_income);
		if allowance > deduction {
			trading_allowance_used = true;
			deduction = allowance;
		}
	}
	let net_profit = gross_income - deduction;
	let taxable_profit = if trading_allowance_used {
		net_profit
	} else {
		net_profit - capital_allowances
	};
	let uncategorized_count = totals.uncategorized_count;
	SoleTraderFigures {
		totals,
		total_expenses_minor: total_expenses,
		depreciation_minor: depreciation,
		capital_allowances_minor: capital_allowances,
		capital_allowances_unrelieved_minor: unrelieved,
		trading_allowance_used,
		trading_allowance_minor: if trading_allowance_used {
			deduction
		} else {
			rates.trading_allowance_minor
		},
		net_profit_minor: net_profit,
		taxable_profit_minor: taxable_profit,
		uncategorized_count,
	}
}

fn company_figures(input: &TaxInput, rates: &GbTaxYearRates) -> CompanyFigures {
	let profile = gb_profile_of(input);
	let totals = EntryTotals::of(&input.entries, EntityKind::Company);
	let turnover = totals.get("gb.co.turnover");
	let other_income = totals.get("gb.co.other_income");
	let interest = totals.get("gb.co.interest_received");
	let depreciation = totals.get("gb.co.depreciation");
	let accounting_period = gb_accounting_period_for(
		&input.year,
		profile.accounting_period_end_month,
		profile.accounting_period_end_day,
	);
	let allowances = compute_gb_capital_allowances(
		rates,
		rates.annual_investment_allowance_cap_minor
			* i64::from(gb_accounting_period_months(&accounting_period))
			/ 12,
		GbCapitalAllowanceAdditions {
			other_qualifying_minor: totals.get("gb.co.capital_allowances"),
			..GbCapitalAllowanceAdditions::default()
		},
		true,
	);
	let total_expenses: i64 = company_expense_codes()
		.iter()
		.map(|code| totals.get(code))
		.sum();
	let trading_profit = turnover - total_expenses - allowances.total_minor();
	let total_profits = trading_profit + other_income + interest;
	let chargeable = total_profits.max(0);
	let assessment =
		compute_gb_corporation_tax(&accounting_period, chargeable, profile.associated_companies);
	let uncategorized_count = totals.uncategorized_count;
	CompanyFigures {
		totals,
		depreciation_minor: depreciation,
		allowances,
		accounting_period,
		assessment,
		trading_profit_minor: trading_profit,
		total_profits_minor: total_profits,
		chargeable_minor: chargeable,
		uncategorized_count,
	}
}

fn vat_summary(entries: &[TaxEntry]) -> VatSummary {
	let mut output = 0;
	let mut input = 0;
	let mut has_entries = false;
	for entry in entries {
		let Some(category) = gb_category(&entry.category_code) else {
			continue;
		};
		match category.kind {
			TaxCategoryKind::Income => {
				if entry.sales_tax_minor != 0 {
					has_entries = true;
					output += entry.sales_tax_minor;
				}
			}
			TaxCategoryKind::Expense => {
				let vat = entry.sales_tax_minor * entry.business_use_percent / 100;
				if vat != 0 {
					has_entries = true;
					input += vat;
				}
			}
			TaxCategoryKind::SalesTaxCollected => {
				has_entries = true;
				output += if entry.sales_tax_minor > 0 {
					entry.sales_tax_minor
				} else {
					entry.amount_minor
				};
			}
			TaxCategoryKind::SalesTaxPaid => {
				has_entries = true;
				let base = if entry.sales_tax_minor > 0 {
					entry.sales_tax_minor
				} else {
					entry.amount_minor
				};
				input += base * entry.business_use_percent / 100;
			}
			_ => {}
		}
	}
	VatSummary {
		output_minor: output,
		input_minor: input,
		due_minor: output - input,
		has_entries,
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IncomeKind {
	NonSavings,
	Savings,
	Dividends,
	Top,
}

fn individual_opportunities(
	profile: &GbTaxProfile,
	input: &TaxInput,
	rates: &GbTaxYearRates,
	report: &TaxReport,
) -> Vec<TaxOpportunity> {
	let figures = individual_figures(profile, input, rates);
	let year_end = ymd(input.year.start_year + 1, 4, 5);
	let rule_year = input.year.label.clone();
	let mut out = Vec::new();
	let mut pension = TaxOpportunity::new(
		"gb.pension_annual_allowance",
		"Pension annual allowance",
		format!(
			"You can pay up to {} into private pensions this year and get tax relief at your marginal rate, capped at 100% of your earnings. Your provider adds 20% at source and any higher-rate relief is claimed through Self Assessment.",
			money(rates.pension_annual_allowance_minor)
		),
		"https://www.gov.uk/tax-on-your-private-pension/annual-allowance",
		rule_year.clone(),
	);
	pension.deadline = Some(year_end);
	pension.assumptions = strings(&[
		"Relief is capped at 100% of UK relevant earnings in the year.",
		"The £60,000 annual allowance assumes no unused allowance carried forward and no taper from adjusted net income above £260,000.",
		"The tax-free cash and the state pension are outside these figures.",
	]);
	out.push(pension);

	let adjusted_net_income = figures.tax.adjusted_net_income_minor;
	let taper_end =
		rates.personal_allowance_income_limit_minor + 2 * rates.personal_allowance_minor;
	if adjusted_net_income > rates.personal_allowance_income_limit_minor
		&& adjusted_net_income <= taper_end
	{
		let needed = adjusted_net_income - rates.personal_allowance_income_limit_minor;
		let marginal = marginal_rate(profile, rates, &figures, IncomeKind::Top);
		let saving = (marginal - rates.pension_relief_at_source_basic_rate_basis_points).max(0)
			* needed / 10_000;
		let mut taper = TaxOpportunity::new(
			"gb.pension_taper",
			"Personal allowance taper and pension contributions",
			format!(
				"Your adjusted net income of {} has reduced your personal allowance to {}. A gross pension contribution of {} would bring it back to {}. Your marginal rate is about {}; after the 20% relief already added at source this is estimated to cut your Self Assessment bill by {}.",
				money(adjusted_net_income),
				money(figures.tax.personal_allowance_minor),
				money(needed),
				money(rates.personal_allowance_minor),
				percent(marginal),
				money(saving)
			),
			"https://www.gov.uk/income-tax-rates",
			rule_year.clone(),
		);
		taper.estimated_saving_minor = Some(saving);
		taper.deadline = Some(year_end);
		taper.assumptions = strings(&[
			"The contribution is a gross personal pension contribution paid before the tax year ends.",
			"The estimate uses your marginal rate on your top slice of income; Scottish rate taxpayers use Scottish rates.",
			"Income recorded outside OpenBudget would change the taper.",
		]);
		out.push(taper);
	}

	let savings_and_dividends = figures.savings_minor + figures.dividends_minor;
	if savings_and_dividends > 0 {
		let sheltered = rates.isa_allowance_minor.min(savings_and_dividends);
		let sheltered_savings = sheltered.min(figures.savings_minor);
		let sheltered_dividends = sheltered - sheltered_savings;
		let scenario = compute_gb_income_tax(
			rates,
			profile.scottish_taxpayer,
			figures.non_savings_minor,
			figures.savings_minor - sheltered_savings,
			figures.dividends_minor - sheltered_dividends,
			0,
			0,
		);
		let saving = figures.tax.total_tax_minor() - scenario.total_tax_minor();
		let mut isa = TaxOpportunity::new(
			"gb.isa_allowance",
			"ISA allowance for savings and dividends",
			format!(
				"You can put {} into ISAs each year, and interest and dividends inside them are tax free. Sheltering the {} of savings income and dividends in this report is estimated to {}.",
				money(rates.isa_allowance_minor),
				money(sheltered),
				if saving > 0 {
					format!("save {}", money(saving))
				} else {
					"save nothing at your current rates, but it protects future growth".to_string()
				}
			),
			"https://www.gov.uk/individual-savings-accounts",
			rule_year.clone(),
		);
		isa.estimated_saving_minor = (saving > 0).then_some(saving);
		isa.deadline = Some(year_end);
		isa.assumptions = strings(&[
			"The estimate compares today\u{2019}s tax with the same income sheltered in an ISA; it does not predict future interest or dividend rates.",
			"The ISA subscription limit is per tax year and cannot be carried forward.",
			"Which ISA product to use is a choice this guidance does not make.",
		]);
		out.push(isa);
	}

	let mut allowance_base = 0;
	for linked in &input.linked {
		if linked.profile.entity_kind() != EntityKind::SoleTrader {
			continue;
		}
		let trade = sole_trader_figures(&linked.entries, rates);
		if !trade.trading_allowance_used {
			continue;
		}
		let saving_base = trade.trading_allowance_minor - trade.total_expenses_minor;
		if saving_base > 0 {
			allowance_base += saving_base;
		}
	}
	if allowance_base > 0 {
		let marginal = marginal_rate(profile, rates, &figures, IncomeKind::NonSavings);
		let saving = allowance_base * marginal / 10_000;
		if saving > 0 {
			let mut allowance = TaxOpportunity::new(
				"gb.trading_allowance",
				"Trading allowance compared with recorded expenses",
				format!(
					"The {} trading allowance replaces actual expenses for a trade. Your recorded expenses are lower, so the allowance is used and is estimated to save {}. It cannot be used with capital allowances.",
					money(rates.trading_allowance_minor),
					money(saving)
				),
				"https://www.gov.uk/guidance/tax-free-allowances-on-property-and-trading-income",
				rule_year.clone(),
			);
			allowance.estimated_saving_minor = Some(saving);
			allowance.deadline = Some(year_end);
			allowance.assumptions = strings(&[
				"The trade\u{2019}s allowable expenses are the ones recorded in OpenBudget; unrecorded costs would change the comparison.",
				"The allowance cannot be claimed in a year the trade claims capital allowances.",
			]);
			out.push(allowance);
		}
	}

	if figures.net_gains_minor > 0
		&& figures.net_gains_minor < rates.capital_gains_annual_exempt_amount_minor
	{
		let unused = rates.capital_gains_annual_exempt_amount_minor - figures.net_gains_minor;
		let rate = if figures.tax.taxable_income_minor + figures.net_gains_minor
			<= rates.basic_rate_limit_minor
		{
			rates.capital_gains_basic_rate_basis_points
		} else {
			rates.capital_gains_higher_rate_basis_points
		};
		let saving = unused * rate / 10_000;
		let mut cgt = TaxOpportunity::new(
			"gb.capital_gains_annual_exempt_amount",
			"Capital Gains Tax annual exempt amount",
			format!(
				"You have {} of the {} annual exempt amount left. Gains up to that amount are tax free; at {} they would otherwise cost {}.",
				money(unused),
				money(rates.capital_gains_annual_exempt_amount_minor),
				percent(rate),
				money(saving)
			),
			"https://www.gov.uk/guidance/capital-gains-tax-rates-and-allowances",
			rule_year.clone(),
		);
		cgt.estimated_saving_minor = Some(saving);
		cgt.deadline = Some(year_end);
		cgt.assumptions = strings(&[
			"The estimate values unused exempt amount at the rate your gains would otherwise bear this year.",
			"Unused exempt amount cannot be carried to a later year.",
			"Disposals and costs are limited to the entries recorded in OpenBudget.",
		]);
		out.push(cgt);
	}

	if let Some(split) = director_split_opportunity(profile, input, rates, &figures) {
		out.push(split);
	}

	let balance = report.balance_due_minor();
	let poa = figures.payments_on_account;
	let instalment_text = if poa.required {
		format!(
			"HMRC also expects two payments on account towards next year: {} by {} and the same again by {}. They are {}% of this year’s Income Tax and Class 4 National Insurance of {} less tax collected at source, and do not cover Capital Gains Tax, student loan repayments or the High Income Child Benefit Charge.",
			money(poa.instalment_minor),
			date(poa.first_due),
			date(poa.second_due),
			rates.payments_on_account_instalment_share_percent,
			money(poa.base_minor)
		)
	} else {
		format!(
			"No payments on account are due towards next year: the statutory rule skips them when the year’s Income Tax and Class 4, less tax collected at source, is under {} or more than {}% of it was collected at source.",
			money(rates.payments_on_account_minimum_minor),
			rates.payments_on_account_collected_share_percent
		)
	};
	let deadline_message = if balance < 0 {
		format!(
			"Your entries show a refund of {} before any payments on account. The return and any payment must reach HMRC by 31 January following the tax year.",
			money(balance.abs())
		)
	} else {
		format!(
			"Your balance due is {}. HMRC will normally ask for it by 31 January. {instalment_text}",
			money(balance)
		)
	};
	let mut deadline = TaxOpportunity::new(
		"gb.self_assessment_deadline",
		"Self Assessment payment deadline",
		deadline_message,
		"https://www.gov.uk/understand-self-assessment-bill/payments-on-account",
		rule_year,
	);
	deadline.deadline = Some(ymd(input.year.start_year + 1, 1, 31));
	deadline.assumptions = strings(&[
		"The balance and instalments follow the entries recorded in OpenBudget only.",
		"Payments on account already made for this year cannot be separated from tax recorded as paid.",
	]);
	out.push(deadline);
	out
}

fn vat_threshold_opportunities(
	input: &TaxInput,
	rates: &GbTaxYearRates,
	totals: &EntryTotals,
	turnover_code: &str,
	sales_tax_registered: bool,
) -> Vec<TaxOpportunity> {
	if sales_tax_registered {
		return Vec::new();
	}
	let turnover = totals.get(turnover_code);
	if turnover < rates.vat_registration_threshold_minor * 3 / 4 {
		return Vec::new();
	}
	let headroom = (rates.vat_registration_threshold_minor - turnover).max(0);
	let mut vat = TaxOpportunity::new(
		"gb.vat_registration_threshold",
		"VAT registration threshold",
		format!(
			"Your turnover is {}. VAT registration becomes due when taxable turnover for any rolling 12 months goes over {}, or is expected to in the next 30 days. You have {} of headroom.",
			money(turnover),
			money(rates.vat_registration_threshold_minor),
			money(headroom)
		),
		"https://www.gov.uk/vat-registration/when-to-register",
		input.year.label.clone(),
	);
	vat.assumptions = strings(&[
		"Turnover is the year\u{2019}s taxable turnover recorded in OpenBudget, not a rolling 12-month total.",
		"Registration may be due earlier under the 30-day expectation rule.",
	]);
	vec![vat]
}

fn director_split_opportunity(
	profile: &GbTaxProfile,
	input: &TaxInput,
	rates: &GbTaxYearRates,
	figures: &IndividualFigures,
) -> Option<TaxOpportunity> {
	for company in &input.linked {
		if company.profile.entity_kind() != EntityKind::Company {
			continue;
		}
		let company_profile = gb_profile_of(company);
		let company = company_figures(company, rates);
		let profit = company.total_profits_minor;
		if profit <= 0 {
			continue;
		}
		let ap = company.accounting_period;
		let associates = company_profile.associated_companies;
		let wages = company.totals.get("gb.co.wages");
		let employment_allowance_available = wages >= rates.class1_secondary_threshold_minor;
		let cost_with = |salary: i64| {
			director_cost(
				profile,
				rates,
				figures,
				profit,
				salary,
				employment_allowance_available,
				&ap,
				associates,
			)
		};
		let dividend_only = cost_with(0);
		let mut candidates = vec![
			rates.class1_lower_earnings_limit_minor,
			rates.class1_secondary_threshold_minor,
			rates.class1_primary_threshold_minor,
			rates.class1_upper_earnings_limit_minor,
			profit,
		];
		candidates.sort_unstable();
		candidates.dedup();
		candidates.retain(|salary| *salary <= profit);
		let mut lowest_cost = dividend_only;
		let mut chosen_salary = 0;
		for salary in candidates {
			let cost = cost_with(salary);
			if cost < lowest_cost {
				lowest_cost = cost;
				chosen_salary = salary;
			}
		}
		let saving = dividend_only - lowest_cost;
		if saving <= 0 {
			continue;
		}
		let mut opportunity = TaxOpportunity::new(
			"gb.director_salary_vs_dividend",
			"Director salary compared with dividends",
			format!(
				"Your company\u{2019}s profit before directors\u{2019} pay and Corporation Tax is {}. As guidance only, taking {} as salary and the rest as dividends is estimated to cost {} in Corporation Tax, employer and employee National Insurance and income tax, against {} for dividends only: a saving of {}. The salaries compared are the year\u{2019}s National Insurance thresholds. Employment Allowance is treated as {}. Assumes the profit is before any pay or dividend to the director and that all profit is distributed; if the books already include the director\u{2019}s pay, treat this as illustrative. This is a comparison to check, not a recommendation.",
				money(profit),
				money(chosen_salary),
				money(lowest_cost),
				money(dividend_only),
				money(saving),
				if employment_allowance_available {
					"available, because the books show wages above the secondary threshold beyond the director\u{2019}s pay"
				} else {
					"unavailable, because a company whose sole director is the only employee paid above the secondary threshold cannot claim it"
				}
			),
			"https://www.gov.uk/tax-on-dividends",
			input.year.label.clone(),
		);
		opportunity.estimated_saving_minor = Some(saving);
		opportunity.deadline = Some(ymd(input.year.start_year + 1, 4, 5));
		opportunity.assumptions = strings(&[
			"The company\u{2019}s profit is before any director\u{2019}s pay or dividend, and all profit is distributed.",
			"The salaries compared are the year\u{2019}s Class 1 National Insurance thresholds from rule data, not a recommended figure.",
			"Dividend legality, the director\u{2019}s other income and shareholdings are outside this comparison; an accountant can check the whole position.",
		]);
		return Some(opportunity);
	}
	None
}

#[allow(clippy::too_many_arguments)]
fn director_cost(
	profile: &GbTaxProfile,
	rates: &GbTaxYearRates,
	figures: &IndividualFigures,
	profit_minor: i64,
	salary_minor: i64,
	employment_allowance_available: bool,
	ap: &GbAccountingPeriod,
	associates: i64,
) -> i64 {
	let mut employer_nic = (salary_minor - rates.class1_secondary_threshold_minor).max(0)
		* rates.class1_employer_rate_basis_points
		/ 10_000;
	if employment_allowance_available {
		employer_nic = (employer_nic - rates.employment_allowance_minor).max(0);
	}
	let company_profit = profit_minor - salary_minor - employer_nic;
	let corporation_tax =
		compute_gb_corporation_tax(ap, company_profit.max(0), associates).tax_minor;
	let dividend = (company_profit - corporation_tax).max(0);
	let tax = compute_gb_income_tax(
		rates,
		profile.scottish_taxpayer,
		figures.non_savings_minor + salary_minor,
		figures.savings_minor,
		figures.dividends_minor + dividend,
		0,
		0,
	);
	corporation_tax
		+ employer_nic
		+ tax.total_tax_minor()
		+ class1_employee_nic(rates, salary_minor)
}

fn class1_employee_nic(rates: &GbTaxYearRates, salary_minor: i64) -> i64 {
	let salary = (salary_minor / 100) * 100;
	let main =
		salary.min(rates.class1_upper_earnings_limit_minor) - rates.class1_primary_threshold_minor;
	let main_nic = if main > 0 {
		main * rates.class1_employee_rate_basis_points / 10_000
	} else {
		0
	};
	let upper_nic = if salary > rates.class1_upper_earnings_limit_minor {
		(salary - rates.class1_upper_earnings_limit_minor)
			* rates.class1_employee_upper_rate_basis_points
			/ 10_000
	} else {
		0
	};
	main_nic + upper_nic
}

fn marginal_rate(
	profile: &GbTaxProfile,
	rates: &GbTaxYearRates,
	figures: &IndividualFigures,
	kind: IncomeKind,
) -> i64 {
	const BUMP: i64 = 10_000;
	let resolved = if kind == IncomeKind::Top {
		if figures.dividends_minor > 0 {
			IncomeKind::Dividends
		} else if figures.savings_minor > 0 {
			IncomeKind::Savings
		} else {
			IncomeKind::NonSavings
		}
	} else {
		kind
	};
	let bump = |k: IncomeKind| if resolved == k { BUMP } else { 0 };
	let bumped = compute_gb_income_tax(
		rates,
		profile.scottish_taxpayer,
		figures.non_savings_minor + bump(IncomeKind::NonSavings),
		figures.savings_minor + bump(IncomeKind::Savings),
		figures.dividends_minor + bump(IncomeKind::Dividends),
		0,
		0,
	);
	(bumped.total_tax_minor() - figures.tax.total_tax_minor()) * 10_000 / BUMP
}

fn individual_assumptions(
	profile: &GbTaxProfile,
	figures: &IndividualFigures,
	rates: &GbTaxYearRates,
) -> Vec<String> {
	let mut out = strings(&[
		"Income is limited to the entries recorded in OpenBudget; income held elsewhere is not included.",
		"The personal allowance is set against non-savings income first, then savings, then dividends.",
		"Taxable income is rounded down to whole pounds and each tax slice down to the penny, in your favour.",
		"The personal allowance tapers by £1 for each full £2 of adjusted net income above £100,000 and is nil from £125,140. Gross pension contributions and Gift Aid donations reduce adjusted net income.",
		"Property income is treated as non-savings income; the £1,000 property allowance and finance cost relief are not modelled.",
	]);
	out.push(if profile.scottish_taxpayer {
		"Scottish rates apply to non-savings income. Savings and dividends are taxed at UK rates, as the Scottish rates do not apply to them.".into()
	} else {
		"England, Wales and Northern Ireland rates apply to non-savings income.".into()
	});
	out.push("The personal savings allowance and the starting rate for savings are decided using the UK basic rate limit.".into());
	out.push("Only the standard personal allowance is claimed. Marriage Allowance, Blind Person’s Allowance and pension band extension are not modelled.".into());
	if figures.totals.get("gb.ind.pension_contributions") != 0
		|| figures.totals.get("gb.ind.gift_aid") != 0
	{
		out.push("Pension contributions and Gift Aid donations are shown as recorded and reduce adjusted net income for the allowance taper; their band extension and scheme-specific relief are not modelled.".into());
	}
	out.push("Trading losses reduce other income but are not carried forward or set against capital gains.".into());
	out.push(format!(
		"Class 2 National Insurance is not charged: profits above {} are treated as paid, and voluntary contributions are not modelled.",
		money(rates.class2_small_profits_threshold_minor)
	));
	out.push("Class 4 National Insurance is charged on the combined profit of all self-employments, rounded down to whole pounds.".into());
	out.push(format!(
		"Student loan repayments follow the SA110 working sheet: earned income plus savings and dividends only above {}, less gross pension contributions, each plan rounded down to whole pounds. An undergraduate plan and a postgraduate loan can run at the same time.",
		money(rates.student_loan_unearned_income_threshold_minor)
	));
	if figures.net_gains_minor > 0 {
		out.push("Capital Gains Tax covers only the disposals entered. Losses, reliefs and the 60-day property return are not modelled; the annual exempt amount is set against the gains.".into());
	}
	let poa = figures.payments_on_account;
	out.push(if poa.required {
		format!(
			"Two payments on account towards next year are estimated at {}% of this year’s Income Tax and Class 4 National Insurance ({} less tax recorded as paid): {} each, due {} and {}. Tax recorded as paid is treated as collected at source; payments on account already made for this year cannot be separated from it.",
			rates.payments_on_account_instalment_share_percent,
			money(poa.base_minor),
			money(poa.instalment_minor),
			date(poa.first_due),
			date(poa.second_due)
		)
	} else {
		format!(
			"No payments on account are due towards next year: the year’s Income Tax and Class 4, less tax recorded as paid, is under {} or more than {}% was collected at source.",
			money(rates.payments_on_account_minimum_minor),
			rates.payments_on_account_collected_share_percent
		)
	});
	out
}

fn sole_trader_assumptions(profile: &GbTaxProfile, rates: &GbTaxYearRates) -> Vec<String> {
	let mut out = strings(&[
		"The figures are the taxable profit of the trade before the personal allowance; the owner’s individual report taxes them.",
		"Entries are treated as the business accounts. Cash basis and traditional accounting are not distinguished.",
		"Profits are computed in pence; the owner’s individual report rounds taxable income down to whole pounds.",
		"The £1,000 trading allowance is used automatically when it is larger than actual allowable expenses, unless capital allowances are claimed. It cannot be used with capital allowances.",
	]);
	out.push(format!(
		"Only the Annual Investment Allowance is modelled, at 100% of the expenditure recorded and capped at {}. Writing-down allowances, balancing charges and cars are not modelled.",
		money(rates.annual_investment_allowance_cap_minor)
	));
	out.push(
		"Depreciation is not deducted; it is shown as a disallowable expense and added back."
			.into(),
	);
	out.push("Business use is applied through each entry’s business use percentage. Stock valuation, private use adjustments, losses carried forward and basis period reform are not modelled.".into());
	out.push(if profile.common.sales_tax_registered {
		"VAT is reported separately and excluded from turnover and expenses. Output VAT comes from sales entries’ sales tax and gb.vat.output; input VAT from purchase entries’ sales tax and gb.vat.input.".into()
	} else {
		"The books are not VAT registered, so no VAT summary is shown.".into()
	});
	out
}

fn company_assumptions(profile: &GbTaxProfile, figures: &CompanyFigures) -> Vec<String> {
	let ap = figures.accounting_period;
	let assessment = &figures.assessment;
	let mut out = vec![format!(
		"The accounting period runs {} to {}: Corporation Tax follows the company’s year end, not the 6 April tax year. The entries recorded in the tax year are assumed to be this period’s accounts.",
		date(ap.start),
		date(ap.end)
	)];
	out.push(if profile.associated_companies > 0 {
		format!(
			"{} associated {} the £50,000 and £250,000 limits by {}.",
			profile.associated_companies,
			if profile.associated_companies == 1 {
				"company divides"
			} else {
				"companies divide"
			},
			profile.associated_companies + 1
		)
	} else {
		"No associated companies: the £50,000 and £250,000 limits are not reduced.".into()
	});
	out.push("No exempt distributions from other companies, so augmented profits equal taxable total profits.".into());
	if assessment.parts.len() > 1 {
		out.push("The accounting period straddles 1 April, so profits are apportioned by day across the financial years it covers and each part is charged for its own financial year.".into());
	} else if let [part] = assessment.parts.as_slice() {
		out.push(format!(
			"The accounting period sits inside the financial year starting 1 April {}.",
			part.financial_year_start_year
		));
	}
	out.extend(strings(&[
		"Corporation Tax is 19% up to £50,000, 25% from £250,000, and the main rate less marginal relief in between, using the 3/200 standard fraction. The rates are held at 19% and 25% for the financial years starting 1 April 2025, 1 April 2026 and 1 April 2027, so parts falling in FY2027 use the same row; the FY2027 hold was confirmed when these figures were checked.",
		"Profits are rounded down to whole pounds and Corporation Tax down to the penny.",
		"No losses, group relief, qualifying donations, research and development relief or ring-fence profits are modelled.",
		"Depreciation is not deducted; it is shown as a disallowable expense and added back.",
	]));
	out.push(format!(
		"The Annual Investment Allowance is capped at {} for this period and never covers cars. Companies can fully expense new and unused main-rate plant and take a 50% first-year allowance on new and unused special-rate plant, but the recorded figure is claimed through the Annual Investment Allowance because the asset types are not recorded. Pools, writing-down allowances and balancing charges are not modelled yet, so any expenditure left unrelieved is shown as such.",
		money(figures.allowances.aia_cap_minor)
	));
	out.push("Employment Allowance is not modelled.".into());
	out.push(if profile.common.sales_tax_registered {
		"VAT is reported separately and excluded from turnover and expenses.".into()
	} else {
		"The company is not VAT registered, so no VAT summary is shown.".into()
	});
	out
}

fn strings(items: &[&str]) -> Vec<String> {
	items.iter().map(|s| (*s).to_string()).collect()
}

fn date(date: NaiveDate) -> String {
	english_tax_date(date)
}

/// `£1,234.50`, pence shown only when non-zero.
pub fn money(amount_minor: i64) -> String {
	format_money("£", amount_minor)
}

/// Thousands-separated money with a symbol, pence only when non-zero.
pub fn format_money(symbol: &str, amount_minor: i64) -> String {
	let negative = amount_minor < 0;
	let absolute = amount_minor.unsigned_abs();
	let whole = (absolute / 100).to_string();
	let pence = absolute % 100;
	let mut out = String::new();
	if negative {
		out.push('-');
	}
	out.push_str(symbol);
	for (index, ch) in whole.chars().enumerate() {
		if index > 0 && (whole.len() - index) % 3 == 0 {
			out.push(',');
		}
		out.push(ch);
	}
	if pence != 0 {
		out.push_str(&format!(".{pence:02}"));
	}
	out
}

/// `20%`, `8.75%`, `42.5%`.
pub fn percent(basis_points: i64) -> String {
	let whole = basis_points / 100;
	let fraction = basis_points.rem_euclid(100);
	if fraction == 0 {
		return format!("{whole}%");
	}
	let digits = format!("{fraction:02}");
	format!("{whole}.{}%", digits.trim_end_matches('0'))
}

fn student_loan_label(plan: GbStudentLoanPlan) -> &'static str {
	match plan {
		GbStudentLoanPlan::Plan1 => "Plan 1",
		GbStudentLoanPlan::Plan2 => "Plan 2",
		GbStudentLoanPlan::Plan4 => "Plan 4",
		GbStudentLoanPlan::Plan5 => "Plan 5",
		GbStudentLoanPlan::Postgraduate => "Postgraduate Loan",
	}
}
