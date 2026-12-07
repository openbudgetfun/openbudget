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

import '../invoices/invoice_delivery_kind.dart' as _ixpfhbsz;

/// Each time an invoice or a reminder was emailed, or marked as sent by
/// hand. Sent is a delivery log, not a state.
abstract class InvoiceDelivery
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceDelivery._({
    this.id,
    required this.invoiceId,
    required this.kind,
    this.toEmail,
    this.subject,
    required this.succeeded,
    this.failure,
    this.pdfSha256,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory InvoiceDelivery({
    _isc.UuidValue? id,
    required _isc.UuidValue invoiceId,
    required _ixpfhbsz.InvoiceDeliveryKind kind,
    String? toEmail,
    String? subject,
    required bool succeeded,
    String? failure,
    String? pdfSha256,
    DateTime? createdAt,
  }) = _InvoiceDeliveryImpl;

  factory InvoiceDelivery.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceDelivery(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      invoiceId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['invoiceId'],
      ),
      kind: _ixpfhbsz.InvoiceDeliveryKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      toEmail: jsonSerialization['toEmail'] as String?,
      subject: jsonSerialization['subject'] as String?,
      succeeded: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['succeeded'],
      ),
      failure: jsonSerialization['failure'] as String?,
      pdfSha256: jsonSerialization['pdfSha256'] as String?,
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

  _ixpfhbsz.InvoiceDeliveryKind kind;

  /// Empty when the owner marked it sent themselves.
  String? toEmail;

  String? subject;

  bool succeeded;

  /// A short reason when the mail service refused, never a provider body.
  String? failure;

  /// SHA-256 of the PDF the link pointed at.
  String? pdfSha256;

  DateTime createdAt;

  /// Returns a shallow copy of this [InvoiceDelivery]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceDelivery copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? invoiceId,
    _ixpfhbsz.InvoiceDeliveryKind? kind,
    String? toEmail,
    String? subject,
    bool? succeeded,
    String? failure,
    String? pdfSha256,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceDelivery',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'kind': kind.toJson(),
      if (toEmail != null) 'toEmail': toEmail,
      if (subject != null) 'subject': subject,
      'succeeded': succeeded,
      if (failure != null) 'failure': failure,
      if (pdfSha256 != null) 'pdfSha256': pdfSha256,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceDelivery',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'kind': kind.toJson(),
      if (toEmail != null) 'toEmail': toEmail,
      if (subject != null) 'subject': subject,
      'succeeded': succeeded,
      if (failure != null) 'failure': failure,
      if (pdfSha256 != null) 'pdfSha256': pdfSha256,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoiceDeliveryImpl extends InvoiceDelivery {
  _InvoiceDeliveryImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue invoiceId,
    required _ixpfhbsz.InvoiceDeliveryKind kind,
    String? toEmail,
    String? subject,
    required bool succeeded,
    String? failure,
    String? pdfSha256,
    DateTime? createdAt,
  }) : super._(
         id: id,
         invoiceId: invoiceId,
         kind: kind,
         toEmail: toEmail,
         subject: subject,
         succeeded: succeeded,
         failure: failure,
         pdfSha256: pdfSha256,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [InvoiceDelivery]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceDelivery copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? invoiceId,
    _ixpfhbsz.InvoiceDeliveryKind? kind,
    Object? toEmail = _Undefined,
    Object? subject = _Undefined,
    bool? succeeded,
    Object? failure = _Undefined,
    Object? pdfSha256 = _Undefined,
    DateTime? createdAt,
  }) {
    return InvoiceDelivery(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      invoiceId: invoiceId ?? this.invoiceId,
      kind: kind ?? this.kind,
      toEmail: toEmail is String? ? toEmail : this.toEmail,
      subject: subject is String? ? subject : this.subject,
      succeeded: succeeded ?? this.succeeded,
      failure: failure is String? ? failure : this.failure,
      pdfSha256: pdfSha256 is String? ? pdfSha256 : this.pdfSha256,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}
