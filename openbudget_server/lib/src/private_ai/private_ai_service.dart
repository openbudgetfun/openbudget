import 'dart:convert';

import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/agent/agent_service.dart';
import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/billing/entitlement_service.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/money_guide/money_guide_prompt.dart';
import 'package:openbudget_server/src/private_ai/private_ai_config.dart';
import 'package:openbudget_server/src/settings/user_settings_service.dart';
import 'package:serverpod/serverpod.dart';

/// Privacy mode: the switch, and what a device needs to run the guide.
///
/// In privacy mode the guide's loop runs on the device. The device asks the
/// enclave through the relay, and runs the tools the model asks for here,
/// one call at a time. The server answers tool calls from the ledger as it
/// always does, but it never receives the conversation, so it stores none.
abstract final class PrivateAiService {
  /// The largest tool argument object a device may send.
  static const int maxArgumentsBytes = 64 * 1024;

  /// Whether privacy mode is configured, paid for and on.
  static Future<PrivateAiStatus> status(Session session) async {
    final userId = requireAgentUserId(session);
    final settings = await UserSettingsService.get(session);
    return PrivateAiStatus(
      available: PrivateAiConfig.apiKey(session) != null,
      entitled: await EntitlementService.includesPrivacy(session, userId),
      enabled: settings.privateGuide,
      defaultModel: PrivateAiConfig.defaultModel,
      models: PrivateAiConfig.chatModels.keys.toList(),
      transcriptionModel: PrivateAiConfig.transcriptionModel,
      maxOutputTokens: PrivateAiConfig.maxOutputTokens,
      relayPath: PrivateAiConfig.relayPath,
      enclaveHost: PrivateAiConfig.enclaveHost,
    );
  }

  /// Turns privacy mode on or off for the signed-in person.
  ///
  /// Turning it on needs the private plan and a configured provider.
  /// Turning it off always works, even after the plan lapses.
  static Future<PrivateAiStatus> setEnabled(
    Session session, {
    required bool enabled,
  }) async {
    final userId = requireAgentUserId(session);
    if (enabled) {
      if (PrivateAiConfig.apiKey(session) == null) {
        throw ValidationException(
          message: 'Privacy mode is not available on this server.',
        );
      }
      if (!await EntitlementService.includesPrivacy(session, userId)) {
        throw ForbiddenException(
          message: 'Privacy mode needs the Private plan.',
        );
      }
    }
    await session.db.transaction((transaction) async {
      final settings = await UserSettingsService.get(
        session,
        transaction: transaction,
      );
      await UserSettings.db.updateRow(
        session,
        settings.copyWith(
          privateGuide: enabled,
          updatedAt: DateTime.now().toUtc(),
        ),
        transaction: transaction,
      );
    });
    return status(session);
  }

  /// The guide's rules, entity brief and tools for one entity.
  static Future<PrivateGuide> guide(
    Session session, {
    required UuidValue entityId,
  }) async {
    final userId = await _requirePrivate(session);
    final entity = await requireAgentEntity(
      session,
      userId: userId,
      entityId: entityId,
    );
    final canPropose = await _canPropose(session, entity, userId);
    return PrivateGuide(
      systemMessagesJson: jsonEncode(
        MoneyGuidePrompt.systemMessages(
          await AgentService.entityBrief(session, entity),
        ),
      ),
      toolsJson: jsonEncode(
        const AgentToolRegistry().definitions(
          canPropose: canPropose,
          scopedViews: true,
        ),
      ),
      canPropose: canPropose,
      model: PrivateAiConfig.defaultModel,
    );
  }

  /// Runs one tool the enclave's model asked for, and returns its JSON
  /// result for the device to send back.
  ///
  /// Proposals it makes belong to no conversation; the person applies or
  /// dismisses them from the proposals list as usual.
  static Future<String> runTool(
    Session session, {
    required UuidValue entityId,
    required String name,
    required String argumentsJson,
  }) async {
    final userId = await _requirePrivate(session);
    final entity = await requireAgentEntity(
      session,
      userId: userId,
      entityId: entityId,
    );
    if (utf8.encode(argumentsJson).length > maxArgumentsBytes) {
      throw ValidationException(message: 'The tool arguments are too long.');
    }
    final Object? decoded;
    try {
      decoded = argumentsJson.trim().isEmpty ? {} : jsonDecode(argumentsJson);
    } on FormatException {
      return jsonEncode({'error': 'The arguments were not valid JSON.'});
    }
    if (decoded is! Map<String, Object?>) {
      return jsonEncode({'error': 'The arguments must be a JSON object.'});
    }
    return const AgentToolRegistry().call(
      AgentToolContext(
        session: session,
        userId: userId,
        canPropose: await _canPropose(session, entity, userId),
        entityId: entityId,
      ),
      name,
      // The guide is scoped to one entity; a tool that names none gets it.
      {'entityId': entityId.uuid, ...decoded},
    );
  }

  static Future<bool> _canPropose(
    Session session,
    Entity entity,
    UuidValue userId,
  ) async {
    final role = await EntityAccess.roleOf(session, entity, userId);
    return role != null && EntityRoles.grants(role, EntityPermission.write);
  }

  /// The caller, once privacy mode is paid for and switched on.
  static Future<UuidValue> _requirePrivate(Session session) async {
    final userId = requireAgentUserId(session);
    if (!await EntitlementService.includesPrivacy(session, userId)) {
      throw ForbiddenException(message: 'Privacy mode needs the Private plan.');
    }
    final settings = await UserSettingsService.get(session);
    if (!settings.privateGuide) {
      throw ValidationException(message: 'Turn on privacy mode first.');
    }
    return userId;
  }
}
