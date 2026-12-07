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

/// What a notice deadline asks for. Actions due on the same day sort in
/// this order, so a challenge is listed before paying, which ends it.
enum NoticeAction implements _iss.SerializableModel {
  /// Pay the reduced (discounted) amount.
  payReduced,

  /// Challenge or appeal to the issuer, or make representations.
  challenge,

  /// Appeal to an independent tribunal or appeals service.
  appeal,

  /// Return a Section 172 notice naming the driver.
  nameDriver,

  /// Reply or respond in another way the notice sets out.
  respond,

  /// Complain to the business.
  complain,

  /// Take a complaint to an ombudsman.
  ombudsman,

  /// Pay the amount due.
  pay;

  static NoticeAction fromJson(String name) {
    switch (name) {
      case 'payReduced':
        return NoticeAction.payReduced;
      case 'challenge':
        return NoticeAction.challenge;
      case 'appeal':
        return NoticeAction.appeal;
      case 'nameDriver':
        return NoticeAction.nameDriver;
      case 'respond':
        return NoticeAction.respond;
      case 'complain':
        return NoticeAction.complain;
      case 'ombudsman':
        return NoticeAction.ombudsman;
      case 'pay':
        return NoticeAction.pay;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "NoticeAction"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
