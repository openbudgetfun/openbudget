/* AUTOMATICALLY GENERATED CODE DO NOT MODIFY */
/*   To generate run: "serverpod generate"    */

// ignore_for_file: implementation_imports
// ignore_for_file: library_private_types_in_public_api
// ignore_for_file: non_constant_identifier_names
// ignore_for_file: public_member_api_docs
// ignore_for_file: type_literal_in_constant_pattern
// ignore_for_file: use_super_parameters
// ignore_for_file: invalid_use_of_internal_member

// ignore_for_file: no_leading_underscores_for_library_prefixes
import 'package:serverpod_client/serverpod_client.dart' as _isc;

/// What an account is to the person who holds it, beyond its accounting
/// class: a store card rather than any card, a PCP rather than any loan.
///
/// The product decides the terms asked for, the charges offered and the
/// screen the app shows. Each product belongs to exactly one AccountKind
/// (`AccountProductRules.kind`). The names match the Rust app's
/// `openbudget_debt::Product`.
enum AccountProduct implements _isc.SerializableModel {
  /// An everyday bank account, possibly with an arranged overdraft.
  current,
  savings,
  cash,
  creditCard,

  /// A card or account usable only with one retailer.
  storeCard,

  /// A card whose balance is due in full every month.
  chargeCard,

  /// Pay later or pay in instalments at checkout, as an account.
  buyNowPayLater,

  /// Revolving credit that is not a card, including a retailer's line.
  lineOfCredit,
  personalLoan,

  /// A loan for a vehicle the borrower owns from the start.
  autoLoan,

  /// Fixed instalments; the vehicle is owned after the last one.
  hirePurchase,

  /// Instalments, an optional final payment and a mileage allowance.
  personalContractPurchase,

  /// A lease or contract hire; the vehicle goes back at the end.
  vehicleLease,

  /// A fixed-sum credit agreement for goods from a retailer.
  retailFinance,
  studentLoan,
  mortgage,

  /// Money owed to family or friends.
  familyLoan,
  otherDebt;

  static AccountProduct fromJson(String name) {
    switch (name) {
      case 'current':
        return AccountProduct.current;
      case 'savings':
        return AccountProduct.savings;
      case 'cash':
        return AccountProduct.cash;
      case 'creditCard':
        return AccountProduct.creditCard;
      case 'storeCard':
        return AccountProduct.storeCard;
      case 'chargeCard':
        return AccountProduct.chargeCard;
      case 'buyNowPayLater':
        return AccountProduct.buyNowPayLater;
      case 'lineOfCredit':
        return AccountProduct.lineOfCredit;
      case 'personalLoan':
        return AccountProduct.personalLoan;
      case 'autoLoan':
        return AccountProduct.autoLoan;
      case 'hirePurchase':
        return AccountProduct.hirePurchase;
      case 'personalContractPurchase':
        return AccountProduct.personalContractPurchase;
      case 'vehicleLease':
        return AccountProduct.vehicleLease;
      case 'retailFinance':
        return AccountProduct.retailFinance;
      case 'studentLoan':
        return AccountProduct.studentLoan;
      case 'mortgage':
        return AccountProduct.mortgage;
      case 'familyLoan':
        return AccountProduct.familyLoan;
      case 'otherDebt':
        return AccountProduct.otherDebt;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "AccountProduct"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
