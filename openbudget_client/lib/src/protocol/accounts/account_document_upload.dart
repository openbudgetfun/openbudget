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

/// Where to send the bytes of a document before keeping it.
abstract class AccountDocumentUpload
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  AccountDocumentUpload._({
    required this.documentId,
    required this.uploadDescription,
  });

  factory AccountDocumentUpload({
    required _isc.UuidValue documentId,
    required String uploadDescription,
  }) = _AccountDocumentUploadImpl;

  factory AccountDocumentUpload.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return AccountDocumentUpload(
      documentId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['documentId'],
      ),
      uploadDescription: jsonSerialization['uploadDescription'] as String,
    );
  }

  _isc.UuidValue documentId;

  String uploadDescription;

  /// Returns a shallow copy of this [AccountDocumentUpload]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  AccountDocumentUpload copyWith({
    _isc.UuidValue? documentId,
    String? uploadDescription,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AccountDocumentUpload',
      'documentId': documentId.toJson(),
      'uploadDescription': uploadDescription,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'AccountDocumentUpload',
      'documentId': documentId.toJson(),
      'uploadDescription': uploadDescription,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _AccountDocumentUploadImpl extends AccountDocumentUpload {
  _AccountDocumentUploadImpl({
    required _isc.UuidValue documentId,
    required String uploadDescription,
  }) : super._(
         documentId: documentId,
         uploadDescription: uploadDescription,
       );

  /// Returns a shallow copy of this [AccountDocumentUpload]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  AccountDocumentUpload copyWith({
    _isc.UuidValue? documentId,
    String? uploadDescription,
  }) {
    return AccountDocumentUpload(
      documentId: documentId ?? this.documentId,
      uploadDescription: uploadDescription ?? this.uploadDescription,
    );
  }
}
