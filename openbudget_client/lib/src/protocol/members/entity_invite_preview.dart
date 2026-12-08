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
import 'package:openbudget_core/openbudget_core.dart' as _ifz8weqz;
import 'package:serverpod_client/serverpod_client.dart' as _isc;

import '../members/entity_role.dart' as _i6ctpaku;

/// What a signed-in person sees before accepting an invitation.
abstract class EntityInvitePreview
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  EntityInvitePreview._({
    required this.entityName,
    required this.entityKind,
    required this.role,
    this.invitedBy,
    required this.expiresAt,
    required this.alreadyMember,
  });

  factory EntityInvitePreview({
    required String entityName,
    required _ifz8weqz.EntityKind entityKind,
    required _i6ctpaku.EntityRole role,
    String? invitedBy,
    required DateTime expiresAt,
    required bool alreadyMember,
  }) = _EntityInvitePreviewImpl;

  factory EntityInvitePreview.fromJson(Map<String, dynamic> jsonSerialization) {
    return EntityInvitePreview(
      entityName: jsonSerialization['entityName'] as String,
      entityKind: _ifz8weqz.EntityKind.fromJson(
        (jsonSerialization['entityKind'] as String),
      ),
      role: _i6ctpaku.EntityRole.fromJson(
        (jsonSerialization['role'] as String),
      ),
      invitedBy: jsonSerialization['invitedBy'] as String?,
      expiresAt: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['expiresAt'],
      ),
      alreadyMember: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['alreadyMember'],
      ),
    );
  }

  String entityName;

  _ifz8weqz.EntityKind entityKind;

  _i6ctpaku.EntityRole role;

  /// The inviter's name or email, when known.
  String? invitedBy;

  DateTime expiresAt;

  /// True when the caller already belongs to the entity.
  bool alreadyMember;

  /// Returns a shallow copy of this [EntityInvitePreview]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  EntityInvitePreview copyWith({
    String? entityName,
    _ifz8weqz.EntityKind? entityKind,
    _i6ctpaku.EntityRole? role,
    String? invitedBy,
    DateTime? expiresAt,
    bool? alreadyMember,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'EntityInvitePreview',
      'entityName': entityName,
      'entityKind': entityKind.toJson(),
      'role': role.toJson(),
      if (invitedBy != null) 'invitedBy': invitedBy,
      'expiresAt': expiresAt.toJson(),
      'alreadyMember': alreadyMember,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'EntityInvitePreview',
      'entityName': entityName,
      'entityKind': entityKind.toJson(),
      'role': role.toJson(),
      if (invitedBy != null) 'invitedBy': invitedBy,
      'expiresAt': expiresAt.toJson(),
      'alreadyMember': alreadyMember,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _EntityInvitePreviewImpl extends EntityInvitePreview {
  _EntityInvitePreviewImpl({
    required String entityName,
    required _ifz8weqz.EntityKind entityKind,
    required _i6ctpaku.EntityRole role,
    String? invitedBy,
    required DateTime expiresAt,
    required bool alreadyMember,
  }) : super._(
         entityName: entityName,
         entityKind: entityKind,
         role: role,
         invitedBy: invitedBy,
         expiresAt: expiresAt,
         alreadyMember: alreadyMember,
       );

  /// Returns a shallow copy of this [EntityInvitePreview]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  EntityInvitePreview copyWith({
    String? entityName,
    _ifz8weqz.EntityKind? entityKind,
    _i6ctpaku.EntityRole? role,
    Object? invitedBy = _Undefined,
    DateTime? expiresAt,
    bool? alreadyMember,
  }) {
    return EntityInvitePreview(
      entityName: entityName ?? this.entityName,
      entityKind: entityKind ?? this.entityKind,
      role: role ?? this.role,
      invitedBy: invitedBy is String? ? invitedBy : this.invitedBy,
      expiresAt: expiresAt ?? this.expiresAt,
      alreadyMember: alreadyMember ?? this.alreadyMember,
    );
  }
}
