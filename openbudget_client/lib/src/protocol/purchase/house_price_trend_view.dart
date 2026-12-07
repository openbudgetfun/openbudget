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

/// The latest UK House Price Index figures for one region.
abstract class HousePriceTrendView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  HousePriceTrendView._({
    required this.regionSlug,
    required this.regionName,
    required this.month,
    required this.averagePriceMinor,
    required this.annualChangeBps,
    this.firstTimeBuyerAverageMinor,
    required this.sourceUrl,
    required this.fetchedAt,
  });

  factory HousePriceTrendView({
    required String regionSlug,
    required String regionName,
    required String month,
    required int averagePriceMinor,
    required int annualChangeBps,
    int? firstTimeBuyerAverageMinor,
    required String sourceUrl,
    required DateTime fetchedAt,
  }) = _HousePriceTrendViewImpl;

  factory HousePriceTrendView.fromJson(Map<String, dynamic> jsonSerialization) {
    return HousePriceTrendView(
      regionSlug: jsonSerialization['regionSlug'] as String,
      regionName: jsonSerialization['regionName'] as String,
      month: jsonSerialization['month'] as String,
      averagePriceMinor: jsonSerialization['averagePriceMinor'] as int,
      annualChangeBps: jsonSerialization['annualChangeBps'] as int,
      firstTimeBuyerAverageMinor:
          jsonSerialization['firstTimeBuyerAverageMinor'] as int?,
      sourceUrl: jsonSerialization['sourceUrl'] as String,
      fetchedAt: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['fetchedAt'],
      ),
    );
  }

  String regionSlug;

  String regionName;

  /// yyyy-mm of the figures.
  String month;

  int averagePriceMinor;

  int annualChangeBps;

  int? firstTimeBuyerAverageMinor;

  String sourceUrl;

  DateTime fetchedAt;

  /// Returns a shallow copy of this [HousePriceTrendView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  HousePriceTrendView copyWith({
    String? regionSlug,
    String? regionName,
    String? month,
    int? averagePriceMinor,
    int? annualChangeBps,
    int? firstTimeBuyerAverageMinor,
    String? sourceUrl,
    DateTime? fetchedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'HousePriceTrendView',
      'regionSlug': regionSlug,
      'regionName': regionName,
      'month': month,
      'averagePriceMinor': averagePriceMinor,
      'annualChangeBps': annualChangeBps,
      if (firstTimeBuyerAverageMinor != null)
        'firstTimeBuyerAverageMinor': firstTimeBuyerAverageMinor,
      'sourceUrl': sourceUrl,
      'fetchedAt': fetchedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'HousePriceTrendView',
      'regionSlug': regionSlug,
      'regionName': regionName,
      'month': month,
      'averagePriceMinor': averagePriceMinor,
      'annualChangeBps': annualChangeBps,
      if (firstTimeBuyerAverageMinor != null)
        'firstTimeBuyerAverageMinor': firstTimeBuyerAverageMinor,
      'sourceUrl': sourceUrl,
      'fetchedAt': fetchedAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _HousePriceTrendViewImpl extends HousePriceTrendView {
  _HousePriceTrendViewImpl({
    required String regionSlug,
    required String regionName,
    required String month,
    required int averagePriceMinor,
    required int annualChangeBps,
    int? firstTimeBuyerAverageMinor,
    required String sourceUrl,
    required DateTime fetchedAt,
  }) : super._(
         regionSlug: regionSlug,
         regionName: regionName,
         month: month,
         averagePriceMinor: averagePriceMinor,
         annualChangeBps: annualChangeBps,
         firstTimeBuyerAverageMinor: firstTimeBuyerAverageMinor,
         sourceUrl: sourceUrl,
         fetchedAt: fetchedAt,
       );

  /// Returns a shallow copy of this [HousePriceTrendView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  HousePriceTrendView copyWith({
    String? regionSlug,
    String? regionName,
    String? month,
    int? averagePriceMinor,
    int? annualChangeBps,
    Object? firstTimeBuyerAverageMinor = _Undefined,
    String? sourceUrl,
    DateTime? fetchedAt,
  }) {
    return HousePriceTrendView(
      regionSlug: regionSlug ?? this.regionSlug,
      regionName: regionName ?? this.regionName,
      month: month ?? this.month,
      averagePriceMinor: averagePriceMinor ?? this.averagePriceMinor,
      annualChangeBps: annualChangeBps ?? this.annualChangeBps,
      firstTimeBuyerAverageMinor: firstTimeBuyerAverageMinor is int?
          ? firstTimeBuyerAverageMinor
          : this.firstTimeBuyerAverageMinor,
      sourceUrl: sourceUrl ?? this.sourceUrl,
      fetchedAt: fetchedAt ?? this.fetchedAt,
    );
  }
}
