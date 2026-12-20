//! UK filing and payment deadlines for one tax year.

use chrono::Datelike;
use chrono::NaiveDate;

use super::corporation_tax::gb_accounting_period_for;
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
use crate::tax::model::ymd;
use crate::tax::pack::add_tax_days;
use crate::tax::pack::add_tax_months;
use crate::tax::pack::english_tax_date;
use crate::tax::pack::english_tax_month;
use crate::tax::pack::last_day_of_tax_month;
use crate::tax::pack::sort_tax_deadlines;
use crate::tax::profile::GbTaxProfile;

const SA_DEADLINES: &str = "https://www.gov.uk/self-assessment-tax-returns/deadlines";
const PAYMENTS_ON_ACCOUNT: &str =
	"https://www.gov.uk/understand-self-assessment-bill/payments-on-account";
const MTD_QUARTERLY: &str =
	"https://www.gov.uk/guidance/use-making-tax-digital-for-income-tax/send-quarterly-updates";
const CT_OBLIGATIONS: &str = "https://www.gov.uk/guidance/company-tax-return-obligations";
const COMPANIES_HOUSE_ACCOUNTS: &str =
	"https://www.gov.uk/annual-accounts/penalties-for-late-filing";
const SEND_VAT_RETURN: &str = "https://www.gov.uk/submit-vat-return";
const PAYROLL_REPORTING: &str =
	"https://www.gov.uk/guidance/what-payroll-information-to-report-to-hmrc";
const P60: &str = "https://www.gov.uk/paye-forms-p45-p60-p11d/p60";
const BENEFITS_DEADLINES: &str =
	"https://www.gov.uk/employer-reporting-expenses-benefits/deadlines";
const CWG2: &str = "https://www.gov.uk/government/publications/cwg2-further-guide-to-paye-and-national-insurance-contributions/2026-to-2027-employer-further-guide-to-paye-and-national-insurance-contributions";

fn mtd_threshold(year: i32) -> Option<&'static str> {
	match year {
		2026 => Some("£50,000"),
		2027 => Some("£30,000"),
		2028 => Some("£20,000"),
		_ => None,
	}
}

pub fn gb_deadlines(period: &TaxYear, profile: &GbTaxProfile) -> Vec<TaxDeadline> {
	let mut all = match profile.common.entity_kind {
		EntityKind::Individual | EntityKind::SoleTrader => self_assessment(period),
		EntityKind::Company => company(period, profile),
	};
	if profile.common.sales_tax_registered {
		all.extend(vat(period));
	}
	sort_tax_deadlines(all)
}

/// A deadline with the period's own dates unless overridden.
struct D<'a> {
	period: &'a TaxYear,
	id: &'static str,
	title: String,
	kind: TaxDeadlineKind,
	due: NaiveDate,
	source: &'static str,
	citation: &'static str,
	grade: TaxEvidenceGrade,
	period_start: Option<NaiveDate>,
	period_end: Option<NaiveDate>,
	period_label: Option<String>,
	depends_on_profile: bool,
	note: Option<String>,
}

impl<'a> D<'a> {
	fn new(
		period: &'a TaxYear,
		id: &'static str,
		title: impl Into<String>,
		kind: TaxDeadlineKind,
		due: NaiveDate,
		source: &'static str,
		citation: &'static str,
		grade: TaxEvidenceGrade,
	) -> Self {
		Self {
			period,
			id,
			title: title.into(),
			kind,
			due,
			source,
			citation,
			grade,
			period_start: None,
			period_end: None,
			period_label: None,
			depends_on_profile: false,
			note: None,
		}
	}

	fn note(mut self, note: impl Into<String>) -> Self {
		self.note = Some(note.into());
		self
	}

	fn span(mut self, start: NaiveDate, end: NaiveDate, label: String) -> Self {
		self.period_start = Some(start);
		self.period_end = Some(end);
		self.period_label = Some(label);
		self
	}

	fn profile_dependent(mut self) -> Self {
		self.depends_on_profile = true;
		self
	}

	fn build(self) -> TaxDeadline {
		TaxDeadline {
			id: self.id.to_string(),
			title: self.title,
			kind: self.kind,
			due_date: self.due,
			period_start: self.period_start.unwrap_or(self.period.start),
			period_end: self.period_end.unwrap_or(self.period.end),
			period_label: self
				.period_label
				.unwrap_or_else(|| self.period.label.clone()),
			source: self.source.to_string(),
			citation: self.citation.to_string(),
			grade: self.grade,
			depends_on_profile: self.depends_on_profile,
			note: self.note,
			rolled_from: None,
		}
	}
}

const POA_NOTE: &str = "Each instalment is half of the previous year’s Income Tax and Class 4 bill. None falls due when that bill was under £1,000 or more than 80% was collected at source.";

fn self_assessment(period: &TaxYear) -> Vec<TaxDeadline> {
	let year = period.start_year;
	let next = year + 1;
	let sa = "GOV.UK Self Assessment deadlines";
	let mut out = vec![
		D::new(period, "gb.sa.notify", "Self Assessment registration notice", Filing, ymd(next, 10, 5), SA_DEADLINES, sa, Primary)
			.note("Applies to a first Self Assessment return; HMRC sets a later date when registration comes after this one.")
			.build(),
		D::new(period, "gb.sa.paper-return", "Self Assessment paper return", Filing, ymd(next, 10, 31), SA_DEADLINES, sa, Primary)
			.note("Applies to a return sent on paper rather than online.")
			.build(),
		D::new(
			period,
			"gb.sa.coding-out",
			"Self Assessment online return for tax-code collection",
			Filing,
			ymd(next, 12, 30),
			SA_DEADLINES,
			sa,
			Primary,
		)
		.note("Filing online by this day lets a balance under £3,000 be collected through the tax code.")
		.build(),
		D::new(
			period,
			"gb.sa.online-return",
			"Self Assessment online return",
			Filing,
			ymd(year + 2, 1, 31),
			SA_DEADLINES,
			"GOV.UK Self Assessment deadlines, 11:59pm",
			Primary,
		)
		.build(),
		D::new(period, "gb.sa.balancing-payment", "Self Assessment balancing payment", Payment, ymd(year + 2, 1, 31), SA_DEADLINES, sa, Primary)
			.build(),
		D::new(
			period,
			"gb.sa.class2-voluntary",
			"Voluntary Class 2 National Insurance payment",
			Payment,
			ymd(year + 2, 1, 31),
			SA_DEADLINES,
			sa,
			Primary,
		)
		.note("Applies only when profits are under the Small Profits Threshold and voluntary contributions are being paid.")
		.build(),
		D::new(
			period,
			"gb.sa.payment-on-account-1",
			"First payment on account",
			Payment,
			ymd(next, 1, 31),
			PAYMENTS_ON_ACCOUNT,
			"GOV.UK payments on account",
			Primary,
		)
		.note(POA_NOTE)
		.build(),
		D::new(
			period,
			"gb.sa.payment-on-account-2",
			"Second payment on account",
			Payment,
			ymd(next, 7, 31),
			PAYMENTS_ON_ACCOUNT,
			"GOV.UK payments on account",
			Primary,
		)
		.note(POA_NOTE)
		.build(),
		D::new(
			period,
			"gb.sa.amend",
			"Last day to amend the Self Assessment return",
			Filing,
			ymd(year + 3, 1, 31),
			SA_DEADLINES,
			"GOV.UK Self Assessment deadlines: 12 months after the filing deadline",
			Primary,
		)
		.build(),
	];
	if let Some(threshold) = mtd_threshold(year) {
		out.extend(mtd_updates(period, threshold));
	}
	out
}

fn mtd_updates(period: &TaxYear, threshold: &str) -> Vec<TaxDeadline> {
	let year = period.start_year;
	let next = year + 1;
	let note = format!(
		"Applies when qualifying income is over {threshold}. A prepare-only app cannot send the update; MTD-compatible software does."
	);
	let quarters = [
		(ymd(year, 4, 6), ymd(year, 7, 6), ymd(year, 8, 7)),
		(ymd(year, 7, 6), ymd(year, 10, 6), ymd(year, 11, 7)),
		(ymd(year, 10, 6), ymd(next, 1, 6), ymd(next, 2, 7)),
		(ymd(next, 1, 6), ymd(next, 4, 6), ymd(next, 5, 7)),
	];
	let mut out: Vec<TaxDeadline> = quarters
		.iter()
		.enumerate()
		.map(|(index, (start, end, due))| {
			D::new(
				period,
				"gb.mtd.quarterly-update",
				format!("Making Tax Digital quarterly update {}", index + 1),
				Filing,
				*due,
				MTD_QUARTERLY,
				"GOV.UK send quarterly updates: one month and 7 days after the period end",
				Primary,
			)
			.span(
				*start,
				*end,
				format!(
					"{} to {}",
					english_tax_date(*start),
					english_tax_date(add_tax_days(*end, -1))
				),
			)
			.note(note.clone())
			.build()
		})
		.collect();
	out.push(
		D::new(
			period,
			"gb.mtd.final-declaration",
			"Making Tax Digital final declaration",
			Filing,
			ymd(year + 2, 1, 31),
			MTD_QUARTERLY,
			"GOV.UK use Making Tax Digital for Income Tax: final declaration",
			Primary,
		)
		.note(note)
		.build(),
	);
	out
}

fn company(period: &TaxYear, profile: &GbTaxProfile) -> Vec<TaxDeadline> {
	let ap = gb_accounting_period_for(
		period,
		profile.accounting_period_end_month,
		profile.accounting_period_end_day,
	);
	let ap_label = format!("year to {}", english_tax_date(ap.end));
	let ap_end_exclusive = add_tax_days(ap.end, 1);
	let payment_due = add_tax_months(ap_end_exclusive, 9);
	let return_due = add_tax_days(add_tax_months(ap_end_exclusive, 12), -1);
	let nine_after = add_tax_months(ap.end, 9);
	let accounts_due =
		if ap.end.day() == last_day_of_tax_month(ap.end.year(), ap.end.month() as i32).day() {
			last_day_of_tax_month(nine_after.year(), nine_after.month() as i32)
		} else {
			nine_after
		};
	let co = |id, title: &str, kind, due, source, citation, grade| {
		D::new(period, id, title, kind, due, source, citation, grade)
			.span(ap.start, ap_end_exclusive, ap_label.clone())
			.profile_dependent()
	};
	let mut out = vec![
		co(
			"gb.ct.payment",
			"Corporation Tax payment",
			Payment,
			payment_due,
			CT_OBLIGATIONS,
			"GOV.UK company tax return obligations: 9 months and 1 day after the accounting period ends",
			Primary,
		)
		.build(),
		co(
			"gb.ct.return",
			"Company Tax Return (CT600)",
			Filing,
			return_due,
			CT_OBLIGATIONS,
			"GOV.UK company tax return obligations: 12 months after the accounting period ends",
			Primary,
		)
		.build(),
		co(
			"gb.ct.s455",
			"Tax on loans to participators (section 455)",
			Payment,
			payment_due,
			"https://www.gov.uk/hmrc-internal-manuals/company-taxation-manual/ctm61610",
			"CTM61610: 9 months and 1 day after the accounting period ends",
			Primary,
		)
		.note("Applies when a participator owes the company money at the end of the period and has not repaid it within nine months.")
		.build(),
		co(
			"gb.co.accounts",
			"Annual accounts at Companies House",
			Filing,
			accounts_due,
			COMPANIES_HOUSE_ACCOUNTS,
			"Companies House: 9 months after the accounting reference date",
			Inferred,
		)
		.note("Assumes the accounting reference date is the period end; first accounts have a longer limit.")
		.build(),
	];
	out.extend(payroll(period));
	out
}

const EMPLOYER_NOTE: &str = "Applies when the company pays staff or directors through payroll.";

fn payroll(period: &TaxYear) -> Vec<TaxDeadline> {
	let year = period.start_year;
	let next = year + 1;
	let mut monthly = Vec::new();
	for offset in 0..12 {
		let month_start = utc_date(year, 4 + offset, 6);
		let month_end = utc_date(year, 5 + offset, 6);
		let label_end = add_tax_days(month_end, -1);
		let label = format!(
			"{} {} to {} {}",
			month_start.day(),
			english_tax_month(month_start.year(), month_start.month()),
			label_end.day(),
			english_tax_month(label_end.year(), label_end.month())
		);
		monthly.push(
			D::new(
				period,
				"gb.paye.eps",
				"Employer Payment Summary (EPS)",
				Filing,
				ymd(label_end.year(), label_end.month(), 19),
				PAYROLL_REPORTING,
				"GOV.UK payroll information to report: by the 19th after the tax month",
				Primary,
			)
			.span(month_start, month_end, label)
			.note(
				"Sent instead of a Full Payment Submission when no employee is paid in a whole tax month.",
			)
			.build(),
		);
		let pension_month = utc_date(year, 4 + offset, 1);
		monthly.push(
			D::new(
				period,
				"gb.paye.pension-contributions",
				"Workplace pension contributions to the scheme",
				Payment,
				utc_date(pension_month.year(), pension_month.month() as i32 + 1, 22),
				CWG2,
				"CWG2 2026 to 2027: the 22nd of the following month when paid electronically, the 19th by cheque",
				Primary,
			)
			.span(
				pension_month,
				utc_date(pension_month.year(), pension_month.month() as i32 + 1, 1),
				english_tax_month(pension_month.year(), pension_month.month()),
			)
			.note("Applies when pension deductions are taken from pay.")
			.build(),
		);
	}
	let mut out = vec![
		D::new(
			period,
			"gb.paye.p60",
			"P60 for each employee",
			Filing,
			ymd(next, 5, 31),
			P60,
			"GOV.UK P60: by 31 May for employees working on 5 April",
			Primary,
		)
		.note(EMPLOYER_NOTE)
		.build(),
		D::new(
			period,
			"gb.paye.p11d",
			"P11D and P11D(b) benefits returns",
			Filing,
			ymd(next, 7, 6),
			BENEFITS_DEADLINES,
			"GOV.UK employer reporting of expenses and benefits: 6 July",
			Primary,
		)
		.note("Applies when the company provides taxable benefits.")
		.build(),
		D::new(
			period,
			"gb.paye.class-1a",
			"Class 1A National Insurance on benefits",
			Payment,
			ymd(next, 7, 22),
			BENEFITS_DEADLINES,
			"GOV.UK employer reporting of expenses and benefits: 22 July when paid electronically, 19 July by cheque",
			Primary,
		)
		.note("Applies when the company provides taxable benefits.")
		.build(),
	];
	out.extend(monthly);
	out
}

fn vat(period: &TaxYear) -> Vec<TaxDeadline> {
	let year = period.start_year;
	let next = year + 1;
	[ymd(year, 6, 30), ymd(year, 9, 30), ymd(year, 12, 31), ymd(next, 3, 31)]
		.into_iter()
		.map(|end| {
			let next_month = add_tax_months(ymd(end.year(), end.month(), 1), 1);
			let due = add_tax_days(last_day_of_tax_month(next_month.year(), next_month.month() as i32), 7);
			let start = utc_date(end.year(), end.month() as i32 - 2, 1);
			D::new(
				period,
				"gb.vat.return",
				"VAT return and payment",
				FilingAndPayment,
				due,
				SEND_VAT_RETURN,
				"GOV.UK send a VAT return: one calendar month and 7 days after the period end; weekends do not extend it",
				Primary,
			)
			.span(start, add_tax_days(end, 1), format!("{} to {}", english_tax_date(start), english_tax_date(end)))
			.profile_dependent()
			.note("Assumes VAT periods end in March, June, September and December; HMRC’s stagger for the registration may differ.")
			.build()
		})
		.collect()
}
