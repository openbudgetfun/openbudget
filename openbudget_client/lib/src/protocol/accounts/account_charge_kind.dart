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

/// Why a fee or charge was added to an account. The names match the Rust
/// app's `openbudget_debt::Charge`.
enum AccountChargeKind implements _isc.SerializableModel {
  interest,
  latePayment,
  missedPayment,

  /// A payment that bounced or was returned unpaid.
  returnedPayment,
  overLimit,
  cashAdvance,
  foreignTransaction,
  balanceTransfer,
  annualFee,

  /// Arranging or administering the agreement.
  arrangement,

  /// Damage found when a vehicle or item went back.
  damage,
  excessMileage,

  /// Documentation, collection or option-to-purchase fees at the end.
  endOfAgreement,
  earlySettlement,

  /// Debt collection or recovery costs.
  collection,
  other;

  static AccountChargeKind fromJson(String name) {
    switch (name) {
      case 'interest':
        return AccountChargeKind.interest;
      case 'latePayment':
        return AccountChargeKind.latePayment;
      case 'missedPayment':
        return AccountChargeKind.missedPayment;
      case 'returnedPayment':
        return AccountChargeKind.returnedPayment;
      case 'overLimit':
        return AccountChargeKind.overLimit;
      case 'cashAdvance':
        return AccountChargeKind.cashAdvance;
      case 'foreignTransaction':
        return AccountChargeKind.foreignTransaction;
      case 'balanceTransfer':
        return AccountChargeKind.balanceTransfer;
      case 'annualFee':
        return AccountChargeKind.annualFee;
      case 'arrangement':
        return AccountChargeKind.arrangement;
      case 'damage':
        return AccountChargeKind.damage;
      case 'excessMileage':
        return AccountChargeKind.excessMileage;
      case 'endOfAgreement':
        return AccountChargeKind.endOfAgreement;
      case 'earlySettlement':
        return AccountChargeKind.earlySettlement;
      case 'collection':
        return AccountChargeKind.collection;
      case 'other':
        return AccountChargeKind.other;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "AccountChargeKind"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
