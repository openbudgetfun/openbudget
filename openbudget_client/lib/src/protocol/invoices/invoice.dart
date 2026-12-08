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

import '../invoices/invoice_source.dart' as _i70xb3ww;
import '../invoices/invoice_status.dart' as _i2o3cokk;
import '../invoices/invoice_tax_rounding_method.dart' as _ixzp1aez;

/// A sales invoice: what an entity asks a customer to pay.
///
/// Only draft, issued and voided are stored. Sent, part paid, paid and
/// overdue are worked out from deliveries, payments and the due date. An
/// issued invoice's number, lines, amounts and customer details never
/// change; voiding keeps its number.
abstract class Invoice
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  Invoice._({
    this.id,
    required this.entityId,
    this.contactId,
    _i2o3cokk.InvoiceStatus? status,
    this.number,
    this.reference,
    required this.currencyCode,
    required this.issueDate,
    this.supplyDate,
    required this.dueDate,
    bool? taxInclusive,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    bool? taxRegistered,
    int? subtotalMinor,
    int? taxMinor,
    int? totalMinor,
    int? paidMinor,
    this.taxInTaxCurrencyMinor,
    this.taxCurrencyRate,
    this.taxCurrencyRateDate,
    this.customerName,
    this.customerEmail,
    this.customerAddress,
    this.customerTaxNumber,
    this.notes,
    this.supplierName,
    this.supplierAddress,
    this.supplierTaxNumber,
    bool? remindersEnabled,
    int? remindersSent,
    this.lastReminderAt,
    this.publicToken,
    this.pdfSha256,
    _i70xb3ww.InvoiceSource? source,
    this.sourceId,
    this.issuedAt,
    this.firstSentAt,
    this.voidedAt,
    this.voidReason,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : status = status ?? _i2o3cokk.InvoiceStatus.draft,
       taxInclusive = taxInclusive ?? false,
       taxRounding = taxRounding ?? _ixzp1aez.InvoiceTaxRoundingMethod.perLine,
       taxRegistered = taxRegistered ?? false,
       subtotalMinor = subtotalMinor ?? 0,
       taxMinor = taxMinor ?? 0,
       totalMinor = totalMinor ?? 0,
       paidMinor = paidMinor ?? 0,
       remindersEnabled = remindersEnabled ?? true,
       remindersSent = remindersSent ?? 0,
       source = source ?? _i70xb3ww.InvoiceSource.created,
       createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory Invoice({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    _isc.UuidValue? contactId,
    _i2o3cokk.InvoiceStatus? status,
    String? number,
    String? reference,
    required String currencyCode,
    required DateTime issueDate,
    DateTime? supplyDate,
    required DateTime dueDate,
    bool? taxInclusive,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    bool? taxRegistered,
    int? subtotalMinor,
    int? taxMinor,
    int? totalMinor,
    int? paidMinor,
    int? taxInTaxCurrencyMinor,
    String? taxCurrencyRate,
    DateTime? taxCurrencyRateDate,
    String? customerName,
    String? customerEmail,
    String? customerAddress,
    String? customerTaxNumber,
    String? notes,
    String? supplierName,
    String? supplierAddress,
    String? supplierTaxNumber,
    bool? remindersEnabled,
    int? remindersSent,
    DateTime? lastReminderAt,
    String? publicToken,
    String? pdfSha256,
    _i70xb3ww.InvoiceSource? source,
    String? sourceId,
    DateTime? issuedAt,
    DateTime? firstSentAt,
    DateTime? voidedAt,
    String? voidReason,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _InvoiceImpl;

  factory Invoice.fromJson(Map<String, dynamic> jsonSerialization) {
    return Invoice(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      contactId: jsonSerialization['contactId'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(
              jsonSerialization['contactId'],
            ),
      status: jsonSerialization['status'] == null
          ? null
          : _i2o3cokk.InvoiceStatus.fromJson(
              (jsonSerialization['status'] as String),
            ),
      number: jsonSerialization['number'] as String?,
      reference: jsonSerialization['reference'] as String?,
      currencyCode: jsonSerialization['currencyCode'] as String,
      issueDate: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['issueDate'],
      ),
      supplyDate: jsonSerialization['supplyDate'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['supplyDate'],
            ),
      dueDate: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['dueDate'],
      ),
      taxInclusive: jsonSerialization['taxInclusive'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['taxInclusive']),
      taxRounding: jsonSerialization['taxRounding'] == null
          ? null
          : _ixzp1aez.InvoiceTaxRoundingMethod.fromJson(
              (jsonSerialization['taxRounding'] as String),
            ),
      taxRegistered: jsonSerialization['taxRegistered'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['taxRegistered']),
      subtotalMinor: jsonSerialization['subtotalMinor'] as int?,
      taxMinor: jsonSerialization['taxMinor'] as int?,
      totalMinor: jsonSerialization['totalMinor'] as int?,
      paidMinor: jsonSerialization['paidMinor'] as int?,
      taxInTaxCurrencyMinor: jsonSerialization['taxInTaxCurrencyMinor'] as int?,
      taxCurrencyRate: jsonSerialization['taxCurrencyRate'] as String?,
      taxCurrencyRateDate: jsonSerialization['taxCurrencyRateDate'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['taxCurrencyRateDate'],
            ),
      customerName: jsonSerialization['customerName'] as String?,
      customerEmail: jsonSerialization['customerEmail'] as String?,
      customerAddress: jsonSerialization['customerAddress'] as String?,
      customerTaxNumber: jsonSerialization['customerTaxNumber'] as String?,
      notes: jsonSerialization['notes'] as String?,
      supplierName: jsonSerialization['supplierName'] as String?,
      supplierAddress: jsonSerialization['supplierAddress'] as String?,
      supplierTaxNumber: jsonSerialization['supplierTaxNumber'] as String?,
      remindersEnabled: jsonSerialization['remindersEnabled'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(
              jsonSerialization['remindersEnabled'],
            ),
      remindersSent: jsonSerialization['remindersSent'] as int?,
      lastReminderAt: jsonSerialization['lastReminderAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['lastReminderAt'],
            ),
      publicToken: jsonSerialization['publicToken'] as String?,
      pdfSha256: jsonSerialization['pdfSha256'] as String?,
      source: jsonSerialization['source'] == null
          ? null
          : _i70xb3ww.InvoiceSource.fromJson(
              (jsonSerialization['source'] as String),
            ),
      sourceId: jsonSerialization['sourceId'] as String?,
      issuedAt: jsonSerialization['issuedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['issuedAt']),
      firstSentAt: jsonSerialization['firstSentAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['firstSentAt'],
            ),
      voidedAt: jsonSerialization['voidedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['voidedAt']),
      voidReason: jsonSerialization['voidReason'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  /// The database id, set if the object has been inserted into the
  /// database or if it has been fetched from the database. Otherwise,
  /// the id will be null.
  _isc.UuidValue? id;

  _isc.UuidValue entityId;

  _isc.UuidValue? contactId;

  _i2o3cokk.InvoiceStatus status;

  /// Given at issue from the entity's series, or kept from an import.
  String? number;

  /// The customer's purchase order or another reference.
  String? reference;

  /// ISO 4217 currency the invoice is in.
  String currencyCode;

  /// Calendar dates in the entity's time zone, at UTC midnight.
  DateTime issueDate;

  /// The tax point, when it differs from the issue date.
  DateTime? supplyDate;

  DateTime dueDate;

  /// Whether unit prices include tax.
  bool taxInclusive;

  _ixzp1aez.InvoiceTaxRoundingMethod taxRounding;

  /// Copied from the profile at issue, so a later change to the business's
  /// registration never rewrites an old invoice.
  bool taxRegistered;

  int subtotalMinor;

  int taxMinor;

  int totalMinor;

  /// Sum of payments, kept in step with invoice_payment.
  int paidMinor;

  /// For a UK VAT invoice in another currency: the VAT in sterling, with the
  /// exact rate (sterling per one invoice unit), its date and source.
  int? taxInTaxCurrencyMinor;

  String? taxCurrencyRate;

  DateTime? taxCurrencyRateDate;

  /// Customer details as printed, copied from the contact.
  String? customerName;

  String? customerEmail;

  String? customerAddress;

  String? customerTaxNumber;

  /// Printed above the payment details.
  String? notes;

  /// Business details as printed, copied from the profile at issue.
  String? supplierName;

  String? supplierAddress;

  String? supplierTaxNumber;

  bool remindersEnabled;

  /// How many reminder steps have gone or been skipped.
  int remindersSent;

  DateTime? lastReminderAt;

  /// Random name for the customer's private link to the PDF.
  String? publicToken;

  String? pdfSha256;

  _i70xb3ww.InvoiceSource source;

  /// The invoice's id in the tool it was imported from.
  String? sourceId;

  DateTime? issuedAt;

  DateTime? firstSentAt;

  DateTime? voidedAt;

  String? voidReason;

  DateTime createdAt;

  DateTime updatedAt;

  /// Returns a shallow copy of this [Invoice]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  Invoice copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _isc.UuidValue? contactId = const _isc.$UndefinedUuidValue(),
    _i2o3cokk.InvoiceStatus? status,
    String? number,
    String? reference,
    String? currencyCode,
    DateTime? issueDate,
    DateTime? supplyDate = const _isc.$UndefinedDateTime(),
    DateTime? dueDate,
    bool? taxInclusive,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    bool? taxRegistered,
    int? subtotalMinor,
    int? taxMinor,
    int? totalMinor,
    int? paidMinor,
    int? taxInTaxCurrencyMinor,
    String? taxCurrencyRate,
    DateTime? taxCurrencyRateDate = const _isc.$UndefinedDateTime(),
    String? customerName,
    String? customerEmail,
    String? customerAddress,
    String? customerTaxNumber,
    String? notes,
    String? supplierName,
    String? supplierAddress,
    String? supplierTaxNumber,
    bool? remindersEnabled,
    int? remindersSent,
    DateTime? lastReminderAt = const _isc.$UndefinedDateTime(),
    String? publicToken,
    String? pdfSha256,
    _i70xb3ww.InvoiceSource? source,
    String? sourceId,
    DateTime? issuedAt = const _isc.$UndefinedDateTime(),
    DateTime? firstSentAt = const _isc.$UndefinedDateTime(),
    DateTime? voidedAt = const _isc.$UndefinedDateTime(),
    String? voidReason,
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'Invoice',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      if (contactId != null) 'contactId': contactId?.toJson(),
      'status': status.toJson(),
      if (number != null) 'number': number,
      if (reference != null) 'reference': reference,
      'currencyCode': currencyCode,
      'issueDate': issueDate.toJson(),
      if (supplyDate != null) 'supplyDate': supplyDate?.toJson(),
      'dueDate': dueDate.toJson(),
      'taxInclusive': taxInclusive,
      'taxRounding': taxRounding.toJson(),
      'taxRegistered': taxRegistered,
      'subtotalMinor': subtotalMinor,
      'taxMinor': taxMinor,
      'totalMinor': totalMinor,
      'paidMinor': paidMinor,
      if (taxInTaxCurrencyMinor != null)
        'taxInTaxCurrencyMinor': taxInTaxCurrencyMinor,
      if (taxCurrencyRate != null) 'taxCurrencyRate': taxCurrencyRate,
      if (taxCurrencyRateDate != null)
        'taxCurrencyRateDate': taxCurrencyRateDate?.toJson(),
      if (customerName != null) 'customerName': customerName,
      if (customerEmail != null) 'customerEmail': customerEmail,
      if (customerAddress != null) 'customerAddress': customerAddress,
      if (customerTaxNumber != null) 'customerTaxNumber': customerTaxNumber,
      if (notes != null) 'notes': notes,
      if (supplierName != null) 'supplierName': supplierName,
      if (supplierAddress != null) 'supplierAddress': supplierAddress,
      if (supplierTaxNumber != null) 'supplierTaxNumber': supplierTaxNumber,
      'remindersEnabled': remindersEnabled,
      'remindersSent': remindersSent,
      if (lastReminderAt != null) 'lastReminderAt': lastReminderAt?.toJson(),
      if (publicToken != null) 'publicToken': publicToken,
      if (pdfSha256 != null) 'pdfSha256': pdfSha256,
      'source': source.toJson(),
      if (sourceId != null) 'sourceId': sourceId,
      if (issuedAt != null) 'issuedAt': issuedAt?.toJson(),
      if (firstSentAt != null) 'firstSentAt': firstSentAt?.toJson(),
      if (voidedAt != null) 'voidedAt': voidedAt?.toJson(),
      if (voidReason != null) 'voidReason': voidReason,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'Invoice',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      if (contactId != null) 'contactId': contactId?.toJson(),
      'status': status.toJson(),
      if (number != null) 'number': number,
      if (reference != null) 'reference': reference,
      'currencyCode': currencyCode,
      'issueDate': issueDate.toJson(),
      if (supplyDate != null) 'supplyDate': supplyDate?.toJson(),
      'dueDate': dueDate.toJson(),
      'taxInclusive': taxInclusive,
      'taxRounding': taxRounding.toJson(),
      'taxRegistered': taxRegistered,
      'subtotalMinor': subtotalMinor,
      'taxMinor': taxMinor,
      'totalMinor': totalMinor,
      'paidMinor': paidMinor,
      if (taxInTaxCurrencyMinor != null)
        'taxInTaxCurrencyMinor': taxInTaxCurrencyMinor,
      if (taxCurrencyRate != null) 'taxCurrencyRate': taxCurrencyRate,
      if (taxCurrencyRateDate != null)
        'taxCurrencyRateDate': taxCurrencyRateDate?.toJson(),
      if (customerName != null) 'customerName': customerName,
      if (customerEmail != null) 'customerEmail': customerEmail,
      if (customerAddress != null) 'customerAddress': customerAddress,
      if (customerTaxNumber != null) 'customerTaxNumber': customerTaxNumber,
      if (notes != null) 'notes': notes,
      if (supplierName != null) 'supplierName': supplierName,
      if (supplierAddress != null) 'supplierAddress': supplierAddress,
      if (supplierTaxNumber != null) 'supplierTaxNumber': supplierTaxNumber,
      'remindersEnabled': remindersEnabled,
      'remindersSent': remindersSent,
      if (lastReminderAt != null) 'lastReminderAt': lastReminderAt?.toJson(),
      if (publicToken != null) 'publicToken': publicToken,
      if (pdfSha256 != null) 'pdfSha256': pdfSha256,
      'source': source.toJson(),
      if (sourceId != null) 'sourceId': sourceId,
      if (issuedAt != null) 'issuedAt': issuedAt?.toJson(),
      if (firstSentAt != null) 'firstSentAt': firstSentAt?.toJson(),
      if (voidedAt != null) 'voidedAt': voidedAt?.toJson(),
      if (voidReason != null) 'voidReason': voidReason,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoiceImpl extends Invoice {
  _InvoiceImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    _isc.UuidValue? contactId,
    _i2o3cokk.InvoiceStatus? status,
    String? number,
    String? reference,
    required String currencyCode,
    required DateTime issueDate,
    DateTime? supplyDate,
    required DateTime dueDate,
    bool? taxInclusive,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    bool? taxRegistered,
    int? subtotalMinor,
    int? taxMinor,
    int? totalMinor,
    int? paidMinor,
    int? taxInTaxCurrencyMinor,
    String? taxCurrencyRate,
    DateTime? taxCurrencyRateDate,
    String? customerName,
    String? customerEmail,
    String? customerAddress,
    String? customerTaxNumber,
    String? notes,
    String? supplierName,
    String? supplierAddress,
    String? supplierTaxNumber,
    bool? remindersEnabled,
    int? remindersSent,
    DateTime? lastReminderAt,
    String? publicToken,
    String? pdfSha256,
    _i70xb3ww.InvoiceSource? source,
    String? sourceId,
    DateTime? issuedAt,
    DateTime? firstSentAt,
    DateTime? voidedAt,
    String? voidReason,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         contactId: contactId,
         status: status,
         number: number,
         reference: reference,
         currencyCode: currencyCode,
         issueDate: issueDate,
         supplyDate: supplyDate,
         dueDate: dueDate,
         taxInclusive: taxInclusive,
         taxRounding: taxRounding,
         taxRegistered: taxRegistered,
         subtotalMinor: subtotalMinor,
         taxMinor: taxMinor,
         totalMinor: totalMinor,
         paidMinor: paidMinor,
         taxInTaxCurrencyMinor: taxInTaxCurrencyMinor,
         taxCurrencyRate: taxCurrencyRate,
         taxCurrencyRateDate: taxCurrencyRateDate,
         customerName: customerName,
         customerEmail: customerEmail,
         customerAddress: customerAddress,
         customerTaxNumber: customerTaxNumber,
         notes: notes,
         supplierName: supplierName,
         supplierAddress: supplierAddress,
         supplierTaxNumber: supplierTaxNumber,
         remindersEnabled: remindersEnabled,
         remindersSent: remindersSent,
         lastReminderAt: lastReminderAt,
         publicToken: publicToken,
         pdfSha256: pdfSha256,
         source: source,
         sourceId: sourceId,
         issuedAt: issuedAt,
         firstSentAt: firstSentAt,
         voidedAt: voidedAt,
         voidReason: voidReason,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [Invoice]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  Invoice copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _isc.UuidValue? contactId = const _isc.$UndefinedUuidValue(),
    _i2o3cokk.InvoiceStatus? status,
    Object? number = _Undefined,
    Object? reference = _Undefined,
    String? currencyCode,
    DateTime? issueDate,
    DateTime? supplyDate = const _isc.$UndefinedDateTime(),
    DateTime? dueDate,
    bool? taxInclusive,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    bool? taxRegistered,
    int? subtotalMinor,
    int? taxMinor,
    int? totalMinor,
    int? paidMinor,
    Object? taxInTaxCurrencyMinor = _Undefined,
    Object? taxCurrencyRate = _Undefined,
    DateTime? taxCurrencyRateDate = const _isc.$UndefinedDateTime(),
    Object? customerName = _Undefined,
    Object? customerEmail = _Undefined,
    Object? customerAddress = _Undefined,
    Object? customerTaxNumber = _Undefined,
    Object? notes = _Undefined,
    Object? supplierName = _Undefined,
    Object? supplierAddress = _Undefined,
    Object? supplierTaxNumber = _Undefined,
    bool? remindersEnabled,
    int? remindersSent,
    DateTime? lastReminderAt = const _isc.$UndefinedDateTime(),
    Object? publicToken = _Undefined,
    Object? pdfSha256 = _Undefined,
    _i70xb3ww.InvoiceSource? source,
    Object? sourceId = _Undefined,
    DateTime? issuedAt = const _isc.$UndefinedDateTime(),
    DateTime? firstSentAt = const _isc.$UndefinedDateTime(),
    DateTime? voidedAt = const _isc.$UndefinedDateTime(),
    Object? voidReason = _Undefined,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return Invoice(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      contactId: contactId is _isc.UndefinedSentinel
          ? this.contactId
          : contactId,
      status: status ?? this.status,
      number: number is String? ? number : this.number,
      reference: reference is String? ? reference : this.reference,
      currencyCode: currencyCode ?? this.currencyCode,
      issueDate: issueDate ?? this.issueDate,
      supplyDate: supplyDate is _isc.UndefinedSentinel
          ? this.supplyDate
          : supplyDate,
      dueDate: dueDate ?? this.dueDate,
      taxInclusive: taxInclusive ?? this.taxInclusive,
      taxRounding: taxRounding ?? this.taxRounding,
      taxRegistered: taxRegistered ?? this.taxRegistered,
      subtotalMinor: subtotalMinor ?? this.subtotalMinor,
      taxMinor: taxMinor ?? this.taxMinor,
      totalMinor: totalMinor ?? this.totalMinor,
      paidMinor: paidMinor ?? this.paidMinor,
      taxInTaxCurrencyMinor: taxInTaxCurrencyMinor is int?
          ? taxInTaxCurrencyMinor
          : this.taxInTaxCurrencyMinor,
      taxCurrencyRate: taxCurrencyRate is String?
          ? taxCurrencyRate
          : this.taxCurrencyRate,
      taxCurrencyRateDate: taxCurrencyRateDate is _isc.UndefinedSentinel
          ? this.taxCurrencyRateDate
          : taxCurrencyRateDate,
      customerName: customerName is String? ? customerName : this.customerName,
      customerEmail: customerEmail is String?
          ? customerEmail
          : this.customerEmail,
      customerAddress: customerAddress is String?
          ? customerAddress
          : this.customerAddress,
      customerTaxNumber: customerTaxNumber is String?
          ? customerTaxNumber
          : this.customerTaxNumber,
      notes: notes is String? ? notes : this.notes,
      supplierName: supplierName is String? ? supplierName : this.supplierName,
      supplierAddress: supplierAddress is String?
          ? supplierAddress
          : this.supplierAddress,
      supplierTaxNumber: supplierTaxNumber is String?
          ? supplierTaxNumber
          : this.supplierTaxNumber,
      remindersEnabled: remindersEnabled ?? this.remindersEnabled,
      remindersSent: remindersSent ?? this.remindersSent,
      lastReminderAt: lastReminderAt is _isc.UndefinedSentinel
          ? this.lastReminderAt
          : lastReminderAt,
      publicToken: publicToken is String? ? publicToken : this.publicToken,
      pdfSha256: pdfSha256 is String? ? pdfSha256 : this.pdfSha256,
      source: source ?? this.source,
      sourceId: sourceId is String? ? sourceId : this.sourceId,
      issuedAt: issuedAt is _isc.UndefinedSentinel ? this.issuedAt : issuedAt,
      firstSentAt: firstSentAt is _isc.UndefinedSentinel
          ? this.firstSentAt
          : firstSentAt,
      voidedAt: voidedAt is _isc.UndefinedSentinel ? this.voidedAt : voidedAt,
      voidReason: voidReason is String? ? voidReason : this.voidReason,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}
