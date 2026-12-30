//! Household parity: entity lifecycle and export, members, accounts, envelopes,
//! budget templates, recurring items and user settings.
//!
//! Reached from [`super::dispatch`] for any `(endpoint, method)` it does not
//! answer itself. The caller is already authenticated as `user_id`; every
//! handler here still checks entity access before it reads or writes.
//!
//! The rules are a port of the earlier server's services at `2563726a^`:
//! the same validation messages, the same error classes, and the same
//! all-or-nothing writes. Each write runs in one database transaction that
//! locks the entity row first, so two writers of one book queue instead of
//! interleaving.

mod access;
mod accounts;
mod args;
mod catalogue;
mod changes;
pub(in crate::api) use changes::BudgetVersion;
pub(in crate::api) use changes::versions as budget_versions;
mod clock;
mod countries;
mod country;
mod entities;
pub(super) mod facts;
mod fx;
mod locks;
mod members;
mod plan;
mod recurring;
mod settings;
pub(in crate::api) mod tax_countries;
mod writer;

#[cfg(test)]
mod tests;


use axum::response::Response;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
use openbudget_db::Id;
use serde::Serialize;
use serde_json::Value;

use super::Removal;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;

pub use recurring::post_due_for_every_entity;

/// The household's timed work: the recurring post, and folding budget
/// change notes into their counters.
pub fn spawn_background(state: &BackendState) {
	recurring::spawn_background(state);
	changes::spawn_background(state);
}
pub(in crate::api::budget) use settings::reporting_currency;

/// The household rules other modules create rows through, inside a
/// transaction that already holds the book's lock and checked the caller's
/// role under it. The data import uses these, so an imported account,
/// category, envelope, goal or allocation obeys the same rules as one made
/// on screen.
pub(in crate::api) mod creators {
	pub(in crate::api) use super::accounts::NewMoneyAccount;
	pub(in crate::api) use super::accounts::create_in_transaction as create_account;
	pub(in crate::api) use super::accounts::refresh_valuation;
	pub(in crate::api) use super::catalogue::create_category_in as create_category;
	pub(in crate::api) use super::catalogue::create_envelope_in as create_envelope;
	pub(in crate::api) use super::catalogue::set_goal_in as set_goal;
	pub(in crate::api) use super::plan::create_allocation_if_absent;
}

pub(crate) use changes::plan_changes;
pub(crate) use members::open_to;
pub(crate) use members::people_with;
pub(crate) use plan::month_for;

/// The budget `id` with the hold every write to it takes, removing a member
/// included, until `tx` ends. None once it is gone.
pub(crate) async fn held_entity(tx: &openbudget_db::Tx, id: Id<Entity>) -> Result<Option<Entity>, ApiError> {
	locks::rows(tx, "entity", &[id.uuid()], locks::Mode::NoKeyUpdate).await?;
	Ok(Entity::query().filter(|e| e.id.eq(id)).first(tx).await?)
}

use self::args::Args;

/// `account/create` for a caller outside the router, the MCP tool: the
/// route's validation, entity lock, role check and defaults (`kind` and
/// `currencyCode` required, off budget unless `onBudget` says otherwise),
/// answering the account as the route does.
pub(crate) async fn create_account(state: &BackendState, user_id: Id<AuthAccount>, args: &Value) -> Result<Value, ApiError> {
	let created = accounts::create(state, user_id, &Args(args)).await?;
	serde_json::to_value(&created).map_err(|error| ApiError::internal(error.to_string()))
}

/// Every budget the person can open, archived ones included, in display
/// order with their role in it, for the MCP tools.
pub(crate) async fn list_entities(state: &BackendState, user_id: Id<AuthAccount>) -> Result<Vec<(Entity, String)>, ApiError> {
	entities::list_with_roles(state, user_id).await
}

/// One household read or write for a caller outside the router, the MCP
/// tools and guide proposals: the route's own handler, so validation, the
/// role check, the book lock, the archived-book check and defaults are the
/// app's, answering the value the route would encode. Only what those
/// callers use is listed; anything else is a validation error.
pub(crate) async fn call(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	endpoint: &str,
	method: &str,
	args: &Value,
) -> Result<Value, ApiError> {
	fn value<T: Serialize>(out: &T) -> Result<Value, ApiError> {
		serde_json::to_value(out).map_err(|error| ApiError::internal(error.to_string()))
	}
	let a = Args(args);
	let (s, u) = (state, user_id);
	match (endpoint, method) {
		("account", "list") => value(&accounts::list(s, u, &a).await?),
		("account", "get") => value(&accounts::get(s, u, &a).await?),
		("account", "getBalances") => value(&accounts::balances(s, u, &a).await?),
		("category", "list") => value(&catalogue::category_list(s, u, &a).await?),
		("envelope", "list") => value(&catalogue::envelope_list(s, u, &a).await?),
		("envelopeGoal", "list") => value(&catalogue::goal_list(s, u, &a).await?),
		("budget", "getMonth") => value(&plan::get_month(s, u, &a).await?),
		("recurringTransaction", "list") => value(&recurring::list(s, u, &a).await?),
		("account", "update") => value(&accounts::update(s, u, &a).await?),
		("account", "close") => value(&accounts::set_closed(s, u, &a, true).await?),
		("account", "reopen") => value(&accounts::set_closed(s, u, &a, false).await?),
		("account", "setValuation") => value(&accounts::set_valuation(s, u, &a).await?),
		("category", "create") => value(&catalogue::category_create(s, u, &a).await?),
		("envelope", "create") => value(&catalogue::envelope_create(s, u, &a).await?),
		("envelope", "update") => value(&catalogue::envelope_update(s, u, &a).await?),
		("envelopeGoal", "upsert") => value(&catalogue::goal_upsert(s, u, &a).await?),
		("envelopeGoal", "delete") => value(&catalogue::goal_delete(s, u, &a).await?),
		("budget", "setAllocations") => value(&plan::set_allocations(s, u, &a).await?),
		("budget", "moveMoney") => value(&plan::move_money(s, u, &a).await?),
		("recurringTransaction", "create") => value(&recurring::create(s, u, &a).await?),
		_ => Err(ApiError::validation(format!("{endpoint}/{method} is not a household method here"))),
	}
}

/// One household delete for a caller that has to ask twice, the MCP tools:
/// kept only when `expected` is the fingerprint of what would go, and rolled
/// back otherwise. It refuses whatever the route's own delete refuses.
pub(crate) async fn remove(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	endpoint: &str,
	args: &Value,
	expected: Option<&str>,
) -> Result<Removal, ApiError> {
	let a = Args(args);
	match endpoint {
		"envelope" => catalogue::envelope_remove(state, user_id, &a, expected).await,
		"envelopeGoal" => catalogue::goal_remove(state, user_id, &a, expected).await,
		"recurringTransaction" => recurring::remove(state, user_id, &a, expected).await,
		_ => Err(ApiError::validation(format!("{endpoint}/delete is not a household method here"))),
	}
}

/// Encodes one handler result in the negotiated wire format.
fn reply<T: Serialize + 'static>(fmt: WireFormat, value: &T) -> Option<Response> {
	Some(encode_response(fmt, value))
}

/// Answers one RPC, or `None` when the method is not handled here.
///
/// An unoptimised `match` over handlers makes room on the stack for the
/// futures of all its arms at once, so the handlers are in two halves, each
/// on the heap.
pub(super) async fn dispatch(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	endpoint: &str,
	method: &str,
	fmt: WireFormat,
	args: &Value,
) -> Result<Option<Response>, ApiError> {
	match endpoint {
		"entity" | "member" | "settings" | "userSettings" | "account" => {
			Box::pin(budget_and_accounts(state, user_id, endpoint, method, fmt, args)).await
		}
		_ => Box::pin(catalogue_and_plan(state, user_id, endpoint, method, fmt, args)).await,
	}
}

/// The budget itself, its members, the caller's settings and its accounts.
async fn budget_and_accounts(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	endpoint: &str,
	method: &str,
	fmt: WireFormat,
	args: &Value,
) -> Result<Option<Response>, ApiError> {
	let a = Args(args);
	let s = state;
	let u = user_id;
	Ok(match (endpoint, method) {
		// ---- entity ----
		("entity", "create") => reply(fmt, &entities::create(s, u, &a).await?),
		("entity", "list") => reply(fmt, &entities::list(s, u, &a).await?),
		("entity", "listSummaries") => reply(fmt, &entities::list_summaries(s, u).await?),
		("entity", "get") => reply(fmt, &entities::get(s, u, &a).await?),
		("entity", "changes") => reply(fmt, &changes::read(s, u, &a).await?),
		("entity", "update") => reply(fmt, &entities::update(s, u, &a).await?),
		("entity", "listTaxCountries") => reply(fmt, &tax_countries::list(s, u, &a).await?),
		("entity", "saveTaxCountries") => reply(fmt, &tax_countries::save(s, u, &a).await?),
		("entity", "archive") => reply(fmt, &entities::set_archived(s, u, &a, true).await?),
		("entity", "unarchive") => reply(fmt, &entities::set_archived(s, u, &a, false).await?),
		("entity", "delete") => {
			entities::delete(s, u, &a).await?;
			reply(fmt, &())
		}
		("entity", "exportData") => reply(fmt, &entities::export_data(s, u, &a).await?),
		// ---- member ----
		("member", "list") => reply(fmt, &members::list(s, u, &a).await?),
		("member", "listInvites") => reply(fmt, &members::list_invites(s, u, &a).await?),
		("member", "invite" | "createInvite") => reply(fmt, &members::invite(s, u, &a).await?),
		("member", "revokeInvite") => {
			members::revoke_invite(s, u, &a).await?;
			reply(fmt, &())
		}
		("member", "previewInvite") => reply(fmt, &members::preview_invite(s, u, &a).await?),
		("member", "acceptInvite") => reply(fmt, &members::accept_invite(s, u, &a).await?),
		("member", "changeRole") => reply(fmt, &members::change_role(s, u, &a).await?),
		("member", "remove") => {
			members::remove(s, u, &a).await?;
			reply(fmt, &())
		}
		// ---- settings ----
		("settings" | "userSettings", "get") => reply(fmt, &settings::get(s, u).await?),
		("settings" | "userSettings", "setReportingCurrency") => {
			reply(fmt, &settings::set_reporting_currency(s, u, &a).await?)
		}
		("settings" | "userSettings", "update") => reply(fmt, &settings::update(s, u, &a).await?),
		// ---- account ----
		("account", "create") => reply(fmt, &accounts::create(s, u, &a).await?),
		("account", "list") => reply(fmt, &accounts::list(s, u, &a).await?),
		("account", "listAll") => reply(fmt, &accounts::list_all(s, u).await?),
		("account", "get") => reply(fmt, &accounts::get(s, u, &a).await?),
		("account", "update") => reply(fmt, &accounts::update(s, u, &a).await?),
		("account", "reorder") => reply(fmt, &accounts::reorder(s, u, &a).await?),
		("account", "close") => reply(fmt, &accounts::set_closed(s, u, &a, true).await?),
		("account", "reopen") => reply(fmt, &accounts::set_closed(s, u, &a, false).await?),
		("account", "delete") => {
			accounts::delete(s, u, &a).await?;
			reply(fmt, &())
		}
		("account", "getBalances") => reply(fmt, &accounts::balances(s, u, &a).await?),
		("account", "setValuation") => reply(fmt, &accounts::set_valuation(s, u, &a).await?),
		("account", "listValuations") => reply(fmt, &accounts::list_valuations(s, u, &a).await?),
		("account", "deleteValuation") => {
			accounts::delete_valuation(s, u, &a).await?;
			reply(fmt, &())
		}
		_ => None,
	})
}

/// Categories, envelopes and their goals, the monthly plan and recurring
/// transactions.
async fn catalogue_and_plan(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	endpoint: &str,
	method: &str,
	fmt: WireFormat,
	args: &Value,
) -> Result<Option<Response>, ApiError> {
	let a = Args(args);
	let s = state;
	let u = user_id;
	Ok(match (endpoint, method) {
		// ---- category ----
		("category", "create") => reply(fmt, &catalogue::category_create(s, u, &a).await?),
		("category", "list") => reply(fmt, &catalogue::category_list(s, u, &a).await?),
		("category", "get") => reply(fmt, &catalogue::category_get(s, u, &a).await?),
		("category", "update") => reply(fmt, &catalogue::category_update(s, u, &a).await?),
		("category", "reorder") => reply(fmt, &catalogue::category_reorder(s, u, &a).await?),
		("category", "delete") => {
			catalogue::category_delete(s, u, &a).await?;
			reply(fmt, &())
		}
		// ---- envelope ----
		("envelope", "create") => reply(fmt, &catalogue::envelope_create(s, u, &a).await?),
		("envelope", "list") => reply(fmt, &catalogue::envelope_list(s, u, &a).await?),
		("envelope", "get") => reply(fmt, &catalogue::envelope_get(s, u, &a).await?),
		("envelope", "update") => reply(fmt, &catalogue::envelope_update(s, u, &a).await?),
		("envelope", "reorder") => reply(fmt, &catalogue::envelope_reorder(s, u, &a).await?),
		("envelope", "delete") => {
			catalogue::envelope_delete(s, u, &a).await?;
			reply(fmt, &())
		}
		// ---- envelopeGoal ----
		("envelopeGoal", "upsert") => reply(fmt, &catalogue::goal_upsert(s, u, &a).await?),
		("envelopeGoal", "list") => reply(fmt, &catalogue::goal_list(s, u, &a).await?),
		("envelopeGoal", "delete") => {
			catalogue::goal_delete(s, u, &a).await?;
			reply(fmt, &())
		}
		// ---- budget ----
		("budget", "getMonth") => reply(fmt, &plan::get_month(s, u, &a).await?),
		("budget", "open") => reply(fmt, &plan::open(s, u, &a).await?),
		("budget", "setAllocations") => reply(fmt, &plan::set_allocations(s, u, &a).await?),
		("budget", "moveMoney") => reply(fmt, &plan::move_money(s, u, &a).await?),
		("budget", "copyMonth") => reply(fmt, &plan::copy_month(s, u, &a).await?),
		("budget", "listTemplates") => reply(fmt, &plan::list_templates(s, u, &a).await?),
		("budget", "getTemplateLines") => reply(fmt, &plan::template_lines(s, u, &a).await?),
		("budget", "saveTemplate") => reply(fmt, &plan::save_template(s, u, &a).await?),
		("budget", "applyTemplate") => reply(fmt, &plan::apply_template(s, u, &a).await?),
		("budget", "deleteTemplate") => {
			plan::delete_template(s, u, &a).await?;
			reply(fmt, &())
		}
		// ---- recurringTransaction ----
		("recurringTransaction", "create") => reply(fmt, &recurring::create(s, u, &a).await?),
		("recurringTransaction", "list") => reply(fmt, &recurring::list(s, u, &a).await?),
		("recurringTransaction", "get") => reply(fmt, &recurring::get(s, u, &a).await?),
		("recurringTransaction", "update") => reply(fmt, &recurring::update(s, u, &a).await?),
		("recurringTransaction", "delete") => reply(fmt, &recurring::delete(s, u, &a).await?),
		("recurringTransaction", "skipOccurrence") => {
			reply(fmt, &recurring::skip_occurrence(s, u, &a).await?)
		}
		("recurringTransaction", "countDue") => reply(fmt, &recurring::count_due(s, u, &a).await?),
		("recurringTransaction", "postDue") => reply(fmt, &recurring::post_due(s, u, &a).await?),
		("recurringTransaction", "postOne") => reply(fmt, &recurring::post_one(s, u, &a).await?),
		_ => None,
	})
}
