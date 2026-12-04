import 'dart:async';
import 'dart:convert';
import 'dart:io' show Socket, WebSocket;

import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:logging/logging.dart' as logging;
import 'package:openbudget_core/openbudget_core.dart' show EntityKind;
import 'package:openbudget_server/src/agent/agent_pricing.dart';
import 'package:openbudget_server/src/agent/agent_service.dart';
import 'package:openbudget_server/src/agent/agent_usage_prune_future_call.dart';
import 'package:openbudget_server/src/agent/agent_usage_service.dart';
import 'package:openbudget_server/src/agent/chat_completions_client.dart';
import 'package:openbudget_server/src/billing/billing_plan.dart';
import 'package:openbudget_server/src/billing/entitlement_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/web/routes/reader_usage_route.dart';
import 'package:serverpod/serverpod.dart';
import 'package:test/test.dart';

import '../helpers/auth_helper.dart';
import '../test_tools/serverpod_test_tools.dart';

const int _allowance = BillingPlan.includedAgentUsageMicroUsd;
const _usage = ChatCompletionUsage(
  promptTokens: 1000,
  cachedTokens: 500,
  completionTokens: 200,
);
const _serviceKey = 'fixture-reader-usage-service-credential';
const _userBearer = 'fixture-reader-usage-user-session-token';
const _keyHeader = 'x-reader-usage-key';

void main() {
  withServerpod('Reader and chat allowance', (sessionBuilder, endpoints) {
    late Session session;
    late TestSessionBuilder authenticated;
    late UuidValue userId;
    late UuidValue attemptId;
    late DateTime now;
    late DateTime periodStart;
    final ceiling = AgentUsageService.readerReservationMicroUsd;

    setUp(() async {
      final user = await createAuthenticatedUser(sessionBuilder);
      authenticated = user.session;
      session = authenticated.build();
      userId = user.userId;
      attemptId = const Uuid().v4obj();
      now = DateTime.now().toUtc();
      periodStart = now.subtract(const Duration(days: 1));
    });

    tearDown(() async => session.close());

    Future<void> subscribe([DateTime? starts]) => _subscribe(
      session,
      userId,
      starts ?? periodStart,
      now.add(const Duration(days: 30)),
    );

    Future<void> leave(int remaining) => AgentUsageRecord.db.insertRow(
      session,
      AgentUsageRecord(
        userId: userId,
        provider: AgentProvider.zen,
        model: AgentPricing.zenModel,
        promptTokens: 0,
        cachedTokens: 0,
        completionTokens: 0,
        costMicroUsd: _allowance - remaining,
        createdAt: now,
      ),
    );

    Future<AgentUsageReservation> reserve({
      UuidValue? id,
      DateTime? at,
      Session? caller,
      UuidValue? owner,
      AgentUsagePurpose purpose = AgentUsagePurpose.reader,
    }) => AgentUsageService.reserve(
      caller ?? session,
      attemptId: id ?? attemptId,
      userId: owner ?? userId,
      purpose: purpose,
      now: at ?? now,
    );

    Future<AgentUsageReservation> settle({
      DateTime? at,
      ChatCompletionUsage usage = _usage,
      Session? caller,
    }) => AgentUsageService.settle(
      caller ?? session,
      attemptId: attemptId,
      userId: userId,
      purpose: AgentUsagePurpose.reader,
      usage: usage,
      now: at ?? now,
    );

    Future<AgentUsageReservation> release() => AgentUsageService.release(
      session,
      attemptId: attemptId,
      userId: userId,
      purpose: AgentUsagePurpose.reader,
      now: now,
    );

    Future<Entity> chatEntity() => endpoints.entity.create(
      authenticated,
      'Reader test',
      EntityKind.individual,
      'GB',
      'GBP',
      'Europe/London',
    );

    void useChatClient(MockClient client) {
      session.passwords['opencodeZenApiKey'] = 'fixture-chat-provider-key';
      AgentService.chatClientOverride = ChatCompletionsClient(
        httpClient: client,
      );
      addTearDown(() {
        AgentService.chatClientOverride = null;
        session.passwords.remove('opencodeZenApiKey');
      });
    }

    test(
      'reserves a server-priced ceiling and replays the same lease',
      () async {
        await subscribe();
        await leave(ceiling);

        final first = await reserve();
        final replay = await reserve(at: now.add(const Duration(seconds: 10)));

        expect(first.reservedMicroUsd, 319661);
        expect(first.state, AgentUsageReservationState.reserved);
        expect(first.periodStart, periodStart);
        expect(first.expiresAt, now.add(const Duration(minutes: 5)));
        expect(replay.id, first.id);
        expect(replay.expiresAt, first.expiresAt);
      },
    );

    test('uses the final positive balance for one reader attempt', () async {
      await subscribe();
      await leave(1);
      expect((await reserve()).reservedMicroUsd, 1);

      await expectLater(
        reserve(id: const Uuid().v4obj()),
        throwsA(isA<AgentAllowanceExhaustedException>()),
      );
    });

    test(
      'two reader transactions racing for the last hold admit exactly one',
      () async {
        await subscribe();
        await leave(ceiling);
        final other = sessionBuilder.build();
        addTearDown(other.close);

        Future<bool> admitted(Future<AgentUsageReservation> reservation) async {
          try {
            await reservation;
            return true;
          } on AgentAllowanceExhaustedException {
            return false;
          }
        }

        final results = await Future.wait([
          admitted(reserve()),
          admitted(reserve(caller: other, id: const Uuid().v4obj())),
        ]);
        expect(results, unorderedEquals([true, false]));
      },
    );

    test('counts both reader and chat holds against one balance', () async {
      await subscribe();
      await leave(ceiling);
      final other = sessionBuilder.build();
      addTearDown(other.close);
      await reserve();
      final chatId = const Uuid().v4obj();
      final chat = await reserve(id: chatId, purpose: AgentUsagePurpose.chat);
      expect(chat.reservedMicroUsd, 67661);
      await expectLater(
        reserve(id: const Uuid().v4obj(), caller: other),
        throwsA(isA<AgentAllowanceExhaustedException>()),
      );
      await AgentUsageService.release(
        session,
        attemptId: chatId,
        userId: userId,
        purpose: AgentUsagePurpose.chat,
      );
      expect((await reserve()).state, AgentUsageReservationState.reserved);
    });

    test(
      'chat can finish a tool turn while reader holds the positive balance',
      () async {
        await subscribe();
        await leave(ceiling);
        await reserve();
        final entity = await endpoints.entity.create(
          authenticated,
          'Tool turn',
          EntityKind.individual,
          'GB',
          'GBP',
          'Europe/London',
        );
        session.passwords['opencodeZenApiKey'] = 'fixture-chat-provider-key';
        addTearDown(() {
          AgentService.chatClientOverride = null;
          session.passwords.remove('opencodeZenApiKey');
        });
        var calls = 0;
        AgentService.chatClientOverride = ChatCompletionsClient(
          httpClient: MockClient((request) async {
            final body = jsonDecode(request.body) as Map<String, Object?>;
            expect(body['max_tokens'], 16384);
            final first = ++calls == 1;
            return http.Response(
              jsonEncode({
                'choices': [
                  {
                    'message': {
                      'content': first ? null : 'Finished.',
                      if (first)
                        'tool_calls': [
                          {
                            'id': 'test',
                            'function': {
                              'name': 'list_entities',
                              'arguments': '{}',
                            },
                          },
                        ],
                    },
                  },
                ],
                'usage': {'prompt_tokens': 1000, 'completion_tokens': 100},
              }),
              200,
            );
          }),
        );
        final events = await AgentService.chat(
          session,
          entityId: entity.id!,
          message: 'Review my accounts.',
        ).toList();
        expect(calls, 2);
        expect(
          events.where((event) => event.kind == AgentEventKind.usage),
          hasLength(2),
        );
        expect(events.last.kind, AgentEventKind.done);
      },
    );

    test(
      'a second chat waits for the first hold and checks the actual balance',
      () async {
        await subscribe();
        await leave(1);
        final other = sessionBuilder.build();
        addTearDown(other.close);
        await reserve(purpose: AgentUsagePurpose.chat);
        final secondId = const Uuid().v4obj();
        var dispatched = false;
        final second = AgentUsageService.reserveChat(
          other,
          attemptId: secondId,
          userId: userId,
        ).then((_) => dispatched = true);
        await Future<void>.delayed(const Duration(milliseconds: 300));
        expect(dispatched, isFalse);
        await AgentUsageService.release(
          session,
          attemptId: attemptId,
          userId: userId,
          purpose: AgentUsagePurpose.chat,
        );
        await second.timeout(const Duration(seconds: 5));
        expect(dispatched, isTrue);
      },
    );

    test('an in-flight Zen chat blocks the reader and bills a malformed reply once', () async {
      await subscribe();
      await leave(ceiling);
      final entity = await endpoints.entity.create(
        authenticated,
        'Reader test',
        EntityKind.individual,
        'GB',
        'GBP',
        'Europe/London',
      );
      session.passwords['opencodeZenApiKey'] = 'fixture-chat-provider-key';
      final dispatched = Completer<http.Request>();
      final reply = Completer<http.Response>();
      AgentService.chatClientOverride = ChatCompletionsClient(
        httpClient: MockClient((request) {
          dispatched.complete(request);
          return reply.future;
        }),
      );
      addTearDown(() {
        AgentService.chatClientOverride = null;
        session.passwords.remove('opencodeZenApiKey');
      });

      final turn = AgentService.chat(
        session,
        entityId: entity.id!,
        message: 'Review the budget.',
      ).drain<void>();
      final failure = expectLater(turn, throwsA(isA<AgentProviderException>()));
      try {
        await dispatched.future.timeout(const Duration(seconds: 5));
        await expectLater(
          reserve(),
          throwsA(isA<AgentAllowanceExhaustedException>()),
        );
      } finally {
        reply.complete(
          http.Response(
            jsonEncode({
              'choices': <Object?>[],
              'usage': {
                'prompt_tokens': _usage.promptTokens,
                'prompt_tokens_details': {'cached_tokens': _usage.cachedTokens},
                'completion_tokens': _usage.completionTokens,
              },
            }),
            200,
          ),
        );
        await failure;
      }

      final charges = await AgentUsageRecord.db.find(
        session,
        where: (t) =>
            t.userId.equals(userId) & t.conversationId.notEquals(null),
      );
      expect(charges, hasLength(1));
      expect(charges.single.costMicroUsd, 393);
      final hold = await AgentUsageReservation.db.findFirstRow(
        session,
        where: (t) => t.userId.equals(userId),
      );
      expect(hold?.state, AgentUsageReservationState.settled);
      expect(hold?.usageRecordId, charges.single.id);
    });

    test(
      'allows separate reader holds while the balance covers both',
      () async {
        await subscribe();
        await leave(ceiling * 2);
        await reserve();
        final second = await reserve(id: const Uuid().v4obj());
        expect(second.state, AgentUsageReservationState.reserved);
        await expectLater(
          reserve(id: const Uuid().v4obj()),
          throwsA(isA<AgentAllowanceExhaustedException>()),
        );
      },
    );

    test(
      'lets chat spend the final positive balance and records actual cost',
      () async {
        await subscribe();
        await leave(1);
        final hold = await reserve(purpose: AgentUsagePurpose.chat);
        expect(hold.reservedMicroUsd, 1);
        await AgentUsageService.settle(
          session,
          attemptId: attemptId,
          userId: userId,
          purpose: AgentUsagePurpose.chat,
          usage: _usage,
          now: now,
        );
        final view = await AgentUsageService.view(session, userId, now: now);
        expect(view.usedMicroUsd, _allowance - 1 + 393);
      },
    );

    test(
      'charges token usage once, including concurrent and late replays',
      () async {
        await subscribe();
        await reserve();
        final other = sessionBuilder.build();
        addTearDown(other.close);
        final both = await Future.wait([settle(), settle(caller: other)]);
        final replay = await settle(at: now.add(const Duration(minutes: 6)));
        final rows = await AgentUsageRecord.db.find(
          session,
          where: (t) => t.userId.equals(userId),
        );

        expect(
          both.map((r) => r.state),
          everyElement(AgentUsageReservationState.settled),
        );
        expect(
          both.map((r) => r.usageRecordId),
          everyElement(replay.usageRecordId),
        );
        expect(replay.updatedAt, both.first.updatedAt);
        expect(rows, hasLength(1));
        expect(rows.single.id, replay.usageRecordId);
        expect(rows.single.conversationId, isNull);
        expect(rows.single.provider, AgentProvider.zen);
        expect(rows.single.model, AgentPricing.zenModel);
        expect(rows.single.costMicroUsd, 393);
        expect(rows.single.allowancePeriodStart, periodStart);
        expect((await release()).state, AgentUsageReservationState.settled);
        await expectLater(
          settle(usage: ChatCompletionUsage.empty),
          throwsA(AgentUsageReservationFailure.attemptConflict),
        );
      },
    );

    test('rejects attempts reused across owners or purposes', () async {
      await subscribe();
      await reserve();
      final other = await createAuthenticatedUser(sessionBuilder);

      await expectLater(
        reserve(owner: other.userId),
        throwsA(AgentUsageReservationFailure.attemptConflict),
      );
      await expectLater(
        reserve(purpose: AgentUsagePurpose.chat),
        throwsA(AgentUsageReservationFailure.attemptConflict),
      );
    });

    test('concurrent owners cannot both claim the same attempt UUID', () async {
      await subscribe();
      final other = await createAuthenticatedUser(sessionBuilder);
      final caller = other.session.build();
      addTearDown(caller.close);
      await _subscribe(
        caller,
        other.userId,
        periodStart,
        now.add(const Duration(days: 30)),
      );

      Future<Object> claim(Future<AgentUsageReservation> attempt) async {
        try {
          return await attempt;
        } on AgentUsageReservationFailure catch (error) {
          return error;
        }
      }

      final outcomes = await Future.wait([
        claim(reserve()),
        claim(reserve(owner: other.userId, caller: caller)),
      ]);
      expect(
        outcomes,
        unorderedEquals([
          isA<AgentUsageReservation>(),
          AgentUsageReservationFailure.attemptConflict,
        ]),
      );
      expect(
        await AgentUsageReservation.db.count(
          session,
          where: (t) => t.attemptId.equals(attemptId),
        ),
        1,
      );
    });

    test('concurrent reserve replay, settle and release leave one terminal outcome', () async {
      await subscribe();
      await reserve();
      final settleSession = sessionBuilder.build();
      final releaseSession = sessionBuilder.build();
      addTearDown(settleSession.close);
      addTearDown(releaseSession.close);
      Future<Object> trySettle() async {
        try {
          return await settle(caller: settleSession);
        } on AgentUsageReservationFailure catch (error) {
          return error;
        }
      }

      final results = await Future.wait<Object>([
        trySettle(),
        AgentUsageService.release(
          releaseSession,
          attemptId: attemptId,
          userId: userId,
          purpose: AgentUsagePurpose.reader,
        ),
        reserve(),
      ]);
      final terminal = await reserve();
      expect((results[1] as AgentUsageReservation).state, terminal.state);
      final count = await AgentUsageRecord.db.count(
        session,
        where: (t) => t.userId.equals(userId),
      );
      if (terminal.state == AgentUsageReservationState.settled) {
        expect(
          (results.first as AgentUsageReservation).usageRecordId,
          terminal.usageRecordId,
        );
        expect(count, 1);
      } else {
        expect(terminal.state, AgentUsageReservationState.released);
        expect(results.first, AgentUsageReservationFailure.attemptConflict);
        expect(count, 0);
      }
    });

    test('deleting an account cascades holds and a racing reserve is refused cleanly', () async {
      await subscribe();
      await reserve();
      final deleting = sessionBuilder.build();
      addTearDown(deleting.close);
      final deletionOpen = Completer<void>();
      final commitDeletion = Completer<void>();
      final deletion = deleting.db.transaction((tx) async {
        await deleting.db.unsafeExecute(
          'DELETE FROM serverpod_auth_core_user WHERE id = @id::uuid',
          parameters: QueryParameters.named({'id': userId.uuid}),
          transaction: tx,
        );
        deletionOpen.complete();
        await commitDeletion.future;
      });
      await deletionOpen.future;
      final refusal = expectLater(
        reserve(id: const Uuid().v4obj()),
        throwsA(isA<EntitlementRequiredException>()),
      );
      try {
        final observer = sessionBuilder.build();
        addTearDown(observer.close);
        await Stream<void>.periodic(const Duration(milliseconds: 25))
            .asyncMap(
              (_) => observer.db.unsafeQuery('''
SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock'
'''),
            )
            .firstWhere((rows) => rows.isNotEmpty)
            .timeout(const Duration(seconds: 5));
      } finally {
        commitDeletion.complete();
      }
      await Future.wait([deletion, refusal]);
      expect(
        await AgentUsageReservation.db.count(
          session,
          where: (t) => t.userId.equals(userId),
        ),
        0,
      );
    });

    test(
      'provider failure releases the chat hold without creating a charge',
      () async {
        await subscribe();
        await leave(1);
        final entity = await chatEntity();
        useChatClient(MockClient((_) async => http.Response('', 502)));
        await expectLater(
          AgentService.chat(
            session,
            entityId: entity.id!,
            message: 'Try chat.',
          ).toList(),
          throwsA(
            isA<AgentProviderException>().having(
              (error) => error.message,
              'message',
              contains('502'),
            ),
          ),
        );
        final hold = await AgentUsageReservation.db.findFirstRow(
          session,
          where: (t) => t.userId.equals(userId),
        );
        expect(hold?.state, AgentUsageReservationState.released);
        expect((await reserve()).reservedMicroUsd, 1);
        expect(
          (await AgentUsageService.view(
            session,
            userId,
            now: now,
          )).usedMicroUsd,
          _allowance - 1,
        );
      },
    );

    for (final expired in [false, true]) {
      test(
        'chat rechecks ${expired ? 'entitlement' : 'settled balance'} before the next tool completion',
        () async {
          await subscribe();
          if (!expired) await leave(1);
          final entity = await chatEntity();
          var calls = 0;
          useChatClient(
            MockClient((_) async {
              calls++;
              if (expired) {
                await EntitlementService.record(
                  session,
                  userId: userId,
                  source: EntitlementSource.stripe,
                  externalId: 'reader-usage-$userId',
                  status: EntitlementStatus.expired,
                  currentPeriodStart: periodStart,
                  currentPeriodEnd: now.add(const Duration(days: 30)),
                );
              }
              return _providerToolReply();
            }),
          );
          await expectLater(
            AgentService.chat(
              session,
              entityId: entity.id!,
              message: 'Check chat.',
            ).toList(),
            throwsA(
              expired
                  ? isA<EntitlementRequiredException>()
                  : isA<AgentAllowanceExhaustedException>(),
            ),
          );
          expect(calls, 1);
        },
      );
    }

    test(
      'malformed assistant content still records its managed provider usage',
      () async {
        await subscribe();
        final entity = await chatEntity();
        useChatClient(MockClient((_) async => _providerReply(12)));
        await expectLater(
          AgentService.chat(
            session,
            entityId: entity.id!,
            message: 'Check chat.',
          ).toList(),
          throwsA(isA<AgentProviderException>()),
        );
        expect(
          (await AgentUsageService.view(
            session,
            userId,
            now: now,
          )).usedMicroUsd,
          393,
        );
      },
    );

    test(
      'a numerically impossible provider report does not credit the allowance',
      () async {
        await subscribe();
        final entity = await chatEntity();
        useChatClient(
          MockClient(
            (_) async => http.Response(
              '{"choices":[{"message":{"content":"Done"}}],"usage":{"prompt_tokens":1000,"completion_tokens":8000000000000}}',
              200,
            ),
          ),
        );
        await expectLater(
          AgentService.chat(
            session,
            entityId: entity.id!,
            message: 'Check chat.',
          ).toList(),
          throwsA(isA<AgentProviderException>()),
        );
        expect(
          (await AgentUsageService.view(
            session,
            userId,
            now: now,
          )).usedMicroUsd,
          0,
        );
        final hold = await AgentUsageReservation.db.findFirstRow(
          session,
          where: (t) => t.userId.equals(userId),
        );
        expect(hold?.state, AgentUsageReservationState.released);
      },
    );

    for (final successfulReply in [false, true]) {
      test(
        'missing chat hold during cleanup preserves a typed error after ${successfulReply ? 'success' : 'provider failure'}',
        () async {
          await subscribe();
          final entity = await chatEntity();
          useChatClient(
            MockClient((_) async {
              await AgentUsageReservation.db.deleteWhere(
                session,
                where: (t) => t.userId.equals(userId),
              );
              return successfulReply
                  ? _providerReply('Done.')
                  : http.Response('', 502);
            }),
          );
          await expectLater(
            AgentService.chat(
              session,
              entityId: entity.id!,
              message: 'Try chat.',
            ).toList(),
            throwsA(
              isA<AgentProviderException>().having(
                (error) => error.message,
                'message',
                contains(
                  successfulReply ? 'usage could not be recorded' : '502',
                ),
              ),
            ),
          );
        },
      );
    }

    test('WebSocket cancellation closes the RPC and still settles the in-flight bill', () async {
      await subscribe();
      final entity = await chatEntity();
      final dispatched = Completer<void>();
      final reply = Completer<http.Response>();
      final rpcClosed = Completer<void>();
      useChatClient(
        MockClient((_) {
          dispatched.complete();
          return reply.future;
        }),
      );
      final server = session.server;
      final original = server.authenticationHandler;
      await server.shutdown();
      addTearDown(() async {
        await server.shutdown();
        await server.start(authenticationHandler: original);
      });
      expect(
        await server.start(
          authenticationHandler: (rpc, key) async {
            if (key != _userBearer) return null;
            rpc.addWillCloseListener((_) => rpcClosed.complete());
            return AuthenticationInfo(
              userId.uuid,
              const {},
              authId: 'fixture-stream',
            );
          },
        ),
        isTrue,
      );
      final socket = await WebSocket.connect(
        'ws://127.0.0.1:${server.port}/v1/websocket',
      );
      final drained = socket.drain<void>();
      addTearDown(() async {
        await socket.close();
        await drained;
      });
      final connectionId = const Uuid().v4obj();
      socket.add(
        OpenMethodStreamCommand.buildMessage(
          endpoint: 'agent',
          method: 'chat',
          connectionId: connectionId,
          inputStreams: const [],
          args: {
            'entityId': entity.id!.uuid,
            'conversationId': null,
            'message': 'Check chat.',
          },
          authentication: 'Bearer $_userBearer',
        ),
      );
      try {
        await dispatched.future.timeout(const Duration(seconds: 5));
        socket.add(
          CloseMethodStreamCommand.buildMessage(
            endpoint: 'agent',
            method: 'chat',
            connectionId: connectionId,
            reason: CloseReason.done,
          ),
        );
        await rpcClosed.future.timeout(const Duration(seconds: 5));
      } finally {
        reply.complete(_providerReply('Done.'));
      }
      final terminal =
          await Stream<void>.periodic(const Duration(milliseconds: 25))
              .asyncMap(
                (_) => AgentUsageReservation.db.findFirstRow(
                  session,
                  where: (t) => t.userId.equals(userId),
                ),
              )
              .firstWhere(
                (row) => row?.state == AgentUsageReservationState.settled,
              )
              .timeout(const Duration(seconds: 5));
      expect(terminal?.usageRecordId, isNotNull);
      expect(
        (await AgentUsageService.view(session, userId, now: now)).usedMicroUsd,
        393,
      );
    });

    test('rejects settlement and release of a missing reservation', () async {
      await expectLater(
        settle(),
        throwsA(AgentUsageReservationFailure.reservationMissing),
      );
      await expectLater(
        release(),
        throwsA(AgentUsageReservationFailure.reservationMissing),
      );
    });

    test('releases a hold and refuses to charge it later', () async {
      await subscribe();
      await leave(ceiling);
      await reserve();
      final released = await release();
      expect(released.state, AgentUsageReservationState.released);
      expect((await release()).updatedAt, released.updatedAt);
      expect((await reserve()).state, AgentUsageReservationState.released);
      await expectLater(
        settle(),
        throwsA(AgentUsageReservationFailure.attemptConflict),
      );
      expect(
        (await reserve(id: const Uuid().v4obj())).state,
        AgentUsageReservationState.reserved,
      );
    });

    test(
      'expiry frees the balance and a late overshoot still settles once',
      () async {
        await subscribe();
        await leave(ceiling);
        final first = await reserve();
        final expiry = first.expiresAt;
        expect(
          (await reserve(id: const Uuid().v4obj(), at: expiry)).state,
          AgentUsageReservationState.reserved,
        );
        final stale = await AgentUsageReservation.db.findById(
          session,
          first.id!,
        );
        expect(stale?.state, AgentUsageReservationState.reserved);
        expect(
          (await reserve(at: expiry)).expiresAt,
          expiry,
        );
        const overshoot = ChatCompletionUsage(
          promptTokens: 2000000,
          cachedTokens: 0,
          completionTokens: 131072,
        );
        final late = await settle(at: expiry, usage: overshoot);
        final replay = await settle(at: expiry, usage: overshoot);
        expect(late.state, AgentUsageReservationState.settled);
        expect(replay.usageRecordId, late.usageRecordId);
        final charge = await AgentUsageRecord.db.findById(
          session,
          late.usageRecordId!,
        );
        expect(charge?.costMicroUsd, 757287);
      },
    );

    test(
      'a completion crossing renewal is charged to its original period',
      () async {
        final renewal = now.add(const Duration(minutes: 1));
        await _subscribe(session, userId, periodStart, renewal);
        await leave(ceiling);
        await reserve();
        await subscribe(renewal);
        final next = await reserve(id: const Uuid().v4obj(), at: renewal);
        expect(next.periodStart, renewal);

        final settled = await settle(at: renewal);
        final row = await AgentUsageRecord.db.findById(
          session,
          settled.usageRecordId!,
        );
        expect(row?.allowancePeriodStart, periodStart);
        expect(row?.allowancePeriodEnd, renewal);
        expect(row?.createdAt, renewal);
        final view = await AgentUsageService.view(
          session,
          userId,
          now: renewal,
        );
        expect(view.usedMicroUsd, 0);
      },
    );

    test(
      'overlapping rails preserve spend and holds in both directions',
      () async {
        await subscribe();
        await leave(ceiling + 393);
        await reserve();
        await settle();
        await reserve(id: const Uuid().v4obj());
        final otherStart = periodStart.add(const Duration(hours: 12));
        final otherEnd = now.add(const Duration(days: 31));
        Future<void> updateOtherRail(EntitlementStatus status) async {
          await EntitlementService.record(
            session,
            userId: userId,
            source: EntitlementSource.solana,
            externalId: 'reader-other-rail-$userId',
            status: status,
            currentPeriodStart: otherStart,
            currentPeriodEnd: otherEnd,
          );
        }

        await updateOtherRail(EntitlementStatus.active);
        expect(
          (await AgentUsageService.view(
            session,
            userId,
            now: now,
          )).usedMicroUsd,
          _allowance - ceiling,
        );
        await expectLater(
          reserve(id: const Uuid().v4obj()),
          throwsA(isA<AgentAllowanceExhaustedException>()),
        );

        // Settle a charge under B, then fall back to the earlier window A.
        final bUser = await createAuthenticatedUser(sessionBuilder);
        final bId = bUser.userId;
        await _subscribe(
          session,
          bId,
          periodStart,
          now.add(const Duration(days: 30)),
        );
        await EntitlementService.record(
          session,
          userId: bId,
          source: EntitlementSource.solana,
          externalId: 'reader-other-rail-$bId',
          status: EntitlementStatus.active,
          currentPeriodStart: otherStart,
          currentPeriodEnd: otherEnd,
        );
        final id = const Uuid().v4obj();
        await reserve(owner: bId, id: id);
        await AgentUsageService.settle(
          session,
          attemptId: id,
          userId: bId,
          purpose: AgentUsagePurpose.reader,
          usage: _usage,
        );
        await EntitlementService.record(
          session,
          userId: bId,
          source: EntitlementSource.solana,
          externalId: 'reader-other-rail-$bId',
          status: EntitlementStatus.expired,
          currentPeriodStart: otherStart,
          currentPeriodEnd: otherEnd,
        );
        expect(
          (await AgentUsageService.view(session, bId, now: now)).usedMicroUsd,
          393,
        );
      },
    );

    test(
      'a spoken note holds a minute-priced ceiling and charges its length',
      () async {
        await subscribe();
        const speech = AgentUsagePurpose.speech;
        final hold = await reserve(purpose: speech);
        expect(
          hold.reservedMicroUsd,
          AgentUsageService.speechReservationMicroUsd,
        );
        expect(AgentUsageService.speechReservationMicroUsd, 45000);

        Future<AgentUsageReservation> heard(int seconds) =>
            AgentUsageService.settle(
              session,
              attemptId: attemptId,
              userId: userId,
              purpose: speech,
              audioSeconds: seconds,
              now: now,
            );

        final settled = await heard(8);
        expect(settled.state, AgentUsageReservationState.settled);
        final record = await AgentUsageRecord.db.findById(
          session,
          settled.usageRecordId!,
        );
        expect(record?.model, AgentPricing.speechModel);
        expect(record?.costMicroUsd, 600);
        expect(record?.promptTokens, 0);
        expect(record?.completionTokens, 0);

        // A replay of the same length is the same charge; another is not.
        expect((await heard(8)).usageRecordId, settled.usageRecordId);
        await expectLater(
          heard(9),
          throwsA(AgentUsageReservationFailure.attemptConflict),
        );
        // A spoken note's attempt is not a document read's.
        await expectLater(
          settle(),
          throwsA(AgentUsageReservationFailure.attemptConflict),
        );
      },
    );

    test('holds at most two spoken notes at once', () async {
      await subscribe();
      const speech = AgentUsagePurpose.speech;
      await reserve(id: const Uuid().v4obj(), purpose: speech);
      await reserve(id: const Uuid().v4obj(), purpose: speech);
      await expectLater(
        reserve(id: const Uuid().v4obj(), purpose: speech),
        throwsA(isA<AgentAllowanceExhaustedException>()),
      );
      // Reading a document is held apart from speaking.
      expect(
        (await reserve(id: const Uuid().v4obj())).state,
        AgentUsageReservationState.reserved,
      );
    });

    test('speech settles a length and every other purpose its tokens', () {
      expect(
        () => AgentUsageService.settle(
          session,
          attemptId: attemptId,
          userId: userId,
          purpose: AgentUsagePurpose.speech,
          usage: _usage,
        ),
        throwsArgumentError,
      );
      expect(
        () => AgentUsageService.settle(
          session,
          attemptId: attemptId,
          userId: userId,
          purpose: AgentUsagePurpose.reader,
          audioSeconds: 4,
        ),
        throwsArgumentError,
      );
    });

    test('requires entitlement for both managed features', () async {
      await expectLater(
        reserve(),
        throwsA(isA<EntitlementRequiredException>()),
      );
      await expectLater(
        reserve(purpose: AgentUsagePurpose.chat),
        throwsA(isA<EntitlementRequiredException>()),
      );
    });

    test('pruning retains recent replay IDs and all settled spend', () async {
      await subscribe(now.subtract(const Duration(days: 60)));
      final old = now.subtract(const Duration(days: 32));
      final settled = await reserve(at: old);
      await settle(at: old);
      final expired = await reserve(id: const Uuid().v4obj(), at: old);
      final recent = await reserve(
        id: const Uuid().v4obj(),
        at: now.subtract(const Duration(days: 1)),
      );

      await AgentUsagePruneFutureCall().prune(session);
      await AgentUsagePruneFutureCall().prune(session);

      expect(
        await AgentUsageReservation.db.findById(session, settled.id!),
        isNull,
      );
      expect(
        await AgentUsageReservation.db.findById(session, expired.id!),
        isNull,
      );
      expect(
        await AgentUsageReservation.db.findById(session, recent.id!),
        isNotNull,
      );
      expect(
        (await AgentUsageService.view(session, userId, now: now)).usedMicroUsd,
        393,
      );
      await expectLater(
        settle(),
        throwsA(AgentUsageReservationFailure.reservationMissing),
      );
    });

    test(
      'BYO preference forbids reader Zen regardless of entitlement',
      () async {
        await AgentProviderSettings.db.insertRow(
          session,
          AgentProviderSettings(
            userId: userId,
            baseUrl: 'https://example.invalid',
            model: 'fixture',
            encryptedApiKey: 'unused',
            nonce: 'unused',
            keyHint: 'used',
          ),
        );
        await expectLater(
          reserve(),
          throwsA(AgentUsageReservationFailure.byoRequired),
        );
        await subscribe();
        await expectLater(
          reserve(),
          throwsA(AgentUsageReservationFailure.byoRequired),
        );
        expect(
          await AgentUsageReservation.db.count(
            session,
            where: (t) => t.userId.equals(userId),
          ),
          0,
        );
      },
    );
  }, rollbackDatabase: RollbackDatabase.disabled);

  withServerpod('Reader usage HTTP route', (sessionBuilder, _) {
    late Session session;
    late Uri url;
    late UuidValue userId;
    late UuidValue attemptId;
    late http.Client client;
    late Map<String, Object?> input;
    late RelicServer listener;

    setUpAll(() async {
      session = sessionBuilder.build();
    });
    tearDownAll(() async => session.close());

    setUp(() async {
      final user = await createAuthenticatedUser(sessionBuilder);
      userId = user.userId;
      attemptId = const Uuid().v4obj();
      listener = (await ReaderUsageRoute.start(
        pod: session.serverpod,
        port: 0,
        serviceKey: ' $_serviceKey\n',
      ))!;
      url = Uri.http('127.0.0.1:${listener.port}', ReaderUsageRoute.routePath);
      client = http.Client();
      input = {
        'operation': 'reserve',
        'attemptId': attemptId.uuid,
        'userId': userId.uuid,
        'purpose': 'reader',
      };
    });

    tearDown(() async {
      client.close();
      await listener.close();
    });

    Future<http.Response> post({
      String? credential = _serviceKey,
      String? bearer,
      String? body,
      String contentType = 'application/json',
      Uri? target,
    }) => client.post(
      target ?? url,
      headers: {
        'content-type': contentType,
        _keyHeader: ?credential,
        if (bearer != null) 'authorization': 'Bearer $bearer',
      },
      body: body ?? jsonEncode(input),
    );

    void expectError(http.Response response, int status, String code) {
      expect(response.statusCode, status);
      expect(jsonDecode(response.body), {'code': code});
      expect(response.headers['cache-control'], 'no-store');
    }

    Future<void> subscribe() {
      final now = DateTime.now().toUtc();
      return _subscribe(
        session,
        userId,
        now.subtract(const Duration(days: 1)),
        now.add(const Duration(days: 30)),
      );
    }

    test(
      'requires its own credential and declines a user bearer',
      () async {
        await subscribe();
        expectError(await post(credential: null), 401, 'unauthorized');
        expectError(
          await post(credential: 'wrong-fixture-value'),
          401,
          'unauthorized',
        );
        expectError(
          await post(credential: null, bearer: _userBearer),
          401,
          'unauthorized',
        );
        expect(
          (await client.get(
            url,
            headers: {_keyHeader: _serviceKey},
          )).statusCode,
          405,
        );
        expectError(await post(bearer: _userBearer), 401, 'unauthorized');
        final reserved = await post();
        expect(reserved.statusCode, 200);
        expect(jsonDecode(reserved.body), {
          'state': 'reserved',
          'expiresAt': isA<String>(),
        });
      },
    );

    test(
      'public listener has no metering route under normalized path variants',
      () async {
        final web = session.serverpod.webServer
          ..addRoute(_HealthRouteForTest());
        expect(await web.start(), isTrue);
        addTearDown(web.stop);
        final publicUri = url.replace(port: web.port);
        expect((await post(target: publicUri)).statusCode, 404);

        for (final path in [
          '${ReaderUsageRoute.routePath}/',
          '//internal/reader/usage',
          '/app/../internal/reader/usage',
          '/%69nternal/reader/usage',
        ]) {
          expect(
            await _rawPost(port: web.port!, path: path),
            startsWith('HTTP/1.1 404'),
          );
        }
      },
    );

    test(
      'invalid configuration leaves the port closed and requests are throttled',
      () async {
        for (final key in [null, '', ' ' * 40, 'short']) {
          expect(
            await ReaderUsageRoute.start(
              pod: session.serverpod,
              port: 0,
              serviceKey: key,
            ),
            isNull,
          );
        }
        final limited = (await ReaderUsageRoute.start(
          pod: session.serverpod,
          port: 0,
          serviceKey: _serviceKey,
          requestLimit: 1,
        ))!;
        addTearDown(limited.close);
        final target = url.replace(port: limited.port);
        expectError(await post(target: target), 403, 'entitlement_required');
        expectError(await post(target: target), 429, 'rate_limited');
      },
    );

    test('malformed Content-Type returns 415 over the socket', () async {
      final response = await _rawPost(
        port: listener.port,
        path: ReaderUsageRoute.routePath,
        contentType: ';;;',
      );
      expect(response, startsWith('HTTP/1.1 415'));
      expect(response, contains('"code":"unsupported_media_type"'));
    });

    test('bounds streaming input and rejects invalid UTF-8 and duplicate credentials', () async {
      final chunked = await _rawPost(
        port: listener.port,
        path: ReaderUsageRoute.routePath,
        body: List<int>.filled(1200, 32),
        chunked: true,
      );
      expect(chunked, startsWith('HTTP/1.1 413'));
      expect(chunked, contains('"code":"request_too_large"'));
      final malformedUtf8 = await _rawPost(
        port: listener.port,
        path: ReaderUsageRoute.routePath,
        body: [0xc3, 0x28],
      );
      expect(malformedUtf8, startsWith('HTTP/1.1 400'));
      final duplicate = await _rawPost(
        port: listener.port,
        path: ReaderUsageRoute.routePath,
        additionalHeaders: ['X-Reader-Usage-Key: $_serviceKey'],
      );
      expect(duplicate, startsWith('HTTP/1.1 401'));
      final malformedBearer = await _rawPost(
        port: listener.port,
        path: ReaderUsageRoute.routePath,
        additionalHeaders: ['Authorization: !!!'],
      );
      expect(malformedBearer, startsWith('HTTP/1.1 401'));
    });

    test(
      'BYO over HTTP refuses managed usage with or without entitlement',
      () async {
        await AgentProviderSettings.db.insertRow(
          session,
          AgentProviderSettings(
            userId: userId,
            baseUrl: 'https://example.invalid',
            model: 'test-model',
            encryptedApiKey: 'unused',
            nonce: 'unused',
            keyHint: 'used',
          ),
        );
        expectError(await post(), 403, 'byo_required');
        await subscribe();
        expectError(await post(), 403, 'byo_required');
      },
    );

    test('settles a spoken note by the length of its recording', () async {
      await subscribe();
      input['purpose'] = 'speech';
      expect((await post()).statusCode, 200);
      String settle(Map<String, Object?> extra) =>
          jsonEncode({...input, 'operation': 'settle', ...extra});

      for (final wrong in [
        {'promptTokens': 10, 'cachedTokens': 0, 'completionTokens': 4},
        {'audioSeconds': -1},
        {'audioSeconds': AgentPricing.maxReportedSpeechSeconds + 1},
        {'audioSeconds': 1.5},
        {'audioSeconds': 4, 'promptTokens': 0},
      ]) {
        expectError(await post(body: settle(wrong)), 400, 'invalid_request');
      }
      // A document read cannot settle a length.
      expectError(
        await post(
          body: settle({'purpose': 'reader', 'audioSeconds': 4}),
        ),
        400,
        'invalid_request',
      );

      final response = await post(body: settle({'audioSeconds': 12}));
      expect(response.statusCode, 200);
      expect(jsonDecode(response.body), {
        'state': 'settled',
        'expiresAt': isA<String>(),
      });
      final record = await AgentUsageRecord.db.findFirstRow(
        session,
        where: (t) => t.userId.equals(userId),
      );
      expect(record?.model, AgentPricing.speechModel);
      expect(record?.costMicroUsd, 900);
    });

    test('refuses an unknown purpose', () async {
      await subscribe();
      input['purpose'] = 'chat';
      expectError(await post(), 400, 'invalid_request');
      input['purpose'] = 'Speech';
      expectError(await post(), 400, 'invalid_request');
    });

    test(
      'settle accepts a provider cache count above the prompt count',
      () async {
        await subscribe();
        expect((await post()).statusCode, 200);
        final response = await post(
          body: jsonEncode({
            ...input,
            'operation': 'settle',
            'promptTokens': 1000,
            'cachedTokens': 1500,
            'completionTokens': 200,
          }),
        );
        expect(response.statusCode, 200);
        final record = await AgentUsageRecord.db.findFirstRow(
          session,
          where: (t) => t.userId.equals(userId),
        );
        expect(record?.cachedTokens, 1500);
        expect(record?.costMicroUsd, 246);
      },
    );

    test(
      'settles and replays over HTTP, with fixed codes for lifecycle failures',
      () async {
        expectError(await post(), 403, 'entitlement_required');
        await subscribe();
        final settlement = jsonEncode({
          ...input,
          'operation': 'settle',
          'promptTokens': 1000,
          'cachedTokens': 500,
          'completionTokens': 200,
        });
        expectError(await post(body: settlement), 404, 'reservation_missing');
        final reserved = await post();
        expect(reserved.statusCode, 200);
        final settled = await post(body: settlement);
        expect(settled.statusCode, 200);
        expect(jsonDecode(settled.body), {
          'state': 'settled',
          'expiresAt':
              (jsonDecode(reserved.body) as Map<String, Object?>)['expiresAt'],
        });
        expect((await post(body: settlement)).body, settled.body);
        expectError(
          await post(
            body: jsonEncode({
              ...(jsonDecode(settlement) as Map<String, Object?>),
              'promptTokens': 1001,
            }),
          ),
          409,
          'attempt_conflict',
        );
        final other = const Uuid().v4obj();
        final now = DateTime.now().toUtc();
        await AgentUsageService.reserve(
          session,
          attemptId: other,
          userId: userId,
          purpose: AgentUsagePurpose.reader,
          now: now.subtract(const Duration(minutes: 6)),
        );
        final late = await post(
          body: jsonEncode({
            ...input,
            'attemptId': other.uuid,
            'operation': 'settle',
            'promptTokens': 2000000,
            'cachedTokens': 0,
            'completionTokens': 131072,
          }),
        );
        expect(late.statusCode, 200);
        expect(jsonDecode(late.body), {
          'state': 'settled',
          'expiresAt': isA<String>(),
        });
      },
    );

    test('the HTTP allowance refusal clears after release and permits a new attempt', () async {
      await subscribe();
      await AgentUsageRecord.db.insertRow(
        session,
        AgentUsageRecord(
          userId: userId,
          provider: AgentProvider.zen,
          model: AgentPricing.zenModel,
          promptTokens: 0,
          cachedTokens: 0,
          completionTokens: 0,
          costMicroUsd:
              _allowance - AgentUsageService.readerReservationMicroUsd,
        ),
      );
      expect((await post()).statusCode, 200);
      final next = jsonEncode({
        ...input,
        'attemptId': const Uuid().v4obj().uuid,
      });
      expectError(await post(body: next), 429, 'allowance_exhausted');

      final release = jsonEncode({...input, 'operation': 'release'});
      final released = await post(body: release);
      expect(released.statusCode, 200);
      expect(jsonDecode(released.body), {
        'state': 'released',
        'expiresAt': isA<String>(),
      });
      expect((await post(body: release)).body, released.body);
      expect((await post(body: next)).statusCode, 200);
    });

    test(
      'rejects invalid shapes, values, media and oversized bodies',
      () async {
        const validCounts = {
          'promptTokens': 1000,
          'cachedTokens': 500,
          'completionTokens': 200,
        };
        final settlement = {...input, 'operation': 'settle', ...validCounts};
        final invalid = <Object?>[
          [],
          {...input}..remove('purpose'),
          {...input, 'purpose': 'chat'},
          {...input, 'operation': 'unknown'},
          {...input, 'attemptId': '123'},
          {...input, 'userId': '${userId.uuid}\n'},
          {...input, 'promptTokens': 1},
          {...input, 'operation': 'release', 'model': 'bad'},
          {...settlement}..remove('cachedTokens'),
          {...settlement, 'costMicroUsd': 1},
          {...settlement, 'promptTokens': 1.0},
          {...settlement, 'promptTokens': -1},
          {...settlement, 'promptTokens': 2000001},
          {...settlement, 'cachedTokens': -1},
          {...settlement, 'cachedTokens': 2000001},
          {...settlement, 'completionTokens': -1},
          {...settlement, 'completionTokens': 131073},
          {...settlement, 'completionTokens': '200'},
        ];
        final duplicateKey =
            r'{"\u006fperation":"release",'
            '${jsonEncode(input).substring(1)}';
        for (final body in [
          ...invalid.map(jsonEncode),
          '{',
          duplicateKey,
        ]) {
          expectError(await post(body: body), 400, 'invalid_request');
        }
        expectError(
          await post(contentType: 'text/plain'),
          415,
          'unsupported_media_type',
        );
        expectError(await post(body: 'x' * 1025), 413, 'request_too_large');
        expect(
          await AgentUsageReservation.db.count(
            session,
            where: (t) => t.userId.equals(userId),
          ),
          0,
        );
      },
    );

    test(
      'omits request values from application and persistent Serverpod logs',
      () async {
        const bodyMarker = 'fixture-sensitive-reader-body-value';
        const wrongKey = 'fixture-rejected-reader-service-credential';
        const tokenCount = '876543';
        final root = logging.Logger.root;
        final priorLevel = root.level;
        root.level = logging.Level.ALL;
        final logs = <logging.LogRecord>[];
        final subscription = root.onRecord.listen(logs.add);
        addTearDown(() async {
          await subscription.cancel();
          root.level = priorLevel;
        });
        final pod = session.serverpod;
        final original = pod.runtimeSettings;
        addTearDown(() => pod.updateRuntimeSettings(original));
        await pod.updateRuntimeSettings(
          original.copyWith(
            logSettings: original.logSettings.copyWith(
              logAllSessions: true,
              logAllQueries: true,
            ),
          ),
        );
        const control = 'reader_usage_query_log_control';
        await pod.withSession((logged) async {
          await logged.db.unsafeQuery('SELECT 1 AS $control');
        });
        Future<String> persisted() async {
          final entries = await session.db.unsafeQuery('''
SELECT to_jsonb(s)::text FROM serverpod_session_log AS s
UNION ALL
SELECT to_jsonb(q)::text FROM serverpod_query_log AS q
''');
          return entries.map((row) => row.first as String).join('\n');
        }

        expect(await persisted(), contains(control));
        await subscribe();
        expect((await post()).statusCode, 200);
        final replies = [
          await post(credential: wrongKey, bearer: _userBearer),
          await post(body: '{"unrecognized":"$bodyMarker"}'),
          await post(
            body: jsonEncode({
              ...input,
              'operation': 'settle',
              'promptTokens': int.parse(tokenCount),
              'cachedTokens': 0,
              'completionTokens': 0,
            }),
          ),
        ];
        expect(replies.map((response) => response.statusCode), [401, 400, 200]);
        final observed = [
          for (final log in logs) '${log.message} ${log.error}',
          for (final response in replies) response.body,
          await persisted(),
        ].join('\n');
        for (final sensitive in [
          _serviceKey,
          _userBearer,
          bodyMarker,
          wrongKey,
          tokenCount,
          attemptId.uuid,
          userId.uuid,
        ]) {
          expect(observed, isNot(contains(sensitive)));
        }
      },
    );
  }, rollbackDatabase: RollbackDatabase.disabled);
}

class _HealthRouteForTest extends Route {
  @override
  Result handleCall(Session session, Request request) => Response.ok();
}

Future<String> _rawPost({
  required int port,
  required String path,
  String contentType = 'application/json',
  List<int>? body,
  bool chunked = false,
  List<String> additionalHeaders = const [],
}) async {
  final content = body ?? utf8.encode('{}');
  final socket = await Socket.connect('127.0.0.1', port);
  socket.write(
    'POST $path HTTP/1.1\r\nHost: 127.0.0.1:$port\r\n'
    'Connection: close\r\nContent-Type: $contentType\r\n'
    'X-Reader-Usage-Key: $_serviceKey\r\n',
  );
  for (final header in additionalHeaders) {
    socket.write('$header\r\n');
  }
  try {
    if (chunked) {
      socket.write('Transfer-Encoding: chunked\r\n\r\n');
      final mid = content.length ~/ 2;
      for (final chunk in [content.sublist(0, mid), content.sublist(mid)]) {
        socket
          ..write('${chunk.length.toRadixString(16)}\r\n')
          ..add(chunk)
          ..write('\r\n');
      }
      socket.write('0\r\n\r\n');
    } else {
      socket
        ..write('Content-Length: ${content.length}\r\n\r\n')
        ..add(content);
    }
    return await utf8.decoder
        .bind(socket)
        .join()
        .timeout(const Duration(seconds: 5));
  } finally {
    socket.destroy();
  }
}

http.Response _providerReply(Object message) => http.Response(
  jsonEncode({
    'choices': [
      {
        'message': {'content': message},
      },
    ],
    'usage': {
      'prompt_tokens': _usage.promptTokens,
      'prompt_tokens_details': {'cached_tokens': _usage.cachedTokens},
      'completion_tokens': _usage.completionTokens,
    },
  }),
  200,
);

http.Response _providerToolReply() => http.Response(
  jsonEncode({
    'choices': [
      {
        'message': {
          'tool_calls': [
            {
              'id': 'test',
              'function': {'name': 'list_entities', 'arguments': '{}'},
            },
          ],
        },
      },
    ],
    'usage': {'prompt_tokens': 1000, 'completion_tokens': 100},
  }),
  200,
);

Future<void> _subscribe(
  Session session,
  UuidValue userId,
  DateTime start,
  DateTime end,
) async {
  await EntitlementService.record(
    session,
    userId: userId,
    source: EntitlementSource.stripe,
    externalId: 'reader-usage-$userId',
    status: EntitlementStatus.active,
    currentPeriodStart: start,
    currentPeriodEnd: end,
  );
}
