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

import '../invoices/invoice_tax_rounding_method.dart' as _ixzp1aez;

/// Everything the owner can change about their invoices' look and details.
abstract class InvoiceProfileInput
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceProfileInput._({
    required this.tradingName,
    this.legalName,
    this.address,
    this.email,
    this.phone,
    this.website,
    required this.taxRegistered,
    this.taxNumber,
    this.companyNumber,
    this.paymentDetails,
    this.footer,
    required this.accentColor,
    required this.paymentTermsDays,
    required this.defaultTaxRateBasisPoints,
    required this.taxRounding,
    required this.numberPrefix,
    required this.numberWidth,
    required this.nextNumber,
    required this.remindersEnabled,
  });

  factory InvoiceProfileInput({
    required String tradingName,
    String? legalName,
    String? address,
    String? email,
    String? phone,
    String? website,
    required bool taxRegistered,
    String? taxNumber,
    String? companyNumber,
    String? paymentDetails,
    String? footer,
    required String accentColor,
    required int paymentTermsDays,
    required int defaultTaxRateBasisPoints,
    required _ixzp1aez.InvoiceTaxRoundingMethod taxRounding,
    required String numberPrefix,
    required int numberWidth,
    required int nextNumber,
    required bool remindersEnabled,
  }) = _InvoiceProfileInputImpl;

  factory InvoiceProfileInput.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceProfileInput(
      tradingName: jsonSerialization['tradingName'] as String,
      legalName: jsonSerialization['legalName'] as String?,
      address: jsonSerialization['address'] as String?,
      email: jsonSerialization['email'] as String?,
      phone: jsonSerialization['phone'] as String?,
      website: jsonSerialization['website'] as String?,
      taxRegistered: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['taxRegistered'],
      ),
      taxNumber: jsonSerialization['taxNumber'] as String?,
      companyNumber: jsonSerialization['companyNumber'] as String?,
      paymentDetails: jsonSerialization['paymentDetails'] as String?,
      footer: jsonSerialization['footer'] as String?,
      accentColor: jsonSerialization['accentColor'] as String,
      paymentTermsDays: jsonSerialization['paymentTermsDays'] as int,
      defaultTaxRateBasisPoints:
          jsonSerialization['defaultTaxRateBasisPoints'] as int,
      taxRounding: _ixzp1aez.InvoiceTaxRoundingMethod.fromJson(
        (jsonSerialization['taxRounding'] as String),
      ),
      numberPrefix: jsonSerialization['numberPrefix'] as String,
      numberWidth: jsonSerialization['numberWidth'] as int,
      nextNumber: jsonSerialization['nextNumber'] as int,
      remindersEnabled: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['remindersEnabled'],
      ),
    );
  }

  String tradingName;

  String? legalName;

  String? address;

  String? email;

  String? phone;

  String? website;

  bool taxRegistered;

  String? taxNumber;

  String? companyNumber;

  String? paymentDetails;

  String? footer;

  String accentColor;

  int paymentTermsDays;

  int defaultTaxRateBasisPoints;

  _ixzp1aez.InvoiceTaxRoundingMethod taxRounding;

  String numberPrefix;

  int numberWidth;

  /// Raise only: the server refuses a number at or below one already used.
  int nextNumber;

  bool remindersEnabled;

  /// Returns a shallow copy of this [InvoiceProfileInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceProfileInput copyWith({
    String? tradingName,
    String? legalName,
    String? address,
    String? email,
    String? phone,
    String? website,
    bool? taxRegistered,
    String? taxNumber,
    String? companyNumber,
    String? paymentDetails,
    String? footer,
    String? accentColor,
    int? paymentTermsDays,
    int? defaultTaxRateBasisPoints,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    String? numberPrefix,
    int? numberWidth,
    int? nextNumber,
    bool? remindersEnabled,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceProfileInput',
      'tradingName': tradingName,
      if (legalName != null) 'legalName': legalName,
      if (address != null) 'address': address,
      if (email != null) 'email': email,
      if (phone != null) 'phone': phone,
      if (website != null) 'website': website,
      'taxRegistered': taxRegistered,
      if (taxNumber != null) 'taxNumber': taxNumber,
      if (companyNumber != null) 'companyNumber': companyNumber,
      if (paymentDetails != null) 'paymentDetails': paymentDetails,
      if (footer != null) 'footer': footer,
      'accentColor': accentColor,
      'paymentTermsDays': paymentTermsDays,
      'defaultTaxRateBasisPoints': defaultTaxRateBasisPoints,
      'taxRounding': taxRounding.toJson(),
      'numberPrefix': numberPrefix,
      'numberWidth': numberWidth,
      'nextNumber': nextNumber,
      'remindersEnabled': remindersEnabled,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceProfileInput',
      'tradingName': tradingName,
      if (legalName != null) 'legalName': legalName,
      if (address != null) 'address': address,
      if (email != null) 'email': email,
      if (phone != null) 'phone': phone,
      if (website != null) 'website': website,
      'taxRegistered': taxRegistered,
      if (taxNumber != null) 'taxNumber': taxNumber,
      if (companyNumber != null) 'companyNumber': companyNumber,
      if (paymentDetails != null) 'paymentDetails': paymentDetails,
      if (footer != null) 'footer': footer,
      'accentColor': accentColor,
      'paymentTermsDays': paymentTermsDays,
      'defaultTaxRateBasisPoints': defaultTaxRateBasisPoints,
      'taxRounding': taxRounding.toJson(),
      'numberPrefix': numberPrefix,
      'numberWidth': numberWidth,
      'nextNumber': nextNumber,
      'remindersEnabled': remindersEnabled,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoiceProfileInputImpl extends InvoiceProfileInput {
  _InvoiceProfileInputImpl({
    required String tradingName,
    String? legalName,
    String? address,
    String? email,
    String? phone,
    String? website,
    required bool taxRegistered,
    String? taxNumber,
    String? companyNumber,
    String? paymentDetails,
    String? footer,
    required String accentColor,
    required int paymentTermsDays,
    required int defaultTaxRateBasisPoints,
    required _ixzp1aez.InvoiceTaxRoundingMethod taxRounding,
    required String numberPrefix,
    required int numberWidth,
    required int nextNumber,
    required bool remindersEnabled,
  }) : super._(
         tradingName: tradingName,
         legalName: legalName,
         address: address,
         email: email,
         phone: phone,
         website: website,
         taxRegistered: taxRegistered,
         taxNumber: taxNumber,
         companyNumber: companyNumber,
         paymentDetails: paymentDetails,
         footer: footer,
         accentColor: accentColor,
         paymentTermsDays: paymentTermsDays,
         defaultTaxRateBasisPoints: defaultTaxRateBasisPoints,
         taxRounding: taxRounding,
         numberPrefix: numberPrefix,
         numberWidth: numberWidth,
         nextNumber: nextNumber,
         remindersEnabled: remindersEnabled,
       );

  /// Returns a shallow copy of this [InvoiceProfileInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceProfileInput copyWith({
    String? tradingName,
    Object? legalName = _Undefined,
    Object? address = _Undefined,
    Object? email = _Undefined,
    Object? phone = _Undefined,
    Object? website = _Undefined,
    bool? taxRegistered,
    Object? taxNumber = _Undefined,
    Object? companyNumber = _Undefined,
    Object? paymentDetails = _Undefined,
    Object? footer = _Undefined,
    String? accentColor,
    int? paymentTermsDays,
    int? defaultTaxRateBasisPoints,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    String? numberPrefix,
    int? numberWidth,
    int? nextNumber,
    bool? remindersEnabled,
  }) {
    return InvoiceProfileInput(
      tradingName: tradingName ?? this.tradingName,
      legalName: legalName is String? ? legalName : this.legalName,
      address: address is String? ? address : this.address,
      email: email is String? ? email : this.email,
      phone: phone is String? ? phone : this.phone,
      website: website is String? ? website : this.website,
      taxRegistered: taxRegistered ?? this.taxRegistered,
      taxNumber: taxNumber is String? ? taxNumber : this.taxNumber,
      companyNumber: companyNumber is String?
          ? companyNumber
          : this.companyNumber,
      paymentDetails: paymentDetails is String?
          ? paymentDetails
          : this.paymentDetails,
      footer: footer is String? ? footer : this.footer,
      accentColor: accentColor ?? this.accentColor,
      paymentTermsDays: paymentTermsDays ?? this.paymentTermsDays,
      defaultTaxRateBasisPoints:
          defaultTaxRateBasisPoints ?? this.defaultTaxRateBasisPoints,
      taxRounding: taxRounding ?? this.taxRounding,
      numberPrefix: numberPrefix ?? this.numberPrefix,
      numberWidth: numberWidth ?? this.numberWidth,
      nextNumber: nextNumber ?? this.nextNumber,
      remindersEnabled: remindersEnabled ?? this.remindersEnabled,
    );
  }
}
