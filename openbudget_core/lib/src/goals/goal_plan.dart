import 'dart:math' as math;

import 'package:meta/meta.dart';
import 'package:openbudget_core/src/purchase/what_if.dart';

/// The FCA's projection rates for illustrations: lower, middle and higher,
/// in basis points a year. An illustration, never a forecast.
const List<int> illustrationRatesBps = [200, 500, 800];

/// How far one spending line could give, as a share of what it costs.
///
/// Lines the person does not enjoy are asked first, by up to a quarter and
/// then up to a half. Lines they enjoy are asked last and only for a tenth.
const List<int> _trimStepsBps = [2500, 5000];
const int _enjoyedTrimBps = 1000;

/// A month's saving that would reach [remainingMinor] in [months], with
/// savings growing at [growthBps] a year, compounded monthly. Rounds up.
int monthlySavingNeededMinor({
  required int remainingMinor,
  required int months,
  int growthBps = 0,
}) {
  if (remainingMinor <= 0) return 0;
  if (months <= 0) return remainingMinor;
  final rate = _monthlyRate(growthBps);
  if (rate == 0) return (remainingMinor + months - 1) ~/ months;
  final factor = (math.pow(1 + rate, months) - 1) / rate;
  return (remainingMinor / factor).ceil();
}

/// What [startMinor] plus [monthlyMinor] paid in at the end of each month
/// comes to after [months] at [growthBps] a year. Rounds down.
int futureValueMinor({
  required int startMinor,
  required int monthlyMinor,
  required int months,
  int growthBps = 0,
}) {
  final rate = _monthlyRate(growthBps);
  if (rate == 0) return startMinor + monthlyMinor * months;
  final grown = math.pow(1 + rate, months);
  return (startMinor * grown + monthlyMinor * (grown - 1) / rate).floor();
}

/// Months until [startMinor] plus [monthlyMinor] a month reaches
/// [targetMinor], or null when it never does within [limit] months.
int? monthsToReach({
  required int targetMinor,
  required int startMinor,
  required int monthlyMinor,
  int growthBps = 0,
  int limit = 1200,
}) {
  if (startMinor >= targetMinor) return 0;
  if (monthlyMinor <= 0 && growthBps <= 0) return null;
  final rate = _monthlyRate(growthBps);
  var balance = startMinor.toDouble();
  for (var month = 1; month <= limit; month++) {
    balance = balance * (1 + rate) + monthlyMinor;
    if (balance >= targetMinor) return month;
  }
  return null;
}

double _monthlyRate(int growthBps) {
  if (growthBps == 0) return 0;
  return math.pow(1 + growthBps / 10000, 1 / 12) - 1;
}

/// One spending line and how much of it could go to the goal.
@immutable
final class SpendingAdjustment {
  const SpendingAdjustment({
    required this.line,
    required this.trimMinor,
    required this.enjoyed,
  });

  final SpendingLine line;

  /// How much a month the line would give.
  final int trimMinor;

  /// True when the person said they enjoy this, so it was asked last.
  final bool enjoyed;

  /// The trim as a share of the line, in basis points.
  int get shareBps =>
      line.monthlyMinor <= 0 ? 0 : trimMinor * 10000 ~/ line.monthlyMinor;
}

/// Where a goal stands against today's money.
enum GoalPace {
  /// Already saved.
  reached,

  /// Today's spare money each month covers it.
  onTrack,

  /// Trimming spending would cover it.
  needsTrims,

  /// Even the trims fall short, so income would have to rise.
  needsIncome,
}

/// One growth illustration for a monthly saving.
@immutable
final class GrowthIllustration {
  const GrowthIllustration({required this.rateBps, required this.valueMinor});

  final int rateBps;
  final int valueMinor;
}

/// What a goal asks of the household each month, and where it could come
/// from.
@immutable
final class GoalPlan {
  const GoalPlan({
    required this.targetMinor,
    required this.savedMinor,
    required this.months,
    required this.growthBps,
    required this.monthlyNeededMinor,
    required this.surplusNowMinor,
    required this.gapMinor,
    required this.adjustments,
    required this.incomeNeededMinor,
    required this.monthsAtCurrentPace,
    required this.pace,
    required this.illustrations,
  });

  final int targetMinor;
  final int savedMinor;
  final int months;

  /// The growth assumed on savings, a year. 0 unless the person gave one.
  final int growthBps;

  /// What to set aside each month to reach the target on time.
  final int monthlyNeededMinor;

  /// Income less spending and debt payments today.
  final int surplusNowMinor;

  /// How much a month the goal needs beyond today's spare money, or 0.
  final int gapMinor;

  /// Trims from the person's own spending, largest first, that together
  /// cover as much of [gapMinor] as they can.
  final List<SpendingAdjustment> adjustments;

  /// What would still be missing each month after the trims.
  final int incomeNeededMinor;

  /// How long the goal takes if today's spare money all went to it, or
  /// null when there is none.
  final int? monthsAtCurrentPace;
  final GoalPace pace;

  /// What the monthly saving might come to at the FCA's projection rates.
  final List<GrowthIllustration> illustrations;

  int get remainingMinor =>
      targetMinor - savedMinor > 0 ? targetMinor - savedMinor : 0;

  int get trimsMinor =>
      adjustments.fold(0, (sum, adjustment) => sum + adjustment.trimMinor);
}

/// Plans a goal of [targetMinor] by [months] from now against [baseline].
///
/// [savedMinor] is what is already set aside for it. [enjoyed] names the
/// spending lines the person said they enjoy, matched without case; they
/// are trimmed last and least. [illustrate] adds growth illustrations at
/// the FCA's rates for investing goals.
GoalPlan planGoal({
  required int targetMinor,
  required int months,
  required Baseline baseline,
  int savedMinor = 0,
  int growthBps = 0,
  Set<String> enjoyed = const {},
  bool illustrate = false,
}) {
  if (targetMinor <= 0) {
    throw ArgumentError.value(targetMinor, 'targetMinor', 'must be positive');
  }
  if (months <= 0) {
    throw ArgumentError.value(months, 'months', 'must be positive');
  }
  final remaining = math.max(targetMinor - savedMinor, 0);
  final needed = monthlySavingNeededMinor(
    remainingMinor: remaining,
    months: months,
    growthBps: growthBps,
  );
  final debtPayments = baseline.debts
      .where((d) => d.balanceMinor > 0)
      .fold(0, (sum, d) => sum + d.monthlyPaymentMinor);
  final surplus =
      baseline.monthlyIncomeMinor -
      baseline.monthlySpendingMinor -
      debtPayments;
  final spare = math.max(surplus, 0);
  final gap = math.max(needed - spare, 0);

  final liked = {for (final name in enjoyed) name.toLowerCase()};
  final flexible =
      baseline.spending
          .where((l) => !l.essential && l.monthlyMinor > 0)
          .toList()
        ..sort((a, b) => b.monthlyMinor.compareTo(a.monthlyMinor));
  final trims = <SpendingLine, int>{};
  var left = gap;
  void pass(Iterable<SpendingLine> lines, int capBps) {
    for (final line in lines) {
      if (left <= 0) return;
      final cap = _roundUpToUnit(line.monthlyMinor * capBps ~/ 10000);
      final room = math.min(cap, line.monthlyMinor) - (trims[line] ?? 0);
      if (room <= 0) continue;
      final take = math.min(room, _roundUpToUnit(left));
      trims[line] = (trims[line] ?? 0) + take;
      left -= take;
    }
  }

  final notEnjoyed = flexible.where(
    (l) => !liked.contains(l.name.toLowerCase()),
  );
  final enjoyedLines = flexible.where(
    (l) => liked.contains(l.name.toLowerCase()),
  );
  for (final step in _trimStepsBps) {
    pass(notEnjoyed, step);
  }
  pass(enjoyedLines, _enjoyedTrimBps);

  final adjustments = [
    for (final entry in trims.entries)
      SpendingAdjustment(
        line: entry.key,
        trimMinor: entry.value,
        enjoyed: liked.contains(entry.key.name.toLowerCase()),
      ),
  ]..sort((a, b) => b.trimMinor.compareTo(a.trimMinor));
  final incomeNeeded = math.max(left, 0);

  final pace = remaining == 0
      ? GoalPace.reached
      : gap == 0
      ? GoalPace.onTrack
      : incomeNeeded == 0
      ? GoalPace.needsTrims
      : GoalPace.needsIncome;

  return GoalPlan(
    targetMinor: targetMinor,
    savedMinor: savedMinor,
    months: months,
    growthBps: growthBps,
    monthlyNeededMinor: needed,
    surplusNowMinor: surplus,
    gapMinor: gap,
    adjustments: adjustments,
    incomeNeededMinor: incomeNeeded,
    monthsAtCurrentPace: spare <= 0 && growthBps <= 0
        ? (remaining == 0 ? 0 : null)
        : monthsToReach(
            targetMinor: targetMinor,
            startMinor: savedMinor,
            monthlyMinor: spare,
            growthBps: growthBps,
          ),
    pace: pace,
    illustrations: illustrate
        ? [
            for (final rate in illustrationRatesBps)
              GrowthIllustration(
                rateBps: rate,
                valueMinor: futureValueMinor(
                  startMinor: savedMinor,
                  monthlyMinor: needed,
                  months: months,
                  growthBps: rate,
                ),
              ),
          ]
        : const [],
  );
}

/// Rounds up to 100 minor units, one pound or dollar, so trims read as
/// round figures. In a currency without minor units that is 100 of it.
int _roundUpToUnit(int minor) => minor <= 0 ? 0 : ((minor + 99) ~/ 100) * 100;
