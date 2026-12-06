import 'dart:convert';
import 'dart:math';

import 'package:crypto/crypto.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_config.dart';
import 'package:openbudget_server/src/auth/email_sender.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/entities/entity_realtime_notifier.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/members/account_identity.dart';
import 'package:serverpod/serverpod.dart';

/// People who share an entity: the owner, members with roles and pending
/// invitations.
///
/// The owner is `entity.ownerId` and never has a member row. Only the owner
/// manages admins; admins manage editors, accountants and viewers. Nobody
/// can change or remove the owner here.
abstract final class MemberService {
  /// How long an invitation link works.
  static const Duration inviteLifetime = Duration(days: 7);

  /// Most pending invitations one entity may hold at once.
  static const int maxPendingInvites = 20;

  /// Most people, owner included, one entity may hold.
  static const int maxMembers = 50;

  /// Optional password: the app's public origin, for links in emails.
  static const String appPublicUrlPassword = 'appPublicUrl';

  static final Random _random = Random.secure();

  /// The server clock for invite expiry. Tests replace it.
  static DateTime Function() now = () => DateTime.now().toUtc();

  /// Everyone in [entityId], owner first. Any member may read the list.
  static Future<List<EntityMemberView>> list(
    Session session,
    UuidValue entityId,
  ) async {
    final caller = EntityAccess.userId(session);
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    final members = await EntityMember.db.find(
      session,
      where: (t) => t.entityId.equals(entityId),
      orderBy: (t) => t.createdAt,
    );
    final labels = await AccountIdentity.labelsOf(session, {
      entity.ownerId,
      for (final member in members) member.userId,
    });
    return [
      EntityMemberView(
        userId: entity.ownerId,
        role: EntityRole.owner,
        label: labels[entity.ownerId],
        isYou: entity.ownerId == caller,
      ),
      for (final member in members)
        EntityMemberView(
          userId: member.userId,
          role: member.role,
          label: labels[member.userId],
          isYou: member.userId == caller,
          joinedAt: member.createdAt,
        ),
    ];
  }

  /// Pending invitations, newest first. Admins and the owner only.
  static Future<List<EntityInviteView>> listInvites(
    Session session,
    UuidValue entityId,
  ) async {
    await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.manageMembers,
    );
    final at = now();
    final rows = await EntityInvite.db.find(
      session,
      where: (t) =>
          t.entityId.equals(entityId) &
          t.acceptedAt.equals(null) &
          t.revokedAt.equals(null) &
          (t.expiresAt > at),
      orderBy: (t) => t.createdAt.desc(),
    );
    return [for (final row in rows) _inviteView(row)];
  }

  /// Creates an invitation and returns its token once.
  ///
  /// With an [email], only an account signed in with that address can accept
  /// it, and an email is sent when the server can send mail. Without one, the
  /// link works once for whoever opens it first while signed in.
  static Future<EntityInviteCreated> invite(
    Session session,
    UuidValue entityId,
    EntityRole role, {
    String? email,
  }) async {
    final caller = EntityAccess.userId(session);
    final normalizedEmail = _normalizeEmail(email);
    final token = _newToken();
    final created = await session.db.transaction((tx) async {
      final entity = await EntityAccess.requireAccess(
        session,
        entityId,
        permission: EntityPermission.manageMembers,
        transaction: tx,
        lock: true,
      );
      final callerRole = await EntityAccess.roleOf(
        session,
        entity,
        caller,
        transaction: tx,
      );
      _requireCanManage(callerRole!, role);
      if (entity.archivedAt != null) {
        throw ValidationException(message: 'This budget is archived.');
      }

      final at = now();
      final pending = await EntityInvite.db.count(
        session,
        where: (t) =>
            t.entityId.equals(entityId) &
            t.acceptedAt.equals(null) &
            t.revokedAt.equals(null) &
            (t.expiresAt > at),
        transaction: tx,
      );
      if (pending >= maxPendingInvites) {
        throw ValidationException(
          message: 'Too many open invitations. Cancel some first.',
        );
      }
      final memberCount = await EntityMember.db.count(
        session,
        where: (t) => t.entityId.equals(entityId),
        transaction: tx,
      );
      if (memberCount + 1 >= maxMembers) {
        throw ValidationException(message: 'This budget is full.');
      }

      final row = await EntityInvite.db.insertRow(
        session,
        EntityInvite(
          entityId: entityId,
          email: normalizedEmail,
          role: role,
          tokenHash: hashToken(token),
          invitedById: caller,
          expiresAt: at.add(inviteLifetime),
          createdAt: at,
        ),
        transaction: tx,
      );
      return (entity: entity, invite: row);
    });

    var emailSent = false;
    final sender = EmailSender.current;
    final joinUrl = joinUrlFor(session, token);
    if (normalizedEmail != null && sender != null && joinUrl != null) {
      final labels = await AccountIdentity.labelsOf(session, {caller});
      try {
        await sender.sendEntityInvite(
          session,
          email: normalizedEmail,
          entityName: _plainText(created.entity.name),
          roleName: roleLabel(role),
          joinUrl: joinUrl,
          inviterLabel: labels[caller] == null
              ? null
              : _plainText(labels[caller]!),
        );
        emailSent = true;
      } on Exception catch (error) {
        // The invite stands; the inviter can still share the link.
        session.log(
          'Invite email failed: ${error.runtimeType}',
          level: LogLevel.warning,
        );
      }
    }

    return EntityInviteCreated(
      invite: _inviteView(created.invite),
      token: token,
      emailSent: emailSent,
    );
  }

  /// Cancels a pending invitation.
  static Future<void> revokeInvite(Session session, UuidValue inviteId) async {
    final caller = EntityAccess.userId(session);
    await session.db.transaction((tx) async {
      final invite = await EntityInvite.db.findById(
        session,
        inviteId,
        transaction: tx,
      );
      if (invite == null) throw NotFoundException();
      final entity = await EntityAccess.requireAccess(
        session,
        invite.entityId,
        permission: EntityPermission.manageMembers,
        transaction: tx,
      );
      final callerRole = await EntityAccess.roleOf(
        session,
        entity,
        caller,
        transaction: tx,
      );
      _requireCanManage(callerRole!, invite.role);
      if (invite.acceptedAt != null || invite.revokedAt != null) return;
      await EntityInvite.db.updateRow(
        session,
        invite.copyWith(revokedAt: now()),
        transaction: tx,
      );
    });
  }

  /// What the caller is about to join. Refuses a used, cancelled, expired or
  /// unknown token with the same "not found" so a token cannot be probed.
  static Future<EntityInvitePreview> preview(
    Session session,
    String token,
  ) async {
    final caller = EntityAccess.userId(session);
    final invite = await _openInvite(session, token);
    final entity = await Entity.db.findById(session, invite.entityId);
    if (entity == null) throw NotFoundException();
    final role = await EntityAccess.roleOf(session, entity, caller);
    final inviter = invite.invitedById;
    final labels = inviter == null
        ? const <UuidValue, String>{}
        : await AccountIdentity.labelsOf(session, {inviter});
    return EntityInvitePreview(
      entityName: entity.name,
      entityKind: entity.kind,
      role: invite.role,
      invitedBy: inviter == null ? null : labels[inviter],
      expiresAt: invite.expiresAt,
      alreadyMember: role != null,
    );
  }

  /// Accepts an invitation for the signed-in caller and returns the entity.
  ///
  /// Someone who already belongs keeps their current role and the invite is
  /// left open for its intended person.
  static Future<Entity> accept(Session session, String token) async {
    final caller = EntityAccess.userId(session);
    final hash = hashToken(token);
    final entity = await session.db.transaction((tx) async {
      final invite = await EntityInvite.db.findFirstRow(
        session,
        where: (t) => t.tokenHash.equals(hash),
        transaction: tx,
        lockMode: LockMode.forUpdate,
      );
      if (invite == null || !_isOpen(invite)) throw NotFoundException();
      final entity = await Entity.db.findById(
        session,
        invite.entityId,
        transaction: tx,
        lockMode: LockMode.forNoKeyUpdate,
      );
      if (entity == null || entity.archivedAt != null) {
        throw NotFoundException();
      }
      final current = await EntityAccess.roleOf(
        session,
        entity,
        caller,
        transaction: tx,
      );
      if (current != null) return entity;

      final email = invite.email;
      if (email != null) {
        final emails = await AccountIdentity.emailsOf(session, caller);
        if (!emails.contains(email)) {
          throw ForbiddenException(
            message: 'This invitation is for another email address.',
          );
        }
      }

      final at = now();
      await EntityMember.db.insertRow(
        session,
        EntityMember(
          entityId: entity.id!,
          userId: caller,
          role: invite.role,
          invitedById: invite.invitedById,
          createdAt: at,
          updatedAt: at,
        ),
        transaction: tx,
      );
      await EntityInvite.db.updateRow(
        session,
        invite.copyWith(acceptedAt: at, acceptedById: caller),
        transaction: tx,
      );
      return entity;
    });
    await EntityRealtimeNotifier.notify(
      session,
      entity.id!,
      ChangeScope.entity,
    );
    return entity;
  }

  /// Gives a member a different role.
  static Future<EntityMemberView> changeRole(
    Session session,
    UuidValue entityId,
    UuidValue userId,
    EntityRole role,
  ) async {
    final caller = EntityAccess.userId(session);
    final updated = await session.db.transaction((tx) async {
      final entity = await EntityAccess.requireAccess(
        session,
        entityId,
        permission: EntityPermission.manageMembers,
        transaction: tx,
        lock: true,
      );
      final callerRole = await EntityAccess.roleOf(
        session,
        entity,
        caller,
        transaction: tx,
      );
      final member = await _requireMember(session, entityId, userId, tx);
      _requireCanManage(callerRole!, member.role);
      _requireCanManage(callerRole, role);
      return EntityMember.db.updateRow(
        session,
        member.copyWith(role: role, updatedAt: now()),
        transaction: tx,
      );
    });
    await EntityRealtimeNotifier.notify(session, entityId, ChangeScope.entity);
    final labels = await AccountIdentity.labelsOf(session, {userId});
    return EntityMemberView(
      userId: updated.userId,
      role: updated.role,
      label: labels[userId],
      isYou: userId == caller,
      joinedAt: updated.createdAt,
    );
  }

  /// Removes a member. Members may also remove themselves (leave).
  static Future<void> remove(
    Session session,
    UuidValue entityId,
    UuidValue userId,
  ) async {
    final caller = EntityAccess.userId(session);
    await session.db.transaction((tx) async {
      if (caller == userId) {
        final member = await _requireMember(session, entityId, userId, tx);
        await EntityMember.db.deleteRow(session, member, transaction: tx);
        return;
      }
      final entity = await EntityAccess.requireAccess(
        session,
        entityId,
        permission: EntityPermission.manageMembers,
        transaction: tx,
        lock: true,
      );
      final callerRole = await EntityAccess.roleOf(
        session,
        entity,
        caller,
        transaction: tx,
      );
      final member = await _requireMember(session, entityId, userId, tx);
      _requireCanManage(callerRole!, member.role);
      await EntityMember.db.deleteRow(session, member, transaction: tx);
    });
    await EntityRealtimeNotifier.notify(session, entityId, ChangeScope.entity);
  }

  /// The secret's lower-case hex SHA-256, the only form the server stores.
  static String hashToken(String token) =>
      sha256.convert(utf8.encode(token)).toString();

  /// The link to put in an email, or null when the app's origin is unknown.
  static String? joinUrlFor(Session session, String token) {
    final configured = session.passwords[appPublicUrlPassword]?.trim();
    final Uri? origin;
    if (configured != null && configured.isNotEmpty) {
      origin = Uri.tryParse(configured);
    } else {
      origin = AgentOAuthConfig.of(session)?.consentUrl;
    }
    if (origin == null || !origin.hasScheme || origin.host.isEmpty) {
      return null;
    }
    return Uri(
      scheme: origin.scheme,
      host: origin.host,
      port: origin.hasPort ? origin.port : null,
      path: '/join',
      queryParameters: {'invite': token},
    ).toString();
  }

  /// The word for [role] in invitations.
  static String roleLabel(EntityRole role) => switch (role) {
    EntityRole.owner => 'the owner',
    EntityRole.admin => 'an admin',
    EntityRole.editor => 'an editor',
    EntityRole.accountant => 'the accountant',
    EntityRole.viewer => 'a viewer',
  };

  static Future<EntityInvite> _openInvite(Session session, String token) async {
    final invite = await EntityInvite.db.findFirstRow(
      session,
      where: (t) => t.tokenHash.equals(hashToken(token)),
    );
    if (invite == null || !_isOpen(invite)) throw NotFoundException();
    return invite;
  }

  static bool _isOpen(EntityInvite invite) =>
      invite.acceptedAt == null &&
      invite.revokedAt == null &&
      invite.expiresAt.isAfter(now());

  static Future<EntityMember> _requireMember(
    Session session,
    UuidValue entityId,
    UuidValue userId,
    Transaction tx,
  ) async {
    final member = await EntityMember.db.findFirstRow(
      session,
      where: (t) => t.entityId.equals(entityId) & t.userId.equals(userId),
      transaction: tx,
    );
    if (member == null) throw NotFoundException();
    return member;
  }

  static void _requireCanManage(EntityRole actor, EntityRole target) {
    if (target == EntityRole.owner) {
      throw ValidationException(
        message: 'A budget has one owner, set when it is created.',
      );
    }
    if (!EntityRoles.canManage(actor, target)) throw ForbiddenException();
  }

  static String? _normalizeEmail(String? email) {
    final trimmed = email?.trim().toLowerCase();
    if (trimmed == null || trimmed.isEmpty) return null;
    final valid = RegExp(r'^[^@\s]+@[^@\s]+\.[^@\s]+$').hasMatch(trimmed);
    if (!valid || trimmed.length > 254) {
      throw ValidationException(message: 'Enter a valid email address.');
    }
    return trimmed;
  }

  /// Keeps user text on one line for an email subject or body.
  static String _plainText(String value) =>
      value.replaceAll(RegExp(r'[\x00-\x1f\x7f]+'), ' ').trim();

  static String _newToken() {
    final bytes = List<int>.generate(32, (_) => _random.nextInt(256));
    return 'obi_${base64Url.encode(bytes).replaceAll('=', '')}';
  }

  static EntityInviteView _inviteView(EntityInvite row) => EntityInviteView(
    id: row.id!,
    entityId: row.entityId,
    email: row.email,
    role: row.role,
    expiresAt: row.expiresAt,
    createdAt: row.createdAt,
  );
}
