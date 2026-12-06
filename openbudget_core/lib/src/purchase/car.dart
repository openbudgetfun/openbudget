import 'package:meta/meta.dart';
import 'package:openbudget_core/src/purchase/amortisation.dart';
import 'package:openbudget_core/src/purchase/preferences.dart';
import 'package:openbudget_core/src/tax/tax_model.dart';

/// How a car is paid for.
enum CarFinanceKind {
  /// Paid in full from savings.
  cash,

  /// Hire purchase: the lender owns the car until the last payment.
  hirePurchase,

  /// An unsecured personal loan: the buyer owns the car from day one.
  personalLoan,

  /// Personal contract purchase: lower payments, then an optional final
  /// payment to keep the car, or hand it back.
  pcp,

  /// Personal contract hire (leasing): a rental; the car is never owned.
  lease,
}

/// What happens at the end of a PCP.
enum PcpEnding {
  /// Pay the optional final payment and keep the car.
  buy,

  /// Hand the car back and owe nothing more, if within mileage and wear.
  handBack,
}

/// How a car loses value: a first-year drop, then a steady yearly rate.
@immutable
final class DepreciationCurve {
  const DepreciationCurve({
    required this.firstYearBps,
    required this.laterYearsBps,
    required this.sourceUrl,
    required this.grade,
  });

  /// Share of the price lost in the first year.
  final int firstYearBps;

  /// Share of the remaining value lost each later year.
  final int laterYearsBps;

  final String sourceUrl;
  final TaxEvidenceGrade grade;

  /// The value after [months] of ownership, from a new price of
  /// [priceMinor]. Within a year the loss is spread evenly by month.
  int valueAfterMonths(int priceMinor, int months) {
    if (months <= 0) return priceMinor;
    var value = priceMinor.toDouble();
    var left = months;
    var year = 0;
    while (left > 0) {
      final rate = (year == 0 ? firstYearBps : laterYearsBps) / 10000;
      final take = left >= 12 ? 12 : left;
      value *= 1 - rate * take / 12;
      left -= take;
      year++;
    }
    return value.round();
  }
}

/// The typical UK new car: 26.7% lost in the first year (Leasing.com's
/// study of the 100 most wanted new cars, May 2026), then 15% a year, which
/// is OpenBudget's own assumption. A used car skips the first-year drop;
/// pass [usedCarDepreciation] instead. A real valuation always beats either.
const DepreciationCurve newCarDepreciation = DepreciationCurve(
  firstYearBps: 2670,
  laterYearsBps: 1500,
  sourceUrl: 'https://www.motoringresearch.com/car-news/average-first-new-car-depreciation/',
  grade: TaxEvidenceGrade.secondary,
);

/// A used car: 15% a year from the price paid. OpenBudget's assumption.
const DepreciationCurve usedCarDepreciation = DepreciationCurve(
  firstYearBps: 1500,
  laterYearsBps: 1500,
  sourceUrl: '',
  grade: TaxEvidenceGrade.inferred,
);

/// One way of paying for a car, as the finance quote states it.
@immutable
final class CarFinanceOption {
  const CarFinanceOption({
    required this.kind,
    required this.priceMinor,
    this.depositMinor = 0,
    this.aprBps = 0,
    this.termMonths = 0,
    this.finalPaymentMinor = 0,
    this.monthlyRentalMinor = 0,
    this.feesMinor = 0,
    this.pcpEnding = PcpEnding.buy,
  });

  final CarFinanceKind kind;

  /// The car's cash price.
  final int priceMinor;

  /// Deposit, or for a lease the initial rental.
  final int depositMinor;

  /// The representative APR. A nominal rate is used as a monthly rate of a
  /// twelfth, which is close to the APR for loans without fees.
  final int aprBps;

  final int termMonths;

  /// For a PCP: the optional final payment (the guaranteed future value).
  final int finalPaymentMinor;

  /// For a lease: the monthly rental after the initial rental.
  final int monthlyRentalMinor;

  /// Arrangement, option-to-purchase and end-of-lease fees together.
  final int feesMinor;

  final PcpEnding pcpEnding;

  /// Whether the person ends up owning the car.
  bool get owns => switch (kind) {
    CarFinanceKind.lease => false,
    CarFinanceKind.pcp => pcpEnding == PcpEnding.buy,
    _ => true,
  };
}

/// What it costs to run the car, per month.
@immutable
final class CarRunningCosts {
  const CarRunningCosts({
    this.insuranceMinor = 0,
    this.fuelMinor = 0,
    this.taxMinor = 0,
    this.servicingMinor = 0,
    this.parkingMinor = 0,
  });

  final int insuranceMinor;
  final int fuelMinor;

  /// Vehicle excise duty.
  final int taxMinor;
  final int servicingMinor;
  final int parkingMinor;

  int get monthlyMinor =>
      insuranceMinor + fuelMinor + taxMinor + servicingMinor + parkingMinor;
}

/// The cost of one finance option over a set number of months.
@immutable
final class CarCostResult {
  const CarCostResult({
    required this.option,
    required this.horizonMonths,
    required this.monthlyPaymentMinor,
    required this.upfrontMinor,
    required this.paymentsMinor,
    required this.finalPaymentMinor,
    required this.interestMinor,
    required this.runningMinor,
    required this.valueAtEndMinor,
    required this.balanceAtEndMinor,
    required this.monthlyValue,
    required this.monthlyBalance,
  });

  final CarFinanceOption option;
  final int horizonMonths;

  /// The regular monthly payment, 0 for cash.
  final int monthlyPaymentMinor;

  /// Cash out on day one: the price for cash, else deposit.
  final int upfrontMinor;

  /// Monthly finance payments made within the horizon.
  final int paymentsMinor;

  /// A PCP's final payment if made within the horizon.
  final int finalPaymentMinor;

  final int interestMinor;

  /// Running costs over the horizon.
  final int runningMinor;

  /// What the car is worth at the end if still held, else 0.
  final int valueAtEndMinor;

  /// Finance still owed at the end of the horizon.
  final int balanceAtEndMinor;

  /// The car's value at the end of each month, 0 if not owned, from month
  /// 0. For charts.
  final List<int> monthlyValue;

  /// Finance owed at the end of each month, from month 0. For charts.
  final List<int> monthlyBalance;

  /// Everything paid, less what the car is still worth after clearing what
  /// is owed on it: the true cost.
  int get netCostMinor =>
      upfrontMinor +
      paymentsMinor +
      finalPaymentMinor +
      option.feesMinor +
      runningMinor -
      valueAtEndMinor +
      balanceAtEndMinor;

  /// [netCostMinor] spread over the horizon.
  int get netMonthlyCostMinor =>
      horizonMonths <= 0 ? 0 : netCostMinor ~/ horizonMonths;
}

/// Costs one way of paying for a car over [horizonMonths].
CarCostResult costCar({
  required CarFinanceOption option,
  required CarRunningCosts running,
  required int horizonMonths,
  DepreciationCurve depreciation = newCarDepreciation,
}) {
  var upfront = option.depositMinor;
  var payments = 0;
  var finalPayment = 0;
  var interest = 0;
  var monthly = 0;
  var schedule = const <LoanMonth>[];
  int balanceAfter(int month) {
    if (schedule.isEmpty || month <= 0) {
      return schedule.isEmpty ? 0 : option.priceMinor - option.depositMinor;
    }
    if (month >= schedule.length) {
      // A PCP's final payment is either made or the car handed back.
      return 0;
    }
    return schedule[month - 1].balanceMinor;
  }

  switch (option.kind) {
    case CarFinanceKind.cash:
      upfront = option.priceMinor;
    case CarFinanceKind.lease:
      monthly = option.monthlyRentalMinor;
      final months = horizonMonths < option.termMonths
          ? horizonMonths
          : option.termMonths;
      payments = monthly * months;
    case CarFinanceKind.hirePurchase:
    case CarFinanceKind.personalLoan:
    case CarFinanceKind.pcp:
      final balloon = option.kind == CarFinanceKind.pcp
          ? option.finalPaymentMinor
          : 0;
      schedule = amortise(
        LoanTerms(
          principalMinor: option.priceMinor - option.depositMinor,
          termMonths: option.termMonths,
          rates: [RatePeriod(annualRateBps: option.aprBps)],
          balloonMinor: balloon,
        ),
      );
      monthly = schedule.isEmpty ? 0 : schedule.first.paymentMinor;
      for (final row in schedule.take(horizonMonths)) {
        payments += row.paymentMinor;
        interest += row.interestMinor;
      }
      if (balloon > 0 &&
          option.pcpEnding == PcpEnding.buy &&
          horizonMonths >= option.termMonths) {
        finalPayment = balloon;
      }
  }

  // The car sits on the balance sheet unless it is leased or a PCP has
  // been handed back at the end of its term.
  bool held(int month) =>
      option.kind != CarFinanceKind.lease &&
      (option.owns || month < option.termMonths);
  final valueSeries = <int>[
    for (var m = 0; m <= horizonMonths; m++)
      if (held(m)) depreciation.valueAfterMonths(option.priceMinor, m) else 0,
  ];
  final valueAtEnd = valueSeries.last;
  final balanceAtEnd = balanceAfter(horizonMonths);
  final usedMonths = option.kind == CarFinanceKind.cash || option.owns
      ? horizonMonths
      : (horizonMonths < option.termMonths ? horizonMonths : option.termMonths);

  return CarCostResult(
    option: option,
    horizonMonths: horizonMonths,
    monthlyPaymentMinor: monthly,
    upfrontMinor: upfront,
    paymentsMinor: payments,
    finalPaymentMinor: finalPayment,
    interestMinor: interest,
    runningMinor: running.monthlyMinor * usedMonths,
    valueAtEndMinor: valueAtEnd,
    balanceAtEndMinor: balanceAtEnd,
    monthlyValue: valueSeries,
    monthlyBalance: [for (var m = 0; m <= horizonMonths; m++) balanceAfter(m)],
  );
}

/// A car's cost set against what the person says it is worth to them.
///
/// Not a verdict. It puts the money side by side with the person's own
/// reasons, weighed by their saved preferences, so a car that costs more
/// than the bus can still be worth it to someone whose work depends on it,
/// whose family needs it, or who gets real energy from driving.
@immutable
final class CarValueJudgement {
  const CarValueJudgement({
    required this.netMonthlyCostMinor,
    required this.alternativeMonthlyCostMinor,
    required this.reasons,
    required this.statedMonthlyValueMinor,
  });

  /// The car's true monthly cost, running costs included.
  final int netMonthlyCostMinor;

  /// What the same needs would cost without a car: public transport, taxis,
  /// car clubs, delivery. Null when not given.
  final int? alternativeMonthlyCostMinor;

  /// The reasons, most important first.
  final List<WeighedReason> reasons;

  /// The sum of every reason the person put a money value on.
  final int statedMonthlyValueMinor;

  /// What the car costs above going without it: its true monthly cost less
  /// the alternative. Null when there is no alternative cost.
  int? get extraOverAlternativeMinor => alternativeMonthlyCostMinor == null
      ? null
      : netMonthlyCostMinor - alternativeMonthlyCostMinor!;

  /// The monthly money value the reasons carry, less the extra cost: when
  /// positive, the person's own valuation exceeds the extra. Null without an
  /// alternative cost or any stated money value.
  int? get valueOverExtraMinor {
    final extra = extraOverAlternativeMinor;
    if (extra == null || statedMonthlyValueMinor == 0) return null;
    return statedMonthlyValueMinor - extra;
  }

  /// The reasons the person rated 4 or 5, or that their saved preferences
  /// rate that high.
  Iterable<WeighedReason> get strongReasons =>
      reasons.where((r) => r.importance >= 4);
}

CarValueJudgement judgeCarValue({
  required CarCostResult cost,
  required List<PurchaseReason> reasons,
  required List<StatedPreference> preferences,
  int? alternativeMonthlyCostMinor,
}) {
  var stated = 0;
  for (final reason in reasons) {
    stated += reason.monthlyValueMinor ?? 0;
  }
  return CarValueJudgement(
    netMonthlyCostMinor: cost.netMonthlyCostMinor,
    alternativeMonthlyCostMinor: alternativeMonthlyCostMinor,
    reasons: weighReasons(reasons, preferences),
    statedMonthlyValueMinor: stated,
  );
}
