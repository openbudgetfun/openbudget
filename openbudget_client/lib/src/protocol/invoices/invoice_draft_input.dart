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

import '../invoices/invoice_line_input.dart' as _i1m73lls;

/// A new draft, or the whole of an existing draft's editable content.
abstract class InvoiceDraftInput
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceDraftInput._({
    this.invoiceId,
    this.contactId,
    this.currencyCode,
    this.issueDate,
    this.supplyDate,
    this.dueDate,
    this.reference,
    this.notes,
    bool? taxInclusive,
    this.remindersEnabled,
    required this.lines,
  }) : taxInclusive = taxInclusive ?? false;

  factory InvoiceDraftInput({
    _isc.UuidValue? invoiceId,
    _isc.UuidValue? contactId,
    String? currencyCode,
    DateTime? issueDate,
    DateTime? supplyDate,
    DateTime? dueDate,
    String? reference,
    String? notes,
    bool? taxInclusive,
    bool? remindersEnabled,
    required List<_i1m73lls.InvoiceLineInput> lines,
  }) = _InvoiceDraftInputImpl;

  factory InvoiceDraftInput.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceDraftInput(
      invoiceId: jsonSerialization['invoiceId'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(
              jsonSerialization['invoiceId'],
            ),
      contactId: jsonSerialization['contactId'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(
              jsonSerialization['contactId'],
            ),
      currencyCode: jsonSerialization['currencyCode'] as String?,
      issueDate: jsonSerialization['issueDate'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['issueDate']),
      supplyDate: jsonSerialization['supplyDate'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['supplyDate'],
            ),
      dueDate: jsonSerialization['dueDate'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['dueDate']),
      reference: jsonSerialization['reference'] as String?,
      notes: jsonSerialization['notes'] as String?,
      taxInclusive: jsonSerialization['taxInclusive'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['taxInclusive']),
      remindersEnabled: jsonSerialization['remindersEnabled'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(
              jsonSerialization['remindersEnabled'],
            ),
      lines: _irkl4crj.Protocol().deserialize<List<_i1m73lls.InvoiceLineInput>>(
        jsonSerialization['lines'],
      ),
    );
  }

  /// Null makes a new draft.
  _isc.UuidValue? invoiceId;

  _isc.UuidValue? contactId;

  /// Defaults to the entity's base currency.
  String? currencyCode;

  /// Defaults to today in the entity's time zone.
  DateTime? issueDate;

  DateTime? supplyDate;

  /// Defaults to the issue date plus the profile's payment terms.
  DateTime? dueDate;

  String? reference;

  String? notes;

  bool taxInclusive;

  /// Defaults to the profile's setting.
  bool? remindersEnabled;

  List<_i1m73lls.InvoiceLineInput> lines;

  /// Returns a shallow copy of this [InvoiceDraftInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceDraftInput copyWith({
    _isc.UuidValue? invoiceId = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? contactId = const _isc.$UndefinedUuidValue(),
    String? currencyCode,
    DateTime? issueDate = const _isc.$UndefinedDateTime(),
    DateTime? supplyDate = const _isc.$UndefinedDateTime(),
    DateTime? dueDate = const _isc.$UndefinedDateTime(),
    String? reference,
    String? notes,
    bool? taxInclusive,
    bool? remindersEnabled,
    List<_i1m73lls.InvoiceLineInput>? lines,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceDraftInput',
      if (invoiceId != null) 'invoiceId': invoiceId?.toJson(),
      if (contactId != null) 'contactId': contactId?.toJson(),
      if (currencyCode != null) 'currencyCode': currencyCode,
      if (issueDate != null) 'issueDate': issueDate?.toJson(),
      if (supplyDate != null) 'supplyDate': supplyDate?.toJson(),
      if (dueDate != null) 'dueDate': dueDate?.toJson(),
      if (reference != null) 'reference': reference,
      if (notes != null) 'notes': notes,
      'taxInclusive': taxInclusive,
      if (remindersEnabled != null) 'remindersEnabled': remindersEnabled,
      'lines': lines.toJson(valueToJson: (v) => v.toJson()),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceDraftInput',
      if (invoiceId != null) 'invoiceId': invoiceId?.toJson(),
      if (contactId != null) 'contactId': contactId?.toJson(),
      if (currencyCode != null) 'currencyCode': currencyCode,
      if (issueDate != null) 'issueDate': issueDate?.toJson(),
      if (supplyDate != null) 'supplyDate': supplyDate?.toJson(),
      if (dueDate != null) 'dueDate': dueDate?.toJson(),
      if (reference != null) 'reference': reference,
      if (notes != null) 'notes': notes,
      'taxInclusive': taxInclusive,
      if (remindersEnabled != null) 'remindersEnabled': remindersEnabled,
      'lines': lines.toJson(valueToJson: (v) => v.toJsonForProtocol()),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoiceDraftInputImpl extends InvoiceDraftInput {
  _InvoiceDraftInputImpl({
    _isc.UuidValue? invoiceId,
    _isc.UuidValue? contactId,
    String? currencyCode,
    DateTime? issueDate,
    DateTime? supplyDate,
    DateTime? dueDate,
    String? reference,
    String? notes,
    bool? taxInclusive,
    bool? remindersEnabled,
    required List<_i1m73lls.InvoiceLineInput> lines,
  }) : super._(
         invoiceId: invoiceId,
         contactId: contactId,
         currencyCode: currencyCode,
         issueDate: issueDate,
         supplyDate: supplyDate,
         dueDate: dueDate,
         reference: reference,
         notes: notes,
         taxInclusive: taxInclusive,
         remindersEnabled: remindersEnabled,
         lines: lines,
       );

  /// Returns a shallow copy of this [InvoiceDraftInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceDraftInput copyWith({
    _isc.UuidValue? invoiceId = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? contactId = const _isc.$UndefinedUuidValue(),
    Object? currencyCode = _Undefined,
    DateTime? issueDate = const _isc.$UndefinedDateTime(),
    DateTime? supplyDate = const _isc.$UndefinedDateTime(),
    DateTime? dueDate = const _isc.$UndefinedDateTime(),
    Object? reference = _Undefined,
    Object? notes = _Undefined,
    bool? taxInclusive,
    Object? remindersEnabled = _Undefined,
    List<_i1m73lls.InvoiceLineInput>? lines,
  }) {
    return InvoiceDraftInput(
      invoiceId: invoiceId is _isc.UndefinedSentinel
          ? this.invoiceId
          : invoiceId,
      contactId: contactId is _isc.UndefinedSentinel
          ? this.contactId
          : contactId,
      currencyCode: currencyCode is String? ? currencyCode : this.currencyCode,
      issueDate: issueDate is _isc.UndefinedSentinel
          ? this.issueDate
          : issueDate,
      supplyDate: supplyDate is _isc.UndefinedSentinel
          ? this.supplyDate
          : supplyDate,
      dueDate: dueDate is _isc.UndefinedSentinel ? this.dueDate : dueDate,
      reference: reference is String? ? reference : this.reference,
      notes: notes is String? ? notes : this.notes,
      taxInclusive: taxInclusive ?? this.taxInclusive,
      remindersEnabled: remindersEnabled is bool?
          ? remindersEnabled
          : this.remindersEnabled,
      lines: lines ?? this.lines.map((e0) => e0.copyWith()).toList(),
    );
  }
}
