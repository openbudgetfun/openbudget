//! German rule data for calendar years 2025 and 2026, with sources and
//! caveats. Money is cents except the §32a tariff, which the statute states
//! in whole euros; rates are basis points.

use std::collections::BTreeSet;

use chrono::Datelike;
use chrono::NaiveDate;

use crate::tax::model::TaxEvidenceGrade;
use crate::tax::model::TaxFigure;
use crate::tax::model::TaxFigureUnit;
use crate::tax::model::TaxPackManifest;
use crate::tax::model::TaxPackMaturity;
use crate::tax::model::TaxRuleCaveat;
use crate::tax::model::TaxRuleSet;
use crate::tax::model::TaxSection;
use crate::tax::model::TaxSectionCoverage;
use crate::tax::model::caveat;
use crate::tax::model::utc_date;
use crate::tax::model::ymd;
use crate::tax::pack::add_tax_days;
use crate::tax::pack::is_weekend;
use crate::tax::pack::roll_forward_tax_date;

/// The §32a EStG tariff. Thresholds are whole euros; coefficients are
/// hundredths so the quadratic zones stay exact.
#[derive(Clone, Copy, Debug)]
pub struct DeTariff {
	pub grundfreibetrag: i64,
	pub zone_one_end: i64,
	pub zone_two_end: i64,
	pub top_zone_start: i64,
	pub zone_one_coefficient_hundredths: i64,
	pub zone_two_coefficient_hundredths: i64,
	pub zone_two_offset_hundredths: i64,
	pub zone_three_offset_hundredths: i64,
	pub zone_four_offset_hundredths: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct DeAllowances {
	pub werbungskosten_pauschbetrag: i64,
	pub sonderausgaben_pauschbetrag: i64,
	pub sonderausgaben_pauschbetrag_joint: i64,
	pub sparer_pauschbetrag: i64,
	pub sparer_pauschbetrag_joint: i64,
	pub home_office_daily_allowance: i64,
	pub home_office_annual_max: i64,
	pub home_office_room_annual_max: i64,
	pub business_meal_rate_basis_points: i64,
	pub gwg_limit: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct DeSolidaritySurcharge {
	pub rate_basis_points: i64,
	pub mild_rate_basis_points: i64,
	pub freigrenze: i64,
	pub freigrenze_joint: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct DeBusinessTaxes {
	pub corporate_tax_rate_basis_points: i64,
	pub trade_tax_free_amount: i64,
	pub trade_tax_messzahl_basis_points: i64,
	pub assumed_trade_tax_hebesatz: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct DeVatRules {
	pub standard_rate_basis_points: i64,
	pub reduced_rate_basis_points: i64,
	pub small_business_previous_year_turnover: i64,
	pub small_business_current_year_turnover: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct DeInvestmentDeduction {
	pub rate_basis_points: i64,
	pub max_per_business: i64,
	pub profit_limit: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct DeChildRules {
	pub kinderfreibetrag_per_child_minor: i64,
	pub kindergeld_monthly_minor: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct DeCommuterTier {
	pub from_km: i64,
	pub to_km: Option<i64>,
	pub minor_per_km: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct DeCommuterRules {
	pub tiers: &'static [DeCommuterTier],
	pub annual_cap_minor: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct DeTaxTable {
	pub start_year: i32,
	pub tariff: DeTariff,
	pub solidarity: DeSolidaritySurcharge,
	pub allowances: DeAllowances,
	pub business_taxes: DeBusinessTaxes,
	pub vat: DeVatRules,
	pub investment_deduction: DeInvestmentDeduction,
	pub basisrente_max: i64,
	pub children: DeChildRules,
	pub commuter: DeCommuterRules,
}

const ALLOWANCES: DeAllowances = DeAllowances {
	werbungskosten_pauschbetrag: 123_000,
	sonderausgaben_pauschbetrag: 3_600,
	sonderausgaben_pauschbetrag_joint: 7_200,
	sparer_pauschbetrag: 100_000,
	sparer_pauschbetrag_joint: 200_000,
	home_office_daily_allowance: 600,
	home_office_annual_max: 126_000,
	home_office_room_annual_max: 126_000,
	business_meal_rate_basis_points: 7000,
	gwg_limit: 80_000,
};

const BUSINESS_TAXES: DeBusinessTaxes = DeBusinessTaxes {
	corporate_tax_rate_basis_points: 1500,
	trade_tax_free_amount: 2_450_000,
	trade_tax_messzahl_basis_points: 350,
	assumed_trade_tax_hebesatz: 400,
};

const VAT: DeVatRules = DeVatRules {
	standard_rate_basis_points: 1900,
	reduced_rate_basis_points: 700,
	small_business_previous_year_turnover: 2_500_000,
	small_business_current_year_turnover: 10_000_000,
};

const INVESTMENT_DEDUCTION: DeInvestmentDeduction = DeInvestmentDeduction {
	rate_basis_points: 5000,
	max_per_business: 20_000_000,
	profit_limit: 20_000_000,
};

static COMMUTER_2025: [DeCommuterTier; 2] = [
	DeCommuterTier {
		from_km: 1,
		to_km: Some(20),
		minor_per_km: 30,
	},
	DeCommuterTier {
		from_km: 21,
		to_km: None,
		minor_per_km: 38,
	},
];

static COMMUTER_2026: [DeCommuterTier; 1] = [DeCommuterTier {
	from_km: 1,
	to_km: None,
	minor_per_km: 38,
}];

pub const DE_TAX_TABLE_2025: DeTaxTable = DeTaxTable {
	start_year: 2025,
	tariff: DeTariff {
		grundfreibetrag: 12_096,
		zone_one_end: 17_443,
		zone_two_end: 68_480,
		top_zone_start: 277_825,
		zone_one_coefficient_hundredths: 93_230,
		zone_two_coefficient_hundredths: 17_664,
		zone_two_offset_hundredths: 101_513,
		zone_three_offset_hundredths: 1_091_192,
		zone_four_offset_hundredths: 1_924_667,
	},
	solidarity: DeSolidaritySurcharge {
		rate_basis_points: 550,
		mild_rate_basis_points: 1190,
		freigrenze: 1_995_000,
		freigrenze_joint: 3_990_000,
	},
	allowances: ALLOWANCES,
	business_taxes: BUSINESS_TAXES,
	vat: VAT,
	investment_deduction: INVESTMENT_DEDUCTION,
	children: DeChildRules {
		kinderfreibetrag_per_child_minor: 960_000,
		kindergeld_monthly_minor: 25_500,
	},
	commuter: DeCommuterRules {
		tiers: &COMMUTER_2025,
		annual_cap_minor: 450_000,
	},
	basisrente_max: 2_934_400,
};

pub const DE_TAX_TABLE_2026: DeTaxTable = DeTaxTable {
	start_year: 2026,
	tariff: DeTariff {
		grundfreibetrag: 12_348,
		zone_one_end: 17_799,
		zone_two_end: 69_878,
		top_zone_start: 277_825,
		zone_one_coefficient_hundredths: 91_451,
		zone_two_coefficient_hundredths: 17_310,
		zone_two_offset_hundredths: 103_487,
		zone_three_offset_hundredths: 1_113_563,
		zone_four_offset_hundredths: 1_947_038,
	},
	solidarity: DeSolidaritySurcharge {
		rate_basis_points: 550,
		mild_rate_basis_points: 1190,
		freigrenze: 2_035_000,
		freigrenze_joint: 4_070_000,
	},
	allowances: ALLOWANCES,
	business_taxes: BUSINESS_TAXES,
	vat: VAT,
	investment_deduction: INVESTMENT_DEDUCTION,
	children: DeChildRules {
		kinderfreibetrag_per_child_minor: 975_600,
		kindergeld_monthly_minor: 25_900,
	},
	commuter: DeCommuterRules {
		tiers: &COMMUTER_2026,
		annual_cap_minor: 450_000,
	},
	basisrente_max: 3_082_600,
};

pub const DE_SUPPORTED_START_YEARS: [i32; 2] = [2025, 2026];

pub fn de_table(start_year: i32) -> Option<DeTaxTable> {
	match start_year {
		2025 => Some(DE_TAX_TABLE_2025),
		2026 => Some(DE_TAX_TABLE_2026),
		_ => None,
	}
}

pub fn de_rules_verified_on() -> NaiveDate {
	ymd(2026, 11, 5)
}

pub const DE_SOURCES: &[&str] = &[
	"https://www.gesetze-im-internet.de/estg/__32a.html",
	"https://www.bmf-steuerrechner.de/interface/programmablauf.xhtml",
	"https://www.bmf-steuerrechner.de/javax.faces.resource/2025_10_14_Tarifhistorie_Steuerrechner.pdf.xhtml",
	"https://www.recht.bund.de/bgbl/1/2024/449/regelungstext.pdf",
	"https://www.gesetze-im-internet.de/solzg_1995/__3.html",
	"https://www.gesetze-im-internet.de/solzg_1995/__4.html",
	"https://www.gesetze-im-internet.de/estg/__4.html",
	"https://www.gesetze-im-internet.de/estg/__6.html",
	"https://www.gesetze-im-internet.de/estg/__7g.html",
	"https://www.gesetze-im-internet.de/estg/__9.html",
	"https://www.gesetze-im-internet.de/estg/__9a.html",
	"https://www.gesetze-im-internet.de/estg/__10.html",
	"https://www.gesetze-im-internet.de/estg/__10c.html",
	"https://www.gesetze-im-internet.de/estg/__20.html",
	"https://www.gesetze-im-internet.de/estg/__31.html",
	"https://www.gesetze-im-internet.de/estg/__32d.html",
	"https://www.gesetze-im-internet.de/estg/__35.html",
	"https://www.gesetze-im-internet.de/estg/__51a.html",
	"https://www.gesetze-im-internet.de/gewstg/__11.html",
	"https://www.gesetze-im-internet.de/gewstg/__16.html",
	"https://www.gesetze-im-internet.de/kstg_1977/__23.html",
	"https://www.gesetze-im-internet.de/ustg_1980/__12.html",
	"https://www.gesetze-im-internet.de/ustg_1980/__19.html",
	"https://www.gesetze-im-internet.de/ao_1977/__108.html",
	"https://www.gesetze-im-internet.de/ao_1977/__149.html",
	"https://www.gesetze-im-internet.de/svbezgrv_2025/__4.html",
	"https://www.gesetze-im-internet.de/svbezgrv_2026/__4.html",
	"https://www.gesetze-im-internet.de/rvbeitrsbek_2025/----.html",
	"https://www.gesetze-im-internet.de/rvbeitrsbek_2026/----.html",
];

pub fn de_sources() -> Vec<String> {
	DE_SOURCES.iter().map(|s| (*s).to_string()).collect()
}

fn de_figures_for(table: &DeTaxTable) -> Vec<TaxFigure> {
	use TaxEvidenceGrade::Inferred;
	use TaxEvidenceGrade::Primary;
	use TaxEvidenceGrade::Secondary;
	use TaxFigureUnit::CurrencyMinor;
	use TaxFigureUnit::RateBasisPoints;
	let y2025 = table.start_year == 2025;
	let verified_on = de_rules_verified_on();
	let figure = |id, value, unit, source, grade| TaxFigure {
		id,
		value,
		unit,
		source,
		grade,
		verified_on,
	};
	vec![
		figure(
			"grundfreibetrag",
			table.tariff.grundfreibetrag * 100,
			CurrencyMinor,
			"https://www.gesetze-im-internet.de/estg/__32a.html",
			Primary,
		),
		figure(
			"sparerPauschbetrag",
			table.allowances.sparer_pauschbetrag,
			CurrencyMinor,
			"https://www.gesetze-im-internet.de/estg/__20.html",
			Primary,
		),
		figure(
			"werbungskostenPauschbetrag",
			table.allowances.werbungskosten_pauschbetrag,
			CurrencyMinor,
			"https://www.gesetze-im-internet.de/estg/__9a.html",
			Primary,
		),
		figure(
			"soliFreigrenze",
			table.solidarity.freigrenze,
			CurrencyMinor,
			"https://www.gesetze-im-internet.de/solzg_1995/__3.html",
			if y2025 { Secondary } else { Primary },
		),
		figure(
			"basisrenteCap",
			table.basisrente_max,
			CurrencyMinor,
			"https://www.gesetze-im-internet.de/estg/__10.html",
			if y2025 { Inferred } else { Primary },
		),
		figure(
			"gewerbesteuerFreibetrag",
			table.business_taxes.trade_tax_free_amount,
			CurrencyMinor,
			"https://www.gesetze-im-internet.de/gewstg/__11.html",
			Primary,
		),
		figure(
			"koerperschaftsteuerRate",
			table.business_taxes.corporate_tax_rate_basis_points,
			RateBasisPoints,
			"https://www.gesetze-im-internet.de/kstg_1977/__23.html",
			Primary,
		),
		figure(
			"ustStandardRate",
			table.vat.standard_rate_basis_points,
			RateBasisPoints,
			"https://www.gesetze-im-internet.de/ustg_1980/__12.html",
			Primary,
		),
		figure(
			"ustReducedRate",
			table.vat.reduced_rate_basis_points,
			RateBasisPoints,
			"https://www.gesetze-im-internet.de/ustg_1980/__12.html",
			Primary,
		),
		figure(
			"kleinunternehmerPreviousYearLimit",
			table.vat.small_business_previous_year_turnover,
			CurrencyMinor,
			"https://www.gesetze-im-internet.de/ustg_1980/__19.html",
			Primary,
		),
	]
}

pub fn de_rule_caveats() -> Vec<TaxRuleCaveat> {
	use TaxEvidenceGrade::Inferred;
	use TaxEvidenceGrade::Secondary;
	use TaxSection::*;
	let recheck = ymd(2026, 12, 31);
	let c = |id, text, grade, sections: &[TaxSection], announced| {
		caveat(id, text, grade, recheck, sections, &[], announced)
	};
	vec![
		c(
			"de.est-2026-forms",
			"The 2026 ESt forms (Anlage N, S, G, KAP, V, Vorsorgeaufwand, Sonderausgaben, AUS) were not published as of 5 November 2026, so checklists use the 2025 lines.",
			Inferred,
			&[PersonalReturn, SelfEmployment],
			false,
		),
		c(
			"de.soli-2025-secondary",
			"The 2025 Soli Freigrenze of 19,950 euro and the 2025 zone constant of 19,246.67 are secondary; they must be checked against BGBl. 2024 I Nr. 449 and the BMF Tarifhistorie.",
			Secondary,
			&[PersonalReturn],
			false,
		),
		c(
			"de.basisrente-2025",
			"The 2025 Basisrente cap of 29,344 euro and its doubling for joint assessment were not in the research.",
			Inferred,
			&[PersonalReturn],
			false,
		),
		c(
			"de.church-tax-details",
			"Kirchensteuer Kappung, state rates beyond 8 and 9 per cent and the rounding of church tax were not researched.",
			Inferred,
			&[PersonalReturn],
			false,
		),
		c(
			"de.entfernungspauschale-2026-source",
			"The 2026 Entfernungspauschale statutory reference (BGBl. 2025 I Nr. 363) comes from a secondary source.",
			Secondary,
			&[PersonalReturn, SelfEmployment],
			false,
		),
		c(
			"de.announced-2027",
			"Announced but not enacted as of 5 November 2026: the 2027 income tax reform draft, a 280 per cent Gewerbesteuer minimum Hebesatz from 2027, the 2027 social-security contribution ceilings, the 633 euro Minijob limit and the 14.60 euro minimum wage.",
			Secondary,
			&[PersonalReturn, SelfEmployment, CompanyReturn],
			true,
		),
		c(
			"de.not-researched-topics",
			"The Übungsleiter and Ehrenamt allowances, the 2026 restaurant VAT rate, §233a AO interest, Pflichtveranlagung, the §34c foreign tax credit detail, the U1/U2/U3 levies, E-Bilanz, the KSt and GewSt form Kennzahlen, the Lohnsteuer PAP and vGA criteria were not researched.",
			Inferred,
			&[CompanyReturn, Payroll],
			false,
		),
		c(
			"de.anlage-lines",
			"Anlage V lines below Z54 and the Anlage KAP lines after 2025 (which reportedly shift) need a read of the official form.",
			Inferred,
			&[PersonalReturn],
			false,
		),
	]
}

pub fn de_rule_set(start_year: i32) -> Option<TaxRuleSet> {
	let table = de_table(start_year)?;
	let mut set = TaxRuleSet::new(start_year, 1, de_rules_verified_on(), de_sources())
		.with_figures(de_figures_for(&table));
	set.caveats = de_rule_caveats();
	Some(set)
}

pub fn de_tax_manifest() -> TaxPackManifest {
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

/// Self-filers: 31 July of the next year, rolled over weekends and holidays
/// (§108 Abs. 3 AO).
pub fn de_filing_deadline(start_year: i32) -> NaiveDate {
	de_roll_forward(ymd(start_year + 1, 7, 31))
}

/// Advised returns: end of February of the second year, with the Covid-era
/// transition dates for 2020 to 2024.
pub fn de_advisor_filing_deadline(start_year: i32) -> NaiveDate {
	let nominal = match start_year {
		2024 => ymd(2026, 4, 30),
		2023 => ymd(2025, 5, 31),
		2022 => ymd(2024, 7, 31),
		2021 => ymd(2023, 8, 31),
		2020 => ymd(2022, 8, 31),
		_ => utc_date(start_year + 2, 3, 0),
	};
	de_roll_forward(nominal)
}

pub fn de_roll_forward(deadline: NaiveDate) -> NaiveDate {
	roll_forward_tax_date(deadline, is_rest_day)
}

fn is_rest_day(day: NaiveDate) -> bool {
	is_weekend(day) || nationwide_holidays(day.year()).contains(&day)
}

fn nationwide_holidays(year: i32) -> BTreeSet<NaiveDate> {
	let easter = easter_sunday(year);
	let from_easter = |days: i64| add_tax_days(easter, days);
	[
		ymd(year, 1, 1),
		from_easter(-2),
		from_easter(1),
		ymd(year, 5, 1),
		from_easter(39),
		from_easter(50),
		ymd(year, 10, 3),
		ymd(year, 12, 25),
		ymd(year, 12, 26),
	]
	.into_iter()
	.collect()
}

/// Gregorian Easter Sunday (anonymous Gregorian algorithm).
fn easter_sunday(year: i32) -> NaiveDate {
	let a = year.rem_euclid(19);
	let b = year / 100;
	let c = year.rem_euclid(100);
	let d = b / 4;
	let e = b.rem_euclid(4);
	let f = (b + 8) / 25;
	let g = (b - f + 1) / 3;
	let h = (19 * a + b - d - g + 15).rem_euclid(30);
	let i = c / 4;
	let k = c.rem_euclid(4);
	let l = (32 + 2 * e + 2 * i - h - k).rem_euclid(7);
	let m = (a + 11 * h + 22 * l) / 451;
	let month = (h + l - 7 * m + 114) / 31;
	let day = (h + l - 7 * m + 114).rem_euclid(31) + 1;
	utc_date(year, month, day)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn easter_and_the_filing_rolls_match_the_calendar() {
		assert_eq!(easter_sunday(2026), ymd(2026, 4, 5));
		assert_eq!(easter_sunday(2027), ymd(2027, 3, 28));
		// 31 July 2027 is a Saturday.
		assert_eq!(de_filing_deadline(2026), ymd(2027, 8, 2));
		// 28 February 2027 is a Sunday.
		assert_eq!(de_advisor_filing_deadline(2025), ymd(2027, 3, 1));
	}
}
