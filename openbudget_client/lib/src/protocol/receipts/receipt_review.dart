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

/// Editable details from a receipt. Money is in the stated currency's minor units.
abstract class ReceiptReview
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ReceiptReview._({
    this.supplier,
    this.currencyCode,
    this.netMinor,
    this.taxMinor,
    this.totalMinor,
    this.lines,
  });

  factory ReceiptReview({
    String? supplier,
    String? currencyCode,
    int? netMinor,
    int? taxMinor,
    int? totalMinor,
    List<String>? lines,
  }) = _ReceiptReviewImpl;

  factory ReceiptReview.fromJson(Map<String, dynamic> jsonSerialization) {
    return ReceiptReview(
      supplier: jsonSerialization['supplier'] as String?,
      currencyCode: jsonSerialization['currencyCode'] as String?,
      netMinor: jsonSerialization['netMinor'] as int?,
      taxMinor: jsonSerialization['taxMinor'] as int?,
      totalMinor: jsonSerialization['totalMinor'] as int?,
      lines: jsonSerialization['lines'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<List<String>>(
              jsonSerialization['lines'],
            ),
    );
  }

  String? supplier;

  String? currencyCode;

  int? netMinor;

  int? taxMinor;

  int? totalMinor;

  List<String>? lines;

  /// Returns a shallow copy of this [ReceiptReview]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ReceiptReview copyWith({
    String? supplier,
    String? currencyCode,
    int? netMinor,
    int? taxMinor,
    int? totalMinor,
    List<String>? lines = const _isc.$UndefinedList<String>(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ReceiptReview',
      if (supplier != null) 'supplier': supplier,
      if (currencyCode != null) 'currencyCode': currencyCode,
      if (netMinor != null) 'netMinor': netMinor,
      if (taxMinor != null) 'taxMinor': taxMinor,
      if (totalMinor != null) 'totalMinor': totalMinor,
      if (lines != null) 'lines': lines?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ReceiptReview',
      if (supplier != null) 'supplier': supplier,
      if (currencyCode != null) 'currencyCode': currencyCode,
      if (netMinor != null) 'netMinor': netMinor,
      if (taxMinor != null) 'taxMinor': taxMinor,
      if (totalMinor != null) 'totalMinor': totalMinor,
      if (lines != null) 'lines': lines?.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ReceiptReviewImpl extends ReceiptReview {
  _ReceiptReviewImpl({
    String? supplier,
    String? currencyCode,
    int? netMinor,
    int? taxMinor,
    int? totalMinor,
    List<String>? lines,
  }) : super._(
         supplier: supplier,
         currencyCode: currencyCode,
         netMinor: netMinor,
         taxMinor: taxMinor,
         totalMinor: totalMinor,
         lines: lines,
       );

  /// Returns a shallow copy of this [ReceiptReview]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ReceiptReview copyWith({
    Object? supplier = _Undefined,
    Object? currencyCode = _Undefined,
    Object? netMinor = _Undefined,
    Object? taxMinor = _Undefined,
    Object? totalMinor = _Undefined,
    List<String>? lines = const _isc.$UndefinedList<String>(),
  }) {
    return ReceiptReview(
      supplier: supplier is String? ? supplier : this.supplier,
      currencyCode: currencyCode is String? ? currencyCode : this.currencyCode,
      netMinor: netMinor is int? ? netMinor : this.netMinor,
      taxMinor: taxMinor is int? ? taxMinor : this.taxMinor,
      totalMinor: totalMinor is int? ? totalMinor : this.totalMinor,
      lines: lines is _isc.UndefinedSentinel
          ? this.lines?.map((e0) => e0).toList()
          : lines,
    );
  }
}
