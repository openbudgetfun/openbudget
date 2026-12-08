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

/// One line of the month's budget, today and imagined.
abstract class ImaginedBudgetLineView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ImaginedBudgetLineView._({
    required this.section,
    required this.label,
    required this.todayMinor,
    required this.imaginedMinor,
  });

  factory ImaginedBudgetLineView({
    required String section,
    required String label,
    required int todayMinor,
    required int imaginedMinor,
  }) = _ImaginedBudgetLineViewImpl;

  factory ImaginedBudgetLineView.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return ImaginedBudgetLineView(
      section: jsonSerialization['section'] as String,
      label: jsonSerialization['label'] as String,
      todayMinor: jsonSerialization['todayMinor'] as int,
      imaginedMinor: jsonSerialization['imaginedMinor'] as int,
    );
  }

  /// pay, deduction, otherIncome, takeHome, needs, wants, newCost, saving
  /// or leftOver.
  String section;

  String label;

  int todayMinor;

  int imaginedMinor;

  /// Returns a shallow copy of this [ImaginedBudgetLineView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ImaginedBudgetLineView copyWith({
    String? section,
    String? label,
    int? todayMinor,
    int? imaginedMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ImaginedBudgetLineView',
      'section': section,
      'label': label,
      'todayMinor': todayMinor,
      'imaginedMinor': imaginedMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ImaginedBudgetLineView',
      'section': section,
      'label': label,
      'todayMinor': todayMinor,
      'imaginedMinor': imaginedMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _ImaginedBudgetLineViewImpl extends ImaginedBudgetLineView {
  _ImaginedBudgetLineViewImpl({
    required String section,
    required String label,
    required int todayMinor,
    required int imaginedMinor,
  }) : super._(
         section: section,
         label: label,
         todayMinor: todayMinor,
         imaginedMinor: imaginedMinor,
       );

  /// Returns a shallow copy of this [ImaginedBudgetLineView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ImaginedBudgetLineView copyWith({
    String? section,
    String? label,
    int? todayMinor,
    int? imaginedMinor,
  }) {
    return ImaginedBudgetLineView(
      section: section ?? this.section,
      label: label ?? this.label,
      todayMinor: todayMinor ?? this.todayMinor,
      imaginedMinor: imaginedMinor ?? this.imaginedMinor,
    );
  }
}
