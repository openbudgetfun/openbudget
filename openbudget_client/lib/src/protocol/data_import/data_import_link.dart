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

/// A record another app had, and the row an import made for it. Running the
/// same import again skips every linked record, so it adds only what is new.
abstract class DataImportLink
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  DataImportLink._({
    this.id,
    required this.entityId,
    required this.scope,
    required this.kind,
    required this.sourceId,
    this.targetId,
    required this.dataImportId,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory DataImportLink({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required String scope,
    required String kind,
    required String sourceId,
    _isc.UuidValue? targetId,
    required _isc.UuidValue dataImportId,
    DateTime? createdAt,
  }) = _DataImportLinkImpl;

  factory DataImportLink.fromJson(Map<String, dynamic> jsonSerialization) {
    return DataImportLink(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      scope: jsonSerialization['scope'] as String,
      kind: jsonSerialization['kind'] as String,
      sourceId: jsonSerialization['sourceId'] as String,
      targetId: jsonSerialization['targetId'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['targetId']),
      dataImportId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['dataImportId'],
      ),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  /// The database id, set if the object has been inserted into the
  /// database or if it has been fetched from the database. Otherwise,
  /// the id will be null.
  _isc.UuidValue? id;

  _isc.UuidValue entityId;

  /// The source family and its scope, such as `ynab:<plan id>` or `monarch`.
  String scope;

  /// account, category, envelope, goal, transaction, transfer, allocation,
  /// contact or invoice.
  String kind;

  String sourceId;

  /// The row made. Null when the record could not be written and was
  /// skipped, so later steps do not retry it forever.
  _isc.UuidValue? targetId;

  _isc.UuidValue dataImportId;

  DateTime createdAt;

  /// Returns a shallow copy of this [DataImportLink]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  DataImportLink copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    String? scope,
    String? kind,
    String? sourceId,
    _isc.UuidValue? targetId = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? dataImportId,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DataImportLink',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'scope': scope,
      'kind': kind,
      'sourceId': sourceId,
      if (targetId != null) 'targetId': targetId?.toJson(),
      'dataImportId': dataImportId.toJson(),
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DataImportLink',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'scope': scope,
      'kind': kind,
      'sourceId': sourceId,
      if (targetId != null) 'targetId': targetId?.toJson(),
      'dataImportId': dataImportId.toJson(),
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _DataImportLinkImpl extends DataImportLink {
  _DataImportLinkImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required String scope,
    required String kind,
    required String sourceId,
    _isc.UuidValue? targetId,
    required _isc.UuidValue dataImportId,
    DateTime? createdAt,
  }) : super._(
         id: id,
         entityId: entityId,
         scope: scope,
         kind: kind,
         sourceId: sourceId,
         targetId: targetId,
         dataImportId: dataImportId,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [DataImportLink]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  DataImportLink copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    String? scope,
    String? kind,
    String? sourceId,
    _isc.UuidValue? targetId = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? dataImportId,
    DateTime? createdAt,
  }) {
    return DataImportLink(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      scope: scope ?? this.scope,
      kind: kind ?? this.kind,
      sourceId: sourceId ?? this.sourceId,
      targetId: targetId is _isc.UndefinedSentinel ? this.targetId : targetId,
      dataImportId: dataImportId ?? this.dataImportId,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}
