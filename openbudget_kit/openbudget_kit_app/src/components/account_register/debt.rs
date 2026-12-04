//! Account products and agreed terms as the register reads and shows them:
//! their names, the typed draft and its parsing, a debt for the payoff
//! planner, and the figures each kind of account shows. Pure, so the tests
//! read it without a screen.

use std::collections::HashMap;

use chrono::Datelike;
use chrono::Months;
use chrono::NaiveDate;
use openbudget_debt as debt;
use openbudget_debt::Charge;
use openbudget_debt::Family;
use openbudget_debt::Field;
use openbudget_debt::Product;
use openbudget_debt::Repayment;
use openbudget_debt::mileage::Allowance;
use openbudget_debt::mileage::DistanceUnit;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::format_minor_units;
use openbudget_money::parse_minor_units;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::AccountKind;
use openbudget_serverpod_client::AccountTerms;
use openbudget_serverpod_client::Terms;

/// The highest rate accepted, in basis points, as the server accepts.
const MAX_RATE_BPS: i64 = 999_999;
/// The longest agreement accepted, in months.
const MAX_TERM_MONTHS: i64 = 600;

/// The product class of an account whose wire kind is `kind`, or `None`
/// for assets like investments that have no product.
pub(super) fn debt_kind(kind: &str) -> Option<debt::Kind> {
	Some(match kind {
		"cash" => debt::Kind::Cash,
		"checking" => debt::Kind::Checking,
		"savings" => debt::Kind::Savings,
		"creditCard" => debt::Kind::CreditCard,
		"loan" => debt::Kind::Loan,
		"mortgage" => debt::Kind::Mortgage,
		"otherLiability" => debt::Kind::OtherLiability,
		_ => return None,
	})
}

/// The accounting class the server stores for a product.
pub(super) fn account_kind(product: Product) -> AccountKind {
	match product.kind() {
		debt::Kind::Cash => AccountKind::Cash,
		debt::Kind::Checking => AccountKind::Checking,
		debt::Kind::Savings => AccountKind::Savings,
		debt::Kind::CreditCard => AccountKind::CreditCard,
		debt::Kind::Loan => AccountKind::Loan,
		debt::Kind::Mortgage => AccountKind::Mortgage,
		debt::Kind::OtherLiability => AccountKind::OtherLiability,
	}
}

/// The account's product: the one stored with its terms, or the plain one
/// for its kind.
pub(super) fn product_of(account: &Account, terms: Option<&AccountTerms>) -> Option<Product> {
	terms
		.map(|terms| terms.product)
		.or_else(|| debt_kind(&account.kind).map(Product::default_for))
}

/// Whether an account of `product` is budgeted from. Cards are, because
/// spending on them comes from categories; loans are tracked beside the
/// budget, and their payments are transfers to them.
pub(super) fn on_budget(product: Product) -> bool {
	matches!(product.family(), Family::Everyday | Family::Revolving)
}

/// The product's name in the picker and on the account.
pub(crate) fn name(product: Product) -> &'static str {
	match product {
		Product::Current => "Current account",
		Product::Savings => "Savings",
		Product::Cash => "Cash",
		Product::CreditCard => "Credit card",
		Product::StoreCard => "Store card",
		Product::ChargeCard => "Charge card",
		Product::BuyNowPayLater => "Buy now, pay later",
		Product::LineOfCredit => "Line of credit",
		Product::PersonalLoan => "Personal loan",
		Product::AutoLoan => "Car loan",
		Product::HirePurchase => "Hire purchase",
		Product::PersonalContractPurchase => "PCP",
		Product::VehicleLease => "Lease",
		Product::RetailFinance => "Retail finance",
		Product::StudentLoan => "Student loan",
		Product::Mortgage => "Mortgage",
		Product::FamilyLoan => "Family or friends",
		Product::OtherDebt => "Other debt",
	}
}

/// One line under the product's name in the picker.
pub(super) fn detail(product: Product) -> &'static str {
	match product {
		Product::Current => "Everyday spending, with or without an overdraft",
		Product::Savings => "Money put aside, earning interest",
		Product::Cash => "Notes and coins",
		Product::CreditCard => "Spend, repay, spend again",
		Product::StoreCard => "Credit at one shop, often with a promotion",
		Product::ChargeCard => "Paid off in full every month",
		Product::BuyNowPayLater => "A purchase split into instalments",
		Product::LineOfCredit => "Credit to draw on as needed",
		Product::PersonalLoan => "A fixed sum repaid monthly",
		Product::AutoLoan => "A loan for a car you own from the start",
		Product::HirePurchase => "Own the car after the last payment",
		Product::PersonalContractPurchase => "Monthly payments, then an optional final payment",
		Product::VehicleLease => "Hand the car back at the end",
		Product::RetailFinance => "A sofa, phone or bike paid off monthly",
		Product::StudentLoan => "Repayments follow your income",
		Product::Mortgage => "A loan on a home",
		Product::FamilyLoan => "Money owed to someone you know",
		Product::OtherDebt => "Anything else owed",
	}
}

/// The products the account sheet offers, grouped as people think of them.
pub(super) const GROUPS: [(&str, &[Product]); 4] = [
	(
		"Everyday",
		&[Product::Current, Product::Savings, Product::Cash],
	),
	(
		"Cards and credit",
		&[
			Product::CreditCard,
			Product::StoreCard,
			Product::ChargeCard,
			Product::BuyNowPayLater,
			Product::LineOfCredit,
		],
	),
	(
		"Car finance",
		&[
			Product::AutoLoan,
			Product::HirePurchase,
			Product::PersonalContractPurchase,
			Product::VehicleLease,
		],
	),
	(
		"Loans",
		&[
			Product::PersonalLoan,
			Product::RetailFinance,
			Product::StudentLoan,
			Product::Mortgage,
			Product::FamilyLoan,
			Product::OtherDebt,
		],
	),
];

/// A charge's name, which is also its transaction's description.
pub(crate) fn charge_name(charge: Charge) -> &'static str {
	match charge {
		Charge::Interest => "Interest",
		Charge::LatePayment => "Late payment fee",
		Charge::MissedPayment => "Missed payment fee",
		Charge::ReturnedPayment => "Returned payment fee",
		Charge::OverLimit => "Over-limit fee",
		Charge::CashAdvance => "Cash advance fee",
		Charge::ForeignTransaction => "Foreign transaction fee",
		Charge::BalanceTransfer => "Balance transfer fee",
		Charge::AnnualFee => "Annual fee",
		Charge::Arrangement => "Arrangement fee",
		Charge::Damage => "Damage charge",
		Charge::ExcessMileage => "Excess mileage charge",
		Charge::EndOfAgreement => "End of agreement fee",
		Charge::EarlySettlement => "Early settlement fee",
		Charge::Collection => "Collection costs",
		Charge::Other => "Other charge",
	}
}

/// What a rate is called on this product.
pub(super) fn rate_label(product: Product) -> &'static str {
	match product {
		Product::Savings => "Interest rate, AER (%)",
		Product::Current => "Overdraft rate (%)",
		_ => "Interest rate, APR (%)",
	}
}

pub(super) fn limit_label(product: Product) -> &'static str {
	if product == Product::Current {
		"Overdraft limit"
	} else {
		"Credit limit"
	}
}

pub(super) fn unit_name(unit: DistanceUnit, count: i64) -> &'static str {
	match (unit, count == 1) {
		(DistanceUnit::Miles, true) => "mile",
		(DistanceUnit::Miles, false) => "miles",
		(DistanceUnit::Kilometres, true) => "kilometre",
		(DistanceUnit::Kilometres, false) => "kilometres",
	}
}

/// The terms as typed: every figure as the person writes it, in the
/// account's currency and in percent, so a half-typed value stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TermsDraft {
	pub(super) lender: String,
	pub(super) rate: String,
	pub(super) promo_rate: String,
	pub(super) promo_ends: String,
	pub(super) deferred: bool,
	pub(super) credit_limit: String,
	pub(super) minimum_percent: String,
	pub(super) minimum_plus_interest: bool,
	pub(super) minimum_floor: String,
	pub(super) payment_day: String,
	pub(super) statement_day: String,
	pub(super) monthly: String,
	pub(super) principal: String,
	pub(super) deposit: String,
	pub(super) term: String,
	pub(super) first_payment: String,
	pub(super) final_payment: String,
	pub(super) unit: Option<DistanceUnit>,
	pub(super) annual: String,
	pub(super) excess: String,
	pub(super) distance_start: String,
	pub(super) distance_now: String,
	pub(super) distance_now_on: String,
}

impl TermsDraft {
	/// The stored terms written out for editing in `currency`.
	pub(super) fn from_terms(terms: &Terms, currency: &str) -> Self {
		let decimals = currency_decimals_for_code(currency);
		let money = |value: Option<i64>| {
			value.map_or_else(String::new, |minor| format_minor_units(minor, decimals))
		};
		let number = |value: Option<i64>| value.map_or_else(String::new, |value| value.to_string());
		let day = |value: &Option<String>| {
			value
				.as_deref()
				.and_then(|value| value.get(..10))
				.unwrap_or_default()
				.to_owned()
		};
		Self {
			lender: terms.lender.clone().unwrap_or_default(),
			rate: terms.rate_bps.map_or_else(String::new, percent_input),
			promo_rate: terms.promo_rate_bps.map_or_else(String::new, percent_input),
			promo_ends: day(&terms.promo_ends_on),
			deferred: terms.deferred_interest,
			credit_limit: money(terms.credit_limit_minor),
			minimum_percent: terms
				.minimum_percent_bps
				.map_or_else(String::new, percent_input),
			minimum_plus_interest: terms.minimum_plus_interest,
			minimum_floor: money(terms.minimum_floor_minor),
			payment_day: number(terms.payment_day),
			statement_day: number(terms.statement_day),
			monthly: money(terms.scheduled_payment_minor),
			principal: money(terms.principal_minor),
			deposit: money(terms.deposit_minor),
			term: number(terms.term_months),
			first_payment: day(&terms.first_payment_on),
			final_payment: money(terms.final_payment_minor),
			unit: terms.distance_unit,
			annual: number(terms.annual_distance),
			excess: terms
				.excess_distance_milli_minor
				.map_or_else(String::new, |milli| {
					format_minor_units(milli, decimals + 3)
						.trim_end_matches('0')
						.trim_end_matches('.')
						.to_owned()
				}),
			distance_start: number(terms.distance_at_start),
			distance_now: number(terms.distance_now),
			distance_now_on: day(&terms.distance_now_on),
		}
	}

	/// The terms `product` asks for, checked, in `currency`'s minor units.
	/// Terms the product does not ask for are left out. The error names
	/// the first figure that cannot be read.
	pub(super) fn parse(&self, product: Product, currency: &str) -> Result<Terms, String> {
		let decimals = currency_decimals_for_code(currency);
		let mut terms = Terms::default();
		let asks = |field| product.asks(field);
		if asks(Field::Lender) {
			let lender = self.lender.trim();
			if lender.chars().count() > 120 {
				return Err("Shorten the lender’s name.".into());
			}
			terms.lender = (!lender.is_empty()).then(|| lender.to_owned());
		}
		if asks(Field::Rate) {
			terms.rate_bps = rate(&self.rate, "the interest rate")?;
		}
		if asks(Field::Promo) {
			terms.promo_rate_bps = rate(&self.promo_rate, "the promotional rate")?;
			terms.promo_ends_on = day(&self.promo_ends, "the promotion’s end date")?;
			if terms.promo_ends_on.is_some() && terms.promo_rate_bps.is_none() {
				return Err("Enter the promotional rate, or clear its end date.".into());
			}
		}
		if asks(Field::DeferredInterest) {
			terms.deferred_interest = self.deferred;
			if self.deferred && terms.promo_rate_bps.is_none() {
				return Err("Deferred interest needs a promotional rate.".into());
			}
		}
		if asks(Field::CreditLimit) {
			terms.credit_limit_minor = money(&self.credit_limit, decimals, limit_label(product))?;
		}
		if asks(Field::Minimum) {
			terms.minimum_percent_bps = rate(&self.minimum_percent, "the minimum payment")?;
			if terms.minimum_percent_bps.is_some_and(|bps| bps > 10_000) {
				return Err("A minimum payment is at most 100% of the balance.".into());
			}
			terms.minimum_plus_interest = self.minimum_plus_interest;
			terms.minimum_floor_minor = money(
				&self.minimum_floor,
				decimals,
				"the smallest minimum payment",
			)?;
		}
		if asks(Field::PaymentDay) {
			terms.payment_day = whole(&self.payment_day, 1, 31, "the payment day")?;
		}
		if asks(Field::StatementDay) {
			terms.statement_day = whole(&self.statement_day, 1, 31, "the statement day")?;
		}
		if asks(Field::ScheduledPayment) {
			terms.scheduled_payment_minor = money(&self.monthly, decimals, "the monthly payment")?;
		}
		if asks(Field::Principal) {
			terms.principal_minor = money(&self.principal, decimals, "the amount borrowed")?;
		}
		if asks(Field::Deposit) {
			terms.deposit_minor = money(&self.deposit, decimals, "the deposit")?;
		}
		if asks(Field::Term) {
			terms.term_months = whole(&self.term, 1, MAX_TERM_MONTHS, "the number of payments")?;
		}
		if asks(Field::FirstPayment) {
			terms.first_payment_on = day(&self.first_payment, "the first payment date")?;
		}
		if asks(Field::FinalPayment) {
			terms.final_payment_minor = money(&self.final_payment, decimals, "the final payment")?;
		}
		if asks(Field::Mileage) {
			terms.annual_distance = whole(&self.annual, 1, 1_000_000, "the yearly allowance")?;
			terms.excess_distance_milli_minor = if self.excess.trim().is_empty() {
				None
			} else {
				Some(
					parse_minor_units(&self.excess, decimals + 3)
						.ok_or("Enter the charge per mile or kilometre over, like 0.08.")?,
				)
			};
			terms.distance_at_start =
				whole(&self.distance_start, 0, i64::MAX, "the starting reading")?;
			terms.distance_now = whole(&self.distance_now, 0, i64::MAX, "the reading now")?;
			terms.distance_now_on = day(&self.distance_now_on, "the reading’s date")?;
			let any = terms.annual_distance.is_some()
				|| terms.excess_distance_milli_minor.is_some()
				|| terms.distance_at_start.is_some()
				|| terms.distance_now.is_some();
			if any {
				terms.distance_unit = Some(self.unit.unwrap_or(DistanceUnit::Miles));
			}
			if terms.distance_now_on.is_some() && terms.distance_now.is_none() {
				return Err("Enter the reading now, or clear its date.".into());
			}
		}
		Ok(terms)
	}
}

fn percent_input(bps: i64) -> String {
	let whole = bps / 100;
	match bps % 100 {
		0 => whole.to_string(),
		part if part % 10 == 0 => format!("{whole}.{}", part / 10),
		part => format!("{whole}.{part:02}"),
	}
}

/// A rate in basis points as people read it: "24.9%".
pub(super) fn percent(bps: i64) -> String {
	format!("{}%", percent_input(bps))
}

fn rate(text: &str, what: &str) -> Result<Option<i64>, String> {
	let text = text.trim().trim_end_matches('%').trim();
	if text.is_empty() {
		return Ok(None);
	}
	parse_minor_units(text, 2)
		.filter(|bps| *bps <= MAX_RATE_BPS)
		.map(Some)
		.ok_or_else(|| format!("Enter {what} as a percentage, like 24.9."))
}

fn money(text: &str, decimals: u8, what: &str) -> Result<Option<i64>, String> {
	if text.trim().is_empty() {
		return Ok(None);
	}
	parse_minor_units(text, decimals)
		.filter(|minor| *minor <= 9_007_199_254_740_991)
		.map(Some)
		.ok_or_else(|| format!("Enter {} as an amount.", what.to_lowercase()))
}

fn whole(text: &str, min: i64, max: i64, what: &str) -> Result<Option<i64>, String> {
	let cleaned: String = text.trim().chars().filter(|c| *c != ',').collect();
	if cleaned.is_empty() {
		return Ok(None);
	}
	cleaned
		.parse::<i64>()
		.ok()
		.filter(|value| (min..=max).contains(value))
		.map(Some)
		.ok_or_else(|| {
			if max == i64::MAX {
				format!("Enter {what} as a whole number.")
			} else {
				format!("Enter {what} as a whole number from {min} to {max}.")
			}
		})
}

fn day(text: &str, what: &str) -> Result<Option<String>, String> {
	let text = text.trim();
	if text.is_empty() {
		return Ok(None);
	}
	NaiveDate::parse_from_str(text, "%Y-%m-%d")
		.ok()
		.filter(|date| date.year() >= 1900)
		.map(|date| Some(format!("{date}T00:00:00.000Z")))
		.ok_or_else(|| format!("Enter {what} in YYYY-MM-DD format."))
}

/// A stored UTC midnight as a calendar date.
pub(super) fn stored_day(value: Option<&str>) -> Option<NaiveDate> {
	NaiveDate::parse_from_str(value?.get(..10)?, "%Y-%m-%d").ok()
}

/// Whole months from `from` to `to`: 4 Dec to 3 Mar is 2, to 4 Mar is 3.
pub(super) fn months_between(from: NaiveDate, to: NaiveDate) -> i64 {
	let months =
		i64::from(to.year() - from.year()) * 12 + i64::from(to.month()) - i64::from(from.month());
	if to.day() < from.day() {
		months - 1
	} else {
		months
	}
}

fn add_months(date: NaiveDate, months: i64) -> Option<NaiveDate> {
	date.checked_add_months(Months::new(u32::try_from(months).ok()?))
}

/// The next date on or after `today` that falls on `day`, or on the last
/// day of a shorter month.
pub(super) fn next_on_day(today: NaiveDate, day: i64) -> Option<NaiveDate> {
	let day = u32::try_from(day)
		.ok()
		.filter(|day| (1..=31).contains(day))?;
	(0..2).find_map(|ahead| {
		let month = add_months(today.with_day(1)?, ahead)?;
		let last = add_months(month, 1)?.pred_opt()?.day();
		let date = month.with_day(day.min(last))?;
		(date >= today).then_some(date)
	})
}

pub(super) fn display(date: NaiveDate) -> String {
	date.format("%-d %b %Y").to_string()
}

/// Where an instalment agreement stands on `today`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Schedule {
	/// Monthly payments made by now, counting one due today.
	pub(super) made: i64,
	/// Monthly payments still to make.
	pub(super) left: i64,
	/// The last monthly payment's date.
	pub(super) last: NaiveDate,
	/// The final payment's date, the month after the last monthly payment,
	/// when there is one.
	pub(super) final_on: Option<NaiveDate>,
}

/// The schedule from a first payment date and a number of monthly
/// payments, when both are known.
pub(super) fn schedule(terms: &Terms, today: NaiveDate) -> Option<Schedule> {
	let first = stored_day(terms.first_payment_on.as_deref())?;
	let term = terms.term_months.filter(|term| *term > 0)?;
	let made = if today < first {
		0
	} else {
		(months_between(first, today) + 1).min(term)
	};
	let last = add_months(first, term - 1)?;
	Some(Schedule {
		made,
		left: term - made,
		last,
		final_on: terms
			.final_payment_minor
			.filter(|minor| *minor > 0)
			.and_then(|_| add_months(first, term)),
	})
}

/// Something the person has not said that a figure would need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Missing {
	Rate,
	Repayment,
}

/// The account as the payoff planner sees it, with what it had to assume.
pub(super) fn to_debt(
	account: &Account,
	product: Product,
	terms: &Terms,
	today: NaiveDate,
) -> (debt::Debt, Vec<Missing>) {
	let mut missing = Vec::new();
	let owed = (-account.balance_minor).max(0);
	let rate_bps = terms.rate_bps.map_or_else(
		|| {
			if !matches!(product, Product::FamilyLoan | Product::ChargeCard) {
				missing.push(Missing::Rate);
			}
			0
		},
		|bps| u32::try_from(bps).unwrap_or(0),
	);
	let promo = terms
		.promo_rate_bps
		.zip(stored_day(terms.promo_ends_on.as_deref()))
		.and_then(|(bps, ends)| {
			let months = months_between(today, ends);
			(months > 0).then(|| debt::Promo {
				rate_bps: u32::try_from(bps).unwrap_or(0),
				months: u32::try_from(months).unwrap_or(u32::MAX),
				deferred: terms.deferred_interest,
			})
		});
	let repayment = if product == Product::ChargeCard {
		Repayment::Full
	} else if let Some(percent) = terms.minimum_percent_bps {
		Repayment::Minimum {
			percent_bps: u32::try_from(percent).unwrap_or(0),
			plus_interest: terms.minimum_plus_interest,
			floor_minor: terms.minimum_floor_minor.unwrap_or(0),
		}
	} else if let Some(minor) = terms.scheduled_payment_minor.filter(|minor| *minor > 0) {
		Repayment::Instalment { minor }
	} else {
		if product != Product::FamilyLoan {
			missing.push(Missing::Repayment);
		}
		Repayment::Flexible
	};
	let final_payment = schedule(terms, today)
		.filter(|schedule| schedule.final_on.is_some())
		.map(|schedule| debt::FinalPayment {
			month: u32::try_from(schedule.left + 1).unwrap_or(u32::MAX),
		});
	(
		debt::Debt {
			id: account.id.clone().unwrap_or_default(),
			owed_minor: owed,
			rate_bps,
			promo,
			repayment,
			final_payment,
			accepts_extra: !product.income_contingent() && product != Product::VehicleLease,
		},
		missing,
	)
}

/// One figure on an account's panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Fact {
	pub(super) label: String,
	pub(super) value: String,
	/// Whether it warns of a cost to act on.
	pub(super) warn: bool,
}

fn fact(label: &str, value: impl Into<String>) -> Fact {
	Fact {
		label: label.to_owned(),
		value: value.into(),
		warn: false,
	}
}

fn warning(label: &str, value: impl Into<String>) -> Fact {
	Fact {
		warn: true,
		..fact(label, value)
	}
}

/// The figures an account of `product` shows above its register, from its
/// balance and terms on `today`.
pub(super) fn facts(
	account: &Account,
	product: Product,
	terms: &Terms,
	today: NaiveDate,
) -> Vec<Fact> {
	let code = account.currency_code.as_str();
	let amount = |minor: i64| format_minor_for_code(minor, code);
	let mut facts = Vec::new();
	if let Some(lender) = &terms.lender {
		facts.push(fact("Lender", lender.clone()));
	}
	if product.family() == Family::Everyday {
		everyday(&mut facts, account, product, terms, &amount);
		return facts;
	}
	let owed = (-account.balance_minor).max(0);
	let (debt, _) = to_debt(account, product, terms, today);
	if product.family() == Family::Revolving
		&& let Some(limit) = terms.credit_limit_minor.filter(|limit| *limit > 0)
	{
		let left = limit - owed;
		if left < 0 {
			facts.push(warning("Over the limit by", amount(-left)));
		} else {
			facts.push(fact("Available to spend", amount(left)));
		}
		if let Some(used) = debt::plan::utilisation_bps(owed, limit) {
			// Whole percent, as statements show it.
			facts.push(fact("Credit used", percent(i64::from(used / 100 * 100))));
		}
	}
	if let Some(bps) = terms.rate_bps {
		facts.push(fact("Interest rate", format!("{} APR", percent(bps))));
	}
	if let (Some(promo), Some(ends)) = (debt.promo, stored_day(terms.promo_ends_on.as_deref())) {
		facts.push(fact(
			"Promotion",
			format!(
				"{} until {}",
				percent(i64::from(promo.rate_bps)),
				display(ends)
			),
		));
		if promo.deferred && owed > 0 {
			facts.push(warning(
				"Deferred interest",
				format!(
					"Clear {} by {} or interest is charged from the start of the promotion",
					amount(owed),
					display(ends)
				),
			));
		}
	}
	let due = terms
		.payment_day
		.and_then(|day| next_on_day(today, day))
		.map(display);
	match debt.repayment {
		Repayment::Full if owed > 0 => {
			let when = due.map_or_else(String::new, |due| format!(" by {due}"));
			facts.push(fact("Pay in full", format!("{}{when}", amount(owed))));
		}
		Repayment::Minimum { .. } if owed > 0 => {
			let when = due.map_or_else(String::new, |due| format!(", due {due}"));
			facts.push(fact(
				"Minimum payment",
				format!(
					"about {}{when}",
					amount(debt::plan::required_next_month(std::slice::from_ref(&debt)))
				),
			));
		}
		Repayment::Instalment { minor } => {
			let when = due.map_or_else(String::new, |due| format!(", next on {due}"));
			facts.push(fact("Monthly payment", format!("{}{when}", amount(minor))));
		}
		_ => {
			if let Some(due) = due {
				facts.push(fact("Payment due", due));
			}
		}
	}
	if let Some(schedule) = schedule(terms, today) {
		facts.push(fact(
			"Payments left",
			format!(
				"{} of {}, the last on {}",
				schedule.left,
				schedule.left + schedule.made,
				display(schedule.last)
			),
		));
		if let (Some(on), Some(minor)) = (schedule.final_on, terms.final_payment_minor) {
			let label = if product == Product::PersonalContractPurchase {
				"Optional final payment"
			} else {
				"Final payment"
			};
			facts.push(fact(label, format!("{} on {}", amount(minor), display(on))));
		}
	}
	if owed > 0 && product != Product::FamilyLoan && !product.income_contingent() {
		payoff(&mut facts, &debt, today, &amount);
	}
	if product.income_contingent() {
		facts.push(fact(
			"Repayments",
			"Follow your income. Check when the loan is written off before paying extra.",
		));
	}
	if product.has_mileage() {
		mileage(&mut facts, terms, today, &amount);
	}
	facts
}

fn everyday(
	facts: &mut Vec<Fact>,
	account: &Account,
	product: Product,
	terms: &Terms,
	amount: &dyn Fn(i64) -> String,
) {
	let balance = account.balance_minor;
	if let Some(bps) = terms.rate_bps {
		if product == Product::Savings {
			facts.push(fact("Interest rate", format!("{} AER", percent(bps))));
			if balance > 0 {
				let year = i64::try_from(i128::from(balance) * i128::from(bps) / 10_000)
					.unwrap_or(i64::MAX);
				facts.push(fact(
					"A year’s interest at this balance",
					format!("about {}", amount(year)),
				));
			}
		} else {
			facts.push(fact("Overdraft rate", percent(bps)));
		}
	}
	if product == Product::Current
		&& let Some(limit) = terms.credit_limit_minor.filter(|limit| *limit > 0)
	{
		facts.push(fact("Overdraft limit", amount(limit)));
		if balance < 0 {
			let left = limit + balance;
			if left < 0 {
				facts.push(warning("Past the overdraft limit by", amount(-left)));
			} else {
				facts.push(fact("Overdraft left", amount(left)));
			}
		}
	}
}

/// When the debt clears at what the lender asks, and the interest on the
/// way.
fn payoff(
	facts: &mut Vec<Fact>,
	debt: &debt::Debt,
	today: NaiveDate,
	amount: &dyn Fn(i64) -> String,
) {
	if matches!(debt.repayment, Repayment::Flexible) {
		return;
	}
	if let Repayment::Instalment { minor } = debt.repayment
		&& debt.promo.is_none()
		&& minor <= debt::plan::interest(debt.owed_minor, debt.rate_bps)
	{
		facts.push(warning(
			"Monthly payment",
			"Does not cover the interest, so the balance grows",
		));
		return;
	}
	let plan = debt::plan::plan(std::slice::from_ref(debt), 0, debt::Strategy::Minimums);
	let Some(outcome) = plan.outcome(&debt.id) else {
		return;
	};
	match outcome
		.cleared
		.and_then(|month| add_months(today, i64::from(month)))
	{
		Some(cleared) => {
			facts.push(fact("Paid off", cleared.format("%B %Y").to_string()));
			if outcome.interest_minor > 0 {
				facts.push(fact(
					"Interest still to pay",
					format!("about {}", amount(outcome.interest_minor)),
				));
			}
		}
		None => {
			facts.push(warning(
				"Paid off",
				"Not within 50 years at the minimum payments",
			));
		}
	}
	if outcome.deferred_charged_minor > 0 {
		facts.push(warning(
			"Charged back at the minimums",
			format!("about {}", amount(outcome.deferred_charged_minor)),
		));
	}
}

fn mileage(facts: &mut Vec<Fact>, terms: &Terms, today: NaiveDate, amount: &dyn Fn(i64) -> String) {
	let Some(unit) = terms.distance_unit else {
		return;
	};
	let Some(per_year) = terms.annual_distance else {
		return;
	};
	facts.push(fact(
		"Mileage allowance",
		format!("{} {} a year", grouped(per_year), unit_name(unit, per_year)),
	));
	let (Some(term), Some(first), Some(now)) = (
		terms.term_months,
		stored_day(terms.first_payment_on.as_deref()),
		terms.distance_now,
	) else {
		return;
	};
	// The car arrives about a month before the first payment.
	let Some(start) = first.checked_sub_months(Months::new(1)) else {
		return;
	};
	let on = stored_day(terms.distance_now_on.as_deref()).unwrap_or(today);
	let months_in = months_between(start, on).max(1);
	let driven = (now - terms.distance_at_start.unwrap_or(0)).max(0);
	let allowance = Allowance {
		per_year: u32::try_from(per_year).unwrap_or(u32::MAX),
		term_months: u32::try_from(term).unwrap_or(u32::MAX),
		excess_rate_milli_minor: terms.excess_distance_milli_minor.unwrap_or(0),
	};
	let projection = allowance.project(
		u64::try_from(driven).unwrap_or(0),
		u32::try_from(months_in).unwrap_or(u32::MAX),
	);
	let projected = i64::try_from(projection.projected).unwrap_or(i64::MAX);
	let allowed = i64::try_from(projection.allowed).unwrap_or(i64::MAX);
	if projection.over > 0 {
		let over = i64::try_from(projection.over).unwrap_or(i64::MAX);
		let cost = if terms.excess_distance_milli_minor.is_some() {
			format!(", about {}", amount(projection.charge_minor))
		} else {
			String::new()
		};
		facts.push(warning(
			"Mileage pace",
			format!(
				"On course for {} {} over{cost}",
				grouped(over),
				unit_name(unit, over)
			),
		));
	} else {
		facts.push(fact(
			"Mileage pace",
			format!(
				"On course for {} of {} {}",
				grouped(projected),
				grouped(allowed),
				unit_name(unit, allowed)
			),
		));
	}
}

fn grouped(value: i64) -> String {
	let digits = value.unsigned_abs().to_string();
	let mut out = String::new();
	for (index, digit) in digits.chars().enumerate() {
		if index > 0 && (digits.len() - index).is_multiple_of(3) {
			out.push(',');
		}
		out.push(digit);
	}
	if value < 0 { format!("-{out}") } else { out }
}

/// Whether the account is money owed that the payoff planner counts.
pub(super) fn is_debt(account: &Account, terms: Option<&AccountTerms>) -> bool {
	account.closed_at.is_none() && product_of(account, terms).is_some_and(Product::is_debt)
}

/// One currency's debts for the payoff planner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Group {
	pub(super) currency: String,
	pub(super) debts: Vec<debt::Debt>,
	/// Each debt's account name, by id.
	pub(super) names: HashMap<String, String>,
	/// Accounts missing a rate or a repayment, and what is missing.
	pub(super) missing: Vec<(String, Missing)>,
}

impl Group {
	/// What the lenders ask for next month.
	pub(super) fn required(&self) -> i64 {
		debt::plan::required_next_month(&self.debts)
	}
}

/// The debts with something owed, grouped by currency, largest group first.
pub(super) fn groups(
	accounts: &[Account],
	terms: &HashMap<String, AccountTerms>,
	today: NaiveDate,
) -> Vec<Group> {
	let mut groups: Vec<Group> = Vec::new();
	for account in accounts {
		let Some(id) = account.id.as_deref() else {
			continue;
		};
		let stored = terms.get(id);
		if !is_debt(account, stored) || account.balance_minor >= 0 {
			continue;
		}
		let Some(product) = product_of(account, stored) else {
			continue;
		};
		let empty = Terms::default();
		let (debt, missing) = to_debt(
			account,
			product,
			stored.map_or(&empty, |stored| &stored.terms),
			today,
		);
		let index = match groups
			.iter()
			.position(|group| group.currency == account.currency_code)
		{
			Some(index) => index,
			None => {
				groups.push(Group {
					currency: account.currency_code.clone(),
					debts: Vec::new(),
					names: HashMap::new(),
					missing: Vec::new(),
				});
				groups.len() - 1
			}
		};
		let group = &mut groups[index];
		group.names.insert(id.to_owned(), account.name.clone());
		group.missing.extend(
			missing
				.into_iter()
				.map(|missing| (account.name.clone(), missing)),
		);
		group.debts.push(debt);
	}
	groups.sort_by_key(|group| std::cmp::Reverse(group.debts.len()));
	groups
}

pub(super) fn strategy_name(strategy: &debt::Strategy) -> &'static str {
	match strategy {
		debt::Strategy::Minimums => "Only the minimums",
		debt::Strategy::Avalanche => "Highest rate first",
		debt::Strategy::Snowball => "Smallest balance first",
		debt::Strategy::Order(_) => "Your order",
	}
}

pub(super) fn strategy_detail(strategy: &debt::Strategy) -> &'static str {
	match strategy {
		debt::Strategy::Minimums => "What the lenders ask, and nothing more",
		debt::Strategy::Avalanche => "Costs the least interest",
		debt::Strategy::Snowball => "Clears whole debts soonest, for momentum",
		debt::Strategy::Order(_) => "Spare money goes in the order you chose",
	}
}

#[cfg(test)]
#[path = "debt_tests.rs"]
mod tests;
