//! Nigerian rate tables for 2025 (old PITA/CITA regime) and 2026 (Nigeria Tax
//! Act 2025), with sources and caveats. Amounts are kobo; rates are basis
//! points.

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NgRegime {
	/// The repealed Personal Income Tax and Companies Income Tax Acts, which
	/// still govern 2025 income.
	PitaCita,
	/// The Nigeria Tax Act 2025, from 1 January 2026.
	Nta,
}

#[derive(Clone, Debug)]
pub struct NgTaxTable {
	pub regime: NgRegime,
	pub bands: &'static [TaxBand],
	pub rent_relief_basis_points: i64,
	pub rent_relief_cap_minor: i64,
	pub cra_floor_minor: i64,
	pub cra_percent_basis_points: i64,
	pub cra_share_basis_points: i64,
	pub minimum_tax_basis_points: i64,
	pub cit_basis_points: i64,
	pub cit_medium_basis_points: i64,
	pub medium_company_turnover_floor_minor: i64,
	pub medium_company_turnover_ceiling_minor: i64,
	pub development_levy_basis_points: i64,
	pub tertiary_education_tax_basis_points: i64,
	pub minimum_etr_turnover_minor: i64,
	pub vat_basis_points: i64,
	pub small_company_turnover_ceiling_minor: i64,
	pub small_company_turnover_ceiling_alt_minor: i64,
	pub small_company_fixed_assets_ceiling_minor: i64,
	pub vat_small_business_turnover_ceiling_minor: i64,
	pub vat_small_business_fixed_assets_ceiling_minor: i64,
	pub source_urls: &'static [&'static str],
}

static NTA_BANDS: [TaxBand; 6] = [
	TaxBand::new("First N800,000 at 0%", 0, Some(80_000_000)),
	TaxBand::new("Next N2,200,000 at 15%", 1500, Some(300_000_000)),
	TaxBand::new("Next N9,000,000 at 18%", 1800, Some(1_200_000_000)),
	TaxBand::new("Next N13,000,000 at 21%", 2100, Some(2_500_000_000)),
	TaxBand::new("Next N25,000,000 at 23%", 2300, Some(5_000_000_000)),
	TaxBand::new("Above N50,000,000 at 25%", 2500, None),
];

static PITA_BANDS: [TaxBand; 6] = [
	TaxBand::new("First N300,000 at 7%", 700, Some(30_000_000)),
	TaxBand::new("Next N300,000 at 11%", 1100, Some(60_000_000)),
	TaxBand::new("Next N500,000 at 15%", 1500, Some(110_000_000)),
	TaxBand::new("Next N500,000 at 19%", 1900, Some(160_000_000)),
	TaxBand::new("Next N1,600,000 at 21%", 2100, Some(320_000_000)),
	TaxBand::new("Above N3,200,000 at 24%", 2400, None),
];

pub fn ng_table_2026() -> NgTaxTable {
	NgTaxTable {
		regime: NgRegime::Nta,
		bands: &NTA_BANDS,
		rent_relief_basis_points: 2000,
		rent_relief_cap_minor: 50_000_000,
		cra_floor_minor: 0,
		cra_percent_basis_points: 0,
		cra_share_basis_points: 0,
		minimum_tax_basis_points: 0,
		cit_basis_points: 3000,
		cit_medium_basis_points: 0,
		medium_company_turnover_floor_minor: 0,
		medium_company_turnover_ceiling_minor: 0,
		development_levy_basis_points: 400,
		tertiary_education_tax_basis_points: 0,
		minimum_etr_turnover_minor: 2_000_000_000_000,
		vat_basis_points: 750,
		small_company_turnover_ceiling_minor: 5_000_000_000,
		small_company_turnover_ceiling_alt_minor: 10_000_000_000,
		small_company_fixed_assets_ceiling_minor: 25_000_000_000,
		vat_small_business_turnover_ceiling_minor: 10_000_000_000,
		vat_small_business_fixed_assets_ceiling_minor: 25_000_000_000,
		source_urls: &[
			"https://www.nrs.gov.ng/uploads/NIGERIA_TAX_ACT_2025_ef6bb812a5.pdf",
			"https://tat.gov.ng/Nigeria-Tax-Act-2025.pdf",
		],
	}
}

pub fn ng_table_2025() -> NgTaxTable {
	NgTaxTable {
		regime: NgRegime::PitaCita,
		bands: &PITA_BANDS,
		rent_relief_basis_points: 0,
		rent_relief_cap_minor: 0,
		cra_floor_minor: 20_000_000,
		cra_percent_basis_points: 100,
		cra_share_basis_points: 2000,
		minimum_tax_basis_points: 100,
		cit_basis_points: 3000,
		cit_medium_basis_points: 2000,
		medium_company_turnover_floor_minor: 2_500_000_000,
		medium_company_turnover_ceiling_minor: 10_000_000_000,
		development_levy_basis_points: 0,
		tertiary_education_tax_basis_points: 300,
		minimum_etr_turnover_minor: 0,
		vat_basis_points: 750,
		small_company_turnover_ceiling_minor: 2_500_000_000,
		small_company_turnover_ceiling_alt_minor: 0,
		small_company_fixed_assets_ceiling_minor: 0,
		vat_small_business_turnover_ceiling_minor: 2_500_000_000,
		vat_small_business_fixed_assets_ceiling_minor: 25_000_000_000,
		source_urls: &[
			"https://taxsummaries.pwc.com/nigeria/individual/significant-developments",
			"https://assets.kpmg.com/content/dam/kpmg/ng/pdf/clarification-on-the-exemption-of-small-companies-from-income-tax.pdf",
			"https://www.commenda.io/nigeria/corporate-tax-rates",
		],
	}
}

pub const NG_SUPPORTED_START_YEARS: [i32; 2] = [2025, 2026];

pub fn ng_table(start_year: i32) -> Option<NgTaxTable> {
	match start_year {
		2025 => Some(ng_table_2025()),
		2026 => Some(ng_table_2026()),
		_ => None,
	}
}

/// The Nigeria Tax Act personal bands for `start_year`, carrying the latest
/// table forward; `None` before the Act.
pub fn ng_nta_personal_bands_for(start_year: i32) -> Option<&'static [TaxBand]> {
	if start_year < 2026 {
		return None;
	}
	let latest = *NG_SUPPORTED_START_YEARS.iter().max().expect("a table");
	let table = ng_table(start_year.min(latest))?;
	(table.regime == NgRegime::Nta).then_some(table.bands)
}

pub fn ng_rules_verified_on() -> NaiveDate {
	ymd(2026, 11, 5)
}

fn ng_figures_for(table: &NgTaxTable) -> Vec<TaxFigure> {
	use TaxFigureUnit::CurrencyMinor;
	use TaxFigureUnit::RateBasisPoints;
	let primary = table.regime == NgRegime::Nta;
	let grade = if primary {
		TaxEvidenceGrade::Primary
	} else {
		TaxEvidenceGrade::Secondary
	};
	let source = table.source_urls[0];
	let verified_on = ng_rules_verified_on();
	let figure = |id, value, unit| TaxFigure {
		id,
		value,
		unit,
		source,
		grade,
		verified_on,
	};
	let mut out = if primary {
		vec![
			figure("rentReliefCap", table.rent_relief_cap_minor, CurrencyMinor),
			figure(
				"developmentLevyRate",
				table.development_levy_basis_points,
				RateBasisPoints,
			),
			figure(
				"smallCompanyTurnoverCeiling",
				table.small_company_turnover_ceiling_minor,
				CurrencyMinor,
			),
			figure(
				"minimumEtrTurnover",
				table.minimum_etr_turnover_minor,
				CurrencyMinor,
			),
		]
	} else {
		vec![
			figure(
				"consolidatedReliefAllowanceFloor",
				table.cra_floor_minor,
				CurrencyMinor,
			),
			figure(
				"minimumTaxRate",
				table.minimum_tax_basis_points,
				RateBasisPoints,
			),
			figure(
				"tertiaryEducationTaxRate",
				table.tertiary_education_tax_basis_points,
				RateBasisPoints,
			),
		]
	};
	out.push(figure(
		"companiesIncomeTaxRate",
		table.cit_basis_points,
		RateBasisPoints,
	));
	out.push(figure("vatRate", table.vat_basis_points, RateBasisPoints));
	out
}

pub fn ng_rule_caveats() -> Vec<TaxRuleCaveat> {
	use TaxEvidenceGrade::Inferred;
	use TaxEvidenceGrade::Secondary;
	use TaxSection::*;
	let c = |id, text, grade, recheck_by, sections: &[TaxSection]| {
		caveat(id, text, grade, recheck_by, sections, &[], false)
	};
	vec![
		c(
			"ng.small-company-threshold",
			"The Nigeria Tax Act\u{2019}s 50 million naira small-company turnover conflicts with the Tax Administration Act\u{2019}s 100 million naira small business figure, and no enacted correction was found, so the pack carries both.",
			Secondary,
			ymd(2026, 12, 31),
			&[CompanyReturn, IndirectTax],
		),
		c(
			"ng.transition-guidelines",
			"The Transition Guidelines of 18 June 2026 are known only through law-firm summaries, and the NRS (Establishment) Act text was not read.",
			Secondary,
			ymd(2026, 12, 31),
			&[PersonalReturn, CompanyReturn],
		),
		c(
			"ng.2025-old-regime-secondary",
			"The 2025 old-regime figures come from PwC and KPMG summaries because the PITA and CITA texts were not read.",
			Secondary,
			ymd(2027, 3, 31),
			&[PersonalReturn, SelfEmployment, CompanyReturn, IndirectTax],
		),
		c(
			"ng.filing-dates",
			"The individual filing date for 2026 income (31 March 2027 by default) is inferred, and the PAYE remittance day and return form names are secondary.",
			Inferred,
			ymd(2027, 3, 31),
			&[FilingCalendar],
		),
		c(
			"ng.capital-allowance-and-levy-base",
			"The capital allowance method, the 1 per cent notional carry and whether the development levy sits before or after losses and allowances are unconfirmed.",
			Inferred,
			ymd(2027, 3, 31),
			&[SelfEmployment, CompanyReturn],
		),
		c(
			"ng.wht-rates",
			"The withholding tax rates and the 25 million naira small-supplier exemption come from a 2024 Regulations PDF that was scanned but unread, and whether they survive the repeal is unconfirmed.",
			Secondary,
			ymd(2027, 3, 31),
			&[CompanyReturn],
		),
		c(
			"ng.einvoicing-dates",
			"The e-invoicing rollout dates (large taxpayers from 31 July 2026, medium from 1 July 2026, small from July 2027) come from the press, and one source claims a three-month extension for large taxpayers.",
			Secondary,
			ymd(2026, 12, 31),
			&[IndirectTax],
		),
		c(
			"ng.interest-rate",
			"The 2026 interest Order is sourced, but no published monthly rate was found and the day-count basis is unknown.",
			Secondary,
			ymd(2026, 12, 1),
			&[FilingCalendar],
		),
		c(
			"ng.digital-asset-guidelines",
			"The virtual-asset guidelines were reported as published on 31 July 2026, and the VASP record-retention period is six or seven years depending on the source.",
			Secondary,
			ymd(2026, 12, 31),
			&[CapitalGains, DigitalAssets],
		),
		c(
			"ng.penalty-counting",
			"Month counting for the s.100 and s.101 penalties, the ss.121-122 credit time limit and the UK treaty rates (sources differ) are unconfirmed.",
			Inferred,
			ymd(2027, 3, 31),
			&[FilingCalendar],
		),
		c(
			"ng.minimum-wage-and-contributions",
			"The national minimum wage amount and whether its test is monthly or annual, and the PRA, NHF and NHIS contribution rates, were not researched.",
			Inferred,
			ymd(2027, 3, 31),
			&[Payroll],
		),
	]
}

pub fn ng_rule_set(start_year: i32) -> Option<TaxRuleSet> {
	let table = ng_table(start_year)?;
	let mut set = TaxRuleSet::new(
		start_year,
		1,
		ng_rules_verified_on(),
		table.source_urls.iter().map(|s| (*s).to_string()).collect(),
	)
	.with_figures(ng_figures_for(&table));
	set.caveats = ng_rule_caveats();
	Some(set)
}
