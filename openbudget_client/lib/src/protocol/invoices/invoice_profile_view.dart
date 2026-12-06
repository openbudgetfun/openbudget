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

import '../invoices/invoice_profile.dart' as _ij1uide7;

/// The invoice profile with a preview of the next number and the logo's
/// public address.
abstract class InvoiceProfileView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InvoiceProfileView._({
    required this.profile,
    required this.saved,
    required this.nextNumberPreview,
    required this.lowestNextNumber,
    this.logoUrl,
  });

  factory InvoiceProfileView({
    required _ij1uide7.InvoiceProfile profile,
    required bool saved,
    required String nextNumberPreview,
    required int lowestNextNumber,
    String? logoUrl,
  }) = _InvoiceProfileViewImpl;

  factory InvoiceProfileView.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceProfileView(
      profile: _irkl4crj.Protocol().deserialize<_ij1uide7.InvoiceProfile>(
        jsonSerialization['profile'],
      ),
      saved: _isc.BoolJsonExtension.fromJson(jsonSerialization['saved']),
      nextNumberPreview: jsonSerialization['nextNumberPreview'] as String,
      lowestNextNumber: jsonSerialization['lowestNextNumber'] as int,
      logoUrl: jsonSerialization['logoUrl'] as String?,
    );
  }

  _ij1uide7.InvoiceProfile profile;

  /// False until the owner saves the profile for the first time.
  bool saved;

  String nextNumberPreview;

  /// The lowest next number the series may be set to.
  int lowestNextNumber;

  String? logoUrl;

  /// Returns a shallow copy of this [InvoiceProfileView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InvoiceProfileView copyWith({
    _ij1uide7.InvoiceProfile? profile,
    bool? saved,
    String? nextNumberPreview,
    int? lowestNextNumber,
    String? logoUrl,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceProfileView',
      'profile': profile.toJson(),
      'saved': saved,
      'nextNumberPreview': nextNumberPreview,
      'lowestNextNumber': lowestNextNumber,
      if (logoUrl != null) 'logoUrl': logoUrl,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceProfileView',
      'profile': profile.toJsonForProtocol(),
      'saved': saved,
      'nextNumberPreview': nextNumberPreview,
      'lowestNextNumber': lowestNextNumber,
      if (logoUrl != null) 'logoUrl': logoUrl,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoiceProfileViewImpl extends InvoiceProfileView {
  _InvoiceProfileViewImpl({
    required _ij1uide7.InvoiceProfile profile,
    required bool saved,
    required String nextNumberPreview,
    required int lowestNextNumber,
    String? logoUrl,
  }) : super._(
         profile: profile,
         saved: saved,
         nextNumberPreview: nextNumberPreview,
         lowestNextNumber: lowestNextNumber,
         logoUrl: logoUrl,
       );

  /// Returns a shallow copy of this [InvoiceProfileView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InvoiceProfileView copyWith({
    _ij1uide7.InvoiceProfile? profile,
    bool? saved,
    String? nextNumberPreview,
    int? lowestNextNumber,
    Object? logoUrl = _Undefined,
  }) {
    return InvoiceProfileView(
      profile: profile ?? this.profile.copyWith(),
      saved: saved ?? this.saved,
      nextNumberPreview: nextNumberPreview ?? this.nextNumberPreview,
      lowestNextNumber: lowestNextNumber ?? this.lowestNextNumber,
      logoUrl: logoUrl is String? ? logoUrl : this.logoUrl,
    );
  }
}
