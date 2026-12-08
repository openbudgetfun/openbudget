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

/// The median pay for one kind of work or industry in one country.
abstract class PayBenchmarkView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  PayBenchmarkView._({
    required this.id,
    required this.countryCode,
    required this.group,
    required this.label,
    required this.medianAnnualMinor,
    this.hourlyMinor,
    required this.currencyCode,
    required this.period,
    required this.basis,
    required this.sourceId,
  });

  factory PayBenchmarkView({
    required String id,
    required String countryCode,
    required String group,
    required String label,
    required int medianAnnualMinor,
    int? hourlyMinor,
    required String currencyCode,
    required String period,
    required String basis,
    required String sourceId,
  }) = _PayBenchmarkViewImpl;

  factory PayBenchmarkView.fromJson(Map<String, dynamic> jsonSerialization) {
    return PayBenchmarkView(
      id: jsonSerialization['id'] as String,
      countryCode: jsonSerialization['countryCode'] as String,
      group: jsonSerialization['group'] as String,
      label: jsonSerialization['label'] as String,
      medianAnnualMinor: jsonSerialization['medianAnnualMinor'] as int,
      hourlyMinor: jsonSerialization['hourlyMinor'] as int?,
      currencyCode: jsonSerialization['currencyCode'] as String,
      period: jsonSerialization['period'] as String,
      basis: jsonSerialization['basis'] as String,
      sourceId: jsonSerialization['sourceId'] as String,
    );
  }

  String id;

  String countryCode;

  /// occupation or industry.
  String group;

  String label;

  /// Gross a year, in currencyCode minor units.
  int medianAnnualMinor;

  int? hourlyMinor;

  String currencyCode;

  String period;

  String basis;

  String sourceId;

  /// Returns a shallow copy of this [PayBenchmarkView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  PayBenchmarkView copyWith({
    String? id,
    String? countryCode,
    String? group,
    String? label,
    int? medianAnnualMinor,
    int? hourlyMinor,
    String? currencyCode,
    String? period,
    String? basis,
    String? sourceId,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'PayBenchmarkView',
      'id': id,
      'countryCode': countryCode,
      'group': group,
      'label': label,
      'medianAnnualMinor': medianAnnualMinor,
      if (hourlyMinor != null) 'hourlyMinor': hourlyMinor,
      'currencyCode': currencyCode,
      'period': period,
      'basis': basis,
      'sourceId': sourceId,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'PayBenchmarkView',
      'id': id,
      'countryCode': countryCode,
      'group': group,
      'label': label,
      'medianAnnualMinor': medianAnnualMinor,
      if (hourlyMinor != null) 'hourlyMinor': hourlyMinor,
      'currencyCode': currencyCode,
      'period': period,
      'basis': basis,
      'sourceId': sourceId,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _PayBenchmarkViewImpl extends PayBenchmarkView {
  _PayBenchmarkViewImpl({
    required String id,
    required String countryCode,
    required String group,
    required String label,
    required int medianAnnualMinor,
    int? hourlyMinor,
    required String currencyCode,
    required String period,
    required String basis,
    required String sourceId,
  }) : super._(
         id: id,
         countryCode: countryCode,
         group: group,
         label: label,
         medianAnnualMinor: medianAnnualMinor,
         hourlyMinor: hourlyMinor,
         currencyCode: currencyCode,
         period: period,
         basis: basis,
         sourceId: sourceId,
       );

  /// Returns a shallow copy of this [PayBenchmarkView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  PayBenchmarkView copyWith({
    String? id,
    String? countryCode,
    String? group,
    String? label,
    int? medianAnnualMinor,
    Object? hourlyMinor = _Undefined,
    String? currencyCode,
    String? period,
    String? basis,
    String? sourceId,
  }) {
    return PayBenchmarkView(
      id: id ?? this.id,
      countryCode: countryCode ?? this.countryCode,
      group: group ?? this.group,
      label: label ?? this.label,
      medianAnnualMinor: medianAnnualMinor ?? this.medianAnnualMinor,
      hourlyMinor: hourlyMinor is int? ? hourlyMinor : this.hourlyMinor,
      currencyCode: currencyCode ?? this.currencyCode,
      period: period ?? this.period,
      basis: basis ?? this.basis,
      sourceId: sourceId ?? this.sourceId,
    );
  }
}
