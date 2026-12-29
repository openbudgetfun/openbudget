//! Dated reference material for every country without a rule pack: its
//! tax authority, its indirect-tax rates and registration threshold with
//! their sources, and what the research could not verify.
//!
//! The data is the earlier app's country research, kept here so the server
//! is its one home and a client asks for one country instead of carrying
//! all of them. It describes each country and never feeds a liability.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;
use serde::Serialize;

/// One country's reference material, as the tax screen reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CountryReference {
	pub name: String,
	pub authority: Option<Authority>,
	/// The day the research last checked this country, `YYYY-MM-DD`.
	pub verified_on: Option<String>,
	/// What the research inferred or could not confirm, in its own words.
	pub caveats: Vec<String>,
	/// `None` when the research has not looked the country's VAT or sales
	/// tax up yet, which is not the same as a country without one.
	pub indirect_tax: Option<IndirectTax>,
	/// Sources by the number each rate and threshold cites.
	pub sources: BTreeMap<u32, Source>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Authority {
	pub name: String,
	pub url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IndirectTaxKind {
	Vat,
	Gst,
	SalesTax,
	ConsumptionTax,
	None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IndirectTax {
	pub kind: IndirectTaxKind,
	pub local_name: Option<String>,
	pub rates: Vec<IndirectRate>,
	pub registration_threshold: Option<RegistrationThreshold>,
	pub subdivisions: Vec<Subdivision>,
}

/// A rate in force over `[from, to)`. The rate is in millionths, so
/// 9.975% is 99,750 and no rate needs a fraction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IndirectRate {
	pub label: String,
	pub rate_per_million: i64,
	pub from: String,
	pub to: Option<String>,
	pub applies_to: Option<String>,
	pub source: u32,
}

/// Turnover above which a business registers, in the threshold's own
/// currency's minor units.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RegistrationThreshold {
	pub amount_minor: i64,
	pub currency: String,
	pub period: String,
	pub source: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Subdivision {
	pub code: String,
	pub rates: Vec<IndirectRate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
	pub title: String,
	pub url: String,
	/// `primary` or `secondary`.
	pub grade: String,
	pub retrieved_on: String,
}

static REFERENCES: LazyLock<BTreeMap<String, CountryReference>> = LazyLock::new(|| {
	serde_json::from_str(include_str!("reference.json")).expect("country reference data")
});

/// The reference material for an ISO country code, case-insensitively, or
/// `None` for a country the research does not cover (each rule-pack
/// country among them).
pub fn reference(code: &str) -> Option<&'static CountryReference> {
	REFERENCES.get(&code.to_ascii_uppercase())
}

/// The English name of a country, for words a person reads; the code itself
/// for one nobody has researched.
pub fn country_name(code: &str) -> String {
	let code = code.to_ascii_uppercase();
	match code.as_str() {
		// The research covers every country but the ones with a rule pack.
		"DE" => "Germany".to_owned(),
		"GB" => "United Kingdom".to_owned(),
		"NG" => "Nigeria".to_owned(),
		"US" => "United States".to_owned(),
		_ => REFERENCES.get(&code).map_or(code, |found| found.name.clone()),
	}
}

/// Every country the research covers, by code.
pub fn references() -> &'static BTreeMap<String, CountryReference> {
	&REFERENCES
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::tax::countries::COUNTRIES;
	use crate::tax::model::TaxJurisdiction;

	#[test]
	fn every_country_reads_by_its_name() {
		for country in COUNTRIES {
			let name = country_name(&country.code.to_lowercase());
			assert!(name.len() > 2, "{} reads as {name}", country.code);
		}
		assert_eq!(country_name("GB"), "United Kingdom");
		assert_eq!(country_name("ke"), "Kenya");
		assert_eq!(country_name("zz"), "ZZ");
	}

	#[test]
	fn every_country_without_a_pack_has_reference_material_and_no_other_does() {
		let all = references();
		assert_eq!(all.len(), 245);
		for info in COUNTRIES {
			let packed = TaxJurisdiction::from_country_code(info.code).is_some();
			assert_eq!(
				reference(info.code).is_some(),
				!packed,
				"{} reference",
				info.code
			);
		}
		for code in all.keys() {
			assert!(
				COUNTRIES.iter().any(|c| c.code == code.as_str()),
				"{code} is missing from the country facts"
			);
		}
	}

	#[test]
	fn the_shared_verified_dates_agree_with_the_country_facts() {
		for info in COUNTRIES {
			let Some(found) = reference(info.code) else {
				continue;
			};
			assert_eq!(
				found.verified_on.as_deref(),
				info.verified_on,
				"{} verifiedOn",
				info.code
			);
		}
	}

	#[test]
	fn every_cited_national_source_exists_and_every_rate_is_below_a_whole() {
		for (code, country) in references() {
			let Some(tax) = &country.indirect_tax else {
				continue;
			};
			// The screen cites national rates and thresholds. Regional rates
			// are listed uncited, and some cite research the file lacks.
			for rate in &tax.rates {
				assert!(country.sources.contains_key(&rate.source), "{code} rate");
			}
			let regional = tax.subdivisions.iter().flat_map(|s| s.rates.iter());
			for rate in tax.rates.iter().chain(regional) {
				assert!((0..1_000_000).contains(&rate.rate_per_million), "{code}");
			}
			if let Some(threshold) = &tax.registration_threshold {
				assert!(country.sources.contains_key(&threshold.source), "{code}");
				assert!(threshold.amount_minor > 0, "{code} threshold");
			}
		}
	}

	#[test]
	fn lookup_ignores_case_and_keeps_the_research_as_written() {
		let kenya = reference("ke").unwrap();
		assert_eq!(kenya.name, "Kenya");
		assert_eq!(kenya.verified_on.as_deref(), Some("2026-11-13"));
		let tax = kenya.indirect_tax.as_ref().unwrap();
		assert_eq!(tax.kind, IndirectTaxKind::Vat);
		assert_eq!(tax.rates[1].rate_per_million, 160_000);
		assert_eq!(
			tax.registration_threshold.as_ref().unwrap().amount_minor,
			500_000_000
		);
		assert_eq!(kenya.sources[&3].grade, "secondary");
		assert!(reference("GB").is_none() && reference("ZZ").is_none());
		// The wire form is the research file's own field names.
		let wire = serde_json::to_value(kenya).unwrap();
		assert_eq!(wire["indirectTax"]["rates"][1]["ratePerMillion"], 160_000);
		assert_eq!(wire["sources"]["3"]["retrievedOn"], "2026-11-13");
		let raw: serde_json::Value =
			serde_json::from_str(include_str!("reference.json")).unwrap();
		for (code, country) in references() {
			assert_eq!(serde_json::to_value(country).unwrap(), raw[code], "{code}");
		}
	}
}
