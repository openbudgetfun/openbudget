//! US federal filing and payment deadlines for one calendar tax year.
//!
//! Dates roll forward over weekends and federal legal holidays (including DC
//! Emancipation Day), as IRC §7503 moves a due date that falls on one.

use std::collections::BTreeSet;

use chrono::Datelike;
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
use crate::tax::model::TaxYear;
use crate::tax::model::utc_date;
use crate::tax::model::weekday_number;
use crate::tax::model::ymd;
use crate::tax::pack::add_tax_days;
use crate::tax::pack::is_weekend;
use crate::tax::pack::last_day_of_tax_month;
use crate::tax::pack::roll_forward_tax_date;
use crate::tax::pack::sort_tax_deadlines;
use crate::tax::profile::UsTaxProfile;

const WHEN_TO_FILE: &str = "https://www.irs.gov/filing/individuals/when-to-file";
const ESTIMATED_TAXES: &str =
	"https://www.irs.gov/businesses/small-businesses-self-employed/estimated-taxes";
const PUB_505: &str = "https://www.irs.gov/publications/p505";
const FBAR: &str = "https://www.irs.gov/newsroom/how-to-report-foreign-bank-and-financial-accounts";
const PUB_54: &str = "https://www.irs.gov/publications/p54";
const PUB_15: &str = "https://www.irs.gov/publications/p15";
const FORM_940: &str = "https://www.irs.gov/instructions/i940";
const FORM_1120: &str = "https://www.irs.gov/instructions/i1120";

const MONDAY: u32 = 1;
const THURSDAY: u32 = 4;
const SATURDAY: u32 = 6;
const SUNDAY: u32 = 7;

fn nth_weekday(year: i32, month: i32, weekday: u32, n: i32) -> NaiveDate {
	let first = utc_date(year, month, 1);
	let offset = (weekday as i32 - weekday_number(first) as i32).rem_euclid(7);
	utc_date(year, month, 1 + offset + 7 * (n - 1))
}

fn last_weekday(year: i32, month: i32, weekday: u32) -> NaiveDate {
	let last = last_day_of_tax_month(year, month);
	let back = (weekday_number(last) as i32 - weekday as i32).rem_euclid(7);
	utc_date(year, month, last.day() as i32 - back)
}

fn observed(year: i32, month: i32, day: i32) -> NaiveDate {
	let date = utc_date(year, month, day);
	match weekday_number(date) {
		SATURDAY => add_tax_days(date, -1),
		SUNDAY => add_tax_days(date, 1),
		_ => date,
	}
}

/// Federal legal holidays that can move an IRS due date in `year`.
pub fn us_legal_holidays(year: i32) -> BTreeSet<NaiveDate> {
	[
		observed(year, 1, 1),
		// New Year's Day of the next year can be observed on 31 December.
		observed(year + 1, 1, 1),
		nth_weekday(year, 1, MONDAY, 3),
		nth_weekday(year, 2, MONDAY, 3),
		last_weekday(year, 5, MONDAY),
		observed(year, 6, 19),
		observed(year, 7, 4),
		nth_weekday(year, 9, MONDAY, 1),
		nth_weekday(year, 10, MONDAY, 2),
		observed(year, 11, 11),
		nth_weekday(year, 11, THURSDAY, 4),
		observed(year, 12, 25),
		// DC Emancipation Day moves the April return date.
		observed(year, 4, 16),
	]
	.into_iter()
	.collect()
}

pub fn us_is_rest_day(day: NaiveDate) -> bool {
	is_weekend(day) || us_legal_holidays(day.year()).contains(&day)
}

pub fn us_roll_forward(date: NaiveDate) -> NaiveDate {
	roll_forward_tax_date(date, us_is_rest_day)
}

/// A deadline before the holiday roll, with the period's own dates unless
/// overridden.
struct D {
	id: &'static str,
	title: String,
	kind: TaxDeadlineKind,
	nominal: NaiveDate,
	source: &'static str,
	citation: &'static str,
	grade: TaxEvidenceGrade,
	note: Option<&'static str>,
	depends_on_profile: bool,
	span: Option<(NaiveDate, NaiveDate, String)>,
}

impl D {
	fn new(
		id: &'static str,
		title: impl Into<String>,
		kind: TaxDeadlineKind,
		nominal: NaiveDate,
		source: &'static str,
		citation: &'static str,
	) -> Self {
		Self {
			id,
			title: title.into(),
			kind,
			nominal,
			source,
			citation,
			grade: Primary,
			note: None,
			depends_on_profile: false,
			span: None,
		}
	}

	fn note(mut self, note: &'static str) -> Self {
		self.note = Some(note);
		self
	}

	fn inferred(mut self) -> Self {
		self.grade = Inferred;
		self
	}

	fn profile_dependent(mut self) -> Self {
		self.depends_on_profile = true;
		self
	}

	fn span(mut self, start: NaiveDate, end: NaiveDate, label: String) -> Self {
		self.span = Some((start, end, label));
		self
	}

	fn build(self, period: &TaxYear) -> TaxDeadline {
		let due = us_roll_forward(self.nominal);
		let (start, end, label) = self
			.span
			.unwrap_or_else(|| (period.start, period.end, period.label.clone()));
		TaxDeadline {
			id: self.id.to_string(),
			title: self.title,
			kind: self.kind,
			due_date: due,
			period_start: start,
			period_end: end,
			period_label: label,
			source: self.source.to_string(),
			citation: self.citation.to_string(),
			grade: self.grade,
			depends_on_profile: self.depends_on_profile,
			note: self.note.map(str::to_string),
			rolled_from: (due != self.nominal).then_some(self.nominal),
		}
	}
}

const ESTIMATE_NOTE: &str = "Applies when the expected balance is $1,000 or more. The January payment is not needed when the return is filed by 31 January with the tax paid in full.";
const FBAR_NOTE: &str = "Applies when foreign accounts total over $10,000 at any time in the year.";
const EMPLOYER_NOTE: &str = "Applies when the books pay employees.";
const MISC_NOTE: &str = "Applies when a reportable payment other than compensation was made.";

pub fn us_deadlines(period: &TaxYear, profile: &UsTaxProfile) -> Vec<TaxDeadline> {
	let year = period.start_year;
	let next = year + 1;
	let kind = profile.common.entity_kind;
	let is_person = kind != EntityKind::Company;
	let employs = kind != EntityKind::Individual;
	let mut all: Vec<D> = Vec::new();

	if is_person {
		all.push(D::new(
			"us.1040.return",
			"Form 1040 return and payment",
			FilingAndPayment,
			ymd(next, 4, 15),
			WHEN_TO_FILE,
			"IRS when to file: 15 April",
		));
		all.push(
			D::new(
				"us.1040.extended-return",
				"Form 1040 return after an extension",
				Filing,
				ymd(next, 10, 15),
				WHEN_TO_FILE,
				"IRS Form 4868: six months, to 15 October",
			)
			.note("Applies after a Form 4868 extension; the tax is still due in April."),
		);
		let estimates = [
			(ymd(year, 4, 15), "First"),
			(ymd(year, 6, 15), "Second"),
			(ymd(year, 9, 15), "Third"),
			(ymd(next, 1, 15), "Fourth"),
		];
		for (nominal, ordinal) in estimates {
			all.push(
				D::new(
					"us.1040-es.estimated-payment",
					format!("{ordinal} estimated tax payment"),
					Payment,
					nominal,
					PUB_505,
					"IRS Publication 505: 15 April, 15 June, 15 September and 15 January",
				)
				.note(ESTIMATE_NOTE),
			);
		}
		all.push(
			D::new(
				"us.fbar.report",
				"Foreign bank account report (FBAR)",
				Filing,
				ymd(next, 4, 15),
				FBAR,
				"IRS FBAR: 15 April, filed with FinCEN, not the return",
			)
			.note(FBAR_NOTE),
		);
		all.push(
			D::new(
				"us.fbar.extended-report",
				"Foreign bank account report (FBAR) after the automatic extension",
				Filing,
				ymd(next, 10, 15),
				FBAR,
				"IRS FBAR: automatic extension to 15 October with no request",
			)
			.note(FBAR_NOTE),
		);
		if profile.foreign_earned_income_exclusion_minor > 0 {
			all.push(
				D::new(
					"us.1040.abroad-return",
					"Form 1040 return for a taxpayer abroad",
					Filing,
					ymd(next, 6, 15),
					PUB_54,
					"IRS Publication 54: automatic two-month extension to 15 June",
				)
				.profile_dependent()
				.note(
					"Applies to a taxpayer living abroad on 15 April; interest runs on tax unpaid after 15 April.",
				),
			);
			all.push(
				D::new(
					"us.1040.abroad-letter-extension",
					"Form 1040 return after a letter extension for a taxpayer abroad",
					Filing,
					ymd(next, 12, 15),
					PUB_54,
					"IRS Publication 54: extension to 15 December by letter request",
				)
				.profile_dependent()
				.note("Applies to a taxpayer abroad who asked for it by letter."),
			);
		}
	}

	if employs {
		let quarters = [
			(ymd(year, 4, 30), "First", ymd(year, 1, 1), ymd(year, 4, 1)),
			(ymd(year, 7, 31), "Second", ymd(year, 4, 1), ymd(year, 7, 1)),
			(
				ymd(year, 10, 31),
				"Third",
				ymd(year, 7, 1),
				ymd(year, 10, 1),
			),
			(
				ymd(next, 1, 31),
				"Fourth",
				ymd(year, 10, 1),
				ymd(next, 1, 1),
			),
		];
		for (nominal, ordinal, start, end) in quarters {
			let label = format!("{} quarter {year}", ordinal.to_lowercase());
			all.push(
				D::new(
					"us.941.quarterly-return",
					format!("{ordinal} quarter Form 941"),
					Filing,
					nominal,
					PUB_15,
					"IRS Publication 15: 30 April, 31 July, 31 October and 31 January",
				)
				.span(start, end, label.clone())
				.inferred()
				.note(EMPLOYER_NOTE),
			);
			all.push(
				D::new(
					"us.940.futa-deposit",
					format!("{ordinal} quarter federal unemployment tax deposit"),
					Payment,
					nominal,
					FORM_940,
					"IRS Form 940 instructions: deposit by the end of the month after the quarter when liability exceeds $500",
				)
				.span(start, end, label)
				.inferred()
				.note("Applies when the cumulative federal unemployment tax is over $500 at the end of the quarter."),
			);
		}
		all.push(
			D::new(
				"us.940.annual-return",
				"Form 940 annual federal unemployment return",
				Filing,
				ymd(next, 1, 31),
				FORM_940,
				"IRS Form 940 instructions: 31 January, or 10 February when every deposit was on time",
			)
			.inferred()
			.note(EMPLOYER_NOTE),
		);
		all.push(
			D::new(
				"us.w2.wage-statements",
				"Forms W-2 and W-3",
				Filing,
				ymd(next, 1, 31),
				PUB_15,
				"IRS Publication 15: 31 January",
			)
			.inferred()
			.note(EMPLOYER_NOTE),
		);
		all.push(
			D::new(
				"us.1099-nec.nonemployee-compensation",
				"Form 1099-NEC",
				Filing,
				ymd(next, 1, 31),
				PUB_15,
				"IRS information returns: 31 January, to the IRS and the payee",
			)
			.inferred()
			.note(
				"Applies when $2,000 or more was paid to a contractor in the year ($600 for 2025).",
			),
		);
		all.push(
			D::new(
				"us.1099-misc.payee-copy",
				"Form 1099-MISC copy to the payee",
				Filing,
				ymd(next, 1, 31),
				PUB_15,
				"IRS information returns: 31 January",
			)
			.inferred()
			.note(MISC_NOTE),
		);
		all.push(
			D::new(
				"us.1099-misc.irs-paper",
				"Form 1099-MISC paper return to the IRS",
				Filing,
				ymd(next, 2, 28),
				PUB_15,
				"IRS information returns: 28 February on paper",
			)
			.inferred()
			.note(MISC_NOTE),
		);
		all.push(
			D::new(
				"us.1099-misc.irs-electronic",
				"Form 1099-MISC electronic return to the IRS",
				Filing,
				ymd(next, 3, 31),
				PUB_15,
				"IRS information returns: 31 March electronically",
			)
			.inferred()
			.note(MISC_NOTE),
		);
	}

	if kind == EntityKind::Company {
		all.push(
			D::new(
				"us.1120.return",
				"Form 1120 return and payment",
				FilingAndPayment,
				ymd(next, 4, 15),
				FORM_1120,
				"IRS Form 1120 instructions: the 15th day of the fourth month",
			)
			.note("Assumes a calendar tax year."),
		);
		all.push(
			D::new(
				"us.1120.extended-return",
				"Form 1120 return after an extension",
				Filing,
				ymd(next, 10, 15),
				FORM_1120,
				"IRS Form 7004: six months, to 15 October",
			)
			.inferred()
			.note("Applies after a Form 7004 extension; the tax is still due in April."),
		);
		let estimates = [
			(ymd(year, 4, 15), "First"),
			(ymd(year, 6, 15), "Second"),
			(ymd(year, 9, 15), "Third"),
			(ymd(year, 12, 15), "Fourth"),
		];
		for (nominal, ordinal) in estimates {
			all.push(
				D::new(
					"us.1120.estimated-payment",
					format!("{ordinal} corporate estimated tax payment"),
					Payment,
					nominal,
					ESTIMATED_TAXES,
					"IRS estimated taxes: the 15th day of months 4, 6, 9 and 12",
				)
				.note("Applies when the expected tax is $500 or more."),
			);
		}
	}

	sort_tax_deadlines(all.into_iter().map(|d| d.build(period)).collect())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn holidays_follow_the_federal_calendar() {
		let h = us_legal_holidays(2026);
		assert!(h.contains(&ymd(2026, 1, 19)), "MLK day");
		assert!(h.contains(&ymd(2026, 5, 25)), "Memorial Day");
		assert!(h.contains(&ymd(2026, 11, 26)), "Thanksgiving");
		assert!(h.contains(&ymd(2026, 7, 3)), "4 July observed on Friday");
	}

	#[test]
	fn a_weekend_due_date_rolls_to_monday() {
		// 15 June 2025 is a Sunday.
		assert_eq!(us_roll_forward(ymd(2025, 6, 15)), ymd(2025, 6, 16));
		// 15 January 2027 is a Friday.
		assert_eq!(us_roll_forward(ymd(2027, 1, 15)), ymd(2027, 1, 15));
	}
}
