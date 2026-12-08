import 'dart:math' as math;

import 'package:meta/meta.dart';
import 'package:openbudget_core/src/purchase/mortgage.dart';

/// One assumption about how a home's value moves each year.
@immutable
final class GrowthScenario {
  const GrowthScenario({required this.id, required this.annualGrowthBps});

  /// `low`, `expected` or `high`.
  final String id;

  /// Yearly change in basis points; negative for a fall.
  final int annualGrowthBps;
}

/// Low, expected and high growth around a measured trend.
///
/// [trendBps] is usually the region's latest annual change from the UK
/// House Price Index. A single year is a noisy guide, so the expected case
/// is that trend held between -5% and +8% a year, the low case 4 points
/// below it and the high case 3 points above. These spreads are
/// OpenBudget's own assumption, shown to the person beside every chart.
List<GrowthScenario> growthAroundTrend(int trendBps) {
  final expected = trendBps.clamp(-500, 800);
  return [
    GrowthScenario(id: 'low', annualGrowthBps: expected - 400),
    GrowthScenario(id: 'expected', annualGrowthBps: expected),
    GrowthScenario(id: 'high', annualGrowthBps: expected + 300),
  ];
}

/// A home's value after [months] of steady growth, compounded monthly so
/// a year's growth matches [annualGrowthBps].
int valueAfterMonths(int priceMinor, int annualGrowthBps, int months) {
  if (months <= 0) return priceMinor;
  final yearly = 1 + annualGrowthBps / 10000;
  if (yearly <= 0) return 0;
  final factor = math.pow(yearly, months / 12);
  return (priceMinor * factor).round();
}

/// One year of a home's value against what is owed on it.
@immutable
final class EquityYear {
  const EquityYear({
    required this.year,
    required this.valueMinor,
    required this.balanceMinor,
  });

  /// Years since the purchase; 0 is the day of purchase.
  final int year;
  final int valueMinor;
  final int balanceMinor;

  /// The share of the home owned: value less what is owed. Negative means
  /// negative equity.
  int get equityMinor => valueMinor - balanceMinor;

  bool get negativeEquity => equityMinor < 0;

  /// What is owed as a share of the value, in basis points.
  int get ltvBps => valueMinor <= 0 ? 0 : balanceMinor * 10000 ~/ valueMinor;
}

/// Equity at the end of each year of the mortgage, for one growth case.
List<EquityYear> equityByYear(
  MortgageResult mortgage,
  GrowthScenario growth, {
  int? years,
}) {
  final totalYears = years ?? (mortgage.scenario.termMonths + 11) ~/ 12;
  return [
    for (var year = 0; year <= totalYears; year++)
      EquityYear(
        year: year,
        valueMinor: valueAfterMonths(
          mortgage.scenario.priceMinor,
          growth.annualGrowthBps,
          year * 12,
        ),
        balanceMinor: mortgage.balanceAfter(year * 12),
      ),
  ];
}

/// The first year in which the home would be worth less than is owed, or
/// null when equity stays positive.
int? firstNegativeEquityYear(List<EquityYear> years) {
  for (final year in years) {
    if (year.negativeEquity) return year.year;
  }
  return null;
}
