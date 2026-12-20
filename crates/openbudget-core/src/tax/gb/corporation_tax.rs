//! Corporation Tax for one accounting period, split by financial year.

use chrono::Datelike;
use chrono::NaiveDate;

use super::rates::GbTaxYearRates;
use super::rates::gb_rates;
use crate::tax::model::TaxYear;
use crate::tax::model::utc_date;
use crate::tax::model::ymd;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GbAccountingPeriod {
	pub start: NaiveDate,
	pub end: NaiveDate,
}

impl GbAccountingPeriod {
	pub fn days(&self) -> i64 {
		(self.end - self.start).num_days() + 1
	}
}

/// The 12-month period ending on the profile's year-end day inside, or just
/// after, the tax year's start.
pub fn gb_accounting_period_for(
	tax_year: &TaxYear,
	end_month: u32,
	end_day: u32,
) -> GbAccountingPeriod {
	let mut day = end_day as i32;
	let probe = utc_date(tax_year.start_year, end_month as i32, day);
	if probe.month() != end_month || probe.day() != end_day {
		day -= 1; // 29 February with no leap day: 28 February.
	}
	let earlier = utc_date(tax_year.start_year, end_month as i32, day);
	let end = if earlier >= tax_year.start {
		earlier
	} else {
		utc_date(tax_year.start_year + 1, end_month as i32, day)
	};
	let start =
		utc_date(end.year() - 1, end.month() as i32, end.day() as i32) + chrono::Duration::days(1);
	GbAccountingPeriod { start, end }
}

pub fn gb_accounting_period_months(ap: &GbAccountingPeriod) -> i32 {
	(ap.end.year() - ap.start.year()) * 12 + ap.end.month() as i32 - ap.start.month() as i32 + 1
}

/// Financial years outside the table use the nearest row: rates and limits
/// are unchanged from FY2023 to FY2026.
pub fn gb_rates_for_financial_year(fy_start_year: i32) -> GbTaxYearRates {
	gb_rates(fy_start_year.clamp(2025, 2026)).expect("clamped year has rates")
}

#[derive(Clone, Copy, Debug)]
pub struct GbCorporationTaxPart {
	pub financial_year_start_year: i32,
	pub days: i64,
	pub financial_year_days: i64,
	pub profit_minor: i64,
	pub gross_tax_minor: i64,
	pub marginal_relief_minor: i64,
	pub tax_minor: i64,
	pub lower_limit_minor: i64,
	pub upper_limit_minor: i64,
}

#[derive(Clone, Debug, Default)]
pub struct GbCorporationTaxAssessment {
	pub parts: Vec<GbCorporationTaxPart>,
	pub gross_tax_minor: i64,
	pub marginal_relief_minor: i64,
	pub tax_minor: i64,
}

pub fn compute_gb_corporation_tax(
	ap: &GbAccountingPeriod,
	chargeable_profits_minor: i64,
	associated_companies: i64,
) -> GbCorporationTaxAssessment {
	if chargeable_profits_minor <= 0 {
		return GbCorporationTaxAssessment::default();
	}
	let total_days = ap.days();
	let mut out = GbCorporationTaxAssessment::default();
	let mut profits_left = chargeable_profits_minor;
	let mut cursor = ap.start;
	while cursor <= ap.end {
		let fy_start_year = if cursor >= ymd(cursor.year(), 4, 1) {
			cursor.year()
		} else {
			cursor.year() - 1
		};
		let fy_end = ymd(fy_start_year + 1, 3, 31);
		let fy_days = (fy_end - ymd(fy_start_year, 4, 1)).num_days() + 1;
		let part_end = fy_end.min(ap.end);
		let part_days = (part_end - cursor).num_days() + 1;
		let is_last = part_end == ap.end;
		let part_profit = if is_last {
			profits_left
		} else {
			chargeable_profits_minor * part_days / total_days
		};
		profits_left -= part_profit;
		let rates = gb_rates_for_financial_year(fy_start_year);
		let divisor = 1 + associated_companies;
		let lower = rates.corporation_tax_lower_limit_minor * part_days / fy_days / divisor;
		let upper = rates.corporation_tax_upper_limit_minor * part_days / fy_days / divisor;
		let profit = (part_profit / 100) * 100;
		let (gross, relief, tax) = if profit <= 0 {
			(0, 0, 0)
		} else if profit <= lower {
			let tax = profit * rates.corporation_tax_small_profits_rate_basis_points / 10_000;
			(tax, 0, tax)
		} else {
			let gross = profit * rates.corporation_tax_main_rate_basis_points / 10_000;
			if profit >= upper {
				(gross, 0, gross)
			} else {
				let relief =
					(upper - profit) * rates.corporation_tax_marginal_relief_basis_points / 10_000;
				(gross, relief, gross - relief)
			}
		};
		out.parts.push(GbCorporationTaxPart {
			financial_year_start_year: fy_start_year,
			days: part_days,
			financial_year_days: fy_days,
			profit_minor: part_profit,
			gross_tax_minor: gross,
			marginal_relief_minor: relief,
			tax_minor: tax,
			lower_limit_minor: lower,
			upper_limit_minor: upper,
		});
		out.gross_tax_minor += gross;
		out.marginal_relief_minor += relief;
		out.tax_minor += tax;
		cursor = part_end + chrono::Duration::days(1);
	}
	out
}
