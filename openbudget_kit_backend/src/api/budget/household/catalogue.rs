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
use openbudget_db::Account;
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
use openbudget_db::Tx;
use serde_json::json;
use uuid::Uuid;

use super::access;
use crate::api::state::RoleLevel;
use super::args::Args;
use super::args::is_civil;
use super::args::trimmed;
use super::locks;
use super::writer::MAX_SAFE_MINOR;
use crate::api::budget::CategoryWire;
use crate::api::budget::EnvelopeWire;
use crate::api::budget::GoalWire;
use crate::api::budget::Removal;
use crate::api::budget::category_json;
use crate::api::budget::envelope_json;
use crate::api::budget::goal_json;
use crate::api::budget::recurring_json;
use crate::api::budget::register::Register;
use crate::api::budget::transaction_line_json;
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

/// Checks a tax category code against the entity's catalogue: a universal
/// code for its kind anywhere, otherwise a code its country's rule pack
/// lists for its kind, as the earlier `TaxCatalogueValidation` did. The tax
/// module owns the catalogue, so both paths share its check.
fn require_tax_code(entity: &Entity, code: Option<&str>) -> Result<(), ApiError> {
	crate::api::tax::require_category_code(entity, code)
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

/// Creates a category at the end of `entity`'s plan. The caller holds the
/// entity's lock in this transaction and checked the role under it; the
/// import calls this so an imported group follows the same rules.
pub(in crate::api) async fn create_category_in(
	conn: &impl Connection,
	entity: &Entity,
	name: &str,
	is_hidden: bool,
) -> Result<Category, ApiError> {
	require_writable(entity, "category")?;
	let name = require_name(name)?;
	let sort_order = next_category_order(conn, entity.id).await?;
	Ok(NewCategory {
		entity_id: entity.id,
		name,
		sort_order,
		is_hidden,
	}
	.insert(conn)
	.await?)
}

/// Creates an envelope at the end of `category`, which must belong to
/// `entity`, under the same preconditions as [`create_category_in`]. Its tax
/// code is checked against the book's catalogue.
pub(in crate::api) async fn create_envelope_in(
	conn: &impl Connection,
	entity: &Entity,
	category_id: Id<Category>,
	name: &str,
	note: Option<&str>,
	tax_code: Option<&str>,
	is_hidden: bool,
) -> Result<Envelope, ApiError> {
	require_writable(entity, "envelope")?;
	let name = require_name(name)?;
	lock_categories(conn, entity.id, &[category_id]).await?;
	let tax_code = normalise_tax_code(tax_code);
	require_tax_code(entity, tax_code.as_deref())?;
	let sort_order = next_envelope_order(conn, category_id).await?;
	Ok(NewEnvelope {
		entity_id: entity.id,
		category_id,
		name,
		sort_order,
		note: trimmed(note),
		tax_category_code: tax_code,
		default_ledger_account_id: None,
		is_hidden,
	}
	.insert(conn)
	.await?)
}

/// Sets `envelope`'s goal, creating or replacing it, under the same
/// preconditions as [`create_category_in`].
pub(in crate::api) async fn set_goal_in(
	conn: &impl Connection,
	entity: &Entity,
	envelope_id: Id<Envelope>,
	kind: &str,
	amount: i64,
	target: Option<Timestamp>,
) -> Result<EnvelopeGoal, ApiError> {
	require_writable(entity, "goal")?;
	require_goal(kind, amount, target)?;
	let envelope = lock_envelopes(conn, entity.id, &[envelope_id]).await?.remove(&envelope_id).expect("locked");
	if envelope.entity_id != entity.id {
		return Err(ApiError::validation("The envelope changed concurrently; retry the goal update"));
	}
	let existing = EnvelopeGoal::query().filter(|g| g.envelope_id.eq(envelope_id)).first(conn).await?;
	Ok(match existing {
		Some(mut goal) => {
			if goal.entity_id != entity.id {
				return Err(ApiError::validation("The envelope goal belongs to another entity"));
			}
			goal.kind = kind.to_owned();
			goal.amount_minor = amount;
			goal.target_date = target;
			goal.save(conn).await?;
			goal
		}
		None => {
			NewEnvelopeGoal {
				entity_id: entity.id,
				envelope_id,
				kind: kind.to_owned(),
				amount_minor: amount,
				target_date: target,
			}
			.insert(conn)
			.await?
		}
	})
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
			let entity = lock_entity(tx, user_id, entity_id, "category").await?;
			create_category_in(tx, &entity, &name, false).await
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
			create_envelope_in(tx, &entity, category_id, &name, note.as_deref(), tax_code.as_deref(), false).await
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
///
/// A line on a transfer's outgoing leg moves the transfer, so the book of
/// its other leg must be writable by the caller too. Every such book is
/// found first and locked with this one in id order, through the register,
/// before any account or row; a transfer that appears in the meantime
/// rolls the delete back.
pub(super) async fn envelope_delete(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<BTreeSet<i32>, ApiError> {
	let id = args.id::<Envelope>("envelopeId")?;
	let reassign = args.opt_id::<Envelope>("reassignToEnvelopeId")?;
	let found = find_envelope(state, user_id, id, RoleLevel::Editor).await?;
	let seen = transfer_books(&state.db, id).await?;
	let mut books: Vec<Id<Entity>> = seen.iter().copied().collect();
	books.push(found.entity_id);
	let mut register = Register::lock_books(state, user_id, books, RoleLevel::Editor, false).await?;
	match delete_envelope_locked(&register, user_id, &found, id, reassign).await {
		Ok(months) => {
			register.settle_balances().await?;
			register.finish().await?;
			Ok(months)
		}
		Err(error) => Err(error),
	}
}

/// [`envelope_delete`] for a caller that has to ask twice: kept only when
/// `expected` is the fingerprint of what would go, and rolled back otherwise.
pub(super) async fn envelope_remove(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
	expected: Option<&str>,
) -> Result<Removal, ApiError> {
	let id = args.id::<Envelope>("envelopeId")?;
	let reassign = args.opt_id::<Envelope>("reassignToEnvelopeId")?;
	let found = find_envelope(state, user_id, id, RoleLevel::Editor).await?;
	let mut books: Vec<Id<Entity>> = transfer_books(&state.db, id).await?.into_iter().collect();
	books.push(found.entity_id);
	let mut register = Register::lock_books(state, user_id, books, RoleLevel::Editor, false).await?;
	let removal = envelope_removal(&register.tx, id, reassign, expected).await?;
	delete_envelope_locked(&register, user_id, &found, id, reassign).await?;
	register.settle_balances().await?;
	if removal.done {
		register.finish().await?;
	} else {
		register.tx.rollback().await?;
	}
	Ok(removal)
}

/// What deleting an envelope takes, or moves when `reassign` names where.
/// The book is locked, so nothing named here changes before the delete.
async fn envelope_removal(
	tx: &Tx,
	id: Id<Envelope>,
	reassign: Option<Id<Envelope>>,
	expected: Option<&str>,
) -> Result<Removal, ApiError> {
	let missing = || ApiError::not_found("Envelope not found");
	let envelope = Envelope::query().filter(|e| e.id.eq(id)).first(tx).await?.ok_or_else(missing)?;
	let currency = Entity::query().filter(|e| e.id.eq(envelope.entity_id)).one(tx).await?.base_currency_code;
	let destination = match reassign {
		Some(to) => Envelope::query().filter(|e| e.id.eq(to)).first(tx).await?,
		None => None,
	};
	let mut lines = TransactionLine::query().filter(|l| l.envelope_id.eq(Some(id))).all(tx).await?;
	lines.sort_by_key(|l| l.id.uuid());
	let mut months = MonthlyAllocation::query().filter(|m| m.envelope_id.eq(id)).all(tx).await?;
	months.sort_by_key(|m| (m.month, m.id.uuid()));
	let goal = EnvelopeGoal::query().filter(|g| g.envelope_id.eq(id)).first(tx).await?;
	let mut rules = TransactionRule::query().filter(|r| r.envelope_id.eq(id)).all(tx).await?;
	rules.sort_by_key(|r| r.id.uuid());
	let mut template_lines = BudgetTemplateLine::query().filter(|l| l.envelope_id.eq(id)).all(tx).await?;
	template_lines.sort_by_key(|l| l.id.uuid());
	let mut schedules = RecurringTransaction::query().filter(|r| r.envelope_id.eq(Some(id))).all(tx).await?;
	schedules.sort_by_key(|r| r.id.uuid());
	let going = json!({
		"envelope": {
			"envelopeId": envelope.id,
			"name": envelope.name,
			"note": envelope.note,
			"taxCategoryCode": envelope.tax_category_code,
		},
		"currencyCode": currency,
		"moveEverythingTo": destination.as_ref().map(|to| json!({ "envelopeId": to.id, "name": to.name })),
		"transactionLines": lines.len(),
		"assignedMonths": months
			.iter()
			.filter(|m| m.allocated_minor != 0)
			.map(|m| json!({ "month": m.month, "assignedMinor": m.allocated_minor }))
			.collect::<Vec<_>>(),
		"goal": goal.as_ref().map(|g| json!({
			"kind": g.kind,
			"amountMinor": g.amount_minor,
			"targetDate": g.target_date.map(|d| d.date_naive().to_string()),
		})),
		"rules": rules.len(),
		"templateLines": template_lines.len(),
		"scheduledTransactions": schedules.len(),
	});
	let rows = json!({
		"envelope": envelope_json(&envelope),
		"destination": destination.as_ref().map(envelope_json),
		"lines": lines.iter().map(transaction_line_json).collect::<Vec<_>>(),
		"months": months.iter().map(|m| (m.id.to_string(), m.month, m.allocated_minor)).collect::<Vec<_>>(),
		"goal": goal.as_ref().map(goal_json),
		"rules": rules.iter().map(|r| (r.id.to_string(), r.payee_id.to_string(), r.enabled)).collect::<Vec<_>>(),
		"templateLines": template_lines.iter().map(|l| (l.id.to_string(), l.allocated_minor)).collect::<Vec<_>>(),
		"schedules": schedules.iter().map(recurring_json).collect::<Vec<_>>(),
	});
	Ok(Removal::new(going, &rows, expected))
}

/// The books other than the envelope's own that hold a transfer leg paired
/// with a line coded to `envelope`.
async fn transfer_books(conn: &impl Connection, envelope: Id<Envelope>) -> Result<BTreeSet<Id<Entity>>, ApiError> {
	let lines = TransactionLine::query().filter(|l| l.envelope_id.eq(Some(envelope))).all(conn).await?;
	let ids: Vec<Id<Transaction>> = lines.iter().map(|l| l.transaction_id).collect();
	if ids.is_empty() {
		return Ok(BTreeSet::new());
	}
	let transfers = Transfer::query()
		.filter(|t| t.from_transaction_id.in_list(ids.clone()) | t.to_transaction_id.in_list(ids.clone()))
		.all(conn)
		.await?;
	let legs: Vec<Id<Transaction>> = transfers.iter().flat_map(|t| [t.from_transaction_id, t.to_transaction_id]).collect();
	if legs.is_empty() {
		return Ok(BTreeSet::new());
	}
	Ok(Transaction::query()
		.filter(|t| t.id.in_list(legs.clone()))
		.all(conn)
		.await?
		.into_iter()
		.map(|t| t.entity_id)
		.collect())
}

async fn delete_envelope_locked(
	register: &Register,
	user_id: Id<AuthAccount>,
	found: &Envelope,
	id: Id<Envelope>,
	reassign: Option<Id<Envelope>>,
) -> Result<BTreeSet<i32>, ApiError> {
	let tx = &register.tx;
	let entity = lock_entity(tx, user_id, found.entity_id, "envelope").await?;
	let now = transfer_books(tx, id).await?;
	if now.iter().any(|book| register.locked_book(*book).is_none()) {
		return Err(ApiError::validation(
			"A transfer was created while the envelope was being deleted; retry the delete",
		));
	}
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
	// Books, then accounts, then categories, then envelopes: the order every
	// writer takes, so two writers never wait on each other in a cycle.
	let lines = TransactionLine::query().filter(|l| l.envelope_id.eq(Some(id))).all(tx).await?;
	let header_ids: Vec<Id<Transaction>> = lines.iter().map(|l| l.transaction_id).collect();
	let headers = if header_ids.is_empty() {
		Vec::new()
	} else {
		Transaction::query().filter(|t| t.id.in_list(header_ids.clone())).all(tx).await?
	};
	let moving = match destination {
		Some(_) => Some(Moving::load(tx, headers).await?),
		None => None,
	};
	if let Some(moving) = &moving {
		// Every book these accounts belong to is locked above.
		locks::rows(tx, "account", &moving.account_ids(), locks::Mode::NoKeyUpdate).await?;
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
	match (&destination, moving) {
		(None, _) if !lines.is_empty() => {
			return Err(ApiError::validation(
				"An envelope used by transaction lines needs reassignToEnvelopeId",
			));
		}
		(None, _) => {
			// The earlier schema's `ON DELETE SET NULL`: a schedule that
			// named this envelope posts uncoded rather than against a
			// row that is gone, which the plan would total but not show.
			RecurringTransaction::update()
				.filter(|r| r.entity_id.eq(entity.id) & r.envelope_id.eq(Some(id)))
				.set(|r| r.envelope_id, None)
				.run(tx)
				.await?;
		}
		(Some(dest), moving) => {
			if let Some(moving) = moving {
				reassign_lines(register, &entity, &source, dest, moving).await?;
			}
			months = move_allocations(tx, &source, dest).await?;
			move_goal(tx, &source, dest).await?;
			move_rules(tx, &source, dest).await?;
			move_recurring(tx, &source, dest).await?;
			move_template_lines(tx, &source, dest).await?;
		}
	}
	source.destroy(tx).await?;
	Ok(months)
}

/// The rows a reassignment touches: the headers coded to the envelope, the
/// transfers among them and each transfer's other leg.
struct Moving {
	headers: Vec<Transaction>,
	transfers: Vec<Transfer>,
	peers: HashMap<Id<Transaction>, Transaction>,
	accounts: HashMap<Id<Account>, Account>,
}

impl Moving {
	async fn load(conn: &impl Connection, mut headers: Vec<Transaction>) -> Result<Self, ApiError> {
		headers.sort_by_key(|h| h.id.uuid());
		let ids: Vec<Id<Transaction>> = headers.iter().map(|h| h.id).collect();
		let transfers = if ids.is_empty() {
			Vec::new()
		} else {
			Transfer::query()
				.filter(|t| t.from_transaction_id.in_list(ids.clone()) | t.to_transaction_id.in_list(ids.clone()))
				.all(conn)
				.await?
		};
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
		let account_ids: Vec<Id<Account>> =
			headers.iter().chain(peers.values()).map(|t| t.account_id).collect();
		let accounts = if account_ids.is_empty() {
			HashMap::new()
		} else {
			Account::query()
				.filter(|a| a.id.in_list(account_ids.clone()))
				.all(conn)
				.await?
				.into_iter()
				.map(|a| (a.id, a))
				.collect()
		};
		Ok(Self { headers, transfers, peers, accounts })
	}

	fn account_ids(&self) -> Vec<Uuid> {
		self.accounts.keys().map(|id| id.uuid()).collect()
	}
}

/// Moves every line of `source` to `dest` under the register's edit rules,
/// as the earlier writer's reassignment did. A transfer moves only its
/// outgoing leg's line; the incoming leg never carries an envelope.
///
/// An ordinary movement is refused when reconciled, period-locked or
/// posted to the books from an import. A transfer is refused when either
/// leg is reconciled, its legs disagree, either book is archived or
/// period-locked, either account is closed, or a leg is dated past its
/// book's tomorrow. A ledger book records each edit in its audit trail and
/// steps the revision; an envelope-mode book does neither.
async fn reassign_lines(
	register: &Register,
	entity: &Entity,
	source: &Envelope,
	dest: &Envelope,
	moving: Moving,
) -> Result<(), ApiError> {
	let tx = &register.tx;
	let Moving { headers, transfers, peers, accounts } = moving;
	if headers.is_empty() {
		return Ok(());
	}
	if headers.iter().any(|h| h.entity_id != source.entity_id) {
		return Err(ApiError::forbidden("An envelope line belongs to another entity"));
	}
	let mut rows: Vec<Uuid> = headers.iter().chain(peers.values()).map(|t| t.id.uuid()).collect();
	rows.sort_unstable();
	locks::rows(tx, "transaction", &rows, locks::Mode::Update).await?;
	for header in headers {
		let transfer = transfers
			.iter()
			.find(|t| t.from_transaction_id == header.id || t.to_transaction_id == header.id);
		match transfer {
			Some(transfer) if transfer.to_transaction_id == header.id => {
				return Err(ApiError::validation("A transfer destination leg cannot carry an envelope"));
			}
			Some(transfer) => {
				let peer = peers
					.get(&transfer.to_transaction_id)
					.ok_or_else(|| ApiError::not_found("Transfer leg not found"))?;
				require_transfer_move(register, &accounts, &header, peer, entity, dest)?;
				for leg in [&header, peer] {
					register.require_transfer_leg_edit(leg).await?;
				}
			}
			None => {
				if header.status == "reconciled" {
					return Err(ApiError::validation("A reconciled transaction unlocks before its lines change"));
				}
				register.require_line_edit(&header).await?;
			}
		}
		let stored = TransactionLine::query().filter(|l| l.transaction_id.eq(header.id)).all(tx).await?;
		for line in &stored {
			if line.envelope_id == Some(source.id) {
				TransactionLine::update()
					.filter(|l| l.id.eq(line.id))
					.set(|l| l.envelope_id, Some(dest.id))
					.run(tx)
					.await?;
			}
		}
		let step = register.record_line_edit(&header, &stored).await?;
		if step > 0 {
			Transaction::update()
				.filter(|t| t.id.eq(header.id))
				.set(|t| t.revision, header.revision + step)
				.run(tx)
				.await?;
		}
	}
	Ok(())
}

/// The earlier writer's transfer checks before its envelope moves.
fn require_transfer_move(
	register: &Register,
	accounts: &HashMap<Id<Account>, Account>,
	from: &Transaction,
	to: &Transaction,
	entity: &Entity,
	dest: &Envelope,
) -> Result<(), ApiError> {
	if from.date != to.date || from.amount_minor >= 0 || to.amount_minor <= 0 {
		return Err(ApiError::validation(
			"The transfer legs are inconsistent; repair the transfer before reassigning its envelope",
		));
	}
	let (Some(from_account), Some(to_account)) = (accounts.get(&from.account_id), accounts.get(&to.account_id)) else {
		return Err(ApiError::validation("The transfer changed concurrently; retry the reassignment"));
	};
	if from.entity_id != from_account.entity_id
		|| to.entity_id != to_account.entity_id
		|| register.locked_book(to.entity_id).is_none()
	{
		return Err(ApiError::validation("The transfer changed concurrently; retry the reassignment"));
	}
	if from.status == "reconciled" || to.status == "reconciled" {
		return Err(ApiError::validation("A reconciled transfer unlocks before money can change"));
	}
	for account in [from_account, to_account] {
		if account.closed_at.is_some() {
			return Err(ApiError::validation("A closed account rejects transfers"));
		}
	}
	if !from_account.on_budget {
		return Err(ApiError::validation("An off-budget transfer cannot use an envelope"));
	}
	if to.entity_id == entity.id && to_account.on_budget {
		return Err(ApiError::validation("An internal transfer cannot use an envelope"));
	}
	if dest.entity_id != entity.id {
		return Err(ApiError::not_found("Destination envelope not found"));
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
			set_goal_in(tx, &entity, envelope_id, &kind, amount, target).await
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
	let found = find_goal(state, user_id, args).await?;
	state
		.db
		.transaction(async |tx| delete_goal_in(tx, user_id, &found).await.map(|_| ()))
		.await
}

/// [`goal_delete`] for a caller that has to ask twice: kept only when
/// `expected` is the fingerprint of what would go, and rolled back otherwise.
pub(super) async fn goal_remove(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
	expected: Option<&str>,
) -> Result<Removal, ApiError> {
	let found = find_goal(state, user_id, args).await?;
	let tx = state.db.begin().await?;
	let (goal, envelope, currency) = delete_goal_in(&tx, user_id, &found).await?;
	let going = json!({
		"goal": {
			"goalId": goal.id,
			"kind": goal.kind,
			"amountMinor": goal.amount_minor,
			"targetDate": goal.target_date.map(|d| d.date_naive().to_string()),
		},
		"envelopeName": envelope.name,
		"currencyCode": currency,
	});
	let removal = Removal::new(going, &json!(goal_json(&goal)), expected);
	if removal.done {
		tx.commit().await?;
	} else {
		tx.rollback().await?;
	}
	Ok(removal)
}

async fn find_goal(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<EnvelopeGoal, ApiError> {
	let goal_id = args.id::<EnvelopeGoal>("goalId")?;
	let found = EnvelopeGoal::query()
		.filter(|g| g.id.eq(goal_id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Goal not found"))?;
	access::require(state, user_id, found.entity_id, RoleLevel::Editor)
		.await
		.map_err(|e| access::as_missing(e, "Goal not found"))?;
	Ok(found)
}

/// Deletes the goal under its book's and envelope's locks, answering the
/// goal as it was, its envelope and the book's currency.
async fn delete_goal_in(
	tx: &Tx,
	user_id: Id<AuthAccount>,
	found: &EnvelopeGoal,
) -> Result<(EnvelopeGoal, Envelope, String), ApiError> {
	let entity = lock_entity(tx, user_id, found.entity_id, "goal").await?;
	let envelope = lock_envelopes(tx, entity.id, &[found.envelope_id]).await?.remove(&found.envelope_id).expect("locked");
	if envelope.entity_id != entity.id {
		return Err(ApiError::validation("The goal envelope belongs to another entity"));
	}
	let Some(goal) = EnvelopeGoal::query().filter(|g| g.id.eq(found.id)).first(tx).await? else {
		return Err(ApiError::not_found("Goal not found"));
	};
	if goal.envelope_id != found.envelope_id {
		return Err(ApiError::validation("The goal changed concurrently; retry the delete"));
	}
	goal.clone().destroy(tx).await?;
	Ok((goal, envelope, entity.base_currency_code))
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
