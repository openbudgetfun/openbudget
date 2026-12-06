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

/// One VAT summary row: the net and tax at one rate.
abstract class InvoiceTaxSummaryView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceTaxSummaryView._({
    required this.taxKind,
    required this.rateBasisPoints,
    required this.netMinor,
    required this.taxMinor,
  });

  factory InvoiceTaxSummaryView({
    required _iy90swe7.InvoiceLineTaxKind taxKind,
    required int rateBasisPoints,
    required int netMinor,
    required int taxMinor,
  }) = _InvoiceTaxSummaryViewImpl;

  factory InvoiceTaxSummaryView.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return InvoiceTaxSummaryView(
      taxKind: _iy90swe7.InvoiceLineTaxKind.fromJson(
        (jsonSerialization['taxKind'] as String),
      ),
      rateBasisPoints: jsonSerialization['rateBasisPoints'] as int,
      netMinor: jsonSerialization['netMinor'] as int,
      taxMinor: jsonSerialization['taxMinor'] as int,
    );
  }

  _iy90swe7.InvoiceLineTaxKind taxKind;

  int rateBasisPoints;

  int netMinor;

  int taxMinor;

  /// Returns a shallow copy of this [InvoiceTaxSummaryView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceTaxSummaryView copyWith({
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? rateBasisPoints,
    int? netMinor,
    int? taxMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceTaxSummaryView',
      'taxKind': taxKind.toJson(),
      'rateBasisPoints': rateBasisPoints,
      'netMinor': netMinor,
      'taxMinor': taxMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceTaxSummaryView',
      'taxKind': taxKind.toJson(),
      'rateBasisPoints': rateBasisPoints,
      'netMinor': netMinor,
      'taxMinor': taxMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _InvoiceTaxSummaryViewImpl extends InvoiceTaxSummaryView {
  _InvoiceTaxSummaryViewImpl({
    required _iy90swe7.InvoiceLineTaxKind taxKind,
    required int rateBasisPoints,
    required int netMinor,
    required int taxMinor,
  }) : super._(
         taxKind: taxKind,
         rateBasisPoints: rateBasisPoints,
         netMinor: netMinor,
         taxMinor: taxMinor,
       );

  /// Returns a shallow copy of this [InvoiceTaxSummaryView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceTaxSummaryView copyWith({
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? rateBasisPoints,
    int? netMinor,
    int? taxMinor,
  }) {
    return InvoiceTaxSummaryView(
      taxKind: taxKind ?? this.taxKind,
      rateBasisPoints: rateBasisPoints ?? this.rateBasisPoints,
      netMinor: netMinor ?? this.netMinor,
      taxMinor: taxMinor ?? this.taxMinor,
    );
  }
}
