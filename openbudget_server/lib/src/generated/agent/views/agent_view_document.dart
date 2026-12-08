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
import 'package:serverpod/serverpod.dart' as _is;

/// A saved agent view as its owner reads it.
abstract class AgentViewDocument
    implements _is.SerializableModel, _is.ProtocolSerialization {
  AgentViewDocument._({
    required this.id,
    required this.title,
    required this.source,
    required this.dataJson,
    this.appName,
    this.entityId,
    required this.createdAt,
    required this.expiresAt,
  });

  factory AgentViewDocument({
    required _is.UuidValue id,
    required String title,
    required String source,
    required String dataJson,
    String? appName,
    _is.UuidValue? entityId,
    required DateTime createdAt,
    required DateTime expiresAt,
  }) = _AgentViewDocumentImpl;

  factory AgentViewDocument.fromJson(Map<String, dynamic> jsonSerialization) {
    return AgentViewDocument(
      id: _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      title: jsonSerialization['title'] as String,
      source: jsonSerialization['source'] as String,
      dataJson: jsonSerialization['dataJson'] as String,
      appName: jsonSerialization['appName'] as String?,
      entityId: jsonSerialization['entityId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['entityId']),
      createdAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['createdAt'],
      ),
      expiresAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['expiresAt'],
      ),
    );
  }

  _is.UuidValue id;

  String title;

  String source;

  /// The data the document reads, as a JSON object.
  String dataJson;

  String? appName;

  _is.UuidValue? entityId;

  DateTime createdAt;

  DateTime expiresAt;

  /// Returns a shallow copy of this [AgentViewDocument]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  AgentViewDocument copyWith({
    _is.UuidValue? id,
    String? title,
    String? source,
    String? dataJson,
    String? appName,
    _is.UuidValue? entityId = const _is.$UndefinedUuidValue(),
    DateTime? createdAt,
    DateTime? expiresAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AgentViewDocument',
      'id': id.toJson(),
      'title': title,
      'source': source,
      'dataJson': dataJson,
      if (appName != null) 'appName': appName,
      if (entityId != null) 'entityId': entityId?.toJson(),
      'createdAt': createdAt.toJson(),
      'expiresAt': expiresAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'AgentViewDocument',
      'id': id.toJson(),
      'title': title,
      'source': source,
      'dataJson': dataJson,
      if (appName != null) 'appName': appName,
      if (entityId != null) 'entityId': entityId?.toJson(),
      'createdAt': createdAt.toJson(),
      'expiresAt': expiresAt.toJson(),
    };
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _AgentViewDocumentImpl extends AgentViewDocument {
  _AgentViewDocumentImpl({
    required _is.UuidValue id,
    required String title,
    required String source,
    required String dataJson,
    String? appName,
    _is.UuidValue? entityId,
    required DateTime createdAt,
    required DateTime expiresAt,
  }) : super._(
         id: id,
         title: title,
         source: source,
         dataJson: dataJson,
         appName: appName,
         entityId: entityId,
         createdAt: createdAt,
         expiresAt: expiresAt,
       );

  /// Returns a shallow copy of this [AgentViewDocument]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  AgentViewDocument copyWith({
    _is.UuidValue? id,
    String? title,
    String? source,
    String? dataJson,
    Object? appName = _Undefined,
    _is.UuidValue? entityId = const _is.$UndefinedUuidValue(),
    DateTime? createdAt,
    DateTime? expiresAt,
  }) {
    return AgentViewDocument(
      id: id ?? this.id,
      title: title ?? this.title,
      source: source ?? this.source,
      dataJson: dataJson ?? this.dataJson,
      appName: appName is String? ? appName : this.appName,
      entityId: entityId is _is.UndefinedSentinel ? this.entityId : entityId,
      createdAt: createdAt ?? this.createdAt,
      expiresAt: expiresAt ?? this.expiresAt,
    );
  }
}
