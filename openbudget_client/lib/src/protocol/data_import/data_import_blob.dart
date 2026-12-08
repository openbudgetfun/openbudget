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

/// A piece of an import's working data: an uploaded file's part, base64
/// encoded, or the read bundle as JSON. Deleted when the import finishes or
/// is discarded. Never returned to clients.
abstract class DataImportBlob
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  DataImportBlob._({
    this.id,
    required this.dataImportId,
    required this.name,
    required this.partIndex,
    required this.content,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory DataImportBlob({
    _isc.UuidValue? id,
    required _isc.UuidValue dataImportId,
    required String name,
    required int partIndex,
    required String content,
    DateTime? createdAt,
  }) = _DataImportBlobImpl;

  factory DataImportBlob.fromJson(Map<String, dynamic> jsonSerialization) {
    return DataImportBlob(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      dataImportId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['dataImportId'],
      ),
      name: jsonSerialization['name'] as String,
      partIndex: jsonSerialization['partIndex'] as int,
      content: jsonSerialization['content'] as String,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  /// The database id, set if the object has been inserted into the
  /// database or if it has been fetched from the database. Otherwise,
  /// the id will be null.
  _isc.UuidValue? id;

  _isc.UuidValue dataImportId;

  /// The file name, or `bundle` for the read bundle.
  String name;

  int partIndex;

  String content;

  DateTime createdAt;

  /// Returns a shallow copy of this [DataImportBlob]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  DataImportBlob copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? dataImportId,
    String? name,
    int? partIndex,
    String? content,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DataImportBlob',
      if (id != null) 'id': id?.toJson(),
      'dataImportId': dataImportId.toJson(),
      'name': name,
      'partIndex': partIndex,
      'content': content,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DataImportBlob',
      if (id != null) 'id': id?.toJson(),
      'dataImportId': dataImportId.toJson(),
      'name': name,
      'partIndex': partIndex,
      'content': content,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _DataImportBlobImpl extends DataImportBlob {
  _DataImportBlobImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue dataImportId,
    required String name,
    required int partIndex,
    required String content,
    DateTime? createdAt,
  }) : super._(
         id: id,
         dataImportId: dataImportId,
         name: name,
         partIndex: partIndex,
         content: content,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [DataImportBlob]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  DataImportBlob copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? dataImportId,
    String? name,
    int? partIndex,
    String? content,
    DateTime? createdAt,
  }) {
    return DataImportBlob(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      dataImportId: dataImportId ?? this.dataImportId,
      name: name ?? this.name,
      partIndex: partIndex ?? this.partIndex,
      content: content ?? this.content,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}
