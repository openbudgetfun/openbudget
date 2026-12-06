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

/// A customer or supplier of an entity: who an invoice is to.
///
/// Invoices copy the customer's details when they are issued, so editing or
/// archiving a contact never changes an invoice already sent.
abstract class Contact
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  Contact._({
    this.id,
    required this.entityId,
    required this.name,
    this.email,
    this.phone,
    this.taxNumber,
    this.addressLines,
    this.city,
    this.region,
    this.postalCode,
    this.countryCode,
    bool? isCustomer,
    bool? isSupplier,
    this.sourceId,
    this.archivedAt,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : isCustomer = isCustomer ?? true,
       isSupplier = isSupplier ?? false,
       createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory Contact({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required String name,
    String? email,
    String? phone,
    String? taxNumber,
    String? addressLines,
    String? city,
    String? region,
    String? postalCode,
    String? countryCode,
    bool? isCustomer,
    bool? isSupplier,
    String? sourceId,
    DateTime? archivedAt,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _ContactImpl;

  factory Contact.fromJson(Map<String, dynamic> jsonSerialization) {
    return Contact(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      name: jsonSerialization['name'] as String,
      email: jsonSerialization['email'] as String?,
      phone: jsonSerialization['phone'] as String?,
      taxNumber: jsonSerialization['taxNumber'] as String?,
      addressLines: jsonSerialization['addressLines'] as String?,
      city: jsonSerialization['city'] as String?,
      region: jsonSerialization['region'] as String?,
      postalCode: jsonSerialization['postalCode'] as String?,
      countryCode: jsonSerialization['countryCode'] as String?,
      isCustomer: jsonSerialization['isCustomer'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['isCustomer']),
      isSupplier: jsonSerialization['isSupplier'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['isSupplier']),
      sourceId: jsonSerialization['sourceId'] as String?,
      archivedAt: jsonSerialization['archivedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['archivedAt'],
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

  /// The name printed on invoices: a person or a business.
  String name;

  /// Where invoices and reminders are emailed.
  String? email;

  String? phone;

  /// The customer's VAT or tax number, for business customers.
  String? taxNumber;

  /// Street lines, one per line.
  String? addressLines;

  String? city;

  String? region;

  String? postalCode;

  /// ISO 3166-1 alpha-2, upper case.
  String? countryCode;

  bool isCustomer;

  bool isSupplier;

  /// The record's id in the tool it was imported from, so a second import
  /// updates instead of duplicating.
  String? sourceId;

  DateTime? archivedAt;

  DateTime createdAt;

  DateTime updatedAt;

  /// Returns a shallow copy of this [Contact]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  Contact copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    String? name,
    String? email,
    String? phone,
    String? taxNumber,
    String? addressLines,
    String? city,
    String? region,
    String? postalCode,
    String? countryCode,
    bool? isCustomer,
    bool? isSupplier,
    String? sourceId,
    DateTime? archivedAt = const _isc.$UndefinedDateTime(),
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'Contact',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'name': name,
      if (email != null) 'email': email,
      if (phone != null) 'phone': phone,
      if (taxNumber != null) 'taxNumber': taxNumber,
      if (addressLines != null) 'addressLines': addressLines,
      if (city != null) 'city': city,
      if (region != null) 'region': region,
      if (postalCode != null) 'postalCode': postalCode,
      if (countryCode != null) 'countryCode': countryCode,
      'isCustomer': isCustomer,
      'isSupplier': isSupplier,
      if (sourceId != null) 'sourceId': sourceId,
      if (archivedAt != null) 'archivedAt': archivedAt?.toJson(),
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'Contact',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'name': name,
      if (email != null) 'email': email,
      if (phone != null) 'phone': phone,
      if (taxNumber != null) 'taxNumber': taxNumber,
      if (addressLines != null) 'addressLines': addressLines,
      if (city != null) 'city': city,
      if (region != null) 'region': region,
      if (postalCode != null) 'postalCode': postalCode,
      if (countryCode != null) 'countryCode': countryCode,
      'isCustomer': isCustomer,
      'isSupplier': isSupplier,
      if (sourceId != null) 'sourceId': sourceId,
      if (archivedAt != null) 'archivedAt': archivedAt?.toJson(),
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

class _ContactImpl extends Contact {
  _ContactImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required String name,
    String? email,
    String? phone,
    String? taxNumber,
    String? addressLines,
    String? city,
    String? region,
    String? postalCode,
    String? countryCode,
    bool? isCustomer,
    bool? isSupplier,
    String? sourceId,
    DateTime? archivedAt,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         name: name,
         email: email,
         phone: phone,
         taxNumber: taxNumber,
         addressLines: addressLines,
         city: city,
         region: region,
         postalCode: postalCode,
         countryCode: countryCode,
         isCustomer: isCustomer,
         isSupplier: isSupplier,
         sourceId: sourceId,
         archivedAt: archivedAt,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [Contact]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  Contact copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    String? name,
    Object? email = _Undefined,
    Object? phone = _Undefined,
    Object? taxNumber = _Undefined,
    Object? addressLines = _Undefined,
    Object? city = _Undefined,
    Object? region = _Undefined,
    Object? postalCode = _Undefined,
    Object? countryCode = _Undefined,
    bool? isCustomer,
    bool? isSupplier,
    Object? sourceId = _Undefined,
    DateTime? archivedAt = const _isc.$UndefinedDateTime(),
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return Contact(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      name: name ?? this.name,
      email: email is String? ? email : this.email,
      phone: phone is String? ? phone : this.phone,
      taxNumber: taxNumber is String? ? taxNumber : this.taxNumber,
      addressLines: addressLines is String? ? addressLines : this.addressLines,
      city: city is String? ? city : this.city,
      region: region is String? ? region : this.region,
      postalCode: postalCode is String? ? postalCode : this.postalCode,
      countryCode: countryCode is String? ? countryCode : this.countryCode,
      isCustomer: isCustomer ?? this.isCustomer,
      isSupplier: isSupplier ?? this.isSupplier,
      sourceId: sourceId is String? ? sourceId : this.sourceId,
      archivedAt: archivedAt is _isc.UndefinedSentinel
          ? this.archivedAt
          : archivedAt,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}
