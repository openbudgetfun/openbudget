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

import '../purchase/car_finance_type.dart' as _i44htc5w;

/// One way of paying for a car, as the quote states it.
abstract class CarOptionInput
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  CarOptionInput._({
    required this.label,
    required this.type,
    required this.priceMinor,
    this.depositMinor,
    this.aprBps,
    this.termMonths,
    this.finalPaymentMinor,
    this.monthlyRentalMinor,
    this.feesMinor,
    this.handBack,
  });

  factory CarOptionInput({
    required String label,
    required _i44htc5w.CarFinanceType type,
    required int priceMinor,
    int? depositMinor,
    int? aprBps,
    int? termMonths,
    int? finalPaymentMinor,
    int? monthlyRentalMinor,
    int? feesMinor,
    bool? handBack,
  }) = _CarOptionInputImpl;

  factory CarOptionInput.fromJson(Map<String, dynamic> jsonSerialization) {
    return CarOptionInput(
      label: jsonSerialization['label'] as String,
      type: _i44htc5w.CarFinanceType.fromJson(
        (jsonSerialization['type'] as String),
      ),
      priceMinor: jsonSerialization['priceMinor'] as int,
      depositMinor: jsonSerialization['depositMinor'] as int?,
      aprBps: jsonSerialization['aprBps'] as int?,
      termMonths: jsonSerialization['termMonths'] as int?,
      finalPaymentMinor: jsonSerialization['finalPaymentMinor'] as int?,
      monthlyRentalMinor: jsonSerialization['monthlyRentalMinor'] as int?,
      feesMinor: jsonSerialization['feesMinor'] as int?,
      handBack: jsonSerialization['handBack'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['handBack']),
    );
  }

  String label;

  _i44htc5w.CarFinanceType type;

  int priceMinor;

  int? depositMinor;

  int? aprBps;

  int? termMonths;

  /// A PCP's optional final payment.
  int? finalPaymentMinor;

  /// A lease's monthly rental.
  int? monthlyRentalMinor;

  int? feesMinor;

  /// For a PCP: hand the car back instead of paying the final payment.
  bool? handBack;

  /// Returns a shallow copy of this [CarOptionInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  CarOptionInput copyWith({
    String? label,
    _i44htc5w.CarFinanceType? type,
    int? priceMinor,
    int? depositMinor,
    int? aprBps,
    int? termMonths,
    int? finalPaymentMinor,
    int? monthlyRentalMinor,
    int? feesMinor,
    bool? handBack,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'CarOptionInput',
      'label': label,
      'type': type.toJson(),
      'priceMinor': priceMinor,
      if (depositMinor != null) 'depositMinor': depositMinor,
      if (aprBps != null) 'aprBps': aprBps,
      if (termMonths != null) 'termMonths': termMonths,
      if (finalPaymentMinor != null) 'finalPaymentMinor': finalPaymentMinor,
      if (monthlyRentalMinor != null) 'monthlyRentalMinor': monthlyRentalMinor,
      if (feesMinor != null) 'feesMinor': feesMinor,
      if (handBack != null) 'handBack': handBack,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'CarOptionInput',
      'label': label,
      'type': type.toJson(),
      'priceMinor': priceMinor,
      if (depositMinor != null) 'depositMinor': depositMinor,
      if (aprBps != null) 'aprBps': aprBps,
      if (termMonths != null) 'termMonths': termMonths,
      if (finalPaymentMinor != null) 'finalPaymentMinor': finalPaymentMinor,
      if (monthlyRentalMinor != null) 'monthlyRentalMinor': monthlyRentalMinor,
      if (feesMinor != null) 'feesMinor': feesMinor,
      if (handBack != null) 'handBack': handBack,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _CarOptionInputImpl extends CarOptionInput {
  _CarOptionInputImpl({
    required String label,
    required _i44htc5w.CarFinanceType type,
    required int priceMinor,
    int? depositMinor,
    int? aprBps,
    int? termMonths,
    int? finalPaymentMinor,
    int? monthlyRentalMinor,
    int? feesMinor,
    bool? handBack,
  }) : super._(
         label: label,
         type: type,
         priceMinor: priceMinor,
         depositMinor: depositMinor,
         aprBps: aprBps,
         termMonths: termMonths,
         finalPaymentMinor: finalPaymentMinor,
         monthlyRentalMinor: monthlyRentalMinor,
         feesMinor: feesMinor,
         handBack: handBack,
       );

  /// Returns a shallow copy of this [CarOptionInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  CarOptionInput copyWith({
    String? label,
    _i44htc5w.CarFinanceType? type,
    int? priceMinor,
    Object? depositMinor = _Undefined,
    Object? aprBps = _Undefined,
    Object? termMonths = _Undefined,
    Object? finalPaymentMinor = _Undefined,
    Object? monthlyRentalMinor = _Undefined,
    Object? feesMinor = _Undefined,
    Object? handBack = _Undefined,
  }) {
    return CarOptionInput(
      label: label ?? this.label,
      type: type ?? this.type,
      priceMinor: priceMinor ?? this.priceMinor,
      depositMinor: depositMinor is int? ? depositMinor : this.depositMinor,
      aprBps: aprBps is int? ? aprBps : this.aprBps,
      termMonths: termMonths is int? ? termMonths : this.termMonths,
      finalPaymentMinor: finalPaymentMinor is int?
          ? finalPaymentMinor
          : this.finalPaymentMinor,
      monthlyRentalMinor: monthlyRentalMinor is int?
          ? monthlyRentalMinor
          : this.monthlyRentalMinor,
      feesMinor: feesMinor is int? ? feesMinor : this.feesMinor,
      handBack: handBack is bool? ? handBack : this.handBack,
    );
  }
}
