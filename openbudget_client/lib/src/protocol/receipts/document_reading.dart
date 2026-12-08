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

import '../receipts/document_suggestion.dart' as _if8re6fu;

/// What a suggestion pass read from a kept document, and what it suggests.
abstract class DocumentReading
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  DocumentReading._({
    this.supplier,
    this.date,
    this.totalMinor,
    this.currencyCode,
    required this.suggestions,
  });

  factory DocumentReading({
    String? supplier,
    DateTime? date,
    int? totalMinor,
    String? currencyCode,
    required List<_if8re6fu.DocumentSuggestion> suggestions,
  }) = _DocumentReadingImpl;

  factory DocumentReading.fromJson(Map<String, dynamic> jsonSerialization) {
    return DocumentReading(
      supplier: jsonSerialization['supplier'] as String?,
      date: jsonSerialization['date'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['date']),
      totalMinor: jsonSerialization['totalMinor'] as int?,
      currencyCode: jsonSerialization['currencyCode'] as String?,
      suggestions: _irkl4crj.Protocol()
          .deserialize<List<_if8re6fu.DocumentSuggestion>>(
            jsonSerialization['suggestions'],
          ),
    );
  }

  String? supplier;

  /// Calendar date read from the document, at UTC midnight.
  DateTime? date;

  int? totalMinor;

  String? currencyCode;

  List<_if8re6fu.DocumentSuggestion> suggestions;

  /// Returns a shallow copy of this [DocumentReading]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  DocumentReading copyWith({
    String? supplier,
    DateTime? date = const _isc.$UndefinedDateTime(),
    int? totalMinor,
    String? currencyCode,
    List<_if8re6fu.DocumentSuggestion>? suggestions,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DocumentReading',
      if (supplier != null) 'supplier': supplier,
      if (date != null) 'date': date?.toJson(),
      if (totalMinor != null) 'totalMinor': totalMinor,
      if (currencyCode != null) 'currencyCode': currencyCode,
      'suggestions': suggestions.toJson(valueToJson: (v) => v.toJson()),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DocumentReading',
      if (supplier != null) 'supplier': supplier,
      if (date != null) 'date': date?.toJson(),
      if (totalMinor != null) 'totalMinor': totalMinor,
      if (currencyCode != null) 'currencyCode': currencyCode,
      'suggestions': suggestions.toJson(
        valueToJson: (v) => v.toJsonForProtocol(),
      ),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _DocumentReadingImpl extends DocumentReading {
  _DocumentReadingImpl({
    String? supplier,
    DateTime? date,
    int? totalMinor,
    String? currencyCode,
    required List<_if8re6fu.DocumentSuggestion> suggestions,
  }) : super._(
         supplier: supplier,
         date: date,
         totalMinor: totalMinor,
         currencyCode: currencyCode,
         suggestions: suggestions,
       );

  /// Returns a shallow copy of this [DocumentReading]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  DocumentReading copyWith({
    Object? supplier = _Undefined,
    DateTime? date = const _isc.$UndefinedDateTime(),
    Object? totalMinor = _Undefined,
    Object? currencyCode = _Undefined,
    List<_if8re6fu.DocumentSuggestion>? suggestions,
  }) {
    return DocumentReading(
      supplier: supplier is String? ? supplier : this.supplier,
      date: date is _isc.UndefinedSentinel ? this.date : date,
      totalMinor: totalMinor is int? ? totalMinor : this.totalMinor,
      currencyCode: currencyCode is String? ? currencyCode : this.currencyCode,
      suggestions:
          suggestions ?? this.suggestions.map((e0) => e0.copyWith()).toList(),
    );
  }
}
