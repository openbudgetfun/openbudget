//! Turning what the bank reported into register rows, once.

use std::collections::HashMap;
use std::collections::HashSet;

use chrono::Datelike;
use chrono::Duration;
use openbudget_db::Connection as _;
use openbudget_db::HISTORY;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;

use super::super::budget::register::feed::BankChange;
use super::super::budget::register::feed::BankRow;
use super::super::budget::register::feed::RowKind;
use super::links::dialect;
use super::matching::Found;
use super::matching::Item;
use super::matching::POSSIBLE;
use super::matching::pair;
use super::matching::words;
use super::*;

/// How soon after a balance was true the transactions that came in the same
/// answer are kept.
const SAME_ANSWER: Duration = Duration::minutes(1);

/// Why an entry waits. Only a possible match needs the person; the rest are
/// tried again each time the bank is read.
pub(super) const MATCH: &str = "match";
const RECONCILED: &str = "reconciled";
const LOCKED: &str = "locked";
const RATE: &str = "rate";
const DATE: &str = "date";

impl Intake {
	/// Brings the account `feed` updates up to date with everything the bank
	/// has reported: takes its changes, joins what the person had already
	/// entered, and adds the rest. Running it again changes nothing.
	///
	/// # Errors
	///
	/// `ValidationException` when there is something to add to an account
	/// that is closed.
	pub(crate) async fn settle(&mut self, feed: &mut BankFeed) -> Result<()> {
		let Some(account) = feed.account_id else {
			return Ok(());
		};
		let account = self.account(account).await?;
		if !takes_transactions(&account) {
			return Ok(());
		}
		self.take_changes(feed).await?;
		let mut open = BankEntry::query()
			.filter(|b| {
				b.feed_id.eq(feed.id)
					& b.state
						.in_list(vec!["new".to_owned(), "waiting".to_owned()])
					& b.removed.eq(false)
			})
			.order_by(|b| b.date.asc())
			.order_by(|b| b.id.asc())
			.all(self.tx())
			.await?;
		if account.closed_at.is_some() {
			if open.iter().any(|b| b.state == "new") {
				return Err(invalid("A closed account rejects imported transactions"));
			}
			return Ok(());
		}
		let caught_up = feed.caught_up_at;
		if feed.listed && caught_up.is_none() {
			feed.caught_up_at = Some(leptoskit_db::now());
			feed.save(self.tx()).await?;
		}
		let closed = self.register.closed_through(self.entity.id).await?;
		if feed.state == "opening" {
			self.write_opening(feed, &account, &open, closed).await?;
			// Until the opening balance is written, what it is worked out
			// from stays out of the balance, and so does anything a payment
			// still pending could move its day back to.
			if feed.state == "opening" {
				open.retain(|b| feed.opens_on.is_some_and(|opens| b.date < opens - PENDING));
			}
		}
		if open.is_empty() {
			return Ok(());
		}
		let mut rows = untied(self.tx(), feed, &account, &open).await?;
		self.claim_own(&mut open, &mut rows).await?;
		let found = pair(
			&bank_items(&open),
			&entry_items(self.tx(), &rows, &open).await?,
		);
		let opens = self.register.opening_day(account.id).await?;
		let mut joined = Vec::new();
		let mut waits: HashMap<&str, Vec<&BankEntry>> = HashMap::new();
		let mut adds = Vec::new();
		for (entry, found) in open.iter().zip(found) {
			match found {
				Found::Entry(row) => joined.push((entry, row)),
				Found::Unsure => waits.entry(MATCH).or_default().push(entry),
				Found::New => match self.place(
					entry,
					&account,
					opens,
					closed,
					caught_up.is_some_and(|at| entry.created_at > at),
				) {
					Ok(kind) => adds.push((entry, kind)),
					Err(reason) => waits.entry(reason).or_default().push(entry),
				},
			}
		}
		for (entry, row) in &joined {
			self.join(entry, *row).await?;
		}
		self.tie(
			&joined
				.iter()
				.map(|(b, row)| (b.id, *row))
				.collect::<Vec<_>>(),
			true,
		)
		.await?;
		let missing = self.add(&account, adds).await?;
		waits.entry(RATE).or_default().extend(missing);
		for (reason, entries) in waits {
			self.wait(reason, &entries).await?;
		}
		Ok(())
	}

	/// Where `entry` goes on `account`, or why it waits. `into_reconciled`
	/// lets it be added to days the person has reconciled: they asked for it
	/// by name, or it happened since.
	pub(super) fn place(
		&self,
		entry: &BankEntry,
		account: &Account,
		opens: Option<Day>,
		closed: Option<Day>,
		into_reconciled: bool,
	) -> std::result::Result<RowKind, &'static str> {
		if entry.date.year() < 1900 || entry.date > self.today + Duration::days(1) {
			return Err(DATE);
		}
		if closed.is_some_and(|closed| entry.date <= closed) {
			return Err(LOCKED);
		}
		if opens.is_some_and(|opens| entry.date < opens) {
			return Ok(RowKind::History);
		}
		if !into_reconciled
			&& account
				.reconciled_through_date
				.is_some_and(|through| entry.date <= through)
		{
			return Err(RECONCILED);
		}
		Ok(RowKind::Counted)
	}

	/// Adds `entries` to `account` and ties each to its row. Answers those
	/// that need an exchange rate not known yet.
	pub(super) async fn add<'a>(
		&mut self,
		account: &Account,
		entries: Vec<(&'a BankEntry, RowKind)>,
	) -> Result<Vec<&'a BankEntry>> {
		if entries.is_empty() {
			return Ok(Vec::new());
		}
		let rows = entries
			.iter()
			.map(|(entry, kind)| BankRow {
				date: entry.date,
				amount_minor: entry.amount_minor,
				description: entry.description.clone(),
				merchant: entry.merchant.clone(),
				external_id: Some(entry.external_id.clone()),
				kind: *kind,
			})
			.collect();
		let ids = self.register.add_bank_rows(account, rows).await?;
		let (mut tied, mut missing) = (Vec::new(), Vec::new());
		for ((entry, _), row) in entries.into_iter().zip(ids) {
			match row {
				Some(row) => tied.push((entry.id, row)),
				None => missing.push(entry),
			}
		}
		self.tie(&tied, false).await?;
		Ok(missing)
	}

	/// Notes on the person's entry which bank transaction it is, unless it
	/// is reconciled. Nothing else about it changes.
	pub(super) async fn join(&self, entry: &BankEntry, row: Id<Transaction>) -> Result<()> {
		Transaction::update()
			.filter(|t| {
				t.id.eq(row) & t.external_id.is_null() & t.status.ne("reconciled".to_owned())
			})
			.set(|t| t.external_id, Some(entry.external_id.clone()))
			.run(self.tx())
			.await?;
		Ok(())
	}

	/// Ties each entry to its register row, which now shows the bank's
	/// present figures. `joined` when the row is the person's own.
	pub(super) async fn tie(
		&self,
		pairs: &[(Id<BankEntry>, Id<Transaction>)],
		joined: bool,
	) -> Result<()> {
		for chunk in pairs.chunks(CHUNK) {
			let mut args = vec![Sql::Bool(joined), Sql::Timestamp(leptoskit_db::now())];
			let (mut cases, mut ids) = (String::new(), Vec::new());
			for (entry, row) in chunk {
				let n = args.len() + 1;
				cases.push_str(&format!(" WHEN ${n} THEN ${}::uuid", n + 1));
				ids.push(format!("${n}"));
				args.extend([Sql::Uuid(entry.uuid()), Sql::Uuid(row.uuid())]);
			}
			let sql = format!(
				"UPDATE bank_entry SET state='done', reason=NULL, joined=$1, updated_at=$2, seen_date=date, \
				 seen_amount_minor=amount_minor, seen_description=description, \
				 transaction_id=CASE id{cases} END WHERE id IN ({})",
				ids.join(",")
			);
			self.tx()
				.execute(Statement {
					sql: dialect(self.tx().dialect(), &sql),
					args,
				})
				.await?;
		}
		Ok(())
	}

	async fn wait(&mut self, reason: &str, entries: &[&BankEntry]) -> Result<()> {
		let ids = entries
			.iter()
			.filter(|b| b.state != "waiting" || b.reason.as_deref() != Some(reason))
			.map(|b| b.id)
			.collect::<Vec<_>>();
		if reason != MATCH {
			self.skipped += entries.iter().filter(|b| b.state == "new").count() as u32;
		}
		for chunk in ids.chunks(CHUNK) {
			BankEntry::update()
				.filter(|b| b.id.in_list(chunk.to_vec()))
				.set(|b| b.state, "waiting".to_owned())
				.set(|b| b.reason, Some(reason.to_owned()))
				.run(self.tx())
				.await?;
		}
		Ok(())
	}

	/// Ties entries whose row is already on the account under the bank's own
	/// id, as when a bank account is linked again.
	async fn claim_own(
		&self,
		open: &mut Vec<BankEntry>,
		rows: &mut Vec<Transaction>,
	) -> Result<()> {
		let own: HashMap<&str, Id<Transaction>> = rows
			.iter()
			.filter_map(|t| Some((t.external_id.as_deref()?, t.id)))
			.collect();
		let tied = open
			.iter()
			.filter_map(|b| Some((b.id, *own.get(b.external_id.as_str())?)))
			.collect::<Vec<_>>();
		self.tie(&tied, false).await?;
		let (entries, claimed): (HashSet<_>, HashSet<_>) = tied.into_iter().unzip();
		open.retain(|b| !entries.contains(&b.id));
		rows.retain(|t| !claimed.contains(&t.id));
		Ok(())
	}

	/// Writes the opening balance of an account that starts from the bank's:
	/// what the bank says it holds, less what that includes from the opening
	/// day on, which is added beside it. It waits while the bank is still
	/// listing, the day is in a closed period, or its exchange rate is not
	/// known.
	///
	/// A bank's balance can be days old. What was paid after that day is not
	/// in it, so it is added and not taken off here.
	///
	/// A payment still pending can settle for another amount or fall
	/// through, and only what comes after an opening balance can move the
	/// balance. So the account opens on the day of the oldest one, or else
	/// on the day it was linked.
	async fn write_opening(
		&mut self,
		feed: &mut BankFeed,
		account: &Account,
		open: &[BankEntry],
		closed: Option<Day>,
	) -> Result<()> {
		let (Some(balance), Some(linked), true) = (feed.balance_minor, feed.opens_on, feed.listed)
		else {
			return Ok(());
		};
		let opens = open
			.iter()
			.filter(|b| b.pending && b.date >= linked - PENDING)
			.filter(|b| closed.is_none_or(|closed| b.date > closed))
			.map(|b| b.date)
			.min()
			.map_or(linked, |oldest| oldest.min(linked));
		let figure = match feed.balance_at {
			Some(at) => Some((at, local_day(&self.entity, at)?)),
			None => None,
		};
		let since: i64 = open
			.iter()
			.filter(|b| b.date >= opens)
			.filter(|b| figure.is_none_or(|(at, day)| in_balance(b, at, day)))
			.map(|b| b.amount_minor)
			.sum();
		let amount = balance
			.checked_sub(since)
			.ok_or_else(|| invalid("Account balance exceeds the safe minor-unit range"))?;
		if amount != 0 {
			if closed.is_some_and(|closed| opens <= closed) {
				self.skipped += 1;
				return Ok(());
			}
			let row = BankRow {
				date: opens,
				amount_minor: amount,
				description: "Opening balance".into(),
				merchant: None,
				external_id: None,
				kind: RowKind::Opening,
			};
			if self.register.add_bank_rows(account, vec![row]).await?[0].is_none() {
				self.skipped += 1;
				return Ok(());
			}
		}
		feed.opens_on = Some(opens);
		feed.state = "linked".into();
		feed.save(self.tx()).await?;
		Ok(())
	}

	/// Carries what the bank changed to the rows it already has, field by
	/// field: one the person has since edited stays as they left it. A row
	/// that cannot change, such as a reconciled one, is tried again next
	/// time.
	async fn take_changes(&mut self, feed: &BankFeed) -> Result<()> {
		let changed = BankEntry::query()
			.filter(|b| b.feed_id.eq(feed.id) & b.state.eq("changed".to_owned()))
			.order_by(|b| b.id.asc())
			.all(self.tx())
			.await?;
		for mut entry in changed {
			// A transaction the bank took back stays as a row of nothing.
			let amount = if entry.removed { 0 } else { entry.amount_minor };
			let row = match entry.transaction_id {
				Some(row) => {
					Transaction::query()
						.filter(|t| t.id.eq(row))
						.first(self.tx())
						.await?
				}
				None => None,
			};
			if let Some(row) = row {
				let change = BankChange {
					amount_minor: (entry.seen_amount_minor == Some(row.amount_minor)
						&& row.amount_minor != amount)
						.then_some(amount),
					date: (entry.seen_date == Some(row.date) && row.date != entry.date)
						.then_some(entry.date),
					description: (entry.seen_description.as_ref() == Some(&row.description)
						&& row.description != entry.description)
						.then(|| entry.description.clone()),
					bank_made: !entry.joined,
				};
				if !change.is_empty() && !self.register.change_bank_row(row.id, change).await? {
					continue;
				}
			}
			entry.state = "done".into();
			entry.seen_date = Some(entry.date);
			entry.seen_amount_minor = Some(amount);
			entry.seen_description = Some(entry.description.clone());
			entry.save(self.tx()).await?;
		}
		Ok(())
	}
}

/// Whether a bank's figure that was true `at`, on the budget's `day`, has
/// `entry` in it. The figure can be days old, and then what was paid since is
/// not. One already kept by then, or that came with it, is whatever its date:
/// a bank's own day can be one ahead of the budget's.
pub(super) fn in_balance(entry: &BankEntry, at: Day, day: Day) -> bool {
	entry.date <= day || entry.created_at <= at + SAME_ANSWER
}

/// The rows of `account` near `open`, of the same amounts, that no entry of
/// `feed` is tied to.
pub(super) async fn untied(
	tx: &Tx,
	feed: &BankFeed,
	account: &Account,
	open: &[BankEntry],
) -> Result<Vec<Transaction>> {
	let (Some(first), Some(last)) = (
		open.iter().map(|b| b.date).min(),
		open.iter().map(|b| b.date).max(),
	) else {
		return Ok(Vec::new());
	};
	let amounts: HashSet<i64> = open.iter().map(|b| b.amount_minor).collect();
	let ids: HashSet<&str> = open.iter().map(|b| b.external_id.as_str()).collect();
	let near = Duration::days(POSSIBLE);
	let mut rows = Transaction::query()
		.filter(|t| {
			t.account_id.eq(account.id)
				& t.date.gte(first - near)
				& t.date.lte(last + near)
				& t.kind
					.in_list(vec!["standard".to_owned(), HISTORY.to_owned()])
		})
		.order_by(|t| t.date.asc())
		.order_by(|t| t.id.asc())
		.all(tx)
		.await?;
	rows.retain(|t| {
		amounts.contains(&t.amount_minor)
			|| t.external_id.as_deref().is_some_and(|id| ids.contains(id))
	});
	let mut tied = HashSet::new();
	for chunk in rows.iter().map(|t| t.id).collect::<Vec<_>>().chunks(CHUNK) {
		for entry in BankEntry::query()
			.filter(|b| b.feed_id.eq(feed.id) & b.transaction_id.in_list(chunk.to_vec()))
			.all(tx)
			.await?
		{
			tied.extend(entry.transaction_id);
		}
	}
	rows.retain(|t| !tied.contains(&t.id));
	Ok(rows)
}

fn bank_items(open: &[BankEntry]) -> Vec<Item<Id<BankEntry>>> {
	open.iter()
		.map(|b| Item {
			key: b.id,
			date: b.date.date_naive(),
			amount_minor: b.amount_minor,
			words: words(&[&b.description, b.merchant.as_deref().unwrap_or_default()]),
			same: b.description.clone(),
		})
		.collect()
}

/// The person's entries as the matching compares them. Two are the same
/// when nothing the person would miss tells them apart.
async fn entry_items(
	tx: &Tx,
	rows: &[Transaction],
	open: &[BankEntry],
) -> Result<Vec<Item<Id<Transaction>>>> {
	let amounts: HashSet<i64> = open.iter().map(|b| b.amount_minor).collect();
	let rows = rows
		.iter()
		.filter(|t| amounts.contains(&t.amount_minor))
		.collect::<Vec<_>>();
	let (mut payees, mut lines) = (HashMap::new(), HashMap::<Id<Transaction>, String>::new());
	let wanted: HashSet<_> = rows.iter().filter_map(|t| t.payee_id).collect();
	for chunk in wanted.into_iter().collect::<Vec<_>>().chunks(CHUNK) {
		for payee in openbudget_db::Payee::query()
			.filter(|p| p.id.in_list(chunk.to_vec()))
			.all(tx)
			.await?
		{
			payees.insert(payee.id, payee.name);
		}
	}
	for chunk in rows.iter().map(|t| t.id).collect::<Vec<_>>().chunks(CHUNK) {
		for line in openbudget_db::TransactionLine::query()
			.filter(|l| l.transaction_id.in_list(chunk.to_vec()))
			.order_by(|l| l.sort_order.asc())
			.all(tx)
			.await?
		{
			lines
				.entry(line.transaction_id)
				.or_default()
				.push_str(&format!(
					"{:?}{}{:?}",
					line.envelope_id, line.amount_minor, line.tax_category_code
				));
		}
	}
	Ok(rows
		.into_iter()
		.map(|t| {
			let payee = t
				.payee_id
				.and_then(|p| payees.get(&p))
				.map_or("", String::as_str);
			Item {
				key: t.id,
				date: t.date.date_naive(),
				amount_minor: t.amount_minor,
				words: words(&[&t.description, payee]),
				same: format!(
					"{payee}\u{0}{}\u{0}{:?}\u{0}{:?}\u{0}{}\u{0}{}",
					t.description,
					t.memo,
					t.flag,
					t.status,
					lines.get(&t.id).map_or("", String::as_str)
				),
			}
		})
		.collect())
}
