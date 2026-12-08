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

import '../invoices/invoice_display_state.dart' as _iwk5nix6;

/// One row of the invoice list.
abstract class InvoiceListItem
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceListItem._({
    required this.id,
    this.number,
    this.customerName,
    required this.currencyCode,
    required this.totalMinor,
    required this.amountDueMinor,
    required this.issueDate,
    required this.dueDate,
    required this.state,
  });

  factory InvoiceListItem({
    required _isc.UuidValue id,
    String? number,
    String? customerName,
    required String currencyCode,
    required int totalMinor,
    required int amountDueMinor,
    required DateTime issueDate,
    required DateTime dueDate,
    required _iwk5nix6.InvoiceDisplayState state,
  }) = _InvoiceListItemImpl;

  factory InvoiceListItem.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceListItem(
      id: _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      number: jsonSerialization['number'] as String?,
      customerName: jsonSerialization['customerName'] as String?,
      currencyCode: jsonSerialization['currencyCode'] as String,
      totalMinor: jsonSerialization['totalMinor'] as int,
      amountDueMinor: jsonSerialization['amountDueMinor'] as int,
      issueDate: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['issueDate'],
      ),
      dueDate: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['dueDate'],
      ),
      state: _iwk5nix6.InvoiceDisplayState.fromJson(
        (jsonSerialization['state'] as String),
      ),
    );
  }

  _isc.UuidValue id;

  String? number;

  String? customerName;

  String currencyCode;

  int totalMinor;

  int amountDueMinor;

  DateTime issueDate;

  DateTime dueDate;

  _iwk5nix6.InvoiceDisplayState state;

  /// Returns a shallow copy of this [InvoiceListItem]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceListItem copyWith({
    _isc.UuidValue? id,
    String? number,
    String? customerName,
    String? currencyCode,
    int? totalMinor,
    int? amountDueMinor,
    DateTime? issueDate,
    DateTime? dueDate,
    _iwk5nix6.InvoiceDisplayState? state,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceListItem',
      'id': id.toJson(),
      if (number != null) 'number': number,
      if (customerName != null) 'customerName': customerName,
      'currencyCode': currencyCode,
      'totalMinor': totalMinor,
      'amountDueMinor': amountDueMinor,
      'issueDate': issueDate.toJson(),
      'dueDate': dueDate.toJson(),
      'state': state.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceListItem',
      'id': id.toJson(),
      if (number != null) 'number': number,
      if (customerName != null) 'customerName': customerName,
      'currencyCode': currencyCode,
      'totalMinor': totalMinor,
      'amountDueMinor': amountDueMinor,
      'issueDate': issueDate.toJson(),
      'dueDate': dueDate.toJson(),
      'state': state.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoiceListItemImpl extends InvoiceListItem {
  _InvoiceListItemImpl({
    required _isc.UuidValue id,
    String? number,
    String? customerName,
    required String currencyCode,
    required int totalMinor,
    required int amountDueMinor,
    required DateTime issueDate,
    required DateTime dueDate,
    required _iwk5nix6.InvoiceDisplayState state,
  }) : super._(
         id: id,
         number: number,
         customerName: customerName,
         currencyCode: currencyCode,
         totalMinor: totalMinor,
         amountDueMinor: amountDueMinor,
         issueDate: issueDate,
         dueDate: dueDate,
         state: state,
       );

  /// Returns a shallow copy of this [InvoiceListItem]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceListItem copyWith({
    _isc.UuidValue? id,
    Object? number = _Undefined,
    Object? customerName = _Undefined,
    String? currencyCode,
    int? totalMinor,
    int? amountDueMinor,
    DateTime? issueDate,
    DateTime? dueDate,
    _iwk5nix6.InvoiceDisplayState? state,
  }) {
    return InvoiceListItem(
      id: id ?? this.id,
      number: number is String? ? number : this.number,
      customerName: customerName is String? ? customerName : this.customerName,
      currencyCode: currencyCode ?? this.currencyCode,
      totalMinor: totalMinor ?? this.totalMinor,
      amountDueMinor: amountDueMinor ?? this.amountDueMinor,
      issueDate: issueDate ?? this.issueDate,
      dueDate: dueDate ?? this.dueDate,
      state: state ?? this.state,
    );
  }
}
