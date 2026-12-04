import 'dart:convert';
import 'dart:io';

import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:openbudget_server/src/agent/agent_egress_guard.dart';
import 'package:openbudget_server/src/agent/agent_service.dart';
import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/agent/chat_completions_client.dart';
import 'package:openbudget_server/src/billing/entitlement_service.dart';
import 'package:openbudget_server/src/entities/entity_realtime_notifier.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/money_guide/agent_ui_reference.dart';
import 'package:openbudget_server/src/transactions/transaction_writer.dart';
import 'package:test/test.dart';

import '../budget/budget_helpers.dart';
import '../support/budget_test_book.dart';
import '../support/pg_test_server.dart';

void main() {
  late PgTestServer server;
  var started = false;
  setUpAll(() async {
    server = await PgTestServer.start();
    started = true;
  });
  tearDownAll(() async {
    if (started) await server.stop();
  });
  tearDown(() {
    AgentService.chatClientOverride = null;
    AgentEgressGuard.lookup = InternetAddress.lookup;
    TransactionWriter.resetForTests();
    EntityRealtimeNotifier.resetForTests();
  });

  test('foreign currency activity resolves in the base currency', () async {
    TransactionWriter.debugPublisher = (
      session,
      entityId,
      scope, {
      month,
      accountId,
    }) async {};
    EntityRealtimeNotifier.debugPublisher = (
      session,
      entityId,
      scope, {
      month,
      accountId,
    }) async {};
    final fixture = await BudgetFixture.create(
      server.anonymousSession(),
      envelopeCount: 1,
    );
    final usd = await fixture.book.addAccount(currencyCode: 'USD');
    final envelope = fixture.envelopes.single;
    await fixture.allocate(202611, {envelope: 5000});
    await fixture.spend(envelope, 1000, accountId: usd.id, fxRate: '0.8');
    final context = AgentToolContext(
      session: fixture.session,
      userId: fixture.book.userId,
      canPropose: false,
      entityId: fixture.entityId,
    );
    final result = jsonDecode(
      await const AgentToolRegistry().call(context, 'compose_budget_view', {
        'dataset': 'envelope_funding',
        'fields': ['availableMinor'],
        'month': 202611,
        'filter': 'all',
        'order': 'name',
      }),
    ) as Map;
    final view = result['view'] as Map;
    expect(view['currencyCode'], 'GBP');
    final row = ((view['data'] as Map)['envelopes'] as List).single as Map;
    expect(row['availableMinor'], '4200');
    expect(row['availableDisplay'], '42.00 GBP');
    expect(view['textFallback'], contains('42.00 GBP'));
    expect(view['period'], {'month': 202611});
  });

  test('view displays safe minor-unit limits at currency precision', () async {
    const min = -9007199254740991;
    const max = 9007199254740991;
    for (final (currency, amount, display) in [
      ('JPY', min, '-9007199254740991 JPY'),
      ('JPY', max, '9007199254740991 JPY'),
      ('GBP', min, '-90071992547409.91 GBP'),
      ('GBP', max, '90071992547409.91 GBP'),
      ('KWD', min, '-9007199254740.991 KWD'),
      ('KWD', max, '9007199254740.991 KWD'),
      ('ZZZ', min, '-90071992547409.91 ZZZ'),
    ]) {
      final fixture = await BudgetFixture.create(
        server.anonymousSession(),
        baseCurrencyCode: currency,
        envelopeCount: 1,
      );
      await MonthlyAllocation.db.insertRow(
        fixture.session,
        MonthlyAllocation(
          entityId: fixture.entityId,
          envelopeId: fixture.envelopes.single.id!,
          month: 202611,
          allocatedMinor: amount,
        ),
      );
      final context = AgentToolContext(
        session: fixture.session,
        userId: fixture.book.userId,
        canPropose: false,
        entityId: fixture.entityId,
      );
      final result = jsonDecode(
        await const AgentToolRegistry().call(context, 'compose_budget_view', {
          'dataset': 'envelope_funding',
          'fields': ['assignedMinor'],
          'month': 202611,
          'filter': 'all',
          'order': 'name',
        }),
      ) as Map;
      expect(result, contains('view'), reason: '$currency $amount: $result');
      final view = result['view'] as Map;
      final row = ((view['data'] as Map)['envelopes'] as List).single as Map;
      expect(row['assignedMinor'], amount.toString());
      expect(row['assignedDisplay'], display);
      expect(view['textFallback'], contains(display));
    }
  });

  test('scripted question turn is retained and scoped', () async {
    final session = server.anonymousSession();
    final book = await BudgetTestBook.create(session);
    session.passwords['opencodeZenApiKey'] = 'test-key';
    session.passwords['agentKeyEncryptionKey'] =
        'MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=';
    final now = DateTime.now().toUtc();
    await EntitlementService.record(
      session,
      userId: book.userId,
      source: EntitlementSource.stripe,
      externalId: 'test-subscription-question',
      status: EntitlementStatus.active,
      currentPeriodStart: now.subtract(const Duration(days: 1)),
      currentPeriodEnd: now.add(const Duration(days: 30)),
    );
    AgentEgressGuard.lookup = (_) async => [InternetAddress('203.0.113.10')];
    const spec = <String, Object?>{
      'question': 'Which month should I chart?',
      'document':
          '<Row><Button action="ask" value="2026-11">November 2026</Button> '
          '<Button action="ask" value="2026-10">October 2026</Button></Row>',
      'textFallback': 'November 2026 or October 2026.',
    };
    AgentService.chatClientOverride = ChatCompletionsClient(
      httpClient: MockClient((request) async {
        final sent = jsonDecode(request.body) as Map<String, dynamic>;
        final first = (sent['messages'] as List<dynamic>).every(
          (message) => (message as Map)['role'] != 'tool',
        );
        final message = first
            ? {
                'role': 'assistant',
                'content': null,
                'tool_calls': [
                  {
                    'id': 'call_question',
                    'type': 'function',
                    'function': {
                      'name': 'ask_budget_question',
                      'arguments': jsonEncode(spec),
                    },
                  },
                ],
              }
            : {
                'role': 'assistant',
                'content': 'Which month should I chart?',
              };
        return http.Response(
          jsonEncode({
            'id': 'test',
            'object': 'chat.completion',
            'model': 'test-model',
            'choices': [
              {
                'index': 0,
                'message': message,
                'finish_reason': first ? 'tool_calls' : 'stop',
              },
            ],
            'usage': {'prompt_tokens': 1000, 'completion_tokens': 200},
          }),
          200,
          headers: {'content-type': 'application/json'},
        );
      }),
    );
    final events = await AgentService.chat(
      session,
      entityId: book.entity.id!,
      message: 'Show me a chart of my budget',
    ).toList();
    final reply = events.singleWhere(
      (event) => event.kind == AgentEventKind.textDelta,
    );
    final views = jsonDecode(reply.viewsJson!) as List;
    final view = views.single as Map;
    expect(view['version'], 1);
    expect(view['dataset'], 'budget_question');
    expect(view['source'], {
      'type': 'budget_conversation',
      'entityId': book.entity.id.toString(),
    });
    expect(view['question'], 'Which month should I chart?');
    expect(view['document'], contains('action="ask"'));
    expect(view['textFallback'], 'November 2026 or October 2026.');
    expect(
      (await AgentService.getMessages(
        session,
        conversationId: reply.conversationId,
      )).last.viewsJson,
      reply.viewsJson,
    );

    const registry = AgentToolRegistry();
    final context = AgentToolContext(
      session: session,
      userId: book.userId,
      canPropose: false,
      entityId: book.entity.id,
    );
    final created = jsonDecode(
      await registry.call(context, 'ask_budget_question', spec),
    ) as Map;
    expect((created['view'] as Map)['dataset'], 'budget_question');
    for (final invalid in <Map<String, Object?>>[
      {...spec, 'rows': []},
      {...spec, 'document': 'Which month?'},
      {
        ...spec,
        'document': '<Button action="delete" value="x">Delete</Button>',
      },
      {...spec, 'question': ''},
      {...spec, 'textFallback': 'x' * 2001},
      {...spec, 'entityId': book.entity.id.toString()},
    ]) {
      expect(
        jsonDecode(
          await registry.call(context, 'ask_budget_question', invalid),
        ),
        contains('error'),
      );
    }
    final unscoped = AgentToolContext(
      session: session,
      userId: book.userId,
      canPropose: true,
    );
    expect(
      jsonDecode(
        await registry.call(unscoped, 'ask_budget_question', const {}),
      ),
      containsPair('error', 'Unknown tool "ask_budget_question".'),
    );
    final otherId = await server.insertAuthUser();
    final other = AgentToolContext(
      session: session,
      userId: otherId,
      canPropose: false,
      entityId: book.entity.id,
    );
    expect(
      jsonDecode(await registry.call(other, 'ask_budget_question', spec)),
      containsPair('error', 'Entity not found'),
    );
  });

  test('scripted view turn is retained and scoped', () async {
    final session = server.anonymousSession();
    final book = await BudgetTestBook.create(session);
    final envelope = await book.addEnvelope(name: 'Synthetic groceries');
    session.passwords['opencodeZenApiKey'] = 'test-key';
    session.passwords['agentKeyEncryptionKey'] =
        'MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=';
    final now = DateTime.now().toUtc();
    await EntitlementService.record(
      session,
      userId: book.userId,
      source: EntitlementSource.stripe,
      externalId: 'test-subscription',
      status: EntitlementStatus.active,
      currentPeriodStart: now.subtract(const Duration(days: 1)),
      currentPeriodEnd: now.add(const Duration(days: 30)),
    );
    AgentEgressGuard.lookup = (_) async => [InternetAddress('203.0.113.10')];
    final requests = <http.Request>[];
    AgentService.chatClientOverride = ChatCompletionsClient(
      httpClient: MockClient((request) async {
        requests.add(request);
        var document = '';
        if (requests.length == 2) {
          final sent = jsonDecode(request.body) as Map<String, dynamic>;
          final toolMessage = (sent['messages'] as List<dynamic>)
              .cast<Map<String, dynamic>>()
              .singleWhere((message) => message['role'] == 'tool');
          final result = jsonDecode(
            toolMessage['content'] as String,
          ) as Map<String, dynamic>;
          final reference = result['reference'] as String;
          final component = RegExp('### `<(DataTable)>`')
              .firstMatch(reference)![1];
          document = '<$component rows={envelopes} />';
        }
        final message = requests.length <= 2
            ? {
                'role': 'assistant',
                'content': null,
                'tool_calls': [
                  {
                    'id': 'call_${requests.length}',
                    'type': 'function',
                    'function': {
                      'name': requests.length == 1
                          ? 'get_agent_ui_reference'
                          : 'compose_budget_view',
                      'arguments': jsonEncode(
                        requests.length == 1
                            ? {}
                            : {
                                'dataset': 'envelope_funding',
                                'fields': ['assignedMinor'],
                                'month': 202611,
                                'filter': 'all',
                                'order': 'name',
                                'document': document,
                              },
                      ),
                    },
                  },
                ],
              }
            : {'role': 'assistant', 'content': 'Here is the plan.'};
        return http.Response(
          jsonEncode({
            'id': 'test',
            'object': 'chat.completion',
            'model': 'test-model',
            'choices': [
              {
                'index': 0,
                'message': message,
                'finish_reason': requests.length <= 2 ? 'tool_calls' : 'stop',
              },
            ],
            'usage': {'prompt_tokens': 1000, 'completion_tokens': 200},
          }),
          200,
          headers: {'content-type': 'application/json'},
        );
      }),
    );
    final events = await AgentService.chat(
      session,
      entityId: book.entity.id!,
      message: 'Show this month',
    ).toList();
    final reply = events.singleWhere(
      (event) => event.kind == AgentEventKind.textDelta,
    );
    final views = jsonDecode(reply.viewsJson!) as List;
    final view = views.single as Map;
    expect(view['currencyCode'], 'GBP');
    expect((view['data'] as Map)['envelopes'], [
      containsPair('id', envelope.id.toString()),
    ]);
    expect(
      (await AgentService.getMessages(
        session,
        conversationId: reply.conversationId,
      )).last.viewsJson,
      reply.viewsJson,
    );
    expect(requests.first.body, contains('compose_budget_view'));
    expect(requests.first.body, contains('DataTable rows={envelopes}'));
    final sent = jsonDecode(requests.first.body) as Map;
    final systemMessage = (sent['messages'] as List).first as Map;
    expect(systemMessage['content'], isNot(contains(agentUiReference.trim())));
    final second = jsonDecode(requests[1].body) as Map;
    final toolMessage = (second['messages'] as List<dynamic>)
        .cast<Map<String, dynamic>>()
        .singleWhere(
          (message) => message['role'] == 'tool',
        );
    final reference = jsonDecode(toolMessage['content'] as String) as Map;
    expect(reference['reference'], agentUiReference);
    expect(reference['reference'], contains('<DataTable'));
    expect(requests[2].body, contains('compose_budget_view'));

    const registry = AgentToolRegistry();
    final context = AgentToolContext(
      session: session,
      userId: book.userId,
      canPropose: false,
      entityId: book.entity.id,
    );
    const spec = <String, Object?>{
      'dataset': 'envelope_funding',
      'fields': ['assignedMinor'],
      'month': 202611,
      'filter': 'all',
      'order': 'name',
    };
    expect(
      jsonDecode(
        await registry.call(context, 'compose_budget_view', {
          ...spec,
          'rows': [],
        }),
      ),
      contains('error'),
    );
    for (final invalid in [
      {
        ...spec,
        'fields': ['unknown'],
      },
      {...spec, 'document': 'x' * 4097},
      {...spec, 'entityId': book.entity.id.toString()},
    ]) {
      expect(
        jsonDecode(
          await registry.call(context, 'compose_budget_view', invalid),
        ),
        contains('error'),
      );
    }
    expect(
      jsonDecode(
        await registry.call(context, 'compose_budget_view', {
          ...spec,
          'month': 202613,
        }),
      ),
      contains('error'),
    );
    final unscoped = AgentToolContext(
      session: session,
      userId: book.userId,
      canPropose: true,
    );
    for (final name in ['compose_budget_view', 'get_agent_ui_reference']) {
      expect(
        jsonDecode(await registry.call(unscoped, name, const {})),
        containsPair('error', 'Unknown tool "$name".'),
      );
    }
    final otherId = await server.insertAuthUser();
    final otherSession = server.authenticatedSession(otherId);
    await expectLater(
      AgentService.getMessages(
        otherSession,
        conversationId: reply.conversationId,
      ),
      throwsA(isA<NotFoundException>()),
    );
    final other = AgentToolContext(
      session: session,
      userId: otherId,
      canPropose: false,
      entityId: book.entity.id,
    );
    expect(
      jsonDecode(await registry.call(other, 'compose_budget_view', spec)),
      containsPair('error', 'Entity not found'),
    );
    expect(
      jsonDecode(
        await registry.call(other, 'get_agent_ui_reference', const {}),
      ),
      containsPair('error', 'Entity not found'),
    );
  });
}
