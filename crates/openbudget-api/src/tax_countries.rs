//! Where a budget pays tax.

use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Entity;
use crate::Error;

/// How someone is taxed in a country, as they say it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TaxBasis {
	Resident,
	/// Tax is owed there without being resident: a US citizen living
	/// abroad, or rent from a property there.
	Liable,
}

/// One country a budget pays tax in, as sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxCountryAnswer {
	/// ISO alpha-2.
	pub country_code: String,
	/// `None` until asked.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub basis: Option<TaxBasis>,
	/// The first and last days it applies, where someone has moved.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub starts_on: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub ends_on: Option<String>,
}

impl TaxCountryAnswer {
	/// `country_code`, with nothing said about how.
	#[must_use]
	pub fn new(country_code: impl Into<String>) -> Self {
		Self {
			country_code: country_code.into(),
			basis: None,
			starts_on: None,
			ends_on: None,
		}
	}
}

/// One country a budget pays tax in, as saved.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxCountry {
	pub id: String,
	pub country_code: String,
	pub basis: Option<TaxBasis>,
	pub starts_on: Option<String>,
	pub ends_on: Option<String>,
	pub is_main: bool,
}

impl From<TaxCountry> for TaxCountryAnswer {
	fn from(saved: TaxCountry) -> Self {
		Self {
			country_code: saved.country_code,
			basis: saved.basis,
			starts_on: saved.starts_on,
			ends_on: saved.ends_on,
		}
	}
}

/// A budget and where it pays tax, the main country first; no countries
/// until someone has said.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxCountries {
	pub entity: Entity,
	pub countries: Vec<TaxCountry>,
}

impl Client {
	/// Where a budget pays tax.
	pub async fn tax_countries(&self, token: &str, entity_id: &str) -> Result<TaxCountries, Error> {
		let body = json!({"entityId": entity_id});
		let saved = self.call("entity", "listTaxCountries", &body, Some(token)).await?;
		about(saved, entity_id)
	}

	/// Saves where a budget pays tax, replacing what was there. The first
	/// country is the main one; only the owner may send this. Refused with a
	/// [`crate::CountryProblem`] when the main country cannot change.
	pub async fn save_tax_countries(
		&self,
		token: &str,
		entity_id: &str,
		countries: &[TaxCountryAnswer],
	) -> Result<TaxCountries, Error> {
		let body = json!({"entityId": entity_id, "countries": countries});
		let saved = self.call("entity", "saveTaxCountries", &body, Some(token)).await?;
		about(saved, entity_id)
	}
}

/// A reply about another budget is not this one's.
fn about(saved: TaxCountries, entity_id: &str) -> Result<TaxCountries, Error> {
	if saved.entity.id.as_deref() == Some(entity_id) {
		Ok(saved)
	} else {
		Err(Error::InvalidPayload)
	}
}
