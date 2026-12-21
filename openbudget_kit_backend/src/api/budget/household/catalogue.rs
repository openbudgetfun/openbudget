//! Categories, envelopes and envelope goals, ported from the earlier
//! server's `CategoryService`, `EnvelopeService` and `EnvelopeGoalService`.
//!
//! Every write locks the entity, then the categories and envelopes it
//! touches in UUID order, and re-reads them before changing anything. An
//! archived entity rejects every write here.

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;

use chrono::Datelike;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::BudgetTemplate;
use openbudget_db::BudgetTemplateLine;
use openbudget_db::Category;
use openbudget_db::Connection;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::Id;
use openbudget_db::LedgerAccount;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewCategory;
use openbudget_db::NewEnvelope;
use openbudget_db::NewEnvelopeGoal;
use openbudget_db::RecurringTransaction;
use openbudget_db::Timestamp;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::TransactionRule;
use openbudget_db::Transfer;
use serde_json::json;
use uuid::Uuid;

use super::access;
use crate::api::state::RoleLevel;
use super::args::Args;
use super::args::is_civil;
use super::args::trimmed;
use super::locks;
use super::writer;
use super::writer::MAX_SAFE_MINOR;
use crate::api::budget::CategoryWire;
use crate::api::budget::EnvelopeWire;
use crate::api::budget::GoalWire;
use crate::api::budget::category_json;
use crate::api::budget::envelope_json;
use crate::api::budget::goal_json;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;

/// Goal kinds the API accepts.
const GOAL_KINDS: &[&str] = &["targetBalance", "monthlyFunding", "targetByDate"];

fn require_name(raw: &str) -> Result<String, ApiError> {
	let name = raw.trim();
	if name.is_empty() {
		return Err(ApiError::validation("Name is required"));
	}
	Ok(name.to_owned())
}

fn require_writable(entity: &Entity, what: &str) -> Result<(), ApiError> {
	if entity.archived_at.is_some() {
		return Err(ApiError::validation(format!("An archived entity rejects {what} changes")));
	}
	Ok(())
}

fn checked_add(a: i64, b: i64, context: &str) -> Result<i64, ApiError> {
	a.checked_add(b)
		.filter(|sum| (-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(sum))
		.ok_or_else(|| ApiError::validation(format!("{context} exceeds the safe minor-unit range")))
}

/// Locks the entity row, re-reads it and the caller's editor role, and
/// rejects an archived book.
async fn lock_entity(
	conn: &impl Connection,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	what: &str,
) -> Result<Entity, ApiError> {
	let actor = locks::Actor::User(user_id, RoleLevel::Editor);
	let entity = locks::entity(conn, entity_id, locks::Mode::NoKeyUpdate, actor).await?;
	require_writable(&entity, what)?;
	Ok(entity)
}

/// Trims a tax category code; blank is absent.
fn normalise_tax_code(raw: Option<&str>) -> Option<String> {
	trimmed(raw)
}

/// Checks a tax category code against the entity's jurisdiction.
///
/// PARITY-SEAM: the earlier server validated codes against its full tax
/// catalogue per country and entity kind. Native has no catalogue table
/// yet, so this accepts a dotted code that starts with the entity's own
/// lowercase country code (`gb.ind.employment` for a GB book) and rejects
/// anything else with the old message.
fn require_tax_code(entity: &Entity, code: Option<&str>) -> Result<(), ApiError> {
	let Some(code) = code else {
		return Ok(());
	};
	let prefix = format!("{}.", entity.country_code.to_lowercase());
	let parts: Vec<&str> = code.split('.').collect();
	let shaped = code.starts_with(&prefix)
		&& parts.len() >= 3
		&& parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'));
	if !shaped {
		return Err(ApiError::validation(format!(
			"Unknown {} tax category \"{code}\" for {} books",
			entity.country_code, entity.kind
		)));
	}
	Ok(())
}

// ---- categories ----

/// Loads a category and checks the caller's `level` on its book. A category
/// in a book the caller cannot see is not found, exactly like a missing one,
/// as `state::category_in` answers; the earlier server said Forbidden.
async fn find_category(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	id: Id<Category>,
	level: RoleLevel,
) -> Result<Category, ApiError> {
	let category = Category::query()
		.filter(|c| c.id.eq(id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Category not found"))?;
	access::require(state, user_id, category.entity_id, level)
		.await
		.map_err(|e| access::as_missing(e, "Category not found"))?;
	Ok(category)
}

async fn next_category_order(conn: &impl Connection, entity_id: Id<Entity>) -> Result<i32, ApiError> {
	Ok(Category::query()
		.filter(|c| c.entity_id.eq(entity_id))
		.order_by(|c| c.sort_order.desc())
		.first(conn)
		.await?
		.map_or(0, |c| c.sort_order.saturating_add(1)))
}

pub(super) async fn category_create(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<CategoryWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let name = require_name(args.str("name")?)?;
	access::require(state, user_id, entity_id, RoleLevel::Editor).await?;
	let row = state
		.db
		.transaction(async |tx| {
			lock_entity(tx, user_id, entity_id, "category").await?;
			let sort_order = next_category_order(tx, entity_id).await?;
			Ok::<_, ApiError>(
				NewCategory {
					entity_id,
					name: name.clone(),
					sort_order,
					is_hidden: false,
				}
				.insert(tx)
				.await?,
			)
		})
		.await?;
	Ok(category_json(&row))
}

pub(super) async fn category_list(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<CategoryWire>, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	access::require(state, user_id, entity_id, RoleLevel::Viewer).await?;
	let mut rows = Category::query().filter(|c| c.entity_id.eq(entity_id)).all(&state.db).await?;
	rows.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then_with(|| a.id.uuid().cmp(&b.id.uuid())));
	Ok(rows.iter().map(category_json).collect())
}

pub(super) async fn category_get(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<CategoryWire, ApiError> {
	let category = find_category(state, user_id, args.id("categoryId")?, RoleLevel::Viewer).await?;
	Ok(category_json(&category))
}

/// Locks one category inside a write and checks it still belongs to the
/// entity that was authorised.
async fn relock_category(
	conn: &impl Connection,
	id: Id<Category>,
	entity_id: Id<Entity>,
	verb: &str,
) -> Result<Category, ApiError> {
	locks::rows_in(conn, "category", entity_id, &[id.uuid()], locks::Mode::Update).await?;
	let category = Category::query()
		.filter(|c| c.id.eq(id))
		.first(conn)
		.await?
		.ok_or_else(|| ApiError::not_found("Category not found"))?;
	if category.entity_id != entity_id {
		return Err(ApiError::validation(format!(
			"The category changed concurrently; retry the {verb}"
		)));
	}
	Ok(category)
}

pub(super) async fn category_update(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<CategoryWire, ApiError> {
	let id = args.id::<Category>("categoryId")?;
	let name = args.opt_str("name")?.map(require_name).transpose()?;
	let hidden = args.opt_bool("isHidden")?;
	let found = find_category(state, user_id, id, RoleLevel::Editor).await?;
	let row = state
		.db
		.transaction(async |tx| {
			lock_entity(tx, user_id, found.entity_id, "category").await?;
			let mut category = relock_category(tx, id, found.entity_id, "update").await?;
			if let Some(name) = &name {
				category.name = name.clone();
			}
			if let Some(hidden) = hidden {
				category.is_hidden = hidden;
			}
			category.save(tx).await?;
			Ok::<_, ApiError>(category)
		})
		.await?;
	Ok(category_json(&row))
}

pub(super) async fn category_reorder(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<CategoryWire>, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let ids = args.ids::<Category>("categoryIds")?;
	let wanted: HashSet<Id<Category>> = ids.iter().copied().collect();
	if wanted.len() != ids.len() {
		return Err(ApiError::validation("reorder rejects duplicate category ids"));
	}
	access::require(state, user_id, entity_id, RoleLevel::Editor).await?;
	let rows = state
		.db
		.transaction(async |tx| {
			lock_entity(tx, user_id, entity_id, "category").await?;
			let owned = Category::query().filter(|c| c.entity_id.eq(entity_id)).all(tx).await?;
			let uuids: Vec<Uuid> = owned.iter().map(|c| c.id.uuid()).collect();
			locks::rows(tx, "category", &uuids, locks::Mode::Update).await?;
			let have: HashSet<Id<Category>> = owned.iter().map(|c| c.id).collect();
			if have != wanted {
				return Err(ApiError::validation(
					"reorder needs every category of the entity exactly once",
				));
			}
			let mut by_id: HashMap<Id<Category>, Category> = owned.into_iter().map(|c| (c.id, c)).collect();
			let mut out = Vec::with_capacity(ids.len());
			for (index, id) in ids.iter().enumerate() {
				let mut row = by_id.remove(id).expect("checked above");
				row.sort_order = i32::try_from(index).unwrap_or(i32::MAX);
				row.save(tx).await?;
				out.push(row);
			}
			Ok::<_, ApiError>(out)
		})
		.await?;
	Ok(rows.iter().map(category_json).collect())
}

pub(super) async fn category_delete(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<(), ApiError> {
	let id = args.id::<Category>("categoryId")?;
	let found = find_category(state, user_id, id, RoleLevel::Editor).await?;
	state
		.db
		.transaction(async |tx| {
			lock_entity(tx, user_id, found.entity_id, "category").await?;
			let category = relock_category(tx, id, found.entity_id, "delete").await?;
			if Envelope::query().filter(|e| e.category_id.eq(id)).exists(tx).await? {
				return Err(ApiError::validation("A category with envelopes cannot be deleted"));
			}
			category.destroy(tx).await?;
			Ok::<_, ApiError>(())
		})
		.await
}

// ---- envelopes ----

/// Loads an envelope and checks the caller's `level` on its book, answering
/// an unseen book's envelope exactly like a missing one.
async fn find_envelope(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	id: Id<Envelope>,
	level: RoleLevel,
) -> Result<Envelope, ApiError> {
	let envelope = Envelope::query()
		.filter(|e| e.id.eq(id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Envelope not found"))?;
	access::require(state, user_id, envelope.entity_id, level)
		.await
		.map_err(|e| access::as_missing(e, "Envelope not found"))?;
	Ok(envelope)
}

async fn next_envelope_order(conn: &impl Connection, category_id: Id<Category>) -> Result<i32, ApiError> {
	Ok(Envelope::query()
		.filter(|e| e.category_id.eq(category_id))
		.order_by(|e| e.sort_order.desc())
		.first(conn)
		.await?
		.map_or(0, |e| e.sort_order.saturating_add(1)))
}

/// Locks `entity_id`'s categories among `ids` in UUID order and returns them
/// by id. One that is missing or in another book is `NotFound`, and is never
/// locked.
async fn lock_categories(
	conn: &impl Connection,
	entity_id: Id<Entity>,
	ids: &[Id<Category>],
) -> Result<HashMap<Id<Category>, Category>, ApiError> {
	let uuids: Vec<Uuid> = ids.iter().map(|id| id.uuid()).collect();
	locks::rows_in(conn, "category", entity_id, &uuids, locks::Mode::Update).await?;
	let rows = Category::query()
		.filter(|c| c.id.in_list(ids.to_vec()) & c.entity_id.eq(entity_id))
		.all(conn)
		.await?;
	let by_id: HashMap<Id<Category>, Category> = rows.into_iter().map(|c| (c.id, c)).collect();
	if ids.iter().any(|id| !by_id.contains_key(id)) {
		return Err(ApiError::not_found("Category not found"));
	}
	Ok(by_id)
}

/// Locks `entity_id`'s envelopes among `ids` in UUID order and returns them
/// by id; one missing or in another book is `NotFound`.
async fn lock_envelopes(
	conn: &impl Connection,
	entity_id: Id<Entity>,
	ids: &[Id<Envelope>],
) -> Result<HashMap<Id<Envelope>, Envelope>, ApiError> {
	let uuids: Vec<Uuid> = ids.iter().map(|id| id.uuid()).collect();
	locks::rows_in(conn, "envelope", entity_id, &uuids, locks::Mode::Update).await?;
	let rows = Envelope::query()
		.filter(|e| e.id.in_list(ids.to_vec()) & e.entity_id.eq(entity_id))
		.all(conn)
		.await?;
	let by_id: HashMap<Id<Envelope>, Envelope> = rows.into_iter().map(|e| (e.id, e)).collect();
	if ids.iter().any(|id| !by_id.contains_key(id)) {
		return Err(ApiError::not_found("Envelope not found"));
	}
	Ok(by_id)
}

pub(super) async fn envelope_create(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<EnvelopeWire, ApiError> {
	let category_id = args.id::<Category>("categoryId")?;
	let name = require_name(args.str("name")?)?;
	let note = trimmed(args.opt_str("note")?);
	let tax_code = normalise_tax_code(args.opt_str("taxCategoryCode")?);
	let named = args.opt_id::<Entity>("entityId")?;
	let found = find_category(state, user_id, category_id, RoleLevel::Editor).await?;
	// The book comes from the category; a client that names another one is
	// told so rather than silently writing into the category's book.
	if named.is_some_and(|id| id != found.entity_id) {
		return Err(ApiError::validation("Category does not belong to this entity."));
	}
	let row = state
		.db
		.transaction(async |tx| {
			let entity = lock_entity(tx, user_id, found.entity_id, "envelope").await?;
			lock_categories(tx, entity.id, &[category_id]).await?;
			require_tax_code(&entity, tax_code.as_deref())?;
			let sort_order = next_envelope_order(tx, category_id).await?;
			Ok::<_, ApiError>(
				NewEnvelope {
					entity_id: entity.id,
					category_id,
					name: name.clone(),
					sort_order,
					note: note.clone(),
					tax_category_code: tax_code.clone(),
					default_ledger_account_id: None,
					is_hidden: false,
				}
				.insert(tx)
				.await?,
			)
		})
		.await?;
	Ok(envelope_json(&row))
}

/// Envelopes in plan order: category order first, then envelope order,
/// then id. Envelopes of a vanished category come last.
pub(super) async fn envelope_list(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<EnvelopeWire>, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	access::require(state, user_id, entity_id, RoleLevel::Viewer).await?;
	let (categories, envelopes) = tokio::try_join!(
		Category::query().filter(|c| c.entity_id.eq(entity_id)).all(&state.db),
		Envelope::query().filter(|e| e.entity_id.eq(entity_id)).all(&state.db),
	)?;
	Ok(plan_order(categories, envelopes).iter().map(envelope_json).collect())
}

/// Orders envelopes by `(category sortOrder, category id, sortOrder, id)`.
pub(in crate::api::budget) fn plan_order(mut categories: Vec<Category>, mut envelopes: Vec<Envelope>) -> Vec<Envelope> {
	categories.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then_with(|| a.id.uuid().cmp(&b.id.uuid())));
	let rank: HashMap<Id<Category>, usize> = categories.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
	envelopes.sort_by(|a, b| {
		let ra = rank.get(&a.category_id).copied().unwrap_or(usize::MAX);
		let rb = rank.get(&b.category_id).copied().unwrap_or(usize::MAX);
		ra.cmp(&rb)
			.then_with(|| a.sort_order.cmp(&b.sort_order))
			.then_with(|| a.id.uuid().cmp(&b.id.uuid()))
	});
	envelopes
}

pub(super) async fn envelope_get(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<EnvelopeWire, ApiError> {
	let envelope = find_envelope(state, user_id, args.id("envelopeId")?, RoleLevel::Viewer).await?;
	Ok(envelope_json(&envelope))
}

async fn require_ledger_default(conn: &impl Connection, entity: &Entity, id: Uuid) -> Result<(), ApiError> {
	let ledger_id = Id::<LedgerAccount>::from_uuid(id);
	let Some(account) = LedgerAccount::query().filter(|l| l.id.eq(ledger_id)).first(conn).await? else {
		return Err(ApiError::not_found("Ledger account not found"));
	};
	if account.entity_id != entity.id {
		return Err(ApiError::not_found("Ledger account not found"));
	}
	if account.archived_at.is_some() {
		return Err(ApiError::validation("An archived ledger account cannot be an envelope default"));
	}
	if matches!(account.system_role.as_deref(), Some("bank" | "bankClearing" | "bank_clearing")) {
		return Err(ApiError::validation("A bank account cannot be an envelope default"));
	}
	Ok(())
}

pub(super) async fn envelope_update(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<EnvelopeWire, ApiError> {
	let id = args.id::<Envelope>("envelopeId")?;
	let name = args.opt_str("name")?.map(require_name).transpose()?;
	let target_category = args.opt_id::<Category>("categoryId")?;
	let note = args.opt_str("note")?.map(|n| trimmed(Some(n)));
	let hidden = args.opt_bool("isHidden")?;
	let tax_code = normalise_tax_code(args.opt_str("taxCategoryCode")?);
	let clear_tax = args.flag("clearTaxCategoryCode")?;
	let ledger_default = args
		.opt_str("defaultLedgerAccountId")?
		.map(|raw| Uuid::parse_str(raw).map_err(|_| ApiError::validation("defaultLedgerAccountId is not a UUID")))
		.transpose()?;
	let clear_ledger = args.flag("clearDefaultLedgerAccount")?;
	if clear_tax && tax_code.is_some() {
		return Err(ApiError::validation(
			"clearTaxCategoryCode cannot be combined with taxCategoryCode",
		));
	}
	if clear_ledger && ledger_default.is_some() {
		return Err(ApiError::validation(
			"clearDefaultLedgerAccount cannot be combined with defaultLedgerAccountId",
		));
	}
	let found = find_envelope(state, user_id, id, RoleLevel::Editor).await?;
	let row = state
		.db
		.transaction(async |tx| {
			let entity = lock_entity(tx, user_id, found.entity_id, "envelope").await?;
			let current = Envelope::query()
				.filter(|e| e.id.eq(id))
				.first(tx)
				.await?
				.ok_or_else(|| ApiError::not_found("Envelope not found"))?;
			if current.entity_id != entity.id {
				return Err(ApiError::validation("The envelope changed concurrently; retry the update"));
			}
			let target = target_category.unwrap_or(current.category_id);
			lock_categories(tx, entity.id, &[current.category_id, target]).await?;
			let mut envelope = lock_envelopes(tx, entity.id, &[id]).await?.remove(&id).expect("locked");
			if envelope.category_id != current.category_id {
				return Err(ApiError::validation("The envelope changed concurrently; retry the update"));
			}
			if !clear_tax {
				require_tax_code(&entity, tax_code.as_deref())?;
			}
			if !clear_ledger && let Some(ledger) = ledger_default {
				require_ledger_default(tx, &entity, ledger).await?;
			}
			if target != envelope.category_id {
				envelope.sort_order = next_envelope_order(tx, target).await?;
				envelope.category_id = target;
			}
			if let Some(name) = &name {
				envelope.name = name.clone();
			}
			if let Some(hidden) = hidden {
				envelope.is_hidden = hidden;
			}
			if let Some(note) = &note {
				envelope.note = note.clone();
			}
			if tax_code.is_some() || clear_tax {
				envelope.tax_category_code = tax_code.clone();
			}
			if ledger_default.is_some() || clear_ledger {
				envelope.default_ledger_account_id = ledger_default;
			}
			envelope.save(tx).await?;
			Ok::<_, ApiError>(envelope)
		})
		.await?;
	Ok(envelope_json(&row))
}

pub(super) async fn envelope_reorder(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<EnvelopeWire>, ApiError> {
	let category_id = args.id::<Category>("categoryId")?;
	let ids = args.ids::<Envelope>("envelopeIds")?;
	let wanted: HashSet<Id<Envelope>> = ids.iter().copied().collect();
	if wanted.len() != ids.len() {
		return Err(ApiError::validation("reorder rejects duplicate envelope ids"));
	}
	let found = find_category(state, user_id, category_id, RoleLevel::Editor).await?;
	let rows = state
		.db
		.transaction(async |tx| {
			lock_entity(tx, user_id, found.entity_id, "envelope").await?;
			let category = lock_categories(tx, found.entity_id, &[category_id]).await?.remove(&category_id).expect("locked");
			let owned = Envelope::query().filter(|e| e.category_id.eq(category_id)).all(tx).await?;
			let uuids: Vec<Uuid> = owned.iter().map(|e| e.id.uuid()).collect();
			locks::rows(tx, "envelope", &uuids, locks::Mode::Update).await?;
			let have: HashSet<Id<Envelope>> = owned.iter().map(|e| e.id).collect();
			if have != wanted {
				return Err(ApiError::validation(
					"reorder needs every envelope of the category exactly once",
				));
			}
			if owned.iter().any(|e| e.entity_id != category.entity_id) {
				return Err(ApiError::validation("An envelope in this category belongs to another entity"));
			}
			let mut by_id: HashMap<Id<Envelope>, Envelope> = owned.into_iter().map(|e| (e.id, e)).collect();
			let mut out = Vec::with_capacity(ids.len());
			for (index, id) in ids.iter().enumerate() {
				let mut row = by_id.remove(id).expect("checked above");
				row.sort_order = i32::try_from(index).unwrap_or(i32::MAX);
				row.save(tx).await?;
				out.push(row);
			}
			Ok::<_, ApiError>(out)
		})
		.await?;
	Ok(rows.iter().map(envelope_json).collect())
}

/// Deletes an envelope. One used by transaction lines needs
/// `reassignToEnvelopeId`; its lines, allocations, goal, rules, recurring
/// schedules and template lines then move to the destination in the same
/// transaction. Returns the months whose allocations changed.
pub(super) async fn envelope_delete(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<BTreeSet<i32>, ApiError> {
	let id = args.id::<Envelope>("envelopeId")?;
	let reassign = args.opt_id::<Envelope>("reassignToEnvelopeId")?;
	let found = find_envelope(state, user_id, id, RoleLevel::Editor).await?;
	state
		.db
		.transaction(async |tx| {
			let entity = lock_entity(tx, user_id, found.entity_id, "envelope").await?;
			let destination = match reassign {
				None => None,
				Some(to) if to == id => {
					return Err(ApiError::validation("An envelope cannot be reassigned to itself"));
				}
				Some(to) => {
					let Some(dest) = Envelope::query().filter(|e| e.id.eq(to)).first(tx).await? else {
						return Err(ApiError::not_found("Destination envelope not found"));
					};
					if dest.entity_id != entity.id {
						return Err(ApiError::not_found("Destination envelope not found"));
					}
					Some(dest)
				}
			};
			// Accounts first, then categories, then envelopes: the order every
			// writer takes, so two writers never wait on each other in a cycle.
			let lines = TransactionLine::query().filter(|l| l.envelope_id.eq(Some(id))).all(tx).await?;
			let header_ids: Vec<Id<Transaction>> = lines.iter().map(|l| l.transaction_id).collect();
			let headers = if header_ids.is_empty() {
				Vec::new()
			} else {
				Transaction::query().filter(|t| t.id.in_list(header_ids.clone())).all(tx).await?
			};
			if destination.is_some() {
				let accounts: Vec<Uuid> = headers.iter().map(|h| h.account_id.uuid()).collect();
				locks::rows_in(tx, "account", entity.id, &accounts, locks::Mode::NoKeyUpdate).await?;
			}
			let source_category = Envelope::query().filter(|e| e.id.eq(id)).one(tx).await?.category_id;
			let mut category_ids = vec![source_category];
			category_ids.extend(destination.as_ref().map(|d| d.category_id));
			lock_categories(tx, entity.id, &category_ids).await?;
			let mut envelope_ids = vec![id];
			envelope_ids.extend(destination.as_ref().map(|d| d.id));
			let mut locked = lock_envelopes(tx, entity.id, &envelope_ids).await?;
			let source = locked.remove(&id).expect("locked");
			let destination = destination.map(|d| locked.remove(&d.id).expect("locked"));
			let mut months = BTreeSet::new();
			match &destination {
				None if !lines.is_empty() => {
					return Err(ApiError::validation(
						"An envelope used by transaction lines needs reassignToEnvelopeId",
					));
				}
				None => {
					// The earlier schema's `ON DELETE SET NULL`: a schedule that
					// named this envelope posts uncoded rather than against a
					// row that is gone, which the plan would total but not show.
					RecurringTransaction::update()
						.filter(|r| r.entity_id.eq(entity.id) & r.envelope_id.eq(Some(id)))
						.set(|r| r.envelope_id, None)
						.run(tx)
						.await?;
				}
				Some(dest) => {
					reassign_lines(tx, &entity, user_id, &source, dest, headers).await?;
					months = move_allocations(tx, &source, dest).await?;
					move_goal(tx, &source, dest).await?;
					move_rules(tx, &source, dest).await?;
					move_recurring(tx, &source, dest).await?;
					move_template_lines(tx, &source, dest).await?;
				}
			}
			source.destroy(tx).await?;
			Ok::<_, ApiError>(months)
		})
		.await
}

/// Moves every line of `source` to `dest`, bumping each header's revision.
/// A transfer moves only its from-leg's line; the destination leg never
/// carries an envelope. Reconciled and period-locked rows reject the move.
async fn reassign_lines(
	conn: &impl Connection,
	entity: &Entity,
	actor: Id<AuthAccount>,
	source: &Envelope,
	dest: &Envelope,
	mut headers: Vec<Transaction>,
) -> Result<(), ApiError> {
	if headers.is_empty() {
		return Ok(());
	}
	headers.sort_by_key(|h| h.id.uuid());
	if headers.iter().any(|h| h.entity_id != source.entity_id) {
		return Err(ApiError::forbidden("An envelope line belongs to another entity"));
	}
	let ids: Vec<Id<Transaction>> = headers.iter().map(|h| h.id).collect();
	let uuids: Vec<Uuid> = ids.iter().map(|id| id.uuid()).collect();
	locks::rows(conn, "transaction", &uuids, locks::Mode::Update).await?;
	let lock = writer::period_lock(conn, entity).await?;
	let transfers = Transfer::query()
		.filter(|t| t.from_transaction_id.in_list(ids.clone()) | t.to_transaction_id.in_list(ids.clone()))
		.all(conn)
		.await?;
	let peer_ids: Vec<Id<Transaction>> = transfers
		.iter()
		.flat_map(|t| [t.from_transaction_id, t.to_transaction_id])
		.filter(|id| !ids.contains(id))
		.collect();
	let peers: HashMap<Id<Transaction>, Transaction> = if peer_ids.is_empty() {
		HashMap::new()
	} else {
		Transaction::query()
			.filter(|t| t.id.in_list(peer_ids.clone()))
			.all(conn)
			.await?
			.into_iter()
			.map(|t| (t.id, t))
			.collect()
	};
	for mut header in headers {
		let transfer = transfers
			.iter()
			.find(|t| t.from_transaction_id == header.id || t.to_transaction_id == header.id);
		if let Some(transfer) = transfer {
			if transfer.to_transaction_id == header.id {
				return Err(ApiError::validation("A transfer destination leg cannot carry an envelope"));
			}
			let peer_reconciled = peers
				.get(&transfer.to_transaction_id)
				.is_some_and(|p| p.status == "reconciled");
			if header.status == "reconciled" || peer_reconciled {
				return Err(ApiError::validation("A reconciled transfer unlocks before money can change"));
			}
		} else if header.status == "reconciled" {
			return Err(ApiError::validation("A reconciled transaction unlocks before its lines change"));
		}
		if lock.is_some_and(|lock| header.date <= lock) {
			return Err(ApiError::validation("The entity period lock rejects this date"));
		}
		let stored = TransactionLine::query().filter(|l| l.transaction_id.eq(header.id)).all(conn).await?;
		let before: Vec<_> = stored
			.iter()
			.map(|l| json!({"amountMinor": l.amount_minor, "envelopeId": l.envelope_id.map(|e| e.to_string())}))
			.collect();
		for mut line in stored {
			if line.envelope_id == Some(source.id) {
				line.envelope_id = Some(dest.id);
				line.save(conn).await?;
			}
		}
		header.revision += 1;
		header.save(conn).await?;
		if entity.accounting_mode == "ledger" {
			writer::audit(
				conn,
				entity.id,
				actor,
				"transactionEdited",
				"transaction",
				header.id.uuid(),
				json!({
					"before": {"lines": before},
					"after": {"fromEnvelopeId": source.id.to_string(), "toEnvelopeId": dest.id.to_string()},
				}),
			)
			.await?;
		}
	}
	Ok(())
}

async fn move_allocations(conn: &impl Connection, source: &Envelope, dest: &Envelope) -> Result<BTreeSet<i32>, ApiError> {
	let rows = MonthlyAllocation::query()
		.filter(|m| m.envelope_id.in_list(vec![source.id, dest.id]))
		.all(conn)
		.await?;
	if rows.iter().any(|r| r.entity_id != source.entity_id) {
		return Err(ApiError::validation("A monthly allocation belongs to another entity"));
	}
	let mut by_month: HashMap<i32, MonthlyAllocation> = rows
		.iter()
		.filter(|r| r.envelope_id == dest.id)
		.map(|r| (r.month, r.clone()))
		.collect();
	let mut affected = BTreeSet::new();
	for row in rows.into_iter().filter(|r| r.envelope_id == source.id) {
		match by_month.remove(&row.month) {
			None if row.allocated_minor == 0 => {
				row.destroy(conn).await?;
			}
			None => {
				affected.insert(row.month);
				let mut row = row;
				row.envelope_id = dest.id;
				row.save(conn).await?;
			}
			Some(mut existing) => {
				affected.insert(row.month);
				let sum = checked_add(
					row.allocated_minor,
					existing.allocated_minor,
					&format!("Monthly allocation for month {}", row.month),
				)?;
				row.destroy(conn).await?;
				if sum == 0 {
					existing.destroy(conn).await?;
				} else {
					existing.allocated_minor = sum;
					existing.save(conn).await?;
				}
			}
		}
	}
	Ok(affected)
}

async fn move_goal(conn: &impl Connection, source: &Envelope, dest: &Envelope) -> Result<(), ApiError> {
	let goals = EnvelopeGoal::query()
		.filter(|g| g.envelope_id.in_list(vec![source.id, dest.id]))
		.all(conn)
		.await?;
	if goals.iter().any(|g| g.entity_id != source.entity_id) {
		return Err(ApiError::validation("An envelope goal belongs to another entity"));
	}
	let Some(from) = goals.iter().find(|g| g.envelope_id == source.id).cloned() else {
		return Ok(());
	};
	match goals.iter().find(|g| g.envelope_id == dest.id) {
		None => {
			let mut from = from;
			from.envelope_id = dest.id;
			from.save(conn).await?;
		}
		Some(to) => {
			let identical =
				to.kind == from.kind && to.amount_minor == from.amount_minor && to.target_date == from.target_date;
			if !identical {
				return Err(ApiError::validation(
					"The destination envelope already has a different goal; remove one goal before reassigning",
				));
			}
			from.destroy(conn).await?;
		}
	}
	Ok(())
}

async fn move_rules(conn: &impl Connection, source: &Envelope, dest: &Envelope) -> Result<(), ApiError> {
	let rules = TransactionRule::query().filter(|r| r.envelope_id.eq(source.id)).all(conn).await?;
	if rules.is_empty() {
		return Ok(());
	}
	if rules.iter().any(|r| r.entity_id != source.entity_id) {
		return Err(ApiError::validation("A transaction rule belongs to another entity"));
	}
	// A payee has at most one rule, so a rule of `source` never collides
	// with one of `dest` for the same payee; the merge branch below keeps
	// the old service's behaviour should that constraint ever loosen.
	let payees: Vec<_> = rules.iter().map(|r| r.payee_id).collect();
	let existing: HashMap<_, TransactionRule> = TransactionRule::query()
		.filter(|r| r.envelope_id.eq(dest.id) & r.payee_id.in_list(payees.clone()))
		.all(conn)
		.await?
		.into_iter()
		.map(|r| (r.payee_id, r))
		.collect();
	for mut rule in rules {
		match existing.get(&rule.payee_id) {
			None => {
				rule.envelope_id = dest.id;
				rule.save(conn).await?;
			}
			Some(other) if other.enabled != rule.enabled => {
				return Err(ApiError::validation(
					"The destination envelope already has a rule for this payee with a different enabled state",
				));
			}
			Some(_) => {
				rule.destroy(conn).await?;
			}
		}
	}
	Ok(())
}

async fn move_recurring(conn: &impl Connection, source: &Envelope, dest: &Envelope) -> Result<(), ApiError> {
	let rows = RecurringTransaction::query()
		.filter(|r| r.envelope_id.eq(Some(source.id)))
		.all(conn)
		.await?;
	for mut row in rows {
		if row.entity_id != source.entity_id {
			return Err(ApiError::validation("A recurring transaction belongs to another entity"));
		}
		row.envelope_id = Some(dest.id);
		row.save(conn).await?;
	}
	Ok(())
}

async fn move_template_lines(conn: &impl Connection, source: &Envelope, dest: &Envelope) -> Result<(), ApiError> {
	let lines = BudgetTemplateLine::query().filter(|l| l.envelope_id.eq(source.id)).all(conn).await?;
	if lines.is_empty() {
		return Ok(());
	}
	let template_ids: Vec<Id<BudgetTemplate>> = lines.iter().map(|l| l.template_id).collect();
	let templates = BudgetTemplate::query()
		.filter(|t| t.id.in_list(template_ids.clone()))
		.all(conn)
		.await?;
	let distinct: HashSet<_> = template_ids.iter().collect();
	if templates.len() != distinct.len() || templates.iter().any(|t| t.entity_id != source.entity_id) {
		return Err(ApiError::validation("A budget template belongs to another entity"));
	}
	let mut existing: HashMap<Id<BudgetTemplate>, BudgetTemplateLine> = BudgetTemplateLine::query()
		.filter(|l| l.envelope_id.eq(dest.id) & l.template_id.in_list(template_ids.clone()))
		.all(conn)
		.await?
		.into_iter()
		.map(|l| (l.template_id, l))
		.collect();
	for mut line in lines {
		match existing.remove(&line.template_id) {
			None => {
				line.envelope_id = dest.id;
				line.save(conn).await?;
			}
			Some(mut other) => {
				other.allocated_minor =
					checked_add(line.allocated_minor, other.allocated_minor, "Budget template line")?;
				line.destroy(conn).await?;
				other.save(conn).await?;
			}
		}
	}
	Ok(())
}

// ---- goals ----

/// Validates a goal's kind, amount and date.
fn require_goal(kind: &str, amount: i64, target: Option<Timestamp>) -> Result<(), ApiError> {
	if !GOAL_KINDS.contains(&kind) {
		return Err(ApiError::validation(format!("Unknown goal kind: {kind}")));
	}
	if amount <= 0 {
		return Err(ApiError::validation("amountMinor must be positive"));
	}
	if amount > MAX_SAFE_MINOR {
		return Err(ApiError::validation("amountMinor exceeds the safe minor-unit range"));
	}
	match (kind, target) {
		("targetByDate", None) => return Err(ApiError::validation("targetByDate needs a targetDate")),
		("targetByDate", Some(_)) => {}
		(_, Some(_)) => return Err(ApiError::validation(format!("{kind} does not accept a targetDate"))),
		(_, None) => {}
	}
	if let Some(date) = target
		&& (!is_civil(date) || date.year() < 1900)
	{
		return Err(ApiError::validation("targetDate must be a UTC calendar date"));
	}
	Ok(())
}

pub(super) async fn goal_upsert(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<GoalWire, ApiError> {
	let envelope_id = args.id::<Envelope>("envelopeId")?;
	let kind = args.str("kind")?.to_owned();
	let amount = args.i64("amountMinor")?;
	let target = match args.opt_str("targetDate")? {
		Some(raw) => Some(
			crate::api::budget::parse_timestamp(raw)
				.map_err(|_| ApiError::validation("targetDate must be a UTC calendar date"))?,
		),
		None => None,
	};
	require_goal(&kind, amount, target)?;
	let found = find_envelope(state, user_id, envelope_id, RoleLevel::Editor).await?;
	let row = state
		.db
		.transaction(async |tx| {
			let entity = lock_entity(tx, user_id, found.entity_id, "goal").await?;
			let envelope = lock_envelopes(tx, entity.id, &[envelope_id]).await?.remove(&envelope_id).expect("locked");
			if envelope.entity_id != entity.id {
				return Err(ApiError::validation("The envelope changed concurrently; retry the goal update"));
			}
			let existing = EnvelopeGoal::query().filter(|g| g.envelope_id.eq(envelope_id)).first(tx).await?;
			let goal = match existing {
				Some(mut goal) => {
					if goal.entity_id != entity.id {
						return Err(ApiError::validation("The envelope goal belongs to another entity"));
					}
					goal.kind = kind.clone();
					goal.amount_minor = amount;
					goal.target_date = target;
					goal.save(tx).await?;
					goal
				}
				None => {
					NewEnvelopeGoal {
						entity_id: entity.id,
						envelope_id,
						kind: kind.clone(),
						amount_minor: amount,
						target_date: target,
					}
					.insert(tx)
					.await?
				}
			};
			Ok::<_, ApiError>(goal)
		})
		.await?;
	Ok(goal_json(&row))
}

pub(super) async fn goal_list(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<GoalWire>, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	access::require(state, user_id, entity_id, RoleLevel::Viewer).await?;
	let mut rows = EnvelopeGoal::query().filter(|g| g.entity_id.eq(entity_id)).all(&state.db).await?;
	rows.sort_by(|a, b| {
		a.envelope_id
			.uuid()
			.cmp(&b.envelope_id.uuid())
			.then_with(|| a.id.uuid().cmp(&b.id.uuid()))
	});
	Ok(rows.iter().map(goal_json).collect())
}

pub(super) async fn goal_delete(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<(), ApiError> {
	let goal_id = args.id::<EnvelopeGoal>("goalId")?;
	let found = EnvelopeGoal::query()
		.filter(|g| g.id.eq(goal_id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Goal not found"))?;
	access::require(state, user_id, found.entity_id, RoleLevel::Editor)
		.await
		.map_err(|e| access::as_missing(e, "Goal not found"))?;
	state
		.db
		.transaction(async |tx| {
			let entity = lock_entity(tx, user_id, found.entity_id, "goal").await?;
			let envelope = lock_envelopes(tx, entity.id, &[found.envelope_id]).await?.remove(&found.envelope_id).expect("locked");
			if envelope.entity_id != entity.id {
				return Err(ApiError::validation("The goal envelope belongs to another entity"));
			}
			let Some(goal) = EnvelopeGoal::query().filter(|g| g.id.eq(goal_id)).first(tx).await? else {
				return Err(ApiError::not_found("Goal not found"));
			};
			if goal.envelope_id != found.envelope_id {
				return Err(ApiError::validation("The goal changed concurrently; retry the delete"));
			}
			goal.destroy(tx).await?;
			Ok::<_, ApiError>(())
		})
		.await
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn goal_rules_match_the_retired_service() {
		let date = chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc();
		assert!(require_goal("targetBalance", 100, None).is_ok());
		assert!(require_goal("targetBalance", 0, None).is_err());
		assert!(require_goal("targetBalance", MAX_SAFE_MINOR + 1, None).is_err());
		assert!(require_goal("targetByDate", 100, None).is_err());
		assert!(require_goal("targetByDate", 100, Some(date)).is_ok());
		assert!(require_goal("monthlyFunding", 100, Some(date)).is_err());
		assert!(require_goal("targetByDate", 100, Some(date + chrono::Duration::hours(3))).is_err());
	}
}
