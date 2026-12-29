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
///
/// Only an app from before the tax country question asks for a budget nobody
/// has answered for: the current one asks the person instead. That app shows
/// the budget's own country whatever comes back, cannot ask, and takes `none`
/// for a failed read, so it gets that country's material as it always did,
/// with a note among the unverified ones that says where to answer.
pub(super) async fn get(state: &BackendState, user: User, v: &Value) -> Result<Value> {
	let id = entity_id(v)?;
	let (entity, _) = state.require_entity(user, id, RoleLevel::Viewer).await?;
	let mut found = reference(&entity.country_code).cloned();
	if entity.tax_country().is_none()
		&& let Some(found) = &mut found
	{
		found.caveats.insert(0, unconfirmed(state));
	}
	Ok(json!({
		"entityId": entity.id.to_string(),
		"countryCode": entity.country_code,
		"status": if found.is_some() { "found" } else { "none" },
		"reference": found,
	}))
}

/// Says that the country was never confirmed, and where to confirm it.
fn unconfirmed(state: &BackendState) -> String {
	format!(
		"Nobody has said where this budget pays tax, so this is the country it was set up in. To confirm or change it, update the app and open Taxes, or open Taxes at {}.",
		state.public_origin.trim_end_matches('/')
	)
}
