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

import '../purchase/car_option_input.dart' as _ii2mm4cr;
import '../purchase/purchase_reason_input.dart' as _iaindpac;

/// A car to plan, with each way of paying for it compared.
abstract class CarPlanRequest
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  CarPlanRequest._({
    required this.options,
    required this.used,
    required this.horizonMonths,
    this.insuranceMinor,
    this.fuelMinor,
    this.roadTaxMinor,
    this.servicingMinor,
    this.parkingMinor,
    this.reasons,
    this.alternativeMonthlyCostMinor,
    this.replacesEnvelopes,
    this.whatIfOption,
    this.cashMinor,
    this.monthlyTakeHomeMinor,
    this.months,
    this.essentialEnvelopeIds,
    this.flexibleEnvelopeIds,
  });

  factory CarPlanRequest({
    required List<_ii2mm4cr.CarOptionInput> options,
    required bool used,
    required int horizonMonths,
    int? insuranceMinor,
    int? fuelMinor,
    int? roadTaxMinor,
    int? servicingMinor,
    int? parkingMinor,
    List<_iaindpac.PurchaseReasonInput>? reasons,
    int? alternativeMonthlyCostMinor,
    List<String>? replacesEnvelopes,
    int? whatIfOption,
    int? cashMinor,
    int? monthlyTakeHomeMinor,
    int? months,
    List<_isc.UuidValue>? essentialEnvelopeIds,
    List<_isc.UuidValue>? flexibleEnvelopeIds,
  }) = _CarPlanRequestImpl;

  factory CarPlanRequest.fromJson(Map<String, dynamic> jsonSerialization) {
    return CarPlanRequest(
      options: _irkl4crj.Protocol().deserialize<List<_ii2mm4cr.CarOptionInput>>(
        jsonSerialization['options'],
      ),
      used: _isc.BoolJsonExtension.fromJson(jsonSerialization['used']),
      horizonMonths: jsonSerialization['horizonMonths'] as int,
      insuranceMinor: jsonSerialization['insuranceMinor'] as int?,
      fuelMinor: jsonSerialization['fuelMinor'] as int?,
      roadTaxMinor: jsonSerialization['roadTaxMinor'] as int?,
      servicingMinor: jsonSerialization['servicingMinor'] as int?,
      parkingMinor: jsonSerialization['parkingMinor'] as int?,
      reasons: jsonSerialization['reasons'] == null
          ? null
          : _irkl4crj.Protocol()
                .deserialize<List<_iaindpac.PurchaseReasonInput>>(
                  jsonSerialization['reasons'],
                ),
      alternativeMonthlyCostMinor:
          jsonSerialization['alternativeMonthlyCostMinor'] as int?,
      replacesEnvelopes: jsonSerialization['replacesEnvelopes'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<List<String>>(
              jsonSerialization['replacesEnvelopes'],
            ),
      whatIfOption: jsonSerialization['whatIfOption'] as int?,
      cashMinor: jsonSerialization['cashMinor'] as int?,
      monthlyTakeHomeMinor: jsonSerialization['monthlyTakeHomeMinor'] as int?,
      months: jsonSerialization['months'] as int?,
      essentialEnvelopeIds: jsonSerialization['essentialEnvelopeIds'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<List<_isc.UuidValue>>(
              jsonSerialization['essentialEnvelopeIds'],
            ),
      flexibleEnvelopeIds: jsonSerialization['flexibleEnvelopeIds'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<List<_isc.UuidValue>>(
              jsonSerialization['flexibleEnvelopeIds'],
            ),
    );
  }

  List<_ii2mm4cr.CarOptionInput> options;

  /// True for a used car, which skips the first-year drop in value.
  bool used;

  /// How long to keep the car, in months.
  int horizonMonths;

  int? insuranceMinor;

  int? fuelMinor;

  int? roadTaxMinor;

  int? servicingMinor;

  int? parkingMinor;

  List<_iaindpac.PurchaseReasonInput>? reasons;

  /// What the same needs cost a month without a car.
  int? alternativeMonthlyCostMinor;

  /// Envelope names this car would end, such as "Taxis".
  List<String>? replacesEnvelopes;

  /// Which option the what-if follows, by index. Null is the first.
  int? whatIfOption;

  int? cashMinor;

  int? monthlyTakeHomeMinor;

  int? months;

  List<_isc.UuidValue>? essentialEnvelopeIds;

  List<_isc.UuidValue>? flexibleEnvelopeIds;

  /// Returns a shallow copy of this [CarPlanRequest]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  CarPlanRequest copyWith({
    List<_ii2mm4cr.CarOptionInput>? options,
    bool? used,
    int? horizonMonths,
    int? insuranceMinor,
    int? fuelMinor,
    int? roadTaxMinor,
    int? servicingMinor,
    int? parkingMinor,
    List<_iaindpac.PurchaseReasonInput>? reasons =
        const _isc.$UndefinedList<_iaindpac.PurchaseReasonInput>(),
    int? alternativeMonthlyCostMinor,
    List<String>? replacesEnvelopes = const _isc.$UndefinedList<String>(),
    int? whatIfOption,
    int? cashMinor,
    int? monthlyTakeHomeMinor,
    int? months,
    List<_isc.UuidValue>? essentialEnvelopeIds =
        const _isc.$UndefinedList<_isc.UuidValue>(),
    List<_isc.UuidValue>? flexibleEnvelopeIds =
        const _isc.$UndefinedList<_isc.UuidValue>(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'CarPlanRequest',
      'options': options.toJson(valueToJson: (v) => v.toJson()),
      'used': used,
      'horizonMonths': horizonMonths,
      if (insuranceMinor != null) 'insuranceMinor': insuranceMinor,
      if (fuelMinor != null) 'fuelMinor': fuelMinor,
      if (roadTaxMinor != null) 'roadTaxMinor': roadTaxMinor,
      if (servicingMinor != null) 'servicingMinor': servicingMinor,
      if (parkingMinor != null) 'parkingMinor': parkingMinor,
      if (reasons != null)
        'reasons': reasons?.toJson(valueToJson: (v) => v.toJson()),
      if (alternativeMonthlyCostMinor != null)
        'alternativeMonthlyCostMinor': alternativeMonthlyCostMinor,
      if (replacesEnvelopes != null)
        'replacesEnvelopes': replacesEnvelopes?.toJson(),
      if (whatIfOption != null) 'whatIfOption': whatIfOption,
      if (cashMinor != null) 'cashMinor': cashMinor,
      if (monthlyTakeHomeMinor != null)
        'monthlyTakeHomeMinor': monthlyTakeHomeMinor,
      if (months != null) 'months': months,
      if (essentialEnvelopeIds != null)
        'essentialEnvelopeIds': essentialEnvelopeIds?.toJson(
          valueToJson: (v) => v.toJson(),
        ),
      if (flexibleEnvelopeIds != null)
        'flexibleEnvelopeIds': flexibleEnvelopeIds?.toJson(
          valueToJson: (v) => v.toJson(),
        ),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'CarPlanRequest',
      'options': options.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'used': used,
      'horizonMonths': horizonMonths,
      if (insuranceMinor != null) 'insuranceMinor': insuranceMinor,
      if (fuelMinor != null) 'fuelMinor': fuelMinor,
      if (roadTaxMinor != null) 'roadTaxMinor': roadTaxMinor,
      if (servicingMinor != null) 'servicingMinor': servicingMinor,
      if (parkingMinor != null) 'parkingMinor': parkingMinor,
      if (reasons != null)
        'reasons': reasons?.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      if (alternativeMonthlyCostMinor != null)
        'alternativeMonthlyCostMinor': alternativeMonthlyCostMinor,
      if (replacesEnvelopes != null)
        'replacesEnvelopes': replacesEnvelopes?.toJson(),
      if (whatIfOption != null) 'whatIfOption': whatIfOption,
      if (cashMinor != null) 'cashMinor': cashMinor,
      if (monthlyTakeHomeMinor != null)
        'monthlyTakeHomeMinor': monthlyTakeHomeMinor,
      if (months != null) 'months': months,
      if (essentialEnvelopeIds != null)
        'essentialEnvelopeIds': essentialEnvelopeIds?.toJson(
          valueToJson: (v) => v.toJson(),
        ),
      if (flexibleEnvelopeIds != null)
        'flexibleEnvelopeIds': flexibleEnvelopeIds?.toJson(
          valueToJson: (v) => v.toJson(),
        ),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _CarPlanRequestImpl extends CarPlanRequest {
  _CarPlanRequestImpl({
    required List<_ii2mm4cr.CarOptionInput> options,
    required bool used,
    required int horizonMonths,
    int? insuranceMinor,
    int? fuelMinor,
    int? roadTaxMinor,
    int? servicingMinor,
    int? parkingMinor,
    List<_iaindpac.PurchaseReasonInput>? reasons,
    int? alternativeMonthlyCostMinor,
    List<String>? replacesEnvelopes,
    int? whatIfOption,
    int? cashMinor,
    int? monthlyTakeHomeMinor,
    int? months,
    List<_isc.UuidValue>? essentialEnvelopeIds,
    List<_isc.UuidValue>? flexibleEnvelopeIds,
  }) : super._(
         options: options,
         used: used,
         horizonMonths: horizonMonths,
         insuranceMinor: insuranceMinor,
         fuelMinor: fuelMinor,
         roadTaxMinor: roadTaxMinor,
         servicingMinor: servicingMinor,
         parkingMinor: parkingMinor,
         reasons: reasons,
         alternativeMonthlyCostMinor: alternativeMonthlyCostMinor,
         replacesEnvelopes: replacesEnvelopes,
         whatIfOption: whatIfOption,
         cashMinor: cashMinor,
         monthlyTakeHomeMinor: monthlyTakeHomeMinor,
         months: months,
         essentialEnvelopeIds: essentialEnvelopeIds,
         flexibleEnvelopeIds: flexibleEnvelopeIds,
       );

  /// Returns a shallow copy of this [CarPlanRequest]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  CarPlanRequest copyWith({
    List<_ii2mm4cr.CarOptionInput>? options,
    bool? used,
    int? horizonMonths,
    Object? insuranceMinor = _Undefined,
    Object? fuelMinor = _Undefined,
    Object? roadTaxMinor = _Undefined,
    Object? servicingMinor = _Undefined,
    Object? parkingMinor = _Undefined,
    List<_iaindpac.PurchaseReasonInput>? reasons =
        const _isc.$UndefinedList<_iaindpac.PurchaseReasonInput>(),
    Object? alternativeMonthlyCostMinor = _Undefined,
    List<String>? replacesEnvelopes = const _isc.$UndefinedList<String>(),
    Object? whatIfOption = _Undefined,
    Object? cashMinor = _Undefined,
    Object? monthlyTakeHomeMinor = _Undefined,
    Object? months = _Undefined,
    List<_isc.UuidValue>? essentialEnvelopeIds =
        const _isc.$UndefinedList<_isc.UuidValue>(),
    List<_isc.UuidValue>? flexibleEnvelopeIds =
        const _isc.$UndefinedList<_isc.UuidValue>(),
  }) {
    return CarPlanRequest(
      options: options ?? this.options.map((e0) => e0.copyWith()).toList(),
      used: used ?? this.used,
      horizonMonths: horizonMonths ?? this.horizonMonths,
      insuranceMinor: insuranceMinor is int?
          ? insuranceMinor
          : this.insuranceMinor,
      fuelMinor: fuelMinor is int? ? fuelMinor : this.fuelMinor,
      roadTaxMinor: roadTaxMinor is int? ? roadTaxMinor : this.roadTaxMinor,
      servicingMinor: servicingMinor is int?
          ? servicingMinor
          : this.servicingMinor,
      parkingMinor: parkingMinor is int? ? parkingMinor : this.parkingMinor,
      reasons: reasons is _isc.UndefinedSentinel
          ? this.reasons?.map((e0) => e0.copyWith()).toList()
          : reasons,
      alternativeMonthlyCostMinor: alternativeMonthlyCostMinor is int?
          ? alternativeMonthlyCostMinor
          : this.alternativeMonthlyCostMinor,
      replacesEnvelopes: replacesEnvelopes is _isc.UndefinedSentinel
          ? this.replacesEnvelopes?.map((e0) => e0).toList()
          : replacesEnvelopes,
      whatIfOption: whatIfOption is int? ? whatIfOption : this.whatIfOption,
      cashMinor: cashMinor is int? ? cashMinor : this.cashMinor,
      monthlyTakeHomeMinor: monthlyTakeHomeMinor is int?
          ? monthlyTakeHomeMinor
          : this.monthlyTakeHomeMinor,
      months: months is int? ? months : this.months,
      essentialEnvelopeIds: essentialEnvelopeIds is _isc.UndefinedSentinel
          ? this.essentialEnvelopeIds?.map((e0) => e0).toList()
          : essentialEnvelopeIds,
      flexibleEnvelopeIds: flexibleEnvelopeIds is _isc.UndefinedSentinel
          ? this.flexibleEnvelopeIds?.map((e0) => e0).toList()
          : flexibleEnvelopeIds,
    );
  }
}
