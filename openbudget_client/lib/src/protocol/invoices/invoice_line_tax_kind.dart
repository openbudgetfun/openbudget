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

/// How an invoice line is taxed. Mirrors `InvoiceTaxKind` in openbudget_core.
enum InvoiceLineTaxKind implements _isc.SerializableModel {
  standard,
  zeroRated,
  exempt,
  reverseCharge,
  noTax;

  static InvoiceLineTaxKind fromJson(String name) {
    switch (name) {
      case 'standard':
        return InvoiceLineTaxKind.standard;
      case 'zeroRated':
        return InvoiceLineTaxKind.zeroRated;
      case 'exempt':
        return InvoiceLineTaxKind.exempt;
      case 'reverseCharge':
        return InvoiceLineTaxKind.reverseCharge;
      case 'noTax':
        return InvoiceLineTaxKind.noTax;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "InvoiceLineTaxKind"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
