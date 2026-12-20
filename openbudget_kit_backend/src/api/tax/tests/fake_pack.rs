//! The earlier tests' fake GB pack: fixed deadlines and a report that only
//! counts what reached it, so linking and calendar rules can be pinned
//! without real tax arithmetic.

use chrono::Datelike;
use chrono::NaiveDate;
use openbudget_core::tax::model::EntityKind;
use openbudget_core::tax::model::TaxCategory;
use openbudget_core::tax::model::TaxCategoryKind;
use openbudget_core::tax::model::TaxDeadline;
use openbudget_core::tax::model::TaxDeadlineKind;
use openbudget_core::tax::model::TaxEvidenceGrade;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_core::tax::model::TaxLiability;
use openbudget_core::tax::model::TaxOpportunity;
use openbudget_core::tax::model::TaxPackManifest;
use openbudget_core::tax::model::TaxPackMaturity;
use openbudget_core::tax::model::TaxReport;
use openbudget_core::tax::model::TaxReportLine;
use openbudget_core::tax::model::TaxRuleSet;
use openbudget_core::tax::model::TaxSection;
use openbudget_core::tax::model::TaxSectionCoverage;
use openbudget_core::tax::model::TaxYear;
use openbudget_core::tax::pack::PackResult;
use openbudget_core::tax::pack::TaxInput;
use openbudget_core::tax::pack::TaxRulePack;
use openbudget_core::tax::pack::UnsupportedTaxYear;
use openbudget_core::tax::pack::require_tax_deadline_input;
use openbudget_core::tax::pack::sort_tax_deadlines;
use openbudget_core::tax::profile::TaxProfile;

use super::date;

const ALL_KINDS: &[EntityKind] = &[
	EntityKind::Individual,
	EntityKind::SoleTrader,
	EntityKind::Company,
];

const TURNOVER: TaxCategory = TaxCategory {
	code: "gb.test.turnover",
	label: "Turnover",
	kind: TaxCategoryKind::Income,
	entity_kinds: ALL_KINDS,
	label_key: None,
	report_reference: None,
	description: None,
};

const OFFICE_COSTS: TaxCategory = TaxCategory {
	code: "gb.test.office_costs",
	label: "Office costs",
	kind: TaxCategoryKind::Expense,
	entity_kinds: ALL_KINDS,
	label_key: None,
	report_reference: None,
	description: None,
};

const EMPLOYMENT: TaxCategory = TaxCategory {
	code: "gb.test.employment",
	label: "Employment",
	kind: TaxCategoryKind::Income,
	entity_kinds: &[EntityKind::Individual],
	label_key: None,
	report_reference: None,
	description: None,
};

const CATEGORIES: [TaxCategory; 3] = [TURNOVER, OFFICE_COSTS, EMPLOYMENT];

pub(in crate::api::tax) struct FakeTaxPack {
	pub years: Vec<i32>,
}

impl Default for FakeTaxPack {
	fn default() -> Self {
		Self {
			years: vec![2025, 2026],
		}
	}
}

impl FakeTaxPack {
	fn unsupported(&self, start_year: i32) -> UnsupportedTaxYear {
		UnsupportedTaxYear {
			jurisdiction: TaxJurisdiction::Gb,
			start_year,
		}
	}

	fn calendar_year(start_year: i32) -> TaxYear {
		TaxYear {
			jurisdiction: TaxJurisdiction::Gb,
			start_year,
			start: date(start_year, 1, 1),
			end: date(start_year + 1, 1, 1),
			label: start_year.to_string(),
		}
	}
}

impl TaxRulePack for FakeTaxPack {
	fn jurisdiction(&self) -> TaxJurisdiction {
		TaxJurisdiction::Gb
	}

	fn manifest(&self) -> TaxPackManifest {
		use TaxSectionCoverage::NotBuilt;
		use TaxSectionCoverage::Partial;
		TaxPackManifest::new(
			TaxPackMaturity::Preview,
			&[
				(TaxSection::PersonalReturn, Partial),
				(TaxSection::SelfEmployment, Partial),
				(TaxSection::CompanyReturn, Partial),
				(TaxSection::IndirectTax, NotBuilt),
				(TaxSection::CapitalGains, NotBuilt),
				(TaxSection::DigitalAssets, NotBuilt),
				(TaxSection::FilingCalendar, NotBuilt),
				(TaxSection::Payroll, NotBuilt),
			],
		)
	}

	fn supported_start_years(&self) -> Vec<i32> {
		self.years.clone()
	}

	fn tax_year_for(&self, on: NaiveDate) -> TaxYear {
		Self::calendar_year(on.year())
	}

	fn tax_year(&self, start_year: i32) -> PackResult<TaxYear> {
		if !self.years.contains(&start_year) {
			return Err(self.unsupported(start_year));
		}
		Ok(Self::calendar_year(start_year))
	}

	fn rule_set(&self, start_year: i32) -> PackResult<TaxRuleSet> {
		if !self.years.contains(&start_year) {
			return Err(self.unsupported(start_year));
		}
		Ok(TaxRuleSet::new(
			start_year,
			1,
			date(2026, 4, 6),
			vec!["https://example.test/fake-tax".into()],
		))
	}

	fn categories_for(&self, kind: EntityKind) -> Vec<TaxCategory> {
		CATEGORIES
			.iter()
			.filter(|c| c.applies_to(kind))
			.cloned()
			.collect()
	}

	fn category(&self, code: &str) -> Option<TaxCategory> {
		CATEGORIES.iter().find(|c| c.code == code).cloned()
	}

	fn map_universal_category(&self, universal_code: &str, kind: EntityKind) -> Option<String> {
		match universal_code {
			"universal.income.employment" if kind == EntityKind::Individual => {
				Some(EMPLOYMENT.code.into())
			}
			"universal.expense.office" => Some(OFFICE_COSTS.code.into()),
			_ => None,
		}
	}

	fn report(&self, input: &TaxInput) -> PackResult<TaxReport> {
		let rules = self.rule_set(input.year.start_year)?;
		let manifest = self.manifest();
		Ok(TaxReport {
			year: input.year.clone(),
			entity_kind: input.profile.entity_kind(),
			lines: vec![
				TaxReportLine::new("Entries", input.entries.len() as i64),
				TaxReportLine::new("Linked books", input.linked.len() as i64),
				TaxReportLine::new(
					"Linked entries",
					input.linked.iter().map(|l| l.entries.len() as i64).sum(),
				),
			],
			liabilities: vec![TaxLiability::new("Test tax", 0)],
			already_paid_minor: 0,
			assumptions: vec!["Test pack assumption.".into()],
			sources: vec!["https://example.test/fake-tax".into()],
			rules_verified_on: date(2026, 4, 6),
			rules_version: rules.version_for(TaxJurisdiction::Gb),
			maturity: manifest.maturity,
			coverage: manifest.sections.clone(),
			caveats: rules.caveats_touching(&[TaxSection::PersonalReturn], &[]),
			uncategorized_count: input
				.entries
				.iter()
				.filter(|e| self.category(&e.category_code).is_none())
				.count() as i64,
		})
	}

	fn opportunities(&self, input: &TaxInput, _report: &TaxReport) -> Vec<TaxOpportunity> {
		let mut opportunity = TaxOpportunity::new(
			"gb.test.opportunity",
			"Test opportunity",
			"A test-only opportunity.",
			"https://example.test/fake-tax/opportunity",
			input.year.label.clone(),
		);
		opportunity.estimated_saving_minor = Some(1234);
		opportunity.deadline = Some(input.year.end);
		opportunity.assumptions = vec!["A test-only assumption.".into()];
		vec![opportunity]
	}

	fn deadlines(&self, period: &TaxYear, profile: &TaxProfile) -> PackResult<Vec<TaxDeadline>> {
		require_tax_deadline_input(self, period, profile)?;
		let year = period.start_year;
		let deadline = |id: &str,
		                due: NaiveDate,
		                kind: TaxDeadlineKind,
		                depends_on_profile: bool| TaxDeadline {
			id: format!("gb.test.{id}"),
			title: format!("Test {id}"),
			kind,
			due_date: due,
			period_start: period.start,
			period_end: period.end,
			period_label: period.label.clone(),
			source: "https://example.test/fake-deadline".into(),
			citation: "Test rule".into(),
			grade: TaxEvidenceGrade::Primary,
			depends_on_profile,
			note: None,
			rolled_from: None,
		};
		Ok(sort_tax_deadlines(vec![
			deadline(
				"instalment",
				date(year, 6, 30),
				TaxDeadlineKind::Payment,
				false,
			),
			deadline(
				"return",
				date(year + 1, 1, 31),
				TaxDeadlineKind::Filing,
				true,
			),
			deadline(
				"amend",
				date(year + 2, 1, 31),
				TaxDeadlineKind::Filing,
				false,
			),
		]))
	}
}
