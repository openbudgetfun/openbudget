import 'package:meta/meta.dart';
import 'package:openbudget_core/src/purchase/car.dart';
import 'package:openbudget_core/src/purchase/home_value.dart';
import 'package:openbudget_core/src/purchase/mortgage.dart';

/// One line of monthly spending in the baseline.
@immutable
final class SpendingLine {
  const SpendingLine({
    required this.name,
    required this.monthlyMinor,
    required this.essential,
    this.id,
  });

  /// The envelope's id, when the line came from one.
  final String? id;
  final String name;
  final int monthlyMinor;

  /// Bills and needs. Lines that are not essential are where a plan can
  /// find room.
  final bool essential;
}

/// A debt in the baseline: paid each month until it is cleared.
@immutable
final class BaselineDebt {
  const BaselineDebt({
    required this.name,
    required this.balanceMinor,
    required this.monthlyPaymentMinor,
    this.aprBps = 0,
  });

  final String name;
  final int balanceMinor;
  final int monthlyPaymentMinor;
  final int aprBps;
}

/// The household as it is today, in one currency.
@immutable
final class Baseline {
  const Baseline({
    required this.currencyCode,
    required this.cashMinor,
    required this.monthlyIncomeMinor,
    required this.spending,
    this.debts = const [],
    this.otherAssetsMinor = 0,
  });

  final String currencyCode;
  final int cashMinor;
  final int monthlyIncomeMinor;
  final List<SpendingLine> spending;
  final List<BaselineDebt> debts;

  /// Investments, pensions and property already held, kept flat.
  final int otherAssetsMinor;

  int get monthlySpendingMinor =>
      spending.fold(0, (sum, line) => sum + line.monthlyMinor);
}

/// What a purchase changes, month by month from the day it happens.
@immutable
final class PurchaseImpact {
  const PurchaseImpact({
    required this.label,
    required this.upfrontCashMinor,
    required this.monthlyCostMinor,
    required this.assetValueMinor,
    required this.liabilityMinor,
    this.replacesSpending = const [],
  });

  /// A home bought with [mortgage], valued at [growth], with
  /// [runningCostsMinor] a month on top of the payment. [replaces] names
  /// the spending lines owning ends, such as rent.
  factory PurchaseImpact.home({
    required String label,
    required MortgageResult mortgage,
    required GrowthScenario growth,
    required int buyingCostsMinor,
    required int runningCostsMinor,
    required int months,
    List<String> replaces = const [],
  }) {
    final scenario = mortgage.scenario;
    return PurchaseImpact(
      label: label,
      upfrontCashMinor: scenario.depositMinor + buyingCostsMinor,
      monthlyCostMinor: [
        for (var m = 1; m <= months; m++)
          (m <= mortgage.schedule.length
                  ? mortgage.schedule[m - 1].outgoingMinor
                  : 0) +
              runningCostsMinor,
      ],
      assetValueMinor: [
        for (var m = 0; m <= months; m++)
          valueAfterMonths(scenario.priceMinor, growth.annualGrowthBps, m),
      ],
      liabilityMinor: [
        for (var m = 0; m <= months; m++) mortgage.balanceAfter(m),
      ],
      replacesSpending: replaces,
    );
  }

  /// A car paid for as [cost] describes.
  factory PurchaseImpact.car({
    required String label,
    required CarCostResult cost,
    required int months,
    List<String> replaces = const [],
  }) {
    final option = cost.option;
    final running = cost.horizonMonths <= 0
        ? 0
        : cost.runningMinor ~/ cost.horizonMonths;
    final paymentMonths = option.kind == CarFinanceKind.cash
        ? 0
        : option.termMonths;
    return PurchaseImpact(
      label: label,
      upfrontCashMinor: cost.upfrontMinor + option.feesMinor,
      monthlyCostMinor: [
        for (var m = 1; m <= months; m++)
          (m <= paymentMonths ? cost.monthlyPaymentMinor : 0) +
              (m == option.termMonths &&
                      option.kind == CarFinanceKind.pcp &&
                      option.pcpEnding == PcpEnding.buy
                  ? option.finalPaymentMinor
                  : 0) +
              (option.owns || m <= paymentMonths ? running : 0),
      ],
      assetValueMinor: [
        for (var m = 0; m <= months; m++)
          if (m < cost.monthlyValue.length)
            cost.monthlyValue[m]
          else if (option.owns)
            cost.monthlyValue.last
          else
            0,
      ],
      liabilityMinor: [
        for (var m = 0; m <= months; m++)
          if (m < cost.monthlyBalance.length) cost.monthlyBalance[m] else 0,
      ],
      replacesSpending: replaces,
    );
  }

  final String label;
  final int upfrontCashMinor;

  /// From month 1.
  final List<int> monthlyCostMinor;

  /// From month 0, the day of purchase.
  final List<int> assetValueMinor;

  /// From month 0.
  final List<int> liabilityMinor;

  /// Names of baseline spending lines this purchase ends.
  final List<String> replacesSpending;
}

/// One month of the projection.
@immutable
final class ProjectionMonth {
  const ProjectionMonth({
    required this.month,
    required this.cashMinor,
    required this.debtMinor,
    required this.assetMinor,
    required this.liabilityMinor,
  });

  /// From 0, today.
  final int month;
  final int cashMinor;

  /// Baseline debts still owed.
  final int debtMinor;

  /// The purchase's value, 0 on the baseline path.
  final int assetMinor;

  /// What is owed on the purchase, 0 on the baseline path.
  final int liabilityMinor;

  int netWorthMinor(int otherAssetsMinor) =>
      cashMinor + assetMinor + otherAssetsMinor - debtMinor - liabilityMinor;
}

/// A cut that would make room for the purchase.
@immutable
final class SpendingCut {
  const SpendingCut({required this.line, required this.cutMinor});

  final SpendingLine line;

  /// How much a month this line would give up.
  final int cutMinor;
}

/// The baseline and the purchase path side by side, and what the
/// purchase would ask of the household.
@immutable
final class WhatIfResult {
  const WhatIfResult({
    required this.baseline,
    required this.impact,
    required this.withoutPurchase,
    required this.withPurchase,
    required this.monthlySurplusNowMinor,
    required this.monthlySurplusAfterMinor,
    required this.shortfallMinor,
    required this.cuts,
    required this.cutsCoverShortfall,
    required this.firstMonthCashBelowZero,
  });

  final Baseline baseline;
  final PurchaseImpact impact;
  final List<ProjectionMonth> withoutPurchase;
  final List<ProjectionMonth> withPurchase;

  /// Income less spending and debt payments today.
  final int monthlySurplusNowMinor;

  /// The same in the first month after the purchase.
  final int monthlySurplusAfterMinor;

  /// How much a month is missing after the purchase, or 0.
  final int shortfallMinor;

  /// Non-essential lines, largest first, that together would cover the
  /// shortfall. Empty when there is none.
  final List<SpendingCut> cuts;

  /// False when even every non-essential line would not cover the
  /// shortfall, so income would have to rise by the rest.
  final bool cutsCoverShortfall;

  /// The first month cash runs out on the purchase path, or null.
  final int? firstMonthCashBelowZero;

  /// The extra income a month that would close the gap after the cuts, or
  /// the whole shortfall when no cut is taken.
  int get incomeNeededAfterCutsMinor {
    var covered = 0;
    for (final cut in cuts) {
      covered += cut.cutMinor;
    }
    final rest = shortfallMinor - covered;
    return rest > 0 ? rest : 0;
  }
}

/// Projects [months] months for the baseline and for [impact], and works
/// out the trade-offs the purchase asks for.
WhatIfResult projectWhatIf({
  required Baseline baseline,
  required PurchaseImpact impact,
  int months = 60,
}) {
  final replaced = impact.replacesSpending.map((n) => n.toLowerCase()).toSet();
  var replacedMinor = 0;
  for (final line in baseline.spending) {
    if (replaced.contains(line.name.toLowerCase())) {
      replacedMinor += line.monthlyMinor;
    }
  }

  List<ProjectionMonth> run({required bool buy}) {
    final rows = <ProjectionMonth>[];
    var cash = baseline.cashMinor - (buy ? impact.upfrontCashMinor : 0);
    final balances = [for (final d in baseline.debts) d.balanceMinor];
    int debtTotal() => balances.fold(0, (a, b) => a + b);
    rows.add(
      ProjectionMonth(
        month: 0,
        cashMinor: cash,
        debtMinor: debtTotal(),
        assetMinor: buy ? _at(impact.assetValueMinor, 0) : 0,
        liabilityMinor: buy ? _at(impact.liabilityMinor, 0) : 0,
      ),
    );
    for (var m = 1; m <= months; m++) {
      var out = baseline.monthlySpendingMinor;
      if (buy) {
        out += _at(impact.monthlyCostMinor, m - 1) - replacedMinor;
      }
      for (var i = 0; i < baseline.debts.length; i++) {
        final debt = baseline.debts[i];
        if (balances[i] <= 0) continue;
        final interest = (balances[i] * debt.aprBps + 60000) ~/ 120000;
        var payment = debt.monthlyPaymentMinor;
        if (payment > balances[i] + interest) {
          payment = balances[i] + interest;
        }
        balances[i] += interest - payment;
        out += payment;
      }
      cash += baseline.monthlyIncomeMinor - out;
      rows.add(
        ProjectionMonth(
          month: m,
          cashMinor: cash,
          debtMinor: debtTotal(),
          assetMinor: buy ? _at(impact.assetValueMinor, m) : 0,
          liabilityMinor: buy ? _at(impact.liabilityMinor, m) : 0,
        ),
      );
    }
    return rows;
  }

  final without = run(buy: false);
  final withBuy = run(buy: true);

  final debtPayments = baseline.debts
      .where((d) => d.balanceMinor > 0)
      .fold(0, (sum, d) => sum + d.monthlyPaymentMinor);
  final surplusNow =
      baseline.monthlyIncomeMinor -
      baseline.monthlySpendingMinor -
      debtPayments;
  final surplusAfter =
      surplusNow - _at(impact.monthlyCostMinor, 0) + replacedMinor;
  final shortfall = surplusAfter < 0 ? -surplusAfter : 0;

  final cuts = <SpendingCut>[];
  var remaining = shortfall;
  final flexible =
      baseline.spending
          .where(
            (l) =>
                !l.essential &&
                l.monthlyMinor > 0 &&
                !replaced.contains(l.name.toLowerCase()),
          )
          .toList()
        ..sort((a, b) => b.monthlyMinor.compareTo(a.monthlyMinor));
  for (final line in flexible) {
    if (remaining <= 0) break;
    final cut = line.monthlyMinor < remaining ? line.monthlyMinor : remaining;
    cuts.add(SpendingCut(line: line, cutMinor: cut));
    remaining -= cut;
  }

  int? firstBelowZero;
  for (final row in withBuy) {
    if (row.cashMinor < 0) {
      firstBelowZero = row.month;
      break;
    }
  }

  return WhatIfResult(
    baseline: baseline,
    impact: impact,
    withoutPurchase: without,
    withPurchase: withBuy,
    monthlySurplusNowMinor: surplusNow,
    monthlySurplusAfterMinor: surplusAfter,
    shortfallMinor: shortfall,
    cuts: cuts,
    cutsCoverShortfall: remaining <= 0,
    firstMonthCashBelowZero: firstBelowZero,
  );
}

int _at(List<int> values, int index) {
  if (values.isEmpty) return 0;
  if (index < values.length) return values[index];
  return values.last;
}
