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

/// Money an issued invoice is still expected to bring in, for forecasts.
abstract class ExpectedInvoiceIncomeView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ExpectedInvoiceIncomeView._({
    required this.invoiceId,
    this.number,
    this.customerName,
    required this.currencyCode,
    required this.amountMinor,
    required this.expectedOn,
    required this.late,
  });

  factory ExpectedInvoiceIncomeView({
    required _isc.UuidValue invoiceId,
    String? number,
    String? customerName,
    required String currencyCode,
    required int amountMinor,
    required DateTime expectedOn,
    required bool late,
  }) = _ExpectedInvoiceIncomeViewImpl;

  factory ExpectedInvoiceIncomeView.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return ExpectedInvoiceIncomeView(
      invoiceId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['invoiceId'],
      ),
      number: jsonSerialization['number'] as String?,
      customerName: jsonSerialization['customerName'] as String?,
      currencyCode: jsonSerialization['currencyCode'] as String,
      amountMinor: jsonSerialization['amountMinor'] as int,
      expectedOn: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['expectedOn'],
      ),
      late: _isc.BoolJsonExtension.fromJson(jsonSerialization['late']),
    );
  }

  _isc.UuidValue invoiceId;

  String? number;

  String? customerName;

  String currencyCode;

  int amountMinor;

  /// The due date, or today when the invoice is late.
  DateTime expectedOn;

  bool late;

  /// Returns a shallow copy of this [ExpectedInvoiceIncomeView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ExpectedInvoiceIncomeView copyWith({
    _isc.UuidValue? invoiceId,
    String? number,
    String? customerName,
    String? currencyCode,
    int? amountMinor,
    DateTime? expectedOn,
    bool? late,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ExpectedInvoiceIncomeView',
      'invoiceId': invoiceId.toJson(),
      if (number != null) 'number': number,
      if (customerName != null) 'customerName': customerName,
      'currencyCode': currencyCode,
      'amountMinor': amountMinor,
      'expectedOn': expectedOn.toJson(),
      'late': late,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ExpectedInvoiceIncomeView',
      'invoiceId': invoiceId.toJson(),
      if (number != null) 'number': number,
      if (customerName != null) 'customerName': customerName,
      'currencyCode': currencyCode,
      'amountMinor': amountMinor,
      'expectedOn': expectedOn.toJson(),
      'late': late,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ExpectedInvoiceIncomeViewImpl extends ExpectedInvoiceIncomeView {
  _ExpectedInvoiceIncomeViewImpl({
    required _isc.UuidValue invoiceId,
    String? number,
    String? customerName,
    required String currencyCode,
    required int amountMinor,
    required DateTime expectedOn,
    required bool late,
  }) : super._(
         invoiceId: invoiceId,
         number: number,
         customerName: customerName,
         currencyCode: currencyCode,
         amountMinor: amountMinor,
         expectedOn: expectedOn,
         late: late,
       );

  /// Returns a shallow copy of this [ExpectedInvoiceIncomeView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ExpectedInvoiceIncomeView copyWith({
    _isc.UuidValue? invoiceId,
    Object? number = _Undefined,
    Object? customerName = _Undefined,
    String? currencyCode,
    int? amountMinor,
    DateTime? expectedOn,
    bool? late,
  }) {
    return ExpectedInvoiceIncomeView(
      invoiceId: invoiceId ?? this.invoiceId,
      number: number is String? ? number : this.number,
      customerName: customerName is String? ? customerName : this.customerName,
      currencyCode: currencyCode ?? this.currencyCode,
      amountMinor: amountMinor ?? this.amountMinor,
      expectedOn: expectedOn ?? this.expectedOn,
      late: late ?? this.late,
    );
  }
}
