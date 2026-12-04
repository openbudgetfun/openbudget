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

import '../../agent/oauth/agent_access_level.dart' as _immzcuh0;

/// One outside AI app connected to the person's OpenBudget, by sign-in or
/// by personal access token.
abstract class AgentConnectionView
    implements _is.SerializableModel, _is.ProtocolSerialization {
  AgentConnectionView._({
    required this.id,
    required this.kind,
    required this.name,
    required this.accessLevel,
    required this.createdAt,
    this.lastUsedAt,
    this.revokedAt,
  });

  factory AgentConnectionView({
    required _is.UuidValue id,
    required String kind,
    required String name,
    required _immzcuh0.AgentAccessLevel accessLevel,
    required DateTime createdAt,
    DateTime? lastUsedAt,
    DateTime? revokedAt,
  }) = _AgentConnectionViewImpl;

  factory AgentConnectionView.fromJson(Map<String, dynamic> jsonSerialization) {
    return AgentConnectionView(
      id: _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      kind: jsonSerialization['kind'] as String,
      name: jsonSerialization['name'] as String,
      accessLevel: _immzcuh0.AgentAccessLevel.fromJson(
        (jsonSerialization['accessLevel'] as String),
      ),
      createdAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['createdAt'],
      ),
      lastUsedAt: jsonSerialization['lastUsedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['lastUsedAt']),
      revokedAt: jsonSerialization['revokedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['revokedAt']),
    );
  }

  _is.UuidValue id;

  /// oauth or token.
  String kind;

  String name;

  _immzcuh0.AgentAccessLevel accessLevel;

  DateTime createdAt;

  DateTime? lastUsedAt;

  DateTime? revokedAt;

  /// Returns a shallow copy of this [AgentConnectionView]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  AgentConnectionView copyWith({
    _is.UuidValue? id,
    String? kind,
    String? name,
    _immzcuh0.AgentAccessLevel? accessLevel,
    DateTime? createdAt,
    DateTime? lastUsedAt = const _is.$UndefinedDateTime(),
    DateTime? revokedAt = const _is.$UndefinedDateTime(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AgentConnectionView',
      'id': id.toJson(),
      'kind': kind,
      'name': name,
      'accessLevel': accessLevel.toJson(),
      'createdAt': createdAt.toJson(),
      if (lastUsedAt != null) 'lastUsedAt': lastUsedAt?.toJson(),
      if (revokedAt != null) 'revokedAt': revokedAt?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'AgentConnectionView',
      'id': id.toJson(),
      'kind': kind,
      'name': name,
      'accessLevel': accessLevel.toJson(),
      'createdAt': createdAt.toJson(),
      if (lastUsedAt != null) 'lastUsedAt': lastUsedAt?.toJson(),
      if (revokedAt != null) 'revokedAt': revokedAt?.toJson(),
    };
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _AgentConnectionViewImpl extends AgentConnectionView {
  _AgentConnectionViewImpl({
    required _is.UuidValue id,
    required String kind,
    required String name,
    required _immzcuh0.AgentAccessLevel accessLevel,
    required DateTime createdAt,
    DateTime? lastUsedAt,
    DateTime? revokedAt,
  }) : super._(
         id: id,
         kind: kind,
         name: name,
         accessLevel: accessLevel,
         createdAt: createdAt,
         lastUsedAt: lastUsedAt,
         revokedAt: revokedAt,
       );

  /// Returns a shallow copy of this [AgentConnectionView]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  AgentConnectionView copyWith({
    _is.UuidValue? id,
    String? kind,
    String? name,
    _immzcuh0.AgentAccessLevel? accessLevel,
    DateTime? createdAt,
    DateTime? lastUsedAt = const _is.$UndefinedDateTime(),
    DateTime? revokedAt = const _is.$UndefinedDateTime(),
  }) {
    return AgentConnectionView(
      id: id ?? this.id,
      kind: kind ?? this.kind,
      name: name ?? this.name,
      accessLevel: accessLevel ?? this.accessLevel,
      createdAt: createdAt ?? this.createdAt,
      lastUsedAt: lastUsedAt is _is.UndefinedSentinel
          ? this.lastUsedAt
          : lastUsedAt,
      revokedAt: revokedAt is _is.UndefinedSentinel
          ? this.revokedAt
          : revokedAt,
    );
  }
}
