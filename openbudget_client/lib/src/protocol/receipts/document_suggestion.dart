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

/// A transaction a kept document probably belongs to, and why.
///
/// The person decides: nothing is attached until they accept it.
abstract class DocumentSuggestion
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  DocumentSuggestion._({
    required this.transactionId,
    required this.label,
    required this.date,
    required this.amountMinor,
    required this.currencyCode,
    required this.amountMatches,
    this.daysApart,
    required this.nameMatches,
  });

  factory DocumentSuggestion({
    required _isc.UuidValue transactionId,
    required String label,
    required DateTime date,
    required int amountMinor,
    required String currencyCode,
    required bool amountMatches,
    int? daysApart,
    required bool nameMatches,
  }) = _DocumentSuggestionImpl;

  factory DocumentSuggestion.fromJson(Map<String, dynamic> jsonSerialization) {
    return DocumentSuggestion(
      transactionId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['transactionId'],
      ),
      label: jsonSerialization['label'] as String,
      date: _isc.DateTimeJsonExtension.fromJson(jsonSerialization['date']),
      amountMinor: jsonSerialization['amountMinor'] as int,
      currencyCode: jsonSerialization['currencyCode'] as String,
      amountMatches: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['amountMatches'],
      ),
      daysApart: jsonSerialization['daysApart'] as int?,
      nameMatches: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['nameMatches'],
      ),
    );
  }

  _isc.UuidValue transactionId;

  /// The payee, description or account name.
  String label;

  DateTime date;

  /// The transaction's signed amount in minor units of [currencyCode].
  int amountMinor;

  String currencyCode;

  /// The total read from the document equals the transaction's amount.
  bool amountMatches;

  /// Days between the date read from the document and the transaction.
  /// Null when no date was read.
  int? daysApart;

  /// The supplier read from the document appears in the payee or description.
  bool nameMatches;

  /// Returns a shallow copy of this [DocumentSuggestion]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  DocumentSuggestion copyWith({
    _isc.UuidValue? transactionId,
    String? label,
    DateTime? date,
    int? amountMinor,
    String? currencyCode,
    bool? amountMatches,
    int? daysApart,
    bool? nameMatches,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DocumentSuggestion',
      'transactionId': transactionId.toJson(),
      'label': label,
      'date': date.toJson(),
      'amountMinor': amountMinor,
      'currencyCode': currencyCode,
      'amountMatches': amountMatches,
      if (daysApart != null) 'daysApart': daysApart,
      'nameMatches': nameMatches,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DocumentSuggestion',
      'transactionId': transactionId.toJson(),
      'label': label,
      'date': date.toJson(),
      'amountMinor': amountMinor,
      'currencyCode': currencyCode,
      'amountMatches': amountMatches,
      if (daysApart != null) 'daysApart': daysApart,
      'nameMatches': nameMatches,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _DocumentSuggestionImpl extends DocumentSuggestion {
  _DocumentSuggestionImpl({
    required _isc.UuidValue transactionId,
    required String label,
    required DateTime date,
    required int amountMinor,
    required String currencyCode,
    required bool amountMatches,
    int? daysApart,
    required bool nameMatches,
  }) : super._(
         transactionId: transactionId,
         label: label,
         date: date,
         amountMinor: amountMinor,
         currencyCode: currencyCode,
         amountMatches: amountMatches,
         daysApart: daysApart,
         nameMatches: nameMatches,
       );

  /// Returns a shallow copy of this [DocumentSuggestion]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  DocumentSuggestion copyWith({
    _isc.UuidValue? transactionId,
    String? label,
    DateTime? date,
    int? amountMinor,
    String? currencyCode,
    bool? amountMatches,
    Object? daysApart = _Undefined,
    bool? nameMatches,
  }) {
    return DocumentSuggestion(
      transactionId: transactionId ?? this.transactionId,
      label: label ?? this.label,
      date: date ?? this.date,
      amountMinor: amountMinor ?? this.amountMinor,
      currencyCode: currencyCode ?? this.currencyCode,
      amountMatches: amountMatches ?? this.amountMatches,
      daysApart: daysApart is int? ? daysApart : this.daysApart,
      nameMatches: nameMatches ?? this.nameMatches,
    );
  }
}
