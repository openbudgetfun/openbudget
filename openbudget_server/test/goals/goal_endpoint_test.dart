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
      '92000000-0000-4000-a000-${counter.toRadixString(16).padLeft(12, '0')}';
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
  withServerpod('Given life goals', (sessionBuilder, endpoints) {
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
            authId: 'test-goals-$userId',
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

    GoalPlanRequest travel({int costPerTrip = 80000, int months = 12}) =>
        GoalPlanRequest(
          kind: LifeGoalKind.travel,
          title: 'Visit 10 countries',
          answers: {'trips': 10, 'costPerTrip': costPerTrip},
          months: months,
        );

    test('offers every template and goals the spending points to', () async {
      final (entity, _) = await household();
      final start = await endpoints.goal.start(authed, entity.id!);
      expect(start.currencyCode, 'GBP');
      expect(start.templates.map((t) => t.kind), LifeGoalKind.values);
      final travel = start.templates.firstWhere(
        (t) => t.kind == LifeGoalKind.travel,
      );
      expect(travel.inputs.map((i) => i.id), ['trips', 'costPerTrip']);
      // Rent and groceries are bills and needs: £1,500 a month.
      expect(start.essentialsMonthlyMinor, 150000);
      final kinds = start.suggestions.map((s) => s.kind).toList();
      expect(
        kinds,
        containsAll([
          LifeGoalKind.travel,
          LifeGoalKind.firstHome,
          LifeGoalKind.invest,
        ]),
      );
      // £48,000 covers far more than three months.
      expect(kinds, isNot(contains(LifeGoalKind.emergencyFund)));
    });

    test('plans a travel goal from the ledger', () async {
      final (entity, envelopes) = await household();
      final plan = await endpoints.goal.plan(authed, entity.id!, travel());
      expect(plan.targetMinor, 800000);
      expect(plan.monthlyNeededMinor, 66667);
      // £3,000 in, £2,000 out.
      expect(plan.surplusNowMinor, 100000);
      expect(plan.pace, 'onTrack');
      expect(plan.adjustments, isEmpty);
      expect(plan.monthsAtCurrentPace, 8);
      expect(plan.workings, isNotEmpty);
      expect(plan.disclaimerKey, 'gb');
      expect(plan.spendingQuestions.map((q) => q.name), [
        'Eating out',
        'Holidays',
      ]);
      final eating = plan.spendingQuestions.first;
      expect(eating.envelopeId, envelopes['Eating out']!.id);
      expect(eating.questionKey, 'spending.${envelopes['Eating out']!.id}');
      expect(eating.enjoys, isNull);
    });

    test('trims what the person does not enjoy first', () async {
      final (entity, envelopes) = await household();
      final question = 'spending.${envelopes['Holidays']!.id}';
      await endpoints.goal.answer(authed, entity.id!, question, yes: true);
      // £13,800 in a year is £1,150 a month: £150 more than spare, which
      // half of eating out covers.
      final plan = await endpoints.goal.plan(
        authed,
        entity.id!,
        travel(costPerTrip: 138000),
      );
      expect(plan.gapMinor, 15000);
      expect(plan.pace, 'needsTrims');
      expect(plan.adjustments.single.name, 'Eating out');
      expect(plan.adjustments.single.trimMinor, 15000);
      final holidays = plan.spendingQuestions.firstWhere(
        (q) => q.name == 'Holidays',
      );
      expect(holidays.enjoys, isTrue);

      // A new answer replaces the old one rather than adding another.
      await endpoints.goal.answer(authed, entity.id!, question, yes: false);
      final preferences = await endpoints.purchase.listPreferences(
        authed,
        entity.id!,
      );
      expect(preferences, hasLength(1));
      expect(preferences.single.questionKey, question);
      expect(preferences.single.statement, contains('spend less on Holidays'));
    });

    test('a million in ten years asks for income and says how long', () async {
      final (entity, _) = await household();
      final plan = await endpoints.goal.plan(
        authed,
        entity.id!,
        GoalPlanRequest(
          kind: LifeGoalKind.savingsTarget,
          answers: {'target': 100000000},
          savedMinor: 4800000,
        ),
      );
      expect(plan.title, 'Reach a savings target');
      expect(plan.months, 120);
      expect(plan.pace, 'needsIncome');
      expect(plan.incomeNeededMinor, greaterThan(500000));
      expect(plan.monthsAtCurrentPace, greaterThan(120));
      expect(
        plan.signposts.map((s) => s.id),
        contains('moneyhelper-debt-save-invest'),
      );
    });

    test('investing shows illustrations and is not advice', () async {
      final (entity, _) = await household();
      final plan = await endpoints.goal.plan(
        authed,
        entity.id!,
        GoalPlanRequest(
          kind: LifeGoalKind.invest,
          answers: {'target': 1200000},
        ),
      );
      expect(plan.illustrations.map((i) => i.rateBps), [200, 500, 800]);
      expect(plan.assumptions.join(' '), contains('not a recommendation'));
      expect(plan.assumptions.join(' '), contains('fall as well as rise'));
      expect(plan.sources.single.id, 'fca-projection-rates');
      expect(plan.sources.single.grade, 'secondary');
    });

    test('a safety net uses the bills the budget shows', () async {
      final (entity, _) = await household();
      final plan = await endpoints.goal.plan(
        authed,
        entity.id!,
        GoalPlanRequest(kind: LifeGoalKind.emergencyFund, answers: {}),
      );
      expect(plan.targetMinor, 450000);
    });

    test('refuses a goal without the figures it needs', () async {
      final (entity, _) = await household();
      await expectLater(
        () => endpoints.goal.plan(
          authed,
          entity.id!,
          GoalPlanRequest(kind: LifeGoalKind.firstHome, answers: {}),
        ),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        () => endpoints.goal.plan(
          authed,
          entity.id!,
          travel(months: 0),
        ),
        throwsA(isA<ValidationException>()),
      );
    });

    test('saves a goal as an envelope with a target date', () async {
      final (entity, _) = await household();
      final saved = await endpoints.goal.save(authed, entity.id!, travel());
      expect(saved.goal.title, 'Visit 10 countries');
      expect(saved.goal.currencyCode, 'GBP');
      expect(saved.envelopeName, 'Visit 10 countries');
      expect(saved.savedMinor, 0);
      expect(saved.monthsLeft, 12);
      expect(saved.monthlyNeededMinor, 66667);
      expect(saved.pace, 'onTrack');

      final envelope = await Envelope.db.findById(raw, saved.goal.envelopeId!);
      final category = await Category.db.findById(raw, envelope!.categoryId);
      expect(category!.name, 'Goals');
      final envelopeGoal = await EnvelopeGoal.db.findFirstRow(
        raw,
        where: (t) => t.envelopeId.equals(envelope.id),
      );
      expect(envelopeGoal!.kind, EnvelopeGoalKind.targetByDate);
      expect(envelopeGoal.amountMinor, 800000);
      expect(envelopeGoal.targetDate, saved.goal.targetDate);

      // A second goal reuses the Goals category.
      final second = await endpoints.goal.save(
        authed,
        entity.id!,
        GoalPlanRequest(
          kind: LifeGoalKind.custom,
          title: 'New laptop',
          answers: {'target': 150000},
          months: 6,
        ),
      );
      final secondEnvelope = await Envelope.db.findById(
        raw,
        second.goal.envelopeId!,
      );
      expect(secondEnvelope!.categoryId, category.id);
      expect(await endpoints.goal.list(authed, entity.id!), hasLength(2));

      // Changing the target moves the envelope goal with it.
      final changed = await endpoints.goal.save(
        authed,
        entity.id!,
        travel(costPerTrip: 100000),
        id: saved.goal.id,
      );
      expect(changed.goal.envelopeId, saved.goal.envelopeId);
      final moved = await EnvelopeGoal.db.findFirstRow(
        raw,
        where: (t) => t.envelopeId.equals(envelope.id),
      );
      expect(moved!.amountMinor, 1000000);

      // Forgetting the goal keeps the envelope and its money.
      await endpoints.goal.delete(authed, entity.id!, saved.goal.id!);
      expect(await endpoints.goal.list(authed, entity.id!), hasLength(1));
      expect(await Envelope.db.findById(raw, envelope.id!), isNotNull);
      expect(
        await EnvelopeGoal.db.findFirstRow(
          raw,
          where: (t) => t.envelopeId.equals(envelope.id),
        ),
        isNull,
      );
    });

    test('ranks income ideas by what the person enjoys', () async {
      final (entity, _) = await household();
      var ideas = await endpoints.goal.incomeIdeas(authed, entity.id!);
      expect(ideas.countryCode, 'GB');
      expect(ideas.ideas.first.id, 'pay-review');
      expect(ideas.payBenchmarks, hasLength(28));
      expect(ideas.sectorId, isNull);
      final tutoring = ideas.ideas.firstWhere((i) => i.id == 'tutoring');
      expect(tutoring.taxNote, contains('£1,000'));
      expect(ideas.sources.map((s) => s.id), contains('findtutors-2026'));

      await endpoints.goal.answer(
        authed,
        entity.id!,
        'income.streaming',
        yes: true,
      );
      await endpoints.goal.answer(
        authed,
        entity.id!,
        'income.pay-review',
        yes: false,
      );
      await endpoints.goal.setSector(
        authed,
        entity.id!,
        'gb.industry.education',
      );
      ideas = await endpoints.goal.incomeIdeas(authed, entity.id!);
      expect(ideas.ideas.first.id, 'streaming');
      expect(ideas.ideas.first.enjoys, isTrue);
      expect(ideas.ideas.last.id, 'pay-review');
      expect(ideas.sectorId, 'gb.industry.education');

      await endpoints.goal.setSector(authed, entity.id!, null);
      ideas = await endpoints.goal.incomeIdeas(authed, entity.id!);
      expect(ideas.sectorId, isNull);

      await expectLater(
        () => endpoints.goal.answer(
          authed,
          entity.id!,
          'income.lottery',
          yes: true,
        ),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        () => endpoints.goal.setSector(authed, entity.id!, 'gb.nonsense'),
        throwsA(isA<ValidationException>()),
      );
    });

    test('a budget outside the UK gets no UK figures or sources', () async {
      final entity = await endpoints.entity.create(
        authed,
        'Home',
        EntityKind.individual,
        'US',
        'USD',
        'America/New_York',
      );
      final ideas = await endpoints.goal.incomeIdeas(authed, entity.id!);
      expect(ideas.countryCode, 'US');
      expect(ideas.payBenchmarks.first.currencyCode, 'USD');
      for (final idea in ideas.ideas) {
        expect(idea.earnings, isNot(contains('£')), reason: idea.id);
        expect(idea.taxNote, isNull, reason: idea.id);
        expect(idea.sourceIds, isNot(contains('hmrc-online-income')));
      }
      final ids = ideas.sources.map((s) => s.id).toSet();
      expect(ids, contains('bls-oews-2025'));
      expect(ids, contains('twitch-monetization-2026'));
      expect(ids.where((id) => goalSources[id]!.countryCode == 'GB'), isEmpty);

      final plan = await endpoints.goal.plan(
        authed,
        entity.id!,
        GoalPlanRequest(
          kind: LifeGoalKind.invest,
          answers: {'target': 1200000},
          months: 60,
        ),
      );
      expect(plan.sources.map((s) => s.id), ['fca-projection-rates']);
      expect(plan.signposts, isEmpty);
    });

    test('another person cannot read or answer for the budget', () async {
      final (entity, envelopes) = await household();
      final other = _newUser(sessionBuilder);
      await _ensureAuthUser(sessionBuilder, other.userId);
      await expectLater(
        () => endpoints.goal.plan(other.session, entity.id!, travel()),
        throwsA(anything),
      );
      await expectLater(
        () => endpoints.goal.answer(
          other.session,
          entity.id!,
          'spending.${envelopes['Holidays']!.id}',
          yes: true,
        ),
        throwsA(anything),
      );
    });

    test('the guide plans goals and proposes one', () async {
      final (entity, _) = await household();
      const registry = AgentToolRegistry();
      final context = AgentToolContext(
        session: raw,
        userId: userId,
        canPropose: true,
      );
      final names = [
        for (final tool in registry.definitions(canPropose: true))
          (tool['function']! as Map)['name'],
      ];
      expect(
        names,
        containsAll([
          'list_goal_templates',
          'plan_goal',
          'list_life_goals',
          'get_income_ideas',
          'propose_set_goal',
        ]),
      );
      expect(
        [
          for (final tool in registry.definitions(canPropose: false))
            (tool['function']! as Map)['name'],
        ],
        isNot(contains('propose_set_goal')),
      );

      final templates = jsonDecode(
        await registry.call(context, 'list_goal_templates', {
          'entityId': entity.id.toString(),
        }),
      ) as Map<String, Object?>;
      expect(templates['templates'], hasLength(7));

      final plan = jsonDecode(
        await registry.call(context, 'plan_goal', {
          'entityId': entity.id.toString(),
          'kind': 'travel',
          'answers': {'trips': 10, 'costPerTrip': 80000},
          'months': 12,
        }),
      ) as Map<String, Object?>;
      expect(plan.containsKey('error'), isFalse, reason: '$plan');
      expect(plan['monthlyNeededMinor'], 66667);
      expect(plan['disclaimerKey'], 'gb');

      final bad = jsonDecode(
        await registry.call(context, 'plan_goal', {
          'entityId': entity.id.toString(),
          'kind': 'yacht',
        }),
      ) as Map<String, Object?>;
      expect(bad['error'], contains('kind'));

      final ideas = jsonDecode(
        await registry.call(context, 'get_income_ideas', {
          'entityId': entity.id.toString(),
        }),
      ) as Map<String, Object?>;
      expect(ideas['ideas'], hasLength(10));

      final proposed = jsonDecode(
        await registry.call(context, 'propose_set_goal', {
          'entityId': entity.id.toString(),
          'kind': 'travel',
          'title': 'See 10 countries',
          'answers': {'trips': 10, 'costPerTrip': 80000},
          'months': 12,
        }),
      ) as Map<String, Object?>;
      expect(proposed['status'], 'pending');
      expect(
        await endpoints.goal.list(authed, entity.id!),
        isEmpty,
        reason: 'Nothing is saved until the person applies it.',
      );
      await endpoints.agent.applyProposal(
        authed,
        UuidValue.fromString(proposed['proposalId']! as String),
      );
      final goals = await endpoints.goal.list(authed, entity.id!);
      expect(goals.single.goal.title, 'See 10 countries');
      expect(goals.single.goal.envelopeId, isNotNull);

      final listed = jsonDecode(
        await registry.call(context, 'list_life_goals', {
          'entityId': entity.id.toString(),
        }),
      ) as Map<String, Object?>;
      expect(listed['goals'], hasLength(1));
    });
  });
}
