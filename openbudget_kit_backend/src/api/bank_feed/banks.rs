//! The banks a person can choose from, and how each can be connected.
//!
//! A bank is only ever said to connect by itself when a working connection
//! to it exists for this person, on this server. Any bank's transactions can
//! be brought in from a file.

use openbudget_api::BankChoice;
use openbudget_api::BankChoices;
use openbudget_api::BankWay;
use serde_json::json;

use super::super::institutions;
use super::super::institutions::Serves;
use super::*;

/// Monzo's entry in the directory.
const MONZO_BANK: &str = "monzo";

/// The most shown for a search, which can then be narrowed.
const SHOWN: usize = 60;

/// The banks that match `query`: those of the budget's own country first, then
/// its region's, each the most popular first. Without a query, only those.
pub(super) async fn banks(
	state: &BackendState,
	user: User,
	entity: &Entity,
	query: &str,
) -> Result<Value> {
	let query = query.trim().to_lowercase();
	let plaid = crate::plaid::covers(state, &entity.country_code);
	let monzo = crate::monzo::available(state, user, entity.id).await;
	let mut found = institutions::catalog_for(&state.db, Some(&entity.country_code)).await?;
	found.retain(|(bank, near)| {
		if query.is_empty() {
			*near != Serves::Elsewhere
		} else {
			let matches = |text: &str| text.to_lowercase().contains(&query);
			matches(&bank.name) || bank.website.as_deref().is_some_and(matches)
		}
	});
	found.sort_by_key(|(_, near)| *near);
	let banks = found
		.into_iter()
		.take(SHOWN)
		.map(|(bank, near)| {
			let mut ways = Vec::new();
			if monzo && bank.slug == MONZO_BANK {
				ways.push(BankWay::Monzo);
			}
			// Only one Plaid is known to have, in a country it is set up for.
			if plaid && near != Serves::Elsewhere && bank.plaid_institution_id.is_some() {
				ways.push(BankWay::Plaid);
			}
			ways.push(BankWay::File);
			BankChoice {
				id: bank.id.to_string(),
				name: bank.name,
				website: bank.website,
				ways,
			}
		})
		.collect();
	Ok(json!(BankChoices { banks, plaid }))
}
