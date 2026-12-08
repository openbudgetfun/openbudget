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

import '../invoices/invoice_line_tax_kind.dart' as _iy90swe7;

/// One line of an invoice. Amounts are worked out by openbudget_core and
/// stored, so a reprint never changes a figure.
abstract class InvoiceLine
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceLine._({
    this.id,
    required this.invoiceId,
    required this.position,
    required this.description,
    required this.quantityThousandths,
    required this.unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
    required this.netMinor,
    required this.taxMinor,
    required this.grossMinor,
  }) : discountBasisPoints = discountBasisPoints ?? 0,
       taxKind = taxKind ?? _iy90swe7.InvoiceLineTaxKind.standard,
       taxRateBasisPoints = taxRateBasisPoints ?? 0;

  factory InvoiceLine({
    _isc.UuidValue? id,
    required _isc.UuidValue invoiceId,
    required int position,
    required String description,
    required int quantityThousandths,
    required int unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
    required int netMinor,
    required int taxMinor,
    required int grossMinor,
  }) = _InvoiceLineImpl;

  factory InvoiceLine.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceLine(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      invoiceId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['invoiceId'],
      ),
      position: jsonSerialization['position'] as int,
      description: jsonSerialization['description'] as String,
      quantityThousandths: jsonSerialization['quantityThousandths'] as int,
      unitPriceMinor: jsonSerialization['unitPriceMinor'] as int,
      discountBasisPoints: jsonSerialization['discountBasisPoints'] as int?,
      taxKind: jsonSerialization['taxKind'] == null
          ? null
          : _iy90swe7.InvoiceLineTaxKind.fromJson(
              (jsonSerialization['taxKind'] as String),
            ),
      taxRateBasisPoints: jsonSerialization['taxRateBasisPoints'] as int?,
      netMinor: jsonSerialization['netMinor'] as int,
      taxMinor: jsonSerialization['taxMinor'] as int,
      grossMinor: jsonSerialization['grossMinor'] as int,
    );
  }

  /// The database id, set if the object has been inserted into the
  /// database or if it has been fetched from the database. Otherwise,
  /// the id will be null.
  _isc.UuidValue? id;

  _isc.UuidValue invoiceId;

  int position;

  String description;

  /// Thousandths: 1500 is one and a half.
  int quantityThousandths;

  int unitPriceMinor;

  int discountBasisPoints;

  _iy90swe7.InvoiceLineTaxKind taxKind;

  int taxRateBasisPoints;

  int netMinor;

  int taxMinor;

  int grossMinor;

  /// Returns a shallow copy of this [InvoiceLine]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceLine copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? invoiceId,
    int? position,
    String? description,
    int? quantityThousandths,
    int? unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
    int? netMinor,
    int? taxMinor,
    int? grossMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceLine',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'position': position,
      'description': description,
      'quantityThousandths': quantityThousandths,
      'unitPriceMinor': unitPriceMinor,
      'discountBasisPoints': discountBasisPoints,
      'taxKind': taxKind.toJson(),
      'taxRateBasisPoints': taxRateBasisPoints,
      'netMinor': netMinor,
      'taxMinor': taxMinor,
      'grossMinor': grossMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceLine',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'position': position,
      'description': description,
      'quantityThousandths': quantityThousandths,
      'unitPriceMinor': unitPriceMinor,
      'discountBasisPoints': discountBasisPoints,
      'taxKind': taxKind.toJson(),
      'taxRateBasisPoints': taxRateBasisPoints,
      'netMinor': netMinor,
      'taxMinor': taxMinor,
      'grossMinor': grossMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _InvoiceLineImpl extends InvoiceLine {
  _InvoiceLineImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue invoiceId,
    required int position,
    required String description,
    required int quantityThousandths,
    required int unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
    required int netMinor,
    required int taxMinor,
    required int grossMinor,
  }) : super._(
         id: id,
         invoiceId: invoiceId,
         position: position,
         description: description,
         quantityThousandths: quantityThousandths,
         unitPriceMinor: unitPriceMinor,
         discountBasisPoints: discountBasisPoints,
         taxKind: taxKind,
         taxRateBasisPoints: taxRateBasisPoints,
         netMinor: netMinor,
         taxMinor: taxMinor,
         grossMinor: grossMinor,
       );

  /// Returns a shallow copy of this [InvoiceLine]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceLine copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? invoiceId,
    int? position,
    String? description,
    int? quantityThousandths,
    int? unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
    int? netMinor,
    int? taxMinor,
    int? grossMinor,
  }) {
    return InvoiceLine(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      invoiceId: invoiceId ?? this.invoiceId,
      position: position ?? this.position,
      description: description ?? this.description,
      quantityThousandths: quantityThousandths ?? this.quantityThousandths,
      unitPriceMinor: unitPriceMinor ?? this.unitPriceMinor,
      discountBasisPoints: discountBasisPoints ?? this.discountBasisPoints,
      taxKind: taxKind ?? this.taxKind,
      taxRateBasisPoints: taxRateBasisPoints ?? this.taxRateBasisPoints,
      netMinor: netMinor ?? this.netMinor,
      taxMinor: taxMinor ?? this.taxMinor,
      grossMinor: grossMinor ?? this.grossMinor,
    );
  }
}
