//! Accounts, balances and valuations, ported from the earlier server's
//! `AccountService`, `AccountValuationService` and `AccountBalanceService`.
//!
//! Every write locks the entity row, then the account, re-reads both and
//! checks the entity is not archived, so a racing archive, close or delete
//! is seen before anything changes. Opening balances go through
//! [`writer::insert`], so their FX rate and base amount are real: a missing
//! quote fails the whole create.

use std::collections::HashMap;
use std::collections::HashSet;

use chrono::Datelike;
use chrono::Duration;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Account;
use openbudget_db::AccountValuation;
use openbudget_db::Connection;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Institution;
use openbudget_db::JournalLine;
use openbudget_db::NewAccount;
use openbudget_db::NewAccountValuation;
use openbudget_db::Transaction;
use serde::Serialize;

use super::access;
use crate::api::state::RoleLevel;
use super::args::Args;
use super::args::civil_date;
use super::args::is_civil;
use super::args::trimmed;
use super::clock;
use super::entities::require_currency;
use super::locks;
use super::writer;
use super::writer::LIABILITIES;
use super::writer::MAX_SAFE_MINOR;
use crate::api::budget::register::Register;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;

/// Every account kind the API accepts.
const KINDS: &[&str] = &[
	"cash",
	"checking",
	"savings",
	"creditCard",
	"loan",
	"mortgage",
	"investment",
	"crypto",
	"property",
	"vehicle",
	"otherAsset",
	"otherLiability",
];

/// Kinds that may sit on budget.
const BUDGETABLE: &[&str] = &["cash", "checking", "savings", "creditCard"];

/// The full account row as the API returns it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AccountWire {
	id: String,
	entity_id: String,
	name: String,
	kind: String,
	currency_code: String,
	balance_source: String,
	balance_minor: i64,
	on_budget: bool,
	institution_id: Option<String>,
	reported_balance_minor: Option<i64>,
	reported_balance_at: Option<String>,
	ledger_account_id: Option<String>,
	reconciled_through_date: Option<String>,
	note: Option<String>,
	sort_order: i32,
	closed_at: Option<String>,
	created_at: String,
	updated_at: String,
}

pub(super) fn wire(a: &Account) -> AccountWire {
	AccountWire {
		id: a.id.to_string(),
		entity_id: a.entity_id.to_string(),
		name: a.name.clone(),
		kind: a.kind.clone(),
		currency_code: a.currency_code.clone(),
		balance_source: a.balance_source.clone(),
		balance_minor: a.balance_minor,
		on_budget: a.on_budget,
		institution_id: a.institution_id.map(|id| id.to_string()),
		reported_balance_minor: a.reported_balance_minor,
		reported_balance_at: a.reported_balance_at.map(clock::iso),
		ledger_account_id: a.ledger_account_id.map(|id| id.to_string()),
		reconciled_through_date: a.reconciled_through_date.map(clock::iso),
		note: a.note.clone(),
		sort_order: a.sort_order,
		closed_at: a.closed_at.map(clock::iso),
		created_at: clock::iso(a.created_at),
		updated_at: clock::iso(a.updated_at),
	}
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ValuationWire {
	id: String,
	account_id: String,
	valuation_date: String,
	value_minor: i64,
	source: String,
	note: Option<String>,
	created_at: String,
	updated_at: String,
}

fn valuation_wire(v: &AccountValuation) -> ValuationWire {
	ValuationWire {
		id: v.id.to_string(),
		account_id: v.account_id.to_string(),
		valuation_date: clock::iso(v.valuation_date),
		value_minor: v.value_minor,
		source: v.source.clone(),
		note: v.note.clone(),
		created_at: clock::iso(v.created_at),
		updated_at: clock::iso(v.updated_at),
	}
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BalancesWire {
	account_id: String,
	currency_code: String,
	balance_minor: i64,
	/// Cleared and reconciled transactions.
	cleared_minor: i64,
	uncleared_minor: i64,
	reported_balance_minor: Option<i64>,
	reported_balance_at: Option<String>,
	reconciled_through_date: Option<String>,
}

fn is_liability(kind: &str) -> bool {
	LIABILITIES.contains(&kind)
}

fn require_kind(raw: &str) -> Result<String, ApiError> {
	if !KINDS.contains(&raw) {
		return Err(ApiError::validation(format!("Unknown account kind: {raw}")));
	}
	Ok(raw.to_owned())
}

fn default_source(kind: &str) -> &'static str {
	match kind {
		"investment" | "crypto" | "property" | "vehicle" | "otherAsset" => "valuations",
		_ => "transactions",
	}
}

/// The balance sources a kind may use.
fn allowed_sources(kind: &str) -> &'static [&'static str] {
	match kind {
		"cash" | "checking" | "savings" | "creditCard" => &["transactions"],
		"crypto" | "property" | "vehicle" => &["valuations"],
		_ => &["transactions", "valuations"],
	}
}

fn require_source(kind: &str, requested: Option<&str>) -> Result<String, ApiError> {
	let source = requested.unwrap_or_else(|| default_source(kind));
	if !["transactions", "valuations"].contains(&source) {
		return Err(ApiError::validation(format!("Unknown balance source: {source}")));
	}
	if !allowed_sources(kind).contains(&source) {
		return Err(ApiError::validation(format!(
			"{kind} accounts cannot use {source} balances"
		)));
	}
	Ok(source.to_owned())
}

fn require_budgetable(kind: &str, source: &str, on_budget: bool) -> Result<(), ApiError> {
	if !on_budget {
		return Ok(());
	}
	if !BUDGETABLE.contains(&kind) {
		return Err(ApiError::validation(format!("{kind} accounts cannot be on budget")));
	}
	if source != "transactions" {
		return Err(ApiError::validation(
			"An on-budget account needs transaction-sourced balances",
		));
	}
	Ok(())
}

fn require_name(raw: &str) -> Result<String, ApiError> {
	let name = raw.trim();
	if name.is_empty() {
		return Err(ApiError::validation("Name is required"));
	}
	Ok(name.to_owned())
}

fn require_writable(entity: &Entity) -> Result<(), ApiError> {
	if entity.archived_at.is_some() {
		return Err(ApiError::validation("An archived entity rejects account changes"));
	}
	Ok(())
}

async fn require_institution(
	conn: &impl Connection,
	institution: Option<Id<Institution>>,
) -> Result<(), ApiError> {
	let Some(id) = institution else {
		return Ok(());
	};
	if !Institution::query().filter(|i| i.id.eq(id)).exists(conn).await? {
		return Err(ApiError::not_found("Institution not found"));
	}
	Ok(())
}

async fn find(state: &BackendState, account_id: Id<Account>) -> Result<Account, ApiError> {
	Account::query()
		.filter(|a| a.id.eq(account_id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Account not found"))
}

/// Resolves the account and the caller's access before a transaction.
async fn resolve(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	account_id: Id<Account>,
	permission: RoleLevel,
) -> Result<(Entity, Account), ApiError> {
	let account = find(state, account_id).await?;
	let (entity, _) = access::require(state, user_id, account.entity_id, permission)
		.await
		.map_err(|e| access::as_missing(e, "Account not found"))?;
	Ok((entity, account))
}

/// Inside the write transaction: locks the entity, checks the caller's
/// role again, then locks the account and re-reads both. A concurrently
/// deleted account is `NotFound`.
async fn lock_account(
	conn: &impl Connection,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	account_id: Id<Account>,
) -> Result<(Entity, Account), ApiError> {
	let actor = locks::Actor::User(user_id, RoleLevel::Editor);
	let entity = locks::entity(conn, entity_id, locks::Mode::NoKeyUpdate, actor).await?;
	locks::rows_in(conn, "account", entity_id, &[account_id.uuid()], locks::Mode::Update).await?;
	let account = Account::query()
		.filter(|a| a.id.eq(account_id) & a.entity_id.eq(entity_id))
		.first(conn)
		.await?
		.ok_or_else(|| ApiError::not_found("Account not found"))?;
	require_writable(&entity)?;
	Ok((entity, account))
}

/// A new money account, before its opening balance.
pub(in crate::api) struct NewMoneyAccount {
	pub(in crate::api) name: String,
	pub(in crate::api) kind: String,
	pub(in crate::api) currency_code: String,
	/// `None` takes the kind's own source.
	pub(in crate::api) balance_source: Option<String>,
	pub(in crate::api) on_budget: bool,
	pub(in crate::api) institution_id: Option<Id<Institution>>,
	pub(in crate::api) note: Option<String>,
}

/// Creates an account in `entity`, whose row the caller has locked in this
/// transaction and whose caller's role it has checked under that lock.
///
/// The account is validated as `account/create` validates it, placed after
/// the book's other accounts, and, in a ledger book, linked into the chart
/// in the same transaction, so no writer (the import included) makes an
/// account another rule would refuse or one without its ledger link.
pub(in crate::api) async fn create_in_transaction(
	tx: &openbudget_db::Tx,
	entity: &Entity,
	user_id: Id<AuthAccount>,
	input: NewMoneyAccount,
) -> Result<Account, ApiError> {
	require_writable(entity)?;
	let name = require_name(&input.name)?;
	let kind = require_kind(&input.kind)?;
	let currency = require_currency(&input.currency_code)?;
	let source = require_source(&kind, input.balance_source.as_deref())?;
	require_budgetable(&kind, &source, input.on_budget)?;
	require_institution(tx, input.institution_id).await?;
	let sort_order = next_sort_order(tx, entity.id).await?;
	let mut account = NewAccount {
		entity_id: entity.id,
		name,
		kind,
		currency_code: currency,
		balance_source: source,
		balance_minor: 0,
		on_budget: input.on_budget,
		institution_id: input.institution_id,
		plaid_connection_id: None,
		plaid_account_id: None,
		reported_balance_minor: None,
		reported_balance_at: None,
		ledger_account_id: None,
		reconciled_through_date: None,
		note: trimmed(input.note.as_deref()),
		sort_order,
		closed_at: None,
	}
	.insert(tx)
	.await?;
	if entity.accounting_mode == "ledger" {
		crate::api::books::attach_money_account(tx, entity, &mut account, user_id).await?;
	}
	Ok(account)
}

pub(super) async fn create(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<AccountWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let name = require_name(args.str("name")?)?;
	// The earlier server's contract: `kind` and `currencyCode` are required,
	// and an omitted `onBudget` is off budget, so an opening balance never
	// lands in Ready to Assign unless the caller asked for it.
	let kind = require_kind(args.str("kind")?)?;
	let currency = require_currency(args.str("currencyCode")?)?;
	let source = require_source(&kind, args.opt_str("balanceSource")?)?;
	let on_budget = args.opt_bool("onBudget")?.unwrap_or(false);
	require_budgetable(&kind, &source, on_budget)?;
	let opening = args.opt_i64("openingBalanceMinor")?;
	if let Some(amount) = opening {
		writer::require_safe(amount, "openingBalanceMinor")?;
	}
	let opening_date = match args.opt_str("openingDate")? {
		Some(raw) => Some(civil_date(raw, "openingDate")?),
		None => None,
	};
	let institution = args.opt_id::<Institution>("institutionId")?;
	let note = trimmed(args.opt_str("note")?);
	access::require(state, user_id, entity_id, RoleLevel::Editor).await?;

	let account = state
		.db
		.transaction(async |tx| {
			let actor = locks::Actor::User(user_id, RoleLevel::Editor);
			let entity = locks::entity(tx, entity_id, locks::Mode::NoKeyUpdate, actor).await?;
			require_writable(&entity)?;
			let today = clock::today(&entity)?;
			let date = opening_date.unwrap_or(today);
			if date.year() < 1900 {
				return Err(ApiError::validation("openingDate must be a UTC calendar date"));
			}
			let latest = if source == "valuations" { today } else { today + Duration::days(1) };
			if date > latest {
				return Err(ApiError::validation("openingDate is after the account source allows"));
			}
			let mut account = create_in_transaction(
				tx,
				&entity,
				user_id,
				NewMoneyAccount {
					name: name.clone(),
					kind: kind.clone(),
					currency_code: currency.clone(),
					balance_source: Some(source.clone()),
					on_budget,
					institution_id: institution,
					note: note.clone(),
				},
			)
			.await?;
			if let Some(amount) = opening {
				if source == "transactions" {
					if amount != 0 {
						writer::insert(
							tx,
							&entity,
							&account,
							writer::Draft {
								date,
								amount_minor: amount,
								kind: "openingBalance",
								payee_id: None,
								description: String::new(),
								memo: None,
								external_id: None,
								recurring_id: None,
								lines: Vec::new(),
							},
						)
						.await?;
					}
				} else {
					NewAccountValuation {
						account_id: account.id,
						valuation_date: date,
						value_minor: amount,
						source: "manual".to_owned(),
						note: None,
					}
					.insert(tx)
					.await?;
					refresh_valuation(tx, account.id).await?;
				}
				account = Account::query().filter(|a| a.id.eq(account.id)).one(tx).await?;
			}
			Ok::<_, ApiError>(account)
		})
		.await
		.inspect_err(|err| super::super::reports::fx::backfill_error(state, err))?;
	Ok(wire(&account))
}

async fn next_sort_order(conn: &impl Connection, entity_id: Id<Entity>) -> Result<i32, ApiError> {
	Ok(Account::query()
		.filter(|a| a.entity_id.eq(entity_id))
		.order_by(|a| a.sort_order.desc())
		.first(conn)
		.await?
		.map_or(0, |a| a.sort_order.saturating_add(1)))
}

/// Recomputes a valuations account's cached balance from its latest-dated
/// valuation, or zero when none is left. Only the balance is written.
pub(in crate::api) async fn refresh_valuation(
	conn: &impl Connection,
	account_id: Id<Account>,
) -> Result<(), ApiError> {
	let latest = AccountValuation::query()
		.filter(|v| v.account_id.eq(account_id))
		.order_by(|v| v.valuation_date.desc())
		.first(conn)
		.await?;
	Account::update()
		.filter(|a| a.id.eq(account_id))
		.set(|a| a.balance_minor, latest.map_or(0, |v| v.value_minor))
		.set(|a| a.updated_at, leptoskit_db::now())
		.run(conn)
		.await?;
	Ok(())
}

/// Writes the columns the account handlers own and leaves the cached
/// balance alone. The register and the wallet writer move that balance in
/// place, so a whole-row save could put back one read before their commit.
async fn save_owned(conn: &impl Connection, account: &mut Account) -> Result<(), ApiError> {
	account.updated_at = leptoskit_db::now();
	Account::update()
		.filter(|a| a.id.eq(account.id))
		.set(|a| a.name, account.name.clone())
		.set(|a| a.kind, account.kind.clone())
		.set(|a| a.on_budget, account.on_budget)
		.set(|a| a.institution_id, account.institution_id)
		.set(|a| a.note, account.note.clone())
		.set(|a| a.sort_order, account.sort_order)
		.set(|a| a.closed_at, account.closed_at)
		.set(|a| a.updated_at, account.updated_at)
		.run(conn)
		.await?;
	Ok(())
}

fn sort_accounts(rows: &mut [Account]) {
	rows.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then_with(|| a.id.uuid().cmp(&b.id.uuid())));
}

pub(super) async fn list(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<AccountWire>, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	access::require(state, user_id, entity_id, RoleLevel::Viewer).await?;
	let mut rows = Account::query().filter(|a| a.entity_id.eq(entity_id)).all(&state.db).await?;
	sort_accounts(&mut rows);
	Ok(rows.iter().map(wire).collect())
}

/// Accounts across every entity the caller owns, entity order first.
pub(super) async fn list_all(
	state: &BackendState,
	user_id: Id<AuthAccount>,
) -> Result<Vec<AccountWire>, ApiError> {
	let mut entities = Entity::query().filter(|e| e.owner_id.eq(user_id)).all(&state.db).await?;
	entities.retain(|e| crate::api::state::budget_granted(e.id));
	if entities.is_empty() {
		return Ok(Vec::new());
	}
	entities.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then_with(|| a.id.uuid().cmp(&b.id.uuid())));
	let order: HashMap<Id<Entity>, usize> = entities.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
	let ids: Vec<Id<Entity>> = entities.iter().map(|e| e.id).collect();
	let mut rows = Account::query().filter(|a| a.entity_id.in_list(ids)).all(&state.db).await?;
	sort_accounts(&mut rows);
	rows.sort_by_key(|a| order[&a.entity_id]);
	Ok(rows.iter().map(wire).collect())
}

pub(super) async fn get(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<AccountWire, ApiError> {
	let (_, account) = resolve(state, user_id, args.id("accountId")?, RoleLevel::Viewer).await?;
	Ok(wire(&account))
}

/// Whether `from` may become `to`: same liability flag and the same set of
/// allowed balance sources.
fn kind_change_allowed(from: &str, to: &str) -> bool {
	is_liability(from) == is_liability(to) && allowed_sources(from) == allowed_sources(to)
}

pub(super) async fn update(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<AccountWire, ApiError> {
	let account_id = args.id::<Account>("accountId")?;
	let name = args.opt_str("name")?.map(require_name).transpose()?;
	let kind = args.opt_str("kind")?.map(require_kind).transpose()?;
	let on_budget = args.opt_bool("onBudget")?;
	let institution = args.opt_id::<Institution>("institutionId")?;
	let clear_institution = args.flag("clearInstitution")?;
	let note = args.opt_str("note")?.map(|n| trimmed(Some(n)));
	let sort_order = args.opt_i32("sortOrder")?;
	let (entity, _) = resolve(state, user_id, account_id, RoleLevel::Editor).await?;

	let account = state
		.db
		.transaction(async |tx| {
			let (_, mut account) = lock_account(tx, user_id, entity.id, account_id).await?;
			if let Some(kind) = &kind
				&& *kind != account.kind
			{
				if !kind_change_allowed(&account.kind, kind) {
					return Err(ApiError::validation(
						"An account kind changes only within one liability and source group",
					));
				}
				account.kind = kind.clone();
			}
			// The kind's rule speaks first, as in the earlier server: a loan
			// asked onto the budget is refused for being a loan, whatever its
			// history.
			require_budgetable(&account.kind, &account.balance_source, on_budget.unwrap_or(account.on_budget))?;
			if let Some(next) = on_budget
				&& next != account.on_budget
			{
				let ordinary = Transaction::query()
					.filter(|t| t.account_id.eq(account_id) & t.kind.ne("openingBalance".to_owned()))
					.exists(tx)
					.await?;
				if ordinary {
					return Err(ApiError::validation("onBudget is fixed once the account has transactions"));
				}
				account.on_budget = next;
			}
			require_budgetable(&account.kind, &account.balance_source, account.on_budget)?;
			if clear_institution {
				account.institution_id = None;
			} else if institution.is_some() {
				require_institution(tx, institution).await?;
				account.institution_id = institution;
			}
			if let Some(name) = &name {
				account.name = name.clone();
			}
			if let Some(note) = &note {
				account.note = note.clone();
			}
			if let Some(order) = sort_order {
				account.sort_order = order;
			}
			save_owned(tx, &mut account).await?;
			Ok::<_, ApiError>(account)
		})
		.await?;
	Ok(wire(&account))
}

pub(super) async fn reorder(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<AccountWire>, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let ids = args.ids::<Account>("accountIds")?;
	let unique: HashSet<Id<Account>> = ids.iter().copied().collect();
	if unique.len() != ids.len() {
		return Err(ApiError::validation("reorder rejects duplicate account ids"));
	}
	access::require(state, user_id, entity_id, RoleLevel::Editor).await?;
	let rows = state
		.db
		.transaction(async |tx| {
			let actor = locks::Actor::User(user_id, RoleLevel::Editor);
			let entity = locks::entity(tx, entity_id, locks::Mode::NoKeyUpdate, actor).await?;
			require_writable(&entity)?;
			// Lock before reading, so the rows returned carry current balances.
			let uuids: Vec<uuid::Uuid> = ids.iter().map(|id| id.uuid()).collect();
			locks::rows_in(tx, "account", entity_id, &uuids, locks::Mode::NoKeyUpdate).await?;
			let current = Account::query().filter(|a| a.entity_id.eq(entity_id)).all(tx).await?;
			let existing: HashSet<Id<Account>> = current.iter().map(|a| a.id).collect();
			if existing != unique {
				return Err(ApiError::validation("reorder needs every account of the entity exactly once"));
			}
			let mut by_id: HashMap<Id<Account>, Account> = current.into_iter().map(|a| (a.id, a)).collect();
			let mut out = Vec::with_capacity(ids.len());
			for (index, id) in ids.iter().enumerate() {
				let mut account = by_id.remove(id).expect("checked above");
				let order = i32::try_from(index).unwrap_or(i32::MAX);
				if account.sort_order != order {
					account.sort_order = order;
					save_owned(tx, &mut account).await?;
				}
				out.push(account);
			}
			Ok::<_, ApiError>(out)
		})
		.await?;
	Ok(rows.iter().map(wire).collect())
}

/// Closes (`closed = true`) or reopens an account. Closing needs a zero
/// cached balance.
pub(super) async fn set_closed(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
	closed: bool,
) -> Result<AccountWire, ApiError> {
	let account_id = args.id::<Account>("accountId")?;
	let (entity, _) = resolve(state, user_id, account_id, RoleLevel::Editor).await?;
	let account = state
		.db
		.transaction(async |tx| {
			let (_, mut account) = lock_account(tx, user_id, entity.id, account_id).await?;
			if closed {
				if account.balance_minor != 0 {
					return Err(ApiError::validation("An account closes only at a zero balance"));
				}
				if account.closed_at.is_none() {
					account.closed_at = Some(leptoskit_db::now());
					save_owned(tx, &mut account).await?;
				}
			} else if account.closed_at.is_some() {
				account.closed_at = None;
				save_owned(tx, &mut account).await?;
			}
			Ok::<_, ApiError>(account)
		})
		.await?;
	Ok(wire(&account))
}

async fn require_journal_free(conn: &impl Connection, account: &Account) -> Result<(), ApiError> {
	let Some(ledger) = account.ledger_account_id else {
		return Ok(());
	};
	let ledger = Id::from_uuid(ledger);
	if JournalLine::query().filter(|l| l.ledger_account_id.eq(ledger)).exists(conn).await? {
		return Err(ApiError::validation("A ledger account with journal lines cannot be deleted"));
	}
	Ok(())
}

/// Deletes the account with its transactions and valuations.
///
/// Each transfer is deleted through the register's own delete, both legs,
/// so the surviving peer's balance is reversed and every leg is held to its
/// own book's rules: the caller's role there, its period lock, a reconciled
/// leg, a posted import and the ledger audit. As the earlier writer did, the
/// transfers are found first, then every book they reach is locked in id
/// order, then every account in id order, and the transfers are read again:
/// one that landed meanwhile on an account not locked fails the delete with
/// a retry message instead of breaking the lock order.
pub(super) async fn delete(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<(), ApiError> {
	let account_id = args.id::<Account>("accountId")?;
	let (entity, _) = resolve(state, user_id, account_id, RoleLevel::Editor).await?;
	let seen = writer::transfer_reach(&state.db, account_id).await?;
	let mut books: Vec<Id<Entity>> = seen.books.iter().copied().collect();
	books.push(entity.id);
	let mut register = Register::lock_books(state, user_id, books, RoleLevel::Editor, false).await?;
	match delete_locked(&mut register, entity.id, account_id, &seen).await {
		Ok(()) => register.finish().await,
		// Dropping the register rolls its transaction back.
		Err(error) => Err(error),
	}
}

async fn delete_locked(
	register: &mut Register,
	entity_id: Id<Entity>,
	account_id: Id<Account>,
	seen: &writer::Reach,
) -> Result<(), ApiError> {
	let locked: Vec<uuid::Uuid> = seen.accounts.iter().copied().collect();
	locks::rows(&register.tx, "account", &locked, locks::Mode::Update).await?;
	let account = Account::query()
		.filter(|a| a.id.eq(account_id) & a.entity_id.eq(entity_id))
		.first(&register.tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Account not found"))?;
	let now = writer::transfer_reach(&register.tx, account_id).await?;
	if !now.accounts.is_subset(&seen.accounts) || now.books.iter().any(|b| register.locked_book(*b).is_none()) {
		return Err(ApiError::validation(
			"A transfer was created while the account was being deleted; retry the delete",
		));
	}
	for book in now.books.iter().chain([&entity_id]) {
		require_writable(register.locked_book(*book).expect("locked above"))?;
	}
	require_journal_free(&register.tx, &account).await?;
	for leg in now.legs {
		// Both legs of a pair can sit in this account; the first delete took both.
		if Transaction::query().filter(|t| t.id.eq(leg)).exists(&register.tx).await? {
			register.delete_transaction(leg).await?;
		}
	}
	register.settle_balances().await?;
	// The account's document links (and its transactions') go with it; the
	// documents themselves stay in the inbox.
	crate::api::books::unlink_for_account(&register.tx, entity_id, account_id).await?;
	account.destroy(&register.tx).await?;
	Ok(())
}

pub(super) async fn balances(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<BalancesWire, ApiError> {
	let (_, account) = resolve(state, user_id, args.id("accountId")?, RoleLevel::Viewer).await?;
	let (cleared, uncleared) = if account.balance_source == "transactions" {
		crate::api::sql_agg::account_balances_by_status(&state.db, account.id).await?
	} else {
		(0, 0)
	};
	Ok(BalancesWire {
		account_id: account.id.to_string(),
		currency_code: account.currency_code.clone(),
		balance_minor: account.balance_minor,
		cleared_minor: cleared,
		uncleared_minor: uncleared,
		reported_balance_minor: account.reported_balance_minor,
		reported_balance_at: account.reported_balance_at.map(clock::iso),
		reconciled_through_date: account.reconciled_through_date.map(clock::iso),
	})
}

pub(super) async fn list_valuations(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<ValuationWire>, ApiError> {
	let (_, account) = resolve(state, user_id, args.id("accountId")?, RoleLevel::Viewer).await?;
	let mut rows = AccountValuation::query()
		.filter(|v| v.account_id.eq(account.id))
		.all(&state.db)
		.await?;
	rows.sort_by(|a, b| {
		b.valuation_date
			.cmp(&a.valuation_date)
			.then_with(|| a.id.uuid().cmp(&b.id.uuid()))
	});
	Ok(rows.iter().map(valuation_wire).collect())
}

fn valuation_invalid() -> ApiError {
	ApiError::validation("Invalid account valuation")
}

/// Locks a valuations account for a valuation write, in the wallet
/// writer's order (entity, then account; the wallet row is never taken
/// here), and checks the caller and the account again under the lock.
async fn lock_valuation_account(
	conn: &impl Connection,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	account_id: Id<Account>,
) -> Result<(Entity, Account), ApiError> {
	let (entity, account) = lock_account(conn, user_id, entity_id, account_id).await?;
	if account.closed_at.is_some() {
		return Err(ApiError::validation("A closed account rejects valuations"));
	}
	Ok((entity, account))
}

/// Upserts the valuation for one date and refreshes the cached balance to
/// the latest-dated valuation.
pub(super) async fn set_valuation(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<ValuationWire, ApiError> {
	let account_id = args.id::<Account>("accountId")?;
	let date = crate::api::budget::parse_timestamp(args.str("valuationDate")?).map_err(|_| valuation_invalid())?;
	let value = args.i64("valueMinor")?;
	let note = trimmed(args.opt_str("note")?);
	let (entity, _) = resolve(state, user_id, account_id, RoleLevel::Editor).await?;
	let saved = state
		.db
		.transaction(async |tx| {
			let (entity, account) = lock_valuation_account(tx, user_id, entity.id, account_id).await?;
			// The reports' test, so a legacy "manual" valued asset is included.
			if !crate::api::budget::reports::valuation_account(&account)
				|| !is_civil(date)
				|| date.year() < 1900
				|| date > clock::today(&entity)?
				|| !(-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(&value)
			{
				return Err(valuation_invalid());
			}
			let existing = AccountValuation::query()
				.filter(|v| v.account_id.eq(account_id) & v.valuation_date.eq(date))
				.first(tx)
				.await?;
			let row = match existing {
				Some(mut row) => {
					row.value_minor = value;
					row.note = note.clone();
					row.source = "manual".to_owned();
					row.save(tx).await?;
					row
				}
				None => {
					NewAccountValuation {
						account_id,
						valuation_date: date,
						value_minor: value,
						source: "manual".to_owned(),
						note: note.clone(),
					}
					.insert(tx)
					.await?
				}
			};
			refresh_valuation(tx, account_id).await?;
			Ok::<_, ApiError>(row)
		})
		.await?;
	Ok(valuation_wire(&saved))
}

pub(super) async fn delete_valuation(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<(), ApiError> {
	let valuation_id = args.id::<AccountValuation>("valuationId")?;
	let valuation = AccountValuation::query()
		.filter(|v| v.id.eq(valuation_id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Valuation not found"))?;
	let (entity, _) = resolve(state, user_id, valuation.account_id, RoleLevel::Editor)
		.await
		.map_err(|e| access::as_missing(e, "Valuation not found"))?;
	state
		.db
		.transaction(async |tx| {
			lock_valuation_account(tx, user_id, entity.id, valuation.account_id).await?;
			let Some(row) = AccountValuation::query().filter(|v| v.id.eq(valuation_id)).first(tx).await? else {
				return Err(ApiError::not_found("Valuation not found"));
			};
			row.destroy(tx).await?;
			refresh_valuation(tx, valuation.account_id).await?;
			Ok::<_, ApiError>(())
		})
		.await
}

/// Balance of `account` at the end of its history, for tests.
#[cfg(test)]
pub(super) async fn sum_of(conn: &impl Connection, account_id: Id<Account>) -> i64 {
	Transaction::query()
		.filter(|t| t.account_id.eq(account_id))
		.all(conn)
		.await
		.unwrap()
		.iter()
		.map(|t| t.amount_minor)
		.sum()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn kind_changes_stay_inside_one_group() {
		assert!(kind_change_allowed("checking", "savings"));
		assert!(!kind_change_allowed("checking", "investment"));
		assert!(!kind_change_allowed("creditCard", "cash"));
		assert!(kind_change_allowed("investment", "otherAsset"));
		assert!(kind_change_allowed("loan", "mortgage"));
	}

	#[test]
	fn sources_follow_the_kind() {
		assert_eq!(require_source("property", None).unwrap(), "valuations");
		assert_eq!(require_source("loan", None).unwrap(), "transactions");
		assert!(require_source("checking", Some("valuations")).is_err());
		assert!(require_source("property", Some("transactions")).is_err());
		assert!(require_source("investment", Some("transactions")).is_ok());
	}
}
