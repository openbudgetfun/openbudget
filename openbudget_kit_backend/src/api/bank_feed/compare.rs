//! Checking an account against what its bank says it holds.

use std::collections::HashMap;

use chrono::Duration;
use openbudget_api::BankCheck;
use openbudget_api::BankGap;
use openbudget_api::BankGapKind as Kind;
use openbudget_db::HISTORY;

use super::matching::POSSIBLE;
use super::review::iso;
use super::review::might_be;
use super::settle::in_balance;
use super::*;

/// The most that is listed. The figures count the rest too.
const LISTED: usize = 30;

impl Intake {
	/// Compares the account `feed` updates with the bank's own balance, to
	/// the penny. When the two agree, every entry up to that day is cleared
	/// and reconciled, one the bank never listed too: only the balances are
	/// compared. When they do not, nothing changes, and the answer says what
	/// stands between them.
	///
	/// Two kinds of entry stay unlocked. A payment still pending is in both
	/// figures, but its amount can change. And one that a waiting payment
	/// might be is only settled by what the person says that payment is: the
	/// two can cancel out while neither is known to be right.
	///
	/// `adjust` is a difference the person has seen and asked to be made up
	/// by an entry of its own. It is made only while it is still the
	/// difference.
	///
	/// # Errors
	///
	/// `ValidationException` when the bank has not said what it holds, or
	/// the account does not take transactions.
	pub(super) async fn reconcile(
		&mut self,
		feed: &BankFeed,
		adjust: Option<i64>,
	) -> Result<BankCheck> {
		let (Some(account), Some(bank), Some(at)) =
			(feed.account_id, feed.balance_minor, feed.balance_at)
		else {
			return Err(invalid(
				"The bank has not said what this account holds yet. Update it, then try again.",
			));
		};
		let account = self.account(account).await?;
		if !takes_transactions(&account) {
			return Err(invalid(
				"This account keeps a value rather than transactions, so there is nothing to reconcile.",
			));
		}
		let day = local_day(&self.entity, at)?;
		let mut rows = Transaction::query()
			.filter(|t| t.account_id.eq(account.id) & t.kind.ne(HISTORY.to_owned()))
			.order_by(|t| t.date.desc())
			.order_by(|t| t.id.desc())
			.all(self.tx())
			.await?;
		let opens = self.register.opening_day(account.id).await?;
		// One tied to an entry the person made counts whatever its date, so
		// the days around the opening are read too.
		let since = opens.map(|opens| opens - Duration::days(POSSIBLE));
		let entries = BankEntry::query()
			.filter(|b| match since {
				Some(since) => b.feed_id.eq(feed.id) & b.date.gte(since),
				None => b.feed_id.eq(feed.id),
			})
			.order_by(|b| b.date.desc())
			.order_by(|b| b.id.desc())
			.all(self.tx())
			.await?;
		// What was paid after the day of the bank's figure is not in it.
		let (entries, later): (Vec<_>, Vec<_>) = entries
			.into_iter()
			.partition(|b| in_balance(b, at, day));
		let tied: HashMap<Id<Transaction>, &BankEntry> = entries
			.iter()
			.filter_map(|b| Some((b.transaction_id?, b)))
			.collect();
		// The bank's own day can be one ahead of the budget's.
		let through = rows
			.iter()
			.filter(|t| tied.contains_key(&t.id))
			.map(|t| t.date)
			.fold(day, Ord::max)
			.min(self.today);
		// One dated later than the balance was not in it, unless the bank
		// itself has it.
		rows.retain(|t| t.date <= through || tied.contains_key(&t.id));
		let held: i128 = rows.iter().map(|t| i128::from(t.amount_minor)).sum();
		let pending = |t: &Transaction| tied.get(&t.id).is_some_and(|b| b.pending && !b.removed);
		let waiting: i128 = rows
			.iter()
			.filter(|t| pending(t))
			.map(|t| i128::from(t.amount_minor))
			.sum();
		let gap = i128::from(bank) - held;
		let mut check = BankCheck {
			agrees: gap == 0,
			bank_minor: bank,
			account_minor: minor(held)?,
			difference_minor: minor(gap)?,
			pending_minor: minor(waiting)?,
			aside_minor: feed.aside_minor,
			balance_at: iso(at),
			reconciled_count: 0,
			left_open_count: 0,
			adjustment_minor: 0,
			gaps: Vec::new(),
			more: 0,
			unexplained_minor: 0,
		};
		if check.agrees || adjust == Some(check.difference_minor) {
			let asking = entries
				.iter()
				.chain(&later)
				.filter(|b| waits(b))
				.collect::<Vec<_>>();
			let in_doubt = |t: &Transaction| {
				t.kind == "standard"
					&& !tied.contains_key(&t.id)
					&& asking.iter().any(|b| might_be(b, t))
			};
			let (mut settled, mut open, mut target) = (Vec::new(), Vec::new(), 0);
			for row in rows.iter().filter(|t| t.date <= through) {
				if row.status != "reconciled" {
					let doubt = in_doubt(row);
					if doubt || pending(row) {
						check.left_open_count += i64::from(doubt);
						open.push(row.id);
						continue;
					}
					if row.status == "uncleared" {
						settled.push(row.id);
					}
				}
				target += i128::from(row.amount_minor);
			}
			check.reconciled_count = self
				.register
				.reconcile_settled(
					account.id,
					&settled,
					&open,
					through,
					minor(target + gap)?,
					!check.agrees,
				)
				.await?;
			check.adjustment_minor = check.difference_minor;
			check.agrees = true;
			return Ok(check);
		}
		let mut gaps = gaps(&rows, &entries, &tied, opens);
		let explained: i128 = gaps.iter().map(|g| i128::from(g.effect_minor)).sum();
		check.unexplained_minor = minor(gap - explained)?;
		// One that is the whole difference is most likely the reason.
		gaps.sort_by_key(|g| i128::from(g.effect_minor) != gap);
		check.more = gaps.len().saturating_sub(LISTED) as i64;
		gaps.truncate(LISTED);
		check.gaps = gaps;
		Ok(check)
	}
}

fn minor(amount: i128) -> Result<i64> {
	i64::try_from(amount).map_err(|_| invalid("Account balance exceeds the safe minor-unit range"))
}

/// Whether `entry` still has to be placed, by the person or a later reading.
fn waits(entry: &BankEntry) -> bool {
	!entry.removed && matches!(entry.state.as_str(), "new" | "waiting")
}

/// What the bank counts and the account does not, or the other way round,
/// each with what it adds to the bank's side. `rows` are what the account
/// counts, `entries` what the bank has said.
fn gaps(
	rows: &[Transaction],
	entries: &[BankEntry],
	tied: &HashMap<Id<Transaction>, &BankEntry>,
	opens: Option<Day>,
) -> Vec<BankGap> {
	let mut gaps = Vec::new();
	let mut add = |kind, id: String, date, description: &str, effect: i64| {
		if effect != 0 {
			gaps.push(BankGap {
				kind,
				id,
				date: iso(date),
				description: description.to_owned(),
				effect_minor: effect,
			});
		}
	};
	for row in rows {
		match tied.get(&row.id) {
			// An amount the person changed, or one the bank changed on an
			// entry that is locked.
			Some(entry) => {
				let bank = if entry.removed { 0 } else { entry.amount_minor };
				add(
					Kind::Amount,
					row.id.to_string(),
					row.date,
					&row.description,
					bank.saturating_sub(row.amount_minor),
				);
			}
			None if row.kind == "standard" && row.status != "reconciled" => {
				add(
					Kind::OnlyHere,
					row.id.to_string(),
					row.date,
					&row.description,
					row.amount_minor.saturating_neg(),
				);
			}
			None => {}
		}
	}
	for entry in entries {
		if entry.removed
			|| entry.transaction_id.is_some()
			|| opens.is_some_and(|opens| entry.date < opens)
		{
			continue;
		}
		let kind = if waits(entry) {
			Kind::Waiting
		} else {
			Kind::LeftOut
		};
		add(
			kind,
			entry.id.to_string(),
			entry.date,
			&entry.description,
			entry.amount_minor,
		);
	}
	gaps
}
