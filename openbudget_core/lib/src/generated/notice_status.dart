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

/// Where a tracked notice stands. Only an open or challenged notice has
/// deadlines worth a reminder.
enum NoticeStatus implements _iss.SerializableModel {
  /// Nothing done yet.
  open,

  /// A challenge, representation, appeal or complaint is waiting.
  challenged,

  /// Paid; `paidMinor` holds the amount.
  paid,

  /// Cancelled or won on challenge, appeal or complaint.
  cancelled,

  /// Closed for another reason, such as being passed to someone else.
  closed;

  static NoticeStatus fromJson(String name) {
    switch (name) {
      case 'open':
        return NoticeStatus.open;
      case 'challenged':
        return NoticeStatus.challenged;
      case 'paid':
        return NoticeStatus.paid;
      case 'cancelled':
        return NoticeStatus.cancelled;
      case 'closed':
        return NoticeStatus.closed;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "NoticeStatus"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
