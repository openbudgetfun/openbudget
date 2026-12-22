//! The rule-pack contract and the arithmetic every pack shares.

use std::collections::BTreeMap;

use chrono::NaiveDate;

use super::model::EntityKind;
use super::model::TaxBandSlice;
use super::model::TaxCategory;
use super::model::TaxDeadline;
use super::model::TaxEntry;
use super::model::TaxJurisdiction;
use super::model::TaxOpportunity;
use super::model::TaxPackManifest;
use super::model::TaxReport;
use super::model::TaxRuleSet;
use super::model::TaxYear;
use super::model::utc_date;
use super::model::weekday_number;
use super::profile::ProfileResult;
use super::profile::TaxProfile;

/// What a pack reads: one entity's coded entries for one year, plus the
/// books linked to it (a sole trader's business under its owner).
#[derive(Clone, Debug)]
pub struct TaxInput {
	pub profile: TaxProfile,
	pub year: TaxYear,
	pub entries: Vec<TaxEntry>,
	pub linked: Vec<TaxInput>,
}

/// The year has no rule data: never fall back to another year's figures.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("No {} tax rates for the year starting {start_year}.", jurisdiction.country_code())]
pub struct UnsupportedTaxYear {
	pub jurisdiction: TaxJurisdiction,
	pub start_year: i32,
}

pub type PackResult<T> = Result<T, UnsupportedTaxYear>;

/// One jurisdiction's versioned tax rules.
pub trait TaxRulePack: Send + Sync {
	fn jurisdiction(&self) -> TaxJurisdiction;
	fn manifest(&self) -> TaxPackManifest;
	fn supported_start_years(&self) -> Vec<i32>;
	/// The tax year containing `date`, whether or not it has rule data.
	fn tax_year_for(&self, date: NaiveDate) -> TaxYear;
	fn tax_year(&self, start_year: i32) -> PackResult<TaxYear>;
	fn rule_set(&self, start_year: i32) -> PackResult<TaxRuleSet>;
	fn profile_from_json(
		&self,
		json: &serde_json::Map<String, serde_json::Value>,
	) -> ProfileResult<TaxProfile> {
		TaxProfile::from_json_for(self.jurisdiction(), json)
	}
	fn categories_for(&self, kind: EntityKind) -> Vec<TaxCategory>;
	fn category(&self, code: &str) -> Option<TaxCategory>;
	fn map_universal_category(&self, universal_code: &str, kind: EntityKind) -> Option<String>;
	fn report(&self, input: &TaxInput) -> PackResult<TaxReport>;
	fn opportunities(&self, input: &TaxInput, report: &TaxReport) -> Vec<TaxOpportunity>;
	fn deadlines(&self, period: &TaxYear, profile: &TaxProfile) -> PackResult<Vec<TaxDeadline>>;
}

/// The guard every pack's `deadlines` starts with.
pub fn require_tax_deadline_input(
	pack: &dyn TaxRulePack,
	period: &TaxYear,
	profile: &TaxProfile,
) -> PackResult<()> {
	assert_eq!(
		period.jurisdiction,
		pack.jurisdiction(),
		"period is not a {} tax year",
		pack.jurisdiction().country_code()
	);
	assert_eq!(
		profile.jurisdiction(),
		pack.jurisdiction(),
		"profile is not a {} tax profile",
		pack.jurisdiction().country_code()
	);
	if !pack.supported_start_years().contains(&period.start_year) {
		return Err(UnsupportedTaxYear {
			jurisdiction: pack.jurisdiction(),
			start_year: period.start_year,
		});
	}
	Ok(())
}

/// A progressive band; `None` ceiling means unbounded.
#[derive(Clone, Debug)]
pub struct TaxBand {
	pub label: &'static str,
	pub rate_basis_points: i64,
	pub ceiling_minor: Option<i64>,
}

impl TaxBand {
	pub const fn new(
		label: &'static str,
		rate_basis_points: i64,
		ceiling_minor: Option<i64>,
	) -> Self {
		Self {
			label,
			rate_basis_points,
			ceiling_minor,
		}
	}
}

/// Slice `base_minor` across `bands` starting at `start_minor` of band
/// space; each slice's tax truncates to the minor unit.
pub fn apply_tax_bands(base_minor: i64, bands: &[TaxBand], start_minor: i64) -> Vec<TaxBandSlice> {
	let mut slices = Vec::new();
	let mut remaining = base_minor;
	let mut position = start_minor;
	for band in bands {
		if remaining <= 0 {
			break;
		}
		if let Some(ceiling) = band.ceiling_minor
			&& position >= ceiling
		{
			continue;
		}
		let room = band
			.ceiling_minor
			.map_or(remaining, |ceiling| ceiling - position);
		let slice = room.min(remaining);
		if slice > 0 {
			slices.push(TaxBandSlice {
				label: band.label.to_string(),
				base_minor: slice,
				rate_basis_points: band.rate_basis_points,
				// Wide, so no amount a budget can hold overflows.
				tax_minor: (i128::from(slice) * i128::from(band.rate_basis_points) / 10_000)
					as i64,
			});
		}
		remaining -= slice;
		position += slice;
	}
	slices
}

pub fn sum_band_tax(slices: &[TaxBandSlice]) -> i64 {
	slices.iter().map(|s| s.tax_minor).sum()
}

/// Allowable totals per category code (or `amount_of` per entry).
pub fn totals_by_category<'a>(
	entries: impl IntoIterator<Item = &'a TaxEntry>,
	amount_of: Option<&dyn Fn(&TaxEntry) -> i64>,
) -> BTreeMap<String, i64> {
	let mut totals = BTreeMap::new();
	for entry in entries {
		let amount = amount_of.map_or_else(|| entry.allowable_minor(), |f| f(entry));
		*totals.entry(entry.category_code.clone()).or_insert(0) += amount;
	}
	totals
}

// Calendar helpers shared by every pack's deadline table.

pub fn last_day_of_tax_month(year: i32, month: i32) -> NaiveDate {
	utc_date(year, month + 1, 0)
}

/// Add months, clamping the day to the target month's last day.
pub fn add_tax_months(date: NaiveDate, months: i32) -> NaiveDate {
	use chrono::Datelike;
	let index = date.year() * 12 + (date.month() as i32 - 1) + months;
	let year = index.div_euclid(12);
	let month = index.rem_euclid(12) + 1;
	let last = last_day_of_tax_month(year, month).day();
	utc_date(year, month, date.day().min(last) as i32)
}

pub fn add_tax_days(date: NaiveDate, days: i64) -> NaiveDate {
	date + chrono::Duration::days(days)
}

pub fn roll_forward_tax_date(
	date: NaiveDate,
	is_rest_day: impl Fn(NaiveDate) -> bool,
) -> NaiveDate {
	let mut day = date;
	while is_rest_day(day) {
		day = add_tax_days(day, 1);
	}
	day
}

pub fn is_weekend(day: NaiveDate) -> bool {
	weekday_number(day) >= 6
}

const MONTH_NAMES: [&str; 12] = [
	"January",
	"February",
	"March",
	"April",
	"May",
	"June",
	"July",
	"August",
	"September",
	"October",
	"November",
	"December",
];

pub fn english_month_name(month: u32) -> &'static str {
	MONTH_NAMES[(month - 1) as usize]
}

/// `6 April 2026`.
pub fn english_tax_date(date: NaiveDate) -> String {
	use chrono::Datelike;
	format!(
		"{} {} {}",
		date.day(),
		english_month_name(date.month()),
		date.year()
	)
}

pub fn english_tax_month(year: i32, month: u32) -> String {
	format!("{} {year}", english_month_name(month))
}

/// By due date, then id, then period start.
pub fn sort_tax_deadlines(mut deadlines: Vec<TaxDeadline>) -> Vec<TaxDeadline> {
	deadlines.sort_by(|a, b| {
		a.due_date
			.cmp(&b.due_date)
			.then_with(|| a.id.cmp(&b.id))
			.then_with(|| a.period_start.cmp(&b.period_start))
	});
	deadlines
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::tax::model::ymd;

	#[test]
	fn bands_slice_from_a_start_position() {
		let bands = [
			TaxBand::new("Basic", 2000, Some(1_000)),
			TaxBand::new("Higher", 4000, None),
		];
		let slices = apply_tax_bands(1_500, &bands, 600);
		assert_eq!(slices.len(), 2);
		assert_eq!((slices[0].base_minor, slices[0].tax_minor), (400, 80));
		assert_eq!((slices[1].base_minor, slices[1].tax_minor), (1_100, 440));
	}

	#[test]
	fn months_clamp_to_the_last_day() {
		assert_eq!(add_tax_months(ymd(2026, 1, 31), 1), ymd(2026, 2, 28));
		assert_eq!(add_tax_months(ymd(2026, 11, 30), 3), ymd(2027, 2, 28));
		assert_eq!(add_tax_months(ymd(2026, 3, 31), -1), ymd(2026, 2, 28));
		assert_eq!(last_day_of_tax_month(2028, 2), ymd(2028, 2, 29));
	}

	#[test]
	fn weekend_dates_roll_forward() {
		assert_eq!(
			roll_forward_tax_date(ymd(2027, 7, 31), is_weekend),
			ymd(2027, 8, 2)
		);
		assert_eq!(english_tax_date(ymd(2026, 4, 6)), "6 April 2026");
	}
}
