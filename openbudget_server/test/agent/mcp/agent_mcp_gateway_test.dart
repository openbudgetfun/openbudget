import 'dart:convert';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/mcp/agent_access_token_service.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_gateway.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_guide.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_rate_limiter.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_response.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;
import 'package:test/test.dart';

import '../../integration/helpers/auth_helper.dart';
import '../../integration/test_tools/serverpod_test_tools.dart';

var _userCounter = 0;

({TestSessionBuilder session, UuidValue userId}) _newUser(
  TestSessionBuilder base,
) {
  final counter = ++_userCounter;
  final id =
      '50000000-0000-4000-a000-${counter.toRadixString(16).padLeft(12, '0')}';
  return (
    session: createAuthenticatedSession(base, userIdentifier: id),
    userId: UuidValue.fromString(id),
  );
}

/// Inserts the auth user row that entity-owned tables reference.
Future<void> _ensureAuthUser(TestSessionBuilder base, UuidValue userId) async {
  final session = base.build();
  await session.db.unsafeExecute(
    'INSERT INTO serverpod_auth_core_user '
    '(id, "createdAt", "scopeNames", blocked) '
    "VALUES (@id::uuid, now(), '[]'::json, false) "
    'ON CONFLICT (id) DO NOTHING',
    parameters: QueryParameters.named({'id': userId.toString()}),
  );
  await session.close();
}

String _request(
  String method, {
  Object? id = 1,
  Map<String, Object?>? params,
}) => jsonEncode({
  'jsonrpc': '2.0',
  'id': id,
  'method': method,
  'params': ?params,
});

Map<String, Object?> _body(AgentMcpResponse response) =>
    jsonDecode(response.body) as Map<String, Object?>;

Map<String, Object?> _error(AgentMcpResponse response) =>
    _body(response)['error']! as Map<String, Object?>;

Map<String, Object?> _result(AgentMcpResponse response) =>
    _body(response)['result']! as Map<String, Object?>;

/// The plan month as yyyymm.
int _month(DateTime date) => date.year * 100 + date.month;

void main() {
  withServerpod('Given AgentMcpGateway', (sessionBuilder, endpoints) {
    late TestSessionBuilder authedSession;
    late UuidValue userId;
    late Session rawSession;
    late String secret;

    setUp(() async {
      final user = _newUser(sessionBuilder);
      await _ensureAuthUser(sessionBuilder, user.userId);
      authedSession = user.session;
      userId = user.userId;
      rawSession = sessionBuilder.build();
      final created = await AgentAccessTokenService().create(
        rawSession,
        userId: userId,
        name: 'Claude Code',
        canPropose: true,
      );
      secret = created.token;
    });

    Future<String> createToken({bool canPropose = true}) async {
      final created = await AgentAccessTokenService().create(
        rawSession,
        userId: userId,
        name: canPropose ? 'Writer' : 'Reader',
        canPropose: canPropose,
      );
      return created.token;
    }

    Future<AgentMcpResponse> send(
      String body, {
      AgentMcpGateway? handler,
      String? token,
      String? origin,
      String method = 'POST',
    }) => (handler ?? AgentMcpGateway()).handle(
      rawSession,
      httpMethod: method,
      rawBody: body,
      authorization: 'Bearer ${token ?? secret}',
      origin: origin,
    );

    Future<Entity> createEntity(String name) => endpoints.entity.create(
      authedSession,
      name,
      EntityKind.individual,
      'GB',
      'GBP',
      'Europe/London',
    );

    Future<({Entity entity, Envelope from, Envelope to, int month})>
    createMoveSetup() async {
      final entity = await createEntity('Household');
      final category = await endpoints.category.create(
        authedSession,
        entity.id!,
        'Everyday',
      );
      final from = await endpoints.envelope.create(
        authedSession,
        category.id!,
        'Groceries',
      );
      final to = await endpoints.envelope.create(
        authedSession,
        category.id!,
        'Dining',
      );
      return (
        entity: entity,
        from: from,
        to: to,
        month: _month(DateTime.now()),
      );
    }

    group('when asked who is calling', () {
      test('then it names the owner and the level', () async {
        final readOnly = await createToken(canPropose: false);
        final response = await send(_request('caller/get'), token: readOnly);

        expect(response.statusCode, 200);
        expect(response.headers['content-type'], 'application/json');
        expect(response.headers['cache-control'], 'no-store');
        final caller = _result(response);
        expect(caller['userId'], userId.toString());
        expect(caller['level'], 'read');
        expect(caller['scopes'], ['openbudget.read']);
        expect(caller['auth'], 'token');
        expect(caller['clientName'], 'Reader');
        expect(caller['grantId'], isA<String>());
        expect(caller, isNot(contains('token')));
      });

      test('then a full-control token carries every scope', () async {
        final created = await AgentAccessTokenService().create(
          rawSession,
          userId: userId,
          name: 'Full control',
          canPropose: true,
          canWrite: true,
        );
        final response = await send(
          _request('caller/get'),
          token: created.token,
        );
        final caller = _result(response);
        expect(caller['level'], 'write');
        expect(
          caller['scopes'],
          containsAll([
            'openbudget.read',
            'openbudget.propose',
            'openbudget.write',
          ]),
        );
      });
    });

    group('when listing tools for the catalog', () {
      test('then read-only connections see only the read tools', () async {
        final tools = AgentMcpGateway().toolsFor(AgentAccessLevel.read);
        final names = [
          for (final tool in tools) tool['name']! as String,
        ];
        expect(names, hasLength(37));
        expect(
          names,
          containsAll(['list_purchase_decisions', 'compare_purchase']),
        );
        expect(names, isNot(contains('save_purchase_decision')));
        expect(names.toSet(), hasLength(names.length));
        expect(names, containsAll(['show_view', 'forecast_what_if']));
        expect(names, contains('list_accounts'));
        expect(names, isNot(contains('create_transaction')));
        expect(names, isNot(contains('compose_budget_view')));
        expect(names, isNot(contains('ask_budget_question')));
        expect(names, isNot(contains('get_agent_ui_reference')));
        expect(names, contains('list_entities'));
        expect(names, contains('list_envelopes'));
        expect(names, contains('search_transactions'));
        expect(names, contains('get_tax_report'));
        expect(names, contains('list_tax_categories'));
        expect(names, contains('search_knowledge'));
        expect(names, contains('get_net_worth'));
        expect(names, contains('get_spending_summary'));
        expect(names, contains('get_tax_calendar'));
        expect(names, contains('get_tax_summary'));
        expect(names, contains('list_notices'));
        expect(names, contains('review_fines_and_fees'));
        expect(names, isNot(contains('propose_move_money')));
        expect(names, isNot(contains('propose_transaction_tax_category')));
        expect(names, isNot(contains('propose_envelope_tax_category')));
        expect(names, contains('plan_home_purchase'));
        expect(names, contains('plan_car_purchase'));
        expect(names, isNot(contains('propose_remember_preference')));
        expect(names, contains('plan_goal'));
        expect(names, contains('get_income_ideas'));
        expect(names, isNot(contains('propose_set_goal')));

        final first = tools.first;
        expect(first.keys, containsAll(['name', 'description', 'inputSchema']));
        expect(first.containsKey('function'), isFalse);
        expect(first['inputSchema'], isA<Map<String, Object?>>());
      });

      test('then suggest connections see the propose tools too', () async {
        final tools = AgentMcpGateway().toolsFor(AgentAccessLevel.propose);
        final names = [
          for (final tool in tools) tool['name']! as String,
        ];
        expect(names, hasLength(45));
        expect(names, contains('save_purchase_decision'));
        expect(names.toSet(), hasLength(names.length));
        expect(names, contains('dismiss_proposal'));
        expect(names, contains('propose_remember_preference'));
        expect(names, contains('propose_set_goal'));
        expect(names, isNot(contains('create_transaction')));
        expect(names, isNot(contains('compose_budget_view')));
        expect(names, isNot(contains('ask_budget_question')));
        expect(names, isNot(contains('get_agent_ui_reference')));
        expect(names, contains('propose_move_money'));
        expect(names, contains('propose_transaction_tax_category'));
        expect(names, contains('propose_envelope_tax_category'));
      });
    });

    group('when calling a read tool', () {
      test("then it returns only the token owner's data", () async {
        final mine = await createEntity('Mine');
        final other = _newUser(sessionBuilder);
        await _ensureAuthUser(sessionBuilder, other.userId);
        await endpoints.entity.create(
          other.session,
          'Theirs',
          EntityKind.individual,
          'GB',
          'GBP',
          'Europe/London',
        );

        final response = await send(
          _request(
            'tools/call',
            params: {'name': 'list_entities', 'arguments': <String, Object?>{}},
          ),
        );

        expect(response.statusCode, 200);
        final result = _result(response);
        expect(result['isError'], isFalse);
        final content = result['content']! as List<Object?>;
        final text =
            (content.single! as Map<String, Object?>)['text']! as String;
        final entities =
            (jsonDecode(text) as Map<String, Object?>)['entities']!
                as List<Object?>;
        expect(entities, hasLength(1));
        expect((entities.single! as Map<String, Object?>)['name'], mine.name);
      });

      test('then a tool error is flagged in the MCP result', () async {
        final response = await send(
          _request(
            'tools/call',
            params: {
              'name': 'list_envelopes',
              'arguments': {'entityId': 'not-a-uuid'},
            },
          ),
        );

        final result = _result(response);
        expect(result['isError'], isTrue);
        final content = result['content']! as List<Object?>;
        final text =
            (content.single! as Map<String, Object?>)['text']! as String;
        expect(
          jsonDecode(text),
          containsPair('error', contains('must be a UUID')),
        );
      });

      test(
        'then search_knowledge returns cards with citeAs and guidance',
        () async {
          final entity = await createEntity('Household');

          final response = await send(
            _request(
              'tools/call',
              params: {
                'name': 'search_knowledge',
                'arguments': {
                  'entityId': entity.id.toString(),
                  'query': 'emergency fund',
                },
              },
            ),
          );

          expect(response.statusCode, 200);
          final result = _result(response);
          expect(result['isError'], isFalse);
          final content = result['content']! as List<Object?>;
          final text =
              (content.single! as Map<String, Object?>)['text']! as String;
          final decoded = jsonDecode(text) as Map<String, Object?>;
          final cards = decoded['cards']! as List<Object?>;
          expect(cards, isNotEmpty);
          final card = cards.first! as Map<String, Object?>;
          expect(card, contains('citeAs'));
          expect(decoded, contains('guidance'));
          final guidance = decoded['guidance']! as Map<String, Object?>;
          expect(guidance, contains('jurisdictionState'));
        },
      );
    });

    group('when calling a propose tool', () {
      test('then it creates a pending proposal the user can see', () async {
        final setup = await createMoveSetup();

        final response = await send(
          _request(
            'tools/call',
            params: {
              'name': 'propose_move_money',
              'arguments': {
                'entityId': setup.entity.id.toString(),
                'fromEnvelopeId': setup.from.id.toString(),
                'toEnvelopeId': setup.to.id.toString(),
                'amountMinor': 2500,
                'month': setup.month,
                'reason': 'Dining is short this month.',
              },
            },
          ),
        );

        final result = _result(response);
        expect(result['isError'], isFalse);
        final content = result['content']! as List<Object?>;
        final text =
            (content.single! as Map<String, Object?>)['text']! as String;
        final created = jsonDecode(text) as Map<String, Object?>;
        expect(created['status'], 'pending');
        expect(created['proposalId'], isNotNull);

        final proposals = await endpoints.agent.listProposals(
          authedSession,
          setup.entity.id!,
          pendingOnly: true,
        );
        expect(proposals, hasLength(1));
        expect(proposals.single.id.toString(), created['proposalId']);
        expect(proposals.single.kind, AgentProposalKind.moveMoney);
        expect(proposals.single.status, AgentProposalStatus.pending);
      });

      test('then a read-only token gets an error and no proposal', () async {
        final setup = await createMoveSetup();
        final readOnly = await createToken(canPropose: false);

        final response = await send(
          _request(
            'tools/call',
            params: {
              'name': 'propose_move_money',
              'arguments': {
                'entityId': setup.entity.id.toString(),
                'fromEnvelopeId': setup.from.id.toString(),
                'toEnvelopeId': setup.to.id.toString(),
                'amountMinor': 2500,
                'month': setup.month,
                'reason': 'Dining is short this month.',
              },
            },
          ),
          token: readOnly,
        );

        expect(response.statusCode, 200);
        final result = _result(response);
        expect(result['isError'], isTrue);
        final content = result['content']! as List<Object?>;
        final text =
            (content.single! as Map<String, Object?>)['text']! as String;
        expect(text, contains('permission to suggest changes'));
        expect(
          await endpoints.agent.listProposals(
            authedSession,
            setup.entity.id!,
            pendingOnly: true,
          ),
          isEmpty,
        );
      });
    });

    group('when the request is invalid', () {
      test('then a broken body is a parse error', () async {
        final response = await send('{"jsonrpc":');

        expect(response.statusCode, 400);
        expect(_error(response)['code'], -32700);
      });

      test('then a batch array is rejected', () async {
        final response = await send('[]');

        expect(response.statusCode, 400);
        expect(_error(response)['code'], -32600);
      });

      test('then a non-object body is rejected', () async {
        final response = await send('42');

        expect(response.statusCode, 400);
        expect(_error(response)['code'], -32600);
      });

      test('then a missing method is rejected', () async {
        final response = await send(jsonEncode({'jsonrpc': '2.0', 'id': 7}));

        expect(_error(response)['code'], -32600);
        expect(_body(response)['id'], 7);
      });

      test('then an unknown method is method not found', () async {
        final response = await send(_request('tools/dance'));

        expect(response.statusCode, 200);
        expect(_error(response)['code'], -32601);
      });

      test('then missing tool parameters are invalid params', () async {
        final response = await send(
          _request('tools/call', params: {'arguments': <String, Object?>{}}),
        );

        expect(_error(response)['code'], -32602);
      });

      test('then non-object arguments are invalid params', () async {
        final response = await send(
          _request(
            'tools/call',
            params: {'name': 'list_entities', 'arguments': 'nope'},
          ),
        );

        expect(_error(response)['code'], -32602);
      });

      test('then unscoped view tools cannot be dispatched', () async {
        for (final name in [
          'compose_budget_view',
          'ask_budget_question',
          'get_agent_ui_reference',
        ]) {
          for (final canPropose in [false, true]) {
            final token = await createToken(canPropose: canPropose);
            final response = await send(
              _request(
                'tools/call',
                params: {'name': name, 'arguments': <String, Object?>{}},
              ),
              token: token,
            );
            expect(_error(response)['code'], -32602);
          }
        }
      });

      test('then an unknown tool is invalid params', () async {
        final response = await send(
          _request(
            'tools/call',
            params: {'name': 'not_a_tool', 'arguments': <String, Object?>{}},
          ),
        );

        expect(_error(response)['code'], -32602);
      });
    });

    group('when authenticating', () {
      test('then a missing header is 401 with a challenge', () async {
        final response = await AgentMcpGateway().handle(
          rawSession,
          httpMethod: 'POST',
          rawBody: _request('caller/get'),
        );

        expect(response.statusCode, 401);
        expect(response.headers['www-authenticate'], startsWith('Bearer '));
        expect(_error(response)['code'], isA<int>());
      });

      test('then an unknown or revoked token is 401', () async {
        final unknown = await send(
          _request('caller/get'),
          token: AgentAccessTokenService.generateToken(),
        );
        expect(unknown.statusCode, 401);
        expect(unknown.headers['www-authenticate'], contains('invalid_token'));
        expect(unknown.body, isNot(contains(secret)));

        final created = await AgentAccessTokenService().create(
          rawSession,
          userId: userId,
          name: 'Revoked',
          canPropose: true,
        );
        await AgentAccessTokenService().revoke(
          rawSession,
          userId: userId,
          id: created.view.id,
        );

        final revoked = await send(
          _request('caller/get'),
          token: created.token,
        );
        expect(revoked.statusCode, 401);
        expect(revoked.headers['www-authenticate'], contains('invalid_token'));
        expect(revoked.body, isNot(contains(created.token)));
      });
    });

    group('when the request comes from a browser', () {
      test('then any origin is 403', () async {
        final response = await send(
          _request('caller/get'),
          origin: 'https://app.openbudget.app',
        );

        expect(response.statusCode, 403);
      });

      test('then a request without an origin is allowed', () async {
        final response = await send(_request('caller/get'));

        expect(response.statusCode, 200);
      });
    });

    group('when the request method is wrong', () {
      test('then GET and DELETE are 405', () async {
        for (final method in ['GET', 'DELETE']) {
          final response = await send(_request('caller/get'), method: method);

          expect(response.statusCode, 405, reason: method);
          expect(response.headers['allow'], 'POST');
        }
      });
    });

    group('when a token is rate limited', () {
      test('then the fourth request in the window is 429', () async {
        final limiter = AgentMcpRateLimiter(limit: 3);
        final limited = AgentMcpGateway(rateLimiter: limiter);

        for (var index = 0; index < 3; index++) {
          final response = await send(_request('caller/get'), handler: limited);
          expect(response.statusCode, 200);
        }
        final response = await send(_request('caller/get'), handler: limited);

        expect(response.statusCode, 429);
        expect(response.headers['retry-after'], '60');
        expect(AgentMcpRateLimiter().limit, 120);
      });
    });

    group('when a token is used', () {
      test('then lastUsedAt is written at most once a minute', () async {
        var now = DateTime.utc(2026, 1, 1, 12);
        final service = AgentAccessTokenService(clock: () => now);
        final created = await service.create(
          rawSession,
          userId: userId,
          name: 'Clock',
          canPropose: false,
        );
        final clockHandler = AgentMcpGateway(tokens: service);

        await send(
          _request('caller/get'),
          handler: clockHandler,
          token: created.token,
        );
        var row = await AgentAccessToken.db.findById(
          rawSession,
          created.view.id,
        );
        expect(row!.lastUsedAt!.toUtc(), now);

        now = now.add(const Duration(seconds: 30));
        await send(
          _request('caller/get'),
          handler: clockHandler,
          token: created.token,
        );
        row = await AgentAccessToken.db.findById(rawSession, created.view.id);
        // The resolution keeps the minute-old value.
        expect(row!.lastUsedAt!.toUtc(), DateTime.utc(2026, 1, 1, 12));

        now = now.add(const Duration(minutes: 2));
        await send(
          _request('caller/get'),
          handler: clockHandler,
          token: created.token,
        );
        row = await AgentAccessToken.db.findById(rawSession, created.view.id);
        expect(row!.lastUsedAt!.toUtc(), now);
      });
    });

    Future<String> createWriteToken() async {
      final created = await AgentAccessTokenService().create(
        rawSession,
        userId: userId,
        name: 'Full control',
        canPropose: true,
        canWrite: true,
      );
      return created.token;
    }

    Future<Map<String, Object?>> callTool(
      String token,
      String name,
      Map<String, Object?> arguments,
    ) async {
      final response = await send(
        _request(
          'tools/call',
          params: {'name': name, 'arguments': arguments},
        ),
        token: token,
      );
      final result = _result(response);
      final content = result['content']! as List<Object?>;
      final text = (content.single! as Map<String, Object?>)['text']! as String;
      expect(result['isError'], isFalse, reason: text);
      return jsonDecode(text) as Map<String, Object?>;
    }

    group('when the method is not part of the gateway', () {
      test('then listing and protocol methods are not found', () async {
        for (final method in [
          'initialize',
          'server/discover',
          'tools/list',
          'prompts/list',
          'resources/list',
          'ping',
        ]) {
          final response = await send(_request(method));
          expect(_error(response)['code'], -32601, reason: method);
        }
      });

      test('then a notification is invalid', () async {
        final response = await send(
          jsonEncode({'jsonrpc': '2.0', 'method': 'notifications/initialized'}),
        );
        expect(response.statusCode, 400);
        expect(_error(response)['code'], -32600);
      });
    });

    group('when reading the Money guide', () {
      test('then the prompts are listed', () async {
        final names = [
          for (final prompt in AgentMcpGuide.prompts()) prompt['name'],
        ];
        expect(
          names,
          containsAll([
            'money_guide',
            'monthly_check_in',
            'record_spending',
            'debt_overview',
          ]),
        );
      });

      test('then money_guide carries the rules and the brief', () async {
        final entity = await createEntity('Household');
        final response = await send(
          _request(
            'prompts/get',
            params: {
              'name': 'money_guide',
              'arguments': {'entityId': entity.id.toString()},
            },
          ),
        );
        final messages = _result(response)['messages']! as List<Object?>;
        final content =
            (messages.single! as Map<String, Object?>)['content']!
                as Map<String, Object?>;
        final text = content['text']! as String;
        expect(text, contains('You are the Money guide'));
        expect(text, contains('never-suggest list'));
        expect(text, contains('propose_move_money'));
        expect(text, contains('Entity: individual in GB'));
        expect(text, isNot(contains('compose_budget_view')));
      });

      test("then another person's budget is not briefed", () async {
        final other = _newUser(sessionBuilder);
        await _ensureAuthUser(sessionBuilder, other.userId);
        final theirs = await endpoints.entity.create(
          other.session,
          'Theirs',
          EntityKind.individual,
          'GB',
          'GBP',
          'Europe/London',
        );
        final response = await send(
          _request(
            'resources/read',
            params: {'uri': 'openbudget://budgets/${theirs.id}/brief'},
          ),
        );
        expect(_error(response)['code'], -32002);
      });

      test('then knowledge cards are resources with sources', () async {
        final card = AgentMcpGuide.resources().firstWhere(
          (r) => (r['uri']! as String).startsWith('openbudget://knowledge/'),
        );
        final read = await send(
          _request('resources/read', params: {'uri': card['uri']}),
        );
        final contents = _result(read)['contents']! as List<Object?>;
        final text =
            (contents.single! as Map<String, Object?>)['text']! as String;
        expect(text, contains('Cite as [^'));
        expect(text, contains('Sources:'));
      });

      test('then the rules match the connection level', () async {
        final write = await createWriteToken();
        final read = await send(
          _request(
            'resources/read',
            params: {'uri': 'openbudget://guide/rules'},
          ),
          token: write,
        );
        final contents = _result(read)['contents']! as List<Object?>;
        final text =
            (contents.single! as Map<String, Object?>)['text']! as String;
        expect(text, contains('full control'));
        expect(text, contains('Debts'));
      });
    });

    group('when a full-control connection changes data', () {
      test('then it can build and use a budget end to end', () async {
        final token = await createWriteToken();
        final entity = await createEntity('Household');
        final entityId = entity.id.toString();

        final account = await callTool(token, 'create_account', {
          'entityId': entityId,
          'name': 'Current account',
          'kind': 'checking',
          'currencyCode': 'gbp',
          'openingBalanceMinor': 100000,
          'onBudget': true,
        });
        final accountId =
            (account['created']! as Map<String, Object?>)['id']! as String;

        final category = await callTool(token, 'create_category', {
          'entityId': entityId,
          'name': 'Everyday',
        });
        final categoryId =
            (category['created']! as Map<String, Object?>)['id']! as String;
        final envelope = await callTool(token, 'create_envelope', {
          'categoryId': categoryId,
          'name': 'Groceries',
        });
        final envelopeId =
            (envelope['created']! as Map<String, Object?>)['id']! as String;

        final month = _month(DateTime.now());
        final assigned = await callTool(token, 'assign_money', {
          'entityId': entityId,
          'month': month,
          'allocations': [
            {'envelopeId': envelopeId, 'assignedMinor': 30000},
          ],
        });
        final rows = assigned['envelopes']! as List<Object?>;
        expect((rows.single! as Map<String, Object?>)['assignedMinor'], 30000);

        final today = DateTime.now().toIso8601String().substring(0, 10);
        final created = await callTool(token, 'create_transaction', {
          'accountId': accountId,
          'date': today,
          'amountMinor': -4520,
          'payeeName': 'Corner shop',
          'envelopeId': envelopeId,
        });
        final transaction =
            (created['created']! as Map<String, Object?>)['transaction']!
                as Map<String, Object?>;
        final transactionId = transaction['id']! as String;
        expect(transaction['amountMinor'], -4520);

        final updated = await callTool(token, 'update_transaction', {
          'transactionId': transactionId,
          'amountMinor': -4000,
          'memo': 'Milk and bread',
        });
        final after =
            (updated['updated']! as Map<String, Object?>)['transaction']!
                as Map<String, Object?>;
        expect(after['amountMinor'], -4000);
        expect(after['memo'], 'Milk and bread');

        final accounts = await callTool(token, 'list_accounts', {
          'entityId': entityId,
        });
        final listed =
            (accounts['accounts']! as List<Object?>).single!
                as Map<String, Object?>;
        expect(listed['balanceMinor'], 96000);

        await callTool(token, 'delete_transaction', {
          'transactionId': transactionId,
        });
        final read = await send(
          _request(
            'tools/call',
            params: {
              'name': 'get_transaction',
              'arguments': {'transactionId': transactionId},
            },
          ),
          token: token,
        );
        expect(_result(read)['isError'], isTrue);
      });

      test('then a bad argument comes back as a tool error', () async {
        final token = await createWriteToken();
        final response = await send(
          _request(
            'tools/call',
            params: {
              'name': 'create_transaction',
              'arguments': {'accountId': 'nope', 'date': 'today'},
            },
          ),
          token: token,
        );
        final result = _result(response);
        expect(result['isError'], isTrue);
      });

      test('then the catalog marks the tools that return views', () async {
        final catalog = AgentMcpGateway().catalogTools();
        final views = [
          for (final tool in catalog)
            if (tool['view'] == true) tool['name'],
        ];
        expect(
          views,
          unorderedEquals([
            'show_view',
            'forecast_what_if',
            'imagine_future',
            'forecast_project',
            'compare_purchase',
          ]),
        );
        final show = catalog.firstWhere((t) => t['name'] == 'show_view');
        expect(show['level'], 'read');
      });

      test('then write tools are annotated for confirmation', () async {
        final tools = AgentMcpGateway().toolsFor(AgentAccessLevel.write);
        final delete = tools.firstWhere(
          (t) => t['name'] == 'delete_transaction',
        );
        final annotations = delete['annotations']! as Map<String, Object?>;
        expect(annotations['readOnlyHint'], isFalse);
        expect(annotations['destructiveHint'], isTrue);
        final list = tools.firstWhere((t) => t['name'] == 'list_accounts');
        expect(
          (list['annotations']! as Map<String, Object?>)['readOnlyHint'],
          isTrue,
        );
        for (final tool in tools) {
          expect(tool['title'], isA<String>(), reason: '${tool['name']}');
        }
      });
    });

    group('when an AI app shows the person a view', () {
      test('purchase decisions stay private across tools, sessions and linked scenario revisions', () async {
        final entity = await createEntity('Studio');
        final scope = {'entityId': entity.id.toString()};
        final read = await createToken(canPropose: false);
        final before = await Transaction.db.count(rawSession);
        final balances = await callTool(read, 'list_accounts', scope);
        final project = await callTool(secret, 'save_project', {
          ...scope,
          'plan': {
            'title': 'Studio setup',
            'start': '2027-04-01',
            'currency': 'GBP',
            'openingMinor': 45000,
            'bufferMinor': 5000,
            'scenario': 'Equipment',
            'flows': [
              {
                'label': 'Income',
                'phase': 'Work',
                'date': '2027-04-28',
                'kind': 'income',
                'optional': false,
                'months': 1,
                'amountMinor': 60000,
              },
            ],
          },
        });
        final projectKey = {'projectId': project['projectId']};
        ProjectJson payment(
          String kind,
          String date,
          int amount, {
          int? interest = 0,
        }) => {
          'kind': kind,
          'date': date,
          'due': date,
          'principalMinor': amount,
          'interestMinor': ?interest,
          'feeMinor': 0,
        };
        const day = '2027-04-02';
        const later = '2027-05-02';
        final offer = {
          'productId': 'desk',
          'product': 'Desk',
          'variantId': 'oak',
          'model': 'Studio',
          'size': '120 cm',
          'colour': 'Oak',
          'spec': 'Adjustable',
          'offerId': 'spring',
          'seller': 'Example',
          'capturedAt': '2027-03-01T09:00:00Z',
          'url': 'https://example.org/desk?finish=oak',
          'currency': 'GBP',
          'priceMinor': 49000,
          'shippingMinor': 1000,
          'plans': [
            {
              'planId': 'cash',
              'kind': 'upfront',
              'purchaseDate': day,
              'payments': [payment('payoff', day, 50000)],
            },
            {
              'planId': 'split',
              'kind': 'instalments',
              'purchaseDate': day,
              'payments': [
                payment('deposit', day, 10000),
                payment('instalment', later, 40000, interest: 1200),
              ],
            },
            {
              'planId': 'promo',
              'kind': 'card',
              'terms': 'Check {seller} terms',
              'purchaseDate': day,
              'payments': [payment('payoff', later, 50000, interest: null)],
            },
          ],
        };
        final decision = {
          'title': 'Desk',
          ...projectKey,
          'phase': 'Furnish',
          'currency': 'GBP',
          'offers': [offer],
        };
        final args = {...scope, 'decision': decision};
        Future<void> denied(String token, String name, ProjectJson args) async {
          final response = await send(
            _request('tools/call', params: {'name': name, 'arguments': args}),
            token: token,
          );
          expect(_result(response)['isError'], isTrue);
        }

        await denied(read, 'save_purchase_decision', args);
        await denied(secret, 'save_purchase_decision', {
          ...args,
          'planId': 'cash',
        });
        await denied(read, 'compare_purchase', {
          ...scope,
          'decision': {
            ...decision,
            'offers': [
              {...offer, 'currency': 'EUR'},
            ],
          },
        });
        expect(
          (await callTool(read, 'list_purchase_decisions', scope))['decisions'],
          isEmpty,
        );
        final saved = await callTool(secret, 'save_purchase_decision', args);
        final key = {'decisionId': saved['decisionId']};
        final otherBudget = await createEntity('Other studio');
        await denied(read, 'compare_purchase', {
          'entityId': otherBudget.id.toString(),
          ...key,
        });
        final reopened = await callTool(read, 'compare_purchase', {
          ...scope,
          ...key,
        });
        expect(reopened['decision'], decision);
        final viewId = UuidValue.fromString(reopened['viewId']! as String);
        final next = createAuthenticatedSession(
          sessionBuilder,
          userIdentifier: userId.toString(),
        );
        final view = await endpoints.agentView.get(next, viewId);
        expect(view.source, contains('<Choice'));
        expect(view.source, isNot(contains('Check {seller}')));
        expect(view.dataJson, contains('Check {seller}'));
        Future<ProjectJson> app(
          TestSessionBuilder who,
          String op,
          ProjectJson request,
        ) async => jsonDecode(
          await endpoints.project.forecast(
            who,
            entity.id!,
            op,
            jsonEncode(request),
          ),
        ) as ProjectJson;
        final outsider = _newUser(sessionBuilder);
        await _ensureAuthUser(sessionBuilder, outsider.userId);
        await expectLater(
          app(outsider.session, 'purchase.open', key),
          throwsA(isA<NotFoundException>()),
        );
        await EntityMember.db.insertRow(
          rawSession,
          EntityMember(
            entityId: entity.id!,
            userId: outsider.userId,
            role: EntityRole.editor,
          ),
        );
        expect(
          (await app(outsider.session, 'purchase.list', {}))['decisions'],
          isEmpty,
        );
        await expectLater(
          app(outsider.session, 'purchase.open', key),
          throwsA(isA<NotFoundException>()),
        );
        await expectLater(
          app(outsider.session, 'purchase.save', {'decision': decision}),
          throwsA(isA<NotFoundException>()),
        );
        await expectLater(
          endpoints.agentView.get(outsider.session, viewId),
          throwsA(isA<NotFoundException>()),
        );
        await endpoints.agentView.delete(next, viewId);
        expect(
          (await app(next, 'purchase.open', key))['report'],
          reopened['report'],
        );
        final update = {...args, ...key, 'revision': 1};
        expect(
          (await callTool(
            secret,
            'save_purchase_decision',
            update,
          ))['revision'],
          2,
        );
        await denied(secret, 'save_purchase_decision', update);
        await denied(secret, 'save_purchase_decision', {
          ...args,
          'decision': {
            ...decision,
            'offers': [
              {...offer, 'seller': 'Changed'},
            ],
          },
        });
        Future<ProjectJson> select(String? choice, int rev, int projectRev) =>
            app(next, 'purchase.select', {
              ...key,
              'revision': rev,
              'projectRevision': projectRev,
              'planId': choice,
            });
        Future<ProjectJson> open() => app(next, 'open', projectKey);
        expect((await open())['purchases'], isEmpty);
        expect((await select('promo', 2, 1))['error'], isNotNull);
        expect((await select('cash', 2, 1))['revision'], 3);
        expect((await select('cash', 2, 1))['error'], isNotNull);
        expect((await select('split', 3, 1))['error'], isNotNull);
        await denied(secret, 'save_purchase_decision', {
          ...update,
          'revision': 3,
        });
        final split = await select('split', 3, 2);
        expect(split['selectedPlan'], 'split');
        final selected = await open();
        expect(selected['purchases'], hasLength(1));
        final report = selected['report']! as ProjectJson;
        expect((report['staged']! as ProjectJson)['endMinor'], 53800);
        expect((report['staged']! as ProjectJson)['lowMinor'], 35000);
        expect((report['baseline']! as ProjectJson)['endMinor'], 105000);
        expect(
          (await app(next, 'purchase.open', key))['report'],
          reopened['report'],
        );
        final edits = {...projectKey, 'revision': 3, 'plan': selected['plan']};
        expect((await app(next, 'simulate', edits))['report'], report);
        expect((await app(next, 'save', edits))['report'], report);
        // Opening on or after the deposit reserves it until the owner
        // explicitly confirms it is already reflected in this snapshot.
        final id = saved['decisionId']! as String;
        ProjectJson advance(String start, int revision) => {
          ...projectKey,
          'revision': revision,
          'plan': {
            ...selected['plan']! as ProjectJson,
            'start': start,
            'openingMinor': 35000,
          },
        };
        final dayOf = advance(day, 4);
        final review = await app(next, 'simulate', dayOf);
        expect((review['report']! as ProjectJson)['openingReview'], isNotNull);
        final confirm = {
          'includedPayments': {
            id: {'0': true},
          },
        };
        await denied(secret, 'save_project', {...scope, ...dayOf, ...confirm});
        final future = await app(next, 'save', {
          ...dayOf,
          'includedPayments': {
            id: {'1': true},
          },
        });
        expect(future['error'], isNotNull);
        final preview = await app(next, 'simulate', {...dayOf, ...confirm});
        expect((await open())['revision'], 4);
        final paid = await app(next, 'save', {...dayOf, ...confirm});
        expect(paid['report'], preview['report']);
        expect(
          (await app(next, 'save', {...dayOf, ...confirm}))['error'],
          isNotNull,
        );
        final nextDay = await callTool(secret, 'save_project', {
          ...scope,
          ...advance('2027-04-03', 5),
        });
        final fromMcp = await callTool(read, 'forecast_project', {
          ...scope,
          ...projectKey,
        });
        expect(fromMcp['report'], nextDay['report']);
        expect((await open())['report'], nextDay['report']);
        final staged =
            (nextDay['report']! as ProjectJson)['staged']! as ProjectJson;
        expect(staged['endMinor'], 53800);
        expect(staged['rows'], hasLength(2));
        final comparison = await callTool(read, 'compare_purchase', {
          ...scope,
          ...key,
        });
        final options =
            (comparison['report']! as ProjectJson)['options']! as List;
        final remaining = options[1]! as ProjectJson;
        expect(remaining['totalMinor'], 51200);
        expect(remaining['outstandingMinor'], 41200);
        expect(remaining['nextDue'], later);
        expect(remaining['endMinor'], staged['endMinor']);
        expect((options.first! as ProjectJson)['outstandingMinor'], 50000);
        expect((await select('cash', 4, 6))['error'], isNotNull);
        final undo = await app(next, 'save', {
          ...advance('2027-04-03', 6),
          'includedPayments': {
            id: {'0': false},
          },
        });
        final unpaid =
            (undo['report']! as ProjectJson)['staged']! as ProjectJson;
        expect(unpaid['endMinor'], 43800);
        expect(
          (unpaid['rows']! as List).first,
          containsPair('date', '2027-04-03'),
        );
        expect((await select(null, 4, 7))['revision'], 5);
        expect((await open())['purchases'], isEmpty);
        expect(await Transaction.db.count(rawSession), before);
        expect(await callTool(secret, 'list_accounts', scope), balances);
      });
      test('private project roundtrips between MCP and another app session without posting', () async {
        final entity = await createEntity('Moving test');
        final scope = {'entityId': entity.id.toString()};
        final token = await createWriteToken();
        await callTool(token, 'create_account', {
          ...scope,
          'name': 'Checking',
          'kind': 'checking',
          'currencyCode': 'GBP',
          'openingBalanceMinor': 230000,
          'onBudget': true,
        });
        final cash = await callTool(secret, 'project_baseline', scope);
        expect(cash['openingMinor'], 230000);
        final before = await Transaction.db.count(rawSession);
        final balances = await callTool(secret, 'list_accounts', scope);
        final plan = {
          'title': 'Move',
          'start': '2027-01-01',
          'currency': 'GBP',
          'openingMinor': cash['openingMinor'],
          'bufferMinor': 0,
          'scenario': 'Old rent',
          'flows': [
            for (final (day, kind, amount, optional) in [
              ('01-08', 'cost', 85000, false),
              ('01-08', 'deposit', 98000, false),
              ('01-12', 'cost', 60000, true),
              ('01-28', 'income', 200000, false),
              ('02-05', 'refund', 50000, false),
            ])
              {
                'date': '2027-$day',
                'kind': kind,
                'amountMinor': amount,
                'optional': optional,
                'months': 1,
                'phase': 'Move',
                'label': kind,
              },
          ],
        };
        final read = await createToken(canPropose: false);
        final denied = await send(
          _request(
            'tools/call',
            params: {
              'name': 'save_project',
              'arguments': {...scope, 'plan': plan},
            },
          ),
          token: read,
        );
        expect(_result(denied)['isError'], isTrue);
        expect(
          (await callTool(read, 'project_baseline', scope))['projects'],
          isEmpty,
        );
        final saved = await callTool(secret, 'save_project', {
          ...scope,
          'plan': plan,
        });
        final key = {'projectId': saved['projectId']};
        final reopened = await callTool(read, 'forecast_project', {
          ...scope,
          ...key,
        });
        final report = reopened['report']! as ProjectJson;
        expect((report['staged']! as ProjectJson)['lowMinor'], -13000);
        expect((report['baseline']! as ProjectJson)['lowMinor'], 47000);
        final next = createAuthenticatedSession(
          sessionBuilder,
          userIdentifier: userId.toString(),
        );
        Future<ProjectJson> app(
          TestSessionBuilder session,
          String operation,
          ProjectJson body,
        ) async => jsonDecode(
          await endpoints.project.forecast(
            session,
            entity.id!,
            operation,
            jsonEncode(body),
          ),
        ) as ProjectJson;
        expect((await app(next, 'open', key))['report'], report);
        final viewId = UuidValue.fromString(reopened['viewId']! as String);
        expect(
          (await endpoints.agentView.get(next, viewId)).source,
          contains('<Choice'),
        );
        final other = _newUser(sessionBuilder);
        await _ensureAuthUser(sessionBuilder, other.userId);
        // Even a member who can edit this same budget cannot open the draft.
        await EntityMember.db.insertRow(
          rawSession,
          EntityMember(
            entityId: entity.id!,
            userId: other.userId,
            role: EntityRole.editor,
          ),
        );
        expect((await app(other.session, 'baseline', {}))['projects'], isEmpty);
        await expectLater(
          app(other.session, 'open', key),
          throwsA(isA<NotFoundException>()),
        );
        await expectLater(
          endpoints.agentView.get(other.session, viewId),
          throwsA(isA<NotFoundException>()),
        );
        final update = {
          ...key,
          'revision': 1,
          'plan': {...plan, 'bufferMinor': 10000},
        };
        expect((await app(other.session, 'save', update))['error'], isNotNull);
        expect((await app(next, 'save', update))['revision'], 2);
        expect((await app(next, 'save', update))['error'], isNotNull);
        await endpoints.agentView.delete(next, viewId);
        expect(
          (await callTool(secret, 'forecast_project', {
            ...scope,
            ...key,
          }))['revision'],
          2,
        );
        expect(await Transaction.db.count(rawSession), before);
        expect(await callTool(secret, 'list_accounts', scope), balances);
      });
      test('then it is saved for its owner only', () async {
        final shown = await callTool(secret, 'show_view', {
          'title': 'Groceries this year',
          'document': '# {title}\n\n<Stat label="Spent" value={spent} />',
          'data': {'spent': 412.5},
        });
        final viewId = UuidValue.fromString(shown['viewId']! as String);
        expect(shown['url'], endsWith('/views/$viewId'));
        final view = shown['view']! as Map<String, Object?>;
        expect(view['document'], contains('<Stat'));
        expect(view['data'], {'spent': 412.5});

        final saved = await endpoints.agentView.get(authedSession, viewId);
        expect(saved.title, 'Groceries this year');
        expect(jsonDecode(saved.dataJson), {'spent': 412.5});
        expect(saved.appName, isNotNull);

        final other = _newUser(sessionBuilder);
        await _ensureAuthUser(sessionBuilder, other.userId);
        await expectLater(
          endpoints.agentView.get(other.session, viewId),
          throwsA(isA<NotFoundException>()),
        );

        await endpoints.agentView.delete(authedSession, viewId);
        await expectLater(
          endpoints.agentView.get(authedSession, viewId),
          throwsA(isA<NotFoundException>()),
        );
      });

      test('then an oversized or empty document is a tool error', () async {
        for (final document in ['', 'x' * (33 * 1024)]) {
          final response = await send(
            _request(
              'tools/call',
              params: {
                'name': 'show_view',
                'arguments': {'title': 'Big', 'document': document},
              },
            ),
          );
          expect(_result(response)['isError'], isTrue);
        }
      });

      test('then a what-if forecast compares paths and draws them', () async {
        final token = await createWriteToken();
        final entity = await createEntity('Household');
        final entityId = entity.id.toString();
        await callTool(token, 'create_account', {
          'entityId': entityId,
          'name': 'Current account',
          'kind': 'checking',
          'currencyCode': 'gbp',
          'openingBalanceMinor': 4800000,
          'onBudget': true,
        });

        final forecast = await callTool(secret, 'forecast_what_if', {
          'entityId': entityId,
          'title': 'What if I got £1m?',
          'months': 24,
          'scenarios': [
            {
              'label': 'Windfall',
              'events': [
                {
                  'label': '£1m payment',
                  'kind': 'oneOff',
                  'amountMinor': 100000000,
                },
              ],
            },
            {
              'label': 'Windfall, half invested',
              'events': [
                {
                  'label': '£1m payment',
                  'kind': 'oneOff',
                  'amountMinor': 100000000,
                },
                {
                  'label': 'Index fund',
                  'kind': 'invest',
                  'amountMinor': 50000000,
                  'annualReturnBps': 500,
                },
              ],
            },
          ],
        });
        expect(forecast['currencyCode'], 'GBP');
        final today = forecast['today']! as Map<String, Object?>;
        expect(today['endCashMinor'], 4800000);
        final scenarios = forecast['scenarios']! as List<Object?>;
        final windfall = scenarios.first! as Map<String, Object?>;
        expect(windfall['netWorthDifferenceMinor'], 100000000);
        final invested = scenarios.last! as Map<String, Object?>;
        expect(
          invested['netWorthDifferenceMinor']! as int,
          greaterThan(100000000),
        );
        expect(forecast['yearly'], hasLength(2));
        expect(forecast['disclaimer'], contains('not regulated'));

        final view = forecast['view']! as Map<String, Object?>;
        expect(view['document'], contains('<Chart type="line"'));
        expect(view['document'], contains('symbol="£"'));
        final data = view['data']! as Map<String, Object?>;
        expect(data['names'], ['Windfall', 'Windfall, half invested']);
        expect(data['labels'], hasLength(25));
        expect((data['todayWorth']! as List<Object?>).first, 48000);

        final saved = await endpoints.agentView.get(
          authedSession,
          UuidValue.fromString(forecast['viewId']! as String),
        );
        expect(saved.entityId, entity.id);
        expect(saved.title, 'What if I got £1m?');
      });

      test('then an imagined future comes back as a view too', () async {
        final token = await createWriteToken();
        final entity = await createEntity('Household');
        final entityId = entity.id.toString();
        await callTool(token, 'create_account', {
          'entityId': entityId,
          'name': 'Current account',
          'kind': 'checking',
          'currencyCode': 'gbp',
          'openingBalanceMinor': 4800000,
          'onBudget': true,
        });

        final future = await callTool(secret, 'imagine_future', {
          'entityId': entityId,
          'title': 'The raise',
          'years': 5,
          'changes': [
            {'kind': 'raise', 'label': 'A 20% raise', 'bps': 2000},
            {
              'kind': 'bigCost',
              'label': 'A deposit',
              'amountMinor': 2000000,
              'months': 36,
              'keepsValue': true,
            },
          ],
        });
        expect(future['title'], 'The raise');
        expect(future['takeHomeImagined'], isNotNull);
        expect(future['url'], endsWith('/views/${future['viewId']}'));
        final view = future['view']! as Map<String, Object?>;
        expect(view['document'], contains('<Chart type="line"'));
        expect(view['document'], contains('symbol="£"'));
        expect(view['document'], isNot(contains('A deposit')));
        final data = view['data']! as Map<String, Object?>;
        expect(data['labels'], hasLength(6));
        expect((data['labels']! as List<Object?>).first, 'Now');
        expect(data['worthLabel'], 'Net worth after 5 years, imagined');
        expect(data['costs'], [
          containsPair('label', 'A deposit'),
        ]);

        final saved = await endpoints.agentView.get(
          authedSession,
          UuidValue.fromString(future['viewId']! as String),
        );
        expect(saved.entityId, entity.id);
        expect(saved.title, 'The raise');

        final catalog = AgentMcpGateway().catalogTools();
        expect(
          catalog.singleWhere((t) => t['name'] == 'imagine_future')['view'],
          isTrue,
        );
      });

      test('then a scenario outside the forecast is a tool error', () async {
        final entity = await createEntity('Household');
        final response = await send(
          _request(
            'tools/call',
            params: {
              'name': 'forecast_what_if',
              'arguments': {
                'entityId': entity.id.toString(),
                'months': 12,
                'scenarios': [
                  {
                    'label': 'Late',
                    'events': [
                      {
                        'label': 'Bonus',
                        'kind': 'oneOff',
                        'amountMinor': 100,
                        'startMonth': 13,
                      },
                    ],
                  },
                ],
              },
            },
          ),
        );
        final result = _result(response);
        expect(result['isError'], isTrue);
        final content = result['content']! as List<Object?>;
        expect(
          (content.single! as Map<String, Object?>)['text'],
          contains('startMonth'),
        );
      });
    });
  });
}
