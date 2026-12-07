import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

Baseline _baseline({
  int cash = 4800000,
  int income = 300000,
  List<SpendingLine>? spending,
  List<BaselineDebt> debts = const [],
}) => Baseline(
  currencyCode: 'GBP',
  cashMinor: cash,
  monthlyIncomeMinor: income,
  spending:
      spending ??
      const [
        SpendingLine(name: 'Rent', monthlyMinor: 120000, essential: true),
        SpendingLine(name: 'Groceries', monthlyMinor: 40000, essential: true),
        SpendingLine(name: 'Eating out', monthlyMinor: 30000, essential: false),
        SpendingLine(name: 'Holidays', monthlyMinor: 20000, essential: false),
        SpendingLine(name: 'Streaming', monthlyMinor: 4000, essential: false),
      ],
  debts: debts,
);

void main() {
  group('monthly saving', () {
    test('splits the rest evenly and rounds up when nothing grows', () {
      expect(
        monthlySavingNeededMinor(remainingMinor: 1000001, months: 10),
        100001,
      );
      expect(monthlySavingNeededMinor(remainingMinor: 0, months: 10), 0);
    });

    test('needs less each month when savings grow', () {
      final flat = monthlySavingNeededMinor(
        remainingMinor: 100000000,
        months: 120,
      );
      final grown = monthlySavingNeededMinor(
        remainingMinor: 100000000,
        months: 120,
        growthBps: 500,
      );
      expect(grown, lessThan(flat));
      // Paying the grown amount for 120 months reaches the target.
      expect(
        futureValueMinor(
          startMinor: 0,
          monthlyMinor: grown,
          months: 120,
          growthBps: 500,
        ),
        greaterThanOrEqualTo(100000000 - 1),
      );
    });

    test('counts the months a pace takes', () {
      expect(
        monthsToReach(targetMinor: 120000, startMinor: 0, monthlyMinor: 10000),
        12,
      );
      expect(
        monthsToReach(targetMinor: 120000, startMinor: 0, monthlyMinor: 0),
        isNull,
      );
      expect(
        monthsToReach(targetMinor: 100, startMinor: 200, monthlyMinor: 0),
        0,
      );
    });
  });

  group('targets from templates', () {
    test('travel multiplies trips by the cost of one', () {
      final target = goalTargetFromAnswers(GoalKind.travel, {
        'trips': 10,
        'costPerTrip': 80000,
      });
      expect(target.targetMinor, 800000);
    });

    test('travel uses the default of ten trips', () {
      final target = goalTargetFromAnswers(GoalKind.travel, {
        'costPerTrip': 50000,
      });
      expect(target.targetMinor, 500000);
    });

    test('a home needs the deposit share and the costs', () {
      final target = goalTargetFromAnswers(GoalKind.firstHome, {
        'price': 25000000,
        'costs': 500000,
      });
      // 10% default deposit.
      expect(target.targetMinor, 2500000 + 500000);
      final parents = goalTargetFromAnswers(GoalKind.homeForFamily, {
        'price': 20000000,
      });
      // 25% default deposit, no costs given.
      expect(parents.targetMinor, 5000000);
    });

    test('a safety net is months of bills and needs', () {
      final target = goalTargetFromAnswers(
        GoalKind.emergencyFund,
        const {},
        essentialsMonthlyMinor: 160000,
      );
      expect(target.targetMinor, 480000);
      expect(
        () => goalTargetFromAnswers(GoalKind.emergencyFund, const {}),
        throwsA(isA<GoalInputException>()),
      );
    });

    test('a missing figure says which one', () {
      expect(
        () => goalTargetFromAnswers(GoalKind.savingsTarget, const {}),
        throwsA(
          isA<GoalInputException>().having(
            (e) => e.message,
            'message',
            contains('How much you want'),
          ),
        ),
      );
    });

    test('every built-in kind has a template', () {
      for (final kind in GoalKind.values) {
        expect(goalTemplate(kind).kind, kind);
      }
    });
  });

  group('plan', () {
    test('is on track when spare money covers the monthly saving', () {
      // Spare: 300,000 - 214,000 = 86,000 a month.
      final plan = planGoal(
        targetMinor: 600000,
        months: 12,
        baseline: _baseline(),
      );
      expect(plan.monthlyNeededMinor, 50000);
      expect(plan.surplusNowMinor, 86000);
      expect(plan.pace, GoalPace.onTrack);
      expect(plan.adjustments, isEmpty);
      expect(plan.monthsAtCurrentPace, 7);
    });

    test('trims what the person does not enjoy first', () {
      // Needs 100,000 a month; 86,000 spare; gap 14,000.
      final plan = planGoal(
        targetMinor: 1200000,
        months: 12,
        baseline: _baseline(),
        enjoyed: {'holidays'},
      );
      expect(plan.gapMinor, 14000);
      expect(plan.pace, GoalPace.needsTrims);
      expect(plan.incomeNeededMinor, 0);
      expect(plan.trimsMinor, 14000);
      final names = plan.adjustments.map((a) => a.line.name).toList();
      expect(names, isNot(contains('Holidays')));
      // Bills and needs are never trimmed.
      expect(names, isNot(contains('Rent')));
      expect(names, isNot(contains('Groceries')));
      // Eating out gives at most half.
      final eating = plan.adjustments.firstWhere(
        (a) => a.line.name == 'Eating out',
      );
      expect(eating.trimMinor, lessThanOrEqualTo(15000));
    });

    test('asks enjoyed lines last and only for a tenth', () {
      final plan = planGoal(
        targetMinor: 1800000,
        months: 12,
        baseline: _baseline(),
        enjoyed: {'Holidays'},
      );
      final holidays = plan.adjustments.firstWhere(
        (a) => a.line.name == 'Holidays',
      );
      expect(holidays.enjoyed, isTrue);
      expect(holidays.trimMinor, 2000);
      expect(plan.pace, GoalPace.needsIncome);
      expect(plan.incomeNeededMinor, greaterThan(0));
      expect(
        plan.trimsMinor + plan.incomeNeededMinor,
        greaterThanOrEqualTo(plan.gapMinor),
      );
    });

    test('a million in ten years needs income, said plainly', () {
      final plan = planGoal(
        targetMinor: 100000000,
        months: 120,
        baseline: _baseline(),
      );
      expect(plan.monthlyNeededMinor, 833334);
      expect(plan.pace, GoalPace.needsIncome);
      expect(plan.incomeNeededMinor, greaterThan(700000));
    });

    test('a goal already saved for is reached', () {
      final plan = planGoal(
        targetMinor: 100000,
        months: 12,
        baseline: _baseline(),
        savedMinor: 150000,
      );
      expect(plan.pace, GoalPace.reached);
      expect(plan.monthlyNeededMinor, 0);
      expect(plan.monthsAtCurrentPace, 0);
    });

    test('investing illustrates at 2, 5 and 8 percent', () {
      final plan = planGoal(
        targetMinor: 1200000,
        months: 60,
        baseline: _baseline(),
        illustrate: true,
      );
      expect(plan.illustrations.map((i) => i.rateBps), [200, 500, 800]);
      final values = plan.illustrations.map((i) => i.valueMinor).toList();
      expect(values[0], lessThan(values[1]));
      expect(values[1], lessThan(values[2]));
      expect(values[0], greaterThan(1200000 - 1));
    });

    test('debt payments come out of spare money', () {
      final plan = planGoal(
        targetMinor: 600000,
        months: 12,
        baseline: _baseline(
          debts: const [
            BaselineDebt(
              name: 'Card',
              balanceMinor: 100000,
              monthlyPaymentMinor: 50000,
            ),
          ],
        ),
      );
      expect(plan.surplusNowMinor, 36000);
      expect(plan.gapMinor, 14000);
    });
  });

  group('suggestions from habits', () {
    test('a thin safety net comes first', () {
      final suggestions = suggestGoals(_baseline(cash: 100000));
      expect(suggestions.first.kind, GoalKind.emergencyFund);
      expect(suggestions.first.sentence, contains('less than a month'));
    });

    test('travel and rent spending point to travel and a first home', () {
      final kinds = suggestGoals(_baseline()).map((s) => s.kind).toList();
      expect(kinds, containsAll([GoalKind.travel, GoalKind.firstHome]));
      expect(kinds, isNot(contains(GoalKind.emergencyFund)));
    });

    test('investing is suggested only with a net, spare money and no debt', () {
      expect(
        suggestGoals(_baseline()).map((s) => s.kind),
        contains(GoalKind.invest),
      );
      expect(
        suggestGoals(
          _baseline(
            debts: const [
              BaselineDebt(
                name: 'Card',
                balanceMinor: 100000,
                monthlyPaymentMinor: 5000,
              ),
            ],
          ),
        ).map((s) => s.kind),
        isNot(contains(GoalKind.invest)),
      );
    });

    test('a travel card is not travel', () {
      final kinds = suggestGoals(
        _baseline(
          spending: const [
            SpendingLine(
              name: 'Travel card',
              monthlyMinor: 15000,
              essential: true,
            ),
          ],
        ),
      ).map((s) => s.kind);
      expect(kinds, isNot(contains(GoalKind.travel)));
    });

    test('leaves out goals already set', () {
      final kinds = suggestGoals(
        _baseline(),
        existing: {GoalKind.travel},
      ).map((s) => s.kind);
      expect(kinds, isNot(contains(GoalKind.travel)));
    });
  });

  group('income ideas', () {
    test('every idea cites sources that exist', () {
      for (final idea in incomeIdeas) {
        expect(idea.sourceIds, isNotEmpty, reason: idea.id);
        for (final id in idea.sourceIds) {
          expect(goalSources, contains(id), reason: '${idea.id} cites $id');
        }
        expect(idea.question, endsWith('?'));
        expect(idea.questionKey, 'income.${idea.id}');
      }
    });

    test('ids are unique', () {
      final ids = incomeIdeas.map((i) => i.id).toSet();
      expect(ids.length, incomeIdeas.length);
    });

    test('ranks yes first and no last', () {
      final ranked = rankIncomeIdeas({'streaming': true, 'pay-review': false});
      expect(ranked.first.idea.id, 'streaming');
      expect(ranked.first.enjoys, isTrue);
      expect(ranked.last.idea.id, 'pay-review');
      expect(ranked.last.enjoys, isFalse);
      expect(ranked.length, incomeIdeas.length);
    });

    test('UK figures are only told to UK budgets', () {
      for (final idea in incomeIdeas) {
        for (final text in [idea.earningsFor('US'), idea.watchOut]) {
          expect(text, isNot(matches(RegExp('£|HMRC|ONS'))), reason: idea.id);
        }
        expect(idea.earningsFor('gb'), idea.ukEarnings ?? idea.earnings);
      }
      final review = incomeIdeas.firstWhere((i) => i.id == 'pay-review');
      expect(review.earningsFor('GB'), contains('£40,911'));
      expect(review.earningsFor('NG'), isNot(contains('£')));
    });

    test('UK and US sources are only shown in their country', () {
      expect(goalSources['ons-ashe-2026']!.appliesTo('GB'), isTrue);
      expect(goalSources['ons-ashe-2026']!.appliesTo('us'), isFalse);
      expect(goalSources['bls-oews-2025']!.appliesTo('US'), isTrue);
      expect(goalSources['bls-oews-2025']!.appliesTo('GB'), isFalse);
      expect(goalSources['twitch-monetization-2026']!.appliesTo('DE'), isTrue);
      expect(goalSources['fca-projection-rates']!.appliesTo('NG'), isTrue);
    });

    test('creator ideas say most creators earn little', () {
      for (final id in ['streaming', 'video']) {
        final idea = incomeIdeas.firstWhere((i) => i.id == id);
        expect(idea.earnings, contains(r'$10,000'));
        expect(idea.sourceIds, contains('creatoriq-2026'));
      }
    });
  });

  group('pay benchmarks', () {
    test('the UK has nine occupation groups and nineteen industries', () {
      expect(payBenchmarksFor('GB', group: PayGroup.occupation), hasLength(9));
      expect(payBenchmarksFor('gb', group: PayGroup.industry), hasLength(19));
    });

    test('US figures annualise the hourly median by 2,080 hours', () {
      final all = payBenchmark('us.occupation.all')!;
      expect(all.hourlyMinor, 2451);
      expect(all.medianAnnualMinor, 2451 * 2080);
      expect(all.currencyCode, 'USD');
    });

    test('every benchmark cites a known source and a currency', () {
      for (final benchmark in payBenchmarks) {
        expect(goalSources, contains(benchmark.sourceId));
        expect(benchmark.medianAnnualMinor, greaterThan(0));
        expect(benchmark.currencyCode, hasLength(3));
      }
    });

    test('secondary figures are marked so', () {
      expect(goalSources['ons-ashe-2026-tables']!.grade, SourceGrade.secondary);
    });

    test('the gap to the median is positive below it', () {
      final professional = payBenchmark('gb.occupation.professional')!;
      expect(payGapToMedianMinor(professional, 4500000), 568300);
    });
  });
}
