//! Tax profiles and the catalogue a book is coded against.
//!
//! A profile belongs to one of the budget's tax countries, and the one read
//! here is the main country's. It is always rewritten from the entity: its
//! main tax country is the only source of jurisdiction and its kind the only
//! source of entity kind, so a forged or stale identity in the JSON never
//! reaches a report.

use std::collections::HashMap;

use openbudget_core::tax::model::EntityKind;
use openbudget_core::tax::model::TaxCategory;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_core::tax::profile::TaxProfile;
use openbudget_core::tax::universal::is_universal_category_code;
use openbudget_core::tax::universal::universal_categories_for;
use openbudget_core::tax::universal::universal_category;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Id;
use openbudget_db::NewTaxProfile;
use openbudget_db::Read;
use openbudget_db::TaxProfile as TaxProfileRow;
use openbudget_db::Tx;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::Result;
use super::TaxEnv;
use super::User;
use super::entity_id;
use super::entity_kind;
use super::jurisdiction_of;
use super::lock_entity;
use super::require_jurisdiction;
use super::require_writable;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

/// A stored row and the profile parsed from it in canonical form.
pub(super) struct Stored {
	pub row: TaxProfileRow,
	pub profile: TaxProfile,
}

impl Stored {
	pub fn view(&self) -> Value {
		json!({
			"id": self.row.id.to_string(),
			"entityId": self.row.entity_id.to_string(),
			"profileJson": self.profile.to_json_string(),
			"createdAt": self.row.created_at.to_rfc3339(),
			"updatedAt": self.row.updated_at.to_rfc3339(),
		})
	}
}

pub(super) async fn get(state: &BackendState, user: User, v: &Value) -> Result<Value> {
	let id = entity_id(v)?;
	let (entity, _) = state.require_entity(user, id, RoleLevel::Viewer).await?;
	if entity.tax_country().is_none() {
		return Ok(Value::Null);
	}
	require_jurisdiction(&entity)?;
	Ok(match load(&state.db, &entity).await? {
		Some(stored) => stored.view(),
		None => Value::Null,
	})
}

pub(super) async fn save(state: &BackendState, user: User, v: &Value) -> Result<Value> {
	let id = entity_id(v)?;
	state.require_entity(user, id, RoleLevel::Books).await?;
	let jurisdiction = v["jurisdiction"].as_str().unwrap_or_default();
	let kind = v["entityKind"].as_str().unwrap_or_default();
	let raw = v["profileJson"].as_str().unwrap_or_default();
	let tx = state.db.begin().await?;
	let mut entity = require_writable(lock_entity(&tx, user, id, RoleLevel::Books).await?)?;
	// Saving a country's tax details says the budget pays tax there: the only
	// way a released app has to say so.
	crate::api::budget::tax_countries::confirm(&tx, &mut entity).await?;
	require_jurisdiction(&entity)?;
	require_parameters(&entity, jurisdiction, kind)?;
	require_linked_entity(&tx, user, &entity).await?;
	let profile = parse_canonical(&entity, raw)?;
	let encoded = profile.to_json_string();
	let country = entity.country_code.to_uppercase();
	let row = match for_main_country(&tx, &entity).await? {
		Some(mut row) => {
			row.country_code = Some(country);
			row.profile_json = encoded;
			row.save(&tx).await?;
			row
		}
		None => {
			NewTaxProfile {
				entity_id: id,
				country_code: Some(country),
				profile_json: encoded,
			}
			.insert(&tx)
			.await?
		}
	};
	tx.commit().await?;
	state.invalidate_entity(id);
	Ok(Stored { row, profile }.view())
}

pub(super) async fn list_categories(
	state: &BackendState,
	env: &TaxEnv,
	user: User,
	v: &Value,
) -> Result<Value> {
	let id = entity_id(v)?;
	let (entity, _) = state.require_entity(user, id, RoleLevel::Viewer).await?;
	let kind = entity_kind(&entity)?;
	let Some(jurisdiction) = jurisdiction_of(&entity) else {
		return Ok(Value::Array(
			universal_categories_for(kind)
				.iter()
				.map(category_view)
				.collect(),
		));
	};
	require(&state.db, &entity).await?;
	let pack = env.pack(jurisdiction);
	Ok(Value::Array(
		pack.categories_for(kind)
			.iter()
			.map(category_view)
			.collect(),
	))
}

fn category_view(category: &TaxCategory) -> Value {
	json!({
		"code": category.code,
		"label": category.label,
		"kind": category.kind.name(),
		"reportReference": category.report_reference,
		"description": category.description,
	})
}

/// The stored profile, or not found: coding and reports need one.
pub(super) async fn require(db: &impl Read, entity: &Entity) -> Result<Stored> {
	load(db, entity)
		.await?
		.ok_or_else(|| ApiError::not_found("Tax profile not found for this entity"))
}

pub(super) async fn load(db: &impl Read, entity: &Entity) -> Result<Option<Stored>> {
	require_jurisdiction(entity)?;
	let row = for_main_country(db, entity).await?;
	row.map(|row| stored(entity, row)).transpose()
}

/// The row saved for the entity's main tax country, if any.
pub(super) async fn for_main_country(db: &impl Read, entity: &Entity) -> Result<Option<TaxProfileRow>> {
	Ok(TaxProfileRow::query()
		.filter(|t| t.entity_id.eq(entity.id))
		.all(db)
		.await?
		.into_iter()
		.find(|row| is_for_main_country(row, entity)))
}

/// Whether `row` answers for the entity's main tax country. A row without a
/// country came from an earlier release, which only knew that one.
fn is_for_main_country(row: &TaxProfileRow, entity: &Entity) -> bool {
	row.country_code
		.as_deref()
		.is_none_or(|country| country.eq_ignore_ascii_case(&entity.country_code))
}

/// Profiles for `entities`, keyed by entity. One query for all of them.
pub(super) async fn load_many(
	tx: &Tx,
	entities: &[&Entity],
) -> Result<HashMap<Id<Entity>, Stored>> {
	if entities.is_empty() {
		return Ok(HashMap::new());
	}
	let ids = entities.iter().map(|e| e.id).collect::<Vec<_>>();
	let by_id = entities
		.iter()
		.map(|e| (e.id, *e))
		.collect::<HashMap<_, _>>();
	let mut out = HashMap::new();
	for row in TaxProfileRow::query()
		.filter(|t| t.entity_id.in_list(ids))
		.all(tx)
		.await?
	{
		if let Some(entity) = by_id.get(&row.entity_id)
			&& is_for_main_country(&row, entity)
		{
			out.insert(row.entity_id, stored(entity, row)?);
		}
	}
	Ok(out)
}

fn stored(entity: &Entity, row: TaxProfileRow) -> Result<Stored> {
	require_jurisdiction(entity)?;
	let profile = parse_canonical(entity, &row.profile_json)?;
	Ok(Stored { row, profile })
}

fn require_parameters(entity: &Entity, jurisdiction: &str, kind: &str) -> Result<()> {
	if jurisdiction.trim().to_uppercase() != entity.country_code.to_uppercase() {
		return Err(ApiError::validation(format!(
			"The entity is in {}, not {jurisdiction}. Its country is the only source of tax jurisdiction.",
			entity.country_code
		)));
	}
	if kind.trim() != entity.kind {
		return Err(ApiError::validation(format!(
			"The entity is {}, not {kind}. Its kind is the only source of tax entity kind.",
			entity.kind
		)));
	}
	Ok(())
}

/// A sole trader or company may name the personal books its owner reports
/// through. Only the owner of those books may link them.
async fn require_linked_entity(tx: &Tx, user: User, entity: &Entity) -> Result<()> {
	let Some(linked_id) = entity.linked_personal_entity_id else {
		return Ok(());
	};
	if entity.kind == EntityKind::Individual.name() {
		return Err(ApiError::validation(
			"An individual entity cannot link another personal entity.",
		));
	}
	let linked = Entity::query()
		.filter(|e| e.id.eq(linked_id))
		.first(tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Budget not found."))?;
	if !crate::api::state::budget_granted(linked_id) {
		return Err(crate::api::state::outside_reach());
	}
	if linked.owner_id != user {
		let member = EntityMember::query()
			.filter(|m| m.entity_id.eq(linked_id) & m.user_id.eq(user))
			.first(tx)
			.await?;
		return Err(match member {
			Some(_) => ApiError::forbidden("Your role on this budget does not allow this action."),
			None => ApiError::forbidden("You do not have access to this budget."),
		});
	}
	if linked.kind != EntityKind::Individual.name() {
		return Err(ApiError::validation(
			"The linked entity must be a personal entity.",
		));
	}
	if linked.country_code != entity.country_code {
		return Err(ApiError::validation(
			"The linked personal entity must be in the same country.",
		));
	}
	Ok(())
}

/// Parses `raw` after forcing the entity's identity into it.
pub(super) fn parse_canonical(entity: &Entity, raw: &str) -> Result<TaxProfile> {
	let decoded = decode_object(raw)?;
	let jurisdiction = require_jurisdiction(entity)?;
	let canonical = canonical_map(decoded, entity);
	TaxProfile::from_json_for(jurisdiction, &canonical)
		.map_err(|error| ApiError::validation(format!("The tax profile is not valid: {}", error.0)))
}

fn canonical_map(mut map: Map<String, Value>, entity: &Entity) -> Map<String, Value> {
	let country = entity.country_code.to_uppercase();
	map.insert("jurisdiction".into(), json!(country));
	map.insert("entityKind".into(), json!(entity.kind));
	if country == "GB" {
		map.insert(
			"accountingPeriodEndMonth".into(),
			json!(entity.fiscal_year_end_month),
		);
		map.insert(
			"accountingPeriodEndDay".into(),
			json!(entity.fiscal_year_end_day),
		);
	} else {
		map.remove("accountingPeriodEndMonth");
		map.remove("accountingPeriodEndDay");
	}
	map
}

fn decode_object(raw: &str) -> Result<Map<String, Value>> {
	let decoded: Value = serde_json::from_str(raw)
		.map_err(|error| ApiError::validation(format!("profileJson is not valid JSON: {error}")))?;
	match decoded {
		Value::Object(map) => Ok(map),
		_ => Err(ApiError::validation("profileJson must be a JSON object.")),
	}
}

/// Trims a code; blank means none.
pub(super) fn normalise(raw: Option<&str>) -> Option<String> {
	raw.map(str::trim)
		.filter(|code| !code.is_empty())
		.map(str::to_owned)
}

/// Refuses a code the entity's catalogue does not hold for its kind.
///
/// This guards what is stored, so it goes by the budget's country whether or
/// not anyone has said they pay tax there: an entry already tagged can be
/// saved again. What a person is offered comes from [`list_categories`].
pub(super) fn require_code(entity: &Entity, code: Option<&str>) -> Result<()> {
	let Some(code) = normalise(code) else {
		return Ok(());
	};
	let kind = super::entity_kind(entity)?;
	if is_universal_category_code(&code) {
		if !universal_category(&code).is_some_and(|c| c.applies_to(kind)) {
			return Err(ApiError::validation(format!(
				"Unknown universal tax category \"{code}\" for {} books",
				kind.name()
			)));
		}
		return Ok(());
	}
	let Some(jurisdiction) = TaxJurisdiction::from_country_code(&entity.country_code) else {
		return Err(ApiError::validation(format!(
			"No tax catalog exists for {}",
			entity.country_code
		)));
	};
	if !openbudget_core::tax::rules::catalogue_category(jurisdiction, &code)
		.is_some_and(|c| c.applies_to(kind))
	{
		return Err(ApiError::validation(format!(
			"Unknown {} tax category \"{code}\" for {} books",
			jurisdiction.country_code(),
			kind.name()
		)));
	}
	Ok(())
}
