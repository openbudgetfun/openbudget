//! The country a new budget is suggested, from what the browser exposes.
//!
//! The time zone says where someone is; the language often does not, since
//! many browsers in London are set to `en-US`. So the zone leads, and the
//! language's region only settles a zone several countries share, or stands
//! in when the zone names no country.
//!
//! `zones.tsv` adds what `countries.tsv` leaves out, from the IANA time zone
//! database (2026f): zones several countries share, the one with the
//! zone's largest city first (`zone1970.tab`); further zones of a country
//! (`zone.tab`); and former names some browsers still report, such as
//! `Asia/Calcutta` (`backward`). Countries OpenBudget does not serve are
//! left out.

use super::location;
use super::location::Country;

/// The country to suggest, or `None` when neither hint names one OpenBudget
/// serves.
pub(super) fn country(zone: Option<&str>, region: Option<&str>) -> Option<Country> {
	let region = region.and_then(location::find);
	let mut sharing = zone.map(zone_countries).unwrap_or_default().into_iter();
	let main = sharing.next();
	region
		.filter(|r| main.is_none_or(|m| m.code == r.code) || sharing.any(|c| c.code == r.code))
		.or(main)
}

/// The countries that keep time in `zone`, its main one first; none for a
/// zone such as `UTC` that says nothing about where someone is.
fn zone_countries(zone: &str) -> Vec<Country> {
	if zone == "UTC" {
		return Vec::new();
	}
	let shared = include_str!("zones.tsv")
		.lines()
		.filter_map(|line| line.split_once('\t'))
		.find(|(name, _)| *name == zone);
	if let Some((_, codes)) = shared {
		return codes.split(',').filter_map(location::find).collect();
	}
	location::countries()
		.find(|c| c.zones.split(',').any(|name| name == zone))
		.into_iter()
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::services::setup::SetupDraft;

	/// The country, currency and time zone a new budget starts with. A country
	/// some hint named is also the first answer to where tax is paid, and one
	/// only assumed is not: the person has to say.
	fn starts(zone: Option<&str>, region: Option<&str>) -> (String, String, String) {
		let draft = SetupDraft::suggested(zone, region, None);
		let answered: Vec<&str> = draft.tax.iter().map(|a| a.country_code.as_str()).collect();
		if country(zone, region).is_some() {
			assert_eq!(answered, [draft.country.as_str()]);
			assert_eq!(draft.budget_problem(), None);
		} else {
			assert!(answered.is_empty());
			assert!(draft.budget_problem().is_some());
		}
		(draft.country, draft.currency, draft.zone)
	}

	fn is(country: &str, currency: &str, zone: &str) -> (String, String, String) {
		(country.into(), currency.into(), zone.into())
	}

	#[test]
	fn an_american_english_browser_in_london_is_in_the_united_kingdom() {
		assert_eq!(starts(Some("Europe/London"), Some("US")), is("GB", "GBP", "Europe/London"));
		assert_eq!(starts(Some("Africa/Lagos"), Some("US")), is("NG", "NGN", "Africa/Lagos"));
		assert_eq!(starts(Some("America/Detroit"), Some("GB")), is("US", "USD", "America/Detroit"));
	}

	#[test]
	fn a_shared_zone_follows_the_language_then_its_main_country() {
		assert_eq!(starts(Some("Europe/London"), Some("JE")).0, "JE");
		assert_eq!(starts(Some("Europe/Berlin"), Some("NO")), is("NO", "NOK", "Europe/Berlin"));
		assert_eq!(starts(Some("Europe/Berlin"), Some("US")), is("DE", "EUR", "Europe/Berlin"));
		assert_eq!(starts(Some("Europe/Berlin"), None).0, "DE");
	}

	#[test]
	fn a_former_zone_name_still_names_its_country() {
		assert_eq!(starts(Some("Asia/Calcutta"), Some("US")), is("IN", "INR", "Asia/Calcutta"));
		assert_eq!(starts(Some("Europe/Kiev"), None).0, "UA");
	}

	#[test]
	fn an_unknown_zone_leaves_the_language_to_say() {
		// Valid zones that name no country keep their time.
		assert_eq!(starts(Some("UTC"), Some("US")), is("US", "USD", "UTC"));
		assert_eq!(starts(Some("Etc/GMT+5"), Some("DE")), is("DE", "EUR", "Etc/GMT+5"));
		// One that is not a zone at all gives way to the country's own.
		assert_eq!(starts(Some("Mars/Olympus"), Some("KE")), is("KE", "KES", "Africa/Nairobi"));
		assert_eq!(starts(None, Some("us")), is("US", "USD", "America/New_York"));
	}

	#[test]
	fn no_hints_or_only_unserved_ones_start_in_pounds_and_london() {
		let start = is("GB", "GBP", "Europe/London");
		assert_eq!(starts(None, None), start);
		assert_eq!(starts(None, Some("419")), start);
		assert_eq!(starts(None, Some("RU")), start);
		assert_eq!(starts(Some("Europe/Moscow"), Some("US")).0, "US");
	}

	#[test]
	fn the_shared_zones_agree_with_the_country_list() {
		let mut names = std::collections::HashSet::new();
		for line in include_str!("zones.tsv").lines() {
			let (zone, codes) = line.split_once('\t').expect("two columns");
			assert!(names.insert(zone), "{zone} twice");
			assert!(crate::services::is_valid_iana_zone(zone), "{zone}");
			let main = codes.split(',').next().expect("a country");
			for code in codes.split(',') {
				assert!(location::find(code).is_some(), "{zone} {code}");
			}
			if let Some(own) = location::countries().find(|c| c.zones.split(',').any(|z| z == zone)) {
				assert_eq!(own.code, main, "{zone}");
			}
		}
		for country in location::countries() {
			for zone in country.zones.split(',').filter(|z| *z != "UTC") {
				assert!(
					zone_countries(zone).iter().any(|c| c.code == country.code),
					"{zone} {}",
					country.code
				);
			}
		}
	}
}
