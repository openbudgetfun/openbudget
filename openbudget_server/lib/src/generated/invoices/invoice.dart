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
import 'dart:async' as _ida;

import 'package:serverpod/serverpod.dart' as _is;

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
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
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
    this.pdfPath,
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
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    _is.UuidValue? contactId,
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
    String? pdfPath,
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
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      contactId: jsonSerialization['contactId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['contactId']),
      status: jsonSerialization['status'] == null
          ? null
          : _i2o3cokk.InvoiceStatus.fromJson(
              (jsonSerialization['status'] as String),
            ),
      number: jsonSerialization['number'] as String?,
      reference: jsonSerialization['reference'] as String?,
      currencyCode: jsonSerialization['currencyCode'] as String,
      issueDate: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['issueDate'],
      ),
      supplyDate: jsonSerialization['supplyDate'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['supplyDate']),
      dueDate: _is.DateTimeJsonExtension.fromJson(jsonSerialization['dueDate']),
      taxInclusive: jsonSerialization['taxInclusive'] == null
          ? null
          : _is.BoolJsonExtension.fromJson(jsonSerialization['taxInclusive']),
      taxRounding: jsonSerialization['taxRounding'] == null
          ? null
          : _ixzp1aez.InvoiceTaxRoundingMethod.fromJson(
              (jsonSerialization['taxRounding'] as String),
            ),
      taxRegistered: jsonSerialization['taxRegistered'] == null
          ? null
          : _is.BoolJsonExtension.fromJson(jsonSerialization['taxRegistered']),
      subtotalMinor: jsonSerialization['subtotalMinor'] as int?,
      taxMinor: jsonSerialization['taxMinor'] as int?,
      totalMinor: jsonSerialization['totalMinor'] as int?,
      paidMinor: jsonSerialization['paidMinor'] as int?,
      taxInTaxCurrencyMinor: jsonSerialization['taxInTaxCurrencyMinor'] as int?,
      taxCurrencyRate: jsonSerialization['taxCurrencyRate'] as String?,
      taxCurrencyRateDate: jsonSerialization['taxCurrencyRateDate'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(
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
          : _is.BoolJsonExtension.fromJson(
              jsonSerialization['remindersEnabled'],
            ),
      remindersSent: jsonSerialization['remindersSent'] as int?,
      lastReminderAt: jsonSerialization['lastReminderAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(
              jsonSerialization['lastReminderAt'],
            ),
      publicToken: jsonSerialization['publicToken'] as String?,
      pdfPath: jsonSerialization['pdfPath'] as String?,
      pdfSha256: jsonSerialization['pdfSha256'] as String?,
      source: jsonSerialization['source'] == null
          ? null
          : _i70xb3ww.InvoiceSource.fromJson(
              (jsonSerialization['source'] as String),
            ),
      sourceId: jsonSerialization['sourceId'] as String?,
      issuedAt: jsonSerialization['issuedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['issuedAt']),
      firstSentAt: jsonSerialization['firstSentAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(
              jsonSerialization['firstSentAt'],
            ),
      voidedAt: jsonSerialization['voidedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['voidedAt']),
      voidReason: jsonSerialization['voidReason'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  static final t = InvoiceTable();

  static const db = InvoiceRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  _is.UuidValue? contactId;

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

  /// Private storage path and SHA-256 of the issued PDF.
  String? pdfPath;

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

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [Invoice]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  Invoice copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? contactId = const _is.$UndefinedUuidValue(),
    _i2o3cokk.InvoiceStatus? status,
    String? number,
    String? reference,
    String? currencyCode,
    DateTime? issueDate,
    DateTime? supplyDate = const _is.$UndefinedDateTime(),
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
    DateTime? taxCurrencyRateDate = const _is.$UndefinedDateTime(),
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
    DateTime? lastReminderAt = const _is.$UndefinedDateTime(),
    String? publicToken,
    String? pdfPath,
    String? pdfSha256,
    _i70xb3ww.InvoiceSource? source,
    String? sourceId,
    DateTime? issuedAt = const _is.$UndefinedDateTime(),
    DateTime? firstSentAt = const _is.$UndefinedDateTime(),
    DateTime? voidedAt = const _is.$UndefinedDateTime(),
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
      if (pdfPath != null) 'pdfPath': pdfPath,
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

  static InvoiceInclude include() {
    return InvoiceInclude._();
  }

  static InvoiceIncludeList includeList({
    _is.WhereExpressionBuilder<InvoiceTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceTable>? orderBy,
    _is.OrderByListBuilder<InvoiceTable>? orderByList,
    InvoiceInclude? include,
  }) {
    return InvoiceIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(Invoice.t),
      orderByList: orderByList?.call(Invoice.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoiceImpl extends Invoice {
  _InvoiceImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    _is.UuidValue? contactId,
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
    String? pdfPath,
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
         pdfPath: pdfPath,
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
  @_is.useResult
  @override
  Invoice copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? contactId = const _is.$UndefinedUuidValue(),
    _i2o3cokk.InvoiceStatus? status,
    Object? number = _Undefined,
    Object? reference = _Undefined,
    String? currencyCode,
    DateTime? issueDate,
    DateTime? supplyDate = const _is.$UndefinedDateTime(),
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
    DateTime? taxCurrencyRateDate = const _is.$UndefinedDateTime(),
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
    DateTime? lastReminderAt = const _is.$UndefinedDateTime(),
    Object? publicToken = _Undefined,
    Object? pdfPath = _Undefined,
    Object? pdfSha256 = _Undefined,
    _i70xb3ww.InvoiceSource? source,
    Object? sourceId = _Undefined,
    DateTime? issuedAt = const _is.$UndefinedDateTime(),
    DateTime? firstSentAt = const _is.$UndefinedDateTime(),
    DateTime? voidedAt = const _is.$UndefinedDateTime(),
    Object? voidReason = _Undefined,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return Invoice(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      contactId: contactId is _is.UndefinedSentinel
          ? this.contactId
          : contactId,
      status: status ?? this.status,
      number: number is String? ? number : this.number,
      reference: reference is String? ? reference : this.reference,
      currencyCode: currencyCode ?? this.currencyCode,
      issueDate: issueDate ?? this.issueDate,
      supplyDate: supplyDate is _is.UndefinedSentinel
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
      taxCurrencyRateDate: taxCurrencyRateDate is _is.UndefinedSentinel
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
      lastReminderAt: lastReminderAt is _is.UndefinedSentinel
          ? this.lastReminderAt
          : lastReminderAt,
      publicToken: publicToken is String? ? publicToken : this.publicToken,
      pdfPath: pdfPath is String? ? pdfPath : this.pdfPath,
      pdfSha256: pdfSha256 is String? ? pdfSha256 : this.pdfSha256,
      source: source ?? this.source,
      sourceId: sourceId is String? ? sourceId : this.sourceId,
      issuedAt: issuedAt is _is.UndefinedSentinel ? this.issuedAt : issuedAt,
      firstSentAt: firstSentAt is _is.UndefinedSentinel
          ? this.firstSentAt
          : firstSentAt,
      voidedAt: voidedAt is _is.UndefinedSentinel ? this.voidedAt : voidedAt,
      voidReason: voidReason is String? ? voidReason : this.voidReason,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}

class InvoiceUpdateTable extends _is.UpdateTable<InvoiceTable> {
  InvoiceUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> contactId(
    _is.UuidValue? value,
  ) => _is.ColumnValue(
    table.contactId,
    value,
  );

  _is.ColumnValue<_i2o3cokk.InvoiceStatus, _i2o3cokk.InvoiceStatus> status(
    _i2o3cokk.InvoiceStatus value,
  ) => _is.ColumnValue(
    table.status,
    value,
  );

  _is.ColumnValue<String, String> number(String? value) => _is.ColumnValue(
    table.number,
    value,
  );

  _is.ColumnValue<String, String> reference(String? value) => _is.ColumnValue(
    table.reference,
    value,
  );

  _is.ColumnValue<String, String> currencyCode(String value) => _is.ColumnValue(
    table.currencyCode,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> issueDate(DateTime value) =>
      _is.ColumnValue(
        table.issueDate,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> supplyDate(DateTime? value) =>
      _is.ColumnValue(
        table.supplyDate,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> dueDate(DateTime value) =>
      _is.ColumnValue(
        table.dueDate,
        value,
      );

  _is.ColumnValue<bool, bool> taxInclusive(bool value) => _is.ColumnValue(
    table.taxInclusive,
    value,
  );

  _is.ColumnValue<
    _ixzp1aez.InvoiceTaxRoundingMethod,
    _ixzp1aez.InvoiceTaxRoundingMethod
  >
  taxRounding(_ixzp1aez.InvoiceTaxRoundingMethod value) => _is.ColumnValue(
    table.taxRounding,
    value,
  );

  _is.ColumnValue<bool, bool> taxRegistered(bool value) => _is.ColumnValue(
    table.taxRegistered,
    value,
  );

  _is.ColumnValue<int, int> subtotalMinor(int value) => _is.ColumnValue(
    table.subtotalMinor,
    value,
  );

  _is.ColumnValue<int, int> taxMinor(int value) => _is.ColumnValue(
    table.taxMinor,
    value,
  );

  _is.ColumnValue<int, int> totalMinor(int value) => _is.ColumnValue(
    table.totalMinor,
    value,
  );

  _is.ColumnValue<int, int> paidMinor(int value) => _is.ColumnValue(
    table.paidMinor,
    value,
  );

  _is.ColumnValue<int, int> taxInTaxCurrencyMinor(int? value) =>
      _is.ColumnValue(
        table.taxInTaxCurrencyMinor,
        value,
      );

  _is.ColumnValue<String, String> taxCurrencyRate(String? value) =>
      _is.ColumnValue(
        table.taxCurrencyRate,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> taxCurrencyRateDate(DateTime? value) =>
      _is.ColumnValue(
        table.taxCurrencyRateDate,
        value,
      );

  _is.ColumnValue<String, String> customerName(String? value) =>
      _is.ColumnValue(
        table.customerName,
        value,
      );

  _is.ColumnValue<String, String> customerEmail(String? value) =>
      _is.ColumnValue(
        table.customerEmail,
        value,
      );

  _is.ColumnValue<String, String> customerAddress(String? value) =>
      _is.ColumnValue(
        table.customerAddress,
        value,
      );

  _is.ColumnValue<String, String> customerTaxNumber(String? value) =>
      _is.ColumnValue(
        table.customerTaxNumber,
        value,
      );

  _is.ColumnValue<String, String> notes(String? value) => _is.ColumnValue(
    table.notes,
    value,
  );

  _is.ColumnValue<String, String> supplierName(String? value) =>
      _is.ColumnValue(
        table.supplierName,
        value,
      );

  _is.ColumnValue<String, String> supplierAddress(String? value) =>
      _is.ColumnValue(
        table.supplierAddress,
        value,
      );

  _is.ColumnValue<String, String> supplierTaxNumber(String? value) =>
      _is.ColumnValue(
        table.supplierTaxNumber,
        value,
      );

  _is.ColumnValue<bool, bool> remindersEnabled(bool value) => _is.ColumnValue(
    table.remindersEnabled,
    value,
  );

  _is.ColumnValue<int, int> remindersSent(int value) => _is.ColumnValue(
    table.remindersSent,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> lastReminderAt(DateTime? value) =>
      _is.ColumnValue(
        table.lastReminderAt,
        value,
      );

  _is.ColumnValue<String, String> publicToken(String? value) => _is.ColumnValue(
    table.publicToken,
    value,
  );

  _is.ColumnValue<String, String> pdfPath(String? value) => _is.ColumnValue(
    table.pdfPath,
    value,
  );

  _is.ColumnValue<String, String> pdfSha256(String? value) => _is.ColumnValue(
    table.pdfSha256,
    value,
  );

  _is.ColumnValue<_i70xb3ww.InvoiceSource, _i70xb3ww.InvoiceSource> source(
    _i70xb3ww.InvoiceSource value,
  ) => _is.ColumnValue(
    table.source,
    value,
  );

  _is.ColumnValue<String, String> sourceId(String? value) => _is.ColumnValue(
    table.sourceId,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> issuedAt(DateTime? value) =>
      _is.ColumnValue(
        table.issuedAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> firstSentAt(DateTime? value) =>
      _is.ColumnValue(
        table.firstSentAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> voidedAt(DateTime? value) =>
      _is.ColumnValue(
        table.voidedAt,
        value,
      );

  _is.ColumnValue<String, String> voidReason(String? value) => _is.ColumnValue(
    table.voidReason,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> updatedAt(DateTime value) =>
      _is.ColumnValue(
        table.updatedAt,
        value,
      );
}

class InvoiceTable extends _is.Table<_is.UuidValue?> {
  InvoiceTable({super.tableRelation}) : super(tableName: 'invoice') {
    updateTable = InvoiceUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    contactId = _is.ColumnUuid(
      'contactId',
      this,
    );
    status = _is.ColumnEnum(
      'status',
      this,
      _is.EnumSerialization.byName,
      hasDefault: true,
    );
    number = _is.ColumnString(
      'number',
      this,
    );
    reference = _is.ColumnString(
      'reference',
      this,
    );
    currencyCode = _is.ColumnString(
      'currencyCode',
      this,
    );
    issueDate = _is.ColumnDateTime(
      'issueDate',
      this,
    );
    supplyDate = _is.ColumnDateTime(
      'supplyDate',
      this,
    );
    dueDate = _is.ColumnDateTime(
      'dueDate',
      this,
    );
    taxInclusive = _is.ColumnBool(
      'taxInclusive',
      this,
      hasDefault: true,
    );
    taxRounding = _is.ColumnEnum(
      'taxRounding',
      this,
      _is.EnumSerialization.byName,
      hasDefault: true,
    );
    taxRegistered = _is.ColumnBool(
      'taxRegistered',
      this,
      hasDefault: true,
    );
    subtotalMinor = _is.ColumnInt(
      'subtotalMinor',
      this,
      hasDefault: true,
    );
    taxMinor = _is.ColumnInt(
      'taxMinor',
      this,
      hasDefault: true,
    );
    totalMinor = _is.ColumnInt(
      'totalMinor',
      this,
      hasDefault: true,
    );
    paidMinor = _is.ColumnInt(
      'paidMinor',
      this,
      hasDefault: true,
    );
    taxInTaxCurrencyMinor = _is.ColumnInt(
      'taxInTaxCurrencyMinor',
      this,
    );
    taxCurrencyRate = _is.ColumnString(
      'taxCurrencyRate',
      this,
    );
    taxCurrencyRateDate = _is.ColumnDateTime(
      'taxCurrencyRateDate',
      this,
    );
    customerName = _is.ColumnString(
      'customerName',
      this,
    );
    customerEmail = _is.ColumnString(
      'customerEmail',
      this,
    );
    customerAddress = _is.ColumnString(
      'customerAddress',
      this,
    );
    customerTaxNumber = _is.ColumnString(
      'customerTaxNumber',
      this,
    );
    notes = _is.ColumnString(
      'notes',
      this,
    );
    supplierName = _is.ColumnString(
      'supplierName',
      this,
    );
    supplierAddress = _is.ColumnString(
      'supplierAddress',
      this,
    );
    supplierTaxNumber = _is.ColumnString(
      'supplierTaxNumber',
      this,
    );
    remindersEnabled = _is.ColumnBool(
      'remindersEnabled',
      this,
      hasDefault: true,
    );
    remindersSent = _is.ColumnInt(
      'remindersSent',
      this,
      hasDefault: true,
    );
    lastReminderAt = _is.ColumnDateTime(
      'lastReminderAt',
      this,
    );
    publicToken = _is.ColumnString(
      'publicToken',
      this,
    );
    pdfPath = _is.ColumnString(
      'pdfPath',
      this,
    );
    pdfSha256 = _is.ColumnString(
      'pdfSha256',
      this,
    );
    source = _is.ColumnEnum(
      'source',
      this,
      _is.EnumSerialization.byName,
      hasDefault: true,
    );
    sourceId = _is.ColumnString(
      'sourceId',
      this,
    );
    issuedAt = _is.ColumnDateTime(
      'issuedAt',
      this,
    );
    firstSentAt = _is.ColumnDateTime(
      'firstSentAt',
      this,
    );
    voidedAt = _is.ColumnDateTime(
      'voidedAt',
      this,
    );
    voidReason = _is.ColumnString(
      'voidReason',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
    updatedAt = _is.ColumnDateTime(
      'updatedAt',
      this,
      hasDefault: true,
    );
  }

  late final InvoiceUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  late final _is.ColumnUuid contactId;

  late final _is.ColumnEnum<_i2o3cokk.InvoiceStatus> status;

  /// Given at issue from the entity's series, or kept from an import.
  late final _is.ColumnString number;

  /// The customer's purchase order or another reference.
  late final _is.ColumnString reference;

  /// ISO 4217 currency the invoice is in.
  late final _is.ColumnString currencyCode;

  /// Calendar dates in the entity's time zone, at UTC midnight.
  late final _is.ColumnDateTime issueDate;

  /// The tax point, when it differs from the issue date.
  late final _is.ColumnDateTime supplyDate;

  late final _is.ColumnDateTime dueDate;

  /// Whether unit prices include tax.
  late final _is.ColumnBool taxInclusive;

  late final _is.ColumnEnum<_ixzp1aez.InvoiceTaxRoundingMethod> taxRounding;

  /// Copied from the profile at issue, so a later change to the business's
  /// registration never rewrites an old invoice.
  late final _is.ColumnBool taxRegistered;

  late final _is.ColumnInt subtotalMinor;

  late final _is.ColumnInt taxMinor;

  late final _is.ColumnInt totalMinor;

  /// Sum of payments, kept in step with invoice_payment.
  late final _is.ColumnInt paidMinor;

  /// For a UK VAT invoice in another currency: the VAT in sterling, with the
  /// exact rate (sterling per one invoice unit), its date and source.
  late final _is.ColumnInt taxInTaxCurrencyMinor;

  late final _is.ColumnString taxCurrencyRate;

  late final _is.ColumnDateTime taxCurrencyRateDate;

  /// Customer details as printed, copied from the contact.
  late final _is.ColumnString customerName;

  late final _is.ColumnString customerEmail;

  late final _is.ColumnString customerAddress;

  late final _is.ColumnString customerTaxNumber;

  /// Printed above the payment details.
  late final _is.ColumnString notes;

  /// Business details as printed, copied from the profile at issue.
  late final _is.ColumnString supplierName;

  late final _is.ColumnString supplierAddress;

  late final _is.ColumnString supplierTaxNumber;

  late final _is.ColumnBool remindersEnabled;

  /// How many reminder steps have gone or been skipped.
  late final _is.ColumnInt remindersSent;

  late final _is.ColumnDateTime lastReminderAt;

  /// Random name for the customer's private link to the PDF.
  late final _is.ColumnString publicToken;

  /// Private storage path and SHA-256 of the issued PDF.
  late final _is.ColumnString pdfPath;

  late final _is.ColumnString pdfSha256;

  late final _is.ColumnEnum<_i70xb3ww.InvoiceSource> source;

  /// The invoice's id in the tool it was imported from.
  late final _is.ColumnString sourceId;

  late final _is.ColumnDateTime issuedAt;

  late final _is.ColumnDateTime firstSentAt;

  late final _is.ColumnDateTime voidedAt;

  late final _is.ColumnString voidReason;

  late final _is.ColumnDateTime createdAt;

  late final _is.ColumnDateTime updatedAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    contactId,
    status,
    number,
    reference,
    currencyCode,
    issueDate,
    supplyDate,
    dueDate,
    taxInclusive,
    taxRounding,
    taxRegistered,
    subtotalMinor,
    taxMinor,
    totalMinor,
    paidMinor,
    taxInTaxCurrencyMinor,
    taxCurrencyRate,
    taxCurrencyRateDate,
    customerName,
    customerEmail,
    customerAddress,
    customerTaxNumber,
    notes,
    supplierName,
    supplierAddress,
    supplierTaxNumber,
    remindersEnabled,
    remindersSent,
    lastReminderAt,
    publicToken,
    pdfPath,
    pdfSha256,
    source,
    sourceId,
    issuedAt,
    firstSentAt,
    voidedAt,
    voidReason,
    createdAt,
    updatedAt,
  ];
}

class InvoiceInclude extends _is.IncludeObject {
  InvoiceInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => Invoice.t;
}

class InvoiceIncludeList extends _is.IncludeList {
  InvoiceIncludeList._({
    _is.WhereExpressionBuilder<InvoiceTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(Invoice.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => Invoice.t;
}

class InvoiceRepository {
  const InvoiceRepository._();

  /// Returns a list of [Invoice]s matching the given query parameters.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order of the items use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// The maximum number of items can be set by [limit]. If no limit is set,
  /// all items matching the query will be returned.
  ///
  /// [offset] defines how many items to skip, after which [limit] (or all)
  /// items are read from the database.
  ///
  /// ```dart
  /// var persons = await Persons.db.find(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.firstName,
  ///   limit: 100,
  /// );
  /// ```
  Future<List<Invoice>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceTable>? orderBy,
    _is.OrderByListBuilder<InvoiceTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<Invoice>(
      where: where?.call(Invoice.t),
      orderBy: orderBy?.call(Invoice.t),
      orderByList: orderByList?.call(Invoice.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [Invoice]s matching the given query parameters every time the
  /// source tables are modified.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order of the items use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// The maximum number of items can be set by [limit]. If no limit is set,
  /// all items matching the query will be returned.
  ///
  /// [offset] defines how many items to skip, after which [limit] (or all)
  /// items are read from the database.
  ///
  /// Use [throttle] to specify the minimum interval between queries. It can
  /// also be set to `null`, in which case the stream will only be throttled
  /// when its subscription is paused.
  ///
  /// Source tables are collected from the queried table, [where], [orderBy],
  /// [orderByList], and the [include] graph. [alsoTriggerOnTables] is added
  /// to that set. Pass [Table] instances such as `Invoice.t`.
  ///
  /// Raw [Expression] SQL is not inspected. Tables referenced only in raw
  /// SQL must be passed via [alsoTriggerOnTables].
  ///
  /// The stream always reads committed state and never joins an ambient
  /// [Transaction]. Emissions for a write fire after that write commits.
  ///
  /// Currently only supported on SQLite. Calling this method on PostgreSQL
  /// throws an [UnsupportedError].
  ///
  /// ```dart
  /// var subscription = Persons.db.watch(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.firstName,
  ///   limit: 100,
  /// ).listen((persons) {
  ///   // Handle the latest matching rows.
  /// });
  /// ```
  _ida.Stream<List<Invoice>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceTable>? orderBy,
    _is.OrderByListBuilder<InvoiceTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<Invoice>(
      where: where?.call(Invoice.t),
      orderBy: orderBy?.call(Invoice.t),
      orderByList: orderByList?.call(Invoice.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [Invoice] matching the given query parameters.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// [offset] defines how many items to skip, after which the next one will be picked.
  ///
  /// ```dart
  /// var youngestPerson = await Persons.db.findFirstRow(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.age,
  /// );
  /// ```
  Future<Invoice?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceTable>? where,
    int? offset,
    _is.OrderByBuilder<InvoiceTable>? orderBy,
    _is.OrderByListBuilder<InvoiceTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<Invoice>(
      where: where?.call(Invoice.t),
      orderBy: orderBy?.call(Invoice.t),
      orderByList: orderByList?.call(Invoice.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [Invoice] by its [id] or null if no such row exists.
  Future<Invoice?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<Invoice>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [Invoice]s in the list and returns the inserted rows.
  ///
  /// The returned [Invoice]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// insert, none of the rows will be inserted.
  ///
  /// If [ignoreConflicts] is set to `true`, rows that conflict with existing
  /// rows are silently skipped, and only the successfully inserted rows are
  /// returned.
  ///
  /// If [noReturn] is set to `true`, the inserted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Invoice>> insert(
    _is.DatabaseSession session,
    List<Invoice> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<Invoice>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [Invoice] and returns the inserted row.
  ///
  /// The returned [Invoice] will have its `id` field set.
  Future<Invoice> insertRow(
    _is.DatabaseSession session,
    Invoice row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<Invoice>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [Invoice]s in the list and returns the resulting rows.
  ///
  /// If a row conflicts on the given [conflictColumns], the existing row is
  /// updated with the new values. Otherwise, a new row is inserted.
  ///
  /// If [updateColumns] is provided, only those columns will be updated on
  /// conflict. If null, all non-conflict, non-id columns are updated.
  ///
  /// If [updateWhere] is provided, the update only applies to rows matching the
  /// given expression. Conflicting rows that don't match are skipped and not
  /// returned, so the resulting list may be shorter than [rows].
  ///
  /// The returned [Invoice]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Invoice>> upsert(
    _is.DatabaseSession session,
    List<Invoice> rows, {
    required _is.ColumnSelections<InvoiceTable> conflictColumns,
    _is.ColumnSelections<InvoiceTable>? updateColumns,
    _is.WhereExpressionBuilder<InvoiceTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<Invoice>(
      rows,
      conflictColumns: conflictColumns(Invoice.t),
      updateColumns: updateColumns?.call(Invoice.t),
      updateWhere: updateWhere?.call(Invoice.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [Invoice] and returns the resulting row.
  ///
  /// If the row conflicts on the given [conflictColumns], the existing row is
  /// updated. Otherwise, a new row is inserted.
  ///
  /// If [updateColumns] is provided, only those columns will be updated on
  /// conflict. If null, all non-conflict, non-id columns are updated.
  ///
  /// If [updateWhere] is provided, the update only applies when the existing
  /// row matches the expression. Returns `null` if no row was affected — for
  /// example when [updateWhere] does not match the conflicting row.
  ///
  /// The returned [Invoice] will have its `id` field set.
  Future<Invoice?> upsertRow(
    _is.DatabaseSession session,
    Invoice row, {
    required _is.ColumnSelections<InvoiceTable> conflictColumns,
    _is.ColumnSelections<InvoiceTable>? updateColumns,
    _is.WhereExpressionBuilder<InvoiceTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<Invoice>(
      row,
      conflictColumns: conflictColumns(Invoice.t),
      updateColumns: updateColumns?.call(Invoice.t),
      updateWhere: updateWhere?.call(Invoice.t),
      transaction: transaction,
    );
  }

  /// Updates all [Invoice]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Invoice>> update(
    _is.DatabaseSession session,
    List<Invoice> rows, {
    _is.ColumnSelections<InvoiceTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<Invoice>(
      rows,
      columns: columns?.call(Invoice.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [Invoice]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<Invoice> updateRow(
    _is.DatabaseSession session,
    Invoice row, {
    _is.ColumnSelections<InvoiceTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<Invoice>(
      row,
      columns: columns?.call(Invoice.t),
      transaction: transaction,
    );
  }

  /// Updates a single [Invoice] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<Invoice?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<InvoiceUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<Invoice>(
      id,
      columnValues: columnValues(Invoice.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [Invoice]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Invoice>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<InvoiceUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<InvoiceTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceTable>? orderBy,
    _is.OrderByListBuilder<InvoiceTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<Invoice>(
      columnValues: columnValues(Invoice.t.updateTable),
      where: where(Invoice.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(Invoice.t),
      orderByList: orderByList?.call(Invoice.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [Invoice]s in the list and returns the deleted rows.
  ///
  /// To specify the order of the returned rows use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// This is an atomic operation, meaning that if one of the rows fail to
  /// be deleted, none of the rows will be deleted.
  ///
  /// If [noReturn] is set to `true`, the deleted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Invoice>> delete(
    _is.DatabaseSession session,
    List<Invoice> rows, {
    _is.OrderByBuilder<InvoiceTable>? orderBy,
    _is.OrderByListBuilder<InvoiceTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<Invoice>(
      rows,
      orderBy: orderBy?.call(Invoice.t),
      orderByList: orderByList?.call(Invoice.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [Invoice].
  Future<Invoice> deleteRow(
    _is.DatabaseSession session,
    Invoice row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<Invoice>(
      row,
      transaction: transaction,
    );
  }

  /// Deletes all rows matching the [where] expression.
  ///
  /// To specify the order of the returned rows use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// If [noReturn] is set to `true`, the deleted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Invoice>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<InvoiceTable> where,
    _is.OrderByBuilder<InvoiceTable>? orderBy,
    _is.OrderByListBuilder<InvoiceTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<Invoice>(
      where: where(Invoice.t),
      orderBy: orderBy?.call(Invoice.t),
      orderByList: orderByList?.call(Invoice.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<Invoice>(
      where: where?.call(Invoice.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [Invoice] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<InvoiceTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<Invoice>(
      where: where(Invoice.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
