//! The Nigerian rule pack: personal income tax, sole-trader profits,
//! companies income tax with the development levy, and VAT, for 2025 (old
//! regime) and 2026 (Nigeria Tax Act 2025).
//!
//! A port of the earlier pack. Every slice rounds down to a whole kobo, and
//! integer division truncates as the earlier engine's did.

pub mod calendar;
pub mod categories;
pub mod rates;

use std::collections::BTreeMap;

use chrono::NaiveDate;

use self::categories::NG_COMPANY_CATEGORIES;
use self::categories::NG_INDIVIDUAL_CATEGORIES;
use self::categories::NG_SOLE_TRADER_CATEGORIES;
use self::categories::ng_universal_map;
use self::rates::NG_SUPPORTED_START_YEARS;
use self::rates::NgRegime;
use self::rates::NgTaxTable;
use self::rates::ng_rule_set;
use self::rates::ng_rules_verified_on;
use self::rates::ng_table;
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
use super::pack::require_tax_deadline_input;
use super::pack::sum_band_tax;
use super::profile::NgSmallCompanyCeiling;
use super::profile::NgTaxProfile;
use super::profile::TaxProfile;
use super::universal::lookup_map;

pub fn ng_tax_manifest() -> TaxPackManifest {
	use TaxSection::*;
	use TaxSectionCoverage::*;
	TaxPackManifest::new(
		TaxPackMaturity::Preview,
		&[
			(PersonalReturn, Partial),
			(SelfEmployment, Partial),
			(CompanyReturn, Partial),
			(IndirectTax, Partial),
			(CapitalGains, NotBuilt),
			(DigitalAssets, NotBuilt),
			(FilingCalendar, Partial),
			(Payroll, NotBuilt),
		],
	)
}

/// Capital-allowance rates by asset category, NTA 2025 First Schedule
/// Table I.
const CAPITAL_ALLOWANCE_RATES: &[(&str, i64)] = &[
	("ng.biz.capital.building", 1000),
	("ng.biz.capital.plant", 2000),
	("ng.biz.capital.furniture", 2000),
	("ng.biz.capital.motor_vehicle", 2500),
	("ng.biz.capital.software", 2500),
	("ng.biz.capital.intangible", 1000),
	("ng.biz.capital.heavy_transport", 1000),
	("ng.biz.capital.mast", 1000),
	("ng.biz.capital.mining", 2000),
	("ng.biz.capital.other_equipment", 2000),
	("ng.biz.capital.agricultural", 1000),
	("ng.biz.capital.agricultural_equipment", 2000),
	("ng.biz.capital.other", 2500),
	("ng.co.capital.building", 1000),
	("ng.co.capital.plant", 2000),
	("ng.co.capital.furniture", 2000),
	("ng.co.capital.motor_vehicle", 2500),
	("ng.co.capital.software", 2500),
	("ng.co.capital.intangible", 1000),
	("ng.co.capital.heavy_transport", 1000),
	("ng.co.capital.mast", 1000),
	("ng.co.capital.mining", 2000),
	("ng.co.capital.other_equipment", 2000),
	("ng.co.capital.agricultural", 1000),
	("ng.co.capital.agricultural_equipment", 2000),
	("ng.co.capital.other", 2500),
];

fn capital_allowance_rate(code: &str) -> Option<i64> {
	CAPITAL_ALLOWANCE_RATES
		.iter()
		.find(|(c, _)| *c == code)
		.map(|(_, rate)| *rate)
}

fn is_capital(code: &str) -> bool {
	capital_allowance_rate(code).is_some()
}

/// The last table holding `code` wins, as the earlier code-keyed map did.
pub fn ng_category(code: &str) -> Option<&'static TaxCategory> {
	NG_COMPANY_CATEGORIES
		.iter()
		.chain(NG_SOLE_TRADER_CATEGORIES)
		.chain(NG_INDIVIDUAL_CATEGORIES)
		.find(|c| c.code == code)
}

fn categories_of(kind: EntityKind) -> &'static [TaxCategory] {
	match kind {
		EntityKind::Individual => NG_INDIVIDUAL_CATEGORIES,
		EntityKind::SoleTrader => NG_SOLE_TRADER_CATEGORIES,
		EntityKind::Company => NG_COMPANY_CATEGORIES,
	}
}

/// Calendar year of assessment, labelled `2026`.
pub fn ng_tax_year(start_year: i32) -> TaxYear {
	TaxYear {
		jurisdiction: TaxJurisdiction::Ng,
		start_year,
		start: ymd(start_year, 1, 1),
		end: ymd(start_year + 1, 1, 1),
		label: start_year.to_string(),
	}
}

fn unsupported(start_year: i32) -> UnsupportedTaxYear {
	UnsupportedTaxYear {
		jurisdiction: TaxJurisdiction::Ng,
		start_year,
	}
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NgTaxRules;

impl TaxRulePack for NgTaxRules {
	fn jurisdiction(&self) -> TaxJurisdiction {
		TaxJurisdiction::Ng
	}

	fn manifest(&self) -> TaxPackManifest {
		ng_tax_manifest()
	}

	fn supported_start_years(&self) -> Vec<i32> {
		NG_SUPPORTED_START_YEARS.to_vec()
	}

	fn tax_year_for(&self, date: NaiveDate) -> TaxYear {
		use chrono::Datelike;
		ng_tax_year(date.year())
	}

	fn tax_year(&self, start_year: i32) -> PackResult<TaxYear> {
		Ok(ng_tax_year(start_year))
	}

	fn rule_set(&self, start_year: i32) -> PackResult<TaxRuleSet> {
		ng_rule_set(start_year).ok_or_else(|| unsupported(start_year))
	}

	fn categories_for(&self, kind: EntityKind) -> Vec<TaxCategory> {
		categories_of(kind).to_vec()
	}

	fn category(&self, code: &str) -> Option<TaxCategory> {
		ng_category(code).cloned()
	}

	fn map_universal_category(&self, universal_code: &str, kind: EntityKind) -> Option<String> {
		lookup_map(ng_universal_map(kind), universal_code)
	}

	fn report(&self, input: &TaxInput) -> PackResult<TaxReport> {
		let table = table_for(input)?;
		Ok(match input.profile.entity_kind() {
			EntityKind::Individual => individual_report(input, &table),
			EntityKind::SoleTrader => sole_trader_report(input, &table),
			EntityKind::Company => company_report(input, &table),
		})
	}

	fn opportunities(&self, input: &TaxInput, report: &TaxReport) -> Vec<TaxOpportunity> {
		let Ok(table) = table_for(input) else {
			return Vec::new();
		};
		match input.profile.entity_kind() {
			EntityKind::Individual => individual_opportunities(input, report, &table),
			EntityKind::SoleTrader => sole_trader_opportunities(input, &table),
			EntityKind::Company => company_opportunities(input, &table),
		}
	}

	fn deadlines(&self, period: &TaxYear, profile: &TaxProfile) -> PackResult<Vec<TaxDeadline>> {
		require_tax_deadline_input(self, period, profile)?;
		let TaxProfile::Ng(profile) = profile else {
			unreachable!("checked by require_tax_deadline_input");
		};
		Ok(calendar::ng_deadlines(period, profile))
	}
}

fn table_for(input: &TaxInput) -> PackResult<NgTaxTable> {
	assert_eq!(
		input.year.jurisdiction,
		TaxJurisdiction::Ng,
		"The Nigeria rule pack needs a Nigerian tax year."
	);
	assert_eq!(
		input.profile.jurisdiction(),
		TaxJurisdiction::Ng,
		"The Nigeria rule pack needs a Nigerian tax profile."
	);
	ng_table(input.year.start_year).ok_or_else(|| unsupported(input.year.start_year))
}

fn ng_profile(profile: &TaxProfile) -> Option<&NgTaxProfile> {
	match profile {
		TaxProfile::Ng(p) => Some(p),
		_ => None,
	}
}

#[derive(Clone, Debug, Default)]
struct Totals {
	amounts: BTreeMap<String, i64>,
	counts: BTreeMap<String, i64>,
	uncategorized: i64,
}

impl Totals {
	fn get(&self, code: &str) -> i64 {
		self.amounts.get(code).copied().unwrap_or(0)
	}

	fn sum_kind(&self, kind: TaxCategoryKind) -> i64 {
		self.amounts
			.iter()
			.filter(|(code, _)| ng_category(code).is_some_and(|c| c.kind == kind))
			.map(|(_, amount)| amount)
			.sum()
	}
}

fn totals(
	entries: &[TaxEntry],
	kind: EntityKind,
	amount_of: impl Fn(&TaxEntry, &TaxCategory) -> i64,
) -> Totals {
	let mut t = Totals::default();
	for entry in entries {
		let Some(category) = ng_category(&entry.category_code).filter(|c| c.applies_to(kind))
		else {
			t.uncategorized += 1;
			continue;
		};
		*t.amounts.entry(entry.category_code.clone()).or_insert(0) += amount_of(entry, category);
		*t.counts.entry(entry.category_code.clone()).or_insert(0) += 1;
	}
	t
}

/// When VAT is not reclaimed, the VAT on a cost is part of the cost.
fn amount_for(entry: &TaxEntry, category: &TaxCategory, reclaim_vat: bool) -> i64 {
	if reclaim_vat {
		return entry.allowable_minor();
	}
	match category.kind {
		TaxCategoryKind::Expense | TaxCategoryKind::SalesTaxPaid => {
			entry.amount_minor * entry.business_use_percent / 100
		}
		_ => entry.allowable_minor(),
	}
}

fn category_lines(
	catalog: &[TaxCategory],
	totals: &Totals,
	kind: TaxCategoryKind,
	capital: bool,
) -> Vec<TaxReportLine> {
	catalog
		.iter()
		.filter(|c| c.kind == kind && is_capital(c.code) == capital)
		.filter_map(|c| {
			let amount = totals.get(c.code);
			(amount != 0)
				.then(|| line_for(c, amount, totals.counts.get(c.code).copied().unwrap_or(0)))
		})
		.collect()
}

fn line_for(category: &TaxCategory, amount_minor: i64, entry_count: i64) -> TaxReportLine {
	TaxReportLine {
		label: category.label.to_string(),
		amount_minor,
		code: Some(category.code.to_string()),
		report_reference: category.report_reference.map(str::to_string),
		entry_count,
		figure_id: None,
	}
}

fn line(label: impl Into<String>, amount: i64) -> TaxReportLine {
	TaxReportLine::new(label, amount)
}

fn line_ref(label: &str, amount: i64, reference: &str) -> TaxReportLine {
	TaxReportLine {
		report_reference: Some(reference.to_string()),
		..TaxReportLine::new(label, amount)
	}
}

fn tax_on(chargeable: i64, bands: &[TaxBand]) -> i64 {
	sum_band_tax(&apply_tax_bands(chargeable, bands, 0))
}

fn rent_relief(annual_rent: i64, table: &NgTaxTable) -> i64 {
	if annual_rent <= 0 {
		return 0;
	}
	(annual_rent * table.rent_relief_basis_points / 10_000).min(table.rent_relief_cap_minor)
}

fn consolidated_relief_allowance(gross: i64, table: &NgTaxTable) -> i64 {
	if gross <= 0 {
		return 0;
	}
	let percent_part = (gross * table.cra_percent_basis_points / 10_000).max(table.cra_floor_minor);
	percent_part + gross * table.cra_share_basis_points / 10_000
}

/// `N1234` or `N1234.05`, as the earlier pack printed naira.
fn naira(minor: i64) -> String {
	let whole = minor / 100;
	let kobo = minor.rem_euclid(100);
	if kobo == 0 {
		format!("N{whole}")
	} else {
		format!("N{whole}.{kobo:02}")
	}
}

/// `30%`, `7.5%`, `0.75%`.
fn percent(basis_points: i64) -> String {
	let whole = basis_points / 100;
	let hundredths = basis_points.rem_euclid(100);
	if hundredths == 0 {
		format!("{whole}%")
	} else if hundredths % 10 == 0 {
		format!("{whole}.{}%", hundredths / 10)
	} else {
		format!("{whole}.{hundredths:02}%")
	}
}

fn strings(items: &[&str]) -> Vec<String> {
	items.iter().map(|s| (*s).to_string()).collect()
}

fn base_assumptions() -> Vec<String> {
	strings(&[
		"Resident person, taxed on income arising in or derived from Nigeria.",
		"Calendar-year cash basis: entries dated in the year are used, and the Act basis-period rules for trade profits and chargeable gains are not modelled.",
		"No income, gains or reliefs outside OpenBudget.",
		"State and local government levies are excluded.",
	])
}

fn report_shell(
	input: &TaxInput,
	table: &NgTaxTable,
	kind: EntityKind,
	lines: Vec<TaxReportLine>,
	liabilities: Vec<TaxLiability>,
	already_paid: i64,
	assumptions: Vec<String>,
	sections: &[TaxSection],
	uncategorized: i64,
) -> TaxReport {
	let rules = ng_rule_set(input.year.start_year).expect("a supported year has a rule set");
	let manifest = ng_tax_manifest();
	TaxReport {
		year: input.year.clone(),
		entity_kind: kind,
		lines,
		liabilities,
		already_paid_minor: already_paid,
		assumptions,
		sources: table.source_urls.iter().map(|s| (*s).to_string()).collect(),
		rules_verified_on: ng_rules_verified_on(),
		rules_version: rules.version_for(TaxJurisdiction::Ng),
		maturity: manifest.maturity,
		coverage: manifest.sections,
		caveats: rules.caveats_touching(sections, &[]),
		uncategorized_count: uncategorized,
	}
}

struct Business {
	totals: Totals,
	turnover: i64,
	gains: i64,
	capital_loss: i64,
	allowable_expenses: i64,
	capital_expenditure: i64,
	capital_allowance: i64,
	assessable_profit: i64,
	total_profit: i64,
	unused_capital_allowance: i64,
	loss_minor: i64,
	tax_paid: i64,
	output_vat: i64,
	input_vat: i64,
}

fn business(entries: &[TaxEntry], kind: EntityKind, reclaim_vat: bool) -> Business {
	let t = totals(entries, kind, |entry, category| {
		amount_for(entry, category, reclaim_vat)
	});
	let turnover = t.sum_kind(TaxCategoryKind::Income);
	let proceeds = t.sum_kind(TaxCategoryKind::DisposalProceeds);
	let costs = t.sum_kind(TaxCategoryKind::DisposalCost);
	let gains = (proceeds - costs).max(0);
	let capital_loss = (costs - proceeds).max(0);
	let mut allowable_expenses = 0;
	let mut capital_expenditure = 0;
	let mut capital_allowance = 0;
	for (code, amount) in &t.amounts {
		if let Some(rate) = capital_allowance_rate(code) {
			capital_expenditure += amount;
			capital_allowance += amount * rate / 10_000;
			continue;
		}
		if ng_category(code).expect("a known code").kind == TaxCategoryKind::Expense {
			allowable_expenses += amount;
		}
	}
	if !reclaim_vat {
		allowable_expenses += t.sum_kind(TaxCategoryKind::SalesTaxPaid);
	}
	let gross_income = turnover + gains;
	let assessable_profit = (gross_income - allowable_expenses).max(0);
	let total_profit = (assessable_profit - capital_allowance).max(0);
	let tax_paid = t.sum_kind(TaxCategoryKind::TaxPaid);
	let (mut output_vat, mut input_vat) = (0, 0);
	if reclaim_vat {
		output_vat = t.sum_kind(TaxCategoryKind::SalesTaxCollected);
		input_vat = t.sum_kind(TaxCategoryKind::SalesTaxPaid);
		for entry in entries {
			let Some(category) = ng_category(&entry.category_code).filter(|c| c.applies_to(kind))
			else {
				continue;
			};
			match category.kind {
				TaxCategoryKind::Income | TaxCategoryKind::DisposalProceeds => {
					output_vat += entry.sales_tax_minor
				}
				TaxCategoryKind::Expense => input_vat += entry.sales_tax_minor,
				_ => {}
			}
		}
	}
	Business {
		totals: t,
		turnover,
		gains,
		capital_loss,
		allowable_expenses,
		capital_expenditure,
		capital_allowance,
		assessable_profit,
		total_profit,
		unused_capital_allowance: (capital_allowance - assessable_profit).max(0),
		loss_minor: (allowable_expenses - gross_income).max(0),
		tax_paid,
		output_vat,
		input_vat,
	}
}

fn disposal_lines(t: &Totals, gains: i64, capital_loss: i64) -> Vec<TaxReportLine> {
	let mut lines = Vec::new();
	if gains > 0 || capital_loss > 0 {
		lines.push(line_ref(
			"Disposal proceeds",
			t.sum_kind(TaxCategoryKind::DisposalProceeds),
			"NTA 2025 s.33",
		));
		lines.push(line_ref(
			"Acquisition cost",
			t.sum_kind(TaxCategoryKind::DisposalCost),
			"NTA 2025 s.39",
		));
	}
	if gains > 0 {
		lines.push(line_ref(
			"Chargeable gains (proceeds less cost)",
			gains,
			"NTA 2025 s.33",
		));
	}
	if capital_loss > 0 {
		lines.push(line("Capital loss (carried forward)", capital_loss));
	}
	lines
}

fn business_lines(
	catalog: &[TaxCategory],
	p: &Business,
	profit_label: &str,
	reclaim_vat: bool,
) -> Vec<TaxReportLine> {
	let t = &p.totals;
	let mut lines = category_lines(catalog, t, TaxCategoryKind::Income, false);
	lines.extend(category_lines(
		catalog,
		t,
		TaxCategoryKind::OutOfScope,
		false,
	));
	lines.extend(disposal_lines(t, p.gains, p.capital_loss));
	lines.extend(category_lines(catalog, t, TaxCategoryKind::Expense, false));
	if !reclaim_vat {
		lines.extend(category_lines(
			catalog,
			t,
			TaxCategoryKind::SalesTaxPaid,
			false,
		));
	}
	lines.push(line_ref(
		"Total allowable expenses",
		p.allowable_expenses,
		"NTA 2025 s.20",
	));
	lines.push(line_ref(
		"Assessable profits",
		p.assessable_profit,
		"NTA 2025 s.22",
	));
	lines.extend(category_lines(catalog, t, TaxCategoryKind::Expense, true));
	for category in catalog {
		let Some(rate) = capital_allowance_rate(category.code) else {
			continue;
		};
		let expenditure = t.get(category.code);
		if expenditure == 0 {
			continue;
		}
		lines.push(line_ref(
			&format!("Capital allowance: {}", category.label),
			expenditure * rate / 10_000,
			"NTA 2025 First Schedule Table I",
		));
	}
	if p.capital_allowance > 0 {
		lines.push(line_ref(
			"Total capital allowance",
			p.capital_allowance,
			"NTA 2025 First Schedule Table I",
		));
	}
	lines.push(line_ref(profit_label, p.total_profit, "NTA 2025 s.27"));
	if p.unused_capital_allowance > 0 {
		lines.push(line(
			"Unused capital allowance carried forward",
			p.unused_capital_allowance,
		));
	}
	if p.loss_minor > 0 {
		lines.push(line("Loss carried forward", p.loss_minor));
	}
	lines.extend(category_lines(catalog, t, TaxCategoryKind::TaxPaid, false));
	lines
}

fn vat_lines(p: &Business, registered: bool, table: &NgTaxTable) -> Vec<TaxReportLine> {
	if !registered || (p.output_vat == 0 && p.input_vat == 0) {
		return Vec::new();
	}
	let mut lines = vec![
		line_ref(
			"Output VAT on taxable supplies",
			p.output_vat,
			"NTA 2025 s.148",
		),
		line_ref(
			"Input VAT on taxable purchases",
			p.input_vat,
			"NTA 2025 s.156",
		),
	];
	if p.input_vat > p.output_vat {
		lines.push(line_ref(
			"Excess input VAT (credit carried forward or refundable on request)",
			p.input_vat - p.output_vat,
			match table.regime {
				NgRegime::Nta => "NTA 2025 s.156(1)-(2)",
				NgRegime::PitaCita => "VATA (secondary source; section unverified)",
			},
		));
	}
	lines
}

fn vat_liability(p: &Business, table: &NgTaxTable, registered: bool) -> Option<TaxLiability> {
	if !registered || (p.output_vat == 0 && p.input_vat == 0) {
		return None;
	}
	Some(TaxLiability {
		label: "Value added tax (output less input)".to_string(),
		amount_minor: (p.output_vat - p.input_vat).max(0),
		bands: vec![
			TaxBandSlice {
				label: "Output VAT on taxable supplies".to_string(),
				base_minor: p.output_vat,
				rate_basis_points: table.vat_basis_points,
				tax_minor: p.output_vat,
			},
			TaxBandSlice {
				label: "Input VAT on taxable purchases (credit)".to_string(),
				base_minor: p.input_vat,
				rate_basis_points: table.vat_basis_points,
				tax_minor: -p.input_vat,
			},
		],
	})
}

fn vat_assumptions(table: &NgTaxTable, registered: bool) -> Vec<String> {
	if !registered {
		return strings(&[
			"The business is not registered for VAT; no VAT is charged and input VAT is part of the cost.",
		]);
	}
	match table.regime {
		NgRegime::Nta => strings(&[
			"VAT is output tax less input tax; excess input tax is carried forward as a credit or may be claimed back as a refund on request (NTA s.156(1)-(2)), and a wholly zero-rated supplier may request a refund of input VAT (s.156(4)).",
			"Input VAT is treated as fully recoverable; the Act requires apportionment where supplies are partly exempt.",
		]),
		NgRegime::PitaCita => strings(&[
			"VAT is output tax less input tax; excess input tax is carried forward as a credit. The refund rules of the old Value Added Tax Act were not researched.",
			"Input VAT is treated as fully recoverable; apportionment where supplies are partly exempt is not modelled for 2025.",
		]),
	}
}

const CAPITAL_ALLOWANCE_ASSUMPTION: &str = "Capital allowance is one year at the First Schedule Table I rates on current-year additions; prior-year assets, disposals and balancing charges are not tracked.";
const PITA_SECONDARY: &str = "The 2025 figures are secondary-sourced (PwC and other summaries); the Personal Income Tax Act text was not read.";
const WHOLLY_AND_EXCLUSIVELY: &str = "Business expenses are assumed to be wholly and exclusively incurred in producing the income; no expense is reclassified.";

struct Individual {
	totals: Totals,
	gains: i64,
	capital_loss: i64,
	linked_tax_paid: i64,
	linked_lines: Vec<TaxReportLine>,
	skipped_linked_inputs: i64,
	reliefs: i64,
	statutory_relief: i64,
	total_income: i64,
	chargeable_income: i64,
	already_paid: i64,
}

fn linked_sole_trades(input: &TaxInput) -> Vec<Business> {
	input
		.linked
		.iter()
		.filter(|link| link.profile.entity_kind() == EntityKind::SoleTrader)
		.map(|link| {
			business(
				&link.entries,
				EntityKind::SoleTrader,
				link.profile.common().sales_tax_registered,
			)
		})
		.collect()
}

fn linked_lines(links: &[Business]) -> Vec<TaxReportLine> {
	let mut lines = Vec::new();
	for (index, b) in links.iter().enumerate() {
		let suffix = if links.len() == 1 {
			String::new()
		} else {
			format!(" {}", index + 1)
		};
		if b.total_profit > 0 {
			lines.push(line(
				format!("Profit from linked business{suffix}"),
				b.total_profit,
			));
		}
		if b.loss_minor > 0 {
			lines.push(line(
				format!("Loss from linked business{suffix} (carried forward)"),
				b.loss_minor,
			));
		}
	}
	lines
}

fn annual_rent(input: &TaxInput) -> i64 {
	ng_profile(&input.profile).map_or(0, |p| p.annual_rent_minor.max(0))
}

fn individual(input: &TaxInput, table: &NgTaxTable) -> Individual {
	let t = totals(&input.entries, EntityKind::Individual, |entry, _| {
		entry.allowable_minor()
	});
	let income = t.sum_kind(TaxCategoryKind::Income);
	let proceeds = t.sum_kind(TaxCategoryKind::DisposalProceeds);
	let costs = t.sum_kind(TaxCategoryKind::DisposalCost);
	let gains = (proceeds - costs).max(0);
	let capital_loss = (costs - proceeds).max(0);
	let reliefs: i64 = NG_INDIVIDUAL_CATEGORIES
		.iter()
		.filter(|c| c.kind == TaxCategoryKind::Relief)
		.map(|c| t.get(c.code))
		.sum();
	let links = linked_sole_trades(input);
	let linked_profit: i64 = links
		.iter()
		.filter(|b| b.total_profit > 0)
		.map(|b| b.total_profit)
		.sum();
	let linked_tax_paid: i64 = links.iter().map(|b| b.tax_paid).sum();
	let total_income = income + gains + linked_profit;
	let statutory_relief = match table.regime {
		NgRegime::Nta => rent_relief(annual_rent(input), table),
		NgRegime::PitaCita => consolidated_relief_allowance(total_income, table),
	};
	let chargeable_income = (total_income - reliefs - statutory_relief).max(0);
	let recorded_tax_paid = t.sum_kind(TaxCategoryKind::TaxPaid);
	Individual {
		gains,
		capital_loss,
		linked_tax_paid,
		linked_lines: linked_lines(&links),
		skipped_linked_inputs: input
			.linked
			.iter()
			.filter(|link| link.profile.entity_kind() != EntityKind::SoleTrader)
			.count() as i64,
		reliefs,
		statutory_relief,
		total_income,
		chargeable_income,
		already_paid: recorded_tax_paid + linked_tax_paid,
		totals: t,
	}
}

fn individual_report(input: &TaxInput, table: &NgTaxTable) -> TaxReport {
	let p = individual(input, table);
	let slices = apply_tax_bands(p.chargeable_income, table.bands, 0);
	let progressive_tax = sum_band_tax(&slices);
	let minimum_tax = match table.regime {
		NgRegime::Nta => 0,
		NgRegime::PitaCita => p.total_income * table.minimum_tax_basis_points / 10_000,
	};
	let payable = progressive_tax.max(minimum_tax);
	let minimum_applies = payable > progressive_tax;
	let charged_slices = if minimum_applies {
		vec![TaxBandSlice {
			label: "Minimum tax at 1% of gross income".to_string(),
			base_minor: p.total_income,
			rate_basis_points: table.minimum_tax_basis_points,
			tax_minor: minimum_tax,
		}]
	} else {
		slices
	};
	let catalog = NG_INDIVIDUAL_CATEGORIES;
	let t = &p.totals;
	let mut lines = category_lines(catalog, t, TaxCategoryKind::Income, false);
	lines.extend(category_lines(
		catalog,
		t,
		TaxCategoryKind::OutOfScope,
		false,
	));
	lines.extend(disposal_lines(t, p.gains, p.capital_loss));
	lines.extend(p.linked_lines.iter().cloned());
	lines.push(line_ref("Total income", p.total_income, "NTA 2025 s.28"));
	lines.extend(category_lines(catalog, t, TaxCategoryKind::Relief, false));
	if p.statutory_relief > 0 {
		let (label, reference, figure) = match table.regime {
			NgRegime::Nta => (
				"Rent relief (20% of annual rent, capped at N500,000)",
				"NTA 2025 s.30(2)(a)(vi)",
				"rentReliefCap",
			),
			NgRegime::PitaCita => (
				"Consolidated relief allowance",
				"PITA (secondary source; section unverified)",
				"consolidatedReliefAllowanceFloor",
			),
		};
		lines.push(TaxReportLine {
			figure_id: Some(figure.to_string()),
			..line_ref(label, p.statutory_relief, reference)
		});
	}
	if minimum_applies {
		lines.push(TaxReportLine {
			figure_id: Some("minimumTaxRate".to_string()),
			..line_ref(
				"Minimum tax at 1% of gross income (replaces the lower progressive tax)",
				minimum_tax,
				"PITA (secondary source; section unverified)",
			)
		});
	}
	lines.push(line_ref(
		"Chargeable income",
		p.chargeable_income,
		match table.regime {
			NgRegime::Nta => "NTA 2025 s.30",
			NgRegime::PitaCita => "PITA (secondary source; section unverified)",
		},
	));
	lines.extend(category_lines(catalog, t, TaxCategoryKind::TaxPaid, false));
	if p.linked_tax_paid > 0 {
		lines.push(line("Tax paid by linked businesses", p.linked_tax_paid));
	}

	let nta = table.regime == NgRegime::Nta;
	let mut assumptions = base_assumptions();
	if nta {
		assumptions.push("Rent relief uses the annual rent recorded in the profile; keep the tenancy agreement and rent receipts as evidence.".to_string());
	} else {
		assumptions.extend(strings(&[
			"The 2025 figures are secondary-sourced (PwC and other summaries); the Personal Income Tax Act text was not read.",
			"The consolidated relief allowance (the higher of N200,000 or 1% of gross income, plus 20% of gross income) applies instead of the Nigeria Tax Act rent relief; the annual rent recorded in the profile is not used for 2025.",
			"The 1% minimum tax is payable where it exceeds the progressive tax; exemptions from minimum tax are not modelled.",
			"Approved-channel foreign dividend, interest, rent and royalty are recorded out of scope; the old PITA foreign income rules were not researched.",
		]));
	}
	if nta {
		assumptions.push("Foreign dividend, interest, rent and royalty brought into Nigeria through approved channels are exempt (NTA 2025 s.163(1)(s)) and recorded out of scope; foreign employment and business income are not exempt.".to_string());
	}
	assumptions.extend(strings(&[
		"Worldwide income is included for a resident individual; foreign tax credits are not modelled.",
		"Franked dividends and final-tax interest are excluded from total income.",
		"Capital gains exemptions and reliefs in Part VIII (private residence, personal chattels, motor vehicles, gifts, certain share disposals) are not modelled; record exempt disposals out of scope.",
		"Employment exemptions and benefits-in-kind valuation rules are not modelled; record the taxable value only.",
		"Pension, NHF and NHIS deductions use the amounts recorded; statutory caps and approved-scheme conditions are not checked.",
		"Business losses and unused capital allowances are carried forward, not offset against other income.",
	]));
	if nta {
		assumptions.push("The minimum-wage exemption in section 58 is not modelled.".to_string());
	}
	assumptions.push(
		"Tax deducted at source is credited only when recorded as a tax-paid category.".to_string(),
	);
	if p.skipped_linked_inputs > 0 {
		assumptions.push(format!(
			"{} linked input(s) were not sole trades and were left out of this return.",
			p.skipped_linked_inputs
		));
	}

	let mut sections = vec![TaxSection::PersonalReturn];
	if !p.linked_lines.is_empty() {
		sections.push(TaxSection::SelfEmployment);
	}
	if p.gains > 0 {
		sections.push(TaxSection::CapitalGains);
	}
	let liabilities = vec![TaxLiability {
		bands: charged_slices,
		..TaxLiability::new("Personal income tax", payable)
	}];
	report_shell(
		input,
		table,
		EntityKind::Individual,
		lines,
		liabilities,
		p.already_paid,
		assumptions,
		&sections,
		p.totals.uncategorized,
	)
}

fn sole_trader_report(input: &TaxInput, table: &NgTaxTable) -> TaxReport {
	let registered = input.profile.common().sales_tax_registered;
	let p = business(&input.entries, EntityKind::SoleTrader, registered);
	let mut lines = business_lines(
		NG_SOLE_TRADER_CATEGORIES,
		&p,
		"Profit chargeable on the owner personal return",
		registered,
	);
	lines.extend(vat_lines(&p, registered, table));
	let mut assumptions = base_assumptions();
	assumptions.extend(strings(&[
		"The business profit is taxed on the owner personal return; this report shows the profit that feeds it.",
		"Tax deducted at source is credited on the owner personal return, not against this business report.",
	]));
	if table.regime == NgRegime::PitaCita {
		assumptions.push(PITA_SECONDARY.to_string());
	}
	assumptions.push(CAPITAL_ALLOWANCE_ASSUMPTION.to_string());
	assumptions.extend(strings(&[
		WHOLLY_AND_EXCLUSIVELY,
		"VAT is charged only when the business is registered; otherwise input VAT is part of the cost.",
	]));
	if registered {
		assumptions.extend(vat_assumptions(table, registered));
	}
	let mut sections = vec![TaxSection::SelfEmployment];
	if registered {
		sections.push(TaxSection::IndirectTax);
	}
	let liabilities = vat_liability(&p, table, registered).into_iter().collect();
	report_shell(
		input,
		table,
		EntityKind::SoleTrader,
		lines,
		liabilities,
		0,
		assumptions,
		&sections,
		p.totals.uncategorized,
	)
}

fn small_company_ceiling_minor(table: &NgTaxTable, profile: &TaxProfile) -> i64 {
	match ng_profile(profile).map(|p| p.small_company_ceiling) {
		Some(NgSmallCompanyCeiling::NtaaIntended) => table.small_company_turnover_ceiling_alt_minor,
		_ => table.small_company_turnover_ceiling_minor,
	}
}

fn is_small_company(p: &Business, table: &NgTaxTable, profile: &TaxProfile) -> bool {
	if p.turnover > small_company_ceiling_minor(table, profile) {
		return false;
	}
	if p.totals
		.amounts
		.contains_key("ng.co.revenue.professional_services")
	{
		return false;
	}
	p.capital_expenditure <= table.small_company_fixed_assets_ceiling_minor
}

fn company_is_small(p: &Business, table: &NgTaxTable, profile: &TaxProfile) -> bool {
	match table.regime {
		NgRegime::Nta => is_small_company(p, table, profile),
		NgRegime::PitaCita => p.turnover <= table.medium_company_turnover_floor_minor,
	}
}

fn cit_rate_basis_points(turnover: i64, table: &NgTaxTable) -> i64 {
	match table.regime {
		NgRegime::Nta => table.cit_basis_points,
		NgRegime::PitaCita if turnover <= table.medium_company_turnover_floor_minor => 0,
		NgRegime::PitaCita if turnover <= table.medium_company_turnover_ceiling_minor => {
			table.cit_medium_basis_points
		}
		NgRegime::PitaCita => table.cit_basis_points,
	}
}

fn company_report(input: &TaxInput, table: &NgTaxTable) -> TaxReport {
	let registered = input.profile.common().sales_tax_registered;
	let p = business(&input.entries, EntityKind::Company, registered);
	let nta = table.regime == NgRegime::Nta;
	let small = company_is_small(&p, table, &input.profile);
	let cit_rate = if small {
		0
	} else {
		cit_rate_basis_points(p.turnover, table)
	};
	let cit = p.total_profit * cit_rate / 10_000;
	let levy_bp = match (small, table.regime) {
		(true, _) => 0,
		(false, NgRegime::Nta) => table.development_levy_basis_points,
		(false, NgRegime::PitaCita) => table.tertiary_education_tax_basis_points,
	};
	let levy = p.assessable_profit * levy_bp / 10_000;
	let (cit_label, cit_slice_label) = if small {
		(
			"Companies income tax (small company at 0%)".to_string(),
			"Small company at 0%".to_string(),
		)
	} else {
		let rate = percent(cit_rate);
		let label = if nta {
			"Companies income tax".to_string()
		} else if cit_rate == table.cit_medium_basis_points {
			format!("Companies income tax (medium company at {rate})")
		} else {
			format!("Companies income tax (large company at {rate})")
		};
		let slice = if nta {
			format!("Total profits at {rate}")
		} else {
			format!("Total profits at {rate} (CITA turnover tier)")
		};
		(label, slice)
	};
	let (levy_label, levy_slice_label) = if nta {
		(
			"Development levy",
			format!("Assessable profits at {}", percent(levy_bp)),
		)
	} else {
		(
			"Tertiary education tax",
			format!(
				"Assessable profits at {} (small companies exempt)",
				percent(levy_bp)
			),
		)
	};
	let mut liabilities = vec![TaxLiability {
		label: cit_label,
		amount_minor: cit,
		bands: vec![TaxBandSlice {
			label: cit_slice_label,
			base_minor: p.total_profit,
			rate_basis_points: cit_rate,
			tax_minor: cit,
		}],
	}];
	if !small && p.assessable_profit > 0 && levy_bp > 0 {
		liabilities.push(TaxLiability {
			label: levy_label.to_string(),
			amount_minor: levy,
			bands: vec![TaxBandSlice {
				label: levy_slice_label,
				base_minor: p.assessable_profit,
				rate_basis_points: levy_bp,
				tax_minor: levy,
			}],
		});
	}
	liabilities.extend(vat_liability(&p, table, registered));
	let mut lines = business_lines(NG_COMPANY_CATEGORIES, &p, "Total profits", registered);
	lines.extend(vat_lines(&p, registered, table));

	let mut assumptions = base_assumptions();
	assumptions.extend(strings(&[
		"Company resident in Nigeria for tax purposes.",
		"Accounting period assumed to end on 31 December.",
	]));
	if nta {
		assumptions.extend(strings(&[
			"Total fixed assets are assumed not to exceed N250,000,000 unless capital additions in the year already exceed that ceiling; OpenBudget does not track a balance sheet.",
			"Small company status is inferred from turnover and professional-services revenue; a company providing professional services is never small.",
		]));
		if p.turnover > table.small_company_turnover_ceiling_minor
			&& p.turnover <= table.small_company_turnover_ceiling_alt_minor
		{
			assumptions.push("Turnover is above the N50,000,000 small company ceiling in the Nigeria Tax Act (the section number is unverified) and within the N100,000,000 \"small business\" ceiling in the Nigeria Tax Administration Act. The two Acts disagree: officials describe N50,000,000 as a gazetting error and N100,000,000 as the intended figure, and no enacted correction was found as of 5 November 2026. As gazetted this company pays 30% companies income tax plus the 4% development levy; under the Administration Act figure it would pay 0%. Confirm with the Nigeria Revenue Service before relying on either.".to_string());
		}
		let mne = ng_profile(&input.profile).is_some_and(|p| p.mne_group_member);
		if p.turnover >= table.minimum_etr_turnover_minor || mne {
			assumptions.push("The 15% minimum effective tax rate in section 57 applies to this company (aggregate turnover of N20,000,000,000 or more, or a constituent entity of a multinational group). OpenBudget does not compute the top-up: it needs net profits before tax per audited financial statements, less 5% of depreciation and personnel cost.".to_string());
		}
		assumptions.extend(strings(&[
			"Companies income tax is 0% for a small company and 30% for any other company under section 56; the gazette shows no other rate.",
			CAPITAL_ALLOWANCE_ASSUMPTION,
		]));
	} else {
		assumptions.extend(strings(&[
			"The 2025 figures are secondary-sourced (KPMG, Commenda and other summaries); the Companies Income Tax Act text was not read.",
			"Companies income tax follows the CITA turnover tiers: 0% at or below N25,000,000, 20% above N25,000,000 up to N100,000,000, and 30% above N100,000,000. Fixed-asset conditions and the professional-services exclusion are not modelled for 2025.",
			"The 3% tertiary education tax is charged on assessable profits and small companies are exempt; it replaces the Nigeria Tax Act development levy for 2025.",
		]));
	}
	assumptions.extend(strings(&[
		WHOLLY_AND_EXCLUSIVELY,
		"Capital gains exemptions in Part VIII (for example, certain share disposals) are not modelled; record exempt disposals out of scope.",
		"Capital losses are carried forward and do not reduce other income.",
		"Losses brought forward and loss relief across separate trades are not tracked; the report uses the current year only.",
		"The substitution of dividend for total profit in section 9 is not modelled; dividends paid are recorded out of scope.",
	]));
	assumptions.extend(vat_assumptions(table, registered));
	assumptions.push("Tax paid at source is credited against income tax; input VAT is not part of the balance due.".to_string());

	let mut sections = vec![TaxSection::CompanyReturn];
	if registered {
		sections.push(TaxSection::IndirectTax);
	}
	report_shell(
		input,
		table,
		EntityKind::Company,
		lines,
		liabilities,
		p.tax_paid,
		assumptions,
		&sections,
		p.totals.uncategorized,
	)
}

const NTA_URI: &str = "https://www.nrs.gov.ng/uploads/NIGERIA_TAX_ACT_2025_ef6bb812a5.pdf";
const NTAA_URI: &str = "https://tat.gov.ng/Nigeria-Tax-Act-2025.pdf";

fn figure_grade(table: &NgTaxTable) -> TaxEvidenceGrade {
	if table.regime == NgRegime::Nta {
		TaxEvidenceGrade::Primary
	} else {
		TaxEvidenceGrade::Secondary
	}
}

fn opportunity(
	id: &str,
	title: &str,
	explanation: String,
	source: &str,
	rule_year: &str,
) -> TaxOpportunity {
	TaxOpportunity::new(id, title, explanation, source, rule_year)
}

fn individual_opportunities(
	input: &TaxInput,
	report: &TaxReport,
	table: &NgTaxTable,
) -> Vec<TaxOpportunity> {
	let p = individual(input, table);
	let rent = annual_rent(input);
	let nta = table.regime == NgRegime::Nta;
	let grade = figure_grade(table);
	let rule_year = input.year.label.as_str();
	let mut out = Vec::new();

	if nta {
		if rent == 0 {
			out.push(TaxOpportunity {
				needs_evidence: true,
				assumptions: strings(&[
					"The relief needs the tenancy agreement and rent receipts as evidence.",
					"The cap is per year of assessment on rent for your home.",
				]),
				..opportunity(
					"ng.rent_relief",
					"Rent relief",
					"Rent relief is 20% of the annual rent you pay, capped at N500,000. Add your annual rent to the Nigeria tax profile so the return can claim it, and keep the tenancy agreement and receipts.".to_string(),
					NTA_URI,
					rule_year,
				)
			});
		} else {
			let with_relief = tax_on(p.chargeable_income, table.bands);
			let without_relief = tax_on((p.total_income - p.reliefs).max(0), table.bands);
			out.push(TaxOpportunity {
				estimated_saving_minor: Some(without_relief - with_relief),
				needs_evidence: true,
				assumptions: strings(&[
					"The rent recorded on the tax profile is the annual rent for your home.",
					"The relief needs the tenancy agreement and rent receipts as evidence.",
				]),
				..opportunity(
					"ng.rent_relief",
					"Rent relief",
					format!(
						"The return claims {} of rent relief: 20% of {}, within the N500,000 cap. Keep the tenancy agreement and rent receipts as evidence.",
						naira(p.statutory_relief),
						naira(rent)
					),
					NTA_URI,
					rule_year,
				)
			});
		}
	}

	let pension = p.totals.get("ng.ind.relief.pension");
	if pension > 0 {
		let with_relief = tax_on(p.chargeable_income, table.bands);
		let without_relief = tax_on(
			(p.total_income - (p.reliefs - pension) - p.statutory_relief).max(0),
			table.bands,
		);
		out.push(TaxOpportunity {
			estimated_saving_minor: nta.then_some(without_relief - with_relief),
			grade,
			needs_evidence: true,
			assumptions: strings(&[
				"Contributions are to a Pension Reform Act scheme; the scheme statement is the evidence.",
				"Additional voluntary contributions have separate limits set by the pension administrator.",
			]),
			..opportunity(
				"ng.voluntary_pension",
				"Pension contributions reduce taxable income",
				format!(
					"{} of Pension Reform Act contributions is deducted from total income. Additional voluntary contributions may also qualify; confirm the limits with your pension administrator.",
					naira(pension)
				),
				NTA_URI,
				rule_year,
			)
		});
	} else {
		out.push(TaxOpportunity {
			grade,
			..opportunity(
				"ng.voluntary_pension",
				"Voluntary pension contributions",
				"Contributions under the Pension Reform Act are deductible from total income. Confirm the approved scheme and limits with your pension administrator before contributing.".to_string(),
				NTA_URI,
				rule_year,
			)
		});
	}

	let credit = if report.already_paid_minor > 0 {
		format!(
			" The report already credits {} of tax paid.",
			naira(report.already_paid_minor)
		)
	} else {
		String::new()
	};
	out.push(TaxOpportunity {
		grade,
		assumptions: strings(&["The federal law sets no single filing date; the state internal revenue service publishes it."]),
		..opportunity(
			"ng.annual_return",
			"Annual return filing",
			format!(
				"Every taxable person files an annual return, even when no tax is due. The Nigeria Tax Administration Act 2025 sets no federal filing date; your state internal revenue service publishes it.{credit}"
			),
			NTAA_URI,
			rule_year,
		)
	});
	out
}

fn sole_trader_opportunities(input: &TaxInput, table: &NgTaxTable) -> Vec<TaxOpportunity> {
	let registered = input.profile.common().sales_tax_registered;
	let p = business(&input.entries, EntityKind::SoleTrader, registered);
	let rule_year = input.year.label.as_str();
	let mut out = vec![vat_opportunity(
		&p,
		table,
		registered,
		"ng.biz.revenue.professional_services",
		rule_year,
	)];
	if p.capital_allowance > 0 {
		out.push(TaxOpportunity {
			grade: figure_grade(table),
			needs_evidence: true,
			assumptions: strings(&[
				"The allowance method and the notional carry forward follow the First Schedule Table I rates and are not yet confirmed against the enacted text.",
				"Purchase invoices for the assets are the evidence.",
			]),
			..opportunity(
				"ng.capital_allowance",
				"Capital allowance on business assets",
				format!(
					"{} of capital additions gives a {} allowance at the First Schedule Table I rates. The tax saved depends on the owner marginal rate on the personal return.",
					naira(p.capital_expenditure),
					naira(p.capital_allowance)
				),
				NTA_URI,
				rule_year,
			)
		});
	}
	out
}

fn company_opportunities(input: &TaxInput, table: &NgTaxTable) -> Vec<TaxOpportunity> {
	let registered = input.profile.common().sales_tax_registered;
	let p = business(&input.entries, EntityKind::Company, registered);
	let rule_year = input.year.label.as_str();
	let small = company_is_small(&p, table, &input.profile);
	let secondary = |o: TaxOpportunity| TaxOpportunity {
		grade: TaxEvidenceGrade::Secondary,
		..o
	};
	let mut out = Vec::new();
	if small {
		let (explanation, levy_title) = match table.regime {
			NgRegime::Nta => (
				format!(
					"Turnover of {} is within the {} ceiling, the company does not provide professional services, and fixed assets are assumed below N250,000,000. The company pays 0% instead of 30% companies income tax. Exempt status holds only if the turnover and fixed-asset conditions are both met; the two 2025 Acts disagree on the turnover figure, so no saving is quantified until the enacted text is confirmed.",
					naira(p.turnover),
					naira(small_company_ceiling_minor(table, &input.profile))
				),
				"Small companies are outside the development levy",
			),
			NgRegime::PitaCita => (
				format!(
					"Turnover of {} is within the {} small company ceiling under the old Companies Income Tax Act. The company pays 0% companies income tax instead of the 20% or 30% tiers. The 2025 old-regime figures come from secondary summaries, so no saving is quantified until the Act texts are read.",
					naira(p.turnover),
					naira(table.medium_company_turnover_floor_minor)
				),
				"Small companies are outside the tertiary education tax",
			),
		};
		out.push(secondary(TaxOpportunity {
			assumptions: strings(&[
				"Exempt status holds only if the turnover and fixed-asset conditions are both met.",
				"The Nigeria Tax Act and the Tax Administration Act disagree on the turnover ceiling; the profile chooses which applies.",
			]),
			..opportunity("ng.small_company", "Small company status", explanation, NTA_URI, rule_year)
		}));
		out.push(secondary(opportunity(
			"ng.development_levy",
			levy_title,
			"The levy is charged on the assessable profits of companies other than small companies. The report does not charge it; the exemption follows the same disputed small-company ceiling, so no amount is quantified here.".to_string(),
			NTA_URI,
			rule_year,
		)));
	} else {
		let reason = match table.regime {
			NgRegime::Nta => {
				let ceiling = small_company_ceiling_minor(table, &input.profile);
				if p.turnover > ceiling {
					format!(
						"Turnover of {} is above the {} small company ceiling.",
						naira(p.turnover),
						naira(ceiling)
					)
				} else if p
					.totals
					.amounts
					.contains_key("ng.co.revenue.professional_services")
				{
					"A company providing professional services is not a small company.".to_string()
				} else {
					format!(
						"Capital additions of {} exceed the N250,000,000 fixed asset ceiling.",
						naira(p.capital_expenditure)
					)
				}
			}
			NgRegime::PitaCita => format!(
				"Turnover of {} is above the {} small company ceiling under the old Companies Income Tax Act.",
				naira(p.turnover),
				naira(table.medium_company_turnover_floor_minor)
			),
		};
		out.push(secondary(opportunity(
			"ng.small_company",
			"Small company status not available",
			reason,
			NTA_URI,
			rule_year,
		)));
	}
	out.push(vat_opportunity(
		&p,
		table,
		registered,
		"ng.co.revenue.professional_services",
		rule_year,
	));
	let year = input.year.start_year;
	out.push(TaxOpportunity {
		deadline: Some(ymd(year + 1, 6, 30)),
		grade: figure_grade(table),
		assumptions: strings(&["The deadline counts six months from the end of the accounting year, assuming a 31 December year end."]),
		..opportunity(
			"ng.company_return",
			"Company return filing deadline",
			format!(
				"A company in business for more than 18 months files its return within six months after the end of its accounting year. With a 31 December year end, the {year} return is due by 30 June {}.",
				year + 1
			),
			NTAA_URI,
			rule_year,
		)
	});
	out
}

fn vat_opportunity(
	p: &Business,
	table: &NgTaxTable,
	registered: bool,
	professional_services_code: &str,
	rule_year: &str,
) -> TaxOpportunity {
	let professional = p.totals.amounts.contains_key(professional_services_code);
	let small = p.turnover <= table.vat_small_business_turnover_ceiling_minor
		&& !professional
		&& p.capital_expenditure <= table.vat_small_business_fixed_assets_ceiling_minor;
	let ceiling = naira(table.vat_small_business_turnover_ceiling_minor);
	let (title, explanation) = match (small, registered) {
		(true, true) => (
			"Small business VAT opt-out",
			format!(
				"Turnover of {} is within the {ceiling} small business ceiling. A small business may opt out of VAT registration, charging and monthly returns by written notice to the Service.",
				naira(p.turnover)
			),
		),
		(true, false) => (
			"Small business VAT exemption",
			format!(
				"Turnover of {} is within the {ceiling} small business ceiling, the business does not provide professional services, and fixed assets are assumed below N250,000,000. A small business need not register for VAT, charge VAT or file monthly returns.",
				naira(p.turnover)
			),
		),
		(false, true) => (
			"VAT returns are due monthly",
			"The business is above the small business ceiling, provides professional services, or has fixed assets above N250,000,000. VAT returns are due by the 21st day of the following month and remit output tax less input tax.".to_string(),
		),
		(false, false) => (
			"VAT registration",
			format!(
				"The business is above the {ceiling} small business ceiling, provides professional services, or has fixed assets above N250,000,000. VAT registration brings {} on taxable supplies and returns due by the 21st day of the following month.",
				percent(table.vat_basis_points)
			),
		),
	};
	TaxOpportunity {
		grade: figure_grade(table),
		assumptions: strings(&[
			"The small business ceiling is the rolling 12-month gross turnover test with the fixed-asset limit.",
			"Professional services companies are outside the small business rules regardless of turnover.",
		]),
		..opportunity(
			"ng.vat_registration",
			title,
			explanation,
			NTAA_URI,
			rule_year,
		)
	}
}
