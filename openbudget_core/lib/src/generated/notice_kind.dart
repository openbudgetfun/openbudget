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
import 'package:serverpod_serialization/serverpod_serialization.dart' as _iss;

/// What a fine, penalty or fee notice is. Picks the default deadlines in
/// `defaultNoticeSchedule` and the reading of past payments in
/// `reviewFinesAndFees`, both in `openbudget_core`.
enum NoticeKind implements _iss.SerializableModel {
  /// A council penalty charge notice: parking, bus lane or moving traffic.
  councilPcn,

  /// A parking charge from a company on private land.
  privateParkingCharge,

  /// A Notice of Intended Prosecution with a Section 172 request.
  speedingNotice,

  /// A police fixed penalty notice.
  fixedPenalty,

  /// A fine set by a court.
  courtFine,

  /// A late, missed or returned payment fee from a lender or supplier.
  latePaymentFee,

  /// Overdraft interest or an overdraft charge.
  overdraftCharge,

  /// A refused, unpaid or returned payment fee from a bank.
  bankCharge,

  /// Anything else with a deadline and an amount.
  other;

  static NoticeKind fromJson(String name) {
    switch (name) {
      case 'councilPcn':
        return NoticeKind.councilPcn;
      case 'privateParkingCharge':
        return NoticeKind.privateParkingCharge;
      case 'speedingNotice':
        return NoticeKind.speedingNotice;
      case 'fixedPenalty':
        return NoticeKind.fixedPenalty;
      case 'courtFine':
        return NoticeKind.courtFine;
      case 'latePaymentFee':
        return NoticeKind.latePaymentFee;
      case 'overdraftCharge':
        return NoticeKind.overdraftCharge;
      case 'bankCharge':
        return NoticeKind.bankCharge;
      case 'other':
        return NoticeKind.other;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "NoticeKind"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
