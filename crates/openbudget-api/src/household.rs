//! Book lifecycle and per-person settings.

use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Entity;
use crate::Error;

/// Preferences shared by every book of one person.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSettings {
	pub id: String,
	pub user_id: String,
	/// The currency combined totals across books are shown in.
	pub reporting_currency_code: String,
	pub private_guide: bool,
}

/// Settings changes. A `None` field keeps its value.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettings<'a> {
	pub reporting_currency_code: Option<&'a str>,
	pub private_guide: Option<bool>,
}

/// Changes to a book's own settings, for `entity/update`. A `None` field
/// keeps its value; only the owner may send any of them.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEntity<'a> {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub name: Option<&'a str>,
	/// An IANA zone, such as `Europe/London`.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub time_zone: Option<&'a str>,
	/// Sent together with `fiscal_year_end_day`; the server checks the pair
	/// as a calendar day (29 February allowed).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub fiscal_year_end_month: Option<i32>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub fiscal_year_end_day: Option<i32>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub include_in_net_worth: Option<bool>,
	/// The caller's own personal book this one is linked to.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub linked_personal_entity_id: Option<&'a str>,
	/// Removes the link; wins over `linked_personal_entity_id`.
	#[serde(skip_serializing_if = "std::ops::Not::not")]
	pub clear_linked_personal_entity: bool,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub sort_order: Option<i32>,
	/// Refused once the book has a transaction.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub base_currency_code: Option<&'a str>,
	/// An ISO alpha-2 country OpenBudget serves. Refused with a
	/// [`CountryProblem`] while something saved depends on the old one.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub country_code: Option<&'a str>,
}

/// Why a book keeps its country.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountryProblem {
	/// OpenBudget does not have that country.
	NotServed,
	/// A tax profile is saved for the old country.
	TaxProfile,
	/// The chart of accounts, journals or invoices follow the old country.
	Books,
	/// A linked book would be in another country.
	LinkedBudget,
	/// Envelopes or entries use the old country's tax categories.
	TaxCategories,
}

impl CountryProblem {
	pub(crate) fn recognize(reason: &str) -> Option<Self> {
		Some(match reason {
			"countryNotServed" => Self::NotServed,
			"countryTaxProfile" => Self::TaxProfile,
			"countryBooks" => Self::Books,
			"countryLinkedBudget" => Self::LinkedBudget,
			"countryTaxCategories" => Self::TaxCategories,
			_ => return None,
		})
	}
}

impl Client {
	/// Changes a book's settings and returns the book as saved.
	pub async fn update_entity(
		&self,
		token: &str,
		entity_id: &str,
		changes: &UpdateEntity<'_>,
	) -> Result<Entity, Error> {
		let mut body = serde_json::to_value(changes).map_err(|_| Error::InvalidPayload)?;
		body["entityId"] = json!(entity_id);
		let entity: Entity = self.call("entity", "update", &body, Some(token)).await?;
		if entity.id.as_deref() != Some(entity_id) {
			return Err(Error::InvalidPayload);
		}
		Ok(entity)
	}

	/// Archives a book. It drops out of lists and rejects writes until
	/// restored.
	pub async fn archive_entity(&self, token: &str, entity_id: &str) -> Result<Entity, Error> {
		self.call("entity", "archive", &json!({"entityId": entity_id}), Some(token))
			.await
	}

	/// Restores an archived book.
	pub async fn unarchive_entity(&self, token: &str, entity_id: &str) -> Result<Entity, Error> {
		self.call("entity", "unarchive", &json!({"entityId": entity_id}), Some(token))
			.await
	}

	/// Deletes a book and everything in it. `confirm_name` must match the
	/// book's name exactly, so a slip cannot delete the wrong one.
	pub async fn delete_entity(&self, token: &str, entity_id: &str, confirm_name: &str) -> Result<(), Error> {
		self.call(
			"entity",
			"delete",
			&json!({"entityId": entity_id, "confirmName": confirm_name}),
			Some(token),
		)
		.await
	}

	/// Exports a whole book as one JSON document (version 2), with every
	/// amount in integer minor units.
	pub async fn export_entity(&self, token: &str, entity_id: &str) -> Result<String, Error> {
		self.call("entity", "exportData", &json!({"entityId": entity_id}), Some(token))
			.await
	}

	/// Loads the caller's settings, creating them on first use.
	pub async fn user_settings(&self, token: &str) -> Result<UserSettings, Error> {
		self.call("settings", "get", &json!({}), Some(token)).await
	}

	/// Sets the currency combined totals are shown in.
	pub async fn set_reporting_currency(&self, token: &str, currency_code: &str) -> Result<UserSettings, Error> {
		self.call(
			"settings",
			"setReportingCurrency",
			&json!({"currencyCode": currency_code}),
			Some(token),
		)
		.await
	}

	/// Changes any of the settings at once.
	pub async fn update_settings(&self, token: &str, changes: &UpdateSettings<'_>) -> Result<UserSettings, Error> {
		self.call("settings", "update", changes, Some(token)).await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn settings_decode_from_the_server_shape() {
		let settings: UserSettings = serde_json::from_value(json!({
			"id": "s",
			"userId": "u",
			"reportingCurrencyCode": "GBP",
			"privateGuide": true,
			"updatedAt": "2026-12-20T00:00:00.000Z",
		}))
		.expect("decode");
		assert_eq!(settings.reporting_currency_code, "GBP");
		assert!(settings.private_guide);
	}

	#[test]
	fn settings_changes_leave_unset_fields_null() {
		let changes = UpdateSettings {
			private_guide: Some(true),
			..UpdateSettings::default()
		};
		assert_eq!(
			serde_json::to_value(&changes).unwrap(),
			json!({"reportingCurrencyCode": null, "privateGuide": true})
		);
	}
}

/// Opaque per-area counters. A single operation can advance several of them,
/// or advance the same one more than once.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BudgetChanges {
	pub budget: i64,
	pub accounts: i64,
	pub register: i64,
	pub plan: i64,
	pub books: i64,
	pub members: i64,
	pub recurring: i64,
	pub tax: i64,
	pub planning: i64,
	pub proposals: i64,
}

impl Client {
	/// Returns the current counters, or no payload when they still match.
	pub async fn budget_changes(
		&self,
		token: &str,
		entity_id: &str,
		since: Option<BudgetChanges>,
	) -> Result<Option<BudgetChanges>, Error> {
		let asked = self
			.kept
			.as_ref()
			.and_then(|kept| Some((kept, kept.now()?)));
		let next: Option<BudgetChanges> = self
			.call(
				"entity",
				"changes",
				&json!({"entityId": entity_id, "since": since}),
				Some(token),
			)
			.await?;
		if let (Some((kept, at)), Some(counters)) = (asked, next.or(since)) {
			kept.confirm(entity_id, counters, at);
		}
		Ok(next)
	}
}
