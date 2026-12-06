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

/// How an entity's invoices look and what they say about the business:
/// brand, contact and tax details, payment terms and the number series.
///
/// One row per entity. Issuing locks this row `FOR UPDATE` to take the next
/// number, so two invoices issued at once never share or skip a number.
abstract class InvoiceProfile
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceProfile._({
    this.id,
    required this.entityId,
    required this.tradingName,
    this.legalName,
    this.address,
    this.email,
    this.phone,
    this.website,
    bool? taxRegistered,
    this.taxNumber,
    this.companyNumber,
    this.paymentDetails,
    this.footer,
    String? accentColor,
    this.logoMimeType,
    this.logoToken,
    int? paymentTermsDays,
    int? defaultTaxRateBasisPoints,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    String? numberPrefix,
    int? numberWidth,
    int? nextNumber,
    bool? remindersEnabled,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : taxRegistered = taxRegistered ?? false,
       accentColor = accentColor ?? '#0F766E',
       paymentTermsDays = paymentTermsDays ?? 30,
       defaultTaxRateBasisPoints = defaultTaxRateBasisPoints ?? 0,
       taxRounding = taxRounding ?? _ixzp1aez.InvoiceTaxRoundingMethod.perLine,
       numberPrefix = numberPrefix ?? 'INV-',
       numberWidth = numberWidth ?? 4,
       nextNumber = nextNumber ?? 1,
       remindersEnabled = remindersEnabled ?? true,
       createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory InvoiceProfile({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required String tradingName,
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
    String? logoMimeType,
    String? logoToken,
    int? paymentTermsDays,
    int? defaultTaxRateBasisPoints,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    String? numberPrefix,
    int? numberWidth,
    int? nextNumber,
    bool? remindersEnabled,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _InvoiceProfileImpl;

  factory InvoiceProfile.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceProfile(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      tradingName: jsonSerialization['tradingName'] as String,
      legalName: jsonSerialization['legalName'] as String?,
      address: jsonSerialization['address'] as String?,
      email: jsonSerialization['email'] as String?,
      phone: jsonSerialization['phone'] as String?,
      website: jsonSerialization['website'] as String?,
      taxRegistered: jsonSerialization['taxRegistered'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['taxRegistered']),
      taxNumber: jsonSerialization['taxNumber'] as String?,
      companyNumber: jsonSerialization['companyNumber'] as String?,
      paymentDetails: jsonSerialization['paymentDetails'] as String?,
      footer: jsonSerialization['footer'] as String?,
      accentColor: jsonSerialization['accentColor'] as String?,
      logoMimeType: jsonSerialization['logoMimeType'] as String?,
      logoToken: jsonSerialization['logoToken'] as String?,
      paymentTermsDays: jsonSerialization['paymentTermsDays'] as int?,
      defaultTaxRateBasisPoints:
          jsonSerialization['defaultTaxRateBasisPoints'] as int?,
      taxRounding: jsonSerialization['taxRounding'] == null
          ? null
          : _ixzp1aez.InvoiceTaxRoundingMethod.fromJson(
              (jsonSerialization['taxRounding'] as String),
            ),
      numberPrefix: jsonSerialization['numberPrefix'] as String?,
      numberWidth: jsonSerialization['numberWidth'] as int?,
      nextNumber: jsonSerialization['nextNumber'] as int?,
      remindersEnabled: jsonSerialization['remindersEnabled'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(
              jsonSerialization['remindersEnabled'],
            ),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  /// The database id, set if the object has been inserted into the
  /// database or if it has been fetched from the database. Otherwise,
  /// the id will be null.
  _isc.UuidValue? id;

  _isc.UuidValue entityId;

  /// The name customers know the business by.
  String tradingName;

  /// The registered name, when it differs, such as "Acme Studio Ltd".
  String? legalName;

  /// Street lines, one per line, with town and postcode.
  String? address;

  String? email;

  String? phone;

  String? website;

  /// Whether the business is registered for VAT or sales tax.
  bool taxRegistered;

  /// VAT registration number, printed on every invoice when registered.
  String? taxNumber;

  /// Companies House or other company registration number.
  String? companyNumber;

  /// Where customers pay: account name, sort code and number, IBAN.
  String? paymentDetails;

  /// Printed at the foot of every invoice.
  String? footer;

  /// The brand colour, `#RRGGBB`.
  String accentColor;

  String? logoMimeType;

  /// Random public name of the logo, used in emails. Changes with the logo.
  String? logoToken;

  /// Days from issue to the due date.
  int paymentTermsDays;

  /// Default tax rate for new lines, in basis points.
  int defaultTaxRateBasisPoints;

  _ixzp1aez.InvoiceTaxRoundingMethod taxRounding;

  /// Number series: prefix, counter width and the next counter.
  String numberPrefix;

  int numberWidth;

  int nextNumber;

  /// Whether new invoices email the customer reminders.
  bool remindersEnabled;

  DateTime createdAt;

  DateTime updatedAt;

  /// Returns a shallow copy of this [InvoiceProfile]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceProfile copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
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
    String? logoMimeType,
    String? logoToken,
    int? paymentTermsDays,
    int? defaultTaxRateBasisPoints,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    String? numberPrefix,
    int? numberWidth,
    int? nextNumber,
    bool? remindersEnabled,
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceProfile',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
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
      if (logoMimeType != null) 'logoMimeType': logoMimeType,
      if (logoToken != null) 'logoToken': logoToken,
      'paymentTermsDays': paymentTermsDays,
      'defaultTaxRateBasisPoints': defaultTaxRateBasisPoints,
      'taxRounding': taxRounding.toJson(),
      'numberPrefix': numberPrefix,
      'numberWidth': numberWidth,
      'nextNumber': nextNumber,
      'remindersEnabled': remindersEnabled,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceProfile',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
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
      if (logoMimeType != null) 'logoMimeType': logoMimeType,
      if (logoToken != null) 'logoToken': logoToken,
      'paymentTermsDays': paymentTermsDays,
      'defaultTaxRateBasisPoints': defaultTaxRateBasisPoints,
      'taxRounding': taxRounding.toJson(),
      'numberPrefix': numberPrefix,
      'numberWidth': numberWidth,
      'nextNumber': nextNumber,
      'remindersEnabled': remindersEnabled,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoiceProfileImpl extends InvoiceProfile {
  _InvoiceProfileImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required String tradingName,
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
    String? logoMimeType,
    String? logoToken,
    int? paymentTermsDays,
    int? defaultTaxRateBasisPoints,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    String? numberPrefix,
    int? numberWidth,
    int? nextNumber,
    bool? remindersEnabled,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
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
         logoMimeType: logoMimeType,
         logoToken: logoToken,
         paymentTermsDays: paymentTermsDays,
         defaultTaxRateBasisPoints: defaultTaxRateBasisPoints,
         taxRounding: taxRounding,
         numberPrefix: numberPrefix,
         numberWidth: numberWidth,
         nextNumber: nextNumber,
         remindersEnabled: remindersEnabled,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [InvoiceProfile]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceProfile copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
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
    Object? logoMimeType = _Undefined,
    Object? logoToken = _Undefined,
    int? paymentTermsDays,
    int? defaultTaxRateBasisPoints,
    _ixzp1aez.InvoiceTaxRoundingMethod? taxRounding,
    String? numberPrefix,
    int? numberWidth,
    int? nextNumber,
    bool? remindersEnabled,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return InvoiceProfile(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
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
      logoMimeType: logoMimeType is String? ? logoMimeType : this.logoMimeType,
      logoToken: logoToken is String? ? logoToken : this.logoToken,
      paymentTermsDays: paymentTermsDays ?? this.paymentTermsDays,
      defaultTaxRateBasisPoints:
          defaultTaxRateBasisPoints ?? this.defaultTaxRateBasisPoints,
      taxRounding: taxRounding ?? this.taxRounding,
      numberPrefix: numberPrefix ?? this.numberPrefix,
      numberWidth: numberWidth ?? this.numberWidth,
      nextNumber: nextNumber ?? this.nextNumber,
      remindersEnabled: remindersEnabled ?? this.remindersEnabled,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}
