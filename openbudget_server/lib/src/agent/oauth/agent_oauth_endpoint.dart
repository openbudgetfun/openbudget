import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/agent/mcp/agent_access_token_service.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';

/// The signed-in half of connecting an outside AI app.
///
/// The authorize route sends the browser to the app's connect screen with a
/// request handle. The screen reads the request here, then approves or
/// denies it and follows the returned redirect back to the AI app. The same
/// endpoint lists and disconnects connected apps.
class AgentOAuthEndpoint extends Endpoint {
  AgentOAuthEndpoint({AgentOAuthService? service})
    : _service = service ?? AgentOAuthService();

  final AgentOAuthService _service;

  @override
  bool get requireLogin => true;

  /// What the connect screen shows for one pending request.
  Future<AgentOAuthConsentView> describeRequest(
    Session session,
    String handle,
  ) {
    requireAgentUserId(session);
    return _service.describe(session, handle: handle);
  }

  /// Connects the app at [accessLevel] and returns where to send the browser.
  Future<AgentOAuthDecision> approveRequest(
    Session session,
    String handle,
    AgentAccessLevel accessLevel,
  ) => _service.approve(
    session,
    userId: requireAgentUserId(session),
    handle: handle,
    level: accessLevel,
  );

  /// Refuses the app and returns where to send the browser.
  Future<AgentOAuthDecision> denyRequest(Session session, String handle) {
    requireAgentUserId(session);
    return _service.deny(session, handle: handle);
  }

  /// Every connected AI app, by sign-in or access token, newest first.
  Future<List<AgentConnectionView>> listConnections(Session session) =>
      _service.listConnections(session, requireAgentUserId(session));

  /// Disconnects one app. [kind] is `oauth` or `token`, as listed.
  Future<void> disconnect(Session session, String kind, UuidValue id) async {
    final userId = requireAgentUserId(session);
    if (kind == 'token') {
      await AgentAccessTokenService().revoke(session, userId: userId, id: id);
      return;
    }
    await _service.revokeConnection(session, userId: userId, grantId: id);
  }
}
