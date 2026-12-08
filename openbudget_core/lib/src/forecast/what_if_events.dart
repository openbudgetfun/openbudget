import 'dart:math' as math;

import 'package:meta/meta.dart';
import 'package:openbudget_core/src/purchase/what_if.dart';

/// What kind of change a what-if event makes.
enum WhatIfEventKind {
  /// Money in or out once, such as a windfall, a bonus or a big bill.
  oneOff,

  /// Money in or out every month for a while, such as a raise, a new cost
  /// or a side income.
  monthly,

  /// Cash moved once into an investment that grows at an assumed rate.
  invest,

  /// Cash moved into an investment every month for a while.
  investMonthly,
}

/// One change to the household's money in a what-if scenario.
@immutable
final class WhatIfEvent {
  const WhatIfEvent({
    required this.label,
    required this.kind,
    required this.amountMinor,
    this.startMonth = 1,
    this.months,
    this.annualReturnBps = 0,
  });

  final String label;
  final WhatIfEventKind kind;

  /// For [WhatIfEventKind.oneOff] and [WhatIfEventKind.monthly]: positive
  /// is money in, negative is money out. For the invest kinds: the amount
  /// moved from cash into the investment, always positive.
  final int amountMinor;

  /// The month it happens, or starts, counting from 1 for next month.
  final int startMonth;

  /// How many months a monthly event lasts. Null runs it to the end.
  final int? months;

  /// The yearly return assumed for an investment, in basis points. It may
  /// be negative. Ignored for other kinds.
  final int annualReturnBps;

  bool get invests =>
      kind == WhatIfEventKind.invest || kind == WhatIfEventKind.investMonthly;

  bool get repeats =>
      kind == WhatIfEventKind.monthly || kind == WhatIfEventKind.investMonthly;

  /// Whether the event moves money in [month].
  bool activeIn(int month) {
    if (month < startMonth) return false;
    if (!repeats) return month == startMonth;
    final length = months;
    return length == null || month < startMonth + length;
  }
}

/// A named set of events to compare with today's path.
@immutable
final class WhatIfScenario {
  const WhatIfScenario({required this.label, required this.events});

  final String label;
  final List<WhatIfEvent> events;
}

/// One month of a forecast path.
@immutable
final class ForecastPoint {
  const ForecastPoint({
    required this.month,
    required this.cashMinor,
    required this.investedMinor,
    required this.debtMinor,
    required this.netWorthMinor,
  });

  /// From 0, today.
  final int month;
  final int cashMinor;

  /// What the scenario's investments are worth.
  final int investedMinor;

  /// Baseline debts still owed.
  final int debtMinor;

  /// Cash, investments and other assets, less debts.
  final int netWorthMinor;
}

/// Today's path or a scenario's, month by month.
@immutable
final class ForecastPath {
  const ForecastPath({required this.label, required this.points});

  final String label;
  final List<ForecastPoint> points;

  ForecastPoint get end => points.last;

  /// The first month cash goes below zero, or null.
  int? get firstMonthCashBelowZero {
    for (final point in points) {
      if (point.cashMinor < 0) return point.month;
    }
    return null;
  }

  /// The lowest cash balance along the path.
  int get lowestCashMinor => points.fold(
    points.first.cashMinor,
    (low, p) => math.min(low, p.cashMinor),
  );
}

/// Today's path and every scenario's, over the same months.
@immutable
final class ScenarioForecast {
  const ScenarioForecast({
    required this.currencyCode,
    required this.months,
    required this.monthlySurplusMinor,
    required this.today,
    required this.scenarios,
  });

  final String currencyCode;
  final int months;

  /// Income less spending and debt payments today.
  final int monthlySurplusMinor;

  final ForecastPath today;
  final List<ForecastPath> scenarios;
}

/// Limits that keep a forecast small enough to compute and show.
abstract final class WhatIfLimits {
  static const int maxMonths = 600;
  static const int maxScenarios = 4;
  static const int maxEvents = 12;

  /// About £/€/$100 billion in minor units: far beyond any household and
  /// still exact in a double.
  static const int maxAmountMinor = 10000000000000;
  static const int maxReturnBps = 5000;
}

/// Projects today's path and each scenario's for [months] months from
/// [baseline]: the same income, spending and debt payments every month,
/// plus each scenario's events. Investments grow monthly at their assumed
/// yearly rate. Cash earns nothing and inflation is left out, so the
/// paths compare choices rather than predict balances.
///
/// Throws [ArgumentError] when a limit in [WhatIfLimits] is broken.
ScenarioForecast forecastScenarios({
  required Baseline baseline,
  required List<WhatIfScenario> scenarios,
  int months = 60,
}) {
  if (months < 1 || months > WhatIfLimits.maxMonths) {
    throw ArgumentError.value(months, 'months', 'must be 1 to 600');
  }
  if (scenarios.isEmpty || scenarios.length > WhatIfLimits.maxScenarios) {
    throw ArgumentError.value(
      scenarios.length,
      'scenarios',
      'must be 1 to ${WhatIfLimits.maxScenarios}',
    );
  }
  for (final scenario in scenarios) {
    if (scenario.events.isEmpty ||
        scenario.events.length > WhatIfLimits.maxEvents) {
      throw ArgumentError.value(
        scenario.events.length,
        'events',
        'each scenario needs 1 to ${WhatIfLimits.maxEvents} events',
      );
    }
    for (final event in scenario.events) {
      _check(event, months);
    }
  }

  final debtPayments = baseline.debts
      .where((d) => d.balanceMinor > 0)
      .fold(0, (sum, d) => sum + d.monthlyPaymentMinor);
  return ScenarioForecast(
    currencyCode: baseline.currencyCode,
    months: months,
    monthlySurplusMinor:
        baseline.monthlyIncomeMinor -
        baseline.monthlySpendingMinor -
        debtPayments,
    today: _run(baseline, 'Today', const [], months),
    scenarios: [
      for (final scenario in scenarios)
        _run(baseline, scenario.label, scenario.events, months),
    ],
  );
}

void _check(WhatIfEvent event, int months) {
  final amount = event.amountMinor;
  if (amount.abs() > WhatIfLimits.maxAmountMinor) {
    throw ArgumentError.value(amount, 'amountMinor', 'is too large');
  }
  if (event.invests && amount <= 0) {
    throw ArgumentError.value(
      amount,
      'amountMinor',
      'an investment moves a positive amount',
    );
  }
  if (event.startMonth < 1 || event.startMonth > months) {
    throw ArgumentError.value(
      event.startMonth,
      'startMonth',
      'must be 1 to $months',
    );
  }
  final length = event.months;
  if (length != null && (length < 1 || length > WhatIfLimits.maxMonths)) {
    throw ArgumentError.value(length, 'months', 'must be 1 to 600');
  }
  if (event.annualReturnBps.abs() > WhatIfLimits.maxReturnBps) {
    throw ArgumentError.value(
      event.annualReturnBps,
      'annualReturnBps',
      'must be between -5000 and 5000',
    );
  }
}

ForecastPath _run(
  Baseline baseline,
  String label,
  List<WhatIfEvent> events,
  int months,
) {
  var cash = baseline.cashMinor;
  final balances = [for (final d in baseline.debts) d.balanceMinor];
  // One pot per investing event, so each grows at its own rate.
  final pots = List<double>.filled(events.length, 0);
  final monthlyRates = [
    for (final event in events)
      math.pow(1 + event.annualReturnBps / 10000, 1 / 12).toDouble() - 1,
  ];

  int debt() => balances.fold(0, (a, b) => a + b);
  int invested() => pots.fold(0, (sum, pot) => sum + pot.round());
  ForecastPoint point(int month) {
    final owed = debt();
    final held = invested();
    return ForecastPoint(
      month: month,
      cashMinor: cash,
      investedMinor: held,
      debtMinor: owed,
      netWorthMinor: cash + held + baseline.otherAssetsMinor - owed,
    );
  }

  final points = [point(0)];
  for (var m = 1; m <= months; m++) {
    var out = baseline.monthlySpendingMinor;
    for (var i = 0; i < baseline.debts.length; i++) {
      final item = baseline.debts[i];
      if (balances[i] <= 0) continue;
      final interest = (balances[i] * item.aprBps + 60000) ~/ 120000;
      var payment = item.monthlyPaymentMinor;
      if (payment > balances[i] + interest) payment = balances[i] + interest;
      balances[i] += interest - payment;
      out += payment;
    }
    cash += baseline.monthlyIncomeMinor - out;
    for (var i = 0; i < events.length; i++) {
      final event = events[i];
      if (event.invests) pots[i] *= 1 + monthlyRates[i];
      if (!event.activeIn(m)) continue;
      if (event.invests) {
        cash -= event.amountMinor;
        pots[i] += event.amountMinor;
      } else {
        cash += event.amountMinor;
      }
    }
    points.add(point(m));
  }
  return ForecastPath(label: label, points: points);
}
