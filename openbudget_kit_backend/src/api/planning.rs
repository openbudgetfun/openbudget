//! Planning, Goals, Purchase Planners, Preferences, Imagine Future, Notices &
//! Fines, Tax Reports, Wallets, and Institutions native LeptosKit API endpoints.

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::Datelike;
use chrono::Utc;
use openbudget_core::tax::TaxCategoryTotals;
use openbudget_core::tax::TaxProfileConfig;
use openbudget_core::tax::compute_tax_report;
use openbudget_db::Entity;
use openbudget_db::NewTaxProfile;
use openbudget_db::TaxProfile;
use serde_json::Value;
use serde_json::json;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;

mod service;
mod guide;
pub use guide::apply_planning_proposal;
pub use guide::guide_call;
pub use guide::guide_names;
mod notices;
mod goals;
mod purchase;
mod imagine;
mod baseline;
mod prices;
mod preferences;
#[cfg(test)]
mod tests;

pub use notices::Reminder;
pub use notices::spawn_background;

pub async fn dispatch(
	state: &BackendState,
	endpoint: &str,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Option<Response>, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user_id = state.authenticate(headers).await?;
	let db = &state.db;
	let v: Value = decode_body(headers, body)?;

	match (endpoint, method) {
		("goal" | "imagine" | "purchase" | "notice", _) => {
			let result = Box::pin(service::call(state, user_id, endpoint, method, &v)).await?;
			Ok(Some(encode_response(fmt, &result)))
		}
		// ---- TAX ----
		("tax", "getProfile") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let row = TaxProfile::query().filter(|t| t.entity_id.eq(eid)).first(db).await?;
			let out = row.map(|r| json!({ "entityId": r.entity_id.to_string(), "profileJson": r.profile_json }));
			Ok(Some(encode_response(fmt, &out)))
		}
		("tax", "saveProfile") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Books).await?;
			let profile_json = v.get("profileJson").and_then(Value::as_str).unwrap_or("{}").to_owned();
			let row = if let Some(mut existing) = TaxProfile::query().filter(|t| t.entity_id.eq(eid)).first(db).await? {
				existing.profile_json = profile_json;
				existing.save(db).await?;
				existing
			} else {
				NewTaxProfile { entity_id: eid, profile_json }.insert(db).await?
			};
			Ok(Some(encode_response(fmt, &json!({ "entityId": row.entity_id.to_string(), "profileJson": row.profile_json }))))
		}
		("tax", "getReport") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let start_year = v.get("startYear").and_then(Value::as_i64).map(|x| x as i32).unwrap_or_else(|| Utc::now().year());
			let (profile_row, tax_groups) = tokio::try_join!(
				TaxProfile::query().filter(|t| t.entity_id.eq(eid)).first(db),
				crate::api::sql_agg::tax_category_line_totals(db, eid),
			)?;
			let mut cfg: TaxProfileConfig = profile_row
				.and_then(|r| serde_json::from_str(&r.profile_json).ok())
				.unwrap_or_default();
			cfg.jurisdiction = entity.country_code.clone();
			cfg.entity_kind = entity.kind.clone();

			let mut totals = TaxCategoryTotals::default();
			for (code_opt, pos_sum, abs_sum, row_count) in tax_groups {
				match code_opt.as_deref() {
					Some(c) if c.contains("employment") || c.contains("salary") => totals.employment_income_minor += pos_sum,
					Some(c) if c.contains("revenue") || c.contains("turnover") || c.contains("income") => totals.self_employment_income_minor += pos_sum,
					Some(c) if c.contains("expense") => totals.self_employment_expenses_minor += abs_sum,
					Some(c) if c.contains("interest") => totals.savings_interest_minor += pos_sum,
					Some(c) if c.contains("dividend") => totals.dividend_income_minor += pos_sum,
					Some(c) if c.contains("pension") => totals.pension_contributions_minor += abs_sum,
					Some(c) if c.contains("rent") => totals.annual_rent_paid_minor += abs_sum,
					Some(c) if c.contains("tax_paid") => totals.tax_already_paid_minor += abs_sum,
					None => totals.uncategorized_count += row_count,
					_ => {}
				}
			}
			let report = compute_tax_report(&cfg, &entity.base_currency_code, start_year, &totals);
			Ok(Some(encode_response(fmt, &report)))
		}
		// ---- INSTITUTIONS ----
		("institution", "search" | "list") => {
			Ok(Some(
				crate::api::institutions::handle(state, fmt, &v).await?,
			))
		}
		_ => Ok(None),
	}
}
