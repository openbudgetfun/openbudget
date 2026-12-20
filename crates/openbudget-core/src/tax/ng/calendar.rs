//! Nigerian filing and payment deadlines for one calendar year of
//! assessment. The Tax Administration Act has no weekend roll, so dates are
//! nominal.

use chrono::NaiveDate;

use crate::tax::model::EntityKind;
use crate::tax::model::TaxDeadline;
use crate::tax::model::TaxDeadlineKind;
use crate::tax::model::TaxDeadlineKind::Filing;
use crate::tax::model::TaxDeadlineKind::FilingAndPayment;
use crate::tax::model::TaxDeadlineKind::Payment;
use crate::tax::model::TaxEvidenceGrade;
use crate::tax::model::TaxEvidenceGrade::Inferred;
use crate::tax::model::TaxEvidenceGrade::Primary;
use crate::tax::model::TaxEvidenceGrade::Secondary;
use crate::tax::model::TaxYear;
use crate::tax::model::utc_date;
use crate::tax::model::ymd;
use crate::tax::pack::english_tax_month;
use crate::tax::pack::sort_tax_deadlines;
use crate::tax::profile::NgTaxProfile;

const NTAA: &str = "https://tat.gov.ng/Nigeria-Tax-Act-2025.pdf";
const PERSONAL_RETURN_NEWS: &str = "https://businessday.ng/news/article/personal-income-tax-march-31-deadline-puts-nigerias-new-tax-system-to-test/";
const PAYE_REMITTANCE: &str = "https://anoorehr.com/blog/state-paye-remittance-nigeria-2026";
const WHT_RATES: &str = "https://blog.taxspire.com/wht-rates-nigeria-2026/";
const STAFF_NOTE: &str = "Applies when the books employ staff.";

#[allow(clippy::too_many_arguments)]
fn deadline(
	period: &TaxYear,
	id: &str,
	title: &str,
	kind: TaxDeadlineKind,
	due_date: NaiveDate,
	source: &str,
	citation: &str,
	grade: TaxEvidenceGrade,
	note: &str,
	span: Option<(NaiveDate, NaiveDate, String)>,
	depends_on_profile: bool,
) -> TaxDeadline {
	let (period_start, period_end, period_label) =
		span.unwrap_or_else(|| (period.start, period.end, period.label.clone()));
	TaxDeadline {
		id: id.to_string(),
		title: title.to_string(),
		kind,
		due_date,
		period_start,
		period_end,
		period_label,
		source: source.to_string(),
		citation: citation.to_string(),
		grade,
		depends_on_profile,
		note: Some(note.to_string()),
		rolled_from: None,
	}
}

fn month_span(year: i32, month: i32) -> (NaiveDate, NaiveDate, String) {
	(
		utc_date(year, month, 1),
		utc_date(year, month + 1, 1),
		english_tax_month(year, month as u32),
	)
}

pub fn ng_deadlines(period: &TaxYear, profile: &NgTaxProfile) -> Vec<TaxDeadline> {
	let year = period.start_year;
	let next = year + 1;
	let kind = profile.common.entity_kind;
	let mut all = Vec::new();

	if kind != EntityKind::Company {
		let (citation, grade) = if year < 2026 {
			(
				"Reported 31 March deadline for 2025 income, filed with the State Internal Revenue Service",
				Secondary,
			)
		} else {
			(
				"NTAA s. 49(1); the gazette gives no date for 2026 income, so 31 March is the default",
				Inferred,
			)
		};
		all.push(deadline(
			period,
			"ng.pit.annual-return",
			"Personal income tax annual return and payment",
			FilingAndPayment,
			ymd(next, 3, 31),
			PERSONAL_RETURN_NEWS,
			citation,
			grade,
			"The State Internal Revenue Service of residence receives the return; the date for 2026 income is a default until it is published.",
			None,
			false,
		));
	} else {
		all.push(deadline(
			period,
			"ng.cit.annual-return",
			"Company income tax return and payment",
			FilingAndPayment,
			ymd(next, 6, 30),
			NTAA,
			"NTAA s. 11(5) and s. 49(1): six months after the accounting year ends, with the tax payable by then",
			Primary,
			"Assumes a 31 December accounting year, as the pack does.",
			None,
			false,
		));
	}

	if kind != EntityKind::Individual {
		all.push(deadline(
			period,
			"ng.paye.employer-return",
			"Employer annual PAYE return",
			Filing,
			ymd(next, 1, 31),
			NTAA,
			"NTAA s. 14(1): not later than 31 January for the previous year",
			Primary,
			STAFF_NOTE,
			None,
			false,
		));
		for month in 1..=12 {
			all.push(deadline(
				period,
				"ng.paye.monthly-remittance",
				"Monthly PAYE remittance",
				Payment,
				utc_date(year, month + 1, 10),
				PAYE_REMITTANCE,
				"Commonly the 10th of the next month to the State Internal Revenue Service, inherited from PITA practice",
				Secondary,
				&format!("{STAFF_NOTE} The date is configurable by state."),
				Some(month_span(year, month)),
				false,
			));
			all.push(deadline(
				period,
				"ng.wht.monthly-remittance",
				"Monthly withholding tax remittance",
				Payment,
				utc_date(year, month + 1, 21),
				WHT_RATES,
				"By the 21st of the month after the deduction",
				Secondary,
				"Applies when tax is deducted at source from payments made.",
				Some(month_span(year, month)),
				false,
			));
		}
	}

	if profile.common.sales_tax_registered {
		for month in 1..=12 {
			all.push(deadline(
				period,
				"ng.vat.monthly-return",
				"Monthly VAT return and payment",
				FilingAndPayment,
				utc_date(year, month + 1, 21),
				NTAA,
				"NTAA s. 22: on or before the 21st day of the following month, whether or not any activity occurred",
				Primary,
				"A small business outside VAT registration files none unless it opts in. An extension to file does not extend the time to pay.",
				Some(month_span(year, month)),
				true,
			));
		}
	}
	sort_tax_deadlines(all)
}
