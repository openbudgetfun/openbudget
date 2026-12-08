import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';

/// Reads the signed-in user, or throws when the session is anonymous.
///
/// The MCP route elevates its web session to the access token's owner with
/// `session.updateAuthenticated`, so both the endpoint path and the MCP path
/// arrive here with the caller's identity.
UuidValue requireAgentUserId(Session session) {
  final userIdentifier = session.authenticated?.userIdentifier;
  if (userIdentifier == null) throw AuthenticationRequiredException();
  return UuidValue.fromString(userIdentifier);
}

/// Loads an entity that [userId] may use with [permission].
///
/// The agent checks the stored owner and membership rather than
/// `session.authenticated`, so a tool can also act for an explicit user the
/// registry context carries. A user without access sees "not found", so the
/// agent never confirms that someone else's entity exists.
Future<Entity> requireAgentEntity(
  Session session, {
  required UuidValue userId,
  required UuidValue entityId,
  EntityPermission permission = EntityPermission.read,
}) async {
  final entity = await Entity.db.findById(session, entityId);
  if (entity == null) throw NotFoundException(message: 'Entity not found');
  final role = await EntityAccess.roleOf(session, entity, userId);
  if (role == null) throw NotFoundException(message: 'Entity not found');
  if (!EntityRoles.grants(role, permission)) throw ForbiddenException();
  return entity;
}
