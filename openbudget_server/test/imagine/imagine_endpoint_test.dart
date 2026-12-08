import 'dart:convert';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:serverpod/serverpod.dart' hide Transaction;
import 'package:test/test.dart';

import '../integration/helpers/auth_helper.dart';
import '../integration/test_tools/serverpod_test_tools.dart';

var _userCounter = 0;

({TestSessionBuilder session, UuidValue userId}) _newUser(
  TestSessionBuilder base,
) {
  final counter = ++_userCounter;
  final id =
      '93000000-0000-4000-a000-${counter.toRadixString(16).padLeft(12, '0')}';
  return (
    session: createAuthenticatedSession(base, userIdentifier: id),
    userId: UuidValue.fromString(id),
  );
}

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

/// The three complete months before today's, oldest first.
List<DateTime> _completeMonths(Entity entity) {
  final today = EntityClock.today(entity);
  return [
    for (var back = 3; back >= 1; back--)
      DateTime.utc(today.year, today.month - back, 2),
  ];
}

void main() {
  withServerpod('Given imagined futures', (sessionBuilder, endpoints) {
    late TestSessionBuilder authed;
    late UuidValue userId;
    late Session raw;

    setUp(() async {
      final user = _newUser(sessionBuilder);
      await _ensureAuthUser(sessionBuilder, user.userId);
      authed = user.session;
      userId = user.userId;
      raw = sessionBuilder.build()
        ..updateAuthenticated(
          AuthenticationInfo(
            userId.toString(),
            const {},
            authId: 'test-imagine-$userId',
          ),
        );
    });

    /// A GB household with £48,000 in the bank, £3,000 a month in, rent of
    /// £1,100, groceries £400, eating out £300 and holidays £200.
    Future<(Entity, Map<String, Envelope>)> household() async {
      final entity = await endpoints.entity.create(
        authed,
        'Home',
        EntityKind.individual,
        'GB',
        'GBP',
        'Europe/London',
      );
      final category = await endpoints.category.create(
        authed,
        entity.id!,
        'Monthly',
      );
      final envelopes = <String, Envelope>{};
      for (final name in ['Rent', 'Groceries', 'Eating out', 'Holidays']) {
        envelopes[name] = await endpoints.envelope.create(
          authed,
          category.id!,
          name,
        );
      }
      final account = await endpoints.account.create(
        authed,
        entity.id!,
        'Current account',
        AccountKind.checking,
        'GBP',
        onBudget: true,
      );
      const spend = {
        'Rent': 110000,
        'Groceries': 40000,
        'Eating out': 30000,
        'Holidays': 20000,
      };
      for (final date in _completeMonths(entity)) {
        await endpoints.transaction.create(
          authed,
          TransactionInput(
            accountId: account.id!,
            date: date,
            amountMinor: 300000,
            description: 'Salary',
            lines: [TransactionLineInput(amountMinor: 300000)],
          ),
        );
        for (final MapEntry(:key, :value) in spend.entries) {
          await endpoints.transaction.create(
            authed,
            TransactionInput(
              accountId: account.id!,
              date: date,
              amountMinor: -value,
              description: key,
              lines: [
                TransactionLineInput(
                  amountMinor: -value,
                  envelopeId: envelopes[key]!.id,
                ),
              ],
            ),
          );
        }
      }
      // Top the bank up to exactly £48,000 today.
      final current = await Account.db.findById(raw, account.id!);
      await endpoints.transaction.create(
        authed,
        TransactionInput(
          accountId: account.id!,
          date: EntityClock.today(entity),
          amountMinor: 4800000 - current!.balanceMinor,
          description: 'Savings',
          lines: [
            TransactionLineInput(amountMinor: 4800000 - current.balanceMinor),
          ],
        ),
      );
      return (entity, envelopes);
    }

    Future<void> seedUsd(Entity entity) async {
      final today = EntityClock.today(entity);
      await FxRate.db.upsert(
        raw,
        [
          for (final (code, rate) in [('USD', '1'), ('GBP', '0.8')])
            FxRate(
              rateDate: today,
              currencyCode: code,
              rate: rate,
              provider: FxProvider.currencyapi,
              fetchedAt: today.add(const Duration(hours: 2)),
            ),
        ],
        conflictColumns: (t) => [t.currencyCode, t.rateDate],
        updateColumns: (t) => [t.rate, t.provider, t.fetchedAt],
      );
    }

    test('offers every idea with choices in the budget currency', () async {
      final (entity, _) = await household();
      await seedUsd(entity);
      final start = await endpoints.imagine.start(authed, entity.id!);
      expect(start.currencyCode, 'GBP');
      expect(start.taxSupported, isTrue);
      expect(start.monthlyIncomeMinor, 300000);
      expect(start.monthlySpendingMinor, 200000);
      expect(start.cashMinor, 4800000);
      expect(start.ideas.map((i) => i.id), [
        'million',
        'raise',
        'dreamJob',
        'footballer',
        'fourDayWeek',
        'yearOff',
        'buildHouse',
        'buildCity',
      ]);
      final football = start.ideas.firstWhere((i) => i.id == 'footballer');
      final levels = football.inputs.single.choices;
      expect(levels.first.amountMinor, 60000 * 52 * 100);
      final mls = levels.firstWhere((c) => c.id == 'mlsMinimum');
      expect(mls.referenceCurrencyCode, 'USD');
      expect(mls.amountMinor, 10400000 * 8 ~/ 10);
      final jobs = start.ideas.firstWhere((i) => i.id == 'dreamJob');
      expect(jobs.inputs.single.choices, isNotEmpty);
      expect(start.sources, isNotEmpty);
      expect(start.disclaimerKey, 'gb');
    });

    test('earning a million shows its tax and the whole month', () async {
      final (entity, _) = await household();
      final future = await endpoints.imagine.future(
        authed,
        entity.id!,
        ImagineRequest(ideaId: 'million', answers: {}, changes: []),
      );
      expect(future.title, 'What if I earned a million a year?');
      expect(future.changes.single.kind, ImagineChangeKind.salary);
      expect(future.takeHomeImagined.grossAnnualMinor, 100000000);
      expect(future.takeHomeImagined.netAnnualMinor, 54178640);
      expect(future.takeHomeImagined.taxYearLabel, isNotEmpty);
      expect(future.grossEstimated, isTrue);
      // Today's £3,000 a month works back to £45,112 before tax.
      expect(future.todayGrossAnnualMinor, 4511200);
      final sections = future.budget.map((l) => l.section).toSet();
      expect(
        sections,
        containsAll(['pay', 'deduction', 'takeHome', 'needs', 'wants']),
      );
      final left = future.budget.singleWhere((l) => l.section == 'leftOver');
      expect(left.todayMinor, 100000);
      expect(left.imaginedMinor, greaterThan(4000000));
      expect(future.years, hasLength(11));
      expect(future.disclaimerKey, 'gb');
      expect(future.notes, isNotEmpty);
    });

    test('a city needs a rate and says the pay it takes', () async {
      final (entity, _) = await household();
      await expectLater(
        () => endpoints.imagine.future(
          authed,
          entity.id!,
          ImagineRequest(ideaId: 'buildCity', answers: {}, changes: []),
        ),
        throwsA(isA<ValidationException>()),
      );
      await seedUsd(entity);
      final city = await endpoints.imagine.future(
        authed,
        entity.id!,
        ImagineRequest(
          ideaId: 'buildCity',
          answers: {'residents': 1000},
          changes: [],
        ),
      );
      final outcome = city.bigCosts.single;
      // $80,000 a resident at 0.8 pounds a dollar.
      expect(outcome.amountMinor, 6400000 * 1000);
      expect(outcome.targetMonths, 360);
      expect(outcome.grossAnnualNeededMinor, greaterThan(100000000));
      expect(city.notes.join(' '), contains('converted at'));
      expect(city.sources.map((s) => s.id), ['telosa']);
    });

    test('keeps, lists and forgets an imagined future', () async {
      final (entity, _) = await household();
      final request = ImagineRequest(
        title: 'Four days and a house',
        ideaId: 'fourDayWeek',
        answers: {},
        changes: [
          ImaginedChangeInput(
            kind: ImagineChangeKind.bigCost,
            label: 'a cabin',
            amountMinor: 15000000,
            bps: 0,
            startMonth: 0,
            months: 120,
            work: ImagineWorkKind.employed,
            essential: false,
            keepsValue: true,
          ),
        ],
      );
      final kept = await endpoints.imagine.save(authed, entity.id!, request);
      expect(kept.title, 'Four days and a house');
      expect(kept.takeHomeMonthlyMinor, lessThan(300000));
      final listed = await endpoints.imagine.list(authed, entity.id!);
      expect(listed.single.id, kept.id);
      final again = ImagineRequest.fromJson(
        jsonDecode(listed.single.requestJson) as Map<String, dynamic>,
      );
      expect(again.changes.single.label, 'a cabin');

      final renamed = await endpoints.imagine.save(
        authed,
        entity.id!,
        request.copyWith(title: 'Cabin'),
        id: kept.id,
      );
      expect(renamed.id, kept.id);
      expect(renamed.title, 'Cabin');

      await endpoints.imagine.delete(authed, entity.id!, kept.id!);
      expect(await endpoints.imagine.list(authed, entity.id!), isEmpty);
    });

    test('refuses nothing to imagine and bad figures', () async {
      final (entity, _) = await household();
      await expectLater(
        () => endpoints.imagine.future(
          authed,
          entity.id!,
          ImagineRequest(answers: {}, changes: []),
        ),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        () => endpoints.imagine.future(
          authed,
          entity.id!,
          ImagineRequest(
            ideaId: 'million',
            answers: {},
            changes: [],
            years: 99,
          ),
        ),
        throwsA(isA<ValidationException>()),
      );
    });

    test('another person cannot imagine with the budget', () async {
      final (entity, _) = await household();
      final other = _newUser(sessionBuilder);
      await _ensureAuthUser(sessionBuilder, other.userId);
      await expectLater(
        () => endpoints.imagine.start(other.session, entity.id!),
        throwsA(anything),
      );
      await expectLater(
        () => endpoints.imagine.list(other.session, entity.id!),
        throwsA(anything),
      );
    });

    test('the guide imagines futures and estimates take-home pay', () async {
      final (entity, _) = await household();
      const registry = AgentToolRegistry();
      final context = AgentToolContext(
        session: raw,
        userId: userId,
        canPropose: false,
      );
      final names = [
        for (final tool in registry.definitions(canPropose: false))
          (tool['function']! as Map)['name'],
      ];
      expect(
        names,
        containsAll([
          'list_imagine_ideas',
          'imagine_future',
          'estimate_take_home',
        ]),
      );

      final pay = jsonDecode(
        await registry.call(context, 'estimate_take_home', {
          'entityId': entity.id.toString(),
          'grossAnnualMinor': 100000000,
        }),
      ) as Map<String, Object?>;
      expect(pay['netAnnualMinor'], 54178640);
      expect(pay['disclaimerKey'], 'gb');

      final future = jsonDecode(
        await registry.call(context, 'imagine_future', {
          'entityId': entity.id.toString(),
          'title': 'The raise',
          'changes': [
            {'kind': 'raise', 'label': 'A 20% raise', 'bps': 2000},
            {
              'kind': 'newCost',
              'label': 'A nicer flat',
              'amountMinor': 30000,
              'essential': true,
            },
          ],
        }),
      ) as Map<String, Object?>;
      expect(future.containsKey('error'), isFalse, reason: '$future');
      expect(future['title'], 'The raise');
      expect(future['disclaimerKey'], 'gb');
      expect(future['notes'], isNotEmpty);

      final bad = jsonDecode(
        await registry.call(context, 'imagine_future', {
          'entityId': entity.id.toString(),
          'changes': [
            {'kind': 'lottery', 'label': 'Win'},
          ],
        }),
      ) as Map<String, Object?>;
      expect(bad['error'], contains('kind'));
    });
  });
}
