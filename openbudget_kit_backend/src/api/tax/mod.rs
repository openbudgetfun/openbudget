//! Tax profiles, line coding, reports, summaries, country reference,
//! deadlines and exports.
//!
//! Every handler authenticates, then proves the caller's role on the entity
//! before it reads or writes. Figures come from the rule packs in
//! `openbudget_core::tax`. The MCP tools and Money guide proposals go
//! through [`call`], so an assistant answer and a screen never differ and an
//! assistant write takes the same locks and checks as the app.

mod coding;
mod export;
mod fx;
mod lines;
mod profile;
mod reference;
mod report;
mod summary;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::response::Response;
use chrono::DateTime;
use chrono::NaiveDate;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_core::tax::pack::TaxRulePack;
use openbudget_core::tax::reference::country_name;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Id;
use openbudget_db::Statement;
use openbudget_db::Tx;
use serde_json::Value;
use serde_json::json;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;

pub use export::download;

/// Refuses a tax category code the entity's catalogue does not hold for its
/// kind, with the earlier server's messages. Household category and envelope
/// writes check their codes here, so the catalogue has one gate.
pub(in crate::api) fn require_category_code(entity: &Entity, code: Option<&str>) -> Result<()> {
	profile::require_code(entity, code)
}

/// The tax profile row saved for the entity's main tax country, for the
/// guide's brief.
pub(in crate::api) async fn saved_profile(
	db: &impl openbudget_db::Read,
	entity: &Entity,
) -> Result<Option<openbudget_db::TaxProfile>> {
	profile::for_main_country(db, entity).await
}

type User = Id<AuthAccount>;
type Result<T> = std::result::Result<T, ApiError>;

type PackFor = dyn Fn(TaxJurisdiction) -> Arc<dyn TaxRulePack> + Send + Sync;
type Clock = dyn Fn() -> DateTime<Utc> + Send + Sync;

/// The rule packs and the clock a request computes with. Production uses the
/// shipped packs and the wall clock; tests pass a fixed date or a fake pack
/// instead of changing a global.
#[derive(Clone)]
pub struct TaxEnv {
	pack_for: Arc<PackFor>,
	clock: Arc<Clock>,
}

impl Default for TaxEnv {
	fn default() -> Self {
		Self {
			pack_for: Arc::new(openbudget_core::tax::rules::pack_for),
			clock: Arc::new(Utc::now),
		}
	}
}

impl TaxEnv {
	#[cfg(test)]
	pub fn with(
		pack_for: impl Fn(TaxJurisdiction) -> Arc<dyn TaxRulePack> + Send + Sync + 'static,
		clock: impl Fn() -> DateTime<Utc> + Send + Sync + 'static,
	) -> Self {
		Self {
			pack_for: Arc::new(pack_for),
			clock: Arc::new(clock),
		}
	}

	fn pack(&self, jurisdiction: TaxJurisdiction) -> Arc<dyn TaxRulePack> {
		(self.pack_for)(jurisdiction)
	}

	fn now(&self) -> DateTime<Utc> {
		(self.clock)()
	}
}

/// Routes `/tax/{method}`. The caller is already authenticated.
pub async fn dispatch(
	state: &BackendState,
	user: User,
	fmt: WireFormat,
	method: &str,
	v: &Value,
) -> Result<Option<Response>> {
	let env = TaxEnv::default();
	let Some(out) = Box::pin(handle(state, &env, user, method, v)).await? else {
		return Ok(None);
	};
	Ok(Some(encode_response(fmt, &out)))
}

/// Runs one tax RPC and returns its camelCase JSON answer.
pub async fn handle(
	state: &BackendState,
	env: &TaxEnv,
	user: User,
	method: &str,
	v: &Value,
) -> Result<Option<Value>> {
	Ok(Some(match method {
		"getProfile" => profile::get(state, user, v).await?,
		"saveProfile" => profile::save(state, user, v).await?,
		"listCategories" => profile::list_categories(state, env, user, v).await?,
		"setEnvelopeTaxCategory" => coding::set_envelope(state, user, v).await?,
		"setLineTax" => coding::set_line(state, user, v).await?,
		"getReport" => Box::pin(report::get(state, env, user, v)).await?,
		"listDeadlines" => report::deadlines(state, env, user, v).await?,
		"getSummary" => Box::pin(summary::get(state, env, user, v)).await?,
		"getCountryReference" => reference::get(state, user, v).await?,
		"createExportLink" => Box::pin(export::create_link(state, env, user, v)).await?,
		_ => return Ok(None),
	}))
}

/// Runs one tax method for another surface (MCP tools, Money guide
/// proposals) with the production clock and rule packs.
pub async fn call(state: &BackendState, user: User, method: &str, v: &Value) -> Result<Value> {
	Box::pin(handle(state, &TaxEnv::default(), user, method, v))
		.await?
		.ok_or_else(|| ApiError::not_found(format!("Unknown tax method {method}")))
}

fn entity_id(v: &Value) -> Result<Id<Entity>> {
	parse_id(v["entityId"].as_str().unwrap_or_default(), "entityId")
}

/// An optional integer argument. A value of another type is refused rather
/// than read as absent.
fn optional_int(v: &Value, key: &str) -> Result<Option<i64>> {
	match &v[key] {
		Value::Null => Ok(None),
		value => value
			.as_i64()
			.map(Some)
			.ok_or_else(|| ApiError::validation(format!("{key} must be an integer"))),
	}
}

fn optional_str<'a>(v: &'a Value, key: &str) -> Result<Option<&'a str>> {
	match &v[key] {
		Value::Null => Ok(None),
		Value::String(s) => Ok(Some(s)),
		_ => Err(ApiError::validation(format!("{key} must be a string"))),
	}
}

fn optional_start_year(v: &Value) -> Result<Option<i32>> {
	optional_int(v, "startYear")?
		.map(|year| {
			i32::try_from(year).map_err(|_| ApiError::validation("startYear is out of range"))
		})
		.transpose()
}

/// The entity's main tax country is the only source of tax jurisdiction, and
/// there is none until someone has said where it pays tax.
fn require_jurisdiction(entity: &Entity) -> Result<TaxJurisdiction> {
	let country = entity.tax_country().ok_or_else(country_unknown)?;
	TaxJurisdiction::from_country_code(country).ok_or_else(|| {
		ApiError::validation(format!(
			"No tax rules are available for {country}. The entity country is the only source of tax jurisdiction."
		))
	})
}

/// The rule pack's jurisdiction for the entity's main tax country; `None`
/// for a country without a pack, and until someone has said.
fn jurisdiction_of(entity: &Entity) -> Option<TaxJurisdiction> {
	TaxJurisdiction::from_country_code(entity.tax_country()?)
}

/// Names on a report or summary the other countries the budget pays tax in.
/// The figures are the main country's alone, so whoever reads them, in the
/// app, an export or an assistant, learns they are not the whole tax.
async fn note_other_countries(tx: &Tx, entity: &Entity, view: &mut Value) -> Result<()> {
	let others: Vec<String> = crate::api::budget::tax_countries::rows(tx, entity)
		.await?
		.into_iter()
		.map(|row| row.country_code)
		.filter(|code| *code != entity.country_code)
		.collect();
	if !others.is_empty()
		&& let Some(caveats) = view.get_mut("caveats").and_then(Value::as_array_mut)
	{
		caveats.insert(
			0,
			json!({
				"id": "other_tax_countries",
				"text": format!(
					"These figures cover {} only. Not included: {}. OpenBudget does not work out tax there yet, so this is not all the tax that may be due.",
					country_name(&entity.country_code),
					others.iter().map(|code| country_name(code)).collect::<Vec<_>>().join(", "),
				),
				"grade": "primary",
				"sections": [],
				"keys": [],
				"recheckBy": null,
				"announced": false,
			}),
		);
	}
	view["otherTaxCountries"] = json!(others);
	Ok(())
}

/// Nobody has said where this budget pays tax.
fn country_unknown() -> ApiError {
	ApiError {
		reason: Some("taxCountryUnknown"),
		..ApiError::validation("Nobody has said where this budget pays tax yet")
	}
}

fn require_writable(entity: Entity) -> Result<Entity> {
	if entity.archived_at.is_some() {
		return Err(ApiError::validation(
			"An archived entity rejects tax changes",
		));
	}
	Ok(entity)
}

fn rules_unavailable(message: impl Into<String>) -> ApiError {
	ApiError {
		code: "TaxRulesUnavailableException",
		..ApiError::validation(message)
	}
}

fn entity_kind(entity: &Entity) -> Result<openbudget_core::tax::model::EntityKind> {
	openbudget_core::tax::model::EntityKind::parse(&entity.kind)
		.ok_or_else(|| ApiError::validation(format!("Unknown entity kind {}", entity.kind)))
}

/// The entity's own calendar day now, in its IANA time zone.
fn entity_today(entity: &Entity, now: DateTime<Utc>) -> Result<NaiveDate> {
	let zoned = jiff::Timestamp::from_second(now.timestamp())
		.and_then(|t| t.in_tz(&entity.time_zone))
		.map_err(|_| ApiError::validation("Unknown IANA time zone"))?;
	NaiveDate::from_ymd_opt(
		zoned.year().into(),
		zoned.month() as u32,
		zoned.day() as u32,
	)
	.ok_or_else(|| ApiError::validation("Unknown IANA time zone"))
}

fn midnight(day: NaiveDate) -> DateTime<Utc> {
	day.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc()
}

/// Locks the entity row inside `tx` in the order the register uses, then
/// proves `user` still holds `level` on it. SQLite serialises writers, so
/// reserving its write lock first stops a snapshot from going stale.
async fn lock_entity(tx: &Tx, user: User, id: Id<Entity>, level: RoleLevel) -> Result<Entity> {
	if tx.dialect() == Dialect::Sqlite {
		tx.execute(Statement {
			sql: "UPDATE entity SET sort_order=sort_order WHERE 0".into(),
			args: vec![],
		})
		.await?;
	} else {
		tx.execute(Statement {
			sql: "SELECT id FROM entity WHERE id=$1 FOR UPDATE".into(),
			args: vec![openbudget_db::Value::Uuid(id.uuid())],
		})
		.await?;
	}
	let entity = Entity::query()
		.filter(|e| e.id.eq(id))
		.first(tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Budget not found."))?;
	if !crate::api::state::budget_granted(id) {
		return Err(crate::api::state::outside_reach());
	}
	if entity.owner_id != user
		&& !EntityMember::query()
			.filter(|m| m.user_id.eq(user) & m.entity_id.eq(id))
			.first(tx)
			.await?
			.is_some_and(|m| level.granted_to_member(&m.role))
	{
		return Err(ApiError::forbidden("Access denied."));
	}
	Ok(entity)
}
