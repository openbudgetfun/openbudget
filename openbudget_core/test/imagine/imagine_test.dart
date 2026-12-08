import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

Baseline _baseline({int cash = 4800000, int income = 300000}) => Baseline(
  currencyCode: 'GBP',
  cashMinor: cash,
  monthlyIncomeMinor: income,
  spending: const [
    SpendingLine(name: 'Rent', monthlyMinor: 120000, essential: true),
    SpendingLine(name: 'Groceries', monthlyMinor: 40000, essential: true),
    SpendingLine(name: 'Eating out', monthlyMinor: 30000, essential: false),
    SpendingLine(name: 'Holidays', monthlyMinor: 20000, essential: false),
  ],
);

TakeHome _gb(int gross, {WorkKind work = WorkKind.employed}) =>
    estimateTakeHome(
      countryCode: 'GB',
      grossAnnualMinor: gross,
      taxYear: 2026,
      work: work,
    );

int? _identity(int amount, String code) => amount;

ImaginedFuture _imagine(
  List<ImaginedChange> changes, {
  int? gross,
  int years = 10,
  int cash = 4800000,
}) => imagineFuture(
  ImaginedFutureInput(
    baseline: _baseline(cash: cash),
    countryCode: 'GB',
    taxYear: 2026,
    changes: changes,
    currentGrossAnnualMinor: gross,
    years: years,
  ),
);

void main() {
  group('take-home pay', () {
    test('takes income tax and Class 1 from a £50,000 salary', () {
      final pay = _gb(5000000);
      expect(pay.taxMinor, 748600);
      expect(pay.contributionsMinor, 299440);
      expect(pay.netAnnualMinor, 3951960);
      expect(pay.taxYearLabel, '2026/27');
      expect(pay.marginalRateBps, 2800);
    });

    test('loses the personal allowance on a million', () {
      final pay = _gb(100000000);
      expect(pay.taxMinor, 43620300);
      expect(pay.contributionsMinor, 2201060);
      expect(pay.netAnnualMinor, 54178640);
      expect(pay.effectiveRateBps, 4582);
      expect(pay.marginalRateBps, 4700);
    });

    test('charges Class 4 to the self-employed', () {
      final pay = _gb(5000000, work: WorkKind.selfEmployed);
      expect(pay.contributionsMinor, 224580);
      expect(
        pay.lines.map((l) => l.label),
        contains('National Insurance (Class 4)'),
      );
    });

    test('uses Scottish bands when asked', () {
      final rest = _gb(5000000);
      final scottish = estimateTakeHome(
        countryCode: 'GB',
        grossAnnualMinor: 5000000,
        taxYear: 2026,
        scottish: true,
      );
      expect(scottish.taxMinor, greaterThan(rest.taxMinor));
    });

    test('carries the last known rules into later years and says so', () {
      final later = estimateTakeHome(
        countryCode: 'GB',
        grossAnnualMinor: 5000000,
        taxYear: 2031,
      );
      expect(later.netAnnualMinor, _gb(5000000).netAnnualMinor);
      expect(later.notes.first, contains('later years may change'));
    });

    test(r'takes federal tax and FICA from $100,000', () {
      final pay = estimateTakeHome(
        countryCode: 'US',
        grossAnnualMinor: 10000000,
        taxYear: 2026,
      );
      expect(pay.taxMinor, 1317000);
      expect(pay.contributionsMinor, 765000);
      expect(pay.netAnnualMinor, 7918000);
      expect(pay.notes.join(' '), contains('State and local'));
    });

    test('charges self-employment tax and halves it for income tax', () {
      final pay = estimateTakeHome(
        countryCode: 'US',
        grossAnnualMinor: 10000000,
        taxYear: 2026,
        work: WorkKind.selfEmployed,
      );
      // 92.35% of 100,000 at 15.3%.
      expect(pay.contributionsMinor, 1412955);
      expect(pay.taxMinor, lessThan(1317000));
    });

    test('takes German tax and capped social insurance', () {
      final pay = estimateTakeHome(
        countryCode: 'DE',
        grossAnnualMinor: 6000000,
        taxYear: 2026,
      );
      // Pension 9.3%, health 8.75%, care 2.4%, unemployment 1.3%.
      expect(pay.contributionsMinor, 558000 + 525000 + 144000 + 78000);
      expect(pay.taxMinor, greaterThan(800000));
      expect(pay.taxMinor, lessThan(1000000));

      final high = estimateTakeHome(
        countryCode: 'DE',
        grossAnnualMinor: 30000000,
        taxYear: 2026,
      );
      expect(
        high.contributionsMinor,
        943020 + 131820 + 610312 + 167400,
      );
      expect(high.lines.map((l) => l.label), contains('Solidarity surcharge'));
    });

    test('takes the 8% pension before Nigerian bands', () {
      final pay = estimateTakeHome(
        countryCode: 'NG',
        grossAnnualMinor: 1000000000,
        taxYear: 2026,
      );
      expect(pay.contributionsMinor, 80000000);
      // 9.2m taxable: 2.2m at 15% and 6.2m at 18%.
      expect(pay.taxMinor, 33000000 + 111600000);
    });

    test('leaves pay untaxed where there are no rules', () {
      final pay = estimateTakeHome(
        countryCode: 'FR',
        grossAnnualMinor: 5000000,
        taxYear: 2026,
      );
      expect(pay.supported, isFalse);
      expect(pay.netAnnualMinor, 5000000);
    });

    test('works pay back from take-home', () {
      for (final gross in [2000000, 5000000, 12000000, 100000000]) {
        final net = _gb(gross).netAnnualMinor;
        final back = grossForTakeHome(
          countryCode: 'GB',
          netAnnualMinor: net,
          taxYear: 2026,
        );
        expect(back, gross, reason: 'gross $gross');
      }
      expect(
        grossForTakeHome(
          countryCode: 'FR',
          netAnnualMinor: 500000,
          taxYear: 2026,
        ),
        500000,
      );
    });
  });

  group('imagined future', () {
    test('keeps today when nothing changes', () {
      final future = _imagine(const []);
      expect(future.takeHomeImaginedMonthlyMinor, 300000);
      expect(future.leftOverTodayMinor, 90000);
      expect(future.leftOverImaginedMinor, 90000);
      expect(future.years, hasLength(11));
      expect(future.years.last.imaginedCashMinor, 4800000 + 90000 * 120);
      expect(future.grossEstimated, isTrue);
    });

    test('earning a million shows the tax and the whole month', () {
      final future = _imagine(const [
        ImaginedChange(
          kind: ImaginedChangeKind.salary,
          label: 'A million',
          amountMinor: 100000000,
        ),
      ], gross: 5000000);
      expect(future.takeHomeImagined.netAnnualMinor, 54178640);
      expect(
        future.takeHomeImaginedMonthlyMinor,
        54178640 ~/ 12 + future.otherIncomeMonthlyMinor,
      );
      final pay = future.budget.firstWhere(
        (l) => l.section == ImaginedSection.pay,
      );
      expect(pay.imaginedMinor, 100000000 ~/ 12);
      expect(
        future.budget.where((l) => l.section == ImaginedSection.deduction),
        hasLength(2),
      );
      expect(
        future.years.last.imaginedNetWorthMinor,
        greaterThan(future.years.last.todayNetWorthMinor),
      );
    });

    test('starts a raise in its month', () {
      final future = _imagine(const [
        ImaginedChange(
          kind: ImaginedChangeKind.raise,
          label: 'Raise',
          bps: 1000,
          startMonth: 3,
        ),
      ]);
      expect(future.budgetMonth, 4);
      expect(future.takeHomeImaginedMonthlyMinor, greaterThan(300000));
      // The first three months match today.
      expect(
        future.years[1].imaginedCashMinor,
        greaterThan(future.years[1].todayCashMinor),
      );
    });

    test('a year off draws on savings and can run short', () {
      final future = _imagine(const [
        ImaginedChange(
          kind: ImaginedChangeKind.pause,
          label: 'Year off',
          months: 12,
        ),
      ], cash: 500000);
      expect(future.firstMonthCashBelowZero, isNotNull);
      expect(future.years[1].imaginedCashMinor, lessThan(0));
    });

    test('keeps needs together before wants, whatever the ledger order', () {
      final future = imagineFuture(
        const ImaginedFutureInput(
          baseline: Baseline(
            currencyCode: 'GBP',
            cashMinor: 4800000,
            monthlyIncomeMinor: 300000,
            spending: [
              SpendingLine(name: 'Rent', monthlyMinor: 120000, essential: true),
              SpendingLine(
                name: 'Eating out',
                monthlyMinor: 30000,
                essential: false,
              ),
              SpendingLine(name: 'Energy', monthlyMinor: 9000, essential: true),
            ],
          ),
          countryCode: 'GB',
          taxYear: 2026,
          changes: [],
        ),
      );
      final spending = future.budget
          .where(
            (l) =>
                l.section == ImaginedSection.needs ||
                l.section == ImaginedSection.wants,
          )
          .map((l) => l.label);
      expect(spending, ['Rent', 'Energy', 'Eating out']);
    });

    test('shows no other money in when pay is worked back from income', () {
      final future = _imagine(const [
        ImaginedChange(
          kind: ImaginedChangeKind.newCost,
          label: 'Car',
          amountMinor: 30000,
        ),
      ]);
      expect(
        future.budget.where((l) => l.section == ImaginedSection.otherIncome),
        isEmpty,
      );
    });

    test('a lifestyle change scales only the wants', () {
      final future = _imagine(const [
        ImaginedChange(
          kind: ImaginedChangeKind.lifestyle,
          label: 'Spend more',
          bps: 5000,
        ),
      ]);
      final rent = future.budget.firstWhere((l) => l.label == 'Rent');
      final eating = future.budget.firstWhere((l) => l.label == 'Eating out');
      expect(rent.imaginedMinor, rent.todayMinor);
      expect(eating.imaginedMinor, 45000);
    });

    test('says when a big cost is met and the pay it needs in time', () {
      final future = _imagine(const [
        ImaginedChange(
          kind: ImaginedChangeKind.bigCost,
          label: 'my house',
          amountMinor: 30000000,
          months: 120,
          keepsValue: true,
        ),
      ], gross: 4000000);
      final outcome = future.bigCosts.single;
      // £90 a month spare would take decades.
      expect(outcome.monthOnTodaysPath, isNotNull);
      expect(outcome.monthOnTodaysPath, greaterThan(120));
      // £300k + 3 months of needs (£4,800) less £48k cash, over 120 months.
      expect(
        outcome.monthlySavingNeededMinor,
        (30000000 + 480000 - 4800000 + 119) ~/ 120,
      );
      expect(outcome.grossAnnualNeededMinor, greaterThan(4000000));
      final saving = future.budget.firstWhere(
        (l) => l.section == ImaginedSection.saving,
      );
      expect(saving.imaginedMinor, outcome.monthlySavingNeededMinor);
    });

    test('pays for a big cost on the imagined path and keeps its value', () {
      final future = _imagine(const [
        ImaginedChange(
          kind: ImaginedChangeKind.salary,
          label: 'A million',
          amountMinor: 100000000,
        ),
        ImaginedChange(
          kind: ImaginedChangeKind.bigCost,
          label: 'my house',
          amountMinor: 30000000,
          months: 120,
          keepsValue: true,
        ),
      ], gross: 5000000);
      final outcome = future.bigCosts.single;
      expect(outcome.monthOnImaginedPath, lessThan(12));
      final year1 = future.years[1];
      expect(year1.imaginedNetWorthMinor, greaterThan(year1.imaginedCashMinor));
    });
  });

  group('ideas', () {
    test('every idea turns its defaults into changes', () {
      for (final idea in imagineIdeas) {
        final changes = changesForIdea(
          idea,
          const {},
          convert: _identity,
          jobChoices: jobChoicesFor('GB'),
        );
        expect(changes, isNotEmpty, reason: idea.id);
        for (final id in idea.sourceIds) {
          expect(imagineSources, contains(id), reason: id);
        }
      }
    });

    test('a footballer in League Two earns the reported weekly average', () {
      final changes = changesForIdea(
        imagineIdeasById['footballer']!,
        const {'level': 2},
        convert: _identity,
      );
      expect(changes.single.amountMinor, 2000 * 52 * 100);
    });

    test('a self-built house adds the plot and the buffer', () {
      final changes = changesForIdea(
        imagineIdeasById['buildHouse']!,
        const {'area': 100, 'route': 1, 'plot': 10000000, 'buffer': 1000},
        convert: _identity,
      );
      // 100 m² at £1,900 plus a £100,000 plot, plus 10%.
      expect(changes.single.amountMinor, 31900000);
      expect(changes.single.keepsValue, isTrue);
    });

    test("a city converts Telosa's dollars", () {
      final changes = changesForIdea(
        imagineIdeasById['buildCity']!,
        const {'residents': 1000},
        convert: (amount, code) => code == 'USD' ? amount * 8 ~/ 10 : null,
      );
      expect(changes.single.amountMinor, 8000000 * 8 ~/ 10 * 1000);
    });

    test('a missing rate is a clear error', () {
      expect(
        () => changesForIdea(
          imagineIdeasById['buildCity']!,
          const {},
          convert: (_, _) => null,
        ),
        throwsA(isA<ImagineIdeaException>()),
      );
    });

    test('a four-day week is four fifths of pay', () {
      final changes = changesForIdea(
        imagineIdeasById['fourDayWeek']!,
        const {},
        convert: _identity,
      );
      expect(changes.single.bps, -2000);
    });
  });
}
