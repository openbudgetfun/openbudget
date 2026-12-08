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
import 'dart:async' as _ida;

import 'package:serverpod/serverpod.dart' as _is;

import '../invoices/invoice_tax_rounding_method.dart' as _ixzp1aez;

/// How an entity's invoices look and what they say about the business:
/// brand, contact and tax details, payment terms and the number series.
///
/// One row per entity. Issuing locks this row `FOR UPDATE` to take the next
/// number, so two invoices issued at once never share or skip a number.
abstract class InvoiceProfile
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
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
    this.logoPath,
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
    _is.UuidValue? id,
    required _is.UuidValue entityId,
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
    String? logoPath,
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
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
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
          : _is.BoolJsonExtension.fromJson(jsonSerialization['taxRegistered']),
      taxNumber: jsonSerialization['taxNumber'] as String?,
      companyNumber: jsonSerialization['companyNumber'] as String?,
      paymentDetails: jsonSerialization['paymentDetails'] as String?,
      footer: jsonSerialization['footer'] as String?,
      accentColor: jsonSerialization['accentColor'] as String?,
      logoPath: jsonSerialization['logoPath'] as String?,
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
          : _is.BoolJsonExtension.fromJson(
              jsonSerialization['remindersEnabled'],
            ),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  static final t = InvoiceProfileTable();

  static const db = InvoiceProfileRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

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

  /// The brand colour, `#RRGGBB`.
  /// Private storage path of the logo, a PNG or JPEG.
  String? logoPath;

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

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [InvoiceProfile]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  InvoiceProfile copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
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
    String? logoPath,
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
      if (logoPath != null) 'logoPath': logoPath,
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

  static InvoiceProfileInclude include() {
    return InvoiceProfileInclude._();
  }

  static InvoiceProfileIncludeList includeList({
    _is.WhereExpressionBuilder<InvoiceProfileTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceProfileTable>? orderBy,
    _is.OrderByListBuilder<InvoiceProfileTable>? orderByList,
    InvoiceProfileInclude? include,
  }) {
    return InvoiceProfileIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(InvoiceProfile.t),
      orderByList: orderByList?.call(InvoiceProfile.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoiceProfileImpl extends InvoiceProfile {
  _InvoiceProfileImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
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
    String? logoPath,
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
         logoPath: logoPath,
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
  @_is.useResult
  @override
  InvoiceProfile copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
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
    Object? logoPath = _Undefined,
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
      id: id is _is.UndefinedSentinel ? this.id : id,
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
      logoPath: logoPath is String? ? logoPath : this.logoPath,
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

class InvoiceProfileUpdateTable extends _is.UpdateTable<InvoiceProfileTable> {
  InvoiceProfileUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<String, String> tradingName(String value) => _is.ColumnValue(
    table.tradingName,
    value,
  );

  _is.ColumnValue<String, String> legalName(String? value) => _is.ColumnValue(
    table.legalName,
    value,
  );

  _is.ColumnValue<String, String> address(String? value) => _is.ColumnValue(
    table.address,
    value,
  );

  _is.ColumnValue<String, String> email(String? value) => _is.ColumnValue(
    table.email,
    value,
  );

  _is.ColumnValue<String, String> phone(String? value) => _is.ColumnValue(
    table.phone,
    value,
  );

  _is.ColumnValue<String, String> website(String? value) => _is.ColumnValue(
    table.website,
    value,
  );

  _is.ColumnValue<bool, bool> taxRegistered(bool value) => _is.ColumnValue(
    table.taxRegistered,
    value,
  );

  _is.ColumnValue<String, String> taxNumber(String? value) => _is.ColumnValue(
    table.taxNumber,
    value,
  );

  _is.ColumnValue<String, String> companyNumber(String? value) =>
      _is.ColumnValue(
        table.companyNumber,
        value,
      );

  _is.ColumnValue<String, String> paymentDetails(String? value) =>
      _is.ColumnValue(
        table.paymentDetails,
        value,
      );

  _is.ColumnValue<String, String> footer(String? value) => _is.ColumnValue(
    table.footer,
    value,
  );

  _is.ColumnValue<String, String> accentColor(String value) => _is.ColumnValue(
    table.accentColor,
    value,
  );

  _is.ColumnValue<String, String> logoPath(String? value) => _is.ColumnValue(
    table.logoPath,
    value,
  );

  _is.ColumnValue<String, String> logoMimeType(String? value) =>
      _is.ColumnValue(
        table.logoMimeType,
        value,
      );

  _is.ColumnValue<String, String> logoToken(String? value) => _is.ColumnValue(
    table.logoToken,
    value,
  );

  _is.ColumnValue<int, int> paymentTermsDays(int value) => _is.ColumnValue(
    table.paymentTermsDays,
    value,
  );

  _is.ColumnValue<int, int> defaultTaxRateBasisPoints(int value) =>
      _is.ColumnValue(
        table.defaultTaxRateBasisPoints,
        value,
      );

  _is.ColumnValue<
    _ixzp1aez.InvoiceTaxRoundingMethod,
    _ixzp1aez.InvoiceTaxRoundingMethod
  >
  taxRounding(_ixzp1aez.InvoiceTaxRoundingMethod value) => _is.ColumnValue(
    table.taxRounding,
    value,
  );

  _is.ColumnValue<String, String> numberPrefix(String value) => _is.ColumnValue(
    table.numberPrefix,
    value,
  );

  _is.ColumnValue<int, int> numberWidth(int value) => _is.ColumnValue(
    table.numberWidth,
    value,
  );

  _is.ColumnValue<int, int> nextNumber(int value) => _is.ColumnValue(
    table.nextNumber,
    value,
  );

  _is.ColumnValue<bool, bool> remindersEnabled(bool value) => _is.ColumnValue(
    table.remindersEnabled,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> updatedAt(DateTime value) =>
      _is.ColumnValue(
        table.updatedAt,
        value,
      );
}

class InvoiceProfileTable extends _is.Table<_is.UuidValue?> {
  InvoiceProfileTable({super.tableRelation})
    : super(tableName: 'invoice_profile') {
    updateTable = InvoiceProfileUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    tradingName = _is.ColumnString(
      'tradingName',
      this,
    );
    legalName = _is.ColumnString(
      'legalName',
      this,
    );
    address = _is.ColumnString(
      'address',
      this,
    );
    email = _is.ColumnString(
      'email',
      this,
    );
    phone = _is.ColumnString(
      'phone',
      this,
    );
    website = _is.ColumnString(
      'website',
      this,
    );
    taxRegistered = _is.ColumnBool(
      'taxRegistered',
      this,
      hasDefault: true,
    );
    taxNumber = _is.ColumnString(
      'taxNumber',
      this,
    );
    companyNumber = _is.ColumnString(
      'companyNumber',
      this,
    );
    paymentDetails = _is.ColumnString(
      'paymentDetails',
      this,
    );
    footer = _is.ColumnString(
      'footer',
      this,
    );
    accentColor = _is.ColumnString(
      'accentColor',
      this,
      hasDefault: true,
    );
    logoPath = _is.ColumnString(
      'logoPath',
      this,
    );
    logoMimeType = _is.ColumnString(
      'logoMimeType',
      this,
    );
    logoToken = _is.ColumnString(
      'logoToken',
      this,
    );
    paymentTermsDays = _is.ColumnInt(
      'paymentTermsDays',
      this,
      hasDefault: true,
    );
    defaultTaxRateBasisPoints = _is.ColumnInt(
      'defaultTaxRateBasisPoints',
      this,
      hasDefault: true,
    );
    taxRounding = _is.ColumnEnum(
      'taxRounding',
      this,
      _is.EnumSerialization.byName,
      hasDefault: true,
    );
    numberPrefix = _is.ColumnString(
      'numberPrefix',
      this,
      hasDefault: true,
    );
    numberWidth = _is.ColumnInt(
      'numberWidth',
      this,
      hasDefault: true,
    );
    nextNumber = _is.ColumnInt(
      'nextNumber',
      this,
      hasDefault: true,
    );
    remindersEnabled = _is.ColumnBool(
      'remindersEnabled',
      this,
      hasDefault: true,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
    updatedAt = _is.ColumnDateTime(
      'updatedAt',
      this,
      hasDefault: true,
    );
  }

  late final InvoiceProfileUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  /// The name customers know the business by.
  late final _is.ColumnString tradingName;

  /// The registered name, when it differs, such as "Acme Studio Ltd".
  late final _is.ColumnString legalName;

  /// Street lines, one per line, with town and postcode.
  late final _is.ColumnString address;

  late final _is.ColumnString email;

  late final _is.ColumnString phone;

  late final _is.ColumnString website;

  /// Whether the business is registered for VAT or sales tax.
  late final _is.ColumnBool taxRegistered;

  /// VAT registration number, printed on every invoice when registered.
  late final _is.ColumnString taxNumber;

  /// Companies House or other company registration number.
  late final _is.ColumnString companyNumber;

  /// Where customers pay: account name, sort code and number, IBAN.
  late final _is.ColumnString paymentDetails;

  /// Printed at the foot of every invoice.
  late final _is.ColumnString footer;

  /// The brand colour, `#RRGGBB`.
  late final _is.ColumnString accentColor;

  /// The brand colour, `#RRGGBB`.
  /// Private storage path of the logo, a PNG or JPEG.
  late final _is.ColumnString logoPath;

  late final _is.ColumnString logoMimeType;

  /// Random public name of the logo, used in emails. Changes with the logo.
  late final _is.ColumnString logoToken;

  /// Days from issue to the due date.
  late final _is.ColumnInt paymentTermsDays;

  /// Default tax rate for new lines, in basis points.
  late final _is.ColumnInt defaultTaxRateBasisPoints;

  late final _is.ColumnEnum<_ixzp1aez.InvoiceTaxRoundingMethod> taxRounding;

  /// Number series: prefix, counter width and the next counter.
  late final _is.ColumnString numberPrefix;

  late final _is.ColumnInt numberWidth;

  late final _is.ColumnInt nextNumber;

  /// Whether new invoices email the customer reminders.
  late final _is.ColumnBool remindersEnabled;

  late final _is.ColumnDateTime createdAt;

  late final _is.ColumnDateTime updatedAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    tradingName,
    legalName,
    address,
    email,
    phone,
    website,
    taxRegistered,
    taxNumber,
    companyNumber,
    paymentDetails,
    footer,
    accentColor,
    logoPath,
    logoMimeType,
    logoToken,
    paymentTermsDays,
    defaultTaxRateBasisPoints,
    taxRounding,
    numberPrefix,
    numberWidth,
    nextNumber,
    remindersEnabled,
    createdAt,
    updatedAt,
  ];
}

class InvoiceProfileInclude extends _is.IncludeObject {
  InvoiceProfileInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => InvoiceProfile.t;
}

class InvoiceProfileIncludeList extends _is.IncludeList {
  InvoiceProfileIncludeList._({
    _is.WhereExpressionBuilder<InvoiceProfileTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(InvoiceProfile.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => InvoiceProfile.t;
}

class InvoiceProfileRepository {
  const InvoiceProfileRepository._();

  /// Returns a list of [InvoiceProfile]s matching the given query parameters.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order of the items use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// The maximum number of items can be set by [limit]. If no limit is set,
  /// all items matching the query will be returned.
  ///
  /// [offset] defines how many items to skip, after which [limit] (or all)
  /// items are read from the database.
  ///
  /// ```dart
  /// var persons = await Persons.db.find(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.firstName,
  ///   limit: 100,
  /// );
  /// ```
  Future<List<InvoiceProfile>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceProfileTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceProfileTable>? orderBy,
    _is.OrderByListBuilder<InvoiceProfileTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<InvoiceProfile>(
      where: where?.call(InvoiceProfile.t),
      orderBy: orderBy?.call(InvoiceProfile.t),
      orderByList: orderByList?.call(InvoiceProfile.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [InvoiceProfile]s matching the given query parameters every time the
  /// source tables are modified.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order of the items use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// The maximum number of items can be set by [limit]. If no limit is set,
  /// all items matching the query will be returned.
  ///
  /// [offset] defines how many items to skip, after which [limit] (or all)
  /// items are read from the database.
  ///
  /// Use [throttle] to specify the minimum interval between queries. It can
  /// also be set to `null`, in which case the stream will only be throttled
  /// when its subscription is paused.
  ///
  /// Source tables are collected from the queried table, [where], [orderBy],
  /// [orderByList], and the [include] graph. [alsoTriggerOnTables] is added
  /// to that set. Pass [Table] instances such as `InvoiceProfile.t`.
  ///
  /// Raw [Expression] SQL is not inspected. Tables referenced only in raw
  /// SQL must be passed via [alsoTriggerOnTables].
  ///
  /// The stream always reads committed state and never joins an ambient
  /// [Transaction]. Emissions for a write fire after that write commits.
  ///
  /// Currently only supported on SQLite. Calling this method on PostgreSQL
  /// throws an [UnsupportedError].
  ///
  /// ```dart
  /// var subscription = Persons.db.watch(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.firstName,
  ///   limit: 100,
  /// ).listen((persons) {
  ///   // Handle the latest matching rows.
  /// });
  /// ```
  _ida.Stream<List<InvoiceProfile>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceProfileTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceProfileTable>? orderBy,
    _is.OrderByListBuilder<InvoiceProfileTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<InvoiceProfile>(
      where: where?.call(InvoiceProfile.t),
      orderBy: orderBy?.call(InvoiceProfile.t),
      orderByList: orderByList?.call(InvoiceProfile.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [InvoiceProfile] matching the given query parameters.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// [offset] defines how many items to skip, after which the next one will be picked.
  ///
  /// ```dart
  /// var youngestPerson = await Persons.db.findFirstRow(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.age,
  /// );
  /// ```
  Future<InvoiceProfile?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceProfileTable>? where,
    int? offset,
    _is.OrderByBuilder<InvoiceProfileTable>? orderBy,
    _is.OrderByListBuilder<InvoiceProfileTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<InvoiceProfile>(
      where: where?.call(InvoiceProfile.t),
      orderBy: orderBy?.call(InvoiceProfile.t),
      orderByList: orderByList?.call(InvoiceProfile.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [InvoiceProfile] by its [id] or null if no such row exists.
  Future<InvoiceProfile?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<InvoiceProfile>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [InvoiceProfile]s in the list and returns the inserted rows.
  ///
  /// The returned [InvoiceProfile]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// insert, none of the rows will be inserted.
  ///
  /// If [ignoreConflicts] is set to `true`, rows that conflict with existing
  /// rows are silently skipped, and only the successfully inserted rows are
  /// returned.
  ///
  /// If [noReturn] is set to `true`, the inserted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceProfile>> insert(
    _is.DatabaseSession session,
    List<InvoiceProfile> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<InvoiceProfile>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [InvoiceProfile] and returns the inserted row.
  ///
  /// The returned [InvoiceProfile] will have its `id` field set.
  Future<InvoiceProfile> insertRow(
    _is.DatabaseSession session,
    InvoiceProfile row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<InvoiceProfile>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [InvoiceProfile]s in the list and returns the resulting rows.
  ///
  /// If a row conflicts on the given [conflictColumns], the existing row is
  /// updated with the new values. Otherwise, a new row is inserted.
  ///
  /// If [updateColumns] is provided, only those columns will be updated on
  /// conflict. If null, all non-conflict, non-id columns are updated.
  ///
  /// If [updateWhere] is provided, the update only applies to rows matching the
  /// given expression. Conflicting rows that don't match are skipped and not
  /// returned, so the resulting list may be shorter than [rows].
  ///
  /// The returned [InvoiceProfile]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceProfile>> upsert(
    _is.DatabaseSession session,
    List<InvoiceProfile> rows, {
    required _is.ColumnSelections<InvoiceProfileTable> conflictColumns,
    _is.ColumnSelections<InvoiceProfileTable>? updateColumns,
    _is.WhereExpressionBuilder<InvoiceProfileTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<InvoiceProfile>(
      rows,
      conflictColumns: conflictColumns(InvoiceProfile.t),
      updateColumns: updateColumns?.call(InvoiceProfile.t),
      updateWhere: updateWhere?.call(InvoiceProfile.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [InvoiceProfile] and returns the resulting row.
  ///
  /// If the row conflicts on the given [conflictColumns], the existing row is
  /// updated. Otherwise, a new row is inserted.
  ///
  /// If [updateColumns] is provided, only those columns will be updated on
  /// conflict. If null, all non-conflict, non-id columns are updated.
  ///
  /// If [updateWhere] is provided, the update only applies when the existing
  /// row matches the expression. Returns `null` if no row was affected — for
  /// example when [updateWhere] does not match the conflicting row.
  ///
  /// The returned [InvoiceProfile] will have its `id` field set.
  Future<InvoiceProfile?> upsertRow(
    _is.DatabaseSession session,
    InvoiceProfile row, {
    required _is.ColumnSelections<InvoiceProfileTable> conflictColumns,
    _is.ColumnSelections<InvoiceProfileTable>? updateColumns,
    _is.WhereExpressionBuilder<InvoiceProfileTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<InvoiceProfile>(
      row,
      conflictColumns: conflictColumns(InvoiceProfile.t),
      updateColumns: updateColumns?.call(InvoiceProfile.t),
      updateWhere: updateWhere?.call(InvoiceProfile.t),
      transaction: transaction,
    );
  }

  /// Updates all [InvoiceProfile]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceProfile>> update(
    _is.DatabaseSession session,
    List<InvoiceProfile> rows, {
    _is.ColumnSelections<InvoiceProfileTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<InvoiceProfile>(
      rows,
      columns: columns?.call(InvoiceProfile.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [InvoiceProfile]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<InvoiceProfile> updateRow(
    _is.DatabaseSession session,
    InvoiceProfile row, {
    _is.ColumnSelections<InvoiceProfileTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<InvoiceProfile>(
      row,
      columns: columns?.call(InvoiceProfile.t),
      transaction: transaction,
    );
  }

  /// Updates a single [InvoiceProfile] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<InvoiceProfile?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<InvoiceProfileUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<InvoiceProfile>(
      id,
      columnValues: columnValues(InvoiceProfile.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [InvoiceProfile]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceProfile>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<InvoiceProfileUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<InvoiceProfileTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceProfileTable>? orderBy,
    _is.OrderByListBuilder<InvoiceProfileTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<InvoiceProfile>(
      columnValues: columnValues(InvoiceProfile.t.updateTable),
      where: where(InvoiceProfile.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(InvoiceProfile.t),
      orderByList: orderByList?.call(InvoiceProfile.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [InvoiceProfile]s in the list and returns the deleted rows.
  ///
  /// To specify the order of the returned rows use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// This is an atomic operation, meaning that if one of the rows fail to
  /// be deleted, none of the rows will be deleted.
  ///
  /// If [noReturn] is set to `true`, the deleted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceProfile>> delete(
    _is.DatabaseSession session,
    List<InvoiceProfile> rows, {
    _is.OrderByBuilder<InvoiceProfileTable>? orderBy,
    _is.OrderByListBuilder<InvoiceProfileTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<InvoiceProfile>(
      rows,
      orderBy: orderBy?.call(InvoiceProfile.t),
      orderByList: orderByList?.call(InvoiceProfile.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [InvoiceProfile].
  Future<InvoiceProfile> deleteRow(
    _is.DatabaseSession session,
    InvoiceProfile row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<InvoiceProfile>(
      row,
      transaction: transaction,
    );
  }

  /// Deletes all rows matching the [where] expression.
  ///
  /// To specify the order of the returned rows use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// If [noReturn] is set to `true`, the deleted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceProfile>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<InvoiceProfileTable> where,
    _is.OrderByBuilder<InvoiceProfileTable>? orderBy,
    _is.OrderByListBuilder<InvoiceProfileTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<InvoiceProfile>(
      where: where(InvoiceProfile.t),
      orderBy: orderBy?.call(InvoiceProfile.t),
      orderByList: orderByList?.call(InvoiceProfile.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceProfileTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<InvoiceProfile>(
      where: where?.call(InvoiceProfile.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [InvoiceProfile] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<InvoiceProfileTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<InvoiceProfile>(
      where: where(InvoiceProfile.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
