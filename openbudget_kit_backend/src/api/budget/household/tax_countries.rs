//! Where a budget pays tax: one country, several, or not said yet.
//!
//! The owner says which countries and, where asked, how: `resident`, or
//! `liable` without being resident. Nothing here works out residence. The
//! first is the main country and is always the budget's own `country_code`;
//! `Entity::tax_country` answers `None` until someone has said, and every tax
//! feature reads that rather than the code alone.
//!
//! Where someone pays tax is personal: messages here name no country, so
//! none reaches a log.

use std::collections::HashSet;

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Connection;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewTaxCountry;
use openbudget_db::Read;
use openbudget_db::TaxCountry;
use openbudget_db::Timestamp;
use serde::Serialize;
use serde_json::Value;

use super::access;
use super::args::Args;
use super::clock;
use super::country;
use super::locks;
use crate::api::budget::EntityWire;
use crate::api::budget::entity_json;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

/// More than anyone's own tax affairs need, so a request stays small.
const MOST: usize = 20;

/// How someone is taxed in a country.
const BASES: [&str; 2] = ["resident", "liable"];

/// One country as the owner gave it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Answer {
	country_code: String,
	basis: Option<String>,
	starts_on: Option<Timestamp>,
	ends_on: Option<Timestamp>,
}

/// One saved country on the wire.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CountryWire {
	id: String,
	country_code: String,
	basis: Option<String>,
	starts_on: Option<String>,
	ends_on: Option<String>,
	is_main: bool,
}

/// The countries, main one first, with the budget they belong to. None means
/// nobody has said yet.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CountriesWire {
	entity: EntityWire,
	countries: Vec<CountryWire>,
}

impl CountriesWire {
	fn new(entity: &Entity, rows: &[TaxCountry]) -> Self {
		Self {
			entity: entity_json(entity),
			countries: rows
				.iter()
				.map(|row| CountryWire {
					id: row.id.to_string(),
					country_code: row.country_code.clone(),
					basis: row.basis.clone(),
					starts_on: row.starts_on.map(clock::iso),
					ends_on: row.ends_on.map(clock::iso),
					is_main: row.country_code == entity.country_code,
				})
				.collect(),
		}
	}
}

/// The countries in `args[key]`, or `None` when the caller sent no list.
/// Each is one OpenBudget serves, and named once.
pub(super) fn parse(args: &Args<'_>, key: &str) -> Result<Option<Vec<Answer>>, ApiError> {
	let Some(value) = args.value(key) else {
		return Ok(None);
	};
	let Value::Array(items) = value else {
		return Err(ApiError::validation(format!("{key} has the wrong type")));
	};
	if items.len() > MOST {
		return Err(ApiError::validation(format!("{key} holds at most {MOST} countries")));
	}
	let mut seen = HashSet::new();
	items
		.iter()
		.map(|item| {
			let item = Args(item);
			let country_code = country::require_served(item.str("countryCode")?)?;
			if !seen.insert(country_code.clone()) {
				return Err(ApiError::validation("Each tax country is listed once"));
			}
			let basis = item.opt_str("basis")?;
			if basis.is_some_and(|basis| !BASES.contains(&basis)) {
				return Err(ApiError::validation("Unknown tax basis"));
			}
			let (starts_on, ends_on) = (item.opt_date("startsOn")?, item.opt_date("endsOn")?);
			if starts_on.zip(ends_on).is_some_and(|(start, end)| end < start) {
				return Err(ApiError::validation("A tax country ends after it starts"));
			}
			Ok(Answer {
				country_code,
				basis: basis.map(str::to_owned),
				starts_on,
				ends_on,
			})
		})
		.collect::<Result<_, _>>()
		.map(Some)
}

/// The saved countries of `entity`, its main one first; none until someone
/// has said.
pub(in crate::api) async fn rows(conn: &impl Read, entity: &Entity) -> Result<Vec<TaxCountry>, ApiError> {
	if entity.tax_country().is_none() {
		return Ok(Vec::new());
	}
	let mut rows = TaxCountry::query()
		.filter(|c| c.entity_id.eq(entity.id))
		.all(conn)
		.await?;
	rows.sort_by_key(|row| (row.country_code != entity.country_code, row.created_at, row.id.uuid()));
	Ok(rows)
}

/// Saves the countries of a new budget in the transaction that creates it.
/// An empty list leaves it not said.
pub(super) async fn create(tx: &impl Connection, entity: &mut Entity, answers: &[Answer]) -> Result<(), ApiError> {
	let Some(main) = answers.first() else {
		return Ok(());
	};
	if main.country_code != entity.country_code {
		return Err(ApiError::validation("The first tax country is the budget's own"));
	}
	replace(tx, entity, answers).await
}

/// Records that `entity` pays tax in its own country. Saving that country's
/// tax details says so, and a released app has no other way to.
pub(in crate::api) async fn confirm(tx: &impl Connection, entity: &mut Entity) -> Result<(), ApiError> {
	if entity.tax_country_known {
		return Ok(());
	}
	let main = Answer {
		country_code: entity.country_code.clone(),
		basis: None,
		starts_on: None,
		ends_on: None,
	};
	replace(tx, entity, &[main]).await
}

/// Follows a corrected country: where the budget's main country was `old`,
/// it is now the entity's own, and `old` is gone from the list.
pub(super) async fn corrected(tx: &impl Connection, entity: &Entity, old: &str) -> Result<(), ApiError> {
	if !entity.tax_country_known {
		return Ok(());
	}
	let rows = TaxCountry::query()
		.filter(|c| c.entity_id.eq(entity.id))
		.all(tx)
		.await?;
	let listed = rows.iter().any(|row| row.country_code == entity.country_code);
	for row in rows {
		if row.country_code == old {
			row.destroy(tx).await?;
		}
	}
	if !listed {
		new_row(entity, entity.country_code.clone(), None, None, None).insert(tx).await?;
	}
	Ok(())
}

fn new_row(
	entity: &Entity,
	country_code: String,
	basis: Option<String>,
	starts_on: Option<Timestamp>,
	ends_on: Option<Timestamp>,
) -> NewTaxCountry {
	NewTaxCountry {
		entity_id: entity.id,
		country_code,
		basis,
		starts_on,
		ends_on,
	}
}

/// Makes the saved countries exactly `answers`, whose first is the entity's
/// own country. A country that stays keeps its row. Tax details saved for one
/// that goes stay with the budget, in case it comes back.
async fn replace(tx: &impl Connection, entity: &mut Entity, answers: &[Answer]) -> Result<(), ApiError> {
	let mut saved = TaxCountry::query()
		.filter(|c| c.entity_id.eq(entity.id))
		.all(tx)
		.await?;
	for answer in answers {
		let Some(index) = saved.iter().position(|row| row.country_code == answer.country_code) else {
			let answer = answer.clone();
			new_row(entity, answer.country_code, answer.basis, answer.starts_on, answer.ends_on)
				.insert(tx)
				.await?;
			continue;
		};
		let mut row = saved.swap_remove(index);
		if (&row.basis, row.starts_on, row.ends_on) != (&answer.basis, answer.starts_on, answer.ends_on) {
			row.basis.clone_from(&answer.basis);
			row.starts_on = answer.starts_on;
			row.ends_on = answer.ends_on;
			row.save(tx).await?;
		}
	}
	for row in saved {
		row.destroy(tx).await?;
	}
	if !entity.tax_country_known {
		entity.tax_country_known = true;
		entity.save(tx).await?;
	}
	Ok(())
}

pub(super) async fn list(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<CountriesWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let (entity, _) = access::require(state, user_id, entity_id, RoleLevel::Viewer).await?;
	let rows = rows(&state.db, &entity).await?;
	Ok(CountriesWire::new(&entity, &rows))
}

/// Saves where the budget pays tax, the main country first. A new main
/// country moves the budget to it, which is refused while something saved
/// still depends on the old one.
pub(super) async fn save(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<CountriesWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	access::require(state, user_id, entity_id, RoleLevel::Owner).await?;
	let answers = parse(args, "countries")?.unwrap_or_default();
	let Some(main) = answers.first() else {
		return Err(ApiError::validation("Name at least one tax country"));
	};
	let saved = state
		.db
		.transaction(async |tx| {
			// For update, so nothing that depends on the country lands
			// between the checks and the move.
			let owner = locks::Actor::User(user_id, RoleLevel::Owner);
			let mut entity = locks::entity(tx, entity_id, locks::Mode::Update, owner).await?;
			if entity.archived_at.is_some() {
				return Err(ApiError::validation("An archived entity rejects tax changes"));
			}
			if main.country_code != entity.country_code {
				country::change(tx, &mut entity, &main.country_code).await?;
				entity.save(tx).await?;
			}
			replace(tx, &mut entity, &answers).await?;
			let rows = rows(tx, &entity).await?;
			Ok::<_, ApiError>(CountriesWire::new(&entity, &rows))
		})
		.await?;
	state.invalidate_entity(entity_id);
	Ok(saved)
}

/// Saves an answer as its owner, for tests of what other modules then say.
#[cfg(test)]
pub(in crate::api) async fn answer(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity: Id<Entity>,
	countries: Value,
) {
	let args = serde_json::json!({"entityId": entity.to_string(), "countries": countries});
	if let Err(error) = save(state, user_id, &Args(&args)).await {
		panic!("{}: {}", error.code, error.message);
	}
}
