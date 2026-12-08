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

/// A new contact, or the whole of an existing one's details.
abstract class ContactInput
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ContactInput._({
    this.contactId,
    required this.name,
    this.email,
    this.phone,
    this.taxNumber,
    this.addressLines,
    this.city,
    this.region,
    this.postalCode,
    this.countryCode,
  });

  factory ContactInput({
    _isc.UuidValue? contactId,
    required String name,
    String? email,
    String? phone,
    String? taxNumber,
    String? addressLines,
    String? city,
    String? region,
    String? postalCode,
    String? countryCode,
  }) = _ContactInputImpl;

  factory ContactInput.fromJson(Map<String, dynamic> jsonSerialization) {
    return ContactInput(
      contactId: jsonSerialization['contactId'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(
              jsonSerialization['contactId'],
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
    );
  }

  /// Null makes a new contact.
  _isc.UuidValue? contactId;

  String name;

  String? email;

  String? phone;

  String? taxNumber;

  String? addressLines;

  String? city;

  String? region;

  String? postalCode;

  String? countryCode;

  /// Returns a shallow copy of this [ContactInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ContactInput copyWith({
    _isc.UuidValue? contactId = const _isc.$UndefinedUuidValue(),
    String? name,
    String? email,
    String? phone,
    String? taxNumber,
    String? addressLines,
    String? city,
    String? region,
    String? postalCode,
    String? countryCode,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ContactInput',
      if (contactId != null) 'contactId': contactId?.toJson(),
      'name': name,
      if (email != null) 'email': email,
      if (phone != null) 'phone': phone,
      if (taxNumber != null) 'taxNumber': taxNumber,
      if (addressLines != null) 'addressLines': addressLines,
      if (city != null) 'city': city,
      if (region != null) 'region': region,
      if (postalCode != null) 'postalCode': postalCode,
      if (countryCode != null) 'countryCode': countryCode,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ContactInput',
      if (contactId != null) 'contactId': contactId?.toJson(),
      'name': name,
      if (email != null) 'email': email,
      if (phone != null) 'phone': phone,
      if (taxNumber != null) 'taxNumber': taxNumber,
      if (addressLines != null) 'addressLines': addressLines,
      if (city != null) 'city': city,
      if (region != null) 'region': region,
      if (postalCode != null) 'postalCode': postalCode,
      if (countryCode != null) 'countryCode': countryCode,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ContactInputImpl extends ContactInput {
  _ContactInputImpl({
    _isc.UuidValue? contactId,
    required String name,
    String? email,
    String? phone,
    String? taxNumber,
    String? addressLines,
    String? city,
    String? region,
    String? postalCode,
    String? countryCode,
  }) : super._(
         contactId: contactId,
         name: name,
         email: email,
         phone: phone,
         taxNumber: taxNumber,
         addressLines: addressLines,
         city: city,
         region: region,
         postalCode: postalCode,
         countryCode: countryCode,
       );

  /// Returns a shallow copy of this [ContactInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ContactInput copyWith({
    _isc.UuidValue? contactId = const _isc.$UndefinedUuidValue(),
    String? name,
    Object? email = _Undefined,
    Object? phone = _Undefined,
    Object? taxNumber = _Undefined,
    Object? addressLines = _Undefined,
    Object? city = _Undefined,
    Object? region = _Undefined,
    Object? postalCode = _Undefined,
    Object? countryCode = _Undefined,
  }) {
    return ContactInput(
      contactId: contactId is _isc.UndefinedSentinel
          ? this.contactId
          : contactId,
      name: name ?? this.name,
      email: email is String? ? email : this.email,
      phone: phone is String? ? phone : this.phone,
      taxNumber: taxNumber is String? ? taxNumber : this.taxNumber,
      addressLines: addressLines is String? ? addressLines : this.addressLines,
      city: city is String? ? city : this.city,
      region: region is String? ? region : this.region,
      postalCode: postalCode is String? ? postalCode : this.postalCode,
      countryCode: countryCode is String? ? countryCode : this.countryCode,
    );
  }
}
