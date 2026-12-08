import 'dart:convert';

import 'package:meta/meta.dart';
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/agent/agent_pricing.dart';
import 'package:openbudget_server/src/agent/agent_provider_resolver.dart';
import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/agent/agent_usage_service.dart';
import 'package:openbudget_server/src/agent/chat_completions_client.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/money_guide/citation_resolver.dart';
import 'package:openbudget_server/src/money_guide/context_budget.dart';
import 'package:openbudget_server/src/money_guide/money_guide_prompt.dart';
import 'package:openbudget_server/src/settings/user_settings_service.dart';
import 'package:openbudget_server/src/tax/tax_service.dart';
import 'package:openbudget_server/src/tax/tax_summary_service.dart';
import 'package:serverpod/serverpod.dart';

/// Runs agent conversations: history, tools, metering and persistence.
///
/// The endpoint owns authentication and ownership checks; this service keeps
/// the model loop and can therefore be driven by tests with a mock transport.
abstract final class AgentService {
  /// The most model calls one turn may make, including tool round trips.
  static const int maxModelCalls = 6;

  /// The most characters of the first message kept as a title.
  static const int titleLength = 60;

  static final ObLogger _log = ObLogger('AgentService');

  static final ChatCompletionsClient _defaultClient = ChatCompletionsClient();

  /// Replaces the chat transport in tests.
  @visibleForTesting
  static ChatCompletionsClient? chatClientOverride;

  static ChatCompletionsClient get _client =>
      chatClientOverride ?? _defaultClient;

  /// Streams one turn as it happens.
  ///
  /// Events arrive in this order: a `usage` event after each model call, a
  /// `toolCall` for each requested tool, a `proposal` for each change the tool
  /// proposed, one `textDelta` with the assistant's reply, and finally `done`.
  static Stream<AgentEvent> chat(
    Session session, {
    required UuidValue entityId,
    required String message,
    UuidValue? conversationId,
  }) async* {
    final userId = requireAgentUserId(session);
    // In privacy mode the conversation must never reach the server: the
    // device runs the guide against the enclave instead.
    if ((await UserSettingsService.get(session)).privateGuide) {
      throw ValidationException(
        message:
            'Privacy mode is on, so the guide runs on your device. '
            'Turn privacy mode off to use the standard guide.',
      );
    }
    final trimmed = message.trim();
    if (trimmed.isEmpty) {
      throw ValidationException(message: 'Message must not be empty.');
    }
    if (estimateTokens(trimmed) > ContextBudget.maxMessageTokens) {
      throw ValidationException(message: 'Message is too long.');
    }

    // Resolve before writing anything, so a missing plan or key leaves no
    // half-started conversation behind.
    await AgentProviderResolver.resolve(session, userId, preflight: true);
    final entity = await requireAgentEntity(
      session,
      userId: userId,
      entityId: entityId,
    );

    final conversation = conversationId == null
        ? await _createConversation(
            session,
            userId: userId,
            entityId: entityId,
            title: _titleFor(trimmed),
          )
        : await _requireConversation(
            session,
            userId: userId,
            entityId: entityId,
            conversationId: conversationId,
          );
    final id = conversation.id!;

    await _appendMessage(
      session,
      conversationId: id,
      role: AgentMessageRole.user,
      content: trimmed,
    );
    await _touch(session, conversation);

    const registry = AgentToolRegistry();
    final tools = registry.definitions(canPropose: true, scopedViews: true);
    final citations = await _citationCatalogue(session, id);
    // One brief per turn: the static rules and the brief stay identical
    // across the turn's model calls, so the provider can cache them.
    final systemMessages = MoneyGuidePrompt.systemMessages(
      await _entityBrief(session, entity),
    );
    // What every call carries besides the conversation, so the history can
    // be kept under the ceiling.
    final fixedTokens =
        estimateTokens(jsonEncode(systemMessages)) +
        estimateTokens(jsonEncode(tools));
    int? turnStart;
    var loggedCompactions = 0;
    final views = <Object?>[];

    for (var call = 0; call < maxModelCalls; call++) {
      final provider = await AgentProviderResolver.resolve(session, userId);
      final window = ContextBudget.window(
        await _storedMessages(session, id),
        fixedTokens: fixedTokens,
      );
      if (!window.fits) {
        throw ValidationException(
          message:
              'This conversation is too long to continue. '
              'Start a new one.',
        );
      }
      // The new user message is the last one stored before the first call.
      final firstPosition = turnStart ??= window.messages.length - 1;
      final compactionsThisTurn = window.compactionPositions
          .where((position) => position >= firstPosition)
          .length;
      if (compactionsThisTurn > loggedCompactions) {
        loggedCompactions = compactionsThisTurn;
        _log.info(
          'Compacted history conversation=$id '
          'elided=${window.elidedResults} tokens=${window.historyTokens}',
        );
      }
      final result = await _complete(
        session,
        userId: userId,
        conversationId: id,
        provider: provider,
        messages: [...systemMessages, ...window.messages],
        tools: tools,
      );
      yield AgentEvent(
        kind: AgentEventKind.usage,
        conversationId: id,
        costMicroUsd: provider.metered ? result.usage.costMicroUsd : 0,
      );

      final reply = result.message;
      // Resolve before anything is stored or sent, so the stored text, the
      // streamed text and the history the model sees next all agree. The
      // reply arrives whole, so no chunk can split a key.
      final resolution = citations.resolve(reply.content ?? '');
      final content = resolution.text;
      if (resolution.strippedCount > 0) {
        _log.info(
          'Stripped ${resolution.strippedCount} unresolved citation keys '
          'conversation=$id',
        );
      }
      final resolvedCitations = [
        for (final source in resolution.sources) _citationFor(source),
      ];
      await _appendMessage(
        session,
        conversationId: id,
        role: AgentMessageRole.assistant,
        content: content,
        toolCallsJson: reply.toolCalls.isEmpty
            ? null
            : jsonEncode([for (final call in reply.toolCalls) call.toJson()]),
        citationsJson: resolvedCitations.isEmpty
            ? null
            : jsonEncode([
                for (final citation in resolvedCitations) citation.toJson(),
              ]),
        touchesTaxOrInvestment: resolution.touchesTaxOrInvestment,
      );

      if (reply.toolCalls.isEmpty) {
        if (content.isEmpty) {
          throw AgentProviderException(
            message: 'The assistant returned an empty reply.',
          );
        }
        yield AgentEvent(
          kind: AgentEventKind.textDelta,
          conversationId: id,
          text: content,
          viewsJson: views.isEmpty ? null : jsonEncode(views),
          citations: resolvedCitations,
          touchesTaxOrInvestment: resolution.touchesTaxOrInvestment,
        );
        break;
      }

      final context = AgentToolContext(
        session: session,
        userId: userId,
        canPropose: true,
        conversationId: id,
        entityId: entityId,
      );
      for (final toolCall in reply.toolCalls) {
        yield AgentEvent(
          kind: AgentEventKind.toolCall,
          conversationId: id,
          toolName: toolCall.name,
        );
        final isView = AgentToolRegistry.viewToolNames.contains(toolCall.name);
        final output = isView && views.length >= 3
            ? jsonEncode({'error': 'At most three views are allowed per turn.'})
            : await _runTool(registry, context, toolCall);
        if (isView) {
          final view = _viewFrom(output);
          if (view != null) views.add(view);
        }
        await _appendMessage(
          session,
          conversationId: id,
          role: AgentMessageRole.tool,
          content: output,
          toolCallId: toolCall.id,
        );
        citations.addToolResult(output);
        final proposal = await _proposalFrom(session, output);
        if (proposal != null) {
          yield AgentEvent(
            kind: AgentEventKind.proposal,
            conversationId: id,
            proposal: proposal,
          );
        }
      }
      await _touch(session, conversation);
    }

    _log.info('Agent turn finished conversation=$id');
    yield AgentEvent(kind: AgentEventKind.done, conversationId: id);
  }

  /// Each provider round trip claims its own hold. BYO calls only have a usage
  /// row and never enter the managed allowance lifecycle.
  static Future<ChatCompletionResult> _complete(
    Session session, {
    required UuidValue userId,
    required UuidValue conversationId,
    required AgentProviderSelection provider,
    required List<Map<String, Object?>> messages,
    required List<Map<String, Object?>> tools,
  }) async {
    final attemptId = provider.metered ? const Uuid().v4obj() : null;
    if (attemptId != null) {
      await AgentUsageService.reserveChat(
        session,
        attemptId: attemptId,
        userId: userId,
      );
    }

    ChatCompletionResult? result;
    ChatCompletionUsage? reportedUsage;
    try {
      result = await _client.complete(
        endpoint: provider.endpoint,
        apiKey: provider.apiKey,
        model: provider.model,
        messages: messages,
        tools: tools,
        maxCompletionTokens: provider.metered
            ? AgentUsageService.maxZenCompletionTokens
            : null,
        onReportedUsage: provider.metered
            ? (usage) {
                if (usage.promptTokens > AgentPricing.maxReportedPromptTokens ||
                    usage.cachedTokens > AgentPricing.maxReportedPromptTokens ||
                    usage.completionTokens >
                        AgentPricing.maxReportedCompletionTokens) {
                  throw AgentProviderException(
                    message: 'The provider reported invalid usage.',
                  );
                }
                reportedUsage = usage;
              }
            : null,
      );
    } finally {
      if (attemptId != null) {
        try {
          await _finishManagedCall(
            session,
            attemptId: attemptId,
            userId: userId,
            conversationId: conversationId,
            usage: result?.usage ?? reportedUsage,
          );
        } on DatabaseException {
          _reportMeteringFailure(replyAvailable: result != null);
        } on AgentUsageReservationFailure {
          _reportMeteringFailure(replyAvailable: result != null);
        }
      }
    }

    if (attemptId == null) {
      await AgentUsageService.recordByo(
        session,
        userId: userId,
        conversationId: conversationId,
        model: provider.model,
        usage: result.usage,
      );
    }
    return result;
  }

  static Future<void> _finishManagedCall(
    Session session, {
    required UuidValue attemptId,
    required UuidValue userId,
    required UuidValue conversationId,
    required ChatCompletionUsage? usage,
  }) async {
    Future<void> finish(Session billingSession) async {
      if (usage == null) {
        await AgentUsageService.release(
          billingSession,
          attemptId: attemptId,
          userId: userId,
          purpose: AgentUsagePurpose.chat,
        );
        return;
      }
      await AgentUsageService.settle(
        billingSession,
        attemptId: attemptId,
        userId: userId,
        purpose: AgentUsagePurpose.chat,
        conversationId: conversationId,
        usage: usage,
      );
    }

    // A disconnected RPC can close its session before the provider responds.
    // A separate session also keeps owner-linked token counts out of RPC logs.
    if (session is MethodStreamSession || session is MethodCallSession) {
      await session.serverpod.withSession(finish, enableLogging: false);
      return;
    }
    await finish(session);
  }

  static void _reportMeteringFailure({required bool replyAvailable}) {
    _log.warning('Managed chat usage could not be finalized.');
    if (replyAvailable) {
      throw AgentProviderException(
        message: 'The assistant usage could not be recorded.',
      );
    }
    // The provider error takes precedence when the turn already failed.
  }

  /// The Money guide's entity brief, with the guardrail answers recorded on
  /// the entity's tax profile. The MCP server hands the same brief to
  /// outside models.
  static Future<String> entityBrief(Session session, Entity entity) =>
      _entityBrief(session, entity);

  static Future<String> _entityBrief(Session session, Entity entity) async {
    final record = TaxJurisdiction.fromCountryCode(entity.countryCode) == null
        ? null
        : await TaxService.getProfile(session, entityId: entity.id!);
    final answers = record == null
        ? const <String, Object?>{}
        : jsonDecode(record.profileJson) as Map<String, Object?>;
    return MoneyGuidePrompt.brief(
      entity: entity,
      now: TaxSummaryService.now(),
      taxResident: answers['taxResident'] as bool?,
      usPerson: answers['usPerson'] as bool?,
    );
  }

  /// Lists the user's conversations for one entity, newest first.
  static Future<List<AgentConversation>> listConversations(
    Session session, {
    required UuidValue entityId,
  }) async {
    final userId = requireAgentUserId(session);
    await requireAgentEntity(session, userId: userId, entityId: entityId);

    return AgentConversation.db.find(
      session,
      where: (t) => t.entityId.equals(entityId) & t.userId.equals(userId),
      orderBy: (t) => t.updatedAt.desc(),
    );
  }

  /// Returns the user and assistant messages of one conversation, oldest
  /// first. Tool traffic stays hidden.
  static Future<List<AgentMessage>> getMessages(
    Session session, {
    required UuidValue conversationId,
  }) async {
    final userId = requireAgentUserId(session);
    await _requireConversation(
      session,
      userId: userId,
      conversationId: conversationId,
    );

    final messages = await AgentMessage.db.find(
      session,
      where: (t) => t.conversationId.equals(conversationId),
      orderBy: (t) => t.createdAt,
    );
    final visible = <AgentMessage>[];
    final views = <Object?>[];
    final viewCalls = <String>{};
    for (final message in messages) {
      if (message.role == AgentMessageRole.user) {
        views.clear();
        viewCalls.clear();
        visible.add(message);
      } else if (message.role == AgentMessageRole.assistant) {
        if (message.toolCallsJson != null) {
          final calls = jsonDecode(message.toolCallsJson!) as List;
          for (final call in calls) {
            if (call is Map &&
                call['function'] is Map &&
                AgentToolRegistry.viewToolNames.contains(
                  (call['function'] as Map)['name'],
                ) &&
                call['id'] is String) {
              viewCalls.add(call['id'] as String);
            }
          }
        }
        if (message.content.isNotEmpty) {
          message.viewsJson = views.isEmpty ? null : jsonEncode(views);
          visible.add(message);
        }
      } else if (message.role == AgentMessageRole.tool &&
          viewCalls.contains(message.toolCallId)) {
        final view = _viewFrom(message.content);
        if (view != null) views.add(view);
      }
    }
    return visible;
  }

  static Object? _viewFrom(String output) {
    final decoded = jsonDecode(output);
    return decoded is Map ? decoded['view'] : null;
  }

  /// Deletes a conversation and its messages. Proposals survive so the user
  /// can still review what was suggested.
  static Future<void> deleteConversation(
    Session session, {
    required UuidValue conversationId,
  }) async {
    final userId = requireAgentUserId(session);
    final conversation = await _requireConversation(
      session,
      userId: userId,
      conversationId: conversationId,
    );

    await AgentMessage.db.deleteWhere(
      session,
      where: (t) => t.conversationId.equals(conversationId),
    );
    await AgentConversation.db.deleteRow(session, conversation);
  }

  static Future<AgentConversation> _createConversation(
    Session session, {
    required UuidValue userId,
    required UuidValue entityId,
    required String title,
  }) {
    final now = DateTime.now().toUtc();
    return AgentConversation.db.insertRow(
      session,
      AgentConversation(
        userId: userId,
        entityId: entityId,
        title: title,
        createdAt: now,
        updatedAt: now,
      ),
    );
  }

  static Future<AgentConversation> _requireConversation(
    Session session, {
    required UuidValue userId,
    required UuidValue conversationId,
    UuidValue? entityId,
  }) async {
    final conversation = await AgentConversation.db.findById(
      session,
      conversationId,
    );
    if (conversation == null ||
        conversation.userId != userId ||
        (entityId != null && conversation.entityId != entityId)) {
      throw NotFoundException(message: 'Conversation not found');
    }
    return conversation;
  }

  static Future<AgentMessage> _appendMessage(
    Session session, {
    required UuidValue conversationId,
    required AgentMessageRole role,
    required String content,
    String? toolCallsJson,
    String? toolCallId,
    String? citationsJson,
    bool touchesTaxOrInvestment = false,
  }) => AgentMessage.db.insertRow(
    session,
    AgentMessage(
      conversationId: conversationId,
      role: role,
      content: content,
      toolCallsJson: toolCallsJson,
      toolCallId: toolCallId,
      citationsJson: citationsJson,
      touchesTaxOrInvestment: touchesTaxOrInvestment,
      createdAt: DateTime.now().toUtc(),
    ),
  );

  /// Reads the keys every tool result stored in the conversation makes
  /// citable, so a later turn can cite what an earlier turn retrieved.
  static Future<CitationCatalogue> _citationCatalogue(
    Session session,
    UuidValue conversationId,
  ) async {
    final toolMessages = await AgentMessage.db.find(
      session,
      where: (t) =>
          t.conversationId.equals(conversationId) &
          t.role.equals(AgentMessageRole.tool),
      orderBy: (t) => t.createdAt,
    );
    final catalogue = CitationCatalogue();
    for (final message in toolMessages) {
      catalogue.addToolResult(message.content);
    }
    return catalogue;
  }

  static AgentCitation _citationFor(CitationSource source) => AgentCitation(
    key: source.key,
    title: source.title,
    url: source.url,
    authority: source.authority,
    verifiedOn: source.verifiedOn,
    grade: source.grade,
    announced: source.announced,
  );

  static Future<void> _touch(
    Session session,
    AgentConversation conversation,
  ) async {
    await AgentConversation.db.updateRow(
      session,
      conversation.copyWith(updatedAt: DateTime.now().toUtc()),
    );
  }

  /// Every stored message of the conversation, oldest first. Compaction runs
  /// over these rows and never rewrites them.
  static Future<List<AgentMessage>> _storedMessages(
    Session session,
    UuidValue conversationId,
  ) => AgentMessage.db.find(
    session,
    where: (t) => t.conversationId.equals(conversationId),
    orderByList: (t) => [t.createdAt, t.id],
  );

  static Future<String> _runTool(
    AgentToolRegistry registry,
    AgentToolContext context,
    ChatCompletionToolCall toolCall,
  ) async {
    final Map<String, Object?> arguments;
    try {
      arguments = _decodeArguments(toolCall.argumentsJson);
    } on FormatException {
      return jsonEncode({'error': 'Tool arguments were not valid JSON.'});
    }
    return registry.call(context, toolCall.name, arguments);
  }

  static Map<String, Object?> _decodeArguments(String json) {
    if (json.trim().isEmpty) return const {};
    final decoded = jsonDecode(json);
    if (decoded is Map<String, Object?>) return decoded;
    throw const FormatException('Tool arguments must be a JSON object.');
  }

  static Future<AgentProposal?> _proposalFrom(
    Session session,
    String toolOutput,
  ) async {
    final Object? decoded;
    try {
      decoded = jsonDecode(toolOutput);
    } on FormatException {
      return null;
    }
    if (decoded is! Map<String, Object?>) return null;
    final proposalId = decoded['proposalId'];
    if (proposalId is! String || proposalId.isEmpty) return null;
    return AgentProposal.db.findById(session, UuidValue.fromString(proposalId));
  }

  static String _titleFor(String message) => message.runes.length <= titleLength
      ? message
      : String.fromCharCodes(message.runes.take(titleLength));
}
