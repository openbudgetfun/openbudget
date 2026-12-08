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

import '../notices/fine_review_line_view.dart' as _iyrtmn50;

/// One currency's fines and fees review.
abstract class FineReviewCurrencyView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  FineReviewCurrencyView._({
    required this.currencyCode,
    required this.spentMinor,
    required this.couldHaveSavedUpToMinor,
    required this.hasSavedMinor,
    required this.monthlyUpToMinor,
    required this.lines,
  });

  factory FineReviewCurrencyView({
    required String currencyCode,
    required int spentMinor,
    required int couldHaveSavedUpToMinor,
    required int hasSavedMinor,
    required int monthlyUpToMinor,
    required List<_iyrtmn50.FineReviewLineView> lines,
  }) = _FineReviewCurrencyViewImpl;

  factory FineReviewCurrencyView.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return FineReviewCurrencyView(
      currencyCode: jsonSerialization['currencyCode'] as String,
      spentMinor: jsonSerialization['spentMinor'] as int,
      couldHaveSavedUpToMinor:
          jsonSerialization['couldHaveSavedUpToMinor'] as int,
      hasSavedMinor: jsonSerialization['hasSavedMinor'] as int,
      monthlyUpToMinor: jsonSerialization['monthlyUpToMinor'] as int,
      lines: _irkl4crj.Protocol()
          .deserialize<List<_iyrtmn50.FineReviewLineView>>(
            jsonSerialization['lines'],
          ),
    );
  }

  String currencyCode;

  /// Every fine and fee found, in minor units.
  int spentMinor;

  /// The most that paying early or on time could have kept. A ceiling,
  /// never rounded up.
  int couldHaveSavedUpToMinor;

  /// What tracked notices kept: reductions taken and charges cancelled.
  int hasSavedMinor;

  /// couldHaveSavedUpToMinor spread over the window's months, rounded down.
  int monthlyUpToMinor;

  List<_iyrtmn50.FineReviewLineView> lines;

  /// Returns a shallow copy of this [FineReviewCurrencyView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  FineReviewCurrencyView copyWith({
    String? currencyCode,
    int? spentMinor,
    int? couldHaveSavedUpToMinor,
    int? hasSavedMinor,
    int? monthlyUpToMinor,
    List<_iyrtmn50.FineReviewLineView>? lines,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'FineReviewCurrencyView',
      'currencyCode': currencyCode,
      'spentMinor': spentMinor,
      'couldHaveSavedUpToMinor': couldHaveSavedUpToMinor,
      'hasSavedMinor': hasSavedMinor,
      'monthlyUpToMinor': monthlyUpToMinor,
      'lines': lines.toJson(valueToJson: (v) => v.toJson()),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'FineReviewCurrencyView',
      'currencyCode': currencyCode,
      'spentMinor': spentMinor,
      'couldHaveSavedUpToMinor': couldHaveSavedUpToMinor,
      'hasSavedMinor': hasSavedMinor,
      'monthlyUpToMinor': monthlyUpToMinor,
      'lines': lines.toJson(valueToJson: (v) => v.toJsonForProtocol()),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _FineReviewCurrencyViewImpl extends FineReviewCurrencyView {
  _FineReviewCurrencyViewImpl({
    required String currencyCode,
    required int spentMinor,
    required int couldHaveSavedUpToMinor,
    required int hasSavedMinor,
    required int monthlyUpToMinor,
    required List<_iyrtmn50.FineReviewLineView> lines,
  }) : super._(
         currencyCode: currencyCode,
         spentMinor: spentMinor,
         couldHaveSavedUpToMinor: couldHaveSavedUpToMinor,
         hasSavedMinor: hasSavedMinor,
         monthlyUpToMinor: monthlyUpToMinor,
         lines: lines,
       );

  /// Returns a shallow copy of this [FineReviewCurrencyView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  FineReviewCurrencyView copyWith({
    String? currencyCode,
    int? spentMinor,
    int? couldHaveSavedUpToMinor,
    int? hasSavedMinor,
    int? monthlyUpToMinor,
    List<_iyrtmn50.FineReviewLineView>? lines,
  }) {
    return FineReviewCurrencyView(
      currencyCode: currencyCode ?? this.currencyCode,
      spentMinor: spentMinor ?? this.spentMinor,
      couldHaveSavedUpToMinor:
          couldHaveSavedUpToMinor ?? this.couldHaveSavedUpToMinor,
      hasSavedMinor: hasSavedMinor ?? this.hasSavedMinor,
      monthlyUpToMinor: monthlyUpToMinor ?? this.monthlyUpToMinor,
      lines: lines ?? this.lines.map((e0) => e0.copyWith()).toList(),
    );
  }
}
