import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/agent/views/agent_view_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';

/// The interfaces outside AI apps wrote for the signed-in person, for the
/// app's `/views/<id>` page.
class AgentViewEndpoint extends Endpoint {
  AgentViewEndpoint({AgentViewService? views})
    : _views = views ?? AgentViewService();

  final AgentViewService _views;

  @override
  bool get requireLogin => true;

  /// One of the person's views.
  Future<AgentViewDocument> get(Session session, UuidValue viewId) =>
      _views.get(session, userId: requireAgentUserId(session), id: viewId);

  /// Deletes one of the person's views.
  Future<void> delete(Session session, UuidValue viewId) =>
      _views.delete(session, userId: requireAgentUserId(session), id: viewId);
}
