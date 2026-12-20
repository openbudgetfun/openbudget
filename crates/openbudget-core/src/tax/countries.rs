//! Per-country tax-year facts for every country, including those without a
//! rule pack. Generated from the earlier server's country research files
//! (`verifiedOn` dates are that research's); edit the data here.

use chrono::NaiveDate;

use super::model::EntityKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaxYearCalendar {
	BikramSambat,
	Ethiopic,
	Gregorian,
	Islamic,
	Persian,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndividualTaxYear {
	pub start_month: u32,
	pub start_day: u32,
	pub calendar: TaxYearCalendar,
}

#[derive(Clone, Copy, Debug)]
pub struct CountryTaxInfo {
	pub code: &'static str,
	pub individual_tax_year: Option<IndividualTaxYear>,
	pub company_year_end_default: Option<(u32, u32)>,
	pub verified_on: Option<&'static str>,
}

impl CountryTaxInfo {
	pub fn verified_on_date(&self) -> Option<NaiveDate> {
		self.verified_on
			.and_then(|raw| NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok())
	}
}

/// Look a country up by ISO code, case-insensitively.
pub fn country(code: &str) -> Option<&'static CountryTaxInfo> {
	let upper = code.to_ascii_uppercase();
	COUNTRIES
		.binary_search_by(|c| c.code.cmp(upper.as_str()))
		.ok()
		.map(|i| &COUNTRIES[i])
}

const MONTH_LENGTHS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// The default fiscal year end for a new entity: a company's default year
/// end, else the day before a Gregorian individual tax year starts, else
/// 31 December.
pub fn default_fiscal_year_end(country_code: &str, kind: EntityKind) -> (u32, u32) {
	let info = country(country_code);
	if kind == EntityKind::Company {
		if let Some(end) = info.and_then(|c| c.company_year_end_default) {
			return end;
		}
	} else if let Some(year) = info.and_then(|c| c.individual_tax_year)
		&& year.calendar == TaxYearCalendar::Gregorian
	{
		if year.start_day > 1 {
			return (year.start_month, year.start_day - 1);
		}
		let previous = if year.start_month == 1 {
			12
		} else {
			year.start_month - 1
		};
		return (previous, MONTH_LENGTHS[(previous - 1) as usize]);
	}
	(12, 31)
}

pub static COUNTRIES: &[CountryTaxInfo] = &[
	CountryTaxInfo {
		code: "AD",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AF",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 3,
			start_day: 21,
			calendar: TaxYearCalendar::Persian,
		}),
		company_year_end_default: Some((3, 20)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AI",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AL",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AO",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AQ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AS",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AT",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AU",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 7,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((6, 30)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AW",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "AX",
		individual_tax_year: None,
		company_year_end_default: None,
		verified_on: None,
	},
	CountryTaxInfo {
		code: "AZ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BB",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BD",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 7,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((6, 30)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BF",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BH",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BI",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BJ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BL",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BN",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BO",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BQ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BS",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BT",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BV",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BW",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 7,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((6, 30)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "BY",
		individual_tax_year: None,
		company_year_end_default: None,
		verified_on: None,
	},
	CountryTaxInfo {
		code: "BZ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CC",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CD",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CF",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CH",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CI",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CK",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 4,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((3, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CL",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CN",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CO",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CU",
		individual_tax_year: None,
		company_year_end_default: None,
		verified_on: None,
	},
	CountryTaxInfo {
		code: "CV",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CW",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CX",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CY",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "CZ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "DE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "DJ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "DK",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "DM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "DO",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "DZ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "EC",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "EE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "EG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "EH",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "ER",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "ES",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "ET",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 7,
			start_day: 8,
			calendar: TaxYearCalendar::Ethiopic,
		}),
		company_year_end_default: Some((7, 7)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "FI",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "FJ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "FK",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "FM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "FO",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "FR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GB",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 4,
			start_day: 6,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((3, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GD",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GF",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GH",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GI",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 7,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((6, 30)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GL",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GN",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GP",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GQ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GS",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GT",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GU",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GW",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "GY",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "HK",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "HM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "HN",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "HR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "HT",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "HU",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "ID",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "IE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "IL",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "IM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 4,
			start_day: 6,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "IN",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 4,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((3, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "IO",
		individual_tax_year: None,
		company_year_end_default: None,
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "IQ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "IR",
		individual_tax_year: None,
		company_year_end_default: None,
		verified_on: None,
	},
	CountryTaxInfo {
		code: "IS",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "IT",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "JE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "JM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "JO",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "JP",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((3, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "KE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "KG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "KH",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "KI",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "KM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "KN",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "KP",
		individual_tax_year: None,
		company_year_end_default: None,
		verified_on: None,
	},
	CountryTaxInfo {
		code: "KR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "KW",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "KY",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "KZ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "LA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "LB",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "LC",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "LI",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "LK",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "LR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "LS",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 4,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((3, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "LT",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "LU",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "LV",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "LY",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MC",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MD",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "ME",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MF",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MH",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MK",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "ML",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 4,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((3, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MN",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MO",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MP",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MQ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MS",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MT",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MU",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MV",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MW",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 4,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((3, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MX",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MY",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "MZ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 3,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((2, 28)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NC",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NF",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NI",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NL",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NO",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NP",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 7,
			start_day: 17,
			calendar: TaxYearCalendar::BikramSambat,
		}),
		company_year_end_default: Some((7, 16)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NU",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 4,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((3, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "NZ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 4,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((3, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "OM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PF",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PH",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PK",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 7,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((6, 30)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PL",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PM",
		individual_tax_year: None,
		company_year_end_default: None,
		verified_on: None,
	},
	CountryTaxInfo {
		code: "PN",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PS",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PT",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PW",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "PY",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "QA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "RE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "RO",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "RS",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "RU",
		individual_tax_year: None,
		company_year_end_default: None,
		verified_on: None,
	},
	CountryTaxInfo {
		code: "RW",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Islamic,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SB",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SC",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SD",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SH",
		individual_tax_year: None,
		company_year_end_default: None,
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SI",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SJ",
		individual_tax_year: None,
		company_year_end_default: None,
		verified_on: None,
	},
	CountryTaxInfo {
		code: "SK",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SL",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SN",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SO",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SS",
		individual_tax_year: None,
		company_year_end_default: None,
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "ST",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SV",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SX",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SY",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "SZ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 7,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((6, 30)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TC",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TD",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TF",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TH",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TJ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TK",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 4,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((3, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TL",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TN",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TO",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TR",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TT",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TV",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TW",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "TZ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "UA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "UG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "UM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "US",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "UY",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "UZ",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "VA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "VC",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "VE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "VG",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "VI",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "VN",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "VU",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "WF",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "WS",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "YE",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "YT",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "ZA",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 3,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((2, 28)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "ZM",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 4,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((3, 31)),
		verified_on: Some("2026-11-13"),
	},
	CountryTaxInfo {
		code: "ZW",
		individual_tax_year: Some(IndividualTaxYear {
			start_month: 1,
			start_day: 1,
			calendar: TaxYearCalendar::Gregorian,
		}),
		company_year_end_default: Some((12, 31)),
		verified_on: Some("2026-11-13"),
	},
];

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn table_is_sorted_and_known_rows_hold() {
		assert!(COUNTRIES.windows(2).all(|w| w[0].code < w[1].code));
		let ke = country("ke").unwrap();
		assert_eq!(ke.company_year_end_default, Some((12, 31)));
		assert_eq!(
			default_fiscal_year_end("GB", EntityKind::Individual),
			(4, 5)
		);
		assert_eq!(default_fiscal_year_end("JP", EntityKind::Company), (3, 31));
	}
}
