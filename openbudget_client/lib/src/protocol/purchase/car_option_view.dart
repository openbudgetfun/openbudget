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
import 'package:openbudget_client/src/protocol/protocol.dart' as _irkl4crj;
import 'package:serverpod_client/serverpod_client.dart' as _isc;

import '../purchase/car_finance_type.dart' as _i44htc5w;

/// One car finance option, costed over the time the car is kept.
abstract class CarOptionView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  CarOptionView._({
    required this.label,
    required this.type,
    required this.owns,
    required this.monthlyPaymentMinor,
    required this.upfrontMinor,
    required this.paymentsMinor,
    required this.finalPaymentMinor,
    required this.interestMinor,
    required this.runningMinor,
    required this.valueAtEndMinor,
    required this.balanceAtEndMinor,
    required this.netCostMinor,
    required this.netMonthlyCostMinor,
    this.extraOverAlternativeMinor,
    required this.valueByYear,
  });

  factory CarOptionView({
    required String label,
    required _i44htc5w.CarFinanceType type,
    required bool owns,
    required int monthlyPaymentMinor,
    required int upfrontMinor,
    required int paymentsMinor,
    required int finalPaymentMinor,
    required int interestMinor,
    required int runningMinor,
    required int valueAtEndMinor,
    required int balanceAtEndMinor,
    required int netCostMinor,
    required int netMonthlyCostMinor,
    int? extraOverAlternativeMinor,
    required List<int> valueByYear,
  }) = _CarOptionViewImpl;

  factory CarOptionView.fromJson(Map<String, dynamic> jsonSerialization) {
    return CarOptionView(
      label: jsonSerialization['label'] as String,
      type: _i44htc5w.CarFinanceType.fromJson(
        (jsonSerialization['type'] as String),
      ),
      owns: _isc.BoolJsonExtension.fromJson(jsonSerialization['owns']),
      monthlyPaymentMinor: jsonSerialization['monthlyPaymentMinor'] as int,
      upfrontMinor: jsonSerialization['upfrontMinor'] as int,
      paymentsMinor: jsonSerialization['paymentsMinor'] as int,
      finalPaymentMinor: jsonSerialization['finalPaymentMinor'] as int,
      interestMinor: jsonSerialization['interestMinor'] as int,
      runningMinor: jsonSerialization['runningMinor'] as int,
      valueAtEndMinor: jsonSerialization['valueAtEndMinor'] as int,
      balanceAtEndMinor: jsonSerialization['balanceAtEndMinor'] as int,
      netCostMinor: jsonSerialization['netCostMinor'] as int,
      netMonthlyCostMinor: jsonSerialization['netMonthlyCostMinor'] as int,
      extraOverAlternativeMinor:
          jsonSerialization['extraOverAlternativeMinor'] as int?,
      valueByYear: _irkl4crj.Protocol().deserialize<List<int>>(
        jsonSerialization['valueByYear'],
      ),
    );
  }

  String label;

  _i44htc5w.CarFinanceType type;

  bool owns;

  int monthlyPaymentMinor;

  int upfrontMinor;

  int paymentsMinor;

  int finalPaymentMinor;

  int interestMinor;

  int runningMinor;

  int valueAtEndMinor;

  int balanceAtEndMinor;

  int netCostMinor;

  int netMonthlyCostMinor;

  /// Net monthly cost above the no-car alternative, when given.
  int? extraOverAlternativeMinor;

  /// The car's value at the end of each year, from year 0.
  List<int> valueByYear;

  /// Returns a shallow copy of this [CarOptionView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  CarOptionView copyWith({
    String? label,
    _i44htc5w.CarFinanceType? type,
    bool? owns,
    int? monthlyPaymentMinor,
    int? upfrontMinor,
    int? paymentsMinor,
    int? finalPaymentMinor,
    int? interestMinor,
    int? runningMinor,
    int? valueAtEndMinor,
    int? balanceAtEndMinor,
    int? netCostMinor,
    int? netMonthlyCostMinor,
    int? extraOverAlternativeMinor,
    List<int>? valueByYear,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'CarOptionView',
      'label': label,
      'type': type.toJson(),
      'owns': owns,
      'monthlyPaymentMinor': monthlyPaymentMinor,
      'upfrontMinor': upfrontMinor,
      'paymentsMinor': paymentsMinor,
      'finalPaymentMinor': finalPaymentMinor,
      'interestMinor': interestMinor,
      'runningMinor': runningMinor,
      'valueAtEndMinor': valueAtEndMinor,
      'balanceAtEndMinor': balanceAtEndMinor,
      'netCostMinor': netCostMinor,
      'netMonthlyCostMinor': netMonthlyCostMinor,
      if (extraOverAlternativeMinor != null)
        'extraOverAlternativeMinor': extraOverAlternativeMinor,
      'valueByYear': valueByYear.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'CarOptionView',
      'label': label,
      'type': type.toJson(),
      'owns': owns,
      'monthlyPaymentMinor': monthlyPaymentMinor,
      'upfrontMinor': upfrontMinor,
      'paymentsMinor': paymentsMinor,
      'finalPaymentMinor': finalPaymentMinor,
      'interestMinor': interestMinor,
      'runningMinor': runningMinor,
      'valueAtEndMinor': valueAtEndMinor,
      'balanceAtEndMinor': balanceAtEndMinor,
      'netCostMinor': netCostMinor,
      'netMonthlyCostMinor': netMonthlyCostMinor,
      if (extraOverAlternativeMinor != null)
        'extraOverAlternativeMinor': extraOverAlternativeMinor,
      'valueByYear': valueByYear.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _CarOptionViewImpl extends CarOptionView {
  _CarOptionViewImpl({
    required String label,
    required _i44htc5w.CarFinanceType type,
    required bool owns,
    required int monthlyPaymentMinor,
    required int upfrontMinor,
    required int paymentsMinor,
    required int finalPaymentMinor,
    required int interestMinor,
    required int runningMinor,
    required int valueAtEndMinor,
    required int balanceAtEndMinor,
    required int netCostMinor,
    required int netMonthlyCostMinor,
    int? extraOverAlternativeMinor,
    required List<int> valueByYear,
  }) : super._(
         label: label,
         type: type,
         owns: owns,
         monthlyPaymentMinor: monthlyPaymentMinor,
         upfrontMinor: upfrontMinor,
         paymentsMinor: paymentsMinor,
         finalPaymentMinor: finalPaymentMinor,
         interestMinor: interestMinor,
         runningMinor: runningMinor,
         valueAtEndMinor: valueAtEndMinor,
         balanceAtEndMinor: balanceAtEndMinor,
         netCostMinor: netCostMinor,
         netMonthlyCostMinor: netMonthlyCostMinor,
         extraOverAlternativeMinor: extraOverAlternativeMinor,
         valueByYear: valueByYear,
       );

  /// Returns a shallow copy of this [CarOptionView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  CarOptionView copyWith({
    String? label,
    _i44htc5w.CarFinanceType? type,
    bool? owns,
    int? monthlyPaymentMinor,
    int? upfrontMinor,
    int? paymentsMinor,
    int? finalPaymentMinor,
    int? interestMinor,
    int? runningMinor,
    int? valueAtEndMinor,
    int? balanceAtEndMinor,
    int? netCostMinor,
    int? netMonthlyCostMinor,
    Object? extraOverAlternativeMinor = _Undefined,
    List<int>? valueByYear,
  }) {
    return CarOptionView(
      label: label ?? this.label,
      type: type ?? this.type,
      owns: owns ?? this.owns,
      monthlyPaymentMinor: monthlyPaymentMinor ?? this.monthlyPaymentMinor,
      upfrontMinor: upfrontMinor ?? this.upfrontMinor,
      paymentsMinor: paymentsMinor ?? this.paymentsMinor,
      finalPaymentMinor: finalPaymentMinor ?? this.finalPaymentMinor,
      interestMinor: interestMinor ?? this.interestMinor,
      runningMinor: runningMinor ?? this.runningMinor,
      valueAtEndMinor: valueAtEndMinor ?? this.valueAtEndMinor,
      balanceAtEndMinor: balanceAtEndMinor ?? this.balanceAtEndMinor,
      netCostMinor: netCostMinor ?? this.netCostMinor,
      netMonthlyCostMinor: netMonthlyCostMinor ?? this.netMonthlyCostMinor,
      extraOverAlternativeMinor: extraOverAlternativeMinor is int?
          ? extraOverAlternativeMinor
          : this.extraOverAlternativeMinor,
      valueByYear: valueByYear ?? this.valueByYear.map((e0) => e0).toList(),
    );
  }
}
