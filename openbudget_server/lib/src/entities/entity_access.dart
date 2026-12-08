import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:serverpod/serverpod.dart';

/// Explicit authority for a server job to act for one persisted entity owner.
///
/// Endpoints never accept this type over the wire. Only server-owned work,
/// such as the hourly recurring poster, creates one by reading the entity's
/// stored `ownerId`. It carries no session state, so concurrent jobs for two
/// owners cannot leak authority into each other.
final class SystemEntityOwner {
  const SystemEntityOwner._({
    required this.entityId,
    required this.ownerId,
  });

  /// The entity whose persisted owner is trusted.
  final UuidValue entityId;

  /// The owner read from the persisted entity row.
  final UuidValue ownerId;
}

/// The single ownership boundary for entity-scoped data.
abstract final class EntityAccess {
  /// Requires an authenticated UUID user.
  static UuidValue userId(Session session) {
    final id = session.authenticated?.userIdentifier;
    if (id == null) throw AuthenticationRequiredException();
    return UuidValue.fromString(id);
  }

  /// Reads the persisted owner that a server job may act for.
  ///
  /// This is the narrow seam between an unauthenticated [FutureCallSession]
  /// and [requireAccess]. It reads the row instead of accepting an owner id from
  /// a caller, so an endpoint cannot choose another user's authority.
  /// Builds a [SystemEntityOwner] from an already-loaded entity, without
  /// querying it again.
  static SystemEntityOwner systemOwnerFromEntity(Entity entity) =>
      SystemEntityOwner._(
        entityId: entity.id!,
        ownerId: entity.ownerId,
      );

  static Future<SystemEntityOwner> systemOwnerFor(
    Session session,
    UuidValue entityId, {
    Transaction? transaction,
    LockMode? lockMode,
  }) async {
    final entity = await Entity.db.findById(
      session,
      entityId,
      transaction: transaction,
      lockMode: lockMode,
    );
    if (entity == null) throw NotFoundException();

    return SystemEntityOwner._(
      entityId: entity.id!,
      ownerId: entity.ownerId,
    );
  }

  /// Loads an entity only when the caller's role grants [permission].
  ///
  /// The owner (`entity.ownerId`) holds every permission. Anyone else needs
  /// an `entity_member` row whose role grants it; see [EntityRoles.grants].
  /// The default, [EntityPermission.write], is the safe one for a call site
  /// that was written before shared entities: a viewer or accountant is
  /// refused rather than allowed to change money.
  ///
  /// A non-member gets [NotFoundException] when the entity does not exist and
  /// [ForbiddenException] otherwise, as before. A member whose role is too
  /// small gets [ForbiddenException].
  ///
  /// [lock] takes a row lock that lasts for the rest of the caller's
  /// transaction. [lockMode] defaults to [LockMode.forNoKeyUpdate] when [lock]
  /// is true; an explicit [lockMode] always wins.
  ///
  /// Every child insert takes PostgreSQL's `FOR KEY SHARE` on its entity row
  /// for the foreign-key check, so entity serialization needs no key lock.
  /// `FOR NO KEY UPDATE` excludes other entity writers and entity row updates
  /// but stays compatible with that check. A `FOR UPDATE` entity lock instead
  /// lets a money writer hold its account and wait for the key share while the
  /// entity holder waits for the account, which PostgreSQL reports as a 40P01
  /// deadlock. Pass [LockMode.forUpdate] only when the caller must also block
  /// new child rows, such as a base-currency change guarded by "this entity
  /// has no transaction yet".
  ///
  /// A [systemOwner] replaces the session's authenticated user for one
  /// server-owned operation. The entity id must match, and it acts as the
  /// stored owner, so it holds every permission.
  static Future<Entity> requireAccess(
    Session session,
    UuidValue entityId, {
    EntityPermission permission = EntityPermission.write,
    Transaction? transaction,
    bool lock = false,
    LockMode? lockMode,
    SystemEntityOwner? systemOwner,
  }) async {
    if (systemOwner != null && systemOwner.entityId != entityId) {
      throw ForbiddenException();
    }

    final caller = systemOwner?.ownerId ?? userId(session);
    final entity = await Entity.db.findById(
      session,
      entityId,
      transaction: transaction,
      lockMode: lockMode ?? (lock ? LockMode.forNoKeyUpdate : null),
    );
    if (entity == null) throw NotFoundException();
    final role = await roleOf(
      session,
      entity,
      caller,
      transaction: transaction,
    );
    if (role == null || !EntityRoles.grants(role, permission)) {
      throw ForbiddenException();
    }
    return entity;
  }

  /// The role [userId] holds in [entity], or null when they hold none.
  static Future<EntityRole?> roleOf(
    Session session,
    Entity entity,
    UuidValue userId, {
    Transaction? transaction,
  }) async {
    if (entity.ownerId == userId) return EntityRole.owner;
    final member = await EntityMember.db.findFirstRow(
      session,
      where: (t) => t.entityId.equals(entity.id) & t.userId.equals(userId),
      transaction: transaction,
    );
    return member?.role;
  }

  /// Ids of the entities [userId] belongs to as a member, not as owner.
  static Future<Set<UuidValue>> memberEntityIds(
    Session session,
    UuidValue userId, {
    Transaction? transaction,
  }) async {
    final rows = await EntityMember.db.find(
      session,
      where: (t) => t.userId.equals(userId),
      transaction: transaction,
    );
    return {for (final row in rows) row.entityId};
  }

  /// The caller's role in each of [entities], owner or member.
  static Future<Map<UuidValue, EntityRole>> rolesFor(
    Session session,
    UuidValue userId,
    Iterable<Entity> entities, {
    Transaction? transaction,
  }) async {
    final roles = <UuidValue, EntityRole>{};
    final shared = <UuidValue>{};
    for (final entity in entities) {
      if (entity.ownerId == userId) {
        roles[entity.id!] = EntityRole.owner;
      } else {
        shared.add(entity.id!);
      }
    }
    if (shared.isNotEmpty) {
      final rows = await EntityMember.db.find(
        session,
        where: (t) => t.userId.equals(userId) & t.entityId.inSet(shared),
        transaction: transaction,
      );
      for (final row in rows) {
        roles[row.entityId] = row.role;
      }
    }
    return roles;
  }
}

/// A kind of action on an entity, checked against the caller's role.
enum EntityPermission {
  /// See the entity and everything in it.
  read,

  /// Move money, edit the plan, accounts, payees, rules and connections.
  write,

  /// Keep the books and tax records: journals, ledger accounts, period locks,
  /// tax profiles, tax categories and tax exports.
  books,

  /// Invite, remove and change the roles of editors, accountants and viewers.
  manageMembers,

  /// Delete, archive, export, rename, change the base currency or the
  /// accounting mode, and manage admins.
  owner,
}

/// The fixed table of what each role may do.
abstract final class EntityRoles {
  /// Whether [role] grants [permission].
  static bool grants(EntityRole role, EntityPermission permission) =>
      switch (role) {
        EntityRole.owner => true,
        EntityRole.admin => permission != EntityPermission.owner,
        EntityRole.editor =>
          permission == EntityPermission.read ||
              permission == EntityPermission.write,
        EntityRole.accountant =>
          permission == EntityPermission.read ||
              permission == EntityPermission.books,
        EntityRole.viewer => permission == EntityPermission.read,
      };

  /// Whether [actor] may invite, change or remove someone holding [target].
  ///
  /// Only the owner manages admins; admins manage every role below them.
  /// Nobody manages the owner.
  static bool canManage(EntityRole actor, EntityRole target) => switch (actor) {
    EntityRole.owner => target != EntityRole.owner,
    EntityRole.admin =>
      target != EntityRole.owner && target != EntityRole.admin,
    _ => false,
  };
}
