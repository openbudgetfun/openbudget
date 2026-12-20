//! The German rule pack: Einkommensteuer with Soli, Kirchensteuer and
//! Abgeltungsteuer; the EÜR with Gewerbesteuer and §35; Körperschaftsteuer;
//! and Umsatzsteuer, for 2025 and 2026.
//!
//! A port of the earlier pack. User-facing text is German, as the earlier
//! pack wrote it; integer division truncates as the earlier engine's did.

pub mod calendar;
pub mod categories;
pub mod tables;
pub mod tariff;

use std::collections::BTreeMap;

use chrono::Datelike;
use chrono::NaiveDate;

use self::categories::DE_COMPANY_CATEGORIES;
use self::categories::DE_INDIVIDUAL_CATEGORIES;
use self::categories::DE_SOLE_TRADER_CATEGORIES;
use self::categories::de_universal_map;
use self::tables::DE_SUPPORTED_START_YEARS;
use self::tables::DeTaxTable;
use self::tables::de_advisor_filing_deadline;
use self::tables::de_filing_deadline;
use self::tables::de_rule_set;
use self::tables::de_rules_verified_on;
use self::tables::de_sources;
use self::tables::de_table;
use self::tables::de_tax_manifest;
use self::tariff::de_basisrente_cap_minor;
use self::tariff::de_capital_income_soli_minor;
use self::tariff::de_capital_income_tax_minor;
use self::tariff::de_child_allowance_minor;
use self::tariff::de_entfernungspauschale_minor;
use self::tariff::de_income_tax_minor;
use self::tariff::de_kindergeld_minor;
use self::tariff::de_marginal_rate_basis_points;
use self::tariff::de_section_35_credit_minor;
use self::tariff::de_solidarity_surcharge_minor;
use self::tariff::de_tariff_slices;
use self::tariff::de_trade_tax_messbetrag_minor;
use self::tariff::de_trade_tax_minor;
use super::model::EntityKind;
use super::model::TaxBandSlice;
use super::model::TaxCategory;
use super::model::TaxCategoryKind;
use super::model::TaxDeadline;
use super::model::TaxEntry;
use super::model::TaxEvidenceGrade;
use super::model::TaxJurisdiction;
use super::model::TaxLiability;
use super::model::TaxOpportunity;
use super::model::TaxPackManifest;
use super::model::TaxReport;
use super::model::TaxReportLine;
use super::model::TaxRuleSet;
use super::model::TaxSection;
use super::model::TaxYear;
use super::model::ymd;
use super::pack::PackResult;
use super::pack::TaxInput;
use super::pack::TaxRulePack;
use super::pack::UnsupportedTaxYear;
use super::pack::require_tax_deadline_input;
use super::pack::totals_by_category;
use super::profile::DeEinkunftsArt;
use super::profile::DeTaxProfile;
use super::profile::TaxProfile;
use super::universal::lookup_map;

/// The last table holding `code` wins, as the earlier code-keyed map did.
pub fn de_category(code: &str) -> Option<&'static TaxCategory> {
	DE_COMPANY_CATEGORIES
		.iter()
		.chain(DE_SOLE_TRADER_CATEGORIES)
		.chain(DE_INDIVIDUAL_CATEGORIES)
		.find(|c| c.code == code)
}

/// The calendar year. Unlike the US and NG packs, a year without rule data
/// has no German period.
pub fn de_tax_year(start_year: i32) -> TaxYear {
	TaxYear {
		jurisdiction: TaxJurisdiction::De,
		start_year,
		start: ymd(start_year, 1, 1),
		end: ymd(start_year + 1, 1, 1),
		label: start_year.to_string(),
	}
}

fn unsupported(start_year: i32) -> UnsupportedTaxYear {
	UnsupportedTaxYear {
		jurisdiction: TaxJurisdiction::De,
		start_year,
	}
}

fn table_for(start_year: i32) -> PackResult<DeTaxTable> {
	de_table(start_year).ok_or_else(|| unsupported(start_year))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DeTaxRules;

impl TaxRulePack for DeTaxRules {
	fn jurisdiction(&self) -> TaxJurisdiction {
		TaxJurisdiction::De
	}

	fn manifest(&self) -> TaxPackManifest {
		de_tax_manifest()
	}

	fn supported_start_years(&self) -> Vec<i32> {
		DE_SUPPORTED_START_YEARS.to_vec()
	}

	fn tax_year_for(&self, date: NaiveDate) -> TaxYear {
		de_tax_year(date.year())
	}

	fn tax_year(&self, start_year: i32) -> PackResult<TaxYear> {
		table_for(start_year)?;
		Ok(de_tax_year(start_year))
	}

	fn rule_set(&self, start_year: i32) -> PackResult<TaxRuleSet> {
		de_rule_set(start_year).ok_or_else(|| unsupported(start_year))
	}

	fn categories_for(&self, kind: EntityKind) -> Vec<TaxCategory> {
		match kind {
			EntityKind::Individual => DE_INDIVIDUAL_CATEGORIES,
			EntityKind::SoleTrader => DE_SOLE_TRADER_CATEGORIES,
			EntityKind::Company => DE_COMPANY_CATEGORIES,
		}
		.to_vec()
	}

	fn category(&self, code: &str) -> Option<TaxCategory> {
		de_category(code).cloned()
	}

	fn map_universal_category(&self, universal_code: &str, kind: EntityKind) -> Option<String> {
		lookup_map(de_universal_map(kind), universal_code)
	}

	fn report(&self, input: &TaxInput) -> PackResult<TaxReport> {
		let table = table_for(input.year.start_year)?;
		let TaxProfile::De(profile) = &input.profile else {
			panic!("input.profile is not a German tax profile");
		};
		Ok(match profile.common.entity_kind {
			EntityKind::Individual => individual_report(input, profile, &table),
			EntityKind::SoleTrader => sole_trader_report(input, profile, &table),
			EntityKind::Company => company_report(input, profile, &table),
		})
	}

	fn opportunities(&self, input: &TaxInput, _report: &TaxReport) -> Vec<TaxOpportunity> {
		let Ok(table) = table_for(input.year.start_year) else {
			return Vec::new();
		};
		let TaxProfile::De(profile) = &input.profile else {
			return Vec::new();
		};
		let mut out = vec![filing_deadline_opportunity(&table)];
		out.extend(match profile.common.entity_kind {
			EntityKind::Individual => individual_opportunities(input, profile, &table),
			EntityKind::SoleTrader => sole_trader_opportunities(input, profile, &table),
			EntityKind::Company => small_business_opportunity(input, profile, &table),
		});
		out
	}

	fn deadlines(&self, period: &TaxYear, profile: &TaxProfile) -> PackResult<Vec<TaxDeadline>> {
		require_tax_deadline_input(self, period, profile)?;
		let TaxProfile::De(profile) = profile else {
			unreachable!("checked by require_tax_deadline_input");
		};
		Ok(calendar::de_deadlines(period, profile))
	}
}

fn de_profile(profile: &TaxProfile) -> Option<&DeTaxProfile> {
	match profile {
		TaxProfile::De(p) => Some(p),
		_ => None,
	}
}

/// `1.234 Euro`: whole euros, truncated, with dot groups.
pub fn de_euro(minor: i64) -> String {
	let digits = (minor / 100).to_string();
	let len = digits.len();
	let mut out = String::new();
	for (index, ch) in digits.chars().enumerate() {
		if index > 0 && (len - index) % 3 == 0 {
			out.push('.');
		}
		out.push(ch);
	}
	format!("{out} Euro")
}

/// `31.07.2027`.
pub fn de_date(value: NaiveDate) -> String {
	format!("{:02}.{:02}.{}", value.day(), value.month(), value.year())
}

pub fn de_charges_vat(profile: &DeTaxProfile) -> bool {
	profile.common.sales_tax_registered && !profile.small_business_exemption
}

type Totals = BTreeMap<String, i64>;

fn get(totals: &Totals, code: &str) -> i64 {
	totals.get(code).copied().unwrap_or(0)
}

/// Gross business share per category; net of VAT only when the books charge
/// it. Business meals keep their deductible 70%.
fn totals_for(input: &TaxInput, net_amounts: bool, table: &DeTaxTable) -> Totals {
	let amount_of = |entry: &TaxEntry| {
		let gross = entry.amount_minor * entry.business_use_percent / 100;
		let kind = de_category(&entry.category_code).map(|c| c.kind);
		if matches!(
			kind,
			Some(TaxCategoryKind::SalesTaxCollected | TaxCategoryKind::SalesTaxPaid)
		) {
			return gross;
		}
		if net_amounts {
			entry.allowable_minor()
		} else {
			gross
		}
	};
	let mut totals = totals_by_category(&input.entries, Some(&amount_of));
	for code in ["de.euer.bewirtung", "de.co.bewirtung"] {
		if let Some(amount) = totals.get_mut(code) {
			*amount = *amount * table.allowances.business_meal_rate_basis_points / 10_000;
		}
	}
	totals
}

fn balance(totals: &Totals) -> i64 {
	totals
		.iter()
		.map(|(code, amount)| match de_category(code).map(|c| c.kind) {
			Some(TaxCategoryKind::Income) => *amount,
			Some(TaxCategoryKind::Expense) => -*amount,
			_ => 0,
		})
		.sum()
}

fn entry_counts(input: &TaxInput) -> BTreeMap<String, i64> {
	let mut counts = BTreeMap::new();
	for entry in &input.entries {
		*counts.entry(entry.category_code.clone()).or_insert(0) += 1;
	}
	counts
}

fn uncategorized_count(input: &TaxInput) -> i64 {
	input
		.entries
		.iter()
		.filter(|e| de_category(&e.category_code).is_none())
		.count() as i64
}

fn is_sales_tax_category(category: &TaxCategory) -> bool {
	matches!(
		category.kind,
		TaxCategoryKind::SalesTaxCollected | TaxCategoryKind::SalesTaxPaid
	)
}

fn sign(kind: TaxCategoryKind) -> i64 {
	match kind {
		TaxCategoryKind::Expense | TaxCategoryKind::Relief | TaxCategoryKind::SalesTaxPaid => -1,
		_ => 1,
	}
}

fn category_line(code: &str, totals: &Totals, counts: &BTreeMap<String, i64>) -> TaxReportLine {
	let category = de_category(code).expect("a German category code");
	TaxReportLine {
		label: category.label.to_string(),
		amount_minor: get(totals, code) * sign(category.kind),
		code: Some(code.to_string()),
		report_reference: category.report_reference.map(str::to_string),
		entry_count: counts.get(code).copied().unwrap_or(0),
		figure_id: None,
	}
}

fn line_ref(label: impl Into<String>, amount: i64, reference: &str) -> TaxReportLine {
	TaxReportLine {
		report_reference: Some(reference.to_string()),
		..TaxReportLine::new(label, amount)
	}
}

fn effective_rate(tax: i64, base: i64) -> i64 {
	if base > 0 { tax * 10_000 / base } else { 0 }
}

fn slice(label: impl Into<String>, base: i64, rate: i64, tax: i64) -> TaxBandSlice {
	TaxBandSlice {
		label: label.into(),
		base_minor: base,
		rate_basis_points: rate,
		tax_minor: tax,
	}
}

fn filing_deadline_assumption(table: &DeTaxTable) -> String {
	format!(
		"Abgabefrist: {} ohne, {} mit Steuerberater oder Lohnsteuerhilfeverein (§ 149 Abs. 2 und 3 AO; Wochenenden und Feiertage nach § 108 Abs. 3 AO verschoben).",
		de_date(de_filing_deadline(table.start_year)),
		de_date(de_advisor_filing_deadline(table.start_year))
	)
}

fn report_shell(
	input: &TaxInput,
	table: &DeTaxTable,
	kind: EntityKind,
	lines: Vec<TaxReportLine>,
	liabilities: Vec<TaxLiability>,
	already_paid: i64,
	assumptions: Vec<String>,
	sections: &[TaxSection],
) -> TaxReport {
	let rules = de_rule_set(input.year.start_year).expect("a supported year has a rule set");
	let manifest = de_tax_manifest();
	TaxReport {
		year: de_tax_year(table.start_year),
		entity_kind: kind,
		lines,
		liabilities,
		already_paid_minor: already_paid,
		assumptions,
		sources: de_sources(),
		rules_verified_on: de_rules_verified_on(),
		rules_version: rules.version_for(TaxJurisdiction::De),
		maturity: manifest.maturity,
		coverage: manifest.sections,
		caveats: rules.caveats_touching(sections, &[]),
		uncategorized_count: uncategorized_count(input),
	}
}

pub struct DeEuer {
	pub totals: Totals,
	pub profit_minor: i64,
	pub messbetrag_minor: i64,
	pub trade_tax_minor: i64,
}

/// The EÜR of a sole trader. The Arbeitszimmer displaces the Homeoffice
/// day allowance.
pub fn de_euer(input: &TaxInput, table: &DeTaxTable) -> DeEuer {
	let profile = de_profile(&input.profile).expect("a German tax profile");
	let mut totals = totals_for(input, de_charges_vat(profile), table);
	if get(&totals, "de.euer.arbeitszimmer") > 0 && get(&totals, "de.euer.homeoffice") != 0 {
		totals.insert("de.euer.homeoffice".to_string(), 0);
	}
	let profit = balance(&totals);
	let messbetrag = if profile.einkunfts_art == DeEinkunftsArt::Gewerblich {
		de_trade_tax_messbetrag_minor(
			profit,
			table.business_taxes.trade_tax_free_amount,
			table.business_taxes.trade_tax_messzahl_basis_points,
		)
	} else {
		0
	};
	DeEuer {
		totals,
		profit_minor: profit,
		messbetrag_minor: messbetrag,
		trade_tax_minor: de_trade_tax_minor(
			messbetrag,
			table.business_taxes.assumed_trade_tax_hebesatz,
		),
	}
}

pub struct DeCompany {
	pub totals: Totals,
	pub profit_minor: i64,
	pub messbetrag_minor: i64,
	pub corporate_tax_minor: i64,
	pub solidarity_minor: i64,
	pub trade_tax_minor: i64,
	pub vat_due_minor: i64,
}

pub fn de_company_result(input: &TaxInput, table: &DeTaxTable) -> DeCompany {
	let profile = de_profile(&input.profile).expect("a German tax profile");
	let totals = totals_for(input, de_charges_vat(profile), table);
	let profit = balance(&totals);
	let taxable = profit.max(0);
	let corporate_tax = taxable * table.business_taxes.corporate_tax_rate_basis_points / 10_000;
	let messbetrag = de_trade_tax_messbetrag_minor(
		taxable,
		0,
		table.business_taxes.trade_tax_messzahl_basis_points,
	);
	DeCompany {
		vat_due_minor: get(&totals, "de.ust.ausgang") - get(&totals, "de.ust.eingang"),
		totals,
		profit_minor: profit,
		messbetrag_minor: messbetrag,
		corporate_tax_minor: corporate_tax,
		solidarity_minor: corporate_tax * 55 / 1000,
		trade_tax_minor: de_trade_tax_minor(
			messbetrag,
			table.business_taxes.assumed_trade_tax_hebesatz,
		),
	}
}

pub struct DeIndividual {
	pub totals: Totals,
	pub employment: i64,
	pub employed_spouses: i64,
	pub werbungskosten: i64,
	pub uses_werbungskosten_pauschbetrag: bool,
	pub homeoffice: i64,
	pub arbeitszimmer: i64,
	pub entfernungspauschale: i64,
	pub business_profit: i64,
	pub other_income: i64,
	pub capital_income: i64,
	pub sparer_pauschbetrag: i64,
	pub capital_base: i64,
	pub basisrente_paid: i64,
	pub basisrente_cap: i64,
	pub basisrente: i64,
	pub statutory_pension: i64,
	pub donations: i64,
	pub sonderausgaben: i64,
	pub children: i64,
	pub kinderfreibetrag: i64,
	pub kindergeld: i64,
	pub uses_kinderfreibetrag: bool,
	pub taxable_income: i64,
	pub surcharge_base: i64,
	pub marginal_rate_basis_points: i64,
	pub tariff_tax: i64,
	pub section_35_credit: i64,
	pub income_tax: i64,
	pub solidarity: i64,
	pub church_tax_rate_basis_points: i64,
	pub church_tax: i64,
	pub capital_income_tax: i64,
	pub capital_solidarity: i64,
	pub lohnsteuer: i64,
	pub kapitalertragsteuer: i64,
}

fn homeoffice_tagespauschale(claimed: i64, table: &DeTaxTable) -> i64 {
	let daily = table.allowances.home_office_daily_allowance;
	((claimed / daily) * daily).min(table.allowances.home_office_annual_max)
}

pub fn de_individual(input: &TaxInput, table: &DeTaxTable) -> DeIndividual {
	let profile = de_profile(&input.profile).expect("a German tax profile");
	let allowances = &table.allowances;
	let joint = profile.joint_assessment;
	let totals = totals_for(input, false, table);
	let employment = get(&totals, "de.ind.arbeitslohn");
	let arbeitszimmer = get(&totals, "de.ind.arbeitszimmer");
	let homeoffice = if arbeitszimmer > 0 {
		0
	} else {
		homeoffice_tagespauschale(get(&totals, "de.ind.homeoffice"), table)
	};
	let entfernungspauschale = de_entfernungspauschale_minor(
		profile.commute_days,
		profile.commute_km_one_way,
		&table.commuter,
	);
	let actual_werbungskosten =
		get(&totals, "de.ind.werbungskosten") + homeoffice + arbeitszimmer + entfernungspauschale;
	let employed_spouses = if employment <= 0 {
		0
	} else if joint && profile.spouse_employed {
		2
	} else {
		1
	};
	let pauschbetrag = employed_spouses * allowances.werbungskosten_pauschbetrag;
	let uses_pauschbetrag = employment > 0 && actual_werbungskosten <= pauschbetrag;
	let werbungskosten = if employment <= 0 {
		0
	} else if uses_pauschbetrag {
		pauschbetrag
	} else {
		actual_werbungskosten
	};
	let employment_income = employment - werbungskosten;

	let mut business_profit = 0;
	let mut trade_tax_messbetrag = 0;
	let mut trade_tax_paid_by_businesses = 0;
	for linked in &input.linked {
		let Some(linked_profile) = de_profile(&linked.profile) else {
			continue;
		};
		if linked_profile.common.entity_kind != EntityKind::SoleTrader {
			continue;
		}
		let business = de_euer(linked, table);
		business_profit += business.profit_minor;
		if linked_profile.einkunfts_art == DeEinkunftsArt::Gewerblich {
			trade_tax_messbetrag += business.messbetrag_minor;
			trade_tax_paid_by_businesses += business.trade_tax_minor;
		}
	}

	let other_income = get(&totals, "de.ind.sonstige_einkuenfte");
	let capital_income = get(&totals, "de.ind.kapitalertraege");
	let sparer = if joint {
		allowances.sparer_pauschbetrag_joint
	} else {
		allowances.sparer_pauschbetrag
	};
	let capital_base = (capital_income - sparer).max(0);
	let basisrente_paid = get(&totals, "de.ind.basisrente");
	let statutory_pension = profile.statutory_pension_minor;
	let basisrente_cap = de_basisrente_cap_minor(table.basisrente_max, joint, statutory_pension);
	let basisrente = basisrente_paid.min(basisrente_cap);
	let donations = get(&totals, "de.ind.spenden");
	let sonderausgaben_pauschbetrag = if joint {
		allowances.sonderausgaben_pauschbetrag_joint
	} else {
		allowances.sonderausgaben_pauschbetrag
	};
	let sonderausgaben = donations.max(sonderausgaben_pauschbetrag);
	let income_after_deductions =
		employment_income + business_profit + other_income - basisrente - sonderausgaben;
	let kinderfreibetrag = de_child_allowance_minor(profile.children, joint, &table.children);
	let kindergeld = de_kindergeld_minor(profile.children, &table.children);
	let tariff_on = |base: i64| {
		let income = base.max(0);
		if joint {
			2 * de_income_tax_minor(income / 2, &table.tariff)
		} else {
			de_income_tax_minor(income, &table.tariff)
		}
	};
	let tax_without_children = tariff_on(income_after_deductions);
	let tax_with_children = tariff_on(income_after_deductions - kinderfreibetrag);
	let uses_kinderfreibetrag =
		kinderfreibetrag > 0 && tax_without_children - tax_with_children > kindergeld;
	let taxable_income = (income_after_deductions
		- if uses_kinderfreibetrag {
			kinderfreibetrag
		} else {
			0
		})
	.max(0);
	let surcharge_tariff_tax = tariff_on(income_after_deductions - kinderfreibetrag);
	let tariff_tax = tariff_on(taxable_income);
	let positive_income = employment_income.max(0) + business_profit.max(0) + other_income.max(0);
	let credit_on = |income_tax: i64| {
		de_section_35_credit_minor(
			income_tax,
			business_profit,
			positive_income,
			trade_tax_paid_by_businesses,
			trade_tax_messbetrag,
		)
	};
	let credit = credit_on(tariff_tax);
	let income_tax = tariff_tax - credit + if uses_kinderfreibetrag { kindergeld } else { 0 };
	let surcharge_base = surcharge_tariff_tax - credit_on(surcharge_tariff_tax);
	let freigrenze = if joint {
		table.solidarity.freigrenze_joint
	} else {
		table.solidarity.freigrenze
	};
	let solidarity = de_solidarity_surcharge_minor(surcharge_base, freigrenze, &table.solidarity);
	let church_rate = profile.church_tax_rate_basis_points();
	let capital_income_tax = de_capital_income_tax_minor(capital_base, church_rate);
	let church_tax = (surcharge_base + capital_income_tax) * church_rate / 10_000;
	DeIndividual {
		employment,
		employed_spouses,
		werbungskosten,
		uses_werbungskosten_pauschbetrag: uses_pauschbetrag,
		homeoffice,
		arbeitszimmer,
		entfernungspauschale,
		business_profit,
		other_income,
		capital_income,
		sparer_pauschbetrag: sparer,
		capital_base,
		basisrente_paid,
		basisrente_cap,
		basisrente,
		statutory_pension,
		donations,
		sonderausgaben,
		children: profile.children,
		kinderfreibetrag,
		kindergeld,
		uses_kinderfreibetrag,
		taxable_income,
		surcharge_base,
		marginal_rate_basis_points: de_marginal_rate_basis_points(
			if joint {
				taxable_income / 2
			} else {
				taxable_income
			},
			&table.tariff,
		),
		tariff_tax,
		section_35_credit: credit,
		income_tax,
		solidarity,
		church_tax_rate_basis_points: church_rate,
		church_tax,
		capital_income_tax,
		capital_solidarity: de_capital_income_soli_minor(capital_income_tax),
		lohnsteuer: get(&totals, "de.ind.lohnsteuer"),
		kapitalertragsteuer: get(&totals, "de.ind.kapitalertragsteuer"),
		totals,
	}
}

fn income_tax_slices(taxable_income: i64, table: &DeTaxTable, joint: bool) -> Vec<TaxBandSlice> {
	if !joint {
		return de_tariff_slices(taxable_income, &table.tariff);
	}
	de_tariff_slices(taxable_income / 2, &table.tariff)
		.into_iter()
		.map(|s| TaxBandSlice {
			base_minor: s.base_minor * 2,
			tax_minor: s.tax_minor * 2,
			..s
		})
		.collect()
}

fn individual_report(input: &TaxInput, profile: &DeTaxProfile, table: &DeTaxTable) -> TaxReport {
	let a = de_individual(input, table);
	let counts = entry_counts(input);
	let count = |code: &str| counts.get(code).copied().unwrap_or(0);
	let totals = &a.totals;
	let joint = profile.joint_assessment;
	let mut lines = Vec::new();
	if a.employment > 0 {
		lines.push(category_line("de.ind.arbeitslohn", totals, &counts));
	}
	if a.werbungskosten > 0 {
		let label = if !a.uses_werbungskosten_pauschbetrag {
			"Werbungskosten (tatsächlich)"
		} else if joint && a.employed_spouses > 1 {
			"Arbeitnehmer-Pauschbetrag (je Ehegatte)"
		} else {
			"Arbeitnehmer-Pauschbetrag"
		};
		let reference = if joint && !a.uses_werbungskosten_pauschbetrag {
			"Anlage N je Ehegatte – Werbungskosten"
		} else {
			"Anlage N – Werbungskosten"
		};
		lines.push(TaxReportLine {
			entry_count: if a.uses_werbungskosten_pauschbetrag {
				0
			} else {
				count("de.ind.werbungskosten")
					+ count("de.ind.homeoffice")
					+ count("de.ind.arbeitszimmer")
			},
			..line_ref(label, -a.werbungskosten, reference)
		});
	}
	if a.business_profit != 0 {
		lines.push(line_ref(
			"Gewinn aus verlinkten Betrieben",
			a.business_profit,
			"Anlage G / Anlage S – Gewinn",
		));
	}
	if a.other_income != 0 {
		lines.push(category_line("de.ind.sonstige_einkuenfte", totals, &counts));
	}
	if a.capital_income != 0 {
		lines.push(category_line("de.ind.kapitalertraege", totals, &counts));
	}
	if a.capital_income > 0 {
		lines.push(TaxReportLine {
			figure_id: Some("sparerPauschbetrag".to_string()),
			..line_ref(
				"Sparer-Pauschbetrag",
				-a.capital_income.min(a.sparer_pauschbetrag),
				"§ 20 Abs. 9 EStG",
			)
		});
	}
	if a.basisrente > 0 {
		lines.push(TaxReportLine {
			entry_count: count("de.ind.basisrente"),
			..line_ref(
				"Basisrente (Sonderausgaben)",
				-a.basisrente,
				"Anlage Vorsorgeaufwand Z8 (Kz 303/403) – Basisrente",
			)
		});
	}
	if a.uses_kinderfreibetrag {
		lines.push(line_ref(
			if joint {
				"Kinderfreibeträge (günstiger als Kindergeld)"
			} else {
				"Kinderfreibeträge (halber Satz, günstiger als Kindergeld)"
			},
			-a.kinderfreibetrag,
			"§ 31 und § 32 EStG – Anlage Kind",
		));
	}
	let pauschbetrag = if joint {
		table.allowances.sonderausgaben_pauschbetrag_joint
	} else {
		table.allowances.sonderausgaben_pauschbetrag
	};
	lines.push(TaxReportLine {
		entry_count: if a.donations > 0 {
			count("de.ind.spenden")
		} else {
			0
		},
		..line_ref(
			if a.donations > pauschbetrag {
				"Spenden und Mitgliedsbeiträge"
			} else {
				"Sonderausgaben-Pauschbetrag"
			},
			-a.sonderausgaben,
			"§ 10b / § 10c EStG",
		)
	});
	lines.push(line_ref(
		"Zu versteuerndes Einkommen",
		a.taxable_income,
		"§ 32a Abs. 1 EStG",
	));
	if a.section_35_credit > 0 {
		lines.push(line_ref(
			"Anrechnung nach § 35 EStG",
			-a.section_35_credit,
			"Anlage G Z51/Z52 (Kz 64-67) – § 35 EStG",
		));
	}
	if a.uses_kinderfreibetrag && a.kindergeld > 0 {
		lines.push(line_ref(
			"Hinzurechnung Kindergeld",
			a.kindergeld,
			"§ 31 Satz 4 EStG",
		));
	}
	if a.lohnsteuer > 0 {
		lines.push(category_line("de.ind.lohnsteuer", totals, &counts));
	}
	if a.kapitalertragsteuer > 0 {
		lines.push(category_line("de.ind.kapitalertragsteuer", totals, &counts));
	}

	let mut liabilities = vec![TaxLiability {
		bands: income_tax_slices(a.taxable_income, table, joint),
		..TaxLiability::new("Einkommensteuer", a.income_tax)
	}];
	if a.solidarity > 0 {
		liabilities.push(TaxLiability {
			bands: vec![slice(
				"Solidaritätszuschlag 5,5 %",
				a.surcharge_base,
				effective_rate(a.solidarity, a.surcharge_base),
				a.solidarity,
			)],
			..TaxLiability::new("Solidaritätszuschlag", a.solidarity)
		});
	}
	if a.church_tax > 0 {
		liabilities.push(TaxLiability::new("Kirchensteuer", a.church_tax));
	}
	if a.capital_income_tax > 0 {
		liabilities.push(TaxLiability {
			bands: vec![slice(
				if a.church_tax_rate_basis_points > 0 {
					"Abgeltungsteuer § 32d EStG (mit Kirchensteuerfaktor)"
				} else {
					"Abgeltungsteuer 25 %"
				},
				a.capital_base,
				effective_rate(a.capital_income_tax, a.capital_base),
				a.capital_income_tax,
			)],
			..TaxLiability::new("Abgeltungsteuer auf Kapitalerträge", a.capital_income_tax)
		});
	}
	if a.capital_solidarity > 0 {
		liabilities.push(TaxLiability::new(
			"Solidaritätszuschlag auf Abgeltungsteuer",
			a.capital_solidarity,
		));
	}

	let mut sections = vec![TaxSection::PersonalReturn];
	if a.business_profit != 0 {
		sections.push(TaxSection::SelfEmployment);
	}
	let assumptions = individual_assumptions(profile, table, &a);
	report_shell(
		input,
		table,
		profile.common.entity_kind,
		lines,
		liabilities,
		a.lohnsteuer + a.kapitalertragsteuer,
		assumptions,
		&sections,
	)
}

const VAT_CHARGED: &str = "Umsatzsteuer: 19 % Regelsteuersatz und 7 % Ermäßigung (§ 12 UStG); die Zahllast ist Ausgangssteuer abzüglich Vorsteuer.";
const VAT_UNREGISTERED: &str = "Nicht zur Umsatzsteuer registriert: keine Umsatzsteuer berechnet.";
const RESIDENT_EURO: &str = "Unbeschränkt steuerpflichtig; alle Beträge in Euro.";

fn hebesatz_slice(table: &DeTaxTable, messbetrag: i64, tax: i64) -> TaxBandSlice {
	let hebesatz = table.business_taxes.assumed_trade_tax_hebesatz;
	slice(
		format!("Hebesatz {hebesatz} % des Messbetrags"),
		messbetrag,
		hebesatz * 100,
		tax,
	)
}

fn sole_trader_report(input: &TaxInput, profile: &DeTaxProfile, table: &DeTaxTable) -> TaxReport {
	let business = de_euer(input, table);
	let totals = &business.totals;
	let counts = entry_counts(input);
	let charges_vat = de_charges_vat(profile);
	let vat_due = get(totals, "de.ust.ausgang") - get(totals, "de.ust.eingang");
	let paid = get(totals, "de.euer.gewerbesteuer");
	let freiberuflich = profile.einkunfts_art == DeEinkunftsArt::Freiberuflich;
	let mut lines: Vec<TaxReportLine> = DE_SOLE_TRADER_CATEGORIES
		.iter()
		.filter(|c| {
			c.code != "de.euer.gewerbesteuer"
				&& (charges_vat || !is_sales_tax_category(c))
				&& get(totals, c.code) != 0
		})
		.map(|c| category_line(c.code, totals, &counts))
		.collect();
	lines.push(line_ref(
		"Gewinn (Betriebseinnahmen ./. Betriebsausgaben)",
		business.profit_minor,
		if freiberuflich {
			"Anlage S Z6 (Kz 100/300) – Gewinn aus freiberuflicher Tätigkeit"
		} else {
			"Anlage G Z6 (Kz 10/11) – Gewinn aus Gewerbebetrieb"
		},
	));
	if business.messbetrag_minor > 0 {
		lines.push(line_ref(
			"Gewerbesteuer-Messbetrag",
			business.messbetrag_minor,
			"§ 11 GewStG",
		));
		lines.push(line_ref(
			"Anrechnung nach § 35 EStG (beim Inhaber)",
			business.messbetrag_minor * 4,
			"Anlage G Z51/Z52 (Kz 64-67) – § 35 EStG",
		));
	}
	if charges_vat {
		lines.push(line_ref(
			"Umsatzsteuer-Zahllast",
			vat_due,
			"USt-Voranmeldung",
		));
	}
	let mut liabilities = Vec::new();
	if business.trade_tax_minor > 0 {
		liabilities.push(TaxLiability {
			bands: vec![hebesatz_slice(
				table,
				business.messbetrag_minor,
				business.trade_tax_minor,
			)],
			..TaxLiability::new("Gewerbesteuer", business.trade_tax_minor)
		});
	}
	if charges_vat && vat_due != 0 {
		liabilities.push(TaxLiability::new("Umsatzsteuer-Zahllast", vat_due));
	}
	let mut assumptions = if freiberuflich {
		vec!["Der Betrieb ist freiberuflich (§ 18 EStG): die Einkünfte gehören in die Anlage S, es fällt keine Gewerbesteuer an (§ 2 GewStG) und die Anrechnung nach § 35 EStG greift nicht.".to_string()]
	} else {
		vec![
			"Der Betrieb ist gewerblich (§ 15 EStG): die Einkünfte gehören in die Anlage G, die Gewerbesteuer ist berechnet und nicht im Gewinn abgezogen.".to_string(),
			format!(
				"Hebesatz der Gewerbesteuer: {} %. Der Freibetrag von 24 500 Euro gilt nur für natürliche Personen (§ 11 Abs. 1 Satz 3 Nr. 1 GewStG).",
				table.business_taxes.assumed_trade_tax_hebesatz
			),
		]
	};
	assumptions.extend(
		[
			"Gewinnermittlung als Einnahmen-Überschuss-Rechnung nach § 4 Abs. 3 EStG; Entnahmen und Einlagen ändern den Gewinn nicht.",
			"Absetzungen für Abnutzung und geringwertige Wirtschaftsgüter werden als Betrag übernommen; eine AfA-Tabelle führt der Pack nicht.",
			"Bewirtungskosten sind zu 70 % abgezogen (§ 4 Abs. 5 Satz 1 Nr. 2 EStG).",
			if charges_vat {
				VAT_CHARGED
			} else if profile.small_business_exemption {
				"Kleinunternehmerregelung nach § 19 UStG: keine Umsatzsteuer berechnet und keine Vorsteuer abgezogen; erfasste Umsatzsteuerbeträge bleiben unberücksichtigt."
			} else {
				VAT_UNREGISTERED
			},
			RESIDENT_EURO,
		]
		.map(str::to_string),
	);
	assumptions.push(filing_deadline_assumption(table));
	let mut sections = vec![TaxSection::SelfEmployment];
	if charges_vat && vat_due != 0 {
		sections.push(TaxSection::IndirectTax);
	}
	report_shell(
		input,
		table,
		profile.common.entity_kind,
		lines,
		liabilities,
		paid,
		assumptions,
		&sections,
	)
}

fn company_report(input: &TaxInput, profile: &DeTaxProfile, table: &DeTaxTable) -> TaxReport {
	let company = de_company_result(input, table);
	let totals = &company.totals;
	let counts = entry_counts(input);
	let charges_vat = de_charges_vat(profile);
	let mut lines: Vec<TaxReportLine> = DE_COMPANY_CATEGORIES
		.iter()
		.filter(|c| {
			c.kind != TaxCategoryKind::TaxPaid
				&& (charges_vat || !is_sales_tax_category(c))
				&& get(totals, c.code) != 0
		})
		.map(|c| category_line(c.code, totals, &counts))
		.collect();
	lines.push(line_ref(
		"Jahresüberschuss/-fehlbetrag (Gewinn vor Steuern)",
		company.profit_minor,
		"Anlage GK Z11 – Jahresüberschuss/-fehlbetrag",
	));
	lines.push(line_ref(
		"Einkommen (zu versteuerndes Einkommen der Körperschaft)",
		company.profit_minor.max(0),
		"Anlage ZVE Z32 – Einkommen im Sinne des § 9 Abs. 2 Satz 1 KStG",
	));
	if charges_vat {
		lines.push(line_ref(
			"Umsatzsteuer-Zahllast",
			company.vat_due_minor,
			"USt-Voranmeldung",
		));
	}
	let mut liabilities = vec![TaxLiability {
		bands: vec![slice(
			"Körperschaftsteuer 15 %",
			company.profit_minor.max(0),
			table.business_taxes.corporate_tax_rate_basis_points,
			company.corporate_tax_minor,
		)],
		..TaxLiability::new("Körperschaftsteuer", company.corporate_tax_minor)
	}];
	if company.solidarity_minor > 0 {
		liabilities.push(TaxLiability::new(
			"Solidaritätszuschlag auf Körperschaftsteuer",
			company.solidarity_minor,
		));
	}
	if company.trade_tax_minor > 0 {
		liabilities.push(TaxLiability {
			bands: vec![hebesatz_slice(
				table,
				company.messbetrag_minor,
				company.trade_tax_minor,
			)],
			..TaxLiability::new("Gewerbesteuer", company.trade_tax_minor)
		});
	}
	if charges_vat && company.vat_due_minor != 0 {
		liabilities.push(TaxLiability::new(
			"Umsatzsteuer-Zahllast",
			company.vat_due_minor,
		));
	}
	let assumptions = vec![
		"Körperschaftsteuer 15 % des zu versteuernden Einkommens (§ 23 Abs. 1 KStG); der Satz sinkt ab 2028 gestuft auf 10 %.".to_string(),
		"Solidaritätszuschlag 5,5 % der Körperschaftsteuer ohne Freigrenze (§ 3 Abs. 3 SolzG 1995 gilt nur für einkommensteuerpflichtige Personen).".to_string(),
		format!(
			"Gewerbesteuer ohne Freibetrag; Hebesatz {} % (§ 11 Abs. 1 GewStG, § 16 GewStG).",
			table.business_taxes.assumed_trade_tax_hebesatz
		),
		if charges_vat {
			VAT_CHARGED
		} else if profile.small_business_exemption {
			"Kleinunternehmerregelung nach § 19 UStG: keine Umsatzsteuer berechnet."
		} else {
			VAT_UNREGISTERED
		}
		.to_string(),
		"Gewinn vor Steuern; Körperschaftsteuer und Gewerbesteuer sind keine Betriebsausgaben (§ 4 Abs. 5b EStG, § 8 Abs. 1 KStG).".to_string(),
		RESIDENT_EURO.to_string(),
		filing_deadline_assumption(table),
	];
	let mut sections = vec![TaxSection::CompanyReturn];
	if charges_vat && company.vat_due_minor != 0 {
		sections.push(TaxSection::IndirectTax);
	}
	report_shell(
		input,
		table,
		profile.common.entity_kind,
		lines,
		liabilities,
		get(totals, "de.co.kst_vorauszahlungen") + get(totals, "de.co.gewst_vorauszahlungen"),
		assumptions,
		&sections,
	)
}

fn individual_assumptions(
	profile: &DeTaxProfile,
	table: &DeTaxTable,
	a: &DeIndividual,
) -> Vec<String> {
	let joint = profile.joint_assessment;
	let mut out = vec![RESIDENT_EURO.to_string()];
	out.push(if joint {
		"Zusammenveranlagung: alle Beträge gelten als gemeinsames Einkommen beider Ehegatten (Splitting-Verfahren, § 32a Abs. 5 EStG).".to_string()
	} else {
		"Einzelveranlagung ohne Splitting-Verfahren.".to_string()
	});
	if joint && a.employed_spouses > 1 {
		out.push(format!(
			"Der Arbeitnehmer-Pauschbetrag von {} wird je erwerbstätigem Ehegatten angesetzt; jede Anlage N wird je Ehegatte ausgefüllt. Die Bücher führen die Werbungskosten nicht je Ehegatte getrennt, daher vergleicht der Pack den Gesamtbetrag mit den Pauschbeträgen beider Ehegatten.",
			de_euro(table.allowances.werbungskosten_pauschbetrag)
		));
	} else if joint {
		out.push("Nur ein Ehegatte hat Arbeitslohn erfasst, daher ist der Arbeitnehmer-Pauschbetrag einmal angesetzt.".to_string());
	}
	out.push("Zu versteuerndes Einkommen und Steuerbetrag sind auf volle Euro abgerundet (§ 32a Abs. 1 EStG).".to_string());
	if a.church_tax_rate_basis_points > 0 {
		let state = match profile.church_tax_state {
			None => "; der Satz ist eine Annahme, weil kein Bundesland angegeben ist (Bayern und Baden-Württemberg erheben 8 %, alle anderen Länder 9 %)".to_string(),
			Some(state) => format!(" (Land: {})", state.label()),
		};
		out.push(format!(
			"Kirchensteuer {} % der Bemessungsgrundlage{state}.",
			a.church_tax_rate_basis_points / 100
		));
	} else {
		out.push("Keine Kirchensteuer.".to_string());
	}
	if a.children > 0 {
		out.push(format!(
			"Kinder: {} Kind(er). Kindergeld {} im Jahr (zwölf Monate je Kind angenommen). Die Günstigerprüfung nach § 31 Abs. 4 EStG hat {}.",
			a.children,
			de_euro(a.kindergeld),
			if a.uses_kinderfreibetrag {
				"die Kinderfreibeträge gewählt, weil sie mehr Steuer sparen als das Kindergeld"
			} else {
				"das Kindergeld gewählt, weil es mehr bringt als die Kinderfreibeträge"
			}
		));
		out.push("Solidaritätszuschlag und Kirchensteuer sind stets an der Steuer mit Kinderfreibeträgen bemessen (§ 3 Abs. 2 SolzG 1995, § 51a Abs. 1 EStG), auch wenn das Kindergeld steuerlich günstiger ist.".to_string());
		if !joint {
			out.push("Ohne Zusammenveranlagung zählt der halbe Kinderfreibetrag je Kind; eine Übertragung des Freibetrags des anderen Elternteils (§ 32 Abs. 6 Satz 2 EStG) ist nicht geprüft.".to_string());
		}
	}
	if a.arbeitszimmer > 0 {
		out.push("Häusliches Arbeitszimmer nach § 4 Abs. 5 Satz 1 Nr. 6b EStG angesetzt; die Homeoffice-Tagespauschale bleibt außen vor, weil beide Ansprüche zeitlich nicht zusammen laufen dürfen (§ 4 Abs. 5 Satz 1 Nr. 6c EStG).".to_string());
	} else if a.homeoffice > 0 {
		out.push(format!(
			"Homeoffice-Tagespauschale: {} Tage zu je {}, höchstens {} im Jahr (§ 4 Abs. 5 Satz 1 Nr. 6c EStG).",
			a.homeoffice / table.allowances.home_office_daily_allowance,
			de_euro(table.allowances.home_office_daily_allowance),
			de_euro(table.allowances.home_office_annual_max)
		));
	}
	if a.entfernungspauschale > 0 {
		out.push(format!(
			"Entfernungspauschale nach § 9 Abs. 1 Satz 3 Nr. 4 EStG: {} Fahrttage mit {} km einfacher Weg, höchstens {} im Jahr; Fahrten im eigenen oder zur Verfügung gestellten Fahrzeug dürfen den Höchstbetrag überschreiten.",
			profile.commute_days,
			profile.commute_km_one_way,
			de_euro(table.commuter.annual_cap_minor)
		));
	}
	if a.section_35_credit > 0 {
		out.push("Die Gewerbesteuer der verlinkten Betriebe steht im jeweiligen Betriebsreport; hier ist nur die Anrechnung nach § 35 EStG enthalten.".to_string());
	}
	out.push(if a.capital_income > 0 {
		"Kapitalerträge werden mit der Abgeltungsteuer nach § 32d EStG besteuert; eine Günstigerprüfung ist nicht eingerechnet.".to_string()
	} else {
		"Keine Kapitalerträge erfasst.".to_string()
	});
	out.push(if a.basisrente_paid > 0 {
		format!(
			"Basisrente: abziehbar bis {} (§ 10 Abs. 3 EStG{}).",
			de_euro(a.basisrente_cap),
			basisrente_qualifiers(joint, a.statutory_pension)
		)
	} else {
		"Keine Beiträge zur Basisrente erfasst.".to_string()
	});
	out.push("Keine weiteren Einkünfte, Sonderausgaben oder außergewöhnlichen Belastungen außerhalb von OpenBudget.".to_string());
	out.push(
		"Kein Verlustvortrag und keine Vorauszahlungen außer den erfassten Steuerabzügen."
			.to_string(),
	);
	out.push(filing_deadline_assumption(table));
	out
}

fn basisrente_qualifiers(joint: bool, statutory_pension: i64) -> String {
	let mut out = String::new();
	if joint {
		out.push_str("; bei Zusammenveranlagung verdoppelter Höchstbetrag");
	}
	if statutory_pension > 0 {
		out.push_str(&format!(
			", gemindert um {} Beiträge zur gesetzlichen Rentenversicherung",
			de_euro(statutory_pension)
		));
	}
	out
}

fn strings(items: &[&str]) -> Vec<String> {
	items.iter().map(|s| (*s).to_string()).collect()
}

fn individual_opportunities(
	input: &TaxInput,
	profile: &DeTaxProfile,
	table: &DeTaxTable,
) -> Vec<TaxOpportunity> {
	let a = de_individual(input, table);
	let church_rate = profile.church_tax_rate_basis_points();
	let rule_year = input.year.label.as_str();
	let year_end = ymd(table.start_year, 12, 31);
	let mut out = Vec::new();

	let unused_allowance = a.sparer_pauschbetrag - a.capital_income.min(a.sparer_pauschbetrag);
	if a.capital_income > 0 && unused_allowance > 0 {
		let capital_tax = de_capital_income_tax_minor(a.capital_income, church_rate);
		let tax_on_income = capital_tax + de_capital_income_soli_minor(capital_tax);
		out.push(TaxOpportunity {
			estimated_saving_minor: (a.kapitalertragsteuer > 0).then(|| tax_on_income.min(a.kapitalertragsteuer)),
			assumptions: strings(&[
				"Bei mehreren Banken gilt der Pauschbetrag insgesamt einmal und wird auf die Freistellungsaufträge verteilt.",
				"Die Schätzung setzt voraus, dass die Bank die einbehaltene Kapitalertragsteuer angibt.",
			]),
			..TaxOpportunity::new(
				"de.sparer_pauschbetrag",
				"Freistellungsauftrag und Sparer-Pauschbetrag",
				format!(
					"Der Sparer-Pauschbetrag von {} ist nicht ausgeschöpft. Mit einem Freistellungsauftrag bei der Bank werden Kapitalerträge bis zu dieser Grenze ohne Abgeltungsteuer ausgezahlt.",
					de_euro(a.sparer_pauschbetrag)
				),
				"https://www.gesetze-im-internet.de/estg/__20.html",
				rule_year,
			)
		});
	}

	let home_office_claimed = a.homeoffice;
	let home_office_max = table.allowances.home_office_annual_max;
	if a.arbeitszimmer == 0
		&& home_office_claimed < home_office_max
		&& a.marginal_rate_basis_points > 0
	{
		let daily = table.allowances.home_office_daily_allowance;
		let shortfall = home_office_max - home_office_claimed;
		out.push(TaxOpportunity {
			estimated_saving_minor: Some(shortfall.min(a.taxable_income) * a.marginal_rate_basis_points / 10_000),
			needs_evidence: true,
			deadline: Some(year_end),
			assumptions: strings(&[
				"Die Tage mit überwiegend häuslicher Tätigkeit sind aufgezeichnet oder werden geschätzt; ein Tagesnachweis ist die Grundlage.",
				"Die Pauschale und ein Arbeitszimmer können sich nicht überlappen.",
			]),
			..TaxOpportunity::new(
				"de.homeoffice_pauschale",
				"Homeoffice-Pauschale und Höchstgrenze",
				format!(
					"Für jeden Kalendertag mit überwiegend häuslicher Tätigkeit sind {} abziehbar, höchstens {} im Jahr (§ 4 Abs. 5 Satz 1 Nr. 6c EStG). Erfasst sind bisher {}; es fehlen {} Tage ({}) bis zur Höchstgrenze.",
					de_euro(daily),
					de_euro(home_office_max),
					de_euro(home_office_claimed),
					shortfall / daily,
					de_euro(shortfall)
				),
				"https://www.gesetze-im-internet.de/estg/__4.html",
				rule_year,
			)
		});
	}

	let basisrente_shortfall = a.basisrente_cap - a.basisrente_paid;
	let usable_basisrente = basisrente_shortfall.min(a.taxable_income);
	if usable_basisrente > 0 {
		let grade = de_rule_set(table.start_year)
			.and_then(|set| set.figures.get("basisrenteCap").map(|f| f.grade));
		let primary = grade == Some(TaxEvidenceGrade::Primary);
		out.push(TaxOpportunity {
			estimated_saving_minor: primary.then(|| usable_basisrente * a.marginal_rate_basis_points / 10_000),
			grade: grade.unwrap_or(TaxEvidenceGrade::Inferred),
			needs_evidence: true,
			deadline: Some(year_end),
			assumptions: strings(&[
				"Die Beiträge gelten für einen basisrentenversicherten Vertrag; die Beitragsbestätigung ist der Nachweis.",
				"Die Auszahlung der Rente ist später steuerpflichtig.",
				"Bei Zusammenveranlagung verdoppelt sich der Höchstbetrag.",
			]),
			..TaxOpportunity::new(
				"de.basisrente_hoechstbetrag",
				"Basisrente und Höchstbetrag nach § 10 EStG",
				format!(
					"Beiträge zu einer basisrentenversicherten Rente (Basisrente, Rürup) sind bis {} im Jahr als Sonderausgaben abziehbar (§ 10 Abs. 3 EStG{}). Erfasst sind bisher {}. {}",
					de_euro(a.basisrente_cap),
					basisrente_qualifiers(profile.joint_assessment, a.statutory_pension),
					de_euro(a.basisrente_paid),
					if primary {
						"Die Ersparnis gilt für zusätzliche Beiträge bis zur Höhe des zu versteuernden Einkommens; die Auszahlung der Rente ist später steuerpflichtig."
					} else {
						"Für dieses Jahr ist der Höchstbetrag nur abgeleitet; bis der Gesetzestext geprüft ist, wird keine Ersparnis beziffert."
					}
				),
				"https://www.gesetze-im-internet.de/estg/__10.html",
				rule_year,
			)
		});
	}

	if a.capital_base > 0 {
		let with_capital = a.taxable_income + a.capital_base;
		let tariff = if profile.joint_assessment {
			2 * de_income_tax_minor(with_capital / 2, &table.tariff)
		} else {
			de_income_tax_minor(with_capital, &table.tariff)
		};
		let saving = a.capital_income_tax - (tariff - a.tariff_tax);
		if saving > 0 && a.marginal_rate_basis_points < 2500 {
			out.push(TaxOpportunity {
				estimated_saving_minor: Some(saving),
				deadline: Some(de_filing_deadline(table.start_year)),
				assumptions: strings(&[
					"Der Antrag wird in der Steuererklärung gestellt; die Bank behält zunächst die Abgeltungsteuer ein.",
					"Die Schätzung vergleicht nur die Einkommensteuer, nicht die Zuschlagsteuern.",
				]),
				..TaxOpportunity::new(
					"de.guenstigerpruefung",
					"Günstigerprüfung für Kapitalerträge",
					"Der persönliche Steuersatz liegt unter 25 %. Auf Antrag werden die Kapitalerträge statt mit der Abgeltungsteuer mit dem Tarif besteuert (§ 32d Abs. 6 EStG). Die Schätzung vergleicht nur die Einkommensteuer, nicht die Zuschlagsteuern.",
					"https://www.gesetze-im-internet.de/estg/__32d.html",
					rule_year,
				)
			});
		}
	}

	let has_profitable_company = input.linked.iter().any(|linked| {
		de_profile(&linked.profile).is_some_and(|p| p.common.entity_kind == EntityKind::Company)
			&& de_company_result(linked, table).profit_minor > 0
	});
	if has_profitable_company {
		out.push(TaxOpportunity {
			signpost_only: true,
			assumptions: strings(&[
				"Gehalts- und Ausschüttungswege hängen von Beteiligung, Angemessenheit und Sozialversicherung ab.",
				"Die Zahlen dieses Unternehmens werden hier nicht verglichen; ein Steuerberater kann beide Wege beziffern.",
			]),
			..TaxOpportunity::new(
				"de.geschaeftsfuehrer_vergleich",
				"Gehalt und Gewinnausschüttung im Vergleich",
				"Ein Gesellschafter-Geschäftsführer kann den Gewinn als Gehalt oder als Ausschüttung beziehen; beide Wege sind unterschiedlich besteuert (Gehalt: Einkommensteuer mit Zuschlagsteuern; Ausschüttung: Körperschaftsteuer, Gewerbesteuer und Abgeltungsteuer, ab 25 % Beteiligung Teileinkünfteverfahren, § 32d Abs. 2 Nr. 3 EStG). Ein unangemessen niedriges Gehalt kann als verdeckte Gewinnausschüttung gelten; Angemessenheit und Sozialversicherung sind Einzelfallfragen. Dieser Vergleich wird nicht beziffert: Er gehört in die Beratung durch einen Steuerberater, der die volle Situation prüft.",
				"https://www.gesetze-im-internet.de/estg/__32d.html",
				rule_year,
			)
		});
	}
	out
}

fn sole_trader_opportunities(
	input: &TaxInput,
	profile: &DeTaxProfile,
	table: &DeTaxTable,
) -> Vec<TaxOpportunity> {
	let business = de_euer(input, table);
	let deduction = &table.investment_deduction;
	let mut out = Vec::new();
	if business.profit_minor > 0 && business.profit_minor <= deduction.profit_limit {
		out.push(TaxOpportunity {
			deadline: Some(de_filing_deadline(table.start_year)),
			assumptions: strings(&[
				"Die Investition muss im Ansatzjahr geplant und innerhalb von drei Jahren durchgeführt werden; andernfalls wird der Abzug hinzugerechnet.",
				"Die Ersparnis hängt von der Höhe der geplanten Investition und dem Steuersatz ab.",
			]),
			..TaxOpportunity::new(
				"de.investitionsabzugsbetrag",
				"Investitionsabzugsbetrag nach § 7g EStG",
				format!(
					"Für geplante Anschaffungen lassen sich bis zu {} % der voraussichtlichen Kosten gewinnmindernd abziehen, insgesamt höchstens {} je Betrieb. Der Gewinn liegt unter {}, die Gewinngrenze ist damit eingehalten. Die Höhe der Ersparnis hängt von der geplanten Investition und dem Steuersatz ab.",
					deduction.rate_basis_points / 100,
					de_euro(deduction.max_per_business),
					de_euro(deduction.profit_limit)
				),
				"https://www.gesetze-im-internet.de/estg/__7g.html",
				&input.year.label,
			)
		});
	}
	out.extend(small_business_opportunity(input, profile, table));
	out
}

fn small_business_opportunity(
	input: &TaxInput,
	profile: &DeTaxProfile,
	table: &DeTaxTable,
) -> Vec<TaxOpportunity> {
	if !de_charges_vat(profile) {
		return Vec::new();
	}
	let totals = if profile.common.entity_kind == EntityKind::Company {
		de_company_result(input, table).totals
	} else {
		de_euer(input, table).totals
	};
	let turnover: i64 = totals
		.iter()
		.filter(|(code, _)| de_category(code).is_some_and(|c| c.kind == TaxCategoryKind::Income))
		.map(|(_, amount)| amount)
		.sum();
	if profile.previous_year_turnover_minor > table.vat.small_business_previous_year_turnover
		|| turnover > table.vat.small_business_current_year_turnover
	{
		return Vec::new();
	}
	let vat_due = get(&totals, "de.ust.ausgang") - get(&totals, "de.ust.eingang");
	vec![TaxOpportunity {
		estimated_saving_minor: Some(vat_due.max(0)),
		deadline: Some(de_filing_deadline(table.start_year)),
		assumptions: strings(&[
			"Der Vorjahresumsatz und der laufende Umsatz bleiben unter den Grenzen des § 19 UStG.",
			"Ohne Umsatzsteuer entfällt auch der Vorsteuerabzug; die Ersparnis ist die bisherige Zahllast.",
		]),
		..TaxOpportunity::new(
			"de.kleinunternehmerregelung",
			"Kleinunternehmerregelung nach § 19 UStG",
			format!(
				"Der Vorjahresumsatz von {} und der diesjährige Umsatz von {} liegen unter den Grenzen von {} (Vorjahr) und {} (laufendes Jahr). Bleibt der laufende Umsatz unter der Grenze, entfällt die Umsatzsteuer; dafür entfällt auch der Vorsteuerabzug. Die Ersparnis ist die bisherige Zahllast.",
				de_euro(profile.previous_year_turnover_minor),
				de_euro(turnover),
				de_euro(table.vat.small_business_previous_year_turnover),
				de_euro(table.vat.small_business_current_year_turnover)
			),
			"https://www.gesetze-im-internet.de/ustg_1980/__19.html",
			&input.year.label,
		)
	}]
}

fn filing_deadline_opportunity(table: &DeTaxTable) -> TaxOpportunity {
	let self_filed = de_filing_deadline(table.start_year);
	let advised = de_advisor_filing_deadline(table.start_year);
	TaxOpportunity {
		deadline: Some(self_filed),
		assumptions: strings(&[
			"Die Fristen folgen § 149 AO; mit Steuerberater oder Lohnsteuerhilfeverein gilt die verlängerte Frist.",
			"Fällt eine Frist auf einen Samstag, Sonntag oder Feiertag, verschiebt sie sich auf den nächsten Werktag.",
		]),
		..TaxOpportunity::new(
			"de.frist_steuererklaerung",
			"Abgabefrist der Steuererklärung",
			format!(
				"Die Steuererklärung für {} ist bis {} abzugeben (§ 149 Abs. 2 AO). Mit Steuerberater oder Lohnsteuerhilfeverein verlängert sich die Frist bis {} (§ 149 Abs. 3 AO). Fällt eine Frist auf einen Samstag, Sonntag oder Feiertag, verschiebt sie sich auf den nächsten Werktag (§ 108 Abs. 3 AO).",
				table.start_year,
				de_date(self_filed),
				de_date(advised)
			),
			"https://www.gesetze-im-internet.de/ao_1977/__149.html",
			table.start_year.to_string(),
		)
	}
}
