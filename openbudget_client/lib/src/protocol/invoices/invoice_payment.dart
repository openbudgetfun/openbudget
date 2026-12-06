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

/// Money received against an invoice. The bank movement itself is an
/// ordinary income transaction; this row only says which invoice it paid.
abstract class InvoicePayment
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoicePayment._({
    this.id,
    required this.invoiceId,
    required this.amountMinor,
    required this.paidOn,
    this.transactionId,
    this.note,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory InvoicePayment({
    _isc.UuidValue? id,
    required _isc.UuidValue invoiceId,
    required int amountMinor,
    required DateTime paidOn,
    _isc.UuidValue? transactionId,
    String? note,
    DateTime? createdAt,
  }) = _InvoicePaymentImpl;

  factory InvoicePayment.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoicePayment(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      invoiceId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['invoiceId'],
      ),
      amountMinor: jsonSerialization['amountMinor'] as int,
      paidOn: _isc.DateTimeJsonExtension.fromJson(jsonSerialization['paidOn']),
      transactionId: jsonSerialization['transactionId'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(
              jsonSerialization['transactionId'],
            ),
      note: jsonSerialization['note'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  /// The database id, set if the object has been inserted into the
  /// database or if it has been fetched from the database. Otherwise,
  /// the id will be null.
  _isc.UuidValue? id;

  _isc.UuidValue invoiceId;

  /// In the invoice currency.
  int amountMinor;

  /// Calendar date at UTC midnight.
  DateTime paidOn;

  /// The income transaction that brought the money in, when known.
  _isc.UuidValue? transactionId;

  String? note;

  DateTime createdAt;

  /// Returns a shallow copy of this [InvoicePayment]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoicePayment copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? invoiceId,
    int? amountMinor,
    DateTime? paidOn,
    _isc.UuidValue? transactionId = const _isc.$UndefinedUuidValue(),
    String? note,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoicePayment',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'amountMinor': amountMinor,
      'paidOn': paidOn.toJson(),
      if (transactionId != null) 'transactionId': transactionId?.toJson(),
      if (note != null) 'note': note,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoicePayment',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'amountMinor': amountMinor,
      'paidOn': paidOn.toJson(),
      if (transactionId != null) 'transactionId': transactionId?.toJson(),
      if (note != null) 'note': note,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoicePaymentImpl extends InvoicePayment {
  _InvoicePaymentImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue invoiceId,
    required int amountMinor,
    required DateTime paidOn,
    _isc.UuidValue? transactionId,
    String? note,
    DateTime? createdAt,
  }) : super._(
         id: id,
         invoiceId: invoiceId,
         amountMinor: amountMinor,
         paidOn: paidOn,
         transactionId: transactionId,
         note: note,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [InvoicePayment]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoicePayment copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? invoiceId,
    int? amountMinor,
    DateTime? paidOn,
    _isc.UuidValue? transactionId = const _isc.$UndefinedUuidValue(),
    Object? note = _Undefined,
    DateTime? createdAt,
  }) {
    return InvoicePayment(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      invoiceId: invoiceId ?? this.invoiceId,
      amountMinor: amountMinor ?? this.amountMinor,
      paidOn: paidOn ?? this.paidOn,
      transactionId: transactionId is _isc.UndefinedSentinel
          ? this.transactionId
          : transactionId,
      note: note is String? ? note : this.note,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}
