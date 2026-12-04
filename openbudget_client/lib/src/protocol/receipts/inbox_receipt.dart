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

/// A saved original in a personal budget's private receipt inbox.
abstract class InboxReceipt
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  InboxReceipt._({
    required this.id,
    required this.fileName,
    required this.mimeType,
    required this.sizeBytes,
    required this.keptAt,
  });

  factory InboxReceipt({
    required _isc.UuidValue id,
    required String fileName,
    required String mimeType,
    required int sizeBytes,
    required DateTime keptAt,
  }) = _InboxReceiptImpl;

  factory InboxReceipt.fromJson(Map<String, dynamic> jsonSerialization) {
    return InboxReceipt(
      id: _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      fileName: jsonSerialization['fileName'] as String,
      mimeType: jsonSerialization['mimeType'] as String,
      sizeBytes: jsonSerialization['sizeBytes'] as int,
      keptAt: _isc.DateTimeJsonExtension.fromJson(jsonSerialization['keptAt']),
    );
  }

  _isc.UuidValue id;

  String fileName;

  String mimeType;

  int sizeBytes;

  DateTime keptAt;

  /// Returns a shallow copy of this [InboxReceipt]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  InboxReceipt copyWith({
    _isc.UuidValue? id,
    String? fileName,
    String? mimeType,
    int? sizeBytes,
    DateTime? keptAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InboxReceipt',
      'id': id.toJson(),
      'fileName': fileName,
      'mimeType': mimeType,
      'sizeBytes': sizeBytes,
      'keptAt': keptAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InboxReceipt',
      'id': id.toJson(),
      'fileName': fileName,
      'mimeType': mimeType,
      'sizeBytes': sizeBytes,
      'keptAt': keptAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _InboxReceiptImpl extends InboxReceipt {
  _InboxReceiptImpl({
    required _isc.UuidValue id,
    required String fileName,
    required String mimeType,
    required int sizeBytes,
    required DateTime keptAt,
  }) : super._(
         id: id,
         fileName: fileName,
         mimeType: mimeType,
         sizeBytes: sizeBytes,
         keptAt: keptAt,
       );

  /// Returns a shallow copy of this [InboxReceipt]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  InboxReceipt copyWith({
    _isc.UuidValue? id,
    String? fileName,
    String? mimeType,
    int? sizeBytes,
    DateTime? keptAt,
  }) {
    return InboxReceipt(
      id: id ?? this.id,
      fileName: fileName ?? this.fileName,
      mimeType: mimeType ?? this.mimeType,
      sizeBytes: sizeBytes ?? this.sizeBytes,
      keptAt: keptAt ?? this.keptAt,
    );
  }
}
