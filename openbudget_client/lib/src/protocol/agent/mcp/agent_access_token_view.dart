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

/// A personal access token without its secret.
abstract class AgentAccessTokenView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  AgentAccessTokenView._({
    required this.id,
    required this.name,
    required this.tokenPrefix,
    required this.canPropose,
    bool? canWrite,
    required this.createdAt,
    this.lastUsedAt,
    this.revokedAt,
  }) : canWrite = canWrite ?? false;

  factory AgentAccessTokenView({
    required _isc.UuidValue id,
    required String name,
    required String tokenPrefix,
    required bool canPropose,
    bool? canWrite,
    required DateTime createdAt,
    DateTime? lastUsedAt,
    DateTime? revokedAt,
  }) = _AgentAccessTokenViewImpl;

  factory AgentAccessTokenView.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return AgentAccessTokenView(
      id: _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      name: jsonSerialization['name'] as String,
      tokenPrefix: jsonSerialization['tokenPrefix'] as String,
      canPropose: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['canPropose'],
      ),
      canWrite: jsonSerialization['canWrite'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['canWrite']),
      createdAt: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['createdAt'],
      ),
      lastUsedAt: jsonSerialization['lastUsedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['lastUsedAt'],
            ),
      revokedAt: jsonSerialization['revokedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['revokedAt']),
    );
  }

  _isc.UuidValue id;

  String name;

  /// The token's first 12 characters, so the user can recognise it.
  String tokenPrefix;

  bool canPropose;

  /// Whether the token may change data directly. Older clients omit it.
  bool canWrite;

  DateTime createdAt;

  DateTime? lastUsedAt;

  DateTime? revokedAt;

  /// Returns a shallow copy of this [AgentAccessTokenView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  AgentAccessTokenView copyWith({
    _isc.UuidValue? id,
    String? name,
    String? tokenPrefix,
    bool? canPropose,
    bool? canWrite,
    DateTime? createdAt,
    DateTime? lastUsedAt = const _isc.$UndefinedDateTime(),
    DateTime? revokedAt = const _isc.$UndefinedDateTime(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AgentAccessTokenView',
      'id': id.toJson(),
      'name': name,
      'tokenPrefix': tokenPrefix,
      'canPropose': canPropose,
      'canWrite': canWrite,
      'createdAt': createdAt.toJson(),
      if (lastUsedAt != null) 'lastUsedAt': lastUsedAt?.toJson(),
      if (revokedAt != null) 'revokedAt': revokedAt?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'AgentAccessTokenView',
      'id': id.toJson(),
      'name': name,
      'tokenPrefix': tokenPrefix,
      'canPropose': canPropose,
      'canWrite': canWrite,
      'createdAt': createdAt.toJson(),
      if (lastUsedAt != null) 'lastUsedAt': lastUsedAt?.toJson(),
      if (revokedAt != null) 'revokedAt': revokedAt?.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _AgentAccessTokenViewImpl extends AgentAccessTokenView {
  _AgentAccessTokenViewImpl({
    required _isc.UuidValue id,
    required String name,
    required String tokenPrefix,
    required bool canPropose,
    bool? canWrite,
    required DateTime createdAt,
    DateTime? lastUsedAt,
    DateTime? revokedAt,
  }) : super._(
         id: id,
         name: name,
         tokenPrefix: tokenPrefix,
         canPropose: canPropose,
         canWrite: canWrite,
         createdAt: createdAt,
         lastUsedAt: lastUsedAt,
         revokedAt: revokedAt,
       );

  /// Returns a shallow copy of this [AgentAccessTokenView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  AgentAccessTokenView copyWith({
    _isc.UuidValue? id,
    String? name,
    String? tokenPrefix,
    bool? canPropose,
    bool? canWrite,
    DateTime? createdAt,
    DateTime? lastUsedAt = const _isc.$UndefinedDateTime(),
    DateTime? revokedAt = const _isc.$UndefinedDateTime(),
  }) {
    return AgentAccessTokenView(
      id: id ?? this.id,
      name: name ?? this.name,
      tokenPrefix: tokenPrefix ?? this.tokenPrefix,
      canPropose: canPropose ?? this.canPropose,
      canWrite: canWrite ?? this.canWrite,
      createdAt: createdAt ?? this.createdAt,
      lastUsedAt: lastUsedAt is _isc.UndefinedSentinel
          ? this.lastUsedAt
          : lastUsedAt,
      revokedAt: revokedAt is _isc.UndefinedSentinel
          ? this.revokedAt
          : revokedAt,
    );
  }
}
