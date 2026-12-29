//! The guide's four tax reads, through the same tax methods the app calls
//! (`api::tax::call`), so an answer in chat and the tax screen agree.
//!
//! On top of the figures each result carries the guidance block (rule
//! version, maturity, perimeter), and a report or summary that lists the
//! authority pages behind it names itself with `citeAs` so the reply can
//! cite it. A country without a rule pack gets the universal answer, and so
//! does a budget nobody has said a tax country for, with a note to ask.

use leptoskit_auth::Account as AuthAccount;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_db::Entity;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;

use super::guidance;
use super::jurisdiction;
use super::jurisdiction::EntityShape;
use super::jurisdiction::Jurisdiction;
use crate::api::budget::tax_countries;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

/// The tool names this module answers.
pub const TOOLS: [&str; 4] = ["get_tax_report", "get_tax_summary", "get_tax_calendar", "list_tax_categories"];

/// The calendar lists at most this many upcoming deadlines.
const CALENDAR_LIMIT: usize = 10;

/// Runs one of [`TOOLS`] for `user` on the budget in `args.entityId`.
///
/// # Errors
///
/// Whatever the tax method refuses with, including not found for a budget
/// the caller cannot see.
pub async fn call(state: &BackendState, user: Id<AuthAccount>, name: &str, args: &Value) -> Result<Value, ApiError> {
	let raw = args.get("entityId").and_then(Value::as_str).unwrap_or_default();
	let id = crate::api::state::parse_id::<Entity>(raw, "entityId")?;
	let (entity, _) = state.require_entity(user, id, RoleLevel::Viewer).await?;
	// Empty until someone has said: every branch below is then universal and
	// its guidance says to ask.
	let country = entity.tax_country().unwrap_or_default();
	let pack = Jurisdiction::from_country_code(country);
	let input = tax_input(name, &entity, args);
	match name {
		"get_tax_report" => {
			let Some(_) = pack else {
				return Ok(json!({
					"jurisdictionState": "universal",
					"use": "get_tax_summary",
					"note": if country.is_empty() {
						guidance::ASK_TAX_COUNTRY
					} else {
						"No rule pack serves this country. Read get_tax_summary for the country-neutral totals."
					},
					"guidance": today_block(state, &entity).await?,
				}));
			};
			let mut out = Box::pin(crate::api::tax::call(state, user, "getReport", &input)).await?;
			let block = guidance::block(
				country,
				out.get("rulesVersion").and_then(Value::as_str),
				out.get("maturity").and_then(Value::as_str),
				several(&out),
			);
			finish(&mut out, block, "report");
			Ok(out)
		}
		"get_tax_summary" => {
			let mut out = Box::pin(crate::api::tax::call(state, user, "getSummary", &input)).await?;
			let rules_version = out.get("rulesVersion").and_then(Value::as_str).map(str::to_owned);
			let block = guidance::block(country, rules_version.as_deref(), None, several(&out));
			// The summary's figures follow the pack's rule set for its year,
			// so its sources are that rule set's; a universal summary has
			// no pack and nothing to cite.
			let start_year = out.get("startYear").and_then(Value::as_i64).and_then(|y| i32::try_from(y).ok());
			if let (Some(_), Some(year), Some(jurisdiction)) =
				(rules_version, start_year, TaxJurisdiction::from_country_code(country))
				&& let Ok(rule_set) = openbudget_core::tax::rules::pack_for(jurisdiction).rule_set(year)
				&& let Some(object) = out.as_object_mut()
			{
				object.insert("sources".into(), json!(rule_set.sources));
			}
			// A country without a rule pack gets the dated reference the tax
			// screen shows beside its totals: public research, never advice.
			if !country.is_empty() && out.get("isUniversal").and_then(Value::as_bool) == Some(true) {
				let found = Box::pin(crate::api::tax::call(state, user, "getCountryReference", &input)).await?;
				if found["status"] == "found" {
					out["countryReference"] = found["reference"].clone();
				}
			}
			finish(&mut out, block, "summary");
			Ok(out)
		}
		"get_tax_calendar" => {
			let block = today_block(state, &entity).await?;
			if pack.is_none() {
				let shape = EntityShape::from(&entity);
				let year_end = jurisdiction::current_period(&shape, super::clock::now(state)).map(|p| p.last_day.to_string()).ok();
				return Ok(json!({
					"jurisdictionState": "universal",
					"deadlines": [],
					"taxYearEnd": year_end,
					"guidance": block,
				}));
			}
			let out = crate::api::tax::call(state, user, "listDeadlines", &input).await?;
			let deadlines: Vec<Value> = out.as_array().map(|d| d.iter().take(CALENDAR_LIMIT).cloned().collect()).unwrap_or_default();
			Ok(json!({
				"jurisdictionState": block["jurisdictionState"].clone(),
				"deadlines": deadlines,
				"guidance": block,
			}))
		}
		_ => {
			let out = categories(state, user, &entity).await?;
			Ok(json!({"categories": out, "guidance": today_block(state, &entity).await?}))
		}
	}
}

/// The tax category codes `entity` has. While nobody has said where it pays
/// tax, or no rule pack serves that country, those are the universal ones.
async fn categories(state: &BackendState, user: Id<AuthAccount>, entity: &Entity) -> Result<Value, ApiError> {
	let country = entity.tax_country().unwrap_or_default();
	if Jurisdiction::from_country_code(country).is_some()
		&& crate::api::tax::saved_profile(&state.db, entity).await?.is_none()
	{
		return Err(ApiError::validation(guidance::NO_TAX_PROFILE));
	}
	let input = json!({"entityId": entity.id.to_string()});
	Box::pin(crate::api::tax::call(state, user, "listCategories", &input)).await
}

/// Refuses a tax category code that `list_tax_categories` does not give for
/// the budget, naming the ones it does. A model that is not told makes one up.
///
/// # Errors
///
/// `ValidationException` for an unknown code or a budget with no tax profile,
/// and whatever a budget the caller cannot read answers.
pub async fn require_category(
	state: &BackendState,
	user: Id<AuthAccount>,
	entity: Id<Entity>,
	code: &str,
) -> Result<(), ApiError> {
	let (entity, _) = state.require_entity(user, entity, RoleLevel::Viewer).await?;
	let listed = categories(state, user, &entity).await?;
	let codes: Vec<&str> = listed
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|category| category["code"].as_str())
		.collect();
	if codes.contains(&code.trim()) {
		return Ok(());
	}
	let ask = match entity.tax_country() {
		None => format!(" {}", guidance::ASK_TAX_COUNTRY),
		Some(_) => String::new(),
	};
	Err(ApiError::validation(format!(
		"Unknown tax category \"{code}\". This budget has these: {}.{ask}",
		codes.join(", "),
	)))
}

/// The tax method's input: the budget, and for a report or summary the
/// tax year the model asked about (`startYear`, or the older `taxYear`).
fn tax_input(name: &str, entity: &Entity, args: &Value) -> Value {
	let mut input = json!({"entityId": entity.id.to_string()});
	if matches!(name, "get_tax_report" | "get_tax_summary")
		&& let Some(year) = args.get("startYear").or_else(|| args.get("taxYear")).filter(|v| !v.is_null())
	{
		input["startYear"] = year.clone();
	}
	input
}

/// Whether a report or summary names other countries the budget pays tax in.
fn several(view: &Value) -> bool {
	view["otherTaxCountries"].as_array().is_some_and(|others| !others.is_empty())
}

/// The guidance block for the tax year today falls in.
async fn today_block(state: &BackendState, entity: &Entity) -> Result<Value, ApiError> {
	let cross_border = tax_countries::rows(&state.db, entity).await?.len() > 1;
	let shape = EntityShape::from(entity);
	let year = jurisdiction::start_year_for(&shape, super::clock::now(state)).ok();
	Ok(guidance::block(
		shape.country_code,
		year.and_then(|y| guidance::rules_version_for(shape.country_code, y)).as_deref(),
		None,
		cross_border,
	))
}

/// Adds the guidance block and, when the result lists sources, the key a
/// reply cites it by (`report-2026`, `summary-2026`).
fn finish(out: &mut Value, block: Value, prefix: &str) {
	let Some(object) = out.as_object_mut() else { return };
	object.insert("guidance".into(), block);
	let has_sources = object.get("sources").and_then(Value::as_array).is_some_and(|s| !s.is_empty());
	if let (true, Some(year)) = (has_sources, object.get("startYear").and_then(Value::as_i64)) {
		object.insert("citeAs".into(), json!(format!("{prefix}-{year}")));
	}
}
