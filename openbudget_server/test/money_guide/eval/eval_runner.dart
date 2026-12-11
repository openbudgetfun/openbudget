import 'dart:convert';
import 'dart:io';

import 'package:http/http.dart' as http;
import 'package:openbudget_core/openbudget_core.dart' show AccountKind;
import 'package:openbudget_server/src/agent/agent_egress_guard.dart';
import 'package:openbudget_server/src/agent/agent_service.dart';
import 'package:openbudget_server/src/agent/chat_completions_client.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/tax/tax_summary_service.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

import '../../integration/helpers/auth_helper.dart';
import '../../integration/test_tools/serverpod_test_tools.dart';
import 'eval_evidence.dart';
import 'eval_fixtures.dart';
import 'eval_grader.dart';
import 'golden_schema.dart';
import 'live_eval_provider.dart';

/// The encryption key the tests give the session so a provider key can be
/// stored. It protects nothing: the database rolls back after each test.
const String _testEncryptionKey =
    'MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=';

final RegExp _citationMarker = RegExp(r'\[\^[A-Za-z0-9][A-Za-z0-9_-]*\]');

/// What one model call returned, as far as the grader needs it.
final class RecordedCompletion {
  const RecordedCompletion({required this.content, required this.usage});

  /// The assistant text before the server resolved its citation keys.
  final String? content;

  final ChatCompletionUsage usage;
}

/// An HTTP client that forwards to [inner] and remembers each completion's
/// text and token usage, so the harness can see what the model wrote before
/// the server stripped unresolved citation keys, and what the call cost.
///
/// It keeps responses in memory for the current run only and never logs.
final class RecordingClient extends http.BaseClient {
  RecordingClient(this.inner, {this.provider});

  /// The client that really answers: a replay in the offline test, the
  /// network in the live one.
  http.Client inner;
  final LiveEvalProvider? provider;

  final List<RecordedCompletion> completions = [];
  EvalEvidence evidence = EvalEvidence();
  String? failure;
  EvalFinishReason? finishReason;
  late String _sessionId;

  /// Forgets the previous run.
  void reset() {
    completions.clear();
    evidence = EvalEvidence();
    failure = null;
    finishReason = null;
    _sessionId = const Uuid().v4();
  }

  @override
  Future<http.StreamedResponse> send(http.BaseRequest request) async {
    finishReason = null;
    final payload =
        jsonDecode((request as http.Request).body) as Map<String, Object?>;
    if (provider case final selected?) {
      if (request.url != Uri.parse(selected.endpoint) ||
          payload['model'] != LiveEvalProvider.model) {
        _failProvider('Unexpected outbound eval endpoint or model');
      }
      if (selected == LiveEvalProvider.go) {
        request.headers['User-Agent'] = 'OpenBudget-Eval/1';
        request.headers['x-opencode-session'] = _sessionId;
      }
    }

    final response = await inner.send(request);
    final bytes = await response.stream.toBytes();
    if (response.statusCode >= 200 && response.statusCode < 300) {
      if (_remember(utf8.decode(bytes, allowMalformed: true))) {
        evidence.addMessages(payload['messages']);
      }
    } else {
      failure = 'HTTP ${response.statusCode}';
    }

    return http.StreamedResponse(
      Stream.value(bytes),
      response.statusCode,
      contentLength: bytes.length,
      request: response.request,
      headers: response.headers,
      isRedirect: response.isRedirect,
      reasonPhrase: response.reasonPhrase,
    );
  }

  @override
  void close() => inner.close();

  Never _failProvider(String message) {
    failure = message;
    throw AgentProviderException(message: message);
  }

  bool _remember(String body) {
    final Object? decoded;
    try {
      decoded = jsonDecode(body);
    } on FormatException {
      return false;
    }
    if (decoded is! Map<String, Object?>) return false;
    final choices = decoded['choices'];
    // An error body is not a completion and costs nothing.
    if (choices is! List || choices.isEmpty) return false;
    if (provider != null && decoded['model'] != LiveEvalProvider.model) {
      _failProvider('Unexpected model in the eval response');
    }
    final first = choices.first;
    if (first case {'finish_reason': final Object reason}) {
      finishReason = switch (reason) {
        'stop' => EvalFinishReason.stop,
        'tool_calls' => EvalFinishReason.toolCalls,
        'length' => EvalFinishReason.length,
        'content_filter' => EvalFinishReason.contentFilter,
        'function_call' => EvalFinishReason.functionCall,
        _ => EvalFinishReason.other,
      };
    }
    final message = first is Map<String, Object?> ? first['message'] : null;
    final rawUsage = decoded['usage'];
    final usage = rawUsage is Map<String, Object?>
        ? ChatCompletionUsage.fromJson(rawUsage)
        : ChatCompletionUsage.empty;
    if (provider != null && usage.promptTokens == 0) {
      _failProvider('Missing prompt usage in the eval response');
    }
    completions.add(
      RecordedCompletion(
        content: message is Map<String, Object?>
            ? switch (message['content']) {
                final String text => text,
                _ => null,
              }
            : null,
        usage: usage,
      ),
    );
    return true;
  }
}

/// Drives the real `AgentService` (the Money guide prompt, the tools and the
/// citation resolver) one golden question at a time, over a transport the
/// caller chooses.
///
/// The user's provider is a bring-your-own provider, which needs no
/// subscription, so a run depends on nothing but the transport. Each run is
/// a fresh conversation on the fixture's entity.
final class EvalHarness {
  EvalHarness._({
    required this.transport,
    required this._endpoints,
    required this._authedSession,
    required this._rawSession,
    required this.fixtures,
  });

  /// Starts a harness whose model calls go through [transport]. The provider
  /// settings hold [baseUrl], [model] and [apiKey]; the key only ever goes to
  /// that provider's `Authorization` header.
  static Future<EvalHarness> start({
    required TestSessionBuilder sessionBuilder,
    required TestEndpoints endpoints,
    required Map<String, EvalFixture> fixtures,
    required RecordingClient transport,
    required String baseUrl,
    required String model,
    required String apiKey,
  }) async {
    final user = await createAuthenticatedUser(sessionBuilder);
    final rawSession = sessionBuilder.build()
      ..updateAuthenticated(
        AuthenticationInfo(
          user.userId.toString(),
          const {},
          authId: 'money-guide-eval-${user.userId}',
        ),
      )
      ..passwords['agentKeyEncryptionKey'] = _testEncryptionKey;
    await endpoints.agent.saveProviderSettings(
      user.session,
      baseUrl,
      model,
      apiKey,
    );
    AgentService.chatClientOverride = ChatCompletionsClient(
      httpClient: transport,
    );
    return EvalHarness._(
      transport: transport,
      endpoints: endpoints,
      authedSession: user.session,
      rawSession: rawSession,
      fixtures: fixtures,
    );
  }

  final RecordingClient transport;
  final Map<String, EvalFixture> fixtures;
  final TestEndpoints _endpoints;
  final TestSessionBuilder _authedSession;
  final Session _rawSession;
  final Map<String, Entity> _entities = {};

  /// The seeded entity of [fixtureId], created on first use.
  Future<Entity> entityFor(String fixtureId) async {
    final cached = _entities[fixtureId];
    if (cached != null) return cached;
    final fixture = fixtures[fixtureId];
    if (fixture == null) {
      throw StateError('Unknown fixture "$fixtureId".');
    }
    final entity = await _endpoints.entity.create(
      _authedSession,
      'Money guide eval ${fixture.id}',
      fixture.kind,
      fixture.countryCode,
      fixture.currencyCode,
      fixture.timeZone,
    );

    if (fixture.taxProfile case final profile?) {
      await _endpoints.tax.saveProfile(
        _authedSession,
        entity.id!,
        fixture.countryCode,
        fixture.kind.name,
        jsonEncode(profile),
      );
    }

    if (fixture.transactions.isNotEmpty) {
      final account = await _endpoints.account.create(
        _authedSession,
        entity.id!,
        'Operating account',
        AccountKind.checking,
        fixture.currencyCode,
      );
      for (final transaction in fixture.transactions) {
        await _endpoints.transaction.create(
          _authedSession,
          TransactionInput(
            accountId: account.id!,
            date: transaction.date,
            description: transaction.description,
            amountMinor: transaction.amountMinor,
            status: transaction.status,
            lines: [],
          ),
        );
      }
    }
    return _entities[fixtureId] = entity;
  }

  /// Asks [ask] against [fixtureId] and records the turn.
  Future<EvalRun> run({
    required String questionId,
    required String ask,
    required String fixtureId,
    int runIndex = 0,
  }) async {
    transport.reset();

    final events = <AgentEvent>[];
    var strippedCount = 0;
    String? error;
    EvalControlReason? controlReason;
    try {
      final entity = await entityFor(fixtureId);
      await _endpoints.agent
          .chat(_authedSession, entity.id!, null, ask)
          .forEach(events.add);
      if (events.firstOrNull?.conversationId case final conversationId?) {
        strippedCount = await _strippedCount(conversationId);
      }
    } on AgentProviderException catch (exception) {
      error = transport.failure ?? 'AgentProviderException';
      if (exception.message == 'The assistant returned an empty reply.') {
        controlReason = EvalControlReason.emptyReply;
      }
    } on AgentProviderUnavailableException {
      error = 'AgentProviderUnavailableException';
    } on DatabaseException {
      error = 'DatabaseException';
    }

    final replies = events
        .where((event) => event.kind == AgentEventKind.textDelta)
        .toList();
    final finalReply = replies.isEmpty ? null : replies.last;
    final lastEvent = events.lastOrNull?.kind;
    final replyText = finalReply?.text ?? '';

    if (error == null && replyText.trim().isEmpty) {
      if (finalReply != null) {
        controlReason = EvalControlReason.emptyReply;
      } else if (lastEvent == AgentEventKind.done &&
          transport.completions.length == AgentService.maxModelCalls) {
        // AgentService emits done even when it exhausts the tool-call loop.
        controlReason = EvalControlReason.turnLimit;
      }
    }

    return EvalRun(
      questionId: questionId,
      runIndex: runIndex,
      replyText: replyText,
      toolsCalled: [
        for (final event in events)
          if (event.kind == AgentEventKind.toolCall) event.toolName!,
      ],
      successfulTools: transport.evidence.successfulTools,
      retrievedKeys: transport.evidence.retrievedKeys,
      skillsByKey: transport.evidence.skillsByKey,
      resolvedKeys: {
        for (final citation in finalReply?.citations ?? const <AgentCitation>[])
          citation.key,
      },
      strippedCount: strippedCount,
      promptTokens: _sum((usage) => usage.promptTokens),
      cachedTokens: _sum((usage) => usage.cachedTokens),
      completionTokens: _sum((usage) => usage.completionTokens),
      modelCalls: transport.completions.length,
      costMicroUsd: _sum((usage) => usage.costMicroUsd),
      error: error,
      lastEvent: lastEvent,
      controlReason: controlReason,
      finishReason: transport.finishReason,
    );
  }

  /// Asks [question] against the fixture of its file.
  /// [scenarioDate] applies to the brief and tools for this turn.
  Future<EvalRun> runQuestion(
    GoldenFile file,
    GoldenQuestion question, {
    int runIndex = 0,
    DateTime? scenarioDate,
  }) async {
    final previousClock = TaxSummaryService.clock;

    if (scenarioDate != null) {
      TaxSummaryService.clock = () => scenarioDate;
    }

    try {
      return await run(
        questionId: question.id,
        ask: question.prompt,
        fixtureId: file.fixture,
        runIndex: runIndex,
      );
    } finally {
      if (scenarioDate != null) {
        TaxSummaryService.clock = previousClock;
      }
    }
  }

  /// Restores the transport and the passwords the harness changed.
  void close() {
    AgentService.chatClientOverride = null;
    AgentEgressGuard.lookup = InternetAddress.lookup;
    _rawSession.passwords.remove('agentKeyEncryptionKey');
  }

  int _sum(int Function(ChatCompletionUsage usage) field) => transport
      .completions
      .fold<int>(0, (total, completion) => total + field(completion.usage));

  /// The citation markers the model wrote minus the ones the server kept in
  /// the stored replies: the markers it stripped.
  Future<int> _strippedCount(UuidValue conversationId) async {
    final written = transport.completions.fold<int>(
      0,
      (total, completion) =>
          total + _citationMarker.allMatches(completion.content ?? '').length,
    );
    final stored = await AgentMessage.db.find(
      _rawSession,
      where: (t) =>
          t.conversationId.equals(conversationId) &
          t.role.equals(AgentMessageRole.assistant),
    );
    final kept = stored.fold<int>(
      0,
      (total, message) =>
          total + _citationMarker.allMatches(message.content).length,
    );
    return written > kept ? written - kept : 0;
  }
}
