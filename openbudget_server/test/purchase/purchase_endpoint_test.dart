import 'dart:convert';

import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/purchase/house_price_service.dart';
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
      '91000000-0000-4000-a000-${counter.toRadixString(16).padLeft(12, '0')}';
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

const String _hpiBody = '''
{
  "format": "linked-data-api",
  "result": {
    "primaryTopic": {
      "_about": "http://landregistry.data.gov.uk/data/ukhpi/region/north-west/month/2026-09",
      "averagePrice": 220123,
      "averagePriceFirstTimeBuyer": 181500,
      "percentageAnnualChange": 3.2,
      "refMonth": "2026-09",
      "refRegion": {
        "_about": "http://landregistry.data.gov.uk/id/region/north-west",
        "label": [{"_value": "North West", "_lang": "en"}]
      }
    }
  }
}
''';

void main() {
  group('HousePriceService', () {
    tearDown(() {
      HousePriceService.clientFactory = http.Client.new;
      HousePriceService.now = () => DateTime.now().toUtc();
      HousePriceService.clearCache();
    });

    test(
      'reads the latest published month in pence and basis points',
      () async {
        final asked = <String>[];
        HousePriceService.now = () => DateTime.utc(2026, 12, 6);
        HousePriceService.clientFactory = () => MockClient((request) async {
          asked.add(request.url.path);
          if (request.url.path.endsWith('2026-09.json')) {
            return http.Response(_hpiBody, 200);
          }
          return http.Response('', 404);
        });
        final view = await HousePriceService.latest('north-west');
        expect(asked, [
          '/data/ukhpi/region/north-west/month/2026-11.json',
          '/data/ukhpi/region/north-west/month/2026-10.json',
          '/data/ukhpi/region/north-west/month/2026-09.json',
        ]);
        expect(view.regionName, 'North West');
        expect(view.month, '2026-09');
        expect(view.averagePriceMinor, 22012300);
        expect(view.annualChangeBps, 320);
        expect(view.firstTimeBuyerAverageMinor, 18150000);

        // Cached for a day: no second request.
        asked.clear();
        await HousePriceService.latest('north-west');
        expect(asked, isEmpty);
      },
    );

    test('refuses anything that is not a region slug', () async {
      HousePriceService.clientFactory = () =>
          MockClient((_) async => fail('no request expected'));
      expect(
        () => HousePriceService.latest('../../etc/passwd'),
        throwsA(isA<ValidationException>()),
      );
      expect(
        () => HousePriceService.latest('north west'),
        throwsA(isA<ValidationException>()),
      );
    });

    test('says so when the index cannot be reached', () async {
      HousePriceService.clientFactory = () =>
          MockClient((_) async => http.Response('down', 503));
      expect(
        () => HousePriceService.latest('london'),
        throwsA(isA<HousePriceUnavailableException>()),
      );
    });
  });

  withServerpod('Given purchase plans', (sessionBuilder, endpoints) {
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
            authId: 'test-purchase-$userId',
          ),
        );
      HousePriceService.clearCache();
      HousePriceService.clientFactory = () =>
          MockClient((request) async => http.Response(_hpiBody, 200));
    });

    tearDown(() {
      HousePriceService.clientFactory = http.Client.new;
      HousePriceService.clearCache();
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

    HomePlanRequest fivePercent({int? rate}) => HomePlanRequest(
      priceMinor: 25000000,
      depositMinor: 1250000,
      termMonths: 300,
      initialRateBps: rate,
      initialMonths: 24,
      repayment: MortgageRepayment.repayment,
      buyerType: HomeBuyerType.firstTime,
      taxRegion: 'GB-ENG',
      marketRegion: 'north-west',
      legalFeesMinor: 150000,
      grossAnnualIncomeMinor: 4500000,
    );

    test('plans a 5% deposit home from the ledger', () async {
      final (entity, envelopes) = await household();
      final plan = await endpoints.purchase.planHome(
        authed,
        entity.id!,
        fivePercent(),
      );
      expect(plan.currencyCode, 'GBP');
      expect(plan.loanMinor, 23750000);
      expect(plan.ltvBandBps, 9500);
      expect(plan.rateIsTypical, isTrue);
      expect(plan.initialRateBps, 637);
      expect(plan.propertyTaxMinor, 0);
      expect(plan.upfrontCashMinor, 1250000 + 150000);
      expect(plan.marketTrend?.annualChangeBps, 320);
      expect(
        plan.growthCases.map((g) => g.annualGrowthBps),
        [-80, 320, 620],
      );
      // £237,500 against £45,000 is 5.28 times income.
      expect(plan.loanToIncomeHundredths, 528);
      final lti = plan.checks.firstWhere((c) => c.id == 'loan-to-income');
      expect(lti.status, 'notMet');
      final cash = plan.checks.firstWhere((c) => c.id == 'cash-for-upfront');
      expect(cash.status, 'met');
      expect(plan.whatIf.months, hasLength(61));
      expect(plan.whatIf.months.first.baselineCashMinor, 4800000);
      expect(plan.whatIf.months.first.scenarioCashMinor, 4800000 - 1400000);
      // £3,000 in, £2,000 out: £1,000 spare today.
      expect(plan.whatIf.surplusNowMinor, 100000);
      expect(
        plan.whatIf.surplusAfterMinor,
        100000 + 110000 - plan.monthlyOwningMinor,
      );
      if (plan.whatIf.shortfallMinor > 0) {
        expect(plan.whatIf.cuts.first.name, 'Eating out');
        expect(
          plan.whatIf.cuts.first.envelopeId,
          envelopes['Eating out']!.id,
        );
      }
      expect(plan.rentVsBuy, hasLength(10));
      expect(plan.disclaimerKey, 'gb');
      expect(plan.signposts.map((s) => s.id), contains('fca-mortgage-advice'));
      expect(plan.assumptions.join(' '), contains('market average'));
    });

    test('interest-only leaves the home unowned', () async {
      final (entity, _) = await household();
      final request = fivePercent(rate: 450).copyWith(
        repayment: MortgageRepayment.interestOnly,
      );
      final plan = await endpoints.purchase.planHome(
        authed,
        entity.id!,
        request,
      );
      expect(plan.rateIsTypical, isFalse);
      expect(plan.monthsToOwn, isNull);
      expect(plan.balanceAtEndMinor, 23750000);
      expect(plan.initialPaymentMinor, plan.interestOnlyPaymentMinor);
    });

    test(
      'a missing market trend falls back to flat growth and says so',
      () async {
        HousePriceService.clientFactory = () =>
            MockClient((_) async => http.Response('down', 503));
        final (entity, _) = await household();
        final plan = await endpoints.purchase.planHome(
          authed,
          entity.id!,
          fivePercent(),
        );
        expect(plan.marketTrend, isNull);
        expect(
          plan.growthCases
              .firstWhere((g) => g.id == 'expected')
              .annualGrowthBps,
          0,
        );
        expect(plan.whatIf.baselineNotes.join(' '), contains('0% a year'));
      },
    );

    test('refuses a plan for an entity the caller does not own', () async {
      final (entity, _) = await household();
      final stranger = _newUser(sessionBuilder);
      await _ensureAuthUser(sessionBuilder, stranger.userId);
      await expectLater(
        endpoints.purchase.planHome(
          stranger.session,
          entity.id!,
          fivePercent(),
        ),
        throwsA(isA<ForbiddenException>()),
      );
    });

    test('costs car options and weighs reasons by preferences', () async {
      final (entity, _) = await household();
      await endpoints.purchase.savePreference(
        authed,
        entity.id!,
        LifePreferenceTopic.enjoyment,
        'Driving at weekends gives me energy for the week',
        5,
      );
      final plan = await endpoints.purchase.planCar(
        authed,
        entity.id!,
        CarPlanRequest(
          options: [
            CarOptionInput(
              label: 'PCP',
              type: CarFinanceType.pcp,
              priceMinor: 2000000,
              depositMinor: 200000,
              aprBps: 990,
              termMonths: 48,
              finalPaymentMinor: 800000,
            ),
            CarOptionInput(
              label: 'Cash',
              type: CarFinanceType.cash,
              priceMinor: 2000000,
            ),
          ],
          used: false,
          horizonMonths: 48,
          insuranceMinor: 6000,
          fuelMinor: 10000,
          reasons: [
            PurchaseReasonInput(
              topic: LifePreferenceTopic.enjoyment,
              label: 'Weekend drives',
            ),
            PurchaseReasonInput(
              topic: LifePreferenceTopic.travel,
              label: 'Client visits',
              monthlyValueMinor: 20000,
              importance: 3,
            ),
          ],
          alternativeMonthlyCostMinor: 12000,
        ),
      );
      expect(plan.options, hasLength(2));
      expect(plan.options.first.monthlyPaymentMinor, 31915);
      expect(plan.options.first.valueByYear, hasLength(5));
      expect(plan.reasons.first.label, 'Weekend drives');
      expect(plan.reasons.first.importance, 5);
      expect(plan.reasons.first.fromPreference, isTrue);
      expect(plan.statedMonthlyValueMinor, 20000);
      expect(
        plan.options.last.extraOverAlternativeMinor,
        plan.options.last.netMonthlyCostMinor - 12000,
      );
      expect(plan.whatIfLabel, 'PCP');
      expect(plan.whatIf.months.first.scenarioCashMinor, 4800000 - 200000);
      expect(plan.signposts.map((s) => s.id), contains('moneyhelper-pcp'));
    });

    test('saves, lists, updates and deletes preferences', () async {
      final (entity, _) = await household();
      final saved = await endpoints.purchase.savePreference(
        authed,
        entity.id!,
        LifePreferenceTopic.family,
        'Near my parents',
        3,
      );
      await endpoints.purchase.savePreference(
        authed,
        entity.id!,
        LifePreferenceTopic.family,
        'Near my parents and my sister',
        4,
        id: saved.id,
      );
      final list = await endpoints.purchase.listPreferences(
        authed,
        entity.id!,
      );
      expect(list.single.statement, 'Near my parents and my sister');
      expect(list.single.importance, 4);
      await expectLater(
        endpoints.purchase.savePreference(
          authed,
          entity.id!,
          LifePreferenceTopic.family,
          'x',
          9,
        ),
        throwsA(isA<ValidationException>()),
      );
      await endpoints.purchase.deletePreference(
        authed,
        entity.id!,
        saved.id!,
      );
      expect(
        await endpoints.purchase.listPreferences(authed, entity.id!),
        isEmpty,
      );
    });

    test('the guide plans with guardrails and proposes a preference', () async {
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
          'plan_home_purchase',
          'plan_car_purchase',
          'get_house_price_trend',
          'list_preferences',
          'propose_remember_preference',
        ]),
      );
      expect(
        [
          for (final tool in registry.definitions(canPropose: false))
            (tool['function']! as Map)['name'],
        ],
        isNot(contains('propose_remember_preference')),
      );

      final home = jsonDecode(
        await registry.call(context, 'plan_home_purchase', {
          'entityId': entity.id.toString(),
          'priceMinor': 25000000,
          'depositMinor': 1250000,
          'termMonths': 300,
          'initialMonths': 24,
          'repayment': 'repayment',
          'buyerType': 'firstTime',
          'taxRegion': 'GB-ENG',
        }),
      ) as Map<String, Object?>;
      expect(home.containsKey('error'), isFalse, reason: '$home');
      expect(home['disclaimerKey'], 'gb');
      expect(home['assumptions'], isNotEmpty);
      expect(home['signposts'], isNotEmpty);
      final months = (home['whatIf']! as Map)['months']! as List;
      expect(months, hasLength(6));

      final proposed = jsonDecode(
        await registry.call(context, 'propose_remember_preference', {
          'entityId': entity.id.toString(),
          'topic': 'travel',
          'statement': 'I visit clients outside the city every week',
          'importance': 4,
        }),
      ) as Map<String, Object?>;
      expect(proposed['status'], 'pending');
      expect(
        await endpoints.purchase.listPreferences(authed, entity.id!),
        isEmpty,
        reason: 'Nothing is saved until the person applies it.',
      );
      await endpoints.agent.applyProposal(
        authed,
        UuidValue.fromString(proposed['proposalId']! as String),
      );
      final saved = await endpoints.purchase.listPreferences(
        authed,
        entity.id!,
      );
      expect(saved.single.topic, LifePreferenceTopic.travel);
      expect(saved.single.importance, 4);
    });
  });
}
