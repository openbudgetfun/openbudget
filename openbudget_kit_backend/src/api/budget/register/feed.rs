//! The register's side of a linked bank: adding the bank's transactions,
//! taking what the bank changes later, and keeping history out of the
//! balance. Which transactions those are, and which the person had already
//! entered, `crate::api::bank_feed` decides.
//!
//! An account's opening balance already holds everything that happened before
//! it. A bank transaction dated earlier is therefore history: it shows in
//! the register, search and spending reports, and adds nothing to the
//! account's balance or the plan.

use super::fx::Price;
use super::sorting::Whom;
use super::sorting::files;
use super::writer::new_header;
use super::writer::posting;
use super::writer::simple_line;
use super::*;
use openbudget_db::BankEntry;
use openbudget_db::BankFeed;
use openbudget_db::LedgerPeriodLock;

/// Keeps every `IN (...)` list well under SQLite's bound-variable limit.
pub(super) const CHUNK: usize = 400;

/// A bank transaction ready to be a register row.
pub(in crate::api) struct BankRow {
	pub(in crate::api) date: Day,
	pub(in crate::api) amount_minor: i64,
	pub(in crate::api) description: String,
	pub(in crate::api) merchant: Option<String>,
	pub(in crate::api) external_id: Option<String>,
	pub(in crate::api) kind: RowKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::api) enum RowKind {
	/// Counts in the balance and the plan.
	Counted,
	/// From before the account's opening balance.
	History,
	/// What the account held when it was linked.
	Opening,
}

/// What the bank changed about a transaction since the register last took it.
pub(in crate::api) struct BankChange {
	pub(in crate::api) amount_minor: Option<i64>,
	pub(in crate::api) date: Option<Day>,
	pub(in crate::api) description: Option<String>,
	/// Whether the row was made from the bank's transaction, so that a new
	/// date can make it history or stop it being history. A row the person
	/// entered counts whatever its date.
	pub(in crate::api) bank_made: bool,
}

impl BankChange {
	pub(in crate::api) fn is_empty(&self) -> bool {
		self.amount_minor.is_none() && self.date.is_none() && self.description.is_none()
	}
}

/// Midnight UTC of the day it is at `at` where `book` keeps its days.
pub(in crate::api) fn local_day(book: &Entity, at: Day) -> Result<Day> {
	let day = jiff::Timestamp::from_millisecond(at.timestamp_millis())
		.and_then(|at| at.in_tz(&book.time_zone))
		.map_err(|_| invalid("Invalid budget time zone."))?
		.date();
	NaiveDate::from_ymd_opt(day.year().into(), day.month() as u32, day.day() as u32)
		.map(super::super::reports::midnight)
		.ok_or_else(|| invalid("Invalid budget date."))
}

/// Whether `account` takes transactions, rather than a value from time to
/// time.
pub(in crate::api) fn takes_transactions(account: &Account) -> bool {
	posting(account).is_ok()
}

/// What `t` adds to its account's balance.
pub(super) fn counted(t: &Transaction) -> i64 {
	if t.kind == HISTORY { 0 } else { t.amount_minor }
}

/// Whether a check refused, as opposed to failing.
fn refused(check: Result<()>) -> Result<bool> {
	match check {
		Ok(()) => Ok(false),
		Err(err) if err.status.is_client_error() => Ok(true),
		Err(err) => Err(err),
	}
}

impl Register {
	/// The day `account` starts to count from: its opening balance's, or the
	/// day its bank was linked when it has none. None when neither is known,
	/// and then every transaction counts.
	pub(in crate::api) async fn opening_day(&self, account: Bank) -> Result<Option<Day>> {
		let opening = Transaction::query()
			.filter(|t| t.account_id.eq(account) & t.kind.eq("openingBalance".to_owned()))
			.order_by(|t| t.date.asc())
			.first(&self.tx)
			.await?;
		if let Some(opening) = opening {
			return Ok(Some(opening.date));
		}
		Ok(BankFeed::query()
			.filter(|f| f.account_id.eq(Some(account)))
			.first(&self.tx)
			.await?
			.and_then(|f| f.opens_on))
	}

	/// The kind `t` has once it is on `account` and dated `date`. Only a row
	/// made from a bank's transaction is ever history.
	pub(super) async fn kind_at(
		&self,
		t: &Transaction,
		account: Bank,
		date: Day,
	) -> Result<String> {
		let moved = t.account_id != account || t.date != date;
		if !moved
			|| !(t.kind == HISTORY
				|| (t.kind == "standard" && self.bank_made(&[t.id]).await?.contains(&t.id)))
		{
			return Ok(t.kind.clone());
		}
		let history = self
			.opening_day(account)
			.await?
			.is_some_and(|opens| date < opens);
		Ok(if history { HISTORY } else { "standard" }.to_owned())
	}

	/// The rows of `ids` that were made from a bank's transaction rather
	/// than entered by the person.
	async fn bank_made(&self, ids: &[Tid]) -> Result<HashSet<Tid>> {
		let mut made = HashSet::new();
		for chunk in ids.chunks(CHUNK) {
			let entries = BankEntry::query()
				.filter(|b| b.transaction_id.in_list(chunk.to_vec()) & b.joined.eq(false))
				.all(&self.tx)
				.await?;
			made.extend(entries.into_iter().filter_map(|b| b.transaction_id));
		}
		Ok(made)
	}

	/// Sorts the bank's transactions on `account` into history and not again,
	/// after its opening balance moved to another day.
	pub(super) async fn sort_history(&mut self, account: Bank) -> Result<()> {
		let Some(opens) = self.opening_day(account).await? else {
			return Ok(());
		};
		BankFeed::update()
			.filter(|f| f.account_id.eq(Some(account)))
			.set(|f| f.opens_on, Some(opens))
			.run(&self.tx)
			.await?;
		let rows = Transaction::query()
			.filter(|t| {
				t.account_id.eq(account)
					& t.status.ne("reconciled".to_owned())
					& ((t.kind.eq(HISTORY.to_owned()) & t.date.gte(opens))
						| (t.kind.eq("standard".to_owned()) & t.date.lt(opens)))
			})
			.all(&self.tx)
			.await?;
		let made = self
			.bank_made(&rows.iter().map(|t| t.id).collect::<Vec<_>>())
			.await?;
		for before in rows {
			let mut row = before.clone();
			row.kind = if before.kind == HISTORY {
				"standard".to_owned()
			} else if made.contains(&before.id) {
				HISTORY.to_owned()
			} else {
				continue;
			};
			row.save(&self.tx).await?;
			self.delta(account, counted(&row) - counted(&before));
			self.changed(&row, None);
		}
		Ok(())
	}

	/// The last day a period lock closes, in any accounting mode: a bank's
	/// transactions never change a closed period.
	pub(in crate::api) async fn closed_through(&self, book: Book) -> Result<Option<Day>> {
		Ok(LedgerPeriodLock::query()
			.filter(|l| l.entity_id.eq(book))
			.first(&self.tx)
			.await?
			.map(|l| l.lock_date))
	}

	/// Adds the bank's transactions to `account`, and answers each one's id,
	/// or none for one whose day has no exchange rate yet. The payee comes
	/// from the merchant. The payee's rule or, when it is safe, where the
	/// person always put that payee names the envelope, and the line says so.
	pub(in crate::api) async fn add_bank_rows(
		&mut self,
		account: &Account,
		rows: Vec<BankRow>,
	) -> Result<Vec<Option<Tid>>> {
		posting(account)?;
		let book = self.book(account.entity_id)?.clone();
		let mut payees = HashMap::new();
		let (mut out, mut headers) = (Vec::new(), Vec::new());
		for row in rows {
			let price =
				match Price::resolve(&self.tx, account, &book, row.amount_minor, row.date, None)
					.await
				{
					Ok(price) => price,
					Err(err) => {
						let Some(day) = fx::missing_day(&err) else {
							return Err(err);
						};
						self.missing_rates.push(day);
						out.push(None);
						continue;
					}
				};
			let mut header = new_header(account, row.date, row.amount_minor, price, &Value::Null)?;
			header.description = row.description;
			header.external_id = row.external_id;
			match row.kind {
				RowKind::Counted => {}
				RowKind::Opening => header.kind = "openingBalance".into(),
				RowKind::History => {
					header.kind = HISTORY.into();
					// Nothing is left to check it against.
					header.status = "cleared".into();
				}
			}
			if let Some(name) = row
				.merchant
				.as_deref()
				.map(str::trim)
				.filter(|name| !name.is_empty())
			{
				header.payee_id = Some(match payees.get(name) {
					Some(id) => *id,
					None => {
						let id = self.create_payee(book.id, name).await?.id;
						payees.insert(name.to_owned(), id);
						id
					}
				});
			}
			let header = header.into_row();
			self.delta(account.id, counted(&header));
			let change = Change::row(&header);
			if !self.changes.contains(&change) {
				self.changes.push(change);
			}
			out.push(Some(header.id));
			headers.push(header);
		}
		if !headers.is_empty() {
			let spent = |t: &Transaction| {
				t.payee_id.filter(|_| {
					account.on_budget && t.amount_minor < 0 && t.kind != "openingBalance"
				})
			};
			let mut paid = headers.iter().filter_map(spent).collect::<Vec<_>>();
			paid.sort_unstable();
			paid.dedup();
			let past = self.past(book.id, Some(&paid)).await?;
			let lines = headers
				.iter()
				.map(|t| {
					let place = spent(t)
						.and_then(|payee| past.get(&Whom::Payee(payee)))
						.and_then(|past| files(past, t.base_amount_minor));
					let mut line = simple_line(t, place.map(|(envelope, _)| envelope));
					line.filing = place.map(|(_, filing)| filing.to_owned());
					line.into_row()
				})
				.collect();
			openbudget_db::insert_many_fast(&self.tx, headers).await?;
			openbudget_db::insert_many_fast(&self.tx, lines).await?;
		}
		Ok(out)
	}

	/// Puts what the bank changed on the row `k`, moving the balance by the
	/// difference. Answers false, having changed nothing, when the row is
	/// settled some other way: reconciled, in a closed period, booked, a
	/// transfer, or split or taxed by the person in amounts the bank's new
	/// figure would break.
	pub(in crate::api) async fn change_bank_row(
		&mut self,
		k: Tid,
		change: BankChange,
	) -> Result<bool> {
		let before = self.row(k).await?;
		if before.status == "reconciled" {
			return Ok(false);
		}
		let account = self.bank(before.account_id).await?;
		let book = self.book(before.entity_id)?.clone();
		let mut row = before.clone();
		if let Some(description) = change.description {
			row.description = description;
		}
		row.date = change.date.unwrap_or(before.date);
		row.amount_minor = change.amount_minor.unwrap_or(before.amount_minor);
		let (moved, repriced) = (
			row.date != before.date,
			row.amount_minor != before.amount_minor,
		);
		if moved || repriced {
			let mut lines = self.lines(k).await?;
			let whole = match lines.as_slice() {
				[line] => {
					line.amount_minor == before.amount_minor
						&& line.sales_tax_minor.is_none_or(|tax| tax == 0)
				}
				_ => false,
			};
			if !whole && (repriced || account.currency_code != book.base_currency_code) {
				return Ok(false);
			}
			if link(&self.tx, k).await?.is_some() || refused(self.unposted(&before).await)? {
				return Ok(false);
			}
			let closed = self.closed_through(book.id).await?;
			if closed.is_some_and(|closed| before.date <= closed || row.date <= closed) {
				return Ok(false);
			}
			// A rate the person typed stays; a market rate follows the day.
			if moved && before.fx_rate_source == "market" {
				match Price::resolve(&self.tx, &account, &book, row.amount_minor, row.date, None)
					.await
				{
					Ok(price) => {
						row.base_amount_minor = price.base;
						row.fx_rate = price.rate;
						row.fx_rate_date = price.date;
						row.fx_rate_source = price.source;
					}
					Err(err) => {
						let Some(day) = fx::missing_day(&err) else {
							return Err(err);
						};
						self.missing_rates.push(day);
						return Ok(false);
					}
				}
			} else if repriced {
				row.base_amount_minor = fx::convert(
					row.amount_minor,
					&before.fx_rate,
					&account.currency_code,
					&book.base_currency_code,
				)?;
			}
			if moved && before.fx_rate_source == "identity" {
				row.fx_rate_date = row.date;
			}
			if moved && change.bank_made {
				row.kind = self.kind_at(&before, account.id, row.date).await?;
			}
			row.revision += self
				.audit(&before, &lines, book.id, "transactionEdited")
				.await?;
			if whole {
				let line = &mut lines[0];
				line.amount_minor = row.amount_minor;
				line.base_amount_minor = row.base_amount_minor;
				line.save(&self.tx).await?;
			}
		}
		row.save(&self.tx).await?;
		self.delta(account.id, counted(&row) - counted(&before));
		self.changed(&row, Some(&before));
		Ok(true)
	}

	/// Clears `settled` on `account`, then reconciles it through `day` with
	/// `target`, which comes from the bank's own balance and leaves `open`
	/// out. Those stay as they are, whether cleared or not. Only with
	/// `adjust` may an entry be added to make up a difference. Answers how
	/// many entries that locked.
	pub(in crate::api) async fn reconcile_settled(
		&mut self,
		account: Bank,
		settled: &[Tid],
		open: &[Tid],
		day: Day,
		target: i64,
		adjust: bool,
	) -> Result<i64> {
		for chunk in settled.chunks(CHUNK) {
			Transaction::update()
				.filter(|t| {
					t.id.in_list(chunk.to_vec())
						& t.account_id.eq(account)
						& t.status.eq("uncleared".to_owned())
				})
				.set(|t| t.status, "cleared".to_owned())
				.run(&self.tx)
				.await?;
		}
		let done = self
			.reconcile_but(
				&json!({
					"accountId": account,
					"statementDate": day.date_naive().to_string(),
					"statementBalanceMinor": target,
					"createAdjustment": adjust,
				}),
				open,
			)
			.await?;
		if done["differenceMinor"] != 0 && !adjust {
			return Err(ApiError::internal(
				"A bank balance that agreed did not reconcile.",
			));
		}
		Ok(done["reconciledCount"].as_i64().unwrap_or_default())
	}

	/// Takes the days that had no exchange rate, for the caller to ask for
	/// once this register's transaction has ended.
	pub(in crate::api) fn take_missing_rates(&mut self) -> Vec<Day> {
		std::mem::take(&mut self.missing_rates)
	}
}
