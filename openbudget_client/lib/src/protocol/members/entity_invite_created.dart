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
import 'package:openbudget_client/src/protocol/protocol.dart' as _irkl4crj;
import 'package:serverpod_client/serverpod_client.dart' as _isc;

import '../members/entity_invite_view.dart' as _iowcoqzk;

/// A new invitation with its one-time token, returned only to the person who
/// made it so they can share the link.
abstract class EntityInviteCreated
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  EntityInviteCreated._({
    required this.invite,
    required this.token,
    required this.emailSent,
  });

  factory EntityInviteCreated({
    required _iowcoqzk.EntityInviteView invite,
    required String token,
    required bool emailSent,
  }) = _EntityInviteCreatedImpl;

  factory EntityInviteCreated.fromJson(Map<String, dynamic> jsonSerialization) {
    return EntityInviteCreated(
      invite: _irkl4crj.Protocol().deserialize<_iowcoqzk.EntityInviteView>(
        jsonSerialization['invite'],
      ),
      token: jsonSerialization['token'] as String,
      emailSent: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['emailSent'],
      ),
    );
  }

  _iowcoqzk.EntityInviteView invite;

  /// The secret to put in the join link. Shown once.
  String token;

  /// True when an email was sent to the invited address.
  bool emailSent;

  /// Returns a shallow copy of this [EntityInviteCreated]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  EntityInviteCreated copyWith({
    _iowcoqzk.EntityInviteView? invite,
    String? token,
    bool? emailSent,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'EntityInviteCreated',
      'invite': invite.toJson(),
      'token': token,
      'emailSent': emailSent,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'EntityInviteCreated',
      'invite': invite.toJsonForProtocol(),
      'token': token,
      'emailSent': emailSent,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _EntityInviteCreatedImpl extends EntityInviteCreated {
  _EntityInviteCreatedImpl({
    required _iowcoqzk.EntityInviteView invite,
    required String token,
    required bool emailSent,
  }) : super._(
         invite: invite,
         token: token,
         emailSent: emailSent,
       );

  /// Returns a shallow copy of this [EntityInviteCreated]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  EntityInviteCreated copyWith({
    _iowcoqzk.EntityInviteView? invite,
    String? token,
    bool? emailSent,
  }) {
    return EntityInviteCreated(
      invite: invite ?? this.invite.copyWith(),
      token: token ?? this.token,
      emailSent: emailSent ?? this.emailSent,
    );
  }
}
