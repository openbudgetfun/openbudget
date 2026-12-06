import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/members/member_service.dart';
import 'package:serverpod/serverpod.dart';

/// People who share a budget: members, roles and invitations.
///
/// The owner holds every permission. Admins manage editors, accountants and
/// viewers; only the owner manages admins. Everyone can see who else is in a
/// budget they belong to, and anyone can leave.
class MemberEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  /// Everyone in the entity, owner first.
  Future<List<EntityMemberView>> list(Session session, UuidValue entityId) =>
      MemberService.list(session, entityId);

  /// Pending invitations. Admins and the owner only.
  Future<List<EntityInviteView>> listInvites(
    Session session,
    UuidValue entityId,
  ) => MemberService.listInvites(session, entityId);

  /// Invites someone with [role]. Returns the link token once.
  ///
  /// With an email, only that address can accept and an email is sent when
  /// the server can send mail. Without one, the link works once for whoever
  /// opens it first.
  Future<EntityInviteCreated> invite(
    Session session,
    UuidValue entityId,
    EntityRole role, {
    String? email,
  }) => MemberService.invite(session, entityId, role, email: email);

  /// Cancels a pending invitation.
  Future<void> revokeInvite(Session session, UuidValue inviteId) =>
      MemberService.revokeInvite(session, inviteId);

  /// Shows what an invitation link would join, before accepting.
  Future<EntityInvitePreview> previewInvite(Session session, String token) =>
      MemberService.preview(session, token);

  /// Joins the entity an invitation link names.
  Future<Entity> acceptInvite(Session session, String token) =>
      MemberService.accept(session, token);

  /// Gives a member a different role.
  Future<EntityMemberView> changeRole(
    Session session,
    UuidValue entityId,
    UuidValue userId,
    EntityRole role,
  ) => MemberService.changeRole(session, entityId, userId, role);

  /// Removes a member, or lets the caller leave when [userId] is their own.
  Future<void> remove(
    Session session,
    UuidValue entityId,
    UuidValue userId,
  ) => MemberService.remove(session, entityId, userId);
}
