import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart';

/// Which account class each product belongs to, and how products read.
///
/// Mirrors `Product::kind` in the Rust crate `openbudget-debt`, which the
/// app uses to choose a product's screen. A test keeps the two lists equal.
extension AccountProductRules on AccountProduct {
  /// The accounting class an account of this product has.
  AccountKind get kind => switch (this) {
    AccountProduct.current => AccountKind.checking,
    AccountProduct.savings => AccountKind.savings,
    AccountProduct.cash => AccountKind.cash,
    AccountProduct.creditCard ||
    AccountProduct.storeCard ||
    AccountProduct.chargeCard ||
    AccountProduct.buyNowPayLater ||
    AccountProduct.lineOfCredit => AccountKind.creditCard,
    AccountProduct.personalLoan ||
    AccountProduct.autoLoan ||
    AccountProduct.hirePurchase ||
    AccountProduct.personalContractPurchase ||
    AccountProduct.vehicleLease ||
    AccountProduct.retailFinance ||
    AccountProduct.studentLoan ||
    AccountProduct.familyLoan => AccountKind.loan,
    AccountProduct.mortgage => AccountKind.mortgage,
    AccountProduct.otherDebt => AccountKind.otherLiability,
  };

  /// Whether the agreement has a mileage allowance.
  bool get hasMileage =>
      this == AccountProduct.personalContractPurchase ||
      this == AccountProduct.vehicleLease;

  /// A plain name for messages: "store card", "PCP".
  String get label => switch (this) {
    AccountProduct.current => 'current account',
    AccountProduct.savings => 'savings account',
    AccountProduct.cash => 'cash',
    AccountProduct.creditCard => 'credit card',
    AccountProduct.storeCard => 'store card',
    AccountProduct.chargeCard => 'charge card',
    AccountProduct.buyNowPayLater => 'buy now, pay later account',
    AccountProduct.lineOfCredit => 'line of credit',
    AccountProduct.personalLoan => 'personal loan',
    AccountProduct.autoLoan => 'car loan',
    AccountProduct.hirePurchase => 'hire purchase agreement',
    AccountProduct.personalContractPurchase => 'PCP agreement',
    AccountProduct.vehicleLease => 'vehicle lease',
    AccountProduct.retailFinance => 'retail finance agreement',
    AccountProduct.studentLoan => 'student loan',
    AccountProduct.mortgage => 'mortgage',
    AccountProduct.familyLoan => 'loan from family or friends',
    AccountProduct.otherDebt => 'debt',
  };
}

/// The default description of a charge's transaction.
extension AccountChargeKindLabel on AccountChargeKind {
  String get label => switch (this) {
    AccountChargeKind.interest => 'Interest',
    AccountChargeKind.latePayment => 'Late payment fee',
    AccountChargeKind.missedPayment => 'Missed payment fee',
    AccountChargeKind.returnedPayment => 'Returned payment fee',
    AccountChargeKind.overLimit => 'Over-limit fee',
    AccountChargeKind.cashAdvance => 'Cash advance fee',
    AccountChargeKind.foreignTransaction => 'Foreign transaction fee',
    AccountChargeKind.balanceTransfer => 'Balance transfer fee',
    AccountChargeKind.annualFee => 'Annual fee',
    AccountChargeKind.arrangement => 'Arrangement fee',
    AccountChargeKind.damage => 'Damage charge',
    AccountChargeKind.excessMileage => 'Excess mileage charge',
    AccountChargeKind.endOfAgreement => 'End of agreement fee',
    AccountChargeKind.earlySettlement => 'Early settlement fee',
    AccountChargeKind.collection => 'Collection costs',
    AccountChargeKind.other => 'Charge',
  };
}
