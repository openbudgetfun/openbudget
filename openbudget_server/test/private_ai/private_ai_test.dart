import 'dart:convert';
import 'dart:typed_data';

import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:openbudget_core/openbudget_core.dart' show EntityKind;
import 'package:openbudget_server/src/agent/agent_service.dart';
import 'package:openbudget_server/src/billing/billing_plan.dart';
import 'package:openbudget_server/src/billing/entitlement_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/private_ai/private_ai_config.dart';
import 'package:openbudget_server/src/private_ai/private_ai_relay.dart';
import 'package:serverpod/serverpod.dart' show Session, UuidValue;
import 'package:test/test.dart';

import '../integration/helpers/auth_helper.dart';
import '../integration/test_tools/serverpod_test_tools.dart';

const _key = 'tinfoil-test-key';
final String _sealedKey = 'ab' * 32;

void main() {
  withServerpod('Given privacy mode', (sessionBuilder, endpoints) {
    late TestSessionBuilder person;
    late UuidValue personId;
    late Entity entity;
    late List<http.Request> sent;

    setUp(() async {
      final user = await createAuthenticatedUser(sessionBuilder);
      person = user.session;
      personId = user.userId;
      entity = await endpoints.entity.create(
        person,
        'Household',
        EntityKind.individual,
        'GB',
        'GBP',
        'Europe/London',
      );
      sessionBuilder.build().passwords[PrivateAiConfig.apiKeyPassword] = _key;
      sent = [];
    });

    tearDown(() {
      sessionBuilder.build().passwords.remove(PrivateAiConfig.apiKeyPassword);
    });

    Future<void> subscribe(String? planId) => EntitlementService.record(
      sessionBuilder.build(),
      userId: personId,
      source: EntitlementSource.stripe,
      externalId: 'sub_${personId.uuid}',
      status: EntitlementStatus.active,
      currentPeriodStart: DateTime.now().toUtc().subtract(
        const Duration(days: 1),
      ),
      currentPeriodEnd: DateTime.now().toUtc().add(const Duration(days: 20)),
      planId: planId,
    );

    PrivateAiRelay relay(
      http.Response Function(http.Request request) answer,
    ) => PrivateAiRelay(
      client: MockClient((request) async {
        sent.add(request);
        return answer(request);
      }),
    );

    PrivateAiRequest chat({
      Map<String, String> headers = const {},
      int bytes = 2000,
    }) => PrivateAiRequest(
      path: '/v1/chat/completions',
      headers: {
        'content-type': 'application/octet-stream',
        'ehbp-encapsulated-key': _sealedKey,
        'x-tinfoil-model': 'deepseek-v4-1-flash',
        'x-tinfoil-enclave-url': 'https://inference.tinfoil.sh',
        'x-tinfoil-max-output-tokens': '100000',
        'cookie': 'session=secret',
        ...headers,
      },
      body: Uint8List(bytes),
    );

    Session signedIn() => person.build();

    Future<List<AgentUsageRecord>> charges() => AgentUsageRecord.db.find(
      sessionBuilder.build(),
      where: (t) => t.userId.equals(personId),
    );

    Future<List<AgentUsageReservation>> holds() =>
        AgentUsageReservation.db.find(
          sessionBuilder.build(),
          where: (t) => t.userId.equals(personId),
        );

    http.Response sealed({String? usage, int status = 200}) => http.Response(
      'sealed-reply',
      status,
      headers: {
        'content-type': 'application/octet-stream',
        'ehbp-response-nonce': 'cd' * 32,
        'x-tinfoil-usage-metrics': ?usage,
      },
    );

    group('when the relay forwards a sealed request', () {
      test(
        'then it adds the key, caps the output and charges the reported cost',
        () async {
          await subscribe(BillingPlan.privateId);
          final reply = await relay(
            (_) => sealed(
              usage:
                  'prompt=500,completion=80,total=580,'
                  'model=deepseek-v4-1-flash,cost_usd=0.00081',
            ),
          ).forward(signedIn(), chat());

          expect(reply.statusCode, 200);
          expect(utf8.decode(reply.body!), 'sealed-reply');
          expect(reply.headers['ehbp-response-nonce'], 'cd' * 32);
          final request = sent.single;
          expect(
            request.url.toString(),
            'https://inference.tinfoil.sh/v1/chat/completions',
          );
          expect(request.headers['authorization'], 'Bearer $_key');
          expect(request.headers['ehbp-encapsulated-key'], _sealedKey);
          expect(request.headers['x-tinfoil-max-output-tokens'], '8192');
          expect(request.headers['x-tinfoil-completion-count'], '1');
          expect(request.headers['x-tinfoil-request-usage-metrics'], 'true');
          expect(request.headers.containsKey('cookie'), isFalse);
          expect(request.bodyBytes, hasLength(2000));

          final charge = (await charges()).single;
          expect(charge.provider, AgentProvider.enclave);
          expect(charge.model, 'deepseek-v4-1-flash');
          expect(charge.costMicroUsd, 810);
          expect(charge.promptTokens, 500);
          expect(
            (await holds()).single.state,
            AgentUsageReservationState.settled,
          );
        },
      );

      test('then a reply without usage costs the whole hold', () async {
        await subscribe(BillingPlan.privateId);
        await relay((_) => sealed()).forward(signedIn(), chat());

        final charge = (await charges()).single;
        expect(
          charge.costMicroUsd,
          PrivateAiRelay.chatHoldMicroUsd(
            PrivateAiConfig.chatModels['deepseek-v4-1-flash']!,
            2000,
          ),
        );
      });

      test('then a failed call without usage releases the hold', () async {
        await subscribe(BillingPlan.privateId);
        final reply = await relay(
          (_) => sealed(status: 500),
        ).forward(signedIn(), chat());

        expect(reply.statusCode, 500);
        expect(await charges(), isEmpty);
        expect(
          (await holds()).single.state,
          AgentUsageReservationState.released,
        );
      });

      test('then an unreachable enclave releases the hold', () async {
        await subscribe(BillingPlan.privateId);
        final reply = await PrivateAiRelay(
          client: MockClient((_) async => throw http.ClientException('down')),
        ).forward(signedIn(), chat());

        expect(reply.statusCode, 502);
        expect(await charges(), isEmpty);
      });
    });

    group('when the relay refuses', () {
      test('then an anonymous caller is asked to sign in', () async {
        final reply = await relay(
          (_) => sealed(),
        ).forward(sessionBuilder.build(), chat());
        expect(reply.statusCode, 401);
        expect(sent, isEmpty);
      });

      test('then the Plus plan is not enough', () async {
        await subscribe(null);
        final reply = await relay((_) => sealed()).forward(signedIn(), chat());
        expect(reply.statusCode, 402);
        expect(sent, isEmpty);
      });

      test('then an unsealed body is never forwarded', () async {
        await subscribe(BillingPlan.privateId);
        final reply = await relay((_) => sealed()).forward(
          signedIn(),
          chat(headers: {'ehbp-encapsulated-key': ''}),
        );
        expect(reply.statusCode, 400);
        expect(utf8.decode(reply.body!), contains('sealed_body_required'));
        expect(sent, isEmpty);
      });

      test('then another host or model is refused', () async {
        await subscribe(BillingPlan.privateId);
        final other = await relay((_) => sealed()).forward(
          signedIn(),
          chat(headers: {'x-tinfoil-enclave-url': 'https://example.com'}),
        );
        final model = await relay((_) => sealed()).forward(
          signedIn(),
          chat(headers: {'x-tinfoil-model': 'some-other-model'}),
        );
        expect(other.statusCode, 400);
        expect(model.statusCode, 400);
        expect(sent, isEmpty);
      });

      test('then a server without the provider key says so', () async {
        await subscribe(BillingPlan.privateId);
        sessionBuilder.build().passwords.remove(PrivateAiConfig.apiKeyPassword);
        final reply = await relay((_) => sealed()).forward(signedIn(), chat());
        expect(reply.statusCode, 503);
      });
    });

    group('when the person switches privacy mode', () {
      test('then it needs the Private plan', () async {
        await subscribe(null);
        await expectLater(
          endpoints.privateAi.setEnabled(person, enabled: true),
          throwsA(isA<ForbiddenException>()),
        );
        final status = await endpoints.privateAi.status(person);
        expect(status.available, isTrue);
        expect(status.entitled, isFalse);
        expect(status.enabled, isFalse);
      });

      test(
        'then the server refuses guide chats and hands the device the guide',
        () async {
          await subscribe(BillingPlan.privateId);
          final status = await endpoints.privateAi.setEnabled(
            person,
            enabled: true,
          );
          expect(status.enabled, isTrue);
          expect(status.relayPath, '/private-ai');

          await expectLater(
            AgentService.chat(
              signedIn(),
              entityId: entity.id!,
              message: 'How am I doing?',
            ).first,
            throwsA(isA<ValidationException>()),
          );
          expect(
            await AgentConversation.db.count(sessionBuilder.build()),
            0,
          );

          final guide = await endpoints.privateAi.guide(person, entity.id!);
          expect(guide.canPropose, isTrue);
          final system = jsonDecode(guide.systemMessagesJson) as List;
          expect(system, hasLength(2));
          final tools = (jsonDecode(guide.toolsJson) as List)
              .map((tool) => ((tool as Map)['function'] as Map)['name'])
              .toList();
          expect(tools, contains('list_envelopes'));
          expect(tools, contains('propose_move_money'));

          final result = await endpoints.privateAi.runTool(
            person,
            entity.id!,
            'list_envelopes',
            '{}',
          );
          expect(jsonDecode(result), isA<Map<String, Object?>>());
          expect(result, isNot(contains('"error"')));

          final bad = await endpoints.privateAi.runTool(
            person,
            entity.id!,
            'list_envelopes',
            'not json',
          );
          expect(bad, contains('"error"'));
        },
      );

      test('then the guide is not handed out while it is off', () async {
        await subscribe(BillingPlan.privateId);
        await expectLater(
          endpoints.privateAi.guide(person, entity.id!),
          throwsA(isA<ValidationException>()),
        );
      });

      test('then turning it off always works', () async {
        await subscribe(BillingPlan.privateId);
        await endpoints.privateAi.setEnabled(person, enabled: true);
        await EntitlementService.record(
          sessionBuilder.build(),
          userId: personId,
          source: EntitlementSource.stripe,
          externalId: 'sub_${personId.uuid}',
          status: EntitlementStatus.active,
          currentPeriodStart: DateTime.now().toUtc(),
          currentPeriodEnd: DateTime.now().toUtc().add(
            const Duration(days: 20),
          ),
        );
        final status = await endpoints.privateAi.setEnabled(
          person,
          enabled: false,
        );
        expect(status.entitled, isFalse);
        expect(status.enabled, isFalse);
      });
    });
  });
}
