import 'package:meta/meta.dart';
import 'package:openbudget_core/src/purchase/amortisation.dart';

/// The deposit bands UK lenders price mortgages by, as the loan's share of
/// the price. Rates usually step down at each band, so being just over a
/// band edge costs more than its size suggests.
const List<int> ltvBandEdgesBps = [6000, 7500, 8000, 8500, 9000, 9500];

/// A mortgage to compare: the price, the deposit, and the deal's rates.
///
/// One currency throughout, named by [currencyCode]. Every amount is in
/// that currency's minor units, every rate in basis points.
@immutable
final class MortgageScenario {
  const MortgageScenario({
    required this.currencyCode,
    required this.priceMinor,
    required this.depositMinor,
    required this.termMonths,
    required this.initialRateBps,
    required this.initialMonths,
    required this.reversionRateBps,
    this.method = RepaymentMethod.repayment,
    this.interestOnlyMinor = 0,
    this.productFeeMinor = 0,
    this.feeAddedToLoan = false,
    this.monthlyOverpaymentMinor = 0,
  });

  final String currencyCode;

  /// The agreed price of the home.
  final int priceMinor;

  /// Cash put towards the price. Buying costs such as tax and fees are
  /// separate.
  final int depositMinor;

  /// The full mortgage term, such as 300 for 25 years.
  final int termMonths;

  /// The deal's rate, fixed or tracking, for [initialMonths].
  final int initialRateBps;
  final int initialMonths;

  /// The lender's rate after the deal ends: its standard variable rate or
  /// a follow-on tracker. Most people move to a new deal instead; the
  /// schedule shows what happens if they do not.
  final int reversionRateBps;

  final RepaymentMethod method;

  /// For part-and-part: the capital on interest-only.
  final int interestOnlyMinor;

  /// The lender's product or arrangement fee.
  final int productFeeMinor;

  /// Whether the fee is added to the loan, so it is paid with interest,
  /// rather than paid upfront.
  final bool feeAddedToLoan;

  final int monthlyOverpaymentMinor;

  /// The amount borrowed.
  int get loanMinor =>
      priceMinor - depositMinor + (feeAddedToLoan ? productFeeMinor : 0);

  /// The loan to value in basis points, before any added fee, which is how
  /// lenders band their rates.
  int get ltvBps => priceMinor <= 0
      ? 0
      : ((priceMinor - depositMinor) * 10000 + priceMinor - 1) ~/ priceMinor;

  /// The lowest lender band the loan fits under, such as 9500 for a 5%
  /// deposit, or null above 95%.
  int? get ltvBandBps {
    for (final edge in ltvBandEdgesBps) {
      if (ltvBps <= edge) return edge;
    }
    return null;
  }

  /// The deposit needed to drop into the next lower band, or null when the
  /// loan already sits in the lowest band.
  int? depositForNextBandMinor() {
    final band = ltvBandBps;
    final index = band == null
        ? ltvBandEdgesBps.length
        : ltvBandEdgesBps.indexOf(band);
    if (index <= 0) return null;
    final target = ltvBandEdgesBps[index - 1];
    // deposit >= price * (1 - target)
    final needed = priceMinor - (priceMinor * target) ~/ 10000;
    return needed;
  }

  LoanTerms get loanTerms => LoanTerms(
    principalMinor: loanMinor,
    termMonths: termMonths,
    rates: [
      RatePeriod(annualRateBps: initialRateBps, months: initialMonths),
      RatePeriod(annualRateBps: reversionRateBps),
    ],
    method: method,
    interestOnlyMinor: interestOnlyMinor,
    monthlyOverpaymentMinor: monthlyOverpaymentMinor,
  );
}

/// The outcome of one [MortgageScenario].
@immutable
final class MortgageResult {
  const MortgageResult({
    required this.scenario,
    required this.schedule,
    required this.totals,
    required this.initialPaymentMinor,
    required this.reversionPaymentMinor,
    required this.interestOnlyPaymentMinor,
    required this.monthsToOwn,
  });

  factory MortgageResult.of(MortgageScenario scenario) {
    final schedule = amortise(scenario.loanTerms);
    final totals = LoanTotals.of(schedule);
    final initial = schedule.isEmpty ? 0 : schedule.first.paymentMinor;
    final afterDeal = scenario.initialMonths < schedule.length
        ? schedule[scenario.initialMonths].paymentMinor
        : null;
    final interestOnly = monthlyInterestMinor(
      scenario.loanMinor,
      scenario.initialRateBps,
    );
    int? monthsToOwn;
    if (totals.balanceAtEndMinor == 0) {
      monthsToOwn = schedule.length;
    }
    return MortgageResult(
      scenario: scenario,
      schedule: schedule,
      totals: totals,
      initialPaymentMinor: initial,
      reversionPaymentMinor: afterDeal,
      interestOnlyPaymentMinor: interestOnly,
      monthsToOwn: monthsToOwn,
    );
  }

  final MortgageScenario scenario;
  final List<LoanMonth> schedule;
  final LoanTotals totals;

  /// The monthly payment during the deal.
  final int initialPaymentMinor;

  /// The payment once the deal ends and the reversion rate applies, or null
  /// when the deal lasts the whole term.
  final int? reversionPaymentMinor;

  /// What the deal would cost a month on interest-only, for comparison:
  /// the gap to [initialPaymentMinor] is the capital being repaid.
  final int interestOnlyPaymentMinor;

  /// Months until the home is owned outright, or null when capital is
  /// still owed at the end of the term.
  final int? monthsToOwn;

  /// The balance owed after [month] payments, counted from 0 for the day
  /// the loan starts.
  int balanceAfter(int month) {
    if (month <= 0) return scenario.loanMinor;
    if (month > schedule.length) {
      return schedule.isEmpty ? 0 : schedule.last.balanceMinor;
    }
    return schedule[month - 1].balanceMinor;
  }

  /// The capital repaid in the first [months] payments, overpayments
  /// included.
  int capitalRepaidIn(int months) {
    var total = 0;
    for (final row in schedule.take(months)) {
      total += row.capitalMinor + row.overpaymentMinor;
    }
    return total;
  }
}
