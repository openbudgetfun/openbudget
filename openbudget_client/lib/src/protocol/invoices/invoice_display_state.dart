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

/// The status an invoice list shows. Mirrors `InvoiceDisplayStatus` in
/// openbudget_core.
enum InvoiceDisplayState implements _isc.SerializableModel {
  draft,
  awaitingPayment,
  sent,
  partiallyPaid,
  paid,
  overdue,
  voided;

  static InvoiceDisplayState fromJson(String name) {
    switch (name) {
      case 'draft':
        return InvoiceDisplayState.draft;
      case 'awaitingPayment':
        return InvoiceDisplayState.awaitingPayment;
      case 'sent':
        return InvoiceDisplayState.sent;
      case 'partiallyPaid':
        return InvoiceDisplayState.partiallyPaid;
      case 'paid':
        return InvoiceDisplayState.paid;
      case 'overdue':
        return InvoiceDisplayState.overdue;
      case 'voided':
        return InvoiceDisplayState.voided;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "InvoiceDisplayState"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
