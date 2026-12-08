import 'package:meta/meta.dart';

/// How a loan's capital is paid back.
enum RepaymentMethod {
  /// Each payment covers the month's interest and some capital, so the
  /// balance reaches zero on the last payment.
  repayment,

  /// Payments cover interest only. The whole capital is still owed at the
  /// end of the term and has to be paid from somewhere else.
  interestOnly,

  /// Part repayment, part interest-only: [LoanTerms.interestOnlyMinor] of
  /// the capital stays owed until the end, the rest is repaid.
  partAndPart,
}

/// One rate that applies for a run of months.
@immutable
final class RatePeriod {
  const RatePeriod({required this.annualRateBps, this.months});

  /// The yearly rate in basis points: 450 is 4.5%.
  final int annualRateBps;

  /// How many months this rate lasts, or null for the rest of the term.
  final int? months;
}

/// The terms of an amortising loan such as a mortgage or a car loan.
///
/// Amounts are integers in one currency's minor units. Interest is charged
/// monthly at a twelfth of the yearly rate, which is how UK mortgages and
/// most consumer loans quote a nominal rate. Lenders that compound daily or
/// charge interest annually differ by a few minor units a month.
@immutable
final class LoanTerms {
  const LoanTerms({
    required this.principalMinor,
    required this.termMonths,
    required this.rates,
    this.method = RepaymentMethod.repayment,
    this.interestOnlyMinor = 0,
    this.monthlyOverpaymentMinor = 0,
    this.balloonMinor = 0,
  }) : assert(principalMinor >= 0, 'principal must not be negative'),
       assert(termMonths > 0, 'term must be at least one month'),
       assert(rates != const <RatePeriod>[], 'at least one rate is needed');

  /// The amount borrowed, including any fee added to the loan.
  final int principalMinor;

  /// The number of monthly payments.
  final int termMonths;

  /// The rates in order. The last period runs to the end of the term
  /// whatever its [RatePeriod.months] says.
  final List<RatePeriod> rates;

  final RepaymentMethod method;

  /// For [RepaymentMethod.partAndPart]: the capital kept on interest-only.
  final int interestOnlyMinor;

  /// Extra capital paid every month on top of the contractual payment.
  final int monthlyOverpaymentMinor;

  /// A final lump sum still owed after the last monthly payment, such as a
  /// PCP's optional final payment. The monthly payments only repay the
  /// rest.
  final int balloonMinor;

  /// The capital that the monthly payments never repay.
  int get deferredCapitalMinor => switch (method) {
    RepaymentMethod.repayment => balloonMinor,
    RepaymentMethod.interestOnly => principalMinor,
    RepaymentMethod.partAndPart => interestOnlyMinor.clamp(0, principalMinor),
  };

  /// The rate that applies in [month], counted from 1.
  int rateBpsInMonth(int month) {
    var start = 1;
    for (var i = 0; i < rates.length; i++) {
      final period = rates[i];
      final isLast = i == rates.length - 1;
      if (isLast || period.months == null) {
        return period.annualRateBps;
      }
      if (month < start + period.months!) {
        return period.annualRateBps;
      }
      start += period.months!;
    }
    return rates.last.annualRateBps;
  }
}

/// One month of a loan schedule.
@immutable
final class LoanMonth {
  const LoanMonth({
    required this.month,
    required this.annualRateBps,
    required this.paymentMinor,
    required this.interestMinor,
    required this.capitalMinor,
    required this.overpaymentMinor,
    required this.balanceMinor,
  });

  /// Counted from 1.
  final int month;
  final int annualRateBps;

  /// The contractual payment: interest plus scheduled capital.
  final int paymentMinor;
  final int interestMinor;

  /// Scheduled capital repaid this month.
  final int capitalMinor;

  /// Extra capital repaid this month.
  final int overpaymentMinor;

  /// What is still owed after this month, including deferred capital.
  final int balanceMinor;

  /// Everything paid this month.
  int get outgoingMinor => paymentMinor + overpaymentMinor;
}

/// Interest on [balanceMinor] for one month at [annualRateBps], rounded
/// half up to the minor unit.
int monthlyInterestMinor(int balanceMinor, int annualRateBps) {
  if (balanceMinor <= 0 || annualRateBps <= 0) return 0;
  return (balanceMinor * annualRateBps + 60000) ~/ 120000;
}

/// The level monthly payment that repays [principalMinor] over [months]
/// at [annualRateBps], leaving [balloonMinor] owed after the last payment.
///
/// Rounded half up to the minor unit. The schedule's last payment absorbs
/// the rounding, so the balance still lands exactly on the balloon.
int levelPaymentMinor({
  required int principalMinor,
  required int annualRateBps,
  required int months,
  int balloonMinor = 0,
}) {
  if (months <= 0) return principalMinor - balloonMinor;
  if (principalMinor <= 0) return 0;
  final amortised = principalMinor - balloonMinor;
  if (annualRateBps <= 0) {
    return (amortised + months - 1) ~/ months;
  }
  final r = annualRateBps / 120000;
  final growth = _pow(1 + r, months);
  // Payment that repays (P - B / (1+r)^n) over n months.
  final presentBalloon = balloonMinor / growth;
  final payment = (principalMinor - presentBalloon) * r * growth / (growth - 1);
  return payment.round();
}

double _pow(double base, int exponent) {
  var result = 1.0;
  var b = base;
  var e = exponent;
  while (e > 0) {
    if (e.isOdd) result *= b;
    b *= b;
    e >>= 1;
  }
  return result;
}

/// The month-by-month schedule of [terms].
///
/// When the rate changes, the payment is worked out again over the months
/// left, as lenders do when a fixed rate ends. Overpayments shorten the
/// term instead of lowering the payment; once the repayment capital is
/// cleared the schedule stops, except for deferred capital, which stays
/// owed to the last month.
List<LoanMonth> amortise(LoanTerms terms) {
  final schedule = <LoanMonth>[];
  final deferred = terms.deferredCapitalMinor;
  var amortisingBalance = terms.principalMinor - deferred;
  var payment = 0;
  var paymentRate = -1;

  for (var month = 1; month <= terms.termMonths; month++) {
    final rate = terms.rateBpsInMonth(month);
    final monthsLeft = terms.termMonths - month + 1;
    if (rate != paymentRate) {
      payment = levelPaymentMinor(
        principalMinor: amortisingBalance,
        annualRateBps: rate,
        months: monthsLeft,
      );
      paymentRate = rate;
    }

    final interestOnAmortising = monthlyInterestMinor(amortisingBalance, rate);
    final interestOnDeferred = monthlyInterestMinor(deferred, rate);
    var capital = amortisingBalance <= 0 ? 0 : payment - interestOnAmortising;
    if (capital < 0) capital = 0;
    if (capital > amortisingBalance || monthsLeft == 1) {
      capital = amortisingBalance;
    }
    amortisingBalance -= capital;

    var overpayment = terms.monthlyOverpaymentMinor;
    if (overpayment > amortisingBalance) overpayment = amortisingBalance;
    amortisingBalance -= overpayment;

    final interest = interestOnAmortising + interestOnDeferred;
    schedule.add(
      LoanMonth(
        month: month,
        annualRateBps: rate,
        paymentMinor: interest + capital,
        interestMinor: interest,
        capitalMinor: capital,
        overpaymentMinor: overpayment,
        balanceMinor: amortisingBalance + deferred,
      ),
    );

    if (amortisingBalance == 0 && deferred == 0) break;
  }
  return schedule;
}

/// Totals over a schedule.
@immutable
final class LoanTotals {
  const LoanTotals({
    required this.interestMinor,
    required this.paidMinor,
    required this.months,
    required this.balanceAtEndMinor,
  });

  factory LoanTotals.of(List<LoanMonth> schedule) {
    var interest = 0;
    var paid = 0;
    for (final row in schedule) {
      interest += row.interestMinor;
      paid += row.outgoingMinor;
    }
    return LoanTotals(
      interestMinor: interest,
      paidMinor: paid,
      months: schedule.length,
      balanceAtEndMinor: schedule.isEmpty ? 0 : schedule.last.balanceMinor,
    );
  }

  /// All interest charged.
  final int interestMinor;

  /// All monthly payments and overpayments, not counting any capital still
  /// owed at the end.
  final int paidMinor;

  /// Months until the schedule stopped.
  final int months;

  /// Capital still owed after the last payment: an interest-only loan's
  /// whole capital, a PCP's final payment, or zero.
  final int balanceAtEndMinor;
}
