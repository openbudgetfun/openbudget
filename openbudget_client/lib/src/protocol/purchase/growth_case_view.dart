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

import '../purchase/equity_point_view.dart' as _iha2u91c;

/// One house price growth case and the equity it gives.
abstract class GrowthCaseView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  GrowthCaseView._({
    required this.id,
    required this.annualGrowthBps,
    required this.years,
    this.firstNegativeEquityYear,
    this.rentBuyBreakEvenYear,
  });

  factory GrowthCaseView({
    required String id,
    required int annualGrowthBps,
    required List<_iha2u91c.EquityPointView> years,
    int? firstNegativeEquityYear,
    int? rentBuyBreakEvenYear,
  }) = _GrowthCaseViewImpl;

  factory GrowthCaseView.fromJson(Map<String, dynamic> jsonSerialization) {
    return GrowthCaseView(
      id: jsonSerialization['id'] as String,
      annualGrowthBps: jsonSerialization['annualGrowthBps'] as int,
      years: _irkl4crj.Protocol().deserialize<List<_iha2u91c.EquityPointView>>(
        jsonSerialization['years'],
      ),
      firstNegativeEquityYear:
          jsonSerialization['firstNegativeEquityYear'] as int?,
      rentBuyBreakEvenYear: jsonSerialization['rentBuyBreakEvenYear'] as int?,
    );
  }

  /// low, expected or high.
  String id;

  int annualGrowthBps;

  List<_iha2u91c.EquityPointView> years;

  int? firstNegativeEquityYear;

  /// First year buying leaves more wealth than renting, within ten years.
  int? rentBuyBreakEvenYear;

  /// Returns a shallow copy of this [GrowthCaseView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  GrowthCaseView copyWith({
    String? id,
    int? annualGrowthBps,
    List<_iha2u91c.EquityPointView>? years,
    int? firstNegativeEquityYear,
    int? rentBuyBreakEvenYear,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'GrowthCaseView',
      'id': id,
      'annualGrowthBps': annualGrowthBps,
      'years': years.toJson(valueToJson: (v) => v.toJson()),
      if (firstNegativeEquityYear != null)
        'firstNegativeEquityYear': firstNegativeEquityYear,
      if (rentBuyBreakEvenYear != null)
        'rentBuyBreakEvenYear': rentBuyBreakEvenYear,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'GrowthCaseView',
      'id': id,
      'annualGrowthBps': annualGrowthBps,
      'years': years.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      if (firstNegativeEquityYear != null)
        'firstNegativeEquityYear': firstNegativeEquityYear,
      if (rentBuyBreakEvenYear != null)
        'rentBuyBreakEvenYear': rentBuyBreakEvenYear,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _GrowthCaseViewImpl extends GrowthCaseView {
  _GrowthCaseViewImpl({
    required String id,
    required int annualGrowthBps,
    required List<_iha2u91c.EquityPointView> years,
    int? firstNegativeEquityYear,
    int? rentBuyBreakEvenYear,
  }) : super._(
         id: id,
         annualGrowthBps: annualGrowthBps,
         years: years,
         firstNegativeEquityYear: firstNegativeEquityYear,
         rentBuyBreakEvenYear: rentBuyBreakEvenYear,
       );

  /// Returns a shallow copy of this [GrowthCaseView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  GrowthCaseView copyWith({
    String? id,
    int? annualGrowthBps,
    List<_iha2u91c.EquityPointView>? years,
    Object? firstNegativeEquityYear = _Undefined,
    Object? rentBuyBreakEvenYear = _Undefined,
  }) {
    return GrowthCaseView(
      id: id ?? this.id,
      annualGrowthBps: annualGrowthBps ?? this.annualGrowthBps,
      years: years ?? this.years.map((e0) => e0.copyWith()).toList(),
      firstNegativeEquityYear: firstNegativeEquityYear is int?
          ? firstNegativeEquityYear
          : this.firstNegativeEquityYear,
      rentBuyBreakEvenYear: rentBuyBreakEvenYear is int?
          ? rentBuyBreakEvenYear
          : this.rentBuyBreakEvenYear,
    );
  }
}
