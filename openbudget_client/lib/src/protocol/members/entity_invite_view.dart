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

import '../members/entity_role.dart' as _i6ctpaku;

/// A pending invitation as admins see it. The token is never shown again.
abstract class EntityInviteView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  EntityInviteView._({
    required this.id,
    required this.entityId,
    this.email,
    required this.role,
    required this.expiresAt,
    required this.createdAt,
  });

  factory EntityInviteView({
    required _isc.UuidValue id,
    required _isc.UuidValue entityId,
    String? email,
    required _i6ctpaku.EntityRole role,
    required DateTime expiresAt,
    required DateTime createdAt,
  }) = _EntityInviteViewImpl;

  factory EntityInviteView.fromJson(Map<String, dynamic> jsonSerialization) {
    return EntityInviteView(
      id: _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      email: jsonSerialization['email'] as String?,
      role: _i6ctpaku.EntityRole.fromJson(
        (jsonSerialization['role'] as String),
      ),
      expiresAt: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['expiresAt'],
      ),
      createdAt: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['createdAt'],
      ),
    );
  }

  _isc.UuidValue id;

  _isc.UuidValue entityId;

  String? email;

  _i6ctpaku.EntityRole role;

  DateTime expiresAt;

  DateTime createdAt;

  /// Returns a shallow copy of this [EntityInviteView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  EntityInviteView copyWith({
    _isc.UuidValue? id,
    _isc.UuidValue? entityId,
    String? email,
    _i6ctpaku.EntityRole? role,
    DateTime? expiresAt,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'EntityInviteView',
      'id': id.toJson(),
      'entityId': entityId.toJson(),
      if (email != null) 'email': email,
      'role': role.toJson(),
      'expiresAt': expiresAt.toJson(),
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'EntityInviteView',
      'id': id.toJson(),
      'entityId': entityId.toJson(),
      if (email != null) 'email': email,
      'role': role.toJson(),
      'expiresAt': expiresAt.toJson(),
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _EntityInviteViewImpl extends EntityInviteView {
  _EntityInviteViewImpl({
    required _isc.UuidValue id,
    required _isc.UuidValue entityId,
    String? email,
    required _i6ctpaku.EntityRole role,
    required DateTime expiresAt,
    required DateTime createdAt,
  }) : super._(
         id: id,
         entityId: entityId,
         email: email,
         role: role,
         expiresAt: expiresAt,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [EntityInviteView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  EntityInviteView copyWith({
    _isc.UuidValue? id,
    _isc.UuidValue? entityId,
    Object? email = _Undefined,
    _i6ctpaku.EntityRole? role,
    DateTime? expiresAt,
    DateTime? createdAt,
  }) {
    return EntityInviteView(
      id: id ?? this.id,
      entityId: entityId ?? this.entityId,
      email: email is String? ? email : this.email,
      role: role ?? this.role,
      expiresAt: expiresAt ?? this.expiresAt,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}
