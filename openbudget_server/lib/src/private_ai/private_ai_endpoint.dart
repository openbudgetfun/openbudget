import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/private_ai/private_ai_service.dart';
import 'package:serverpod/serverpod.dart';

/// Privacy mode for the Money guide. See [PrivateAiService].
class PrivateAiEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  /// Whether privacy mode is available, paid for and on.
  Future<PrivateAiStatus> status(Session session) =>
      PrivateAiService.status(session);

  /// Turns privacy mode on or off.
  Future<PrivateAiStatus> setEnabled(
    Session session, {
    required bool enabled,
  }) => PrivateAiService.setEnabled(session, enabled: enabled);

  /// The guide's rules, brief and tools, for a device to run it itself.
  Future<PrivateGuide> guide(Session session, UuidValue entityId) =>
      PrivateAiService.guide(session, entityId: entityId);

  /// Runs one tool the model asked for and returns its JSON result.
  Future<String> runTool(
    Session session,
    UuidValue entityId,
    String name,
    String argumentsJson,
  ) => PrivateAiService.runTool(
    session,
    entityId: entityId,
    name: name,
    argumentsJson: argumentsJson,
  );
}
