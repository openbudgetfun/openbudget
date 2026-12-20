//! The universal tax catalogue: codes a user can tag in any country.
//!
//! A pack country maps a universal code onto its own return boxes; a country
//! without a pack keeps the universal codes as they are.

#[path = "universal_categories.rs"]
mod data;

use super::model::EntityKind;
use super::model::TaxCategory;

pub use data::UNIVERSAL_CATEGORIES;

pub const UNIVERSAL_CATEGORY_PREFIX: &str = "universal.";

pub fn is_universal_category_code(code: &str) -> bool {
	code.starts_with(UNIVERSAL_CATEGORY_PREFIX)
}

pub fn universal_category(code: &str) -> Option<TaxCategory> {
	UNIVERSAL_CATEGORIES
		.iter()
		.find(|c| c.code == code)
		.cloned()
}

pub fn universal_categories_for(kind: EntityKind) -> Vec<TaxCategory> {
	UNIVERSAL_CATEGORIES
		.iter()
		.filter(|c| c.applies_to(kind))
		.cloned()
		.collect()
}

/// Look a code up in a generated `(universal, pack)` map.
pub fn lookup_map(map: &[(&'static str, &'static str)], universal_code: &str) -> Option<String> {
	map.iter()
		.find(|(from, _)| *from == universal_code)
		.map(|(_, to)| (*to).to_string())
}
