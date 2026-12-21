//! One country's dated reference material for the tax screen of a budget
//! whose country has no rule pack.
//!
//! The country always comes from the budget, so a caller sees the
//! material for the books it may read and cannot ask about another. It is
//! a separate call from the summary because the screen shows it while the
//! summary loads and after a summary fails, and it does not change with
//! the year.

use openbudget_core::tax::reference::reference;
use serde_json::Value;
use serde_json::json;

use super::Result;
use super::User;
use super::entity_id;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

/// `{entityId, countryCode, status, reference}`. `status` is `found` with
/// the material, or `none` with a null `reference` for a country the
/// research does not cover, each rule-pack country among them.
pub(super) async fn get(state: &BackendState, user: User, v: &Value) -> Result<Value> {
	let id = entity_id(v)?;
	let (entity, _) = state.require_entity(user, id, RoleLevel::Viewer).await?;
	let found = reference(&entity.country_code);
	Ok(json!({
		"entityId": entity.id.to_string(),
		"countryCode": entity.country_code,
		"status": if found.is_some() { "found" } else { "none" },
		"reference": found,
	}))
}
