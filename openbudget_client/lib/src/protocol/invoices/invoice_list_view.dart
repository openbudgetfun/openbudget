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

import '../invoices/invoice_currency_total_view.dart' as _i99uhpf3;
import '../invoices/invoice_list_item.dart' as _iaglotc3;

/// An entity's invoices, newest first, with what is owed per currency.
abstract class InvoiceListView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceListView._({
    required this.items,
    required this.totals,
  });

  factory InvoiceListView({
    required List<_iaglotc3.InvoiceListItem> items,
    required List<_i99uhpf3.InvoiceCurrencyTotalView> totals,
  }) = _InvoiceListViewImpl;

  factory InvoiceListView.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceListView(
      items: _irkl4crj.Protocol().deserialize<List<_iaglotc3.InvoiceListItem>>(
        jsonSerialization['items'],
      ),
      totals: _irkl4crj.Protocol()
          .deserialize<List<_i99uhpf3.InvoiceCurrencyTotalView>>(
            jsonSerialization['totals'],
          ),
    );
  }

  List<_iaglotc3.InvoiceListItem> items;

  List<_i99uhpf3.InvoiceCurrencyTotalView> totals;

  /// Returns a shallow copy of this [InvoiceListView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceListView copyWith({
    List<_iaglotc3.InvoiceListItem>? items,
    List<_i99uhpf3.InvoiceCurrencyTotalView>? totals,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceListView',
      'items': items.toJson(valueToJson: (v) => v.toJson()),
      'totals': totals.toJson(valueToJson: (v) => v.toJson()),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceListView',
      'items': items.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'totals': totals.toJson(valueToJson: (v) => v.toJsonForProtocol()),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _InvoiceListViewImpl extends InvoiceListView {
  _InvoiceListViewImpl({
    required List<_iaglotc3.InvoiceListItem> items,
    required List<_i99uhpf3.InvoiceCurrencyTotalView> totals,
  }) : super._(
         items: items,
         totals: totals,
       );

  /// Returns a shallow copy of this [InvoiceListView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceListView copyWith({
    List<_iaglotc3.InvoiceListItem>? items,
    List<_i99uhpf3.InvoiceCurrencyTotalView>? totals,
  }) {
    return InvoiceListView(
      items: items ?? this.items.map((e0) => e0.copyWith()).toList(),
      totals: totals ?? this.totals.map((e0) => e0.copyWith()).toList(),
    );
  }
}
