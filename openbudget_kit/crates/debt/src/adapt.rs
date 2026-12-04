//! This month's amount for debts, moved by how last month went.
//!
//! A plan starts from a fixed monthly amount for debts. After a month spent
//! under what was assigned, part of what was left over can go to the debts
//! as well; after a month spent over, part of the overspend can come off
//! this month's amount, but never below what the lenders require. Money
//! still owed to a cash buffer is topped up before any of an underspend
//! goes to debts.
//!
//! No study has tested sharing a month's surplus or shortfall this way, so
//! the shares are settings to try, not evidence-backed constants. The app
//! shows what the change would do to the payoff and leaves the choice to
//! the person.

use crate::plan;
use crate::plan::Debt;
use crate::plan::Strategy;

/// How last month went, in the plan's currency.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Month {
	/// What was assigned to spend.
	pub assigned_minor: i64,
	/// What was spent, as a positive amount.
	pub spent_minor: i64,
}

impl Month {
	/// What was left over, or overspent when negative.
	pub fn left_minor(&self) -> i64 {
		self.assigned_minor - self.spent_minor
	}
}

/// The person's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
	/// The planned monthly amount for debts, minimums included.
	pub base_minor: i64,
	/// The share of an underspend added, in basis points (half is 5000).
	pub share_of_underspend_bps: u32,
	/// The share of an overspend taken off, in basis points.
	pub share_of_overspend_bps: u32,
	/// What the cash buffer holds now, and what it should hold. An
	/// underspend tops it up first.
	pub buffer_minor: i64,
	pub buffer_target_minor: i64,
}

impl Rule {
	/// Half of an underspend added and half of an overspend taken off,
	/// with no buffer.
	pub fn halves(base_minor: i64) -> Self {
		Self {
			base_minor,
			share_of_underspend_bps: 5_000,
			share_of_overspend_bps: 5_000,
			buffer_minor: 0,
			buffer_target_minor: 0,
		}
	}
}

/// Why this month's amount is what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
	/// Last month went as assigned, or nothing was shared.
	AsPlanned,
	/// Last month left `by` unspent; `added` of it goes to the debts after
	/// `to_buffer` topped up the buffer.
	Underspent { by: i64, to_buffer: i64, added: i64 },
	/// Last month went `by` over; `taken` comes off this month's amount.
	/// `held` is the part of the share not taken because the lenders'
	/// minimums come first.
	Overspent { by: i64, taken: i64, held: i64 },
}

/// This month's suggested amount for debts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Suggestion {
	/// What the lenders require this month.
	pub required_minor: i64,
	/// The plan's amount, raised to the requirement when below it.
	pub base_minor: i64,
	/// This month's amount.
	pub pay_minor: i64,
	pub why: Why,
}

impl Suggestion {
	/// How much this month's amount differs from the plan's.
	pub fn change_minor(&self) -> i64 {
		self.pay_minor - self.base_minor
	}
}

fn share(amount: i64, bps: u32) -> i64 {
	// Rounded down: a share never adds or takes more than its rate allows.
	(i128::from(amount) * i128::from(bps.min(10_000)) / 10_000) as i64
}

/// This month's amount for `debts`, after `last` month, by `rule`.
pub fn suggest(debts: &[Debt], last: Month, rule: Rule) -> Suggestion {
	let required = plan::required_next_month(debts);
	let base = rule.base_minor.max(required);
	let owed: i64 = debts.iter().map(|debt| debt.owed_minor.max(0)).sum();
	let left = last.left_minor();
	let (pay, why) = if left > 0 {
		let gap = (rule.buffer_target_minor - rule.buffer_minor).max(0);
		let to_buffer = left.min(gap);
		let added = share(left - to_buffer, rule.share_of_underspend_bps);
		(
			base + added,
			if added == 0 && to_buffer == 0 {
				Why::AsPlanned
			} else {
				Why::Underspent {
					by: left,
					to_buffer,
					added,
				}
			},
		)
	} else if left < 0 {
		let by = -left;
		let wanted = share(by, rule.share_of_overspend_bps);
		let taken = wanted.min(base - required);
		(
			base - taken,
			if wanted == 0 {
				Why::AsPlanned
			} else {
				Why::Overspent {
					by,
					taken,
					held: wanted - taken,
				}
			},
		)
	} else {
		(base, Why::AsPlanned)
	};
	Suggestion {
		required_minor: required,
		base_minor: base,
		// Never more than is owed, nor less than the lenders require.
		pay_minor: pay.min(owed.max(required)).max(required),
		why,
	}
}

/// What paying `pay_minor` this month, then the plan's amount after it,
/// does to the plan for one strategy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
	pub strategy: Strategy,
	/// Months until the last debt clears, at the plan's amount and with
	/// this month changed. `None` when a plan never finishes.
	pub months_before: Option<u32>,
	pub months_after: Option<u32>,
	pub interest_before_minor: i64,
	pub interest_after_minor: i64,
}

impl Effect {
	/// Interest saved by the change, or added when negative.
	pub fn interest_saved_minor(&self) -> i64 {
		self.interest_before_minor - self.interest_after_minor
	}
}

/// The effect of this month's suggestion on each strategy that uses spare
/// money, side by side.
pub fn effects(debts: &[Debt], suggestion: &Suggestion) -> Vec<Effect> {
	[Strategy::Avalanche, Strategy::Snowball]
		.into_iter()
		.map(|strategy| {
			let before = plan::plan(debts, suggestion.base_minor, strategy.clone());
			let after = plan::plan_with_first(
				debts,
				suggestion.pay_minor,
				suggestion.base_minor,
				strategy.clone(),
			);
			Effect {
				strategy,
				months_before: before.months,
				months_after: after.months,
				interest_before_minor: before.interest_minor,
				interest_after_minor: after.interest_minor,
			}
		})
		.collect()
}

#[cfg(test)]
#[path = "adapt_tests.rs"]
mod tests;
