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

/// Money owed on an entity's invoices in one currency.
abstract class InvoiceCurrencyTotalView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceCurrencyTotalView._({
    required this.currencyCode,
    required this.outstandingMinor,
    required this.overdueMinor,
    required this.draftMinor,
  });

  factory InvoiceCurrencyTotalView({
    required String currencyCode,
    required int outstandingMinor,
    required int overdueMinor,
    required int draftMinor,
  }) = _InvoiceCurrencyTotalViewImpl;

  factory InvoiceCurrencyTotalView.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return InvoiceCurrencyTotalView(
      currencyCode: jsonSerialization['currencyCode'] as String,
      outstandingMinor: jsonSerialization['outstandingMinor'] as int,
      overdueMinor: jsonSerialization['overdueMinor'] as int,
      draftMinor: jsonSerialization['draftMinor'] as int,
    );
  }

  String currencyCode;

  /// Issued and not yet paid, late or not.
  int outstandingMinor;

  /// The part of outstanding past its due date.
  int overdueMinor;

  /// Written but not issued.
  int draftMinor;

  /// Returns a shallow copy of this [InvoiceCurrencyTotalView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceCurrencyTotalView copyWith({
    String? currencyCode,
    int? outstandingMinor,
    int? overdueMinor,
    int? draftMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceCurrencyTotalView',
      'currencyCode': currencyCode,
      'outstandingMinor': outstandingMinor,
      'overdueMinor': overdueMinor,
      'draftMinor': draftMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceCurrencyTotalView',
      'currencyCode': currencyCode,
      'outstandingMinor': outstandingMinor,
      'overdueMinor': overdueMinor,
      'draftMinor': draftMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _InvoiceCurrencyTotalViewImpl extends InvoiceCurrencyTotalView {
  _InvoiceCurrencyTotalViewImpl({
    required String currencyCode,
    required int outstandingMinor,
    required int overdueMinor,
    required int draftMinor,
  }) : super._(
         currencyCode: currencyCode,
         outstandingMinor: outstandingMinor,
         overdueMinor: overdueMinor,
         draftMinor: draftMinor,
       );

  /// Returns a shallow copy of this [InvoiceCurrencyTotalView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceCurrencyTotalView copyWith({
    String? currencyCode,
    int? outstandingMinor,
    int? overdueMinor,
    int? draftMinor,
  }) {
    return InvoiceCurrencyTotalView(
      currencyCode: currencyCode ?? this.currencyCode,
      outstandingMinor: outstandingMinor ?? this.outstandingMinor,
      overdueMinor: overdueMinor ?? this.overdueMinor,
      draftMinor: draftMinor ?? this.draftMinor,
    );
  }
}
