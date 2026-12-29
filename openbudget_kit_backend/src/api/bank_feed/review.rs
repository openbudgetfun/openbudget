//! What a person sees of their bank accounts, and what only they can say:
//! whether a bank transaction is one they had already entered.

use std::collections::HashMap;

use openbudget_api::BankFeed as Wire;
use openbudget_api::BankFeedState as State;

use super::health::Connection;
use super::health::connections;
use super::matching::POSSIBLE;
use super::settle::MATCH;
use super::settle::untied;
use super::*;

/// The most waiting transactions shown at once, newest first.
const SHOWN: u64 = 200;

pub(super) fn iso(at: Day) -> String {
	at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn state_of(feed: &BankFeed) -> State {
	match (feed.state.as_str(), feed.account_id) {
		("ignored", _) => State::Ignored,
		// Its account was deleted, so it is the person's to place again.
		("choose", _) | (_, None) => State::Choose,
		("opening", _) => State::Opening,
		_ => State::Linked,
	}
}

fn wire(
	feed: BankFeed,
	(to_review, held): (i64, i64),
	connection: Option<&Connection>,
	already: Option<Id<Account>>,
) -> Wire {
	Wire {
		state: state_of(&feed),
		id: feed.id.to_string(),
		entity_id: feed.entity_id.to_string(),
		provider: feed.provider,
		connection_id: feed.connection_id.map(|id| id.to_string()),
		account_id: feed.account_id.map(|id| id.to_string()),
		institution_id: feed.institution_id.map(|id| id.to_string()),
		name: feed.name,
		kind: feed.kind,
		currency_code: feed.currency_code,
		balance_minor: feed.balance_minor,
		balance_at: feed.balance_at.map(iso),
		aside_minor: feed.aside_minor,
		to_review,
		held,
		link: connection.map(|c| c.health),
		mine: connection.is_some_and(|c| c.mine),
		last_read_at: connection.and_then(|c| c.read_at).map(iso),
		already_updates: already.map(|id| id.to_string()),
	}
}

/// How many entries of the budget `entity` wait, by feed: for the person,
/// and for something else.
async fn waits(
	state: &BackendState,
	entity: Id<Entity>,
) -> Result<HashMap<Id<BankFeed>, (i64, i64)>> {
	let mut waits = HashMap::<_, (i64, i64)>::new();
	for entry in BankEntry::query()
		.filter(|b| {
			b.entity_id.eq(entity)
				& (b.state.eq("changed".to_owned())
					| (b.state.eq("waiting".to_owned()) & b.removed.eq(false)))
		})
		.all(&state.db)
		.await?
	{
		let (review, held) = waits.entry(entry.feed_id).or_default();
		if entry.state == "waiting" && entry.reason.as_deref() == Some(MATCH) {
			*review += 1;
		} else {
			*held += 1;
		}
	}
	Ok(waits)
}

/// Every bank account of the budget `entity`, oldest first.
pub(super) async fn list(state: &BackendState, user: User, entity: Id<Entity>) -> Result<Value> {
	let feeds = BankFeed::query()
		.filter(|f| f.entity_id.eq(entity))
		.order_by(|f| f.created_at.asc())
		.order_by(|f| f.id.asc())
		.all(&state.db)
		.await?;
	if feeds.is_empty() {
		return Ok(json!([]));
	}
	let connections = connections(state, user, entity).await?;
	let mut waits = waits(state, entity).await?;
	Ok(json!(
		feeds
			.iter()
			.map(|feed| {
				let waits = waits.remove(&feed.id).unwrap_or_default();
				let connection = feed.connection_id.and_then(|id| connections.get(&id));
				wire(
					feed.clone(),
					waits,
					connection,
					links::already(&feeds, feed),
				)
			})
			.collect::<Vec<_>>()
	))
}

/// One bank account, as [`list`] shows it.
pub(super) async fn shown(state: &BackendState, user: User, id: Id<BankFeed>) -> Result<Value> {
	let feed = BankFeed::query()
		.filter(|f| f.id.eq(id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Bank account not found"))?;
	let all = BankFeed::query()
		.filter(|f| f.entity_id.eq(feed.entity_id))
		.all(&state.db)
		.await?;
	let already = links::already(&all, &feed);
	let waits = waits(state, feed.entity_id)
		.await?
		.remove(&id)
		.unwrap_or_default();
	let connections = connections(state, user, feed.entity_id).await?;
	let connection = feed.connection_id.and_then(|id| connections.get(&id));
	Ok(json!(wire(feed, waits, connection, already)))
}

/// The bank transactions of `feed` that wait, each with the person's
/// entries it might be.
pub(super) async fn waiting(
	state: &BackendState,
	user: User,
	entity: Id<Entity>,
	feed: Id<BankFeed>,
) -> Result<Value> {
	let register = Register::lock_books(state, user, vec![entity], RoleLevel::Viewer, true).await?;
	let tx = &register.tx;
	let feed = BankFeed::query()
		.filter(|f| f.id.eq(feed) & f.entity_id.eq(entity))
		.first(tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Bank account not found"))?;
	let Some(account) = feed.account_id else {
		return Ok(json!([]));
	};
	let account = Account::query()
		.filter(|a| a.id.eq(account))
		.one(tx)
		.await?;
	let entries = BankEntry::query()
		.filter(|b| b.feed_id.eq(feed.id) & b.state.eq("waiting".to_owned()) & b.removed.eq(false))
		.order_by(|b| b.date.desc())
		.order_by(|b| b.id.asc())
		.limit(SHOWN)
		.all(tx)
		.await?;
	let rows = untied(tx, &feed, &account, &entries).await?;
	let views = register.views(&rows).await?;
	let shown = entries
		.iter()
		.map(|entry| {
			let candidates = if entry.reason.as_deref() == Some(MATCH) {
				rows.iter()
					.zip(&views)
					.filter(|(row, _)| might_be(entry, row))
					.map(|(_, view)| view.clone())
					.collect()
			} else {
				Vec::new()
			};
			json!({
				"id": entry.id,
				"date": iso(entry.date),
				"amountMinor": entry.amount_minor,
				"description": entry.description,
				"merchant": entry.merchant,
				"category": entry.category,
				"originalAmountMinor": entry.original_amount_minor,
				"originalCurrencyCode": entry.original_currency_code,
				"reason": entry.reason,
				"candidates": candidates,
			})
		})
		.collect::<Vec<_>>();
	register.finish().await?;
	Ok(json!(shown))
}

/// Whether the person may say `row` is `entry`.
pub(super) fn might_be(entry: &BankEntry, row: &Transaction) -> bool {
	row.amount_minor == entry.amount_minor && (row.date - entry.date).num_days().abs() <= POSSIBLE
}

impl Intake {
	/// Does what the person says a waiting bank transaction is, then looks
	/// again at the others, which that may have settled.
	///
	/// # Errors
	///
	/// `ValidationException` when it no longer waits, when the entry named
	/// is not one it could be, or when it cannot be added yet.
	pub(super) async fn resolve(&mut self, feed: &BankFeed, args: &Value) -> Result<()> {
		let entry = id::<BankEntry>(args, "entryId")?;
		let mut entry = BankEntry::query()
			.filter(|b| b.id.eq(entry) & b.feed_id.eq(feed.id))
			.first(self.tx())
			.await?
			.ok_or_else(|| ApiError::not_found("Bank transaction not found"))?;
		let (Some(account), "waiting", false) =
			(feed.account_id, entry.state.as_str(), entry.removed)
		else {
			return Err(invalid("This bank transaction is no longer waiting."));
		};
		let account = self.account(account).await?;
		match args["action"].as_str().unwrap_or_default() {
			"join" => {
				let row = id::<Transaction>(args, "transactionId")?;
				let rows = untied(self.tx(), feed, &account, std::slice::from_ref(&entry)).await?;
				let row = rows
					.iter()
					.find(|t| t.id == row && might_be(&entry, t))
					.ok_or_else(|| {
						invalid("That entry is not one this bank transaction could be.")
					})?;
				self.join(&entry, row.id).await?;
				self.tie(&[(entry.id, row.id)], true).await?;
			}
			"add" => {
				if account.closed_at.is_some() {
					return Err(invalid("A closed account rejects imported transactions"));
				}
				let opens = self.register.opening_day(account.id).await?;
				let closed = self.register.closed_through(self.entity.id).await?;
				let kind = self
					.place(&entry, &account, opens, closed, true)
					.map_err(|_| {
						invalid(
							"This day is in a closed period, so the bank transaction cannot be added.",
						)
					})?;
				if !self.add(&account, vec![(&entry, kind)]).await?.is_empty() {
					return Err(invalid(
						"The exchange rate for this day is not known yet. Try again later.",
					));
				}
			}
			"ignore" => {
				entry.state = "ignored".into();
				entry.reason = None;
				entry.save(self.tx()).await?;
			}
			_ => return Err(invalid("action must be join, add or ignore")),
		}
		let mut feed = feed.clone();
		self.settle(&mut feed).await
	}
}
