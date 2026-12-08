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

/// What a document is attached to, with enough to name it in a list.
abstract class DocumentLinkView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  DocumentLinkView._({
    required this.id,
    required this.documentId,
    this.transactionId,
    this.accountId,
    required this.label,
    this.date,
    this.amountMinor,
    this.currencyCode,
    required this.suggested,
  });

  factory DocumentLinkView({
    required _isc.UuidValue id,
    required _isc.UuidValue documentId,
    _isc.UuidValue? transactionId,
    _isc.UuidValue? accountId,
    required String label,
    DateTime? date,
    int? amountMinor,
    String? currencyCode,
    required bool suggested,
  }) = _DocumentLinkViewImpl;

  factory DocumentLinkView.fromJson(Map<String, dynamic> jsonSerialization) {
    return DocumentLinkView(
      id: _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      documentId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['documentId'],
      ),
      transactionId: jsonSerialization['transactionId'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(
              jsonSerialization['transactionId'],
            ),
      accountId: jsonSerialization['accountId'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(
              jsonSerialization['accountId'],
            ),
      label: jsonSerialization['label'] as String,
      date: jsonSerialization['date'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['date']),
      amountMinor: jsonSerialization['amountMinor'] as int?,
      currencyCode: jsonSerialization['currencyCode'] as String?,
      suggested: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['suggested'],
      ),
    );
  }

  _isc.UuidValue id;

  _isc.UuidValue documentId;

  _isc.UuidValue? transactionId;

  _isc.UuidValue? accountId;

  /// The payee, description or account name.
  String label;

  /// The transaction's calendar date, for a transaction link.
  DateTime? date;

  /// The transaction's signed amount in minor units of [currencyCode].
  int? amountMinor;

  String? currencyCode;

  bool suggested;

  /// Returns a shallow copy of this [DocumentLinkView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  DocumentLinkView copyWith({
    _isc.UuidValue? id,
    _isc.UuidValue? documentId,
    _isc.UuidValue? transactionId = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? accountId = const _isc.$UndefinedUuidValue(),
    String? label,
    DateTime? date = const _isc.$UndefinedDateTime(),
    int? amountMinor,
    String? currencyCode,
    bool? suggested,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DocumentLinkView',
      'id': id.toJson(),
      'documentId': documentId.toJson(),
      if (transactionId != null) 'transactionId': transactionId?.toJson(),
      if (accountId != null) 'accountId': accountId?.toJson(),
      'label': label,
      if (date != null) 'date': date?.toJson(),
      if (amountMinor != null) 'amountMinor': amountMinor,
      if (currencyCode != null) 'currencyCode': currencyCode,
      'suggested': suggested,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DocumentLinkView',
      'id': id.toJson(),
      'documentId': documentId.toJson(),
      if (transactionId != null) 'transactionId': transactionId?.toJson(),
      if (accountId != null) 'accountId': accountId?.toJson(),
      'label': label,
      if (date != null) 'date': date?.toJson(),
      if (amountMinor != null) 'amountMinor': amountMinor,
      if (currencyCode != null) 'currencyCode': currencyCode,
      'suggested': suggested,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _DocumentLinkViewImpl extends DocumentLinkView {
  _DocumentLinkViewImpl({
    required _isc.UuidValue id,
    required _isc.UuidValue documentId,
    _isc.UuidValue? transactionId,
    _isc.UuidValue? accountId,
    required String label,
    DateTime? date,
    int? amountMinor,
    String? currencyCode,
    required bool suggested,
  }) : super._(
         id: id,
         documentId: documentId,
         transactionId: transactionId,
         accountId: accountId,
         label: label,
         date: date,
         amountMinor: amountMinor,
         currencyCode: currencyCode,
         suggested: suggested,
       );

  /// Returns a shallow copy of this [DocumentLinkView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  DocumentLinkView copyWith({
    _isc.UuidValue? id,
    _isc.UuidValue? documentId,
    _isc.UuidValue? transactionId = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? accountId = const _isc.$UndefinedUuidValue(),
    String? label,
    DateTime? date = const _isc.$UndefinedDateTime(),
    Object? amountMinor = _Undefined,
    Object? currencyCode = _Undefined,
    bool? suggested,
  }) {
    return DocumentLinkView(
      id: id ?? this.id,
      documentId: documentId ?? this.documentId,
      transactionId: transactionId is _isc.UndefinedSentinel
          ? this.transactionId
          : transactionId,
      accountId: accountId is _isc.UndefinedSentinel
          ? this.accountId
          : accountId,
      label: label ?? this.label,
      date: date is _isc.UndefinedSentinel ? this.date : date,
      amountMinor: amountMinor is int? ? amountMinor : this.amountMinor,
      currencyCode: currencyCode is String? ? currencyCode : this.currencyCode,
      suggested: suggested ?? this.suggested,
    );
  }
}
