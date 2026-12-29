//! Changing a budget's country.
//!
//! The country decides which tax rules, tax categories and chart of accounts
//! a budget uses, so a change is refused while something saved in the budget
//! still depends on the old one. Nothing is deleted or retagged here: a
//! refusal says what stands in the way.

use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Invoice;
use openbudget_db::InvoiceProfile;
use openbudget_db::Journal;
use openbudget_db::LedgerAccount;
use openbudget_db::Statement;
use openbudget_db::TaxProfile;
use openbudget_db::Value;

use super::countries;
use super::entities::default_fiscal_year_end;
use crate::api::codec::ApiError;

/// Why a budget keeps its country. The app explains each in its own words,
/// so only the name crosses the wire beside a plain message.
fn refused(reason: &'static str, message: &str) -> ApiError {
	ApiError {
		reason: Some(reason),
		..ApiError::validation(message)
	}
}

/// Normalises `raw` and returns it when OpenBudget knows and serves the
/// country.
pub(super) fn require_served(raw: &str) -> Result<String, ApiError> {
	let code = raw.trim().to_ascii_uppercase();
	if !countries::is_served(&code) {
		return Err(refused(
			"countryNotServed",
			"OpenBudget does not have that country",
		));
	}
	Ok(code)
}

/// Refuses to replace a country whose tax details are saved: a correction
/// drops the old country, and those details would be left behind.
pub(super) async fn require_no_tax_details(tx: &impl Connection, entity: &Entity) -> Result<(), ApiError> {
	if TaxProfile::query()
		.filter(|t| t.entity_id.eq(entity.id))
		.exists(tx)
		.await?
	{
		return Err(refused(
			"countryTaxProfile",
			"This budget has saved tax details for its country",
		));
	}
	Ok(())
}

/// Moves `entity` to `country`, or says why it stays. The caller holds the
/// entity's row for update, so nothing below can appear while this decides.
/// A saved tax profile is no obstacle: it belongs to its own country.
///
/// A personal budget's year end follows its country, as its settings say, so
/// it moves too unless someone set another one. A business keeps its own.
pub(super) async fn change(
	tx: &impl Connection,
	entity: &mut Entity,
	country: &str,
) -> Result<(), ApiError> {
	if keeps_books(tx, entity).await? {
		return Err(refused(
			"countryBooks",
			"This budget's books follow its country's chart of accounts",
		));
	}
	if linked_elsewhere(tx, entity, country).await? {
		return Err(refused(
			"countryLinkedBudget",
			"This budget is linked to one that would be in another country",
		));
	}
	// Tax details an earlier release saved name no country, because a budget
	// had one: the country it is leaving.
	for mut profile in TaxProfile::query()
		.filter(|t| t.entity_id.eq(entity.id) & t.country_code.is_null())
		.all(tx)
		.await?
	{
		profile.country_code = Some(entity.country_code.to_uppercase());
		profile.save(tx).await?;
	}
	let mut moved = entity.clone();
	country.clone_into(&mut moved.country_code);
	for code in tax_codes(tx, entity).await? {
		if crate::api::tax::require_category_code(&moved, Some(&code)).is_err() {
			return Err(refused(
				"countryTaxCategories",
				"This budget uses its country's tax categories",
			));
		}
	}
	if entity.kind == "individual"
		&& (entity.fiscal_year_end_month, entity.fiscal_year_end_day)
			== default_fiscal_year_end(&entity.country_code, &entity.kind)
	{
		let (month, day) = default_fiscal_year_end(country, &entity.kind);
		moved.fiscal_year_end_month = month;
		moved.fiscal_year_end_day = day;
	}
	*entity = moved;
	Ok(())
}

/// Whether the budget holds books: a chart of accounts, journals, or
/// invoices with their own sales tax.
async fn keeps_books(tx: &impl Connection, entity: &Entity) -> Result<bool, ApiError> {
	Ok(LedgerAccount::query()
		.filter(|a| a.entity_id.eq(entity.id))
		.exists(tx)
		.await?
		|| Journal::query()
			.filter(|j| j.entity_id.eq(entity.id))
			.exists(tx)
			.await?
		|| Invoice::query()
			.filter(|i| i.entity_id.eq(entity.id))
			.exists(tx)
			.await?
		|| InvoiceProfile::query()
			.filter(|p| p.entity_id.eq(entity.id))
			.exists(tx)
			.await?)
}

/// Whether a budget reported together with this one would be in another
/// country. A person's return leaves out a business in another country
/// without saying so, and a company's report stops working.
async fn linked_elsewhere(
	tx: &impl Connection,
	entity: &Entity,
	country: &str,
) -> Result<bool, ApiError> {
	Ok(Entity::query()
		.filter(|e| {
			let mut linked = e.linked_personal_entity_id.eq(Some(entity.id));
			if let Some(personal) = entity.linked_personal_entity_id {
				linked = linked | e.id.eq(personal);
			}
			linked & e.country_code.ne(country.to_owned())
		})
		.exists(tx)
		.await?)
}

/// Every tax category code the budget's envelopes, entries and ledger
/// accounts hold, each once.
async fn tax_codes(tx: &impl Connection, entity: &Entity) -> Result<Vec<String>, ApiError> {
	let id = match tx.dialect() {
		Dialect::Postgres => "$1",
		Dialect::Sqlite => "?1",
	};
	let sql = format!(
		"SELECT \"tax_category_code\" FROM \"envelope\" \
		 WHERE \"entity_id\" = {id} AND \"tax_category_code\" IS NOT NULL \
		 UNION SELECT l.\"tax_category_code\" FROM \"transaction_line\" l \
		 JOIN \"transaction\" t ON t.\"id\" = l.\"transaction_id\" \
		 WHERE t.\"entity_id\" = {id} AND l.\"tax_category_code\" IS NOT NULL"
	);
	let rows = tx
		.fetch(Statement {
			sql,
			args: vec![Value::Uuid(entity.id.uuid())],
		})
		.await?;
	Ok(rows
		.into_iter()
		.filter_map(|row| match row.into_iter().next() {
			Some(Value::Text(code)) => Some(code),
			_ => None,
		})
		.collect())
}
