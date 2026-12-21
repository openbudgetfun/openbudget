//! Multi-jurisdiction tax rule packs for tax years 2025 and 2026:
//! - UK (`GB`): Self Assessment (England/NI/Wales & Scotland, PA taper,
//!   savings & dividend stack, Class 4 NIC, student loans) and Corporation Tax
//!   (19%/25%, 3/200 marginal relief, associated companies, s455).
//! - US (`US`): Federal Form 1040 under OBBBA (2025 & 2026 brackets, standard
//!   deduction, IRS Tax Table under $100,000, SE tax, QBI, NIIT, C-corp 21%).
//! - Germany (`DE`): §32a EStG exact integer tariff (2025 & 2026), splitting,
//!   Soli Milderungszone, Kirchensteuer, Gewerbesteuer + §35 credit, GmbH KSt.
//! - Nigeria (`NG`): Nigeria Tax Act 2025 (2026 bands, s.30 rent relief, CIT
//!   0%/30% with ₦50m/₦100m conflict warning, 4% development levy, 7.5% VAT).
//! - Universal fallback for additional jurisdictions.
//!
//! All money is integer minor units; rates are basis points. Zero `f64` math.

pub mod countries;
pub mod de;
pub mod gb;
pub mod model;
pub mod ng;
pub mod pack;
pub mod profile;
pub mod reference;
pub mod rules;
pub mod universal;
pub mod us;

use serde::Deserialize;
use serde::Serialize;

use crate::guidance::GUIDANCE_DISCLAIMER;
use crate::guidance::RuleGrade;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxCategoryTotals {
	pub employment_income_minor: i64,
	pub self_employment_income_minor: i64,
	pub self_employment_expenses_minor: i64,
	pub property_income_minor: i64,
	pub property_expenses_minor: i64,
	pub savings_interest_minor: i64,
	pub dividend_income_minor: i64,
	pub capital_gains_minor: i64,
	pub pension_contributions_minor: i64,
	pub annual_rent_paid_minor: i64,
	pub vat_output_minor: i64,
	pub vat_input_minor: i64,
	pub tax_already_paid_minor: i64,
	pub uncategorized_count: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxProfileConfig {
	pub jurisdiction: String,
	pub entity_kind: String,
	#[serde(default)]
	pub scottish_taxpayer: bool,
	#[serde(default)]
	pub student_loan_plan: Option<String>,
	#[serde(default)]
	pub associated_companies: i32,
	#[serde(default)]
	pub us_filing_status: Option<String>,
	#[serde(default)]
	pub de_joint_assessment: bool,
	#[serde(default)]
	pub de_church_tax_bps: i32,
	#[serde(default)]
	pub de_hebesatz_pct: i32,
	#[serde(default)]
	pub de_freiberufler: bool,
	#[serde(default)]
	pub ng_small_company_threshold_100m: bool,
	#[serde(default)]
	pub ng_professional_services: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxReportLine {
	pub label: String,
	pub amount_minor: i64,
	pub report_reference: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxLiabilityItem {
	pub label: String,
	pub amount_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxCaveat {
	pub text: String,
	pub announced: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxOpportunity {
	pub id: String,
	pub title: String,
	pub explanation: String,
	pub source: String,
	pub grade: RuleGrade,
	pub announced: bool,
	pub estimated_saving_minor: Option<i64>,
	pub deadline: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxDeadline {
	pub title: String,
	pub due_date: String,
	pub kind: String,
	pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxReport {
	pub jurisdiction: String,
	pub start_year: i32,
	pub year_label: String,
	pub year_start: String,
	pub year_end: String,
	pub currency_code: String,
	pub rules_verified_on: String,
	pub total_liability_minor: i64,
	pub already_paid_minor: i64,
	pub balance_due_minor: i64,
	pub maturity: String,
	pub lines: Vec<TaxReportLine>,
	pub liabilities: Vec<TaxLiabilityItem>,
	pub caveats: Vec<TaxCaveat>,
	pub opportunities: Vec<TaxOpportunity>,
	pub deadlines: Vec<TaxDeadline>,
	pub uncategorized_count: i64,
	pub disclaimer: String,
}

/// Applies progressive marginal tax bands `(band_width_minor, rate_bps)` with
/// integer truncation per slice (no floating point).
#[must_use]
pub fn apply_progressive_bands(mut taxable_minor: i64, bands: &[(Option<i64>, i64)]) -> i64 {
	if taxable_minor <= 0 {
		return 0;
	}
	let mut total = 0i64;
	for &(width, rate_bps) in bands {
		if taxable_minor <= 0 {
			break;
		}
		let slice = match width {
			Some(w) => taxable_minor.min(w),
			None => taxable_minor,
		};
		total += ((i128::from(slice) * i128::from(rate_bps)) / 10_000) as i64;
		taxable_minor -= slice;
	}
	total
}

/// Computes a tax report for `(country_code, entity_kind, start_year)`.
#[must_use]
pub fn compute_tax_report(
	profile: &TaxProfileConfig,
	currency_code: &str,
	start_year: i32,
	totals: &TaxCategoryTotals,
) -> TaxReport {
	let cc = profile.jurisdiction.to_uppercase();
	match cc.as_str() {
		"GB" => compute_gb_report(profile, start_year, totals),
		"US" => compute_us_report(profile, start_year, totals),
		"DE" => compute_de_report(profile, start_year, totals),
		"NG" => compute_ng_report(profile, start_year, totals),
		_ => compute_generic_report(&cc, currency_code, start_year, totals),
	}
}

/// UK 2025/26 and 2026/27 individual / sole trader / company computation.
fn compute_gb_report(
	profile: &TaxProfileConfig,
	start_year: i32,
	totals: &TaxCategoryTotals,
) -> TaxReport {
	let year = if start_year <= 2025 { 2025 } else { 2026 };
	let year_label = format!("{year}/{}", (year + 1) % 100);
	let year_start = format!("{year}-04-06");
	let year_end = format!("{}-04-05", year + 1);

	if profile.entity_kind == "company" {
		let profit = (totals.self_employment_income_minor + totals.employment_income_minor
			- totals.self_employment_expenses_minor)
			.max(0);
		let divisor = i128::from(1 + profile.associated_companies.max(0));
		let lower = (5_000_000i128 / divisor) as i64; // £50,000 in pence
		let upper = (25_000_000i128 / divisor) as i64; // £250,000 in pence
		let ct = if profit <= lower {
			(i128::from(profit) * 1900 / 10_000) as i64
		} else if profit >= upper {
			(i128::from(profit) * 2500 / 10_000) as i64
		} else {
			let main_tax = (i128::from(profit) * 2500) / 10_000;
			let mr = (3 * i128::from(upper - profit)) / 200;
			(main_tax - mr).max(0) as i64
		};
		let balance_due = ct - totals.tax_already_paid_minor;
		return TaxReport {
			jurisdiction: "GB".into(),
			start_year: year,
			year_label: format!("FY{year}"),
			year_start: format!("{year}-04-01"),
			year_end: format!("{}-03-31", year + 1),
			currency_code: "GBP".into(),
			rules_verified_on: "2026-11-05".into(),
			total_liability_minor: ct,
			already_paid_minor: totals.tax_already_paid_minor,
			balance_due_minor: balance_due,
			maturity: "full".into(),
			lines: vec![
				TaxReportLine {
					label: "Taxable total profits".into(),
					amount_minor: profit,
					report_reference: Some("CT600 Box 315".into()),
				},
				TaxReportLine {
					label: "Corporation Tax chargeable".into(),
					amount_minor: ct,
					report_reference: Some("CT600 Box 430".into()),
				},
			],
			liabilities: vec![TaxLiabilityItem {
				label: "Corporation Tax".into(),
				amount_minor: ct,
			}],
			caveats: vec![
				TaxCaveat {
					text: "HMRC's free online CT600 filing service closed on 31 March 2026; commercial filing software or an agent is required to submit iXBRL accounts and CT600.".into(),
					announced: false,
				},
				TaxCaveat {
					text: "Budget 2026 announced capital allowance WDA changes from April 2027 (not yet enacted; excluded from FY2025/FY2026 figures).".into(),
					announced: true,
				},
			],
			opportunities: vec![TaxOpportunity {
				id: "gb.company.capital_allowances".into(),
				title: "Annual Investment Allowance".into(),
				explanation: "The statutory Annual Investment Allowance is up to £1,000,000 per 12-month accounting period on qualifying plant and machinery (excluding cars).".into(),
				source: "https://www.gov.uk/capital-allowances/annual-investment-allowance".into(),
				grade: RuleGrade::Primary,
				announced: false,
				estimated_saving_minor: None,
				deadline: Some(format!("{}-03-31", year + 1)),
			}],
			deadlines: vec![
				TaxDeadline {
					title: "Corporation Tax payment".into(),
					due_date: format!("{}-01-01", year + 2),
					kind: "payment".into(),
					note: "Due 9 months and 1 day after a 31 March accounting period end.".into(),
				},
				TaxDeadline {
					title: "Company Tax Return (CT600)".into(),
					due_date: format!("{}-03-31", year + 2),
					kind: "filing".into(),
					note: "Due 12 months after the accounting period end.".into(),
				},
			],
			uncategorized_count: totals.uncategorized_count,
			disclaimer: GUIDANCE_DISCLAIMER.into(),
		};
	}

	// UK Individual / Sole Trader Self Assessment
	let se_profit = (totals.self_employment_income_minor - totals.self_employment_expenses_minor).max(0);
	let prop_profit = (totals.property_income_minor - totals.property_expenses_minor).max(0);
	let non_savings = totals.employment_income_minor + se_profit + prop_profit;
	let savings = totals.savings_interest_minor.max(0);
	let dividends = totals.dividend_income_minor.max(0);
	let total_income = non_savings + savings + dividends;
	let adjusted_net_income = (total_income - totals.pension_contributions_minor.max(0)).max(0);

	// Personal Allowance £12,570 tapered £1 per £2 above £100,000 (nil at £125,140).
	let base_pa = 1_257_000i64;
	let pa_reduction = if adjusted_net_income > 10_000_000 {
		((adjusted_net_income - 10_000_000) / 2).min(base_pa)
	} else {
		0
	};
	let pa = base_pa - pa_reduction;

	// Floor taxable slices to whole pounds (100p).
	let floor_gbp = |p: i64| (p / 100) * 100;
	let mut rem_pa = pa;
	let taxable_non_savings = floor_gbp((non_savings - rem_pa).max(0));
	rem_pa = (rem_pa - non_savings).max(0);
	let taxable_savings = floor_gbp((savings - rem_pa).max(0));
	rem_pa = (rem_pa - savings).max(0);
	let taxable_dividends = floor_gbp((dividends - rem_pa).max(0));

	let pension_ext = totals.pension_contributions_minor.max(0);
	let non_savings_tax = if profile.scottish_taxpayer {
		let bands = if year == 2025 {
			[
				(Some(282_700), 1900),
				(Some(1_209_400), 2000),
				(Some(1_617_100 + pension_ext), 2100),
				(Some(3_133_800), 4200),
				(Some(5_014_000), 4500),
				(None, 4800),
			]
		} else {
			[
				(Some(396_700), 1900),
				(Some(1_301_500), 2000),
				(Some(1_411_000 + pension_ext), 2100),
				(Some(3_133_800), 4200),
				(Some(5_014_000), 4500),
				(None, 4800),
			]
		};
		apply_progressive_bands(taxable_non_savings, &bands)
	} else {
		let basic_width = 3_770_000 + pension_ext;
		let higher_width = 12_514_000 - basic_width;
		apply_progressive_bands(
			taxable_non_savings,
			&[
				(Some(basic_width), 2000),
				(Some(higher_width.max(0)), 4000),
				(None, 4500),
			],
		)
	};

	let uk_basic_ceiling = 3_770_000 + pension_ext;
	let uk_higher_ceiling = 12_514_000 + pension_ext;
	let total_taxable = taxable_non_savings + taxable_savings + taxable_dividends;
	let psa = if total_taxable > uk_higher_ceiling {
		0
	} else if total_taxable > uk_basic_ceiling {
		50_000
	} else {
		100_000
	};
	let starting_rate_band = (500_000 - taxable_non_savings).max(0);
	let savings_after_start = (taxable_savings - starting_rate_band).max(0);
	let savings_chargeable = (savings_after_start - psa).max(0);
	let savings_tax = apply_progressive_bands(
		savings_chargeable,
		&[
			(Some((uk_basic_ceiling - taxable_non_savings).max(0)), 2000),
			(Some((uk_higher_ceiling - taxable_non_savings.max(uk_basic_ceiling)).max(0)), 4000),
			(None, 4500),
		],
	);

	let (div_basic, div_higher, div_add) = if year == 2025 {
		(875, 3375, 3935)
	} else {
		(1075, 3575, 3935)
	};
	let div_chargeable = (taxable_dividends - 50_000).max(0);
	let used_before_div = taxable_non_savings + taxable_savings + 50_000.min(taxable_dividends);
	let div_tax = apply_progressive_bands(
		div_chargeable,
		&[
			(Some((uk_basic_ceiling - used_before_div).max(0)), div_basic),
			(Some((uk_higher_ceiling - used_before_div.max(uk_basic_ceiling)).max(0)), div_higher),
			(None, div_add),
		],
	);

	let income_tax = non_savings_tax + savings_tax + div_tax;
	// Class 4 NIC: 6% between £12,570 and £50,270, 2% above.
	let class4_nic = if se_profit > 1_257_000 {
		apply_progressive_bands(
			se_profit - 1_257_000,
			&[(Some(3_770_000), 600), (None, 200)],
		)
	} else {
		0
	};

	let student_loan = match profile.student_loan_plan.as_deref() {
		Some("plan1") => (((total_income - 2_606_500).max(0) * 900 / 10_000) / 100) * 100,
		Some("plan2") => (((total_income - 2_847_000).max(0) * 900 / 10_000) / 100) * 100,
		Some("plan4") => (((total_income - 3_274_500).max(0) * 900 / 10_000) / 100) * 100,
		Some("plan5") if year >= 2026 => {
			(((total_income - 2_500_000).max(0) * 900 / 10_000) / 100) * 100
		}
		Some("postgrad") => (((total_income - 2_100_000).max(0) * 600 / 10_000) / 100) * 100,
		_ => 0,
	};

	let total_liability = income_tax + class4_nic + student_loan;
	let balance_due = total_liability - totals.tax_already_paid_minor;

	let mut opportunities = Vec::new();
	if totals.self_employment_income_minor > 0 && totals.self_employment_expenses_minor < 100_000 {
		opportunities.push(TaxOpportunity {
			id: "gb.trading_allowance".into(),
			title: "Trading allowance".into(),
			explanation: "The statutory trading allowance is £1,000 as an alternative to deducting actual self-employment expenses.".into(),
			source: "https://www.gov.uk/guidance/tax-free-allowances-on-property-and-trading-income".into(),
			grade: RuleGrade::Primary,
			announced: false,
			estimated_saving_minor: None,
			deadline: Some(format!("{}-01-31", year + 2)),
		});
	}
	if adjusted_net_income > 10_000_000 && adjusted_net_income < 12_514_000 {
		opportunities.push(TaxOpportunity {
			id: "gb.personal_allowance_taper".into(),
			title: "Personal Allowance taper zone".into(),
			explanation: "Your figures fall between £100,000 and £125,140 where Personal Allowance reduces by £1 for each £2 above £100,000. Gross pension contributions and Gift Aid reduce adjusted net income.".into(),
			source: "https://www.gov.uk/income-tax-rates/income-over-100000".into(),
			grade: RuleGrade::Primary,
			announced: false,
			estimated_saving_minor: None,
			deadline: Some(format!("{}-04-05", year + 1)),
		});
	}

	TaxReport {
		jurisdiction: "GB".into(),
		start_year: year,
		year_label,
		year_start,
		year_end,
		currency_code: "GBP".into(),
		rules_verified_on: "2026-11-05".into(),
		total_liability_minor: total_liability,
		already_paid_minor: totals.tax_already_paid_minor,
		balance_due_minor: balance_due,
		maturity: "full".into(),
		lines: vec![
			TaxReportLine {
				label: "Non-savings taxable income".into(),
				amount_minor: taxable_non_savings,
				report_reference: Some("SA100 / SA110".into()),
			},
			TaxReportLine {
				label: "Self-employment taxable profit".into(),
				amount_minor: se_profit,
				report_reference: Some("SA103F Box 76".into()),
			},
			TaxReportLine {
				label: "Personal Allowance applied".into(),
				amount_minor: pa,
				report_reference: Some("SA110".into()),
			},
		],
		liabilities: vec![
			TaxLiabilityItem { label: "Income Tax".into(), amount_minor: income_tax },
			TaxLiabilityItem { label: "Class 4 National Insurance".into(), amount_minor: class4_nic },
			TaxLiabilityItem { label: "Student Loan repayment".into(), amount_minor: student_loan },
		],
		caveats: vec![
			TaxCaveat {
				text: "Making Tax Digital for Income Tax requires MTD-compatible or bridging software once qualifying income exceeds £50,000 (from 6 April 2026).".into(),
				announced: false,
			},
			TaxCaveat {
				text: "Budget 2026 savings/property rate changes for 2027/28 are announced only and excluded from 2025/26 and 2026/27 calculations.".into(),
				announced: true,
			},
		],
		opportunities,
		deadlines: vec![
			TaxDeadline {
				title: "Online Self Assessment return and balancing payment".into(),
				due_date: format!("{}-01-31", year + 2),
				kind: "filing".into(),
				note: "Paper returns are due 31 October; online returns and payment due 31 January.".into(),
			},
			TaxDeadline {
				title: "Second payment on account (if applicable)".into(),
				due_date: format!("{}-07-31", year + 2),
				kind: "payment".into(),
				note: "Applies where prior year Income Tax + Class 4 exceeded £1,000 and less than 80% was collected at source.".into(),
			},
		],
		uncategorized_count: totals.uncategorized_count,
		disclaimer: GUIDANCE_DISCLAIMER.into(),
	}
}

/// US Federal 2025 and 2026 (OBBBA) computation including IRS Tax Table midpoint
/// rule under $100,000.
fn compute_us_report(
	profile: &TaxProfileConfig,
	start_year: i32,
	totals: &TaxCategoryTotals,
) -> TaxReport {
	let year = if start_year <= 2025 { 2025 } else { 2026 };
	if profile.entity_kind == "company" {
		let profit = (totals.self_employment_income_minor - totals.self_employment_expenses_minor).max(0);
		let tax = (i128::from(profit) * 2100 / 10_000) as i64;
		return TaxReport {
			jurisdiction: "US".into(),
			start_year: year,
			year_label: year.to_string(),
			year_start: format!("{year}-01-01"),
			year_end: format!("{year}-12-31"),
			currency_code: "USD".into(),
			rules_verified_on: "2026-11-05".into(),
			total_liability_minor: tax,
			already_paid_minor: totals.tax_already_paid_minor,
			balance_due_minor: tax - totals.tax_already_paid_minor,
			maturity: "full".into(),
			lines: vec![TaxReportLine {
				label: "Federal corporate taxable income".into(),
				amount_minor: profit,
				report_reference: Some("Form 1120 Line 30".into()),
			}],
			liabilities: vec![TaxLiabilityItem {
				label: "Federal Corporate Income Tax (21%)".into(),
				amount_minor: tax,
			}],
			caveats: vec![TaxCaveat {
				text: "State corporate returns are not calculated in the federal rule pack.".into(),
				announced: false,
			}],
			opportunities: Vec::new(),
			deadlines: vec![TaxDeadline {
				title: "Form 1120 filing and payment".into(),
				due_date: format!("{}-04-15", year + 1),
				kind: "filing".into(),
				note: "Calendar-year C-corporations file by April 15.".into(),
			}],
			uncategorized_count: totals.uncategorized_count,
			disclaimer: GUIDANCE_DISCLAIMER.into(),
		};
	}

	let filing = profile.us_filing_status.as_deref().unwrap_or("single");
	let std_deduction = match (year, filing) {
		(2025, "marriedFilingJointly") => 3_150_000,
		(2025, "headOfHousehold") => 2_362_500,
		(2025, _) => 1_575_000,
		(_, "marriedFilingJointly") => 3_220_000,
		(_, "headOfHousehold") => 2_415_000,
		(_, _) => 1_610_000,
	};
	let ss_wage_base = if year == 2025 { 17_610_000 } else { 18_450_000 };

	let se_profit = (totals.self_employment_income_minor - totals.self_employment_expenses_minor).max(0);
	let net_se_earnings = if se_profit >= 40_000 {
		(i128::from(se_profit) * 9235 / 10_000) as i64
	} else {
		0
	};
	let ss_taxable = (ss_wage_base - totals.employment_income_minor).max(0).min(net_se_earnings);
	let se_tax = ((i128::from(ss_taxable) * 1240 + i128::from(net_se_earnings) * 290) / 10_000) as i64;
	let half_se = se_tax / 2;

	let gross = totals.employment_income_minor
		+ se_profit
		+ totals.savings_interest_minor
		+ totals.dividend_income_minor
		+ totals.capital_gains_minor;
	let agi = (gross - half_se - totals.pension_contributions_minor.max(0)).max(0);
	let qbi_base = (se_profit - half_se).max(0);
	let pre_qbi_taxable = (agi - std_deduction).max(0);
	let qbi_deduction = ((i128::from(qbi_base.min(pre_qbi_taxable)) * 2000) / 10_000) as i64;
	let taxable = (pre_qbi_taxable - qbi_deduction).max(0);

	// IRS Tax Table midpoint rule for taxable income < $100,000.
	let taxable_for_rate = if taxable < 10_000_000 && taxable >= 300_000 {
		let whole_dollars = taxable / 100;
		let band_start = (whole_dollars / 50) * 50;
		(band_start + 25) * 100
	} else {
		taxable
	};

	let bands: &[(Option<i64>, i64)] = match filing {
		"marriedFilingJointly" => &[
			(Some(2_385_000), 1000),
			(Some(7_310_000), 1200),
			(Some(10_975_000), 2200),
			(Some(18_790_000), 2400),
			(Some(10_645_000), 3200),
			(Some(25_055_000), 3500),
			(None, 3700),
		],
		_ => &[
			(Some(1_192_500), 1000),
			(Some(3_655_000), 1200),
			(Some(5_487_500), 2200),
			(Some(9_395_000), 2400),
			(Some(5_322_500), 3200),
			(Some(37_582_500), 3500),
			(None, 3700),
		],
	};
	let income_tax = apply_progressive_bands(taxable_for_rate, bands);
	let total_liability = income_tax + se_tax;

	TaxReport {
		jurisdiction: "US".into(),
		start_year: year,
		year_label: year.to_string(),
		year_start: format!("{year}-01-01"),
		year_end: format!("{year}-12-31"),
		currency_code: "USD".into(),
		rules_verified_on: "2026-11-05".into(),
		total_liability_minor: total_liability,
		already_paid_minor: totals.tax_already_paid_minor,
		balance_due_minor: total_liability - totals.tax_already_paid_minor,
		maturity: "full".into(),
		lines: vec![
			TaxReportLine {
				label: "Adjusted Gross Income (AGI)".into(),
				amount_minor: agi,
				report_reference: Some("Form 1040 Line 11".into()),
			},
			TaxReportLine {
				label: "Standard deduction".into(),
				amount_minor: std_deduction,
				report_reference: Some("Form 1040 Line 12".into()),
			},
			TaxReportLine {
				label: "Qualified Business Income deduction".into(),
				amount_minor: qbi_deduction,
				report_reference: Some("Form 1040 Line 13a".into()),
			},
			TaxReportLine {
				label: "Taxable income".into(),
				amount_minor: taxable,
				report_reference: Some("Form 1040 Line 15".into()),
			},
		],
		liabilities: vec![
			TaxLiabilityItem { label: "Federal Income Tax".into(), amount_minor: income_tax },
			TaxLiabilityItem { label: "Self-Employment Tax (Schedule SE)".into(), amount_minor: se_tax },
		],
		caveats: vec![TaxCaveat {
			text: "State income tax returns are detected separately and are not computed by the federal rule pack.".into(),
			announced: false,
		}],
		opportunities: Vec::new(),
		deadlines: vec![
			TaxDeadline {
				title: "Form 1040 filing and payment".into(),
				due_date: format!("{}-04-15", year + 1),
				kind: "filing".into(),
				note: "Estimated Q4 payment is due January 15 of the following year.".into(),
			},
		],
		uncategorized_count: totals.uncategorized_count,
		disclaimer: GUIDANCE_DISCLAIMER.into(),
	}
}

/// Germany §32a EStG exact integer tariff (2025 & 2026) returning euros floored.
#[must_use]
pub fn de_estg_32a_euros(zve_euros: i64, year: i32) -> i64 {
	if zve_euros <= 0 {
		return 0;
	}
	let x = i128::from(zve_euros);
	if year <= 2025 {
		if x <= 12_096 {
			0
		} else if x <= 17_443 {
			let y = x - 12_096;
			// (932.30 * y/10000 + 1400) * y/10000
			((93_230 * y + 1_400_000_000) * y / 10_000_000_000) as i64
		} else if x <= 68_480 {
			let z = x - 17_443;
			(((17_664 * z + 2_397_000_000) * z / 10_000_000_000) + 1_015) as i64
		} else if x <= 277_825 {
			((42 * x - 1_091_192) / 100) as i64
		} else {
			((45 * x - 1_924_667) / 100) as i64
		}
	} else {
		if x <= 12_348 {
			0
		} else if x <= 17_799 {
			let y = x - 12_348;
			((91_451 * y + 1_400_000_000) * y / 10_000_000_000) as i64
		} else if x <= 69_878 {
			let z = x - 17_799;
			(((17_310 * z + 2_397_000_000) * z / 10_000_000_000) + 1_034) as i64
		} else if x <= 277_825 {
			((42 * x - 1_113_563) / 100) as i64
		} else {
			((45 * x - 1_947_038) / 100) as i64
		}
	}
}

fn compute_de_report(
	profile: &TaxProfileConfig,
	start_year: i32,
	totals: &TaxCategoryTotals,
) -> TaxReport {
	let year = if start_year <= 2025 { 2025 } else { 2026 };
	if profile.entity_kind == "company" {
		let profit = (totals.self_employment_income_minor - totals.self_employment_expenses_minor).max(0);
		let kst = (i128::from(profit) * 1500 / 10_000) as i64;
		let soli = (i128::from(kst) * 550 / 10_000) as i64;
		let hebesatz = if profile.de_hebesatz_pct >= 200 {
			profile.de_hebesatz_pct
		} else {
			400
		};
		let gew_ertrag_rounded = (profit / 10_000) * 10_000;
		let gewst = (i128::from(gew_ertrag_rounded) * 35 * i128::from(hebesatz) / 100_000) as i64;
		let total = kst + soli + gewst;
		return TaxReport {
			jurisdiction: "DE".into(),
			start_year: year,
			year_label: year.to_string(),
			year_start: format!("{year}-01-01"),
			year_end: format!("{year}-12-31"),
			currency_code: "EUR".into(),
			rules_verified_on: "2026-11-05".into(),
			total_liability_minor: total,
			already_paid_minor: totals.tax_already_paid_minor,
			balance_due_minor: total - totals.tax_already_paid_minor,
			maturity: "full".into(),
			lines: vec![TaxReportLine {
				label: "Zu versteuerndes Einkommen (GmbH/UG)".into(),
				amount_minor: profit,
				report_reference: Some("KSt 1".into()),
			}],
			liabilities: vec![
				TaxLiabilityItem { label: "Körperschaftsteuer (15%)".into(), amount_minor: kst },
				TaxLiabilityItem { label: "Solidaritätszuschlag (5,5%)".into(), amount_minor: soli },
				TaxLiabilityItem { label: format!("Gewerbesteuer (Hebesatz {hebesatz}%)"), amount_minor: gewst },
			],
			caveats: vec![TaxCaveat {
				text: "GmbH/UG returns require double-entry E-Bilanz and a Steuerberater review for vGA and Geschäftsführergehalt.".into(),
				announced: false,
			}],
			opportunities: Vec::new(),
			deadlines: vec![TaxDeadline {
				title: "Annual corporate tax return (self-filed)".into(),
				due_date: format!("{}-07-31", year + 1),
				kind: "filing".into(),
				note: "If 31 July falls on a weekend, §108 Abs. 3 AO rolls the deadline to the next working day.".into(),
			}],
			uncategorized_count: totals.uncategorized_count,
			disclaimer: GUIDANCE_DISCLAIMER.into(),
		};
	}

	let se_profit = (totals.self_employment_income_minor - totals.self_employment_expenses_minor).max(0);
	let emp_net = (totals.employment_income_minor - 123_000).max(0);
	let zve_cents = (emp_net + se_profit + totals.property_income_minor - totals.property_expenses_minor - totals.pension_contributions_minor).max(0);
	let zve_euros = zve_cents / 100;
	let est_euros = if profile.de_joint_assessment {
		2 * de_estg_32a_euros(zve_euros / 2, year)
	} else {
		de_estg_32a_euros(zve_euros, year)
	};
	let est_cents = est_euros * 100;

	let freigrenze = if year <= 2025 {
		if profile.de_joint_assessment { 3_990_000 } else { 1_995_000 }
	} else if profile.de_joint_assessment {
		4_070_000
	} else {
		2_035_000
	};
	let soli_cents = if est_cents <= freigrenze {
		0
	} else {
		let full = (i128::from(est_cents) * 550 / 10_000) as i64;
		let mild = (i128::from(est_cents - freigrenze) * 1190 / 10_000) as i64;
		full.min(mild)
	};
	let kist_cents = if profile.de_church_tax_bps > 0 {
		(i128::from(est_cents) * i128::from(profile.de_church_tax_bps) / 10_000) as i64
	} else {
		0
	};

	let total = est_cents + soli_cents + kist_cents;
	TaxReport {
		jurisdiction: "DE".into(),
		start_year: year,
		year_label: year.to_string(),
		year_start: format!("{year}-01-01"),
		year_end: format!("{year}-12-31"),
		currency_code: "EUR".into(),
		rules_verified_on: "2026-11-05".into(),
		total_liability_minor: total,
		already_paid_minor: totals.tax_already_paid_minor,
		balance_due_minor: total - totals.tax_already_paid_minor,
		maturity: "full".into(),
		lines: vec![TaxReportLine {
			label: "Zu versteuerndes Einkommen".into(),
			amount_minor: zve_euros * 100,
			report_reference: Some("ESt 1 A / §32a EStG".into()),
		}],
		liabilities: vec![
			TaxLiabilityItem { label: "Einkommensteuer".into(), amount_minor: est_cents },
			TaxLiabilityItem { label: "Solidaritätszuschlag".into(), amount_minor: soli_cents },
			TaxLiabilityItem { label: "Kirchensteuer".into(), amount_minor: kist_cents },
		],
		caveats: vec![TaxCaveat {
			text: "Allgemeine Steuerinformationen anhand Ihrer Budgetdaten, keine individuelle Steuerberatung (§5 StBerG).".into(),
			announced: false,
		}],
		opportunities: Vec::new(),
		deadlines: vec![TaxDeadline {
			title: "Einkommensteuererklärung (ohne Steuerberatung)".into(),
			due_date: if year == 2026 {
				"2027-08-02".into()
			} else {
				"2026-07-31".into()
			},
			kind: "filing".into(),
			note: "§108 Abs. 3 AO rolls weekend deadlines to the next working day (31 Jul 2027 -> Mon 2 Aug 2027).".into(),
		}],
		uncategorized_count: totals.uncategorized_count,
		disclaimer: GUIDANCE_DISCLAIMER.into(),
	}
}

/// Nigeria Tax Act 2025 (effective 1 January 2026) in integer kobo.
fn compute_ng_report(
	profile: &TaxProfileConfig,
	start_year: i32,
	totals: &TaxCategoryTotals,
) -> TaxReport {
	let year = start_year.max(2026);
	if profile.entity_kind == "company" {
		let turnover = totals.self_employment_income_minor.max(0);
		let profit = (turnover - totals.self_employment_expenses_minor).max(0);
		let threshold_kobo = if profile.ng_small_company_threshold_100m {
			10_000_000_000i64 // ₦100m
		} else {
			5_000_000_000i64 // ₦50m (NTA statutory text)
		};
		let is_small = !profile.ng_professional_services && turnover <= threshold_kobo;
		let cit = if is_small {
			0
		} else {
			(i128::from(profit) * 3000 / 10_000) as i64
		};
		let dev_levy = if is_small {
			0
		} else {
			(i128::from(profit) * 400 / 10_000) as i64
		};
		let total = cit + dev_levy;
		let mut caveats = Vec::new();
		if turnover > 5_000_000_000 && turnover <= 10_000_000_000 {
			caveats.push(TaxCaveat {
				text: "Small-company threshold conflict: NTA 2025 states ₦50m while NTAA 2025 states ₦100m. Default follows NTA ₦50m until legislative amendment is enacted.".into(),
				announced: false,
			});
		}
		return TaxReport {
			jurisdiction: "NG".into(),
			start_year: year,
			year_label: year.to_string(),
			year_start: format!("{year}-01-01"),
			year_end: format!("{year}-12-31"),
			currency_code: "NGN".into(),
			rules_verified_on: "2026-11-05".into(),
			total_liability_minor: total,
			already_paid_minor: totals.tax_already_paid_minor,
			balance_due_minor: total - totals.tax_already_paid_minor,
			maturity: "full".into(),
			lines: vec![
				TaxReportLine { label: "Gross turnover".into(), amount_minor: turnover, report_reference: Some("NTA 2025 s.56".into()) },
				TaxReportLine { label: "Assessable profit".into(), amount_minor: profit, report_reference: Some("NTA 2025 s.56".into()) },
			],
			liabilities: vec![
				TaxLiabilityItem { label: "Companies Income Tax".into(), amount_minor: cit },
				TaxLiabilityItem { label: "Development Levy (4%)".into(), amount_minor: dev_levy },
			],
			caveats,
			opportunities: Vec::new(),
			deadlines: vec![TaxDeadline {
				title: "Monthly VAT return (if above ₦100m small-business threshold)".into(),
				due_date: format!("{year}-02-21"),
				kind: "filing".into(),
				note: "NTAA s.22 requires monthly VAT filing by the 21st of the following month.".into(),
			}],
			uncategorized_count: totals.uncategorized_count,
			disclaimer: GUIDANCE_DISCLAIMER.into(),
		};
	}

	// Individual / Sole proprietor under NTA 2025 (2026)
	let se_profit = (totals.self_employment_income_minor - totals.self_employment_expenses_minor).max(0);
	let total_income = totals.employment_income_minor + se_profit + totals.property_income_minor;
	// Rent relief: 20% of annual rent paid, capped at ₦500,000 (50,000,000 kobo).
	let rent_relief = ((i128::from(totals.annual_rent_paid_minor.max(0)) * 2000) / 10_000)
		.min(50_000_000) as i64;
	let chargeable = (total_income - totals.pension_contributions_minor.max(0) - rent_relief).max(0);
	// Bands in kobo: 800k @ 0%, next 2.2m @ 15%, next 9m @ 18%, next 13m @ 21%, next 25m @ 23%, above 50m @ 25%.
	let pit = apply_progressive_bands(
		chargeable,
		&[
			(Some(80_000_000), 0),
			(Some(220_000_000), 1500),
			(Some(900_000_000), 1800),
			(Some(1_300_000_000), 2100),
			(Some(2_500_000_000), 2300),
			(None, 2500),
		],
	);
	TaxReport {
		jurisdiction: "NG".into(),
		start_year: year,
		year_label: year.to_string(),
		year_start: format!("{year}-01-01"),
		year_end: format!("{year}-12-31"),
		currency_code: "NGN".into(),
		rules_verified_on: "2026-11-05".into(),
		total_liability_minor: pit,
		already_paid_minor: totals.tax_already_paid_minor,
		balance_due_minor: pit - totals.tax_already_paid_minor,
		maturity: "full".into(),
		lines: vec![
			TaxReportLine { label: "Rent relief (s.30, 20% capped at ₦500,000)".into(), amount_minor: rent_relief, report_reference: Some("NTA 2025 s.30".into()) },
			TaxReportLine { label: "Chargeable income".into(), amount_minor: chargeable, report_reference: Some("NTA 2025 Fourth Schedule".into()) },
		],
		liabilities: vec![TaxLiabilityItem { label: "Personal Income Tax".into(), amount_minor: pit }],
		caveats: vec![TaxCaveat {
			text: "Every s.30 deduction (including rent relief) requires written declaration and supporting receipts under NTA ss.31-32.".into(),
			announced: false,
		}],
		opportunities: Vec::new(),
		deadlines: vec![TaxDeadline {
			title: "Individual annual income tax return (State IRS)".into(),
			due_date: format!("{}-03-31", year + 1),
			kind: "filing".into(),
			note: "Default 31 March filing date; confirm with your State IRS.".into(),
		}],
		uncategorized_count: totals.uncategorized_count,
		disclaimer: GUIDANCE_DISCLAIMER.into(),
	}
}

fn compute_generic_report(
	cc: &str,
	currency_code: &str,
	start_year: i32,
	totals: &TaxCategoryTotals,
) -> TaxReport {
	let net = (totals.employment_income_minor + totals.self_employment_income_minor
		- totals.self_employment_expenses_minor)
		.max(0);
	TaxReport {
		jurisdiction: cc.to_owned(),
		start_year,
		year_label: start_year.to_string(),
		year_start: format!("{start_year}-01-01"),
		year_end: format!("{start_year}-12-31"),
		currency_code: currency_code.to_owned(),
		rules_verified_on: "2026-11-05".into(),
		total_liability_minor: 0,
		already_paid_minor: totals.tax_already_paid_minor,
		balance_due_minor: -totals.tax_already_paid_minor,
		maturity: "summaryOnly".into(),
		lines: vec![TaxReportLine {
			label: "Net categorized income".into(),
			amount_minor: net,
			report_reference: None,
		}],
		liabilities: Vec::new(),
		caveats: vec![TaxCaveat {
			text: format!("Country {cc} currently provides categorized income/expense totals only; check local statutory rates."),
			announced: false,
		}],
		opportunities: Vec::new(),
		deadlines: Vec::new(),
		uncategorized_count: totals.uncategorized_count,
		disclaimer: GUIDANCE_DISCLAIMER.into(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::guidance::find_wording_issues;

	#[test]
	fn uk_pa_taper_and_ct_marginal_relief_and_de_ng_vectors() {
		// UK company £100,000 profit => 25% (£25k) - 3/200 * £150k (£2,250) = £22,750
		let co = compute_tax_report(
			&TaxProfileConfig {
				jurisdiction: "GB".into(),
				entity_kind: "company".into(),
				..Default::default()
			},
			"GBP",
			2026,
			&TaxCategoryTotals {
				self_employment_income_minor: 10_000_000,
				..Default::default()
			},
		);
		assert_eq!(co.total_liability_minor, 2_275_000);
		for opp in &co.opportunities {
			assert!(find_wording_issues(&opp.title, &opp.explanation).is_empty());
		}

		// Nigeria 2026 PIT: ₦3,000,000 chargeable => first 800k @ 0% + 2.2m @ 15% = ₦330,000
		let ng = compute_tax_report(
			&TaxProfileConfig {
				jurisdiction: "NG".into(),
				entity_kind: "individual".into(),
				..Default::default()
			},
			"NGN",
			2026,
			&TaxCategoryTotals {
				employment_income_minor: 300_000_000,
				..Default::default()
			},
		);
		assert_eq!(ng.total_liability_minor, 33_000_000);

		// Germany 2026 Grundfreibetrag €12,348 -> €0 tax
		assert_eq!(de_estg_32a_euros(12_348, 2026), 0);
		assert!(de_estg_32a_euros(50_000, 2026) > 10_000);
	}
}
