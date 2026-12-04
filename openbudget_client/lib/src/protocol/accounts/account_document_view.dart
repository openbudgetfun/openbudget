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

/// A kept original of one account, without its contents.
abstract class AccountDocumentView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  AccountDocumentView._({
    required this.id,
    required this.accountId,
    required this.fileName,
    required this.mimeType,
    required this.sizeBytes,
    required this.createdAt,
  });

  factory AccountDocumentView({
    required _isc.UuidValue id,
    required _isc.UuidValue accountId,
    required String fileName,
    required String mimeType,
    required int sizeBytes,
    required DateTime createdAt,
  }) = _AccountDocumentViewImpl;

  factory AccountDocumentView.fromJson(Map<String, dynamic> jsonSerialization) {
    return AccountDocumentView(
      id: _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      accountId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['accountId'],
      ),
      fileName: jsonSerialization['fileName'] as String,
      mimeType: jsonSerialization['mimeType'] as String,
      sizeBytes: jsonSerialization['sizeBytes'] as int,
      createdAt: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['createdAt'],
      ),
    );
  }

  _isc.UuidValue id;

  _isc.UuidValue accountId;

  String fileName;

  String mimeType;

  int sizeBytes;

  DateTime createdAt;

  /// Returns a shallow copy of this [AccountDocumentView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  AccountDocumentView copyWith({
    _isc.UuidValue? id,
    _isc.UuidValue? accountId,
    String? fileName,
    String? mimeType,
    int? sizeBytes,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AccountDocumentView',
      'id': id.toJson(),
      'accountId': accountId.toJson(),
      'fileName': fileName,
      'mimeType': mimeType,
      'sizeBytes': sizeBytes,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'AccountDocumentView',
      'id': id.toJson(),
      'accountId': accountId.toJson(),
      'fileName': fileName,
      'mimeType': mimeType,
      'sizeBytes': sizeBytes,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _AccountDocumentViewImpl extends AccountDocumentView {
  _AccountDocumentViewImpl({
    required _isc.UuidValue id,
    required _isc.UuidValue accountId,
    required String fileName,
    required String mimeType,
    required int sizeBytes,
    required DateTime createdAt,
  }) : super._(
         id: id,
         accountId: accountId,
         fileName: fileName,
         mimeType: mimeType,
         sizeBytes: sizeBytes,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [AccountDocumentView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  AccountDocumentView copyWith({
    _isc.UuidValue? id,
    _isc.UuidValue? accountId,
    String? fileName,
    String? mimeType,
    int? sizeBytes,
    DateTime? createdAt,
  }) {
    return AccountDocumentView(
      id: id ?? this.id,
      accountId: accountId ?? this.accountId,
      fileName: fileName ?? this.fileName,
      mimeType: mimeType ?? this.mimeType,
      sizeBytes: sizeBytes ?? this.sizeBytes,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}
