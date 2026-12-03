import 'package:openbudget_server/src/agent/agent_usage_service.dart';
import 'package:serverpod/serverpod.dart';

/// Removes reservation replay records after their retention window.
class AgentUsagePruneFutureCall extends FutureCall {
  static const identifier = 'agent-usage-prune-hourly';
  static const interval = Duration(hours: 1);

  Future<void> prune(Session session) =>
      AgentUsageService.pruneReservations(session);
}
