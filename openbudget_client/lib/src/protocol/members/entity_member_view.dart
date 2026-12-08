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

/// One person in an entity's people list, the owner included.
abstract class EntityMemberView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  EntityMemberView._({
    required this.userId,
    required this.role,
    this.label,
    required this.isYou,
    this.joinedAt,
  });

  factory EntityMemberView({
    required _isc.UuidValue userId,
    required _i6ctpaku.EntityRole role,
    String? label,
    required bool isYou,
    DateTime? joinedAt,
  }) = _EntityMemberViewImpl;

  factory EntityMemberView.fromJson(Map<String, dynamic> jsonSerialization) {
    return EntityMemberView(
      userId: _isc.UuidValueJsonExtension.fromJson(jsonSerialization['userId']),
      role: _i6ctpaku.EntityRole.fromJson(
        (jsonSerialization['role'] as String),
      ),
      label: jsonSerialization['label'] as String?,
      isYou: _isc.BoolJsonExtension.fromJson(jsonSerialization['isYou']),
      joinedAt: jsonSerialization['joinedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['joinedAt']),
    );
  }

  _isc.UuidValue userId;

  _i6ctpaku.EntityRole role;

  /// A name or email to show, when the person's account has one.
  String? label;

  /// True for the signed-in caller's own row.
  bool isYou;

  /// When they joined. Null for the owner.
  DateTime? joinedAt;

  /// Returns a shallow copy of this [EntityMemberView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  EntityMemberView copyWith({
    _isc.UuidValue? userId,
    _i6ctpaku.EntityRole? role,
    String? label,
    bool? isYou,
    DateTime? joinedAt = const _isc.$UndefinedDateTime(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'EntityMemberView',
      'userId': userId.toJson(),
      'role': role.toJson(),
      if (label != null) 'label': label,
      'isYou': isYou,
      if (joinedAt != null) 'joinedAt': joinedAt?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'EntityMemberView',
      'userId': userId.toJson(),
      'role': role.toJson(),
      if (label != null) 'label': label,
      'isYou': isYou,
      if (joinedAt != null) 'joinedAt': joinedAt?.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _EntityMemberViewImpl extends EntityMemberView {
  _EntityMemberViewImpl({
    required _isc.UuidValue userId,
    required _i6ctpaku.EntityRole role,
    String? label,
    required bool isYou,
    DateTime? joinedAt,
  }) : super._(
         userId: userId,
         role: role,
         label: label,
         isYou: isYou,
         joinedAt: joinedAt,
       );

  /// Returns a shallow copy of this [EntityMemberView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  EntityMemberView copyWith({
    _isc.UuidValue? userId,
    _i6ctpaku.EntityRole? role,
    Object? label = _Undefined,
    bool? isYou,
    DateTime? joinedAt = const _isc.$UndefinedDateTime(),
  }) {
    return EntityMemberView(
      userId: userId ?? this.userId,
      role: role ?? this.role,
      label: label is String? ? label : this.label,
      isYou: isYou ?? this.isYou,
      joinedAt: joinedAt is _isc.UndefinedSentinel ? this.joinedAt : joinedAt,
    );
  }
}
