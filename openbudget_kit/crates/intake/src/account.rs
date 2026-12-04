//! What the reader can say about an account: which product it is, its
//! terms, and fees or charges added to it.
//!
//! The model names a product from a closed list and gives each term in
//! exact units. The app decides everything else (the account's class, the
//! screen it gets, the fees it offers) from the product through
//! [`openbudget_debt::Product`].

use openbudget_debt::Charge;
use openbudget_debt::Product;
use openbudget_debt::mileage::DistanceUnit;
use schemars::JsonSchema;
use serde::Deserialize;
use serde::Serialize;

use crate::schema::Date;
use crate::schema::Money;

/// The kind of account, card, loan or agreement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccountProduct {
	/// An everyday bank account (checking account), possibly with an overdraft.
	CurrentAccount,
	/// A savings or deposit account, including fixed-term and notice accounts.
	Savings,
	Cash,
	CreditCard,
	/// A card or account usable only with one retailer.
	StoreCard,
	/// A card whose balance is due in full each month.
	ChargeCard,
	/// Pay later or pay in instalments at checkout.
	BuyNowPayLater,
	/// Revolving credit that is not a card, including a retailer's credit line.
	LineOfCredit,
	PersonalLoan,
	/// A loan for a vehicle the borrower owns from the start (an auto loan).
	AutoLoan,
	/// Hire purchase: fixed instalments, the vehicle is owned after the last.
	HirePurchase,
	/// Personal contract purchase: instalments, an optional final (balloon)
	/// payment and a mileage allowance.
	Pcp,
	/// A vehicle lease or personal contract hire: it goes back at the end.
	VehicleLease,
	/// A fixed-sum credit agreement for goods from a retailer.
	RetailFinance,
	StudentLoan,
	Mortgage,
	/// Money owed to family or friends.
	FamilyLoan,
	OtherDebt,
}

impl From<AccountProduct> for Product {
	fn from(product: AccountProduct) -> Self {
		match product {
			AccountProduct::CurrentAccount => Self::Current,
			AccountProduct::Savings => Self::Savings,
			AccountProduct::Cash => Self::Cash,
			AccountProduct::CreditCard => Self::CreditCard,
			AccountProduct::StoreCard => Self::StoreCard,
			AccountProduct::ChargeCard => Self::ChargeCard,
			AccountProduct::BuyNowPayLater => Self::BuyNowPayLater,
			AccountProduct::LineOfCredit => Self::LineOfCredit,
			AccountProduct::PersonalLoan => Self::PersonalLoan,
			AccountProduct::AutoLoan => Self::AutoLoan,
			AccountProduct::HirePurchase => Self::HirePurchase,
			AccountProduct::Pcp => Self::PersonalContractPurchase,
			AccountProduct::VehicleLease => Self::VehicleLease,
			AccountProduct::RetailFinance => Self::RetailFinance,
			AccountProduct::StudentLoan => Self::StudentLoan,
			AccountProduct::Mortgage => Self::Mortgage,
			AccountProduct::FamilyLoan => Self::FamilyLoan,
			AccountProduct::OtherDebt => Self::OtherDebt,
		}
	}
}

impl From<Product> for AccountProduct {
	fn from(product: Product) -> Self {
		match product {
			Product::Current => Self::CurrentAccount,
			Product::Savings => Self::Savings,
			Product::Cash => Self::Cash,
			Product::CreditCard => Self::CreditCard,
			Product::StoreCard => Self::StoreCard,
			Product::ChargeCard => Self::ChargeCard,
			Product::BuyNowPayLater => Self::BuyNowPayLater,
			Product::LineOfCredit => Self::LineOfCredit,
			Product::PersonalLoan => Self::PersonalLoan,
			Product::AutoLoan => Self::AutoLoan,
			Product::HirePurchase => Self::HirePurchase,
			Product::PersonalContractPurchase => Self::Pcp,
			Product::VehicleLease => Self::VehicleLease,
			Product::RetailFinance => Self::RetailFinance,
			Product::StudentLoan => Self::StudentLoan,
			Product::Mortgage => Self::Mortgage,
			Product::FamilyLoan => Self::FamilyLoan,
			Product::OtherDebt => Self::OtherDebt,
		}
	}
}

/// A fee or charge added to an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChargeKind {
	Interest,
	LatePayment,
	MissedPayment,
	/// A payment that bounced or was returned unpaid.
	ReturnedPayment,
	OverLimit,
	CashAdvance,
	ForeignTransaction,
	BalanceTransfer,
	AnnualFee,
	/// Arrangement, setup or administration of the agreement.
	Arrangement,
	/// Damage found when a vehicle or item is returned.
	Damage,
	ExcessMileage,
	/// Documentation, collection or option-to-purchase fees at the end.
	EndOfAgreement,
	EarlySettlement,
	/// Debt collection or recovery costs.
	Collection,
	Other,
}

impl From<ChargeKind> for Charge {
	fn from(kind: ChargeKind) -> Self {
		match kind {
			ChargeKind::Interest => Self::Interest,
			ChargeKind::LatePayment => Self::LatePayment,
			ChargeKind::MissedPayment => Self::MissedPayment,
			ChargeKind::ReturnedPayment => Self::ReturnedPayment,
			ChargeKind::OverLimit => Self::OverLimit,
			ChargeKind::CashAdvance => Self::CashAdvance,
			ChargeKind::ForeignTransaction => Self::ForeignTransaction,
			ChargeKind::BalanceTransfer => Self::BalanceTransfer,
			ChargeKind::AnnualFee => Self::AnnualFee,
			ChargeKind::Arrangement => Self::Arrangement,
			ChargeKind::Damage => Self::Damage,
			ChargeKind::ExcessMileage => Self::ExcessMileage,
			ChargeKind::EndOfAgreement => Self::EndOfAgreement,
			ChargeKind::EarlySettlement => Self::EarlySettlement,
			ChargeKind::Collection => Self::Collection,
			ChargeKind::Other => Self::Other,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Distance {
	Miles,
	Kilometres,
}

impl From<Distance> for DistanceUnit {
	fn from(unit: Distance) -> Self {
		match unit {
			Distance::Miles => Self::Miles,
			Distance::Kilometres => Self::Kilometres,
		}
	}
}

/// What was stated about an account. Every field is optional: give only
/// what the input states or what follows from it directly, never a typical
/// value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Terms {
	/// The bank, lender, retailer or person.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub lender: Option<String>,
	/// The current balance as a positive magnitude: owed on a debt, held on
	/// savings or a current account.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub balance: Option<Money>,
	/// The annual rate in basis points: APR on a debt or an overdraft, AER on
	/// savings. 24.9% is 2490; 0% is 0.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[schemars(range(max = 999_999))]
	pub rate_bps: Option<u32>,
	/// A promotional rate in basis points, such as 0 for "0% for 12 months".
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[schemars(range(max = 999_999))]
	pub promo_rate_bps: Option<u32>,
	/// How many months the promotional rate lasts from today, when stated
	/// as a length.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[schemars(range(min = 1, max = 600))]
	pub promo_months: Option<u16>,
	/// When the promotional rate ends, when stated as a date.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub promo_ends: Option<Date>,
	/// True when interest for the whole promotional period is charged if
	/// anything is left at its end ("no interest if paid in full").
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub deferred_interest: Option<bool>,
	/// The credit limit, or the arranged overdraft on a current account.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub credit_limit: Option<Money>,
	/// The minimum payment's percentage of the balance in basis points
	/// (1% is 100).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[schemars(range(max = 10_000))]
	pub minimum_percent_bps: Option<u32>,
	/// True when the minimum adds that month's interest to the percentage.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub minimum_plus_interest: Option<bool>,
	/// The lowest minimum payment, such as £25.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub minimum_floor: Option<Money>,
	/// Day of the month payments are due.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[schemars(range(min = 1, max = 31))]
	pub payment_day: Option<u8>,
	/// The regular monthly payment or instalment.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub monthly_payment: Option<Money>,
	/// The amount borrowed or financed, after any deposit.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub principal: Option<Money>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub deposit: Option<Money>,
	/// The agreement's full length in months.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[schemars(range(min = 1, max = 600))]
	pub term_months: Option<u16>,
	/// Monthly payments still to make, when stated.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[schemars(range(min = 0, max = 600))]
	pub payments_left: Option<u16>,
	/// A final, balloon or optional final payment (a PCP's guaranteed
	/// future value), or an option-to-purchase fee.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub final_payment: Option<Money>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub distance_unit: Option<Distance>,
	/// Distance allowed a year on a PCP or lease.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[schemars(range(min = 1, max = 1_000_000))]
	pub annual_distance: Option<u32>,
	/// The charge per mile or kilometre over the allowance, in tenths of a
	/// minor unit: 7.2p a mile is 72, 15 cents a kilometre is 150.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[schemars(range(min = 0, max = 1_000_000))]
	pub excess_tenths_minor: Option<u32>,
}

impl Terms {
	/// Every amount the terms state, the balance first.
	pub fn money(&self) -> impl Iterator<Item = Money> {
		[
			self.balance,
			self.credit_limit,
			self.minimum_floor,
			self.monthly_payment,
			self.principal,
			self.deposit,
			self.final_payment,
		]
		.into_iter()
		.flatten()
	}

	/// Checks ranges the schema states, after deserialization.
	pub(crate) fn validate(&self, review_text: impl Fn(&str) -> bool) -> Result<(), &'static str> {
		if self
			.lender
			.as_deref()
			.is_some_and(|lender| !review_text(lender))
		{
			return Err("invalid lender name");
		}
		if self.money().any(|money| money.minor < 0) {
			return Err("account terms use nonnegative magnitudes");
		}
		if [self.rate_bps, self.promo_rate_bps]
			.into_iter()
			.flatten()
			.any(|rate| rate > 999_999)
			|| self.minimum_percent_bps.is_some_and(|bps| bps > 10_000)
		{
			return Err("rates are basis points: 24.9% is 2490");
		}
		if self.payment_day.is_some_and(|day| !(1..=31).contains(&day)) {
			return Err("payment day is a day of the month");
		}
		if self
			.term_months
			.is_some_and(|months| !(1..=600).contains(&months))
			|| self
				.promo_months
				.is_some_and(|months| !(1..=600).contains(&months))
			|| self.payments_left.is_some_and(|months| months > 600)
		{
			return Err("terms are at most 600 months");
		}
		if self
			.annual_distance
			.is_some_and(|distance| !(1..=1_000_000).contains(&distance))
			|| self
				.excess_tenths_minor
				.is_some_and(|rate| rate > 1_000_000)
		{
			return Err("invalid mileage allowance");
		}
		let mut currencies = self.money().map(|money| money.currency);
		if let Some(first) = currencies.next()
			&& currencies.any(|currency| currency != first)
		{
			return Err("an account's terms use one currency");
		}
		Ok(())
	}

	/// Whether nothing was stated.
	pub fn is_empty(&self) -> bool {
		*self == Self::default()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_product_round_trips_through_the_shared_product() {
		for product in Product::ALL {
			assert_eq!(Product::from(AccountProduct::from(product)), product);
		}
	}

	#[test]
	fn terms_reject_mixed_currencies_and_bad_ranges() {
		let terms: Terms = serde_json::from_value(serde_json::json!({
			"balance": {"minor": 100, "currency": "GBP"},
			"monthly_payment": {"minor": 10, "currency": "USD"},
		}))
		.unwrap();
		assert!(terms.validate(|_| true).is_err());
		let terms: Terms = serde_json::from_value(serde_json::json!({"payment_day": 32})).unwrap();
		assert!(terms.validate(|_| true).is_err());
		let terms: Terms = serde_json::from_value(serde_json::json!({"rate_bps": 2490})).unwrap();
		assert!(terms.validate(|_| true).is_ok());
		assert!(serde_json::from_value::<Terms>(serde_json::json!({"apr": 24.9})).is_err());
	}
}
