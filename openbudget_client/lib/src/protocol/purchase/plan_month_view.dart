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

/// One month of the what-if, with and without the purchase.
abstract class PlanMonthView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  PlanMonthView._({
    required this.month,
    required this.baselineCashMinor,
    required this.scenarioCashMinor,
    required this.baselineNetWorthMinor,
    required this.scenarioNetWorthMinor,
    required this.assetMinor,
    required this.liabilityMinor,
  });

  factory PlanMonthView({
    required int month,
    required int baselineCashMinor,
    required int scenarioCashMinor,
    required int baselineNetWorthMinor,
    required int scenarioNetWorthMinor,
    required int assetMinor,
    required int liabilityMinor,
  }) = _PlanMonthViewImpl;

  factory PlanMonthView.fromJson(Map<String, dynamic> jsonSerialization) {
    return PlanMonthView(
      month: jsonSerialization['month'] as int,
      baselineCashMinor: jsonSerialization['baselineCashMinor'] as int,
      scenarioCashMinor: jsonSerialization['scenarioCashMinor'] as int,
      baselineNetWorthMinor: jsonSerialization['baselineNetWorthMinor'] as int,
      scenarioNetWorthMinor: jsonSerialization['scenarioNetWorthMinor'] as int,
      assetMinor: jsonSerialization['assetMinor'] as int,
      liabilityMinor: jsonSerialization['liabilityMinor'] as int,
    );
  }

  int month;

  int baselineCashMinor;

  int scenarioCashMinor;

  int baselineNetWorthMinor;

  int scenarioNetWorthMinor;

  int assetMinor;

  int liabilityMinor;

  /// Returns a shallow copy of this [PlanMonthView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  PlanMonthView copyWith({
    int? month,
    int? baselineCashMinor,
    int? scenarioCashMinor,
    int? baselineNetWorthMinor,
    int? scenarioNetWorthMinor,
    int? assetMinor,
    int? liabilityMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'PlanMonthView',
      'month': month,
      'baselineCashMinor': baselineCashMinor,
      'scenarioCashMinor': scenarioCashMinor,
      'baselineNetWorthMinor': baselineNetWorthMinor,
      'scenarioNetWorthMinor': scenarioNetWorthMinor,
      'assetMinor': assetMinor,
      'liabilityMinor': liabilityMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'PlanMonthView',
      'month': month,
      'baselineCashMinor': baselineCashMinor,
      'scenarioCashMinor': scenarioCashMinor,
      'baselineNetWorthMinor': baselineNetWorthMinor,
      'scenarioNetWorthMinor': scenarioNetWorthMinor,
      'assetMinor': assetMinor,
      'liabilityMinor': liabilityMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _PlanMonthViewImpl extends PlanMonthView {
  _PlanMonthViewImpl({
    required int month,
    required int baselineCashMinor,
    required int scenarioCashMinor,
    required int baselineNetWorthMinor,
    required int scenarioNetWorthMinor,
    required int assetMinor,
    required int liabilityMinor,
  }) : super._(
         month: month,
         baselineCashMinor: baselineCashMinor,
         scenarioCashMinor: scenarioCashMinor,
         baselineNetWorthMinor: baselineNetWorthMinor,
         scenarioNetWorthMinor: scenarioNetWorthMinor,
         assetMinor: assetMinor,
         liabilityMinor: liabilityMinor,
       );

  /// Returns a shallow copy of this [PlanMonthView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  PlanMonthView copyWith({
    int? month,
    int? baselineCashMinor,
    int? scenarioCashMinor,
    int? baselineNetWorthMinor,
    int? scenarioNetWorthMinor,
    int? assetMinor,
    int? liabilityMinor,
  }) {
    return PlanMonthView(
      month: month ?? this.month,
      baselineCashMinor: baselineCashMinor ?? this.baselineCashMinor,
      scenarioCashMinor: scenarioCashMinor ?? this.scenarioCashMinor,
      baselineNetWorthMinor:
          baselineNetWorthMinor ?? this.baselineNetWorthMinor,
      scenarioNetWorthMinor:
          scenarioNetWorthMinor ?? this.scenarioNetWorthMinor,
      assetMinor: assetMinor ?? this.assetMinor,
      liabilityMinor: liabilityMinor ?? this.liabilityMinor,
    );
  }
}
