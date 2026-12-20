//! The rule packs OpenBudget ships, by jurisdiction.
//!
//! The server, the app and the assistant all compute with these packs, so a
//! figure never differs between a report and an answer.

use std::sync::Arc;

use super::de::DeTaxRules;
use super::gb::GbTaxRules;
use super::model::TaxCategory;
use super::model::TaxJurisdiction;
use super::ng::NgTaxRules;
use super::pack::TaxRulePack;
use super::us::UsTaxRules;

/// The pack for `jurisdiction`.
pub fn pack_for(jurisdiction: TaxJurisdiction) -> Arc<dyn TaxRulePack> {
	match jurisdiction {
		TaxJurisdiction::Gb => Arc::new(GbTaxRules),
		TaxJurisdiction::Us => Arc::new(UsTaxRules),
		TaxJurisdiction::Ng => Arc::new(NgTaxRules),
		TaxJurisdiction::De => Arc::new(DeTaxRules),
	}
}

/// Every return box the jurisdiction's catalogue holds, for every entity
/// kind. Reads the tables directly so validation never builds a report.
pub fn catalogue(jurisdiction: TaxJurisdiction) -> Vec<&'static TaxCategory> {
	let tables: &[&'static [TaxCategory]] = match jurisdiction {
		TaxJurisdiction::Gb => &[super::gb::categories::GB_CATEGORIES],
		TaxJurisdiction::Us => &[
			super::us::categories::US_INDIVIDUAL_CATEGORIES,
			super::us::categories::US_SCHEDULE_C_CATEGORIES,
			super::us::categories::US_COMPANY_CATEGORIES,
		],
		TaxJurisdiction::De => &[
			super::de::categories::DE_INDIVIDUAL_CATEGORIES,
			super::de::categories::DE_SOLE_TRADER_CATEGORIES,
			super::de::categories::DE_COMPANY_CATEGORIES,
		],
		TaxJurisdiction::Ng => &[
			super::ng::categories::NG_INDIVIDUAL_CATEGORIES,
			super::ng::categories::NG_SOLE_TRADER_CATEGORIES,
			super::ng::categories::NG_COMPANY_CATEGORIES,
		],
	};
	tables.iter().flat_map(|table| table.iter()).collect()
}

/// The first catalogue entry with `code`, as the earlier pack lookup found it.
pub fn catalogue_category(
	jurisdiction: TaxJurisdiction,
	code: &str,
) -> Option<&'static TaxCategory> {
	catalogue(jurisdiction)
		.into_iter()
		.find(|category| category.code == code)
}
