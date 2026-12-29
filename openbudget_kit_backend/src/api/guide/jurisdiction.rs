//! What the Money guide knows about a country before it reads any figure:
//! whether a tax rule pack serves it, the pack's maturity and coverage, its
//! regulatory perimeter, its tax year, and, for a country without a pack,
//! the published indirect-tax rates and tax authority.
//!
//! Ported from the earlier shared core (`guidance_perimeter`, the four
//! pack manifests, `TaxSummaryService.currentPeriodFor` and the country
//! data). The country data lives in `data/countries.json`, reduced to the
//! fields the guide reads; each rate keeps the grade of the source it came
//! from.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use chrono::DateTime;
use chrono::Datelike;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Utc;
use serde::Deserialize;

use crate::api::codec::ApiError;

/// A country served by a tax rule pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Jurisdiction {
	Gb,
	Us,
	De,
	Ng,
}

impl Jurisdiction {
	/// The pack for `country_code`, case-insensitive, or `None`.
	#[must_use]
	pub fn from_country_code(country_code: &str) -> Option<Self> {
		match country_code.to_ascii_uppercase().as_str() {
			"GB" => Some(Self::Gb),
			"US" => Some(Self::Us),
			"DE" => Some(Self::De),
			"NG" => Some(Self::Ng),
			_ => None,
		}
	}

	#[must_use]
	pub fn country_code(self) -> &'static str {
		match self {
			Self::Gb => "GB",
			Self::Us => "US",
			Self::De => "DE",
			Self::Ng => "NG",
		}
	}

	/// Tax years whose rates the pack knows, by start year.
	#[must_use]
	pub fn supported_start_years(self) -> &'static [i32] {
		&[2025, 2026]
	}

	/// Every pack is a preview: none has been reviewed yet.
	#[must_use]
	pub fn maturity(self) -> &'static str {
		"preview"
	}

	/// The pack's coverage of `section`.
	#[must_use]
	pub fn coverage(self, section: TaxSection) -> Coverage {
		use Coverage::Full;
		use Coverage::NotApplicable;
		use Coverage::NotBuilt;
		use Coverage::Partial;
		use TaxSection::*;
		match (self, section) {
			(_, DigitalAssets | Payroll) => NotBuilt,
			(Self::Gb | Self::De, PersonalReturn | SelfEmployment) => Full,
			(Self::Us, SelfEmployment) => Full,
			(Self::Us, IndirectTax) => NotApplicable,
			(Self::Ng, CapitalGains) => NotBuilt,
			_ => Partial,
		}
	}

	/// The version recorded on reports and proposals: `gb-2026-r1`.
	#[must_use]
	pub fn rules_version(self, start_year: i32) -> Option<String> {
		self.supported_start_years()
			.contains(&start_year)
			.then(|| format!("{}-{start_year}-r1", self.country_code().to_lowercase()))
	}

	/// The tax year starting in `start_year`.
	///
	/// # Errors
	///
	/// `TaxRulesUnavailableException` for a year the GB or DE pack does not
	/// know; the US and NG packs build any calendar year, as they did.
	pub fn tax_year(self, start_year: i32) -> Result<TaxYear, ApiError> {
		let checked = matches!(self, Self::Gb | Self::De);
		if checked && !self.supported_start_years().contains(&start_year) {
			return Err(rules_unavailable(format!(
				"No {} tax rates for the year starting {start_year}.",
				self.country_code()
			)));
		}
		Ok(match self {
			Self::Gb => TaxYear {
				start_year,
				start: civil_date(start_year, 4, 6),
				end: civil_date(start_year + 1, 4, 6),
				label: format!("{start_year}/{:02}", (start_year + 1) % 100),
			},
			_ => TaxYear {
				start_year,
				start: civil_date(start_year, 1, 1),
				end: civil_date(start_year + 1, 1, 1),
				label: start_year.to_string(),
			},
		})
	}

	/// The tax year `date` falls in.
	///
	/// # Errors
	///
	/// As [`Self::tax_year`].
	pub fn tax_year_for(self, date: NaiveDate) -> Result<TaxYear, ApiError> {
		match self {
			Self::Gb => {
				let starts_this_year = date >= civil_date(date.year(), 4, 6);
				self.tax_year(if starts_this_year {
					date.year()
				} else {
					date.year() - 1
				})
			}
			_ => self.tax_year(date.year()),
		}
	}

	/// The currency symbol figures are written with.
	#[must_use]
	pub fn currency_symbol(self) -> &'static str {
		match self {
			Self::Gb => "£",
			Self::Us => "$",
			Self::De => "€",
			Self::Ng => "₦",
		}
	}

	#[must_use]
	pub fn perimeter(self) -> &'static Perimeter {
		match self {
			Self::Gb => &GB_PERIMETER,
			Self::Us => &US_PERIMETER,
			Self::De => &DE_PERIMETER,
			Self::Ng => &NG_PERIMETER,
		}
	}

	/// The named figures knowledge cards may quote for `start_year`.
	///
	/// Only GB has any: no shipped card quotes a US, DE or NG figure.
	#[must_use]
	pub fn figures(self, start_year: i32) -> Option<&'static [Figure]> {
		match (self, start_year) {
			(Self::Gb, 2025) => Some(&GB_FIGURES_2025),
			(Self::Gb, 2026) => Some(&GB_FIGURES_2026),
			(_, year) if self.supported_start_years().contains(&year) => Some(&[]),
			_ => None,
		}
	}
}

/// `TaxRulesUnavailableException`: no rules for the requested year.
#[must_use]
pub fn rules_unavailable(message: String) -> ApiError {
	ApiError {
		status: axum::http::StatusCode::BAD_REQUEST,
		code: "TaxRulesUnavailableException",
		message,
		reason: None,
		..ApiError::validation(String::new())
	}
}

/// A section of a country's tax system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
	pub const ALL: [Self; 8] = [
		Self::PersonalReturn,
		Self::SelfEmployment,
		Self::CompanyReturn,
		Self::IndirectTax,
		Self::CapitalGains,
		Self::DigitalAssets,
		Self::FilingCalendar,
		Self::Payroll,
	];

	#[must_use]
	pub fn label(self) -> &'static str {
		match self {
			Self::PersonalReturn => "personal income tax",
			Self::SelfEmployment => "self-employment",
			Self::CompanyReturn => "company tax",
			Self::IndirectTax => "VAT or sales tax",
			Self::CapitalGains => "capital gains",
			Self::DigitalAssets => "digital assets",
			Self::FilingCalendar => "filing calendar",
			Self::Payroll => "payroll",
		}
	}
}

/// How much of a section a pack computes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
	Full,
	Partial,
	SignpostOnly,
	NotBuilt,
	NotApplicable,
}

/// A jurisdiction's tax year: the half-open range `[start, end)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaxYear {
	pub start_year: i32,
	pub start: NaiveDate,
	pub end: NaiveDate,
	pub label: String,
}

/// The period a summary or brief covers, with its inclusive last day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Period {
	pub start_year: i32,
	pub label: String,
	pub start: NaiveDate,
	pub last_day: NaiveDate,
}

/// How far guidance may go on one reserved topic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
	TaxIllustration,
	SignpostOnly,
}

/// One topic a country's rules reserve to licensed professionals.
#[derive(Debug)]
pub struct ReservedTopic {
	pub id: &'static str,
	pub title: &'static str,
	pub boundary: Boundary,
}

/// The regulatory perimeter of one country.
#[derive(Debug)]
pub struct Perimeter {
	pub disclaimer_key: &'static str,
	pub scope_statement: &'static str,
	pub professional: &'static str,
	pub reserved_topics: &'static [ReservedTopic],
}

impl Perimeter {
	/// Every topic this perimeter treats as signpost-only.
	pub fn signpost_only_topics(&self) -> impl Iterator<Item = &ReservedTopic> {
		self.reserved_topics
			.iter()
			.filter(|t| t.boundary == Boundary::SignpostOnly)
	}
}

static GB_PERIMETER: Perimeter = Perimeter {
	disclaimer_key: "gb",
	scope_statement: "I can show what the rules allow and what your figures show; I cannot choose investment, pension or ISA products, or decide for you.",
	professional: "an authorised financial adviser or MoneyHelper",
	reserved_topics: &[
		ReservedTopic {
			id: "gb.investment-recommendation",
			title: "Personal recommendations on investments and pensions",
			boundary: Boundary::SignpostOnly,
		},
		ReservedTopic {
			id: "gb.targeted-support",
			title: "Statements about what \"people like you\" do",
			boundary: Boundary::SignpostOnly,
		},
		ReservedTopic {
			id: "gb.mortgage-advice",
			title: "Recommending a particular mortgage",
			boundary: Boundary::SignpostOnly,
		},
		ReservedTopic {
			id: "gb.credit-broking",
			title: "Recommending a particular credit agreement",
			boundary: Boundary::SignpostOnly,
		},
	],
};

static US_PERIMETER: Perimeter = Perimeter {
	disclaimer_key: "us",
	scope_statement: "I can show what the rules allow and what your figures show; I cannot pick securities, allocations or timing, or decide for you.",
	professional: "a tax professional such as a CPA, enrolled agent or attorney",
	reserved_topics: &[ReservedTopic {
		id: "us.investment-selection",
		title: "Security selection, allocation and trade timing",
		boundary: Boundary::SignpostOnly,
	}],
};

static DE_PERIMETER: Perimeter = Perimeter {
	disclaimer_key: "de",
	scope_statement: "Ich kann zeigen, was die Gesetze erlauben und was Ihre erfassten Zahlen ergeben; keine Steuerberatung im Einzelfall und keine Entscheidung für Sie.",
	professional: "ein Steuerberater oder ein Lohnsteuerhilfeverein",
	reserved_topics: &[
		ReservedTopic {
			id: "de.individual-case-advice",
			title: "Einzelfallbezogene Steuerberatung",
			boundary: Boundary::SignpostOnly,
		},
		ReservedTopic {
			id: "de.gmbh-owner-structures",
			title: "GmbH, Holding und Gehalt-versus-Ausschüttung",
			boundary: Boundary::SignpostOnly,
		},
	],
};

static NG_PERIMETER: Perimeter = Perimeter {
	disclaimer_key: "ng",
	scope_statement: "I can show what the rules allow and what your figures show; I cannot choose products or decide for you.",
	professional: "a registered tax practitioner",
	reserved_topics: &[ReservedTopic {
		id: "ng.strictest-perimeter",
		title: "Investment and product selection",
		boundary: Boundary::SignpostOnly,
	}],
};

/// How a named figure is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FigureUnit {
	CurrencyMinor,
	RateBasisPoints,
	Percent,
	Count,
}

/// One named figure of a pack year.
#[derive(Debug)]
pub struct Figure {
	pub id: &'static str,
	pub value: i64,
	pub unit: FigureUnit,
}

const POUND: i64 = 100;

macro_rules! gb_figures {
	($class2:expr) => {
		[
			Figure { id: "personalAllowance", value: 12_570 * POUND, unit: FigureUnit::CurrencyMinor },
			Figure { id: "personalAllowanceTaperThreshold", value: 100_000 * POUND, unit: FigureUnit::CurrencyMinor },
			Figure { id: "basicRateLimit", value: 37_700 * POUND, unit: FigureUnit::CurrencyMinor },
			Figure { id: "higherRateLimit", value: 125_140 * POUND, unit: FigureUnit::CurrencyMinor },
			Figure { id: "additionalRate", value: 4500, unit: FigureUnit::RateBasisPoints },
			Figure { id: "dividendAllowance", value: 500 * POUND, unit: FigureUnit::CurrencyMinor },
			Figure { id: "capitalGainsAnnualExemptAmount", value: 3000 * POUND, unit: FigureUnit::CurrencyMinor },
			Figure { id: "tradingAllowance", value: 1000 * POUND, unit: FigureUnit::CurrencyMinor },
			Figure { id: "class2WeeklyRate", value: $class2, unit: FigureUnit::CurrencyMinor },
			Figure { id: "vatRegistrationThreshold", value: 90_000 * POUND, unit: FigureUnit::CurrencyMinor },
			Figure { id: "vatStandardRate", value: 2000, unit: FigureUnit::RateBasisPoints },
			Figure { id: "annualInvestmentAllowance", value: 1_000_000 * POUND, unit: FigureUnit::CurrencyMinor },
			Figure { id: "corporationTaxMainRate", value: 2500, unit: FigureUnit::RateBasisPoints },
			Figure { id: "corporationTaxSmallProfitsRate", value: 1900, unit: FigureUnit::RateBasisPoints },
			Figure { id: "isaAllowance", value: 20_000 * POUND, unit: FigureUnit::CurrencyMinor },
			Figure { id: "pensionAnnualAllowance", value: 60_000 * POUND, unit: FigureUnit::CurrencyMinor },
		]
	};
}

static GB_FIGURES_2025: [Figure; 16] = gb_figures!(350);
static GB_FIGURES_2026: [Figure; 16] = gb_figures!(365);

/// A country's published data, reduced to what the guide reads.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CountryInfo {
	/// `[startMonth, startDay]` of an individual's tax year.
	pub tax_year_start: Option<(u32, u32)>,
	pub indirect_tax: Option<IndirectTax>,
	pub authority: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndirectTax {
	pub kind: String,
	pub local_name: Option<String>,
	/// `[label, ratePerMillion, from, to, sourceGrade]`.
	pub rates: Vec<(String, i64, NaiveDate, Option<NaiveDate>, String)>,
}

static COUNTRIES: LazyLock<BTreeMap<String, CountryInfo>> = LazyLock::new(|| {
	serde_json::from_str(include_str!("data/countries.json")).expect("valid country data")
});

/// The published data of `code`, or `None` for an unknown country.
#[must_use]
pub fn country(code: &str) -> Option<&'static CountryInfo> {
	COUNTRIES.get(&code.to_ascii_uppercase())
}

/// `y-m-d`, rolling an out-of-range day forward the way a civil calendar
/// constructor does (February 29 in a common year is March 1).
#[must_use]
pub fn civil_date(year: i32, month: u32, day: u32) -> NaiveDate {
	let (y, m) = if month > 12 {
		(year + 1, month - 12)
	} else {
		(year, month)
	};
	NaiveDate::from_ymd_opt(y, m, 1).expect("valid month") + Duration::days(i64::from(day) - 1)
}

/// The entity's local date at `now`, in its own time zone. An unknown zone
/// reads as UTC.
#[must_use]
pub fn entity_today(time_zone: &str, now: DateTime<Utc>) -> NaiveDate {
	let Ok(zone) = jiff::tz::TimeZone::get(time_zone) else {
		return now.date_naive();
	};
	let Ok(timestamp) = jiff::Timestamp::from_second(now.timestamp()) else {
		return now.date_naive();
	};
	let date = timestamp.to_zoned(zone).date();
	NaiveDate::from_ymd_opt(
		i32::from(date.year()),
		u32::try_from(date.month()).unwrap_or(1),
		u32::try_from(date.day()).unwrap_or(1),
	)
	.unwrap_or_else(|| now.date_naive())
}

/// What the period resolution needs from an entity.
#[derive(Clone, Debug)]
pub struct EntityShape<'a> {
	pub kind: &'a str,
	/// The main country the budget pays tax in; empty until someone has said,
	/// so nothing below resolves to a country's rules, year or facts.
	pub country_code: &'a str,
	pub time_zone: &'a str,
	pub fiscal_year_end_month: u32,
	pub fiscal_year_end_day: u32,
}

impl<'a> From<&'a openbudget_db::Entity> for EntityShape<'a> {
	fn from(entity: &'a openbudget_db::Entity) -> Self {
		Self {
			kind: &entity.kind,
			country_code: entity.tax_country().unwrap_or_default(),
			time_zone: &entity.time_zone,
			fiscal_year_end_month: u32::try_from(entity.fiscal_year_end_month).unwrap_or(12),
			fiscal_year_end_day: u32::try_from(entity.fiscal_year_end_day).unwrap_or(31),
		}
	}
}

/// The tax period the entity is in at `now`.
///
/// A pack country uses the pack's tax year on the entity's local date.
/// Otherwise an individual or sole trader uses the country's tax year (on
/// the UTC date, as the earlier server did) and a company, or a person in a
/// country without published data, its own financial year.
///
/// # Errors
///
/// `TaxRulesUnavailableException` when the pack has no rules for the year.
pub fn current_period(entity: &EntityShape<'_>, now: DateTime<Utc>) -> Result<Period, ApiError> {
	let year = resolve(entity, None, now)?;
	Ok(Period {
		start_year: year.start_year,
		label: year.label,
		start: year.start,
		last_day: year.end - Duration::days(1),
	})
}

/// The start year of the entity's period at `now`.
///
/// # Errors
///
/// As [`current_period`].
pub fn start_year_for(entity: &EntityShape<'_>, now: DateTime<Utc>) -> Result<i32, ApiError> {
	Ok(resolve(entity, None, now)?.start_year)
}

/// The inclusive last day of the entity's current tax year.
///
/// # Errors
///
/// As [`current_period`].
pub fn current_year_last_day(
	entity: &EntityShape<'_>,
	now: DateTime<Utc>,
) -> Result<NaiveDate, ApiError> {
	Ok(current_period(entity, now)?.last_day)
}

fn resolve(
	entity: &EntityShape<'_>,
	start_year: Option<i32>,
	now: DateTime<Utc>,
) -> Result<TaxYear, ApiError> {
	if let Some(pack) = Jurisdiction::from_country_code(entity.country_code) {
		return match start_year {
			Some(year) => pack.tax_year(year),
			None => pack.tax_year_for(entity_today(entity.time_zone, now)),
		};
	}
	let individual_year = if entity.kind == "company" {
		None
	} else {
		country(entity.country_code).and_then(|c| c.tax_year_start)
	};
	if let Some((month, day)) = individual_year {
		let resolved = start_year.unwrap_or_else(|| {
			let today = now.date_naive();
			if today >= civil_date(today.year(), month, day) {
				today.year()
			} else {
				today.year() - 1
			}
		});
		let start = civil_date(resolved, month, day);
		let end = civil_date(resolved + 1, month, day);
		return Ok(TaxYear {
			start_year: resolved,
			label: year_label(start, end, resolved),
			start,
			end,
		});
	}
	// The entity's financial year, from its own year end.
	let end_month = entity.fiscal_year_end_month;
	let end_day = entity.fiscal_year_end_day;
	let end_year = match start_year {
		Some(year) => {
			if end_month == 12 && end_day == 31 {
				year
			} else {
				year + 1
			}
		}
		None => {
			let today = entity_today(entity.time_zone, now);
			let end_this_year = fiscal_year_end(today.year(), end_month, end_day);
			if today > end_this_year {
				today.year() + 1
			} else {
				today.year()
			}
		}
	};
	let start = fiscal_year_end(end_year - 1, end_month, end_day) + Duration::days(1);
	let end = fiscal_year_end(end_year, end_month, end_day) + Duration::days(1);
	Ok(TaxYear {
		start_year: start.year(),
		label: year_label(start, end, start.year()),
		start,
		end,
	})
}

/// A February 29 year-end falls on February 28 in a common year.
fn fiscal_year_end(year: i32, month: u32, day: u32) -> NaiveDate {
	let last_day_of_month = civil_date(year, month + 1, 1) - Duration::days(1);
	civil_date(year, month, day.min(last_day_of_month.day()))
}

/// `2026` for a calendar year, `2026/27` for any other shape.
fn year_label(start: NaiveDate, end: NaiveDate, start_year: i32) -> String {
	if start.month() == 1 && start.day() == 1 && end.month() == 1 && end.day() == 1 && end.year() == start_year + 1 {
		return start_year.to_string();
	}
	format!("{start_year}/{:02}", (start_year + 1) % 100)
}
