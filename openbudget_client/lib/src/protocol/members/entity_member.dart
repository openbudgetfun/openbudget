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

/// A person other than the owner who belongs to an entity, with a role.
abstract class EntityMember
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  EntityMember._({
    this.id,
    required this.entityId,
    required this.userId,
    required this.role,
    this.invitedById,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory EntityMember({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required _isc.UuidValue userId,
    required _i6ctpaku.EntityRole role,
    _isc.UuidValue? invitedById,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _EntityMemberImpl;

  factory EntityMember.fromJson(Map<String, dynamic> jsonSerialization) {
    return EntityMember(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      userId: _isc.UuidValueJsonExtension.fromJson(jsonSerialization['userId']),
      role: _i6ctpaku.EntityRole.fromJson(
        (jsonSerialization['role'] as String),
      ),
      invitedById: jsonSerialization['invitedById'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(
              jsonSerialization['invitedById'],
            ),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  /// The database id, set if the object has been inserted into the
  /// database or if it has been fetched from the database. Otherwise,
  /// the id will be null.
  _isc.UuidValue? id;

  _isc.UuidValue entityId;

  _isc.UuidValue userId;

  /// Never `owner`: the owner is `entity.ownerId`.
  _i6ctpaku.EntityRole role;

  /// Who invited them, kept for the people list.
  _isc.UuidValue? invitedById;

  DateTime createdAt;

  DateTime updatedAt;

  /// Returns a shallow copy of this [EntityMember]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  EntityMember copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _isc.UuidValue? userId,
    _i6ctpaku.EntityRole? role,
    _isc.UuidValue? invitedById = const _isc.$UndefinedUuidValue(),
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'EntityMember',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'userId': userId.toJson(),
      'role': role.toJson(),
      if (invitedById != null) 'invitedById': invitedById?.toJson(),
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'EntityMember',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'userId': userId.toJson(),
      'role': role.toJson(),
      if (invitedById != null) 'invitedById': invitedById?.toJson(),
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _EntityMemberImpl extends EntityMember {
  _EntityMemberImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required _isc.UuidValue userId,
    required _i6ctpaku.EntityRole role,
    _isc.UuidValue? invitedById,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         userId: userId,
         role: role,
         invitedById: invitedById,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [EntityMember]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  EntityMember copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _isc.UuidValue? userId,
    _i6ctpaku.EntityRole? role,
    _isc.UuidValue? invitedById = const _isc.$UndefinedUuidValue(),
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return EntityMember(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      userId: userId ?? this.userId,
      role: role ?? this.role,
      invitedById: invitedById is _isc.UndefinedSentinel
          ? this.invitedById
          : invitedById,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}
