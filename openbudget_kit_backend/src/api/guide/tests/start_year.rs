//! Ported from the earlier server's start_year_test: tax periods for a
//! company without a pack, the entity-local date across the GB boundary,
//! and the last day of the current year.

use chrono::NaiveDate;
use chrono::TimeZone;
use chrono::Utc;
use serde_json::json;

use crate::api::guide::jurisdiction::*;
use crate::api::guide::knowledge::search_knowledge_result;
use crate::api::guide::prompt::ProfileAnswers;
use crate::api::guide::prompt::brief;

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
	NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

fn ae(end: (u32, u32)) -> EntityShape<'static> {
	EntityShape {
		kind: "company",
		country_code: "AE",
		time_zone: "Asia/Dubai",
		fiscal_year_end_month: end.0,
		fiscal_year_end_day: end.1,
	}
}

fn period(start_year: i32, label: &str, start: NaiveDate, last_day: NaiveDate) -> Period {
	Period {
		start_year,
		label: label.to_owned(),
		start,
		last_day,
	}
}

#[test]
fn a_calendar_fiscal_year_starts_january_1_in_the_entity_time_zone() {
	let entity = ae((12, 31));
	assert_eq!(
		current_period(&entity, Utc.with_ymd_and_hms(2026, 12, 11, 0, 0, 0).unwrap()).unwrap(),
		period(2026, "2026", d(2026, 1, 1), d(2026, 12, 31))
	);
	assert_eq!(start_year_for(&entity, Utc.with_ymd_and_hms(2026, 12, 31, 20, 0, 0).unwrap()).unwrap(), 2027);
}

#[test]
fn a_june_30_closing_day_belongs_to_the_year_ending_on_that_day() {
	assert_eq!(
		current_period(&ae((6, 30)), Utc.with_ymd_and_hms(2026, 6, 30, 0, 0, 0).unwrap()).unwrap(),
		period(2025, "2025/26", d(2025, 7, 1), d(2026, 6, 30))
	);
}

#[test]
fn a_february_29_year_end_uses_the_last_day_of_each_february() {
	let entity = ae((2, 29));
	assert_eq!(
		current_period(&entity, Utc.with_ymd_and_hms(2024, 2, 29, 0, 0, 0).unwrap()).unwrap(),
		period(2023, "2023/24", d(2023, 3, 1), d(2024, 2, 29))
	);
	assert_eq!(
		current_period(&entity, Utc.with_ymd_and_hms(2024, 3, 1, 0, 0, 0).unwrap()).unwrap(),
		period(2024, "2024/25", d(2024, 3, 1), d(2025, 2, 28))
	);
}

#[test]
fn the_brief_and_default_uae_vat_search_include_the_2026_card() {
	let now = Utc.with_ymd_and_hms(2026, 12, 11, 0, 0, 0).unwrap();
	let entity = ae((12, 31));
	let id = "ae-vat-output-input-reconciliation";
	assert!(brief(&entity, "AED", now, ProfileAnswers::default(), None).unwrap().contains(&format!("- {id}:")));
	let default_year = search_knowledge_result(&entity, &json!({"query": "UAE VAT"}), now).unwrap();
	let explicit_year = search_knowledge_result(&entity, &json!({"query": "UAE VAT", "taxYear": 2026}), now).unwrap();
	assert_eq!(default_year, explicit_year);
	assert!(default_year["cards"].as_array().unwrap().iter().any(|c| c["citeAs"] == id));
}

#[test]
fn start_year_matches_a_far_east_local_date_across_the_gb_tax_year_boundary() {
	let entity = EntityShape {
		kind: "individual",
		country_code: "GB",
		time_zone: "Asia/Tokyo",
		fiscal_year_end_month: 12,
		fiscal_year_end_day: 30,
	};
	// 2026-04-05 20:00 UTC is 05:00 on 6 April in Tokyo: the first day of
	// the GB tax year starting 2026, while the UTC date is the day before.
	assert_eq!(start_year_for(&entity, Utc.with_ymd_and_hms(2026, 4, 5, 20, 0, 0).unwrap()).unwrap(), 2026);
}

fn ke() -> EntityShape<'static> {
	EntityShape {
		kind: "individual",
		country_code: "KE",
		time_zone: "Africa/Nairobi",
		fiscal_year_end_month: 12,
		fiscal_year_end_day: 30,
	}
}

#[test]
fn start_year_for_a_non_pack_country_falls_back_to_the_calendar_year() {
	assert_eq!(start_year_for(&ke(), Utc.with_ymd_and_hms(2026, 7, 1, 0, 0, 0).unwrap()).unwrap(), 2026);
}

#[test]
fn current_year_last_day_for_ke_pinned_to_2026_07_01_is_2026_12_31() {
	assert_eq!(
		current_year_last_day(&ke(), Utc.with_ymd_and_hms(2026, 7, 1, 0, 0, 0).unwrap()).unwrap(),
		d(2026, 12, 31)
	);
}

#[test]
fn current_year_last_day_for_a_gb_individual_pinned_to_2026_07_01_is_2027_04_05() {
	let entity = EntityShape {
		kind: "individual",
		country_code: "GB",
		time_zone: "Europe/London",
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
	};
	assert_eq!(
		current_year_last_day(&entity, Utc.with_ymd_and_hms(2026, 7, 1, 0, 0, 0).unwrap()).unwrap(),
		d(2027, 4, 5)
	);
}
