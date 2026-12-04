//! What an account is to the person who holds it, beyond its accounting
//! class: a store card rather than any card, a PCP rather than any loan.
//!
//! The product decides which terms are asked for, which fees are offered and
//! which screen the account gets. The server's `AccountKind` stays the
//! accounting class (asset or liability, on budget or not); every product
//! maps to exactly one kind through [`Product::kind`].

use serde::Deserialize;
use serde::Serialize;

/// The account classes the server knows, by their wire names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
	Cash,
	Checking,
	Savings,
	CreditCard,
	Loan,
	Mortgage,
	OtherLiability,
}

/// A kind of account someone can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Product {
	/// An everyday bank account, possibly with an arranged overdraft.
	Current,
	Savings,
	Cash,
	CreditCard,
	/// A card or account that only spends at one retailer.
	StoreCard,
	/// A card whose balance is due in full every month.
	ChargeCard,
	/// Pay later or pay in instalments at checkout, as an account.
	BuyNowPayLater,
	/// Revolving credit that is not a card: a store's credit line, a
	/// personal line of credit.
	LineOfCredit,
	PersonalLoan,
	/// A loan for a car that the borrower owns from the start.
	AutoLoan,
	/// Hire purchase: fixed instalments, the car is owned after the last.
	HirePurchase,
	/// Personal contract purchase: lower instalments and an optional final
	/// payment, with a mileage allowance.
	PersonalContractPurchase,
	/// A lease or personal contract hire: the car goes back at the end.
	VehicleLease,
	/// A fixed-sum credit agreement for goods from a retailer, often
	/// interest free for a time.
	RetailFinance,
	StudentLoan,
	Mortgage,
	/// Money owed to family or friends.
	FamilyLoan,
	OtherDebt,
}

/// How the product's balance behaves, which decides most of its screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
	/// Money held: current, savings, cash.
	Everyday,
	/// Credit that can be spent again as it is repaid.
	Revolving,
	/// A fixed sum repaid in instalments.
	Instalment,
	/// Finance for a vehicle: instalments, and for PCP and leases a
	/// mileage allowance and end-of-agreement charges.
	Vehicle,
}

/// The terms a product's setup asks for, in the order they are asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
	Lender,
	/// APR on debts; AER on savings; the overdraft rate on a current
	/// account.
	Rate,
	Promo,
	DeferredInterest,
	CreditLimit,
	Minimum,
	PaymentDay,
	StatementDay,
	ScheduledPayment,
	Principal,
	Deposit,
	Term,
	FirstPayment,
	FinalPayment,
	Mileage,
}

impl Product {
	pub const ALL: [Self; 18] = [
		Self::Current,
		Self::Savings,
		Self::Cash,
		Self::CreditCard,
		Self::StoreCard,
		Self::ChargeCard,
		Self::BuyNowPayLater,
		Self::LineOfCredit,
		Self::PersonalLoan,
		Self::AutoLoan,
		Self::HirePurchase,
		Self::PersonalContractPurchase,
		Self::VehicleLease,
		Self::RetailFinance,
		Self::StudentLoan,
		Self::Mortgage,
		Self::FamilyLoan,
		Self::OtherDebt,
	];

	/// The accounting class the server stores for this product.
	pub const fn kind(self) -> Kind {
		match self {
			Self::Current => Kind::Checking,
			Self::Savings => Kind::Savings,
			Self::Cash => Kind::Cash,
			Self::CreditCard
			| Self::StoreCard
			| Self::ChargeCard
			| Self::BuyNowPayLater
			| Self::LineOfCredit => Kind::CreditCard,
			Self::PersonalLoan
			| Self::AutoLoan
			| Self::HirePurchase
			| Self::PersonalContractPurchase
			| Self::VehicleLease
			| Self::RetailFinance
			| Self::StudentLoan
			| Self::FamilyLoan => Kind::Loan,
			Self::Mortgage => Kind::Mortgage,
			Self::OtherDebt => Kind::OtherLiability,
		}
	}

	/// The product an account of `kind` is when nobody said more.
	pub const fn default_for(kind: Kind) -> Self {
		match kind {
			Kind::Cash => Self::Cash,
			Kind::Checking => Self::Current,
			Kind::Savings => Self::Savings,
			Kind::CreditCard => Self::CreditCard,
			Kind::Loan => Self::PersonalLoan,
			Kind::Mortgage => Self::Mortgage,
			Kind::OtherLiability => Self::OtherDebt,
		}
	}

	pub const fn family(self) -> Family {
		match self {
			Self::Current | Self::Savings | Self::Cash => Family::Everyday,
			Self::CreditCard
			| Self::StoreCard
			| Self::ChargeCard
			| Self::BuyNowPayLater
			| Self::LineOfCredit => Family::Revolving,
			Self::AutoLoan
			| Self::HirePurchase
			| Self::PersonalContractPurchase
			| Self::VehicleLease => Family::Vehicle,
			Self::PersonalLoan
			| Self::RetailFinance
			| Self::StudentLoan
			| Self::Mortgage
			| Self::FamilyLoan
			| Self::OtherDebt => Family::Instalment,
		}
	}

	/// Whether the balance is money owed.
	pub const fn is_debt(self) -> bool {
		!matches!(self.family(), Family::Everyday)
	}

	/// Whether repayments follow income rather than the balance, so paying
	/// more than required is rarely the best use of spare money.
	pub const fn income_contingent(self) -> bool {
		matches!(self, Self::StudentLoan)
	}

	/// Whether the agreement has a mileage allowance with excess charges.
	pub const fn has_mileage(self) -> bool {
		matches!(self, Self::PersonalContractPurchase | Self::VehicleLease)
	}

	/// The terms the setup asks for. Everything is optional; this is what is
	/// worth asking.
	pub fn fields(self) -> &'static [Field] {
		use Field::*;
		match self {
			Self::Current => &[Rate, CreditLimit],
			Self::Savings => &[Rate],
			Self::Cash => &[],
			Self::CreditCard | Self::LineOfCredit => &[
				Lender,
				Rate,
				Promo,
				CreditLimit,
				Minimum,
				PaymentDay,
				StatementDay,
			],
			Self::StoreCard => &[
				Lender,
				Rate,
				Promo,
				DeferredInterest,
				CreditLimit,
				Minimum,
				PaymentDay,
			],
			Self::ChargeCard => &[Lender, CreditLimit, PaymentDay, StatementDay],
			Self::BuyNowPayLater => &[Lender, Rate, CreditLimit, ScheduledPayment, PaymentDay],
			Self::PersonalLoan | Self::AutoLoan | Self::Mortgage => &[
				Lender,
				Rate,
				Principal,
				Term,
				ScheduledPayment,
				FirstPayment,
				PaymentDay,
			],
			Self::HirePurchase => &[
				Lender,
				Rate,
				Principal,
				Deposit,
				Term,
				ScheduledPayment,
				FinalPayment,
				FirstPayment,
				PaymentDay,
			],
			Self::PersonalContractPurchase => &[
				Lender,
				Rate,
				Principal,
				Deposit,
				Term,
				ScheduledPayment,
				FinalPayment,
				Mileage,
				FirstPayment,
				PaymentDay,
			],
			Self::VehicleLease => &[
				Lender,
				Deposit,
				Term,
				ScheduledPayment,
				Mileage,
				FirstPayment,
				PaymentDay,
			],
			Self::RetailFinance => &[
				Lender,
				Rate,
				Promo,
				DeferredInterest,
				Principal,
				Deposit,
				Term,
				ScheduledPayment,
				FirstPayment,
				PaymentDay,
			],
			Self::StudentLoan => &[Lender, Rate, ScheduledPayment],
			Self::FamilyLoan => &[Lender, ScheduledPayment, PaymentDay],
			Self::OtherDebt => &[Lender, Rate, ScheduledPayment, PaymentDay],
		}
	}

	pub fn asks(self, field: Field) -> bool {
		self.fields().contains(&field)
	}

	/// The charges worth offering first when adding a fee to this product.
	pub fn charges(self) -> &'static [Charge] {
		use Charge::*;
		match self.family() {
			Family::Everyday => &[
				Interest,
				ReturnedPayment,
				OverLimit,
				ForeignTransaction,
				AnnualFee,
				Other,
			],
			Family::Revolving => &[
				Interest,
				LatePayment,
				OverLimit,
				CashAdvance,
				ForeignTransaction,
				BalanceTransfer,
				AnnualFee,
				ReturnedPayment,
				Other,
			],
			Family::Vehicle if self.has_mileage() => &[
				MissedPayment,
				LatePayment,
				ExcessMileage,
				Damage,
				EndOfAgreement,
				EarlySettlement,
				ReturnedPayment,
				Collection,
				Other,
			],
			Family::Vehicle => &[
				MissedPayment,
				LatePayment,
				EndOfAgreement,
				EarlySettlement,
				ReturnedPayment,
				Collection,
				Other,
			],
			Family::Instalment => &[
				Interest,
				MissedPayment,
				LatePayment,
				Arrangement,
				EarlySettlement,
				ReturnedPayment,
				Collection,
				Other,
			],
		}
	}
}

/// A fee or charge that adds to what is owed (or takes from what is held).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Charge {
	Interest,
	LatePayment,
	MissedPayment,
	/// A payment that bounced.
	ReturnedPayment,
	OverLimit,
	CashAdvance,
	ForeignTransaction,
	BalanceTransfer,
	AnnualFee,
	/// Arranging or administering the agreement.
	Arrangement,
	/// Damage beyond fair wear and tear when a vehicle goes back.
	Damage,
	ExcessMileage,
	/// A documentation, collection or option-to-purchase fee at the end.
	EndOfAgreement,
	EarlySettlement,
	/// Debt collection or recovery costs.
	Collection,
	Other,
}

impl Charge {
	pub const ALL: [Self; 16] = [
		Self::Interest,
		Self::LatePayment,
		Self::MissedPayment,
		Self::ReturnedPayment,
		Self::OverLimit,
		Self::CashAdvance,
		Self::ForeignTransaction,
		Self::BalanceTransfer,
		Self::AnnualFee,
		Self::Arrangement,
		Self::Damage,
		Self::ExcessMileage,
		Self::EndOfAgreement,
		Self::EarlySettlement,
		Self::Collection,
		Self::Other,
	];

	/// Whether the charge is a penalty that a payment on time avoids, which
	/// the plan counts separately from interest.
	pub const fn is_penalty(self) -> bool {
		matches!(
			self,
			Self::LatePayment
				| Self::MissedPayment
				| Self::ReturnedPayment
				| Self::OverLimit
				| Self::Collection
		)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_product_maps_to_one_kind_and_back_to_a_default() {
		for product in Product::ALL {
			let kind = product.kind();
			assert_eq!(Product::default_for(kind).kind(), kind, "{product:?}");
		}
	}

	#[test]
	fn only_everyday_products_hold_money() {
		for product in Product::ALL {
			assert_eq!(
				product.is_debt(),
				!matches!(product, Product::Current | Product::Savings | Product::Cash),
				"{product:?}"
			);
		}
	}

	#[test]
	fn revolving_credit_stays_on_budget_and_vehicle_finance_does_not() {
		assert_eq!(Product::StoreCard.kind(), Kind::CreditCard);
		assert_eq!(Product::BuyNowPayLater.kind(), Kind::CreditCard);
		assert_eq!(Product::PersonalContractPurchase.kind(), Kind::Loan);
		assert_eq!(Product::RetailFinance.kind(), Kind::Loan);
	}

	#[test]
	fn mileage_products_offer_mileage_and_damage_charges() {
		for product in [Product::PersonalContractPurchase, Product::VehicleLease] {
			assert!(product.asks(Field::Mileage));
			assert!(product.charges().contains(&Charge::ExcessMileage));
			assert!(product.charges().contains(&Charge::Damage));
		}
		assert!(
			!Product::HirePurchase
				.charges()
				.contains(&Charge::ExcessMileage)
		);
		assert!(!Product::AutoLoan.asks(Field::Mileage));
	}

	#[test]
	fn wire_names_are_camel_case() {
		assert_eq!(
			serde_json::to_string(&Product::PersonalContractPurchase).unwrap(),
			"\"personalContractPurchase\""
		);
		assert_eq!(
			serde_json::to_string(&Charge::ExcessMileage).unwrap(),
			"\"excessMileage\""
		);
	}
}
