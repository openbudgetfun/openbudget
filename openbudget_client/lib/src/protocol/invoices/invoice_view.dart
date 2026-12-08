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

import '../invoices/invoice.dart' as _iu213sap;
import '../invoices/invoice_delivery.dart' as _ibvjz4ms;
import '../invoices/invoice_display_state.dart' as _iwk5nix6;
import '../invoices/invoice_line.dart' as _i96s7eoy;
import '../invoices/invoice_payment.dart' as _iz3fl2jt;
import '../invoices/invoice_tax_summary_view.dart' as _i02c3bep;

/// One invoice with everything its screen shows.
abstract class InvoiceView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceView._({
    required this.invoice,
    required this.lines,
    required this.payments,
    required this.deliveries,
    required this.taxSummary,
    required this.state,
    required this.amountDueMinor,
    required this.form,
    required this.missing,
    required this.warnings,
    required this.notes,
    this.pdfUrl,
  });

  factory InvoiceView({
    required _iu213sap.Invoice invoice,
    required List<_i96s7eoy.InvoiceLine> lines,
    required List<_iz3fl2jt.InvoicePayment> payments,
    required List<_ibvjz4ms.InvoiceDelivery> deliveries,
    required List<_i02c3bep.InvoiceTaxSummaryView> taxSummary,
    required _iwk5nix6.InvoiceDisplayState state,
    required int amountDueMinor,
    required String form,
    required List<String> missing,
    required List<String> warnings,
    required List<String> notes,
    String? pdfUrl,
  }) = _InvoiceViewImpl;

  factory InvoiceView.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceView(
      invoice: _irkl4crj.Protocol().deserialize<_iu213sap.Invoice>(
        jsonSerialization['invoice'],
      ),
      lines: _irkl4crj.Protocol().deserialize<List<_i96s7eoy.InvoiceLine>>(
        jsonSerialization['lines'],
      ),
      payments: _irkl4crj.Protocol()
          .deserialize<List<_iz3fl2jt.InvoicePayment>>(
            jsonSerialization['payments'],
          ),
      deliveries: _irkl4crj.Protocol()
          .deserialize<List<_ibvjz4ms.InvoiceDelivery>>(
            jsonSerialization['deliveries'],
          ),
      taxSummary: _irkl4crj.Protocol()
          .deserialize<List<_i02c3bep.InvoiceTaxSummaryView>>(
            jsonSerialization['taxSummary'],
          ),
      state: _iwk5nix6.InvoiceDisplayState.fromJson(
        (jsonSerialization['state'] as String),
      ),
      amountDueMinor: jsonSerialization['amountDueMinor'] as int,
      form: jsonSerialization['form'] as String,
      missing: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['missing'],
      ),
      warnings: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['warnings'],
      ),
      notes: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['notes'],
      ),
      pdfUrl: jsonSerialization['pdfUrl'] as String?,
    );
  }

  _iu213sap.Invoice invoice;

  List<_i96s7eoy.InvoiceLine> lines;

  List<_iz3fl2jt.InvoicePayment> payments;

  List<_ibvjz4ms.InvoiceDelivery> deliveries;

  List<_i02c3bep.InvoiceTaxSummaryView> taxSummary;

  _iwk5nix6.InvoiceDisplayState state;

  int amountDueMinor;

  /// `fullVat`, `simplifiedVat` or `plain`.
  String form;

  /// What must be added before issuing, as `InvoiceRequirement` names.
  List<String> missing;

  /// Points to know, as `InvoiceWarning` names.
  List<String> warnings;

  /// Wording the invoice prints, such as a reverse-charge note.
  List<String> notes;

  /// The customer's private link to the PDF, once issued.
  String? pdfUrl;

  /// Returns a shallow copy of this [InvoiceView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceView copyWith({
    _iu213sap.Invoice? invoice,
    List<_i96s7eoy.InvoiceLine>? lines,
    List<_iz3fl2jt.InvoicePayment>? payments,
    List<_ibvjz4ms.InvoiceDelivery>? deliveries,
    List<_i02c3bep.InvoiceTaxSummaryView>? taxSummary,
    _iwk5nix6.InvoiceDisplayState? state,
    int? amountDueMinor,
    String? form,
    List<String>? missing,
    List<String>? warnings,
    List<String>? notes,
    String? pdfUrl,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceView',
      'invoice': invoice.toJson(),
      'lines': lines.toJson(valueToJson: (v) => v.toJson()),
      'payments': payments.toJson(valueToJson: (v) => v.toJson()),
      'deliveries': deliveries.toJson(valueToJson: (v) => v.toJson()),
      'taxSummary': taxSummary.toJson(valueToJson: (v) => v.toJson()),
      'state': state.toJson(),
      'amountDueMinor': amountDueMinor,
      'form': form,
      'missing': missing.toJson(),
      'warnings': warnings.toJson(),
      'notes': notes.toJson(),
      if (pdfUrl != null) 'pdfUrl': pdfUrl,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceView',
      'invoice': invoice.toJsonForProtocol(),
      'lines': lines.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'payments': payments.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'deliveries': deliveries.toJson(
        valueToJson: (v) => v.toJsonForProtocol(),
      ),
      'taxSummary': taxSummary.toJson(
        valueToJson: (v) => v.toJsonForProtocol(),
      ),
      'state': state.toJson(),
      'amountDueMinor': amountDueMinor,
      'form': form,
      'missing': missing.toJson(),
      'warnings': warnings.toJson(),
      'notes': notes.toJson(),
      if (pdfUrl != null) 'pdfUrl': pdfUrl,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoiceViewImpl extends InvoiceView {
  _InvoiceViewImpl({
    required _iu213sap.Invoice invoice,
    required List<_i96s7eoy.InvoiceLine> lines,
    required List<_iz3fl2jt.InvoicePayment> payments,
    required List<_ibvjz4ms.InvoiceDelivery> deliveries,
    required List<_i02c3bep.InvoiceTaxSummaryView> taxSummary,
    required _iwk5nix6.InvoiceDisplayState state,
    required int amountDueMinor,
    required String form,
    required List<String> missing,
    required List<String> warnings,
    required List<String> notes,
    String? pdfUrl,
  }) : super._(
         invoice: invoice,
         lines: lines,
         payments: payments,
         deliveries: deliveries,
         taxSummary: taxSummary,
         state: state,
         amountDueMinor: amountDueMinor,
         form: form,
         missing: missing,
         warnings: warnings,
         notes: notes,
         pdfUrl: pdfUrl,
       );

  /// Returns a shallow copy of this [InvoiceView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceView copyWith({
    _iu213sap.Invoice? invoice,
    List<_i96s7eoy.InvoiceLine>? lines,
    List<_iz3fl2jt.InvoicePayment>? payments,
    List<_ibvjz4ms.InvoiceDelivery>? deliveries,
    List<_i02c3bep.InvoiceTaxSummaryView>? taxSummary,
    _iwk5nix6.InvoiceDisplayState? state,
    int? amountDueMinor,
    String? form,
    List<String>? missing,
    List<String>? warnings,
    List<String>? notes,
    Object? pdfUrl = _Undefined,
  }) {
    return InvoiceView(
      invoice: invoice ?? this.invoice.copyWith(),
      lines: lines ?? this.lines.map((e0) => e0.copyWith()).toList(),
      payments: payments ?? this.payments.map((e0) => e0.copyWith()).toList(),
      deliveries:
          deliveries ?? this.deliveries.map((e0) => e0.copyWith()).toList(),
      taxSummary:
          taxSummary ?? this.taxSummary.map((e0) => e0.copyWith()).toList(),
      state: state ?? this.state,
      amountDueMinor: amountDueMinor ?? this.amountDueMinor,
      form: form ?? this.form,
      missing: missing ?? this.missing.map((e0) => e0).toList(),
      warnings: warnings ?? this.warnings.map((e0) => e0).toList(),
      notes: notes ?? this.notes.map((e0) => e0).toList(),
      pdfUrl: pdfUrl is String? ? pdfUrl : this.pdfUrl,
    );
  }
}
