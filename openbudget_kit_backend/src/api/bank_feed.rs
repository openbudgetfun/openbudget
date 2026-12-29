//! What a linked bank says, kept as the bank says it, and how it becomes
//! register rows.
//!
//! Nothing here is about one bank. A provider (Plaid today) reports bank
//! accounts and transactions in the terms of [`BankAccount`] and
//! [`Movement`]. Each bank account is a `bank_feed` row, which the person
//! can point at an account they already have, and each transaction is a
//! `bank_entry` row that remembers the register row it became. That memory
//! is what lets a later change by the bank reach the same row, and an entry
//! the person typed stand for the bank's own.
//!
//! - [`record`] keeps what the bank reported.
//! - [`matching`] decides which of it the person had already entered.
//! - [`settle`] adds the rest to the register and takes later changes.
//! - [`links`] says which account a bank account feeds.
//! - [`review`] is what only the person can decide.
//! - [`compare`] reconciles an account with what its bank says it holds.
//! - [`banks`] lists the banks there are, and [`health`] says how each
//!   connection is doing.
//!
//! # Order of locks
//!
//! Every write here holds the budget's row first ([`Register::lock_books`]),
//! then whatever the provider locks for itself. So two syncs of one budget
//! never run at once, and a sync never meets a register write half way.

mod banks;
mod compare;
mod health;
mod links;
mod matching;
mod record;
mod review;
mod settle;
#[cfg(test)]
mod tests;

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::DateTime;
use chrono::NaiveDate;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Account;
use openbudget_db::BankEntry;
use openbudget_db::BankFeed;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Institution;
use openbudget_db::Transaction;
use openbudget_db::Tx;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use super::budget::register::Register;
use super::budget::register::feed::local_day;
use super::budget::register::feed::takes_transactions;
use super::codec::ApiError;
use super::codec::WireFormat;
use super::codec::decode_body;
use super::codec::encode_response;
use super::state::BackendState;
use super::state::RoleLevel;
use super::state::parse_id;

pub(crate) use self::links::release_connection;

type Result<T> = std::result::Result<T, ApiError>;
type Day = DateTime<Utc>;
type User = Id<AuthAccount>;

/// The provider whose links older accounts keep on their own row.
pub(crate) const PLAID: &str = "plaid";
pub(crate) const MONZO: &str = "monzo";
pub(crate) const SIMPLEFIN: &str = "simplefin";

/// What a bank account can be when its provider does not say and the person
/// does.
const KINDS: [&str; 8] = [
	"checking",
	"savings",
	"creditCard",
	"loan",
	"mortgage",
	"investment",
	"otherAsset",
	"otherLiability",
];

/// Keeps every `IN (...)` list well under SQLite's bound-variable limit.
const CHUNK: usize = 400;

/// How long a payment is expected to stay pending: a hotel or car hire can
/// hold one for a month.
pub(crate) const PENDING: chrono::Duration = chrono::Duration::days(35);

fn invalid(message: impl Into<String>) -> ApiError {
	ApiError::validation(message)
}

/// A bank account as its provider reports it.
pub(crate) struct BankAccount {
	/// Unique within the connection.
	pub(crate) external_id: String,
	pub(crate) name: String,
	/// The OpenBudget account kind it is. Empty when the provider does not
	/// say, and then it stays what the person said.
	pub(crate) kind: &'static str,
	pub(crate) currency_code: String,
	/// The bank it is at: one connection can hold several.
	pub(crate) institution: Option<Id<Institution>>,
	/// What it holds, negative when owed, and when that was true. It must
	/// include every [`Movement`] up to that day, and one dated later is
	/// taken to have happened since: a provider whose balance leaves out
	/// pending payments must not report those.
	pub(crate) balance: Option<(i64, Day)>,
	/// How much of the balance the bank keeps apart from the rest.
	pub(crate) aside_minor: Option<i64>,
}

/// A bank transaction as its provider reports it. Declined payments are not
/// transactions, and a provider leaves them out.
#[derive(Debug)]
pub(crate) struct Movement {
	/// Unique within the bank account, and the same each time.
	pub(crate) external_id: String,
	/// The day it was made, where the person banks.
	pub(crate) date: NaiveDate,
	/// Money out is negative.
	pub(crate) amount_minor: i64,
	pub(crate) description: String,
	pub(crate) merchant: Option<String>,
	/// The bank's own category, as information.
	pub(crate) category: Option<String>,
	/// Whether the amount can still change.
	pub(crate) pending: bool,
	/// The amount and currency it was made in, when not the account's.
	pub(crate) original: Option<(i64, String)>,
}

/// The connection a provider is reading through.
#[derive(Clone, Copy)]
pub(crate) struct Link {
	/// Such as [`PLAID`].
	pub(crate) provider: &'static str,
	pub(crate) connection: Uuid,
	/// Whether the provider's id for a bank account is the same in every
	/// connection. Connecting anew then takes up what an ended connection
	/// left.
	pub(crate) lasting: bool,
}

/// What a person calls `provider`.
fn label(provider: &str) -> &str {
	match provider {
		PLAID => "Plaid",
		MONZO => "Monzo",
		SIMPLEFIN => "SimpleFIN",
		other => other,
	}
}

/// One budget's bank feeds, held for writing in one transaction.
pub(crate) struct Intake {
	register: Register,
	entity: Entity,
	user: User,
	today: Day,
	skipped: u32,
}

impl Intake {
	/// Locks `entity` and checks again, under the lock, that `user` may edit
	/// it. A scheduled sync passes the owner.
	///
	/// # Errors
	///
	/// `ForbiddenException` when `user` may not edit the budget.
	pub(crate) async fn begin(
		state: &BackendState,
		user: User,
		entity: Id<Entity>,
	) -> Result<Self> {
		let register =
			Register::lock_books(state, user, vec![entity], RoleLevel::Editor, false).await?;
		let entity = register
			.locked_book(entity)
			.cloned()
			.ok_or_else(|| ApiError::forbidden("Access denied."))?;
		let today = local_day(&entity, leptoskit_db::now())?;
		Ok(Self {
			register,
			entity,
			user,
			today,
			skipped: 0,
		})
	}

	/// Refuses to add anything to an archived budget. A link can still be
	/// ended there.
	pub(crate) fn require_active(&self) -> Result<()> {
		if self.entity.archived_at.is_some() {
			return Err(invalid("An archived entity rejects imports"));
		}
		Ok(())
	}

	/// The transaction, for the provider's own rows.
	pub(crate) fn tx(&self) -> &Tx {
		&self.register.tx
	}

	/// The day it is at `at` where the budget keeps its days.
	pub(crate) fn day(&self, at: Day) -> Result<NaiveDate> {
		Ok(local_day(&self.entity, at)?.date_naive())
	}

	/// Counts a row the provider could not read.
	pub(crate) fn skip(&mut self) {
		self.skipped += 1;
	}

	/// Commits, asks for any exchange rate that was missing, and answers how
	/// many of the bank's transactions could not be added this time.
	///
	/// # Errors
	///
	/// Whatever the database answers, in which case nothing was written.
	pub(crate) async fn finish(self, state: &BackendState) -> Result<u32> {
		let (mut register, skipped) = (self.register, self.skipped);
		let mut days = register.take_missing_rates();
		register.finish().await?;
		days.sort_unstable();
		days.dedup();
		for day in days {
			super::budget::reports::request_rate_backfill(state, day.date_naive());
		}
		Ok(skipped)
	}

	async fn feed(&self, id: Id<BankFeed>) -> Result<BankFeed> {
		BankFeed::query()
			.filter(|f| f.id.eq(id) & f.entity_id.eq(self.entity.id))
			.first(self.tx())
			.await?
			.ok_or_else(|| ApiError::not_found("Bank account not found"))
	}

	async fn account(&self, id: Id<Account>) -> Result<Account> {
		Account::query()
			.filter(|a| a.id.eq(id) & a.entity_id.eq(self.entity.id))
			.first(self.tx())
			.await?
			.ok_or_else(|| ApiError::not_found("Account not found"))
	}
}

fn id<T>(args: &Value, key: &str) -> Result<Id<T>> {
	parse_id(args[key].as_str().unwrap_or_default(), key)
}

/// The kind of account the person says a bank account is.
fn said_kind(args: &Value) -> Result<&'static str> {
	let said = args["kind"].as_str().unwrap_or_default();
	KINDS
		.into_iter()
		.find(|kind| *kind == said)
		.ok_or_else(|| invalid("Choose what type of account this is."))
}

/// Dispatches the authenticated `bankFeed` methods.
///
/// # Errors
///
/// `AuthenticationRequiredException` without a session, `NotFoundException`
/// for a bank account the person cannot open, and `ValidationException` for
/// a change that cannot be made.
pub(super) async fn dispatch(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response> {
	let user = state.authenticate(headers).await?;
	let fmt = WireFormat::negotiate(headers);
	let args: Value = decode_body(headers, body)?;
	Ok(encode_response(
		fmt,
		&call(state, user, method, &args).await?,
	))
}

async fn call(state: &BackendState, user: User, method: &str, args: &Value) -> Result<Value> {
	if method == "list" {
		let entity = id::<Entity>(args, "entityId")?;
		state
			.require_entity(user, entity, RoleLevel::Viewer)
			.await?;
		return review::list(state, user, entity).await;
	}
	if method == "banks" {
		let entity = id::<Entity>(args, "entityId")?;
		let (entity, _) = state
			.require_entity(user, entity, RoleLevel::Viewer)
			.await?;
		return banks::banks(
			state,
			user,
			&entity,
			args["query"].as_str().unwrap_or_default(),
		)
		.await;
	}
	if !matches!(
		method,
		"attach" | "open" | "unlink" | "waiting" | "resolve" | "update" | "reconcile"
	) {
		return Err(ApiError::not_found(format!(
			"Unknown endpoint: /bankFeed/{method}"
		)));
	}
	let feed = if method == "resolve" {
		let entry = id::<BankEntry>(args, "entryId")?;
		BankEntry::query()
			.filter(|b| b.id.eq(entry))
			.first(&state.db)
			.await?
			.ok_or_else(|| ApiError::not_found("Bank transaction not found"))?
			.feed_id
	} else {
		id::<BankFeed>(args, "feedId")?
	};
	let entity = BankFeed::query()
		.filter(|f| f.id.eq(feed))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Bank account not found"))?
		.entity_id;
	if method == "waiting" {
		state
			.require_entity(user, entity, RoleLevel::Viewer)
			.await?;
		return review::waiting(state, user, entity, feed).await;
	}
	let (book, _) = state
		.require_entity(user, entity, RoleLevel::Editor)
		.await?;
	if method == "update" {
		if book.archived_at.is_some() {
			return Err(invalid("An archived entity rejects imports"));
		}
		let row = BankFeed::query()
			.filter(|f| f.id.eq(feed))
			.one(&state.db)
			.await?;
		health::read_again(state, user, &row).await?;
		return review::shown(state, user, feed).await;
	}
	let mut intake = Intake::begin(state, user, entity).await?;
	let mut row = intake.feed(feed).await?;
	if method != "unlink" {
		intake.require_active()?;
	}
	if method == "reconcile" {
		let check = intake.reconcile(&row, args["adjustMinor"].as_i64()).await?;
		intake.finish(state).await?;
		return Ok(json!(check));
	}
	match method {
		"attach" => {
			let account = id::<Account>(args, "accountId")?;
			if row.provider == SIMPLEFIN {
				intake.confirm(&mut row, account, args).await?;
			}
			intake.attach(&mut row, account).await?
		}
		"open" => {
			if row.provider == SIMPLEFIN {
				row.kind = said_kind(args)?.to_owned();
			}
			intake.open(&mut row).await?
		}
		"unlink" => intake.unlink(&mut row).await?,
		_ => intake.resolve(&row, args).await?,
	}
	intake.finish(state).await?;
	review::shown(state, user, feed).await
}
