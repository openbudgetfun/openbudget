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

/// One invoice line as typed.
abstract class InvoiceLineInput
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceLineInput._({
    required this.description,
    required this.quantityThousandths,
    required this.unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
  }) : discountBasisPoints = discountBasisPoints ?? 0,
       taxKind = taxKind ?? _iy90swe7.InvoiceLineTaxKind.standard,
       taxRateBasisPoints = taxRateBasisPoints ?? 0;

  factory InvoiceLineInput({
    required String description,
    required int quantityThousandths,
    required int unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
  }) = _InvoiceLineInputImpl;

  factory InvoiceLineInput.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceLineInput(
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
    );
  }

  String description;

  /// Thousandths: 1500 is one and a half.
  int quantityThousandths;

  int unitPriceMinor;

  int discountBasisPoints;

  _iy90swe7.InvoiceLineTaxKind taxKind;

  int taxRateBasisPoints;

  /// Returns a shallow copy of this [InvoiceLineInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceLineInput copyWith({
    String? description,
    int? quantityThousandths,
    int? unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceLineInput',
      'description': description,
      'quantityThousandths': quantityThousandths,
      'unitPriceMinor': unitPriceMinor,
      'discountBasisPoints': discountBasisPoints,
      'taxKind': taxKind.toJson(),
      'taxRateBasisPoints': taxRateBasisPoints,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceLineInput',
      'description': description,
      'quantityThousandths': quantityThousandths,
      'unitPriceMinor': unitPriceMinor,
      'discountBasisPoints': discountBasisPoints,
      'taxKind': taxKind.toJson(),
      'taxRateBasisPoints': taxRateBasisPoints,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _InvoiceLineInputImpl extends InvoiceLineInput {
  _InvoiceLineInputImpl({
    required String description,
    required int quantityThousandths,
    required int unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
  }) : super._(
         description: description,
         quantityThousandths: quantityThousandths,
         unitPriceMinor: unitPriceMinor,
         discountBasisPoints: discountBasisPoints,
         taxKind: taxKind,
         taxRateBasisPoints: taxRateBasisPoints,
       );

  /// Returns a shallow copy of this [InvoiceLineInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceLineInput copyWith({
    String? description,
    int? quantityThousandths,
    int? unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
  }) {
    return InvoiceLineInput(
      description: description ?? this.description,
      quantityThousandths: quantityThousandths ?? this.quantityThousandths,
      unitPriceMinor: unitPriceMinor ?? this.unitPriceMinor,
      discountBasisPoints: discountBasisPoints ?? this.discountBasisPoints,
      taxKind: taxKind ?? this.taxKind,
      taxRateBasisPoints: taxRateBasisPoints ?? this.taxRateBasisPoints,
    );
  }
}
