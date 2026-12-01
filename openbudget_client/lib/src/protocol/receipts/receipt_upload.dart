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

abstract class ReceiptUpload
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ReceiptUpload._({
    required this.receiptId,
    required this.uploadDescription,
  });

  factory ReceiptUpload({
    required _isc.UuidValue receiptId,
    required String uploadDescription,
  }) = _ReceiptUploadImpl;

  factory ReceiptUpload.fromJson(Map<String, dynamic> jsonSerialization) {
    return ReceiptUpload(
      receiptId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['receiptId'],
      ),
      uploadDescription: jsonSerialization['uploadDescription'] as String,
    );
  }

  _isc.UuidValue receiptId;

  String uploadDescription;

  /// Returns a shallow copy of this [ReceiptUpload]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ReceiptUpload copyWith({
    _isc.UuidValue? receiptId,
    String? uploadDescription,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ReceiptUpload',
      'receiptId': receiptId.toJson(),
      'uploadDescription': uploadDescription,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ReceiptUpload',
      'receiptId': receiptId.toJson(),
      'uploadDescription': uploadDescription,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _ReceiptUploadImpl extends ReceiptUpload {
  _ReceiptUploadImpl({
    required _isc.UuidValue receiptId,
    required String uploadDescription,
  }) : super._(
         receiptId: receiptId,
         uploadDescription: uploadDescription,
       );

  /// Returns a shallow copy of this [ReceiptUpload]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ReceiptUpload copyWith({
    _isc.UuidValue? receiptId,
    String? uploadDescription,
  }) {
    return ReceiptUpload(
      receiptId: receiptId ?? this.receiptId,
      uploadDescription: uploadDescription ?? this.uploadDescription,
    );
  }
}
