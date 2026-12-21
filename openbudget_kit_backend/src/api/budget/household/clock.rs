//! Civil dates in an entity's IANA time zone, daylight saving included.
//!
//! An entity's "today" decides which recurring items are due and which
//! month a new budget opens on, so it follows the book's own zone rather
//! than the server's. The zone database is bundled into the binary, so the
//! answer is the same on every host.

use chrono::Datelike;
use chrono::NaiveDate;
use chrono::Utc;
use openbudget_db::Entity;
use openbudget_db::Timestamp;

use crate::api::codec::ApiError;

/// Checks `name` is a known IANA zone (aliases included).
pub(super) fn require_zone(name: &str) -> Result<jiff::tz::TimeZone, ApiError> {
	jiff::tz::TimeZone::get(name).map_err(|_| ApiError::validation("Unknown IANA time zone"))
}

/// UTC midnight of the calendar day it is in `zone` at `now`.
pub(super) fn today_in(zone: &str, now: Timestamp) -> Result<Timestamp, ApiError> {
	let tz = require_zone(zone)?;
	let instant = jiff::Timestamp::from_second(now.timestamp())
		.map_err(|_| ApiError::validation("Time is out of range"))?;
	let local = instant.to_zoned(tz).date();
	let date = NaiveDate::from_ymd_opt(
		i32::from(local.year()),
		u32::try_from(local.month()).unwrap_or(1),
		u32::try_from(local.day()).unwrap_or(1),
	)
	.ok_or_else(|| ApiError::validation("Time is out of range"))?;
	Ok(midnight(date))
}

/// UTC midnight of the entity's local calendar day now.
pub(super) fn today(entity: &Entity) -> Result<Timestamp, ApiError> {
	today_in(&entity.time_zone, Utc::now())
}

/// UTC midnight of `date`.
pub(super) fn midnight(date: NaiveDate) -> Timestamp {
	date.and_hms_opt(0, 0, 0)
		.expect("midnight exists")
		.and_utc()
}

/// The `YYYYMM` key of a civil date.
pub(super) fn month_of(at: Timestamp) -> i32 {
	at.year() * 100 + at.month() as i32
}

/// ISO 8601 with milliseconds and `Z`, the wire format of every timestamp.
pub(super) fn iso(at: Timestamp) -> String {
	at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// `YYYY-MM-DD` of a civil date.
pub(super) fn date_key(at: Timestamp) -> String {
	at.format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
	use chrono::TimeZone;

	use super::*;

	fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> Timestamp {
		Utc.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
	}

	// Ported from `test/unit/entity_clock_test.dart`.
	#[test]
	fn today_uses_the_entity_date_west_of_utc() {
		assert_eq!(
			today_in("America/Los_Angeles", utc(2026, 11, 9, 1, 0)).unwrap(),
			utc(2026, 11, 8, 0, 0)
		);
	}

	#[test]
	fn today_uses_the_entity_date_east_of_utc() {
		assert_eq!(
			today_in("Asia/Tokyo", utc(2026, 11, 9, 23, 0)).unwrap(),
			utc(2026, 11, 10, 0, 0)
		);
	}

	#[test]
	fn today_respects_daylight_saving() {
		assert_eq!(
			today_in("Europe/London", utc(2026, 7, 1, 23, 30)).unwrap(),
			utc(2026, 7, 2, 0, 0)
		);
		assert_eq!(
			today_in("Europe/London", utc(2026, 12, 1, 23, 30)).unwrap(),
			utc(2026, 12, 1, 0, 0)
		);
	}

	#[test]
	fn unknown_iana_zone_is_rejected() {
		let error = require_zone("Mars/Olympus").unwrap_err();
		assert_eq!(error.code, "ValidationException");
	}

	// Ported from `test/entities/entity_time_zone_test.dart`.
	#[test]
	fn today_resolves_for_a_ug_entity_whose_zone_is_an_iana_alias() {
		assert!(today_in("Africa/Kampala", utc(2026, 1, 1, 0, 0)).is_ok());
	}

	#[test]
	fn every_country_time_zone_resolves_through_the_entity_clock() {
		let failures: Vec<String> = super::super::countries::COUNTRIES
			.iter()
			.flat_map(|country| {
				country
					.time_zones
					.iter()
					.filter(|zone| require_zone(zone).is_err())
					.map(move |zone| format!("{}: {zone}", country.code))
			})
			.collect();
		assert!(failures.is_empty(), "{} unresolvable zones: {failures:?}", failures.len());
	}
}
