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

import '../purchase/car_option_view.dart' as _ibzqc9m7;
import '../purchase/plan_source_view.dart' as _iv6h20lw;
import '../purchase/purchase_what_if_view.dart' as _ijk66c2x;
import '../purchase/weighed_reason_view.dart' as _ikzapuws;

/// Ways of paying for a car, compared, with the person's reasons.
abstract class CarPlanView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  CarPlanView._({
    required this.currencyCode,
    required this.horizonMonths,
    required this.options,
    required this.reasons,
    this.alternativeMonthlyCostMinor,
    required this.statedMonthlyValueMinor,
    required this.whatIfLabel,
    required this.whatIf,
    required this.assumptions,
    required this.sources,
    required this.signposts,
    required this.disclaimerKey,
  });

  factory CarPlanView({
    required String currencyCode,
    required int horizonMonths,
    required List<_ibzqc9m7.CarOptionView> options,
    required List<_ikzapuws.WeighedReasonView> reasons,
    int? alternativeMonthlyCostMinor,
    required int statedMonthlyValueMinor,
    required String whatIfLabel,
    required _ijk66c2x.PurchaseWhatIfView whatIf,
    required List<String> assumptions,
    required List<_iv6h20lw.PlanSourceView> sources,
    required List<_iv6h20lw.PlanSourceView> signposts,
    required String disclaimerKey,
  }) = _CarPlanViewImpl;

  factory CarPlanView.fromJson(Map<String, dynamic> jsonSerialization) {
    return CarPlanView(
      currencyCode: jsonSerialization['currencyCode'] as String,
      horizonMonths: jsonSerialization['horizonMonths'] as int,
      options: _irkl4crj.Protocol().deserialize<List<_ibzqc9m7.CarOptionView>>(
        jsonSerialization['options'],
      ),
      reasons: _irkl4crj.Protocol()
          .deserialize<List<_ikzapuws.WeighedReasonView>>(
            jsonSerialization['reasons'],
          ),
      alternativeMonthlyCostMinor:
          jsonSerialization['alternativeMonthlyCostMinor'] as int?,
      statedMonthlyValueMinor:
          jsonSerialization['statedMonthlyValueMinor'] as int,
      whatIfLabel: jsonSerialization['whatIfLabel'] as String,
      whatIf: _irkl4crj.Protocol().deserialize<_ijk66c2x.PurchaseWhatIfView>(
        jsonSerialization['whatIf'],
      ),
      assumptions: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['assumptions'],
      ),
      sources: _irkl4crj.Protocol().deserialize<List<_iv6h20lw.PlanSourceView>>(
        jsonSerialization['sources'],
      ),
      signposts: _irkl4crj.Protocol()
          .deserialize<List<_iv6h20lw.PlanSourceView>>(
            jsonSerialization['signposts'],
          ),
      disclaimerKey: jsonSerialization['disclaimerKey'] as String,
    );
  }

  String currencyCode;

  int horizonMonths;

  List<_ibzqc9m7.CarOptionView> options;

  List<_ikzapuws.WeighedReasonView> reasons;

  int? alternativeMonthlyCostMinor;

  int statedMonthlyValueMinor;

  String whatIfLabel;

  _ijk66c2x.PurchaseWhatIfView whatIf;

  List<String> assumptions;

  List<_iv6h20lw.PlanSourceView> sources;

  List<_iv6h20lw.PlanSourceView> signposts;

  String disclaimerKey;

  /// Returns a shallow copy of this [CarPlanView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  CarPlanView copyWith({
    String? currencyCode,
    int? horizonMonths,
    List<_ibzqc9m7.CarOptionView>? options,
    List<_ikzapuws.WeighedReasonView>? reasons,
    int? alternativeMonthlyCostMinor,
    int? statedMonthlyValueMinor,
    String? whatIfLabel,
    _ijk66c2x.PurchaseWhatIfView? whatIf,
    List<String>? assumptions,
    List<_iv6h20lw.PlanSourceView>? sources,
    List<_iv6h20lw.PlanSourceView>? signposts,
    String? disclaimerKey,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'CarPlanView',
      'currencyCode': currencyCode,
      'horizonMonths': horizonMonths,
      'options': options.toJson(valueToJson: (v) => v.toJson()),
      'reasons': reasons.toJson(valueToJson: (v) => v.toJson()),
      if (alternativeMonthlyCostMinor != null)
        'alternativeMonthlyCostMinor': alternativeMonthlyCostMinor,
      'statedMonthlyValueMinor': statedMonthlyValueMinor,
      'whatIfLabel': whatIfLabel,
      'whatIf': whatIf.toJson(),
      'assumptions': assumptions.toJson(),
      'sources': sources.toJson(valueToJson: (v) => v.toJson()),
      'signposts': signposts.toJson(valueToJson: (v) => v.toJson()),
      'disclaimerKey': disclaimerKey,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'CarPlanView',
      'currencyCode': currencyCode,
      'horizonMonths': horizonMonths,
      'options': options.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'reasons': reasons.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      if (alternativeMonthlyCostMinor != null)
        'alternativeMonthlyCostMinor': alternativeMonthlyCostMinor,
      'statedMonthlyValueMinor': statedMonthlyValueMinor,
      'whatIfLabel': whatIfLabel,
      'whatIf': whatIf.toJsonForProtocol(),
      'assumptions': assumptions.toJson(),
      'sources': sources.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'signposts': signposts.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'disclaimerKey': disclaimerKey,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _CarPlanViewImpl extends CarPlanView {
  _CarPlanViewImpl({
    required String currencyCode,
    required int horizonMonths,
    required List<_ibzqc9m7.CarOptionView> options,
    required List<_ikzapuws.WeighedReasonView> reasons,
    int? alternativeMonthlyCostMinor,
    required int statedMonthlyValueMinor,
    required String whatIfLabel,
    required _ijk66c2x.PurchaseWhatIfView whatIf,
    required List<String> assumptions,
    required List<_iv6h20lw.PlanSourceView> sources,
    required List<_iv6h20lw.PlanSourceView> signposts,
    required String disclaimerKey,
  }) : super._(
         currencyCode: currencyCode,
         horizonMonths: horizonMonths,
         options: options,
         reasons: reasons,
         alternativeMonthlyCostMinor: alternativeMonthlyCostMinor,
         statedMonthlyValueMinor: statedMonthlyValueMinor,
         whatIfLabel: whatIfLabel,
         whatIf: whatIf,
         assumptions: assumptions,
         sources: sources,
         signposts: signposts,
         disclaimerKey: disclaimerKey,
       );

  /// Returns a shallow copy of this [CarPlanView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  CarPlanView copyWith({
    String? currencyCode,
    int? horizonMonths,
    List<_ibzqc9m7.CarOptionView>? options,
    List<_ikzapuws.WeighedReasonView>? reasons,
    Object? alternativeMonthlyCostMinor = _Undefined,
    int? statedMonthlyValueMinor,
    String? whatIfLabel,
    _ijk66c2x.PurchaseWhatIfView? whatIf,
    List<String>? assumptions,
    List<_iv6h20lw.PlanSourceView>? sources,
    List<_iv6h20lw.PlanSourceView>? signposts,
    String? disclaimerKey,
  }) {
    return CarPlanView(
      currencyCode: currencyCode ?? this.currencyCode,
      horizonMonths: horizonMonths ?? this.horizonMonths,
      options: options ?? this.options.map((e0) => e0.copyWith()).toList(),
      reasons: reasons ?? this.reasons.map((e0) => e0.copyWith()).toList(),
      alternativeMonthlyCostMinor: alternativeMonthlyCostMinor is int?
          ? alternativeMonthlyCostMinor
          : this.alternativeMonthlyCostMinor,
      statedMonthlyValueMinor:
          statedMonthlyValueMinor ?? this.statedMonthlyValueMinor,
      whatIfLabel: whatIfLabel ?? this.whatIfLabel,
      whatIf: whatIf ?? this.whatIf.copyWith(),
      assumptions: assumptions ?? this.assumptions.map((e0) => e0).toList(),
      sources: sources ?? this.sources.map((e0) => e0.copyWith()).toList(),
      signposts:
          signposts ?? this.signposts.map((e0) => e0.copyWith()).toList(),
      disclaimerKey: disclaimerKey ?? this.disclaimerKey,
    );
  }
}
