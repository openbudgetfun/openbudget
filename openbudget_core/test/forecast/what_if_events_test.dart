import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

// A made-up household: £2,500 in, £2,000 out, £48,000 cash, £10,000 held
// elsewhere and a £1,200 card balance paid at £100 a month at 0%.
const Baseline _baseline = Baseline(
  currencyCode: 'GBP',
  cashMinor: 4800000,
  monthlyIncomeMinor: 250000,
  spending: [
    SpendingLine(name: 'Rent', monthlyMinor: 120000, essential: true),
    SpendingLine(name: 'Eating out', monthlyMinor: 80000, essential: false),
  ],
  debts: [
    BaselineDebt(
      name: 'Card',
      balanceMinor: 120000,
      monthlyPaymentMinor: 10000,
    ),
  ],
  otherAssetsMinor: 1000000,
);

ScenarioForecast _forecast(List<WhatIfEvent> events, {int months = 24}) =>
    forecastScenarios(
      baseline: _baseline,
      scenarios: [WhatIfScenario(label: 'What if', events: events)],
      months: months,
    );

void main() {
  group('forecastScenarios', () {
    test("today's path saves the surplus and pays the card off", () {
      final forecast = _forecast(const [
        WhatIfEvent(
          label: 'Nothing',
          kind: WhatIfEventKind.oneOff,
          amountMinor: 0,
        ),
      ]);
      expect(forecast.monthlySurplusMinor, 40000);
      final today = forecast.today;
      expect(today.points, hasLength(25));
      expect(today.points.first.netWorthMinor, 4800000 + 1000000 - 120000);
      // 12 months of card payments, then the full £500 surplus.
      expect(today.points[12].debtMinor, 0);
      expect(today.points[12].cashMinor, 4800000 + 12 * 40000);
      expect(today.end.cashMinor, 4800000 + 12 * 40000 + 12 * 50000);
      expect(today.firstMonthCashBelowZero, isNull);
    });

    test('a windfall lands once, in its month', () {
      final forecast = _forecast(const [
        WhatIfEvent(
          label: 'Bonus',
          kind: WhatIfEventKind.oneOff,
          amountMinor: 500000,
          startMonth: 3,
        ),
      ]);
      final path = forecast.scenarios.single;
      expect(path.label, 'What if');
      expect(path.points[2].cashMinor, forecast.today.points[2].cashMinor);
      expect(
        path.points[3].cashMinor - forecast.today.points[3].cashMinor,
        500000,
      );
      expect(path.end.netWorthMinor - forecast.today.end.netWorthMinor, 500000);
    });

    test('a monthly change runs for its months only', () {
      final forecast = _forecast(const [
        WhatIfEvent(
          label: 'New car payment',
          kind: WhatIfEventKind.monthly,
          amountMinor: -30000,
          months: 10,
        ),
      ]);
      final gap =
          forecast.today.end.cashMinor -
          forecast.scenarios.single.end.cashMinor;
      expect(gap, 10 * 30000);
    });

    test('a cost larger than the surplus runs cash down to zero', () {
      final forecast = _forecast(const [
        WhatIfEvent(
          label: 'Big new cost',
          kind: WhatIfEventKind.monthly,
          amountMinor: -500000,
        ),
      ], months: 60);
      final path = forecast.scenarios.single;
      // £48,000 falls by £4,600 a month for the first year: month 11.
      expect(path.firstMonthCashBelowZero, 11);
      expect(path.lowestCashMinor, lessThan(0));
    });

    test('an investment leaves cash and compounds at its rate', () {
      final forecast = _forecast(const [
        WhatIfEvent(
          label: 'Index fund',
          kind: WhatIfEventKind.invest,
          amountMinor: 1000000,
          annualReturnBps: 500,
        ),
      ]);
      final path = forecast.scenarios.single;
      expect(
        forecast.today.points[1].cashMinor - path.points[1].cashMinor,
        1000000,
      );
      expect(path.points[1].investedMinor, 1000000);
      // Invested in month 1, so by month 13 it has grown a whole year.
      expect(path.points[13].investedMinor, 1050000);
      expect(
        path.end.netWorthMinor,
        greaterThan(forecast.today.end.netWorthMinor),
      );
    });

    test('monthly investing adds each month and grows', () {
      final forecast = _forecast(const [
        WhatIfEvent(
          label: 'Pension top-up',
          kind: WhatIfEventKind.investMonthly,
          amountMinor: 10000,
          months: 12,
        ),
      ]);
      final path = forecast.scenarios.single;
      expect(path.points[12].investedMinor, 120000);
      expect(path.end.investedMinor, 120000);
      expect(
        forecast.today.end.cashMinor - path.end.cashMinor,
        120000,
      );
    });

    test('limits are enforced', () {
      expect(
        () => _forecast(const [], months: 12),
        throwsArgumentError,
      );
      expect(
        () => _forecast(const [
          WhatIfEvent(
            label: 'x',
            kind: WhatIfEventKind.invest,
            amountMinor: -1,
          ),
        ]),
        throwsArgumentError,
      );
      expect(
        () => _forecast(const [
          WhatIfEvent(
            label: 'x',
            kind: WhatIfEventKind.oneOff,
            amountMinor: 1,
            startMonth: 25,
          ),
        ]),
        throwsArgumentError,
      );
      expect(
        () => _forecast(const [
          WhatIfEvent(
            label: 'x',
            kind: WhatIfEventKind.oneOff,
            amountMinor: 1,
          ),
        ], months: 601),
        throwsArgumentError,
      );
    });
  });
}
