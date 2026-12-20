//! The jurisdiction-neutral tax contract every rule pack speaks.
//!
//! These types mirror the earlier server's tax model one for one so a report
//! computed here quotes the same figures, caveats and coverage the earlier
//! clients read. Money is integer minor units, rates are basis points, and a
//! date is a calendar day with no time zone: a tax year is a run of days.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use chrono::Datelike;
use chrono::NaiveDate;

/// The kind of entity a tax return is prepared for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EntityKind {
	Individual,
	SoleTrader,
	Company,
}

impl EntityKind {
	pub const ALL: [EntityKind; 3] = [Self::Individual, Self::SoleTrader, Self::Company];

	/// The wire name the entity table and every stored profile use.
	pub fn name(self) -> &'static str {
		match self {
			Self::Individual => "individual",
			Self::SoleTrader => "soleTrader",
			Self::Company => "company",
		}
	}

	pub fn parse(raw: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|kind| kind.name() == raw)
	}
}

/// A country with a tax rule pack, and the currency its returns are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TaxJurisdiction {
	Gb,
	Us,
	Ng,
	De,
}

impl TaxJurisdiction {
	pub const ALL: [TaxJurisdiction; 4] = [Self::Gb, Self::Us, Self::Ng, Self::De];

	pub fn country_code(self) -> &'static str {
		match self {
			Self::Gb => "GB",
			Self::Us => "US",
			Self::Ng => "NG",
			Self::De => "DE",
		}
	}

	pub fn currency_code(self) -> &'static str {
		match self {
			Self::Gb => "GBP",
			Self::Us => "USD",
			Self::Ng => "NGN",
			Self::De => "EUR",
		}
	}

	/// Case-insensitive, as the earlier contract was.
	pub fn from_country_code(code: &str) -> Option<Self> {
		let upper = code.to_ascii_uppercase();
		Self::ALL.into_iter().find(|j| j.country_code() == upper)
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TaxSection {
	PersonalReturn,
	SelfEmployment,
	CompanyReturn,
	IndirectTax,
	CapitalGains,
	DigitalAssets,
	FilingCalendar,
	Payroll,
}

impl TaxSection {
	pub const ALL: [TaxSection; 8] = [
		Self::PersonalReturn,
		Self::SelfEmployment,
		Self::CompanyReturn,
		Self::IndirectTax,
		Self::CapitalGains,
		Self::DigitalAssets,
		Self::FilingCalendar,
		Self::Payroll,
	];

	pub fn name(self) -> &'static str {
		match self {
			Self::PersonalReturn => "personalReturn",
			Self::SelfEmployment => "selfEmployment",
			Self::CompanyReturn => "companyReturn",
			Self::IndirectTax => "indirectTax",
			Self::CapitalGains => "capitalGains",
			Self::DigitalAssets => "digitalAssets",
			Self::FilingCalendar => "filingCalendar",
			Self::Payroll => "payroll",
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaxSectionCoverage {
	Full,
	Partial,
	SignpostOnly,
	NotApplicable,
	NotBuilt,
}

impl TaxSectionCoverage {
	pub fn name(self) -> &'static str {
		match self {
			Self::Full => "full",
			Self::Partial => "partial",
			Self::SignpostOnly => "signpostOnly",
			Self::NotApplicable => "notApplicable",
			Self::NotBuilt => "notBuilt",
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaxPackMaturity {
	Preview,
	Reviewed,
}

impl TaxPackMaturity {
	pub fn name(self) -> &'static str {
		match self {
			Self::Preview => "preview",
			Self::Reviewed => "reviewed",
		}
	}
}

/// What a pack covers, so a report never implies more than it computed.
#[derive(Clone, Debug)]
pub struct TaxPackManifest {
	pub maturity: TaxPackMaturity,
	pub sections: BTreeMap<TaxSection, TaxSectionCoverage>,
}

impl TaxPackManifest {
	pub fn new(maturity: TaxPackMaturity, sections: &[(TaxSection, TaxSectionCoverage)]) -> Self {
		Self {
			maturity,
			sections: sections.iter().copied().collect(),
		}
	}

	pub fn coverage_of(&self, section: TaxSection) -> TaxSectionCoverage {
		self.sections
			.get(&section)
			.copied()
			.unwrap_or(TaxSectionCoverage::NotBuilt)
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaxEvidenceGrade {
	Primary,
	Secondary,
	Inferred,
}

impl TaxEvidenceGrade {
	pub fn name(self) -> &'static str {
		match self {
			Self::Primary => "primary",
			Self::Secondary => "secondary",
			Self::Inferred => "inferred",
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaxFigureUnit {
	CurrencyMinor,
	RateBasisPoints,
	Percent,
	Count,
}

impl TaxFigureUnit {
	pub fn name(self) -> &'static str {
		match self {
			Self::CurrencyMinor => "currencyMinor",
			Self::RateBasisPoints => "rateBasisPoints",
			Self::Percent => "percent",
			Self::Count => "count",
		}
	}
}

/// One sourced number a report quotes.
#[derive(Clone, Debug)]
pub struct TaxFigure {
	pub id: &'static str,
	pub value: i64,
	pub unit: TaxFigureUnit,
	pub source: &'static str,
	pub grade: TaxEvidenceGrade,
	pub verified_on: NaiveDate,
}

/// A known gap or unconfirmed rule a report must surface.
#[derive(Clone, Debug)]
pub struct TaxRuleCaveat {
	pub id: &'static str,
	pub text: String,
	pub grade: TaxEvidenceGrade,
	pub recheck_by: NaiveDate,
	pub sections: BTreeSet<TaxSection>,
	pub keys: BTreeSet<&'static str>,
	pub announced: bool,
}

impl TaxRuleCaveat {
	pub fn touches(&self, sections: &BTreeSet<TaxSection>, keys: &BTreeSet<&str>) -> bool {
		self.sections.iter().any(|s| sections.contains(s))
			|| self.keys.iter().any(|k| keys.contains(k))
	}
}

/// The rule data for one tax year, with where it came from.
#[derive(Clone, Debug)]
pub struct TaxRuleSet {
	pub start_year: i32,
	pub revision: i32,
	pub verified_on: NaiveDate,
	pub sources: Vec<String>,
	pub caveats: Vec<TaxRuleCaveat>,
	pub figures: BTreeMap<String, TaxFigure>,
	/// Insertion order of [`Self::figures`], which the earlier map kept.
	pub figure_order: Vec<String>,
}

impl TaxRuleSet {
	pub fn new(
		start_year: i32,
		revision: i32,
		verified_on: NaiveDate,
		sources: Vec<String>,
	) -> Self {
		Self {
			start_year,
			revision,
			verified_on,
			sources,
			caveats: Vec::new(),
			figures: BTreeMap::new(),
			figure_order: Vec::new(),
		}
	}

	pub fn with_figures(mut self, figures: Vec<TaxFigure>) -> Self {
		for figure in figures {
			self.figure_order.push(figure.id.to_string());
			self.figures.insert(figure.id.to_string(), figure);
		}
		self
	}

	pub fn caveats_touching(&self, sections: &[TaxSection], keys: &[&str]) -> Vec<TaxRuleCaveat> {
		let sections: BTreeSet<TaxSection> = sections.iter().copied().collect();
		let keys: BTreeSet<&str> = keys.iter().copied().collect();
		self.caveats
			.iter()
			.filter(|c| c.touches(&sections, &keys))
			.cloned()
			.collect()
	}

	/// `gb-2026-r1`: the version a report and an export quote.
	pub fn version_for(&self, jurisdiction: TaxJurisdiction) -> String {
		format!(
			"{}-{}-r{}",
			jurisdiction.country_code().to_ascii_lowercase(),
			self.start_year,
			self.revision
		)
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TaxCategoryKind {
	Income,
	Expense,
	DisposalProceeds,
	DisposalCost,
	Relief,
	TaxPaid,
	SalesTaxCollected,
	SalesTaxPaid,
	OutOfScope,
}

impl TaxCategoryKind {
	pub const ALL: [TaxCategoryKind; 9] = [
		Self::Income,
		Self::Expense,
		Self::DisposalProceeds,
		Self::DisposalCost,
		Self::Relief,
		Self::TaxPaid,
		Self::SalesTaxCollected,
		Self::SalesTaxPaid,
		Self::OutOfScope,
	];

	pub fn name(self) -> &'static str {
		match self {
			Self::Income => "income",
			Self::Expense => "expense",
			Self::DisposalProceeds => "disposalProceeds",
			Self::DisposalCost => "disposalCost",
			Self::Relief => "relief",
			Self::TaxPaid => "taxPaid",
			Self::SalesTaxCollected => "salesTaxCollected",
			Self::SalesTaxPaid => "salesTaxPaid",
			Self::OutOfScope => "outOfScope",
		}
	}
}

/// A return box a transaction line can be coded to.
#[derive(Clone, Debug)]
pub struct TaxCategory {
	pub code: &'static str,
	pub label: &'static str,
	pub kind: TaxCategoryKind,
	pub entity_kinds: &'static [EntityKind],
	pub label_key: Option<&'static str>,
	pub report_reference: Option<&'static str>,
	pub description: Option<&'static str>,
}

impl TaxCategory {
	pub fn applies_to(&self, kind: EntityKind) -> bool {
		self.entity_kinds.contains(&kind)
	}
}

/// A pack's tax year: `[start, end)` as calendar days.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaxYear {
	pub jurisdiction: TaxJurisdiction,
	pub start_year: i32,
	pub start: NaiveDate,
	pub end: NaiveDate,
	pub label: String,
}

impl TaxYear {
	pub fn contains(&self, date: NaiveDate) -> bool {
		date >= self.start && date < self.end
	}
}

/// One coded amount fed to a pack. The amount is a magnitude; the category
/// gives it a sign.
#[derive(Clone, Debug)]
pub struct TaxEntry {
	pub date: NaiveDate,
	pub amount_minor: i64,
	pub category_code: String,
	pub business_use_percent: i64,
	pub sales_tax_minor: i64,
	pub source_id: Option<String>,
	pub note: Option<String>,
}

impl TaxEntry {
	pub fn new(date: NaiveDate, amount_minor: i64, category_code: impl Into<String>) -> Self {
		Self {
			date,
			amount_minor,
			category_code: category_code.into(),
			business_use_percent: 100,
			sales_tax_minor: 0,
			source_id: None,
			note: None,
		}
	}

	/// Net of sales tax, then the business share, truncated as the earlier
	/// engine did.
	pub fn allowable_minor(&self) -> i64 {
		((self.amount_minor - self.sales_tax_minor) * self.business_use_percent) / 100
	}
}

#[derive(Clone, Debug, Default)]
pub struct TaxReportLine {
	pub label: String,
	pub amount_minor: i64,
	pub code: Option<String>,
	pub report_reference: Option<String>,
	pub entry_count: i64,
	pub figure_id: Option<String>,
}

impl TaxReportLine {
	pub fn new(label: impl Into<String>, amount_minor: i64) -> Self {
		Self {
			label: label.into(),
			amount_minor,
			..Self::default()
		}
	}
}

#[derive(Clone, Debug)]
pub struct TaxBandSlice {
	pub label: String,
	pub base_minor: i64,
	pub rate_basis_points: i64,
	pub tax_minor: i64,
}

#[derive(Clone, Debug)]
pub struct TaxLiability {
	pub label: String,
	pub amount_minor: i64,
	pub bands: Vec<TaxBandSlice>,
}

impl TaxLiability {
	pub fn new(label: impl Into<String>, amount_minor: i64) -> Self {
		Self {
			label: label.into(),
			amount_minor,
			bands: Vec::new(),
		}
	}
}

/// A statutory relief the user's own figures touch. Wording is guidance.
#[derive(Clone, Debug)]
pub struct TaxOpportunity {
	pub id: String,
	pub title: String,
	pub explanation: String,
	pub estimated_saving_minor: Option<i64>,
	pub deadline: Option<NaiveDate>,
	pub source: String,
	pub rule_year: String,
	pub grade: TaxEvidenceGrade,
	pub announced: bool,
	pub signpost_only: bool,
	pub needs_evidence: bool,
	pub assumptions: Vec<String>,
}

impl TaxOpportunity {
	pub fn new(
		id: impl Into<String>,
		title: impl Into<String>,
		explanation: impl Into<String>,
		source: impl Into<String>,
		rule_year: impl Into<String>,
	) -> Self {
		Self {
			id: id.into(),
			title: title.into(),
			explanation: explanation.into(),
			estimated_saving_minor: None,
			deadline: None,
			source: source.into(),
			rule_year: rule_year.into(),
			grade: TaxEvidenceGrade::Primary,
			announced: false,
			signpost_only: false,
			needs_evidence: false,
			assumptions: Vec::new(),
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaxDeadlineKind {
	Filing,
	Payment,
	FilingAndPayment,
}

impl TaxDeadlineKind {
	pub fn name(self) -> &'static str {
		match self {
			Self::Filing => "filing",
			Self::Payment => "payment",
			Self::FilingAndPayment => "filingAndPayment",
		}
	}
}

#[derive(Clone, Debug)]
pub struct TaxDeadline {
	pub id: String,
	pub title: String,
	pub kind: TaxDeadlineKind,
	pub due_date: NaiveDate,
	pub period_start: NaiveDate,
	pub period_end: NaiveDate,
	pub period_label: String,
	pub source: String,
	pub citation: String,
	pub grade: TaxEvidenceGrade,
	pub depends_on_profile: bool,
	pub note: Option<String>,
	pub rolled_from: Option<NaiveDate>,
}

impl TaxDeadline {
	pub fn days_left(&self, today: NaiveDate) -> i64 {
		(self.due_date - today).num_days()
	}
}

/// What a pack computed for one tax year.
#[derive(Clone, Debug)]
pub struct TaxReport {
	pub year: TaxYear,
	pub entity_kind: EntityKind,
	pub lines: Vec<TaxReportLine>,
	pub liabilities: Vec<TaxLiability>,
	pub already_paid_minor: i64,
	pub assumptions: Vec<String>,
	pub sources: Vec<String>,
	pub rules_verified_on: NaiveDate,
	pub rules_version: String,
	pub maturity: TaxPackMaturity,
	pub coverage: BTreeMap<TaxSection, TaxSectionCoverage>,
	pub caveats: Vec<TaxRuleCaveat>,
	pub uncategorized_count: i64,
}

impl TaxReport {
	pub fn currency_code(&self) -> &'static str {
		self.year.jurisdiction.currency_code()
	}

	pub fn total_liability_minor(&self) -> i64 {
		self.liabilities.iter().map(|l| l.amount_minor).sum()
	}

	pub fn balance_due_minor(&self) -> i64 {
		self.total_liability_minor() - self.already_paid_minor
	}
}

/// `DateTime.utc(y, m, d)` with the earlier runtime's overflow rules: a month
/// or day out of range rolls into the next or previous month.
pub fn utc_date(year: i32, month: i32, day: i32) -> NaiveDate {
	let index = year * 12 + (month - 1);
	let y = index.div_euclid(12);
	let m = index.rem_euclid(12) + 1;
	let first = NaiveDate::from_ymd_opt(y, m as u32, 1).expect("valid month");
	first + chrono::Duration::days(i64::from(day - 1))
}

/// Short constructor for literal dates in rule tables.
pub fn ymd(year: i32, month: u32, day: u32) -> NaiveDate {
	NaiveDate::from_ymd_opt(year, month, day).expect("valid literal date")
}

/// The day's weekday as the earlier runtime numbered it, Monday 1 to Sunday 7.
pub fn weekday_number(date: NaiveDate) -> u32 {
	date.weekday().number_from_monday()
}

/// Build a caveat from rule-table literals.
pub fn caveat(
	id: &'static str,
	text: &str,
	grade: TaxEvidenceGrade,
	recheck_by: NaiveDate,
	sections: &[TaxSection],
	keys: &[&'static str],
	announced: bool,
) -> TaxRuleCaveat {
	TaxRuleCaveat {
		id,
		text: text.to_string(),
		grade,
		recheck_by,
		sections: sections.iter().copied().collect(),
		keys: keys.iter().copied().collect(),
		announced,
	}
}
