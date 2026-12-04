//! Month-by-month payoff arithmetic on a person's own debts.
//!
//! Everything is exact integer arithmetic in one currency's minor units.
//! Interest is the nominal annual rate over twelve, charged on the balance
//! at the start of each month and rounded half up to a whole minor unit.
//! Lenders compute card interest daily on the average balance, so card
//! figures are estimates; instalment loans match their schedules closely.
//!
//! The planner never mixes currencies. The caller groups debts by currency
//! and plans each group with an amount in that currency.

/// The longest plan simulated, in months. A plan that has not finished by
/// then is reported as never finishing at that payment.
pub const MAX_MONTHS: u32 = 600;

/// A debt as the planner sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Debt {
	pub id: String,
	/// What is owed now, as a positive amount. Zero or less is skipped.
	pub owed_minor: i64,
	/// The standard annual rate in basis points (24.9% is 2490).
	pub rate_bps: u32,
	pub promo: Option<Promo>,
	pub repayment: Repayment,
	/// A final payment that falls due on a given month, like a PCP's
	/// optional final payment or a hire purchase's last instalment.
	pub final_payment: Option<FinalPayment>,
	/// Whether spare money may go to this debt. False for debts whose
	/// repayments follow income, like most student loans.
	pub accepts_extra: bool,
}

/// A promotional rate for a number of months from now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Promo {
	pub rate_bps: u32,
	/// Months the promotional rate still applies, counting this one.
	pub months: u32,
	/// Whether interest at the standard rate is charged back on the whole
	/// promotional period when anything is left at its end, as with many
	/// US store cards' "no interest if paid in full" offers.
	pub deferred: bool,
}

/// What the lender requires each month.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repayment {
	/// A fixed instalment until the debt is cleared.
	Instalment { minor: i64 },
	/// A card's minimum: a percentage of the balance, plus that month's
	/// interest when `plus_interest`, and never less than `floor_minor`
	/// (or the whole balance, when that is smaller).
	Minimum {
		percent_bps: u32,
		plus_interest: bool,
		floor_minor: i64,
	},
	/// The whole balance every month, as on a charge card.
	Full,
	/// No schedule, as with money owed to family.
	Flexible,
}

/// A lump that falls due on a given month.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FinalPayment {
	/// The month it falls due, counted from 1 for the next payment.
	pub month: u32,
}

/// Which debt gets spare money first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Strategy {
	/// Only what the lenders require. The baseline for comparisons.
	Minimums,
	/// The highest rate first, which costs the least interest.
	Avalanche,
	/// The smallest balance first, which clears whole debts soonest.
	Snowball,
	/// The order given, by id. Debts not named go last, by rate.
	Order(Vec<String>),
}

/// What happened to one debt in a plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
	pub id: String,
	/// The month the debt is cleared, counted from 1. `None` when it is not
	/// cleared within [`MAX_MONTHS`].
	pub cleared: Option<u32>,
	pub interest_minor: i64,
	pub paid_minor: i64,
	/// Interest charged back when a deferred-interest promotion ended with
	/// a balance, included in `interest_minor`.
	pub deferred_charged_minor: i64,
	/// A final payment that fell due and that the monthly amount could not
	/// cover, left for the person to fund separately.
	pub lump: Option<Lump>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lump {
	pub month: u32,
	pub minor: i64,
}

/// A whole plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
	pub strategy: Strategy,
	/// Every debt's outcome, in the order they are cleared, then the ones
	/// never cleared.
	pub outcomes: Vec<Outcome>,
	/// The month the last debt clears, or `None` when one never does.
	pub months: Option<u32>,
	pub interest_minor: i64,
	pub paid_minor: i64,
	/// How much more than the monthly amount the lenders required in the
	/// worst month. Zero when the amount covers every minimum.
	pub short_minor: i64,
}

impl Plan {
	pub fn outcome(&self, id: &str) -> Option<&Outcome> {
		self.outcomes.iter().find(|outcome| outcome.id == id)
	}
}

/// Plans `debts` with `monthly_minor` to spend on them each month.
///
/// The lenders' required payments are made first, even when they come to
/// more than the monthly amount (the shortfall is reported). What is left
/// goes to one debt at a time in the strategy's order, and rolls on to the
/// next as each is cleared. [`Strategy::Minimums`] ignores the amount.
pub fn plan(debts: &[Debt], monthly_minor: i64, strategy: Strategy) -> Plan {
	plan_with_first(debts, monthly_minor, monthly_minor, strategy)
}

/// Like [`plan`], with `first_minor` to spend in the coming month and
/// `monthly_minor` in every month after it: one month paid more or less
/// than the plan.
pub fn plan_with_first(
	debts: &[Debt],
	first_minor: i64,
	monthly_minor: i64,
	strategy: Strategy,
) -> Plan {
	let mut state: Vec<State> = debts
		.iter()
		.filter(|debt| debt.owed_minor > 0)
		.map(|debt| State::new(debt, !matches!(strategy, Strategy::Minimums)))
		.collect();
	let mut short = 0i64;
	let mut last_month = Some(0);
	for month in 1..=MAX_MONTHS {
		if state.iter().all(State::done) {
			break;
		}
		let mut required = 0i64;
		for debt in &mut state {
			if !debt.done() {
				debt.accrue(month);
				required = required.saturating_add(debt.due_now);
			}
		}
		let budget = match strategy {
			Strategy::Minimums => required,
			_ if month == 1 => first_minor.max(0),
			_ => monthly_minor.max(0),
		};
		short = short.max(required - budget);
		let mut spare = (budget - required).max(0);
		for debt in &mut state {
			if !debt.done() {
				let due = debt.due_now;
				debt.pay(due);
			}
		}
		// A final payment that the minimums did not cover takes spare money
		// first, then becomes a lump the person funds separately.
		for debt in &mut state {
			if debt.final_due(month) && !debt.done() {
				let paid = spare.min(debt.balance);
				debt.pay(paid);
				spare -= paid;
				if !debt.done() {
					debt.lump = Some(Lump {
						month,
						minor: debt.balance,
					});
					debt.pay(debt.balance);
				}
			}
		}
		if !matches!(strategy, Strategy::Minimums) {
			let order = order(&state, &strategy, month);
			for index in order {
				if spare == 0 {
					break;
				}
				let debt = &mut state[index];
				let paid = spare.min(debt.balance);
				debt.pay(paid);
				spare -= paid;
			}
		}
		for debt in &mut state {
			if debt.done() && debt.cleared.is_none() {
				debt.cleared = Some(month);
			}
		}
		last_month = Some(month);
	}
	if !state.iter().all(State::done) {
		last_month = None;
	}
	let mut outcomes: Vec<Outcome> = state.into_iter().map(State::outcome).collect();
	outcomes.sort_by_key(|outcome| outcome.cleared.unwrap_or(u32::MAX));
	Plan {
		strategy,
		months: last_month,
		interest_minor: outcomes.iter().map(|o| o.interest_minor).sum(),
		paid_minor: outcomes.iter().map(|o| o.paid_minor).sum(),
		outcomes,
		short_minor: short,
	}
}

/// The three plans worth comparing: what the lenders require, and the
/// amount spent the avalanche and the snowball way.
pub fn compare(debts: &[Debt], monthly_minor: i64) -> [Plan; 3] {
	[
		plan(debts, monthly_minor, Strategy::Minimums),
		plan(debts, monthly_minor, Strategy::Avalanche),
		plan(debts, monthly_minor, Strategy::Snowball),
	]
}

/// What the lenders require in the coming month, before any extra.
pub fn required_next_month(debts: &[Debt]) -> i64 {
	debts
		.iter()
		.filter(|debt| debt.owed_minor > 0)
		.map(|debt| {
			let mut state = State::new(debt, false);
			state.accrue(1);
			state.due_now
		})
		.sum()
}

/// The monthly instalment that takes `principal_minor` at `rate_bps` down
/// to `final_minor` in `months` payments: the smallest whole-unit payment
/// that gets there, found with the same arithmetic as [`plan`].
pub fn instalment(principal_minor: i64, rate_bps: u32, months: u32, final_minor: i64) -> i64 {
	if principal_minor <= 0 || months == 0 {
		return 0;
	}
	let target = final_minor.max(0);
	let remaining = |payment: i64| {
		let mut balance = principal_minor;
		for _ in 0..months {
			balance = balance.saturating_add(interest(balance, rate_bps));
			balance -= payment.min(balance);
		}
		balance
	};
	let (mut low, mut high) = (
		0i64,
		principal_minor.saturating_add(interest(principal_minor, rate_bps)),
	);
	while low < high {
		let middle = low + (high - low) / 2;
		if remaining(middle) <= target {
			high = middle;
		} else {
			low = middle + 1;
		}
	}
	low
}

/// Months to clear `owed_minor` at `rate_bps` paying `payment_minor` a
/// month, or `None` when the payment never clears it.
pub fn months_to_clear(owed_minor: i64, rate_bps: u32, payment_minor: i64) -> Option<u32> {
	let mut balance = owed_minor;
	for month in 1..=MAX_MONTHS {
		if balance <= 0 {
			return Some(month - 1);
		}
		let charged = interest(balance, rate_bps);
		if payment_minor <= charged {
			return None;
		}
		balance = balance + charged - payment_minor.min(balance + charged);
	}
	(balance <= 0).then_some(MAX_MONTHS)
}

/// One month's interest on `balance_minor` at `rate_bps` a year, rounded
/// half up.
pub fn interest(balance_minor: i64, rate_bps: u32) -> i64 {
	if balance_minor <= 0 || rate_bps == 0 {
		return 0;
	}
	let numerator = i128::from(balance_minor) * i128::from(rate_bps);
	let denominator = 12 * 10_000i128;
	i64::try_from((numerator + denominator / 2) / denominator).unwrap_or(i64::MAX)
}

/// How much of a credit limit is used, in basis points (30% is 3000).
pub fn utilisation_bps(owed_minor: i64, limit_minor: i64) -> Option<u32> {
	if limit_minor <= 0 {
		return None;
	}
	let used = i128::from(owed_minor.max(0)) * 10_000 / i128::from(limit_minor);
	Some(u32::try_from(used).unwrap_or(u32::MAX))
}

struct State<'a> {
	debt: &'a Debt,
	/// Whether clearing a deferred-interest promotion in time counts as
	/// required. Off for the lenders' minimums, to show what they cost.
	prudent: bool,
	balance: i64,
	due_now: i64,
	interest_now: i64,
	interest: i64,
	paid: i64,
	shadow: i64,
	deferred_charged: i64,
	cleared: Option<u32>,
	lump: Option<Lump>,
}

impl<'a> State<'a> {
	fn new(debt: &'a Debt, prudent: bool) -> Self {
		Self {
			debt,
			prudent,
			balance: debt.owed_minor,
			due_now: 0,
			interest_now: 0,
			interest: 0,
			paid: 0,
			shadow: 0,
			deferred_charged: 0,
			cleared: None,
			lump: None,
		}
	}

	fn done(&self) -> bool {
		self.balance <= 0
	}

	fn in_promo(&self, month: u32) -> Option<Promo> {
		self.debt.promo.filter(|promo| month <= promo.months)
	}

	/// Adds the month's interest, and any deferred interest charged back
	/// when a promotion has just ended with a balance.
	fn accrue(&mut self, month: u32) {
		let rate = match self.in_promo(month) {
			Some(promo) => {
				if promo.deferred {
					self.shadow += interest(self.balance, self.debt.rate_bps);
				}
				promo.rate_bps
			}
			None => {
				if let Some(promo) = self.debt.promo
					&& promo.deferred
					&& month == promo.months + 1
					&& self.shadow > 0
				{
					self.balance += self.shadow;
					self.interest += self.shadow;
					self.deferred_charged = self.shadow;
					self.shadow = 0;
				}
				self.debt.rate_bps
			}
		};
		// The final payment is a fixed sum in the agreement, so its month
		// adds no interest and requires no instalment of its own.
		if self.final_due(month) {
			self.interest_now = 0;
			self.due_now = 0;
			return;
		}
		self.interest_now = interest(self.balance, rate);
		self.balance += self.interest_now;
		self.interest += self.interest_now;
		self.due_now = self.required(month);
	}

	fn final_due(&self, month: u32) -> bool {
		self.debt
			.final_payment
			.is_some_and(|last| last.month == month)
	}

	fn required(&self, month: u32) -> i64 {
		let balance = self.balance;
		let due = match self.debt.repayment {
			Repayment::Instalment { minor } => minor,
			Repayment::Minimum {
				percent_bps,
				plus_interest,
				floor_minor,
			} => {
				let base = if plus_interest {
					balance - self.interest_now
				} else {
					balance
				};
				let percent = i64::try_from(
					(i128::from(base.max(0)) * i128::from(percent_bps) + 5_000) / 10_000,
				)
				.unwrap_or(i64::MAX);
				let value = if plus_interest {
					percent.saturating_add(self.interest_now)
				} else {
					percent
				};
				value.max(floor_minor)
			}
			Repayment::Full => balance,
			Repayment::Flexible => 0,
		};
		// A deferred-interest promotion is only safe if the balance is gone
		// by its end, so the plan treats clearing it in time as required.
		let due = match self.in_promo(month) {
			Some(promo) if promo.deferred && self.prudent => {
				let months_left = i64::from(promo.months + 1 - month);
				due.max((balance + months_left - 1) / months_left)
			}
			_ => due,
		};
		due.clamp(0, balance)
	}

	fn pay(&mut self, minor: i64) {
		let minor = minor.clamp(0, self.balance);
		self.balance -= minor;
		self.paid += minor;
	}

	/// The rate that ranks this debt for the avalanche: the current one,
	/// except that a deferred-interest promotion ranks at its standard rate
	/// because that interest is accruing behind it.
	fn ranking_rate(&self, month: u32) -> u32 {
		match self.in_promo(month) {
			Some(promo) if !promo.deferred => promo.rate_bps,
			_ => self.debt.rate_bps,
		}
	}

	fn outcome(self) -> Outcome {
		Outcome {
			id: self.debt.id.clone(),
			cleared: self.cleared,
			interest_minor: self.interest,
			paid_minor: self.paid,
			deferred_charged_minor: self.deferred_charged,
			lump: self.lump,
		}
	}
}

fn order(state: &[State<'_>], strategy: &Strategy, month: u32) -> Vec<usize> {
	let mut open: Vec<usize> = (0..state.len())
		.filter(|&index| !state[index].done() && state[index].debt.accepts_extra)
		.collect();
	let by_rate = |a: &usize, b: &usize| {
		let (a, b) = (&state[*a], &state[*b]);
		b.ranking_rate(month)
			.cmp(&a.ranking_rate(month))
			.then(a.balance.cmp(&b.balance))
			.then(a.debt.id.cmp(&b.debt.id))
	};
	match strategy {
		Strategy::Minimums => open.clear(),
		Strategy::Avalanche => open.sort_by(by_rate),
		Strategy::Snowball => open.sort_by(|a, b| {
			state[*a]
				.balance
				.cmp(&state[*b].balance)
				.then_with(|| by_rate(a, b))
		}),
		Strategy::Order(ids) => {
			let rank = |index: &usize| {
				ids.iter()
					.position(|id| *id == state[*index].debt.id)
					.unwrap_or(usize::MAX)
			};
			open.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| by_rate(a, b)));
		}
	}
	open
}

#[cfg(test)]
mod tests {
	use super::*;

	fn card(id: &str, owed: i64, rate_bps: u32) -> Debt {
		Debt {
			id: id.into(),
			owed_minor: owed,
			rate_bps,
			promo: None,
			repayment: Repayment::Minimum {
				percent_bps: 100,
				plus_interest: true,
				floor_minor: 2_500,
			},
			final_payment: None,
			accepts_extra: true,
		}
	}

	fn loan(id: &str, owed: i64, rate_bps: u32, instalment: i64) -> Debt {
		Debt {
			id: id.into(),
			owed_minor: owed,
			rate_bps,
			promo: None,
			repayment: Repayment::Instalment { minor: instalment },
			final_payment: None,
			accepts_extra: true,
		}
	}

	#[test]
	fn interest_is_a_twelfth_of_the_annual_rate_rounded_half_up() {
		// £1,000 at 24% is £20.00 a month.
		assert_eq!(interest(100_000, 2_400), 2_000);
		// £333.33 at 19.9%: 33333 * 1990 / 120000 = 552.77 → 553.
		assert_eq!(interest(33_333, 1_990), 553);
		assert_eq!(interest(0, 2_400), 0);
		assert_eq!(interest(-5_000, 2_400), 0);
	}

	#[test]
	fn an_instalment_matches_the_annuity_formula() {
		// £10,000 over 36 months at 6.9%: the annuity formula gives £308.31.
		let payment = instalment(1_000_000, 690, 36, 0);
		assert!((30_830..=30_832).contains(&payment), "{payment}");
		// Interest free: an exact split, rounded up.
		assert_eq!(instalment(120_000, 0, 12, 0), 10_000);
		assert_eq!(instalment(100_000, 0, 3, 0), 33_334);
	}

	#[test]
	fn a_pcp_instalment_leaves_the_final_payment() {
		// £20,000 financed, £8,000 final payment, 36 months at 9.9%.
		let payment = instalment(2_000_000, 990, 36, 800_000);
		let mut balance = 2_000_000;
		for _ in 0..36 {
			balance += interest(balance, 990);
			balance -= payment;
		}
		assert!(balance <= 800_000 && balance > 800_000 - 36, "{balance}");
		// Without the final payment the instalment is much higher.
		assert!(instalment(2_000_000, 990, 36, 0) > payment + 15_000);
	}

	#[test]
	fn months_to_clear_says_when_a_payment_never_clears() {
		assert_eq!(months_to_clear(100_000, 0, 10_000), Some(10));
		// £1,000 at 24% is £20 interest: a £20 payment never clears it.
		assert_eq!(months_to_clear(100_000, 2_400, 2_000), None);
		assert!(months_to_clear(100_000, 2_400, 5_000).unwrap() > 20);
	}

	#[test]
	fn avalanche_costs_less_interest_and_snowball_clears_the_small_one_first() {
		let debts = [
			card("big-expensive", 500_000, 2_990),
			card("small-cheap", 60_000, 990),
			loan("car", 900_000, 690, 25_000),
		];
		let [minimums, avalanche, snowball] = compare(&debts, 60_000);
		assert_eq!(avalanche.short_minor, 0);
		assert!(avalanche.interest_minor < snowball.interest_minor);
		assert!(snowball.interest_minor < minimums.interest_minor);
		assert_eq!(snowball.outcomes[0].id, "small-cheap");
		assert!(
			avalanche.outcome("big-expensive").unwrap().cleared
				< snowball.outcome("big-expensive").unwrap().cleared
		);
		assert!(avalanche.months.unwrap() <= minimums.months.unwrap());
		// Every plan pays back exactly what was owed plus its interest.
		for plan in [&minimums, &avalanche, &snowball] {
			assert_eq!(plan.paid_minor, 1_460_000 + plan.interest_minor);
		}
	}

	#[test]
	fn a_budget_below_the_minimums_is_reported_short() {
		let debts = [card("a", 500_000, 2_490), loan("b", 300_000, 900, 20_000)];
		let required = required_next_month(&debts);
		let plan = plan(&debts, required - 1_000, Strategy::Avalanche);
		assert_eq!(plan.short_minor, 1_000);
	}

	#[test]
	fn a_promotion_ranks_last_in_the_avalanche_until_it_ends() {
		let mut promo = card("zero", 200_000, 2_490);
		promo.promo = Some(Promo {
			rate_bps: 0,
			months: 12,
			deferred: false,
		});
		let debts = [promo, card("standard", 200_000, 1_990)];
		let plan = plan(&debts, 40_000, Strategy::Avalanche);
		assert_eq!(plan.outcomes[0].id, "standard");
		assert_eq!(plan.outcome("zero").unwrap().deferred_charged_minor, 0);
	}

	#[test]
	fn deferred_interest_is_charged_back_when_a_balance_survives_the_promotion() {
		let store = |deferred| Debt {
			id: "store".into(),
			owed_minor: 120_000,
			rate_bps: 2_999,
			promo: Some(Promo {
				rate_bps: 0,
				months: 12,
				deferred,
			}),
			repayment: Repayment::Minimum {
				percent_bps: 300,
				plus_interest: false,
				floor_minor: 2_500,
			},
			final_payment: None,
			accepts_extra: true,
		};
		// The planner makes clearing it in time a requirement, so a big
		// enough budget pays no interest at all.
		let safe = plan(&[store(true)], 20_000, Strategy::Avalanche);
		assert_eq!(safe.interest_minor, 0);
		assert_eq!(safe.outcome("store").unwrap().cleared, Some(6));
		// Minimums alone (3% a month) would leave a balance; the planner
		// still treats clearing it as required, and reports the shortfall.
		let short = plan(&[store(true)], 3_600, Strategy::Avalanche);
		assert!(short.short_minor > 0);
		// Without the deferral nothing is charged back.
		let plain = plan(&[store(false)], 3_600, Strategy::Avalanche);
		assert_eq!(plain.outcome("store").unwrap().deferred_charged_minor, 0);
	}

	#[test]
	fn deferred_interest_is_charged_when_the_promotion_cannot_be_cleared() {
		let debt = Debt {
			id: "store".into(),
			owed_minor: 120_000,
			rate_bps: 2_400,
			promo: Some(Promo {
				rate_bps: 0,
				months: 2,
				deferred: true,
			}),
			repayment: Repayment::Flexible,
			final_payment: None,
			accepts_extra: true,
		};
		// What the lender requires leaves the balance, so two months of
		// interest at 24% on £1,200 (£24 each) are charged back.
		let lender = plan(std::slice::from_ref(&debt), 0, Strategy::Minimums);
		let outcome = lender.outcome("store").unwrap();
		assert_eq!(outcome.deferred_charged_minor, 4_800);
		assert_eq!(outcome.cleared, None);
		// Any strategy treats clearing it in time as required.
		let prudent = plan(&[debt], 60_000, Strategy::Avalanche);
		assert_eq!(prudent.outcome("store").unwrap().cleared, Some(2));
		assert_eq!(prudent.interest_minor, 0);
	}

	#[test]
	fn a_final_payment_beyond_the_monthly_amount_becomes_a_lump() {
		let principal = 2_000_000;
		let payment = instalment(principal, 990, 36, 800_000);
		let mut pcp = loan("pcp", principal, 990, payment);
		pcp.final_payment = Some(FinalPayment { month: 37 });
		let plan = plan(&[pcp], payment, Strategy::Avalanche);
		let outcome = plan.outcome("pcp").unwrap();
		assert_eq!(outcome.cleared, Some(37));
		let lump = outcome.lump.unwrap();
		assert_eq!(lump.month, 37);
		// That month's amount goes towards it; the rest is the lump.
		assert!(
			(799_000..=800_000).contains(&(lump.minor + payment)),
			"{}",
			lump.minor
		);
	}

	#[test]
	fn income_contingent_debts_get_no_spare_money() {
		let mut student = loan("student", 3_000_000, 700, 10_000);
		student.accepts_extra = false;
		let debts = [student, card("card", 100_000, 2_490)];
		let plan = plan(&debts, 60_000, Strategy::Avalanche);
		let card = plan.outcome("card").unwrap();
		assert!(card.cleared.unwrap() <= 3);
		// The student loan only ever gets its instalment.
		let student = plan.outcome("student").unwrap();
		assert!(student.cleared.is_none() || student.cleared.unwrap() > 300);
	}

	#[test]
	fn a_custom_order_is_followed() {
		let debts = [
			card("a", 100_000, 2_990),
			card("b", 100_000, 1_990),
			card("c", 100_000, 990),
		];
		let plan = plan(
			&debts,
			40_000,
			Strategy::Order(vec!["c".into(), "a".into()]),
		);
		let ids: Vec<_> = plan.outcomes.iter().map(|o| o.id.as_str()).collect();
		assert_eq!(ids, ["c", "a", "b"]);
	}

	#[test]
	fn a_payment_below_the_interest_never_finishes() {
		let mut debt = card("a", 1_000_000, 3_000);
		debt.repayment = Repayment::Instalment { minor: 2_000 };
		let plan = plan(&[debt], 2_000, Strategy::Minimums);
		assert_eq!(plan.months, None);
		assert_eq!(plan.outcomes[0].cleared, None);
	}

	#[test]
	fn a_charge_card_is_paid_in_full() {
		let mut debt = card("amex", 85_000, 0);
		debt.repayment = Repayment::Full;
		let plan = plan(&[debt], 0, Strategy::Minimums);
		assert_eq!(plan.months, Some(1));
	}

	#[test]
	fn utilisation_is_in_basis_points() {
		assert_eq!(utilisation_bps(150_000, 500_000), Some(3_000));
		assert_eq!(utilisation_bps(-10, 500_000), Some(0));
		assert_eq!(utilisation_bps(10, 0), None);
	}
}
