import 'dart:math' as math;

import 'package:meta/meta.dart';
import 'package:openbudget_core/src/goals/goal_plan.dart';
import 'package:openbudget_core/src/imagine/take_home.dart';
import 'package:openbudget_core/src/purchase/what_if.dart';

/// What one imagined change does.
enum ImaginedChangeKind {
  /// Pay becomes [ImaginedChange.amountMinor] a year before tax.
  salary,

  /// Pay changes by [ImaginedChange.bps]; negative for less.
  raise,

  /// [ImaginedChange.amountMinor] a month more before tax, on top of pay.
  extraIncome,

  /// No pay for [ImaginedChange.months] months.
  pause,

  /// A new monthly cost of [ImaginedChange.amountMinor].
  newCost,

  /// Flexible spending changes by [ImaginedChange.bps].
  lifestyle,

  /// Something to afford once, [ImaginedChange.amountMinor], wanted within
  /// [ImaginedChange.months] months.
  bigCost,
}

/// One thing that is different in an imagined future.
@immutable
final class ImaginedChange {
  const ImaginedChange({
    required this.kind,
    required this.label,
    this.amountMinor = 0,
    this.bps = 0,
    this.startMonth = 0,
    this.months,
    this.work = WorkKind.employed,
    this.essential = false,
    this.keepsValue = false,
  });

  final ImaginedChangeKind kind;
  final String label;
  final int amountMinor;
  final int bps;

  /// Months from now before it starts; 0 starts at once.
  final int startMonth;

  /// How long it lasts; null for good. For a big cost, the months within
  /// which it is wanted.
  final int? months;

  /// How a new salary is earned.
  final WorkKind work;

  /// A new cost that is a need rather than a want.
  final bool essential;

  /// A big cost that leaves something worth what it cost, such as a home.
  final bool keepsValue;

  bool activeIn(int month) {
    if (month <= startMonth) return false;
    final length = months;
    return length == null || month <= startMonth + length;
  }
}

/// Everything an imagined future is worked out from.
@immutable
final class ImaginedFutureInput {
  const ImaginedFutureInput({
    required this.baseline,
    required this.countryCode,
    required this.taxYear,
    required this.changes,
    this.currentGrossAnnualMinor,
    this.work = WorkKind.employed,
    this.years = 10,
    this.growthBps = 0,
    this.scottish = false,
  });

  final Baseline baseline;
  final String countryCode;

  /// The calendar year today's tax year starts in.
  final int taxYear;
  final List<ImaginedChange> changes;

  /// Today's pay before tax, when the person gave it. Otherwise it is
  /// worked back from the money coming in.
  final int? currentGrossAnnualMinor;

  /// How today's pay is earned.
  final WorkKind work;

  /// How far the projection runs.
  final int years;

  /// Yearly growth on savings; 0 keeps them flat.
  final int growthBps;
  final bool scottish;
}

/// Where a budget line sits.
enum ImaginedSection {
  pay,
  deduction,
  otherIncome,
  takeHome,
  needs,
  wants,
  newCost,
  saving,
  leftOver,
}

/// One line of the month's budget, today and in the imagined future.
@immutable
final class ImaginedBudgetLine {
  const ImaginedBudgetLine({
    required this.section,
    required this.label,
    required this.todayMinor,
    required this.imaginedMinor,
  });

  final ImaginedSection section;
  final String label;
  final int todayMinor;
  final int imaginedMinor;

  int get changeMinor => imaginedMinor - todayMinor;
}

/// One year of the two paths.
@immutable
final class ImaginedYear {
  const ImaginedYear({
    required this.year,
    required this.todayCashMinor,
    required this.imaginedCashMinor,
    required this.todayNetWorthMinor,
    required this.imaginedNetWorthMinor,
  });

  /// From 0, today.
  final int year;
  final int todayCashMinor;
  final int imaginedCashMinor;
  final int todayNetWorthMinor;
  final int imaginedNetWorthMinor;
}

/// When a big cost could be afforded, and what it would take to afford it
/// in time.
@immutable
final class BigCostOutcome {
  const BigCostOutcome({
    required this.change,
    required this.targetMonths,
    required this.monthOnTodaysPath,
    required this.monthOnImaginedPath,
    required this.monthlySavingNeededMinor,
    required this.grossAnnualNeededMinor,
  });

  final ImaginedChange change;

  /// Within how many months it is wanted.
  final int targetMonths;

  /// The month today's money would afford it, or null within 100 years.
  final int? monthOnTodaysPath;

  /// The month the imagined future would afford it, or null.
  final int? monthOnImaginedPath;

  /// What to set aside each month to have it within [targetMonths].
  final int monthlySavingNeededMinor;

  /// Pay before tax a year that would cover the imagined month and that
  /// saving.
  final int grossAnnualNeededMinor;
}

/// An imagined future beside today: pay and tax, the whole month's budget,
/// the years ahead and what each big cost would take.
@immutable
final class ImaginedFuture {
  const ImaginedFuture({
    required this.input,
    required this.todayGrossAnnualMinor,
    required this.grossEstimated,
    required this.otherIncomeMonthlyMinor,
    required this.takeHomeToday,
    required this.takeHomeImagined,
    required this.budgetMonth,
    required this.budget,
    required this.years,
    required this.bigCosts,
    required this.bufferMinor,
    required this.firstMonthCashBelowZero,
    required this.notes,
  });

  final ImaginedFutureInput input;
  final int todayGrossAnnualMinor;

  /// True when today's pay was worked back from the money coming in.
  final bool grossEstimated;

  /// Money in that is not pay, such as a partner's share or benefits: what
  /// the ledger shows beyond today's estimated take-home pay.
  final int otherIncomeMonthlyMinor;
  final TakeHome takeHomeToday;

  /// Pay in [budgetMonth].
  final TakeHome takeHomeImagined;

  /// The month [budget] shows: once every change has started.
  final int budgetMonth;
  final List<ImaginedBudgetLine> budget;
  final List<ImaginedYear> years;
  final List<BigCostOutcome> bigCosts;

  /// Three months of needs, kept back before a big cost is paid.
  final int bufferMinor;

  /// The first month cash runs out in the imagined future, or null.
  final int? firstMonthCashBelowZero;
  final List<String> notes;

  int _line(ImaginedSection section, {required bool imagined}) => budget
      .where((line) => line.section == section)
      .fold(
        0,
        (sum, line) => sum + (imagined ? line.imaginedMinor : line.todayMinor),
      );

  int get takeHomeTodayMonthlyMinor =>
      _line(ImaginedSection.takeHome, imagined: false);
  int get takeHomeImaginedMonthlyMinor =>
      _line(ImaginedSection.takeHome, imagined: true);
  int get leftOverTodayMinor =>
      _line(ImaginedSection.leftOver, imagined: false);
  int get leftOverImaginedMinor =>
      _line(ImaginedSection.leftOver, imagined: true);
}

/// Below this, in minor units, other money in is rounding and is not shown.
const int _roundingMinor = 100;

/// The most months a path is followed to find when a big cost is met.
const int imagineSearchMonths = 1200;

/// Works out [input]: today beside the imagined future.
ImaginedFuture imagineFuture(ImaginedFutureInput input) {
  final baseline = input.baseline;
  final notes = <String>[];
  final cache = <(int, WorkKind), TakeHome>{};
  TakeHome pay(int gross, WorkKind work) =>
      cache[(gross, work)] ??= estimateTakeHome(
        countryCode: input.countryCode,
        grossAnnualMinor: gross,
        taxYear: input.taxYear,
        work: work,
        scottish: input.scottish,
      );

  final given = input.currentGrossAnnualMinor;
  final todayGross =
      given ??
      grossForTakeHome(
        countryCode: input.countryCode,
        netAnnualMinor: baseline.monthlyIncomeMinor * 12,
        taxYear: input.taxYear,
        work: input.work,
        scottish: input.scottish,
      );
  final today = pay(todayGross, input.work);
  final otherIncome = math.max(
    0,
    baseline.monthlyIncomeMinor - today.netMonthlyMinor,
  );
  if (given == null) {
    notes.add(
      "Today's pay before tax is worked back from the money that came in.",
    );
  }

  // Pay before tax and how it is earned, month by month.
  (int, WorkKind) grossIn(int month) {
    var gross = todayGross;
    var work = input.work;
    for (final change in input.changes) {
      if (!change.activeIn(month)) continue;
      switch (change.kind) {
        case ImaginedChangeKind.salary:
          gross = change.amountMinor;
          work = change.work;
        case ImaginedChangeKind.raise:
          gross = math.max(0, gross + gross * change.bps ~/ 10000);
        case ImaginedChangeKind.extraIncome ||
            ImaginedChangeKind.pause ||
            ImaginedChangeKind.newCost ||
            ImaginedChangeKind.lifestyle ||
            ImaginedChangeKind.bigCost:
          break;
      }
    }
    final paused = input.changes.any(
      (c) => c.kind == ImaginedChangeKind.pause && c.activeIn(month),
    );
    if (paused) gross = 0;
    for (final change in input.changes) {
      if (change.kind == ImaginedChangeKind.extraIncome &&
          change.activeIn(month)) {
        gross += change.amountMinor * 12;
      }
    }
    return (gross, work);
  }

  int incomeIn(int month) {
    final (gross, work) = grossIn(month);
    if (gross == todayGross && work == input.work) {
      return baseline.monthlyIncomeMinor;
    }
    return otherIncome + pay(gross, work).netMonthlyMinor;
  }

  int lifestyleBpsIn(int month) {
    var bps = 0;
    for (final change in input.changes) {
      if (change.kind == ImaginedChangeKind.lifestyle &&
          change.activeIn(month)) {
        bps += change.bps;
      }
    }
    return bps;
  }

  int scaled(SpendingLine line, int bps) => line.essential
      ? line.monthlyMinor
      : math.max(0, line.monthlyMinor + line.monthlyMinor * bps ~/ 10000);

  int spendingIn(int month) {
    final bps = lifestyleBpsIn(month);
    var total = 0;
    for (final line in baseline.spending) {
      total += scaled(line, bps);
    }
    for (final change in input.changes) {
      if (change.kind == ImaginedChangeKind.newCost && change.activeIn(month)) {
        total += change.amountMinor;
      }
    }
    return total;
  }

  final needs = baseline.spending
      .where((l) => l.essential)
      .fold(0, (sum, l) => sum + l.monthlyMinor);
  final buffer = needs * 3;
  final bigCosts = [
    for (final change in input.changes)
      if (change.kind == ImaginedChangeKind.bigCost && change.amountMinor > 0)
        change,
  ];
  final monthlyGrowth = input.growthBps == 0
      ? 0.0
      : math.pow(1 + input.growthBps / 10000, 1 / 12) - 1;
  final horizon = math.max(1, input.years) * 12;

  // Follows one path, paying for each big cost in turn once cash covers it
  // and the buffer.
  (List<int>, List<int>, Map<int, int>) follow({required bool imagined}) {
    final cash = <int>[baseline.cashMinor];
    final assets = <int>[0];
    final met = <int, int>{};
    var balance = baseline.cashMinor;
    var held = 0;
    var next = 0;
    for (var month = 1; month <= imagineSearchMonths; month++) {
      if (balance > 0 && monthlyGrowth > 0) {
        balance += (balance * monthlyGrowth).floor();
      }
      balance += imagined
          ? incomeIn(month) - spendingIn(month)
          : baseline.monthlyIncomeMinor - baseline.monthlySpendingMinor;
      while (next < bigCosts.length &&
          balance - bigCosts[next].amountMinor >= buffer) {
        balance -= bigCosts[next].amountMinor;
        if (bigCosts[next].keepsValue) held += bigCosts[next].amountMinor;
        met[next] = month;
        next++;
      }
      if (month <= horizon) {
        cash.add(balance);
        assets.add(held);
      } else if (next >= bigCosts.length) {
        break;
      }
    }
    return (cash, assets, met);
  }

  final (todayCash, todayAssets, todayMet) = follow(imagined: false);
  final (imaginedCash, imaginedAssets, imaginedMet) = follow(imagined: true);

  final debts = baseline.debts.fold(0, (sum, d) => sum + d.balanceMinor);
  int worth(int cash, int assets) =>
      cash + assets + baseline.otherAssetsMinor - debts;
  final years = [
    for (var year = 0; year <= horizon ~/ 12; year++)
      ImaginedYear(
        year: year,
        todayCashMinor: todayCash[year * 12],
        imaginedCashMinor: imaginedCash[year * 12],
        todayNetWorthMinor: worth(todayCash[year * 12], todayAssets[year * 12]),
        imaginedNetWorthMinor: worth(
          imaginedCash[year * 12],
          imaginedAssets[year * 12],
        ),
      ),
  ];

  int? belowZero;
  for (var month = 1; month < imaginedCash.length; month++) {
    if (imaginedCash[month] < 0) {
      belowZero = month;
      break;
    }
  }

  // The month the budget shows: once the last change has started, inside
  // the projection.
  var budgetMonth = 1;
  for (final change in input.changes) {
    if (change.kind == ImaginedChangeKind.bigCost) continue;
    budgetMonth = math.max(budgetMonth, change.startMonth + 1);
  }
  budgetMonth = math.min(budgetMonth, horizon);
  final (imaginedGross, imaginedWork) = grossIn(budgetMonth);
  final imaginedPay = pay(imaginedGross, imaginedWork);
  final imaginedSpending = spendingIn(budgetMonth);
  final imaginedIncome = incomeIn(budgetMonth);
  final otherImagined = imaginedIncome - imaginedPay.netMonthlyMinor;

  final outcomes = <BigCostOutcome>[];
  for (var index = 0; index < bigCosts.length; index++) {
    final change = bigCosts[index];
    final target = math.max(1, change.months ?? horizon);
    final remaining = change.amountMinor + buffer - baseline.cashMinor;
    final saving = monthlySavingNeededMinor(
      remainingMinor: math.max(0, remaining),
      months: target,
      growthBps: input.growthBps,
    );
    final payNeeded = (imaginedSpending + saving - otherImagined) * 12;
    outcomes.add(
      BigCostOutcome(
        change: change,
        targetMonths: target,
        monthOnTodaysPath: todayMet[index],
        monthOnImaginedPath: imaginedMet[index],
        monthlySavingNeededMinor: saving,
        grossAnnualNeededMinor: grossForTakeHome(
          countryCode: input.countryCode,
          netAnnualMinor: payNeeded,
          taxYear: input.taxYear,
          work: imaginedWork,
          scottish: input.scottish,
        ),
      ),
    );
  }

  // The month's budget, line by line.
  final bps = lifestyleBpsIn(budgetMonth);
  final budget = <ImaginedBudgetLine>[
    ImaginedBudgetLine(
      section: ImaginedSection.pay,
      label: 'Pay before tax',
      todayMinor: todayGross ~/ 12,
      imaginedMinor: imaginedGross ~/ 12,
    ),
  ];
  final deductionLabels = <String>{
    for (final line in today.lines) line.label,
    for (final line in imaginedPay.lines) line.label,
  };
  int deduction(TakeHome take, String label) => take.lines
      .where((line) => line.label == label)
      .fold(0, (sum, line) => sum + line.annualMinor ~/ 12);
  for (final label in deductionLabels) {
    budget.add(
      ImaginedBudgetLine(
        section: ImaginedSection.deduction,
        label: label,
        todayMinor: deduction(today, label),
        imaginedMinor: deduction(imaginedPay, label),
      ),
    );
  }
  final todayOther = otherIncome;
  // Working pay back from what came in rounds to whole units, so a few
  // pence either way is rounding, not money from elsewhere.
  if (todayOther.abs() >= _roundingMinor ||
      otherImagined.abs() >= _roundingMinor) {
    budget.add(
      ImaginedBudgetLine(
        section: ImaginedSection.otherIncome,
        label: 'Other money in',
        todayMinor: todayOther,
        imaginedMinor: otherImagined,
      ),
    );
  }
  budget.add(
    ImaginedBudgetLine(
      section: ImaginedSection.takeHome,
      label: 'Money in after tax',
      todayMinor: baseline.monthlyIncomeMinor,
      imaginedMinor: imaginedIncome,
    ),
  );
  // Needs first, then wants, each in the ledger's order, so every section
  // reads as one group.
  for (final essential in const [true, false]) {
    for (final line in baseline.spending) {
      if (line.essential != essential) continue;
      budget.add(
        ImaginedBudgetLine(
          section: essential ? ImaginedSection.needs : ImaginedSection.wants,
          label: line.name,
          todayMinor: line.monthlyMinor,
          imaginedMinor: scaled(line, bps),
        ),
      );
    }
  }
  for (final change in input.changes) {
    if (change.kind != ImaginedChangeKind.newCost) continue;
    budget.add(
      ImaginedBudgetLine(
        section: ImaginedSection.newCost,
        label: change.label,
        todayMinor: 0,
        imaginedMinor: change.activeIn(budgetMonth) ? change.amountMinor : 0,
      ),
    );
  }
  var savingTotal = 0;
  for (final outcome in outcomes) {
    savingTotal += outcome.monthlySavingNeededMinor;
    budget.add(
      ImaginedBudgetLine(
        section: ImaginedSection.saving,
        label: 'Saving for ${outcome.change.label}',
        todayMinor: 0,
        imaginedMinor: outcome.monthlySavingNeededMinor,
      ),
    );
  }
  budget.add(
    ImaginedBudgetLine(
      section: ImaginedSection.leftOver,
      label: 'Left over',
      todayMinor: baseline.monthlyIncomeMinor - baseline.monthlySpendingMinor,
      imaginedMinor: imaginedIncome - imaginedSpending - savingTotal,
    ),
  );

  if (bigCosts.isNotEmpty) {
    notes.add(
      'A big cost is paid once cash covers it and still leaves three months '
      'of needs.',
    );
  }
  if (input.growthBps > 0) {
    notes.add(
      'Savings grow at ${input.growthBps / 100}% a year: an illustration, '
      'not a forecast.',
    );
  } else {
    notes.add('Savings are kept flat: no growth or inflation.');
  }
  notes
    ..add(
      "Spending is today's average; needs stay the same and wants change "
      'only as the future says.',
    )
    ..addAll(imaginedPay.notes);

  return ImaginedFuture(
    input: input,
    todayGrossAnnualMinor: todayGross,
    grossEstimated: given == null,
    otherIncomeMonthlyMinor: otherIncome,
    takeHomeToday: today,
    takeHomeImagined: imaginedPay,
    budgetMonth: budgetMonth,
    budget: budget,
    years: years,
    bigCosts: outcomes,
    bufferMinor: buffer,
    firstMonthCashBelowZero: belowZero,
    notes: notes,
  );
}
