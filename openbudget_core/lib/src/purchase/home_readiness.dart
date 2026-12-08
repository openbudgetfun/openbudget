import 'package:meta/meta.dart';
import 'package:openbudget_core/src/purchase/amortisation.dart';
import 'package:openbudget_core/src/purchase/mortgage.dart';

/// The loan-to-income multiple above which UK lenders count a mortgage as
/// high loan-to-income lending, in hundredths: 450 is 4.5 times.
///
/// The Bank of England's Financial Policy Committee caps the share of new
/// lending at or above 4.5 times income across the market at 15%. Since
/// FCA FG26/11 and PRA PS19/26 (14 October 2026) single lenders may go
/// above 15% while the market as a whole stays near it, so fewer lenders
/// offer these loans and they choose who gets them.
const int highLoanToIncomeHundredths = 450;

/// The rate rise the stress check adds to the deal's rate, in basis
/// points. Lenders choose their own stress rate; this is OpenBudget's
/// illustration, not any lender's test.
const int illustrativeStressBps = 300;

/// The share of take-home pay the payment check compares against, in
/// basis points. A common rule of thumb, not a lender rule.
const int paymentShareThresholdBps = 3500;

/// The household's money as the plan sees it, all in one currency.
@immutable
final class HouseholdMoney {
  const HouseholdMoney({
    required this.currencyCode,
    required this.cashMinor,
    required this.monthlyTakeHomeMinor,
    required this.monthlyEssentialsMinor,
    required this.monthlyOtherSpendingMinor,
    required this.monthlyDebtPaymentsMinor,
    required this.monthlyHousingNowMinor,
    this.grossAnnualIncomeMinor,
  });

  final String currencyCode;

  /// Money that could go towards a deposit and buying costs today.
  final int cashMinor;

  final int monthlyTakeHomeMinor;

  /// Bills and needs that do not stop, not counting housing.
  final int monthlyEssentialsMinor;

  /// Everything else: wants, savings goals, fun.
  final int monthlyOtherSpendingMinor;

  /// Loan and card payments.
  final int monthlyDebtPaymentsMinor;

  /// Rent or other housing paid now, which buying would replace.
  final int monthlyHousingNowMinor;

  /// Before-tax income, which lenders size loans by. Null when unknown.
  final int? grossAnnualIncomeMinor;

  /// What is left each month today.
  int get monthlySurplusMinor =>
      monthlyTakeHomeMinor -
      monthlyEssentialsMinor -
      monthlyOtherSpendingMinor -
      monthlyDebtPaymentsMinor -
      monthlyHousingNowMinor;

  /// Monthly costs that cannot be paused, used to size a safety buffer.
  int get monthlyMustPayMinor =>
      monthlyEssentialsMinor + monthlyDebtPaymentsMinor;
}

/// The running costs of owning, besides the mortgage.
@immutable
final class OwnershipCosts {
  const OwnershipCosts({
    this.councilTaxMinor = 0,
    this.buildingsInsuranceMinor = 0,
    this.serviceChargeMinor = 0,
    this.maintenanceMinor = 0,
    this.utilitiesChangeMinor = 0,
  });

  /// A share of the price set aside for repairs: 1% a year is a common rule
  /// of thumb.
  factory OwnershipCosts.ruleOfThumb(int priceMinor) =>
      OwnershipCosts(maintenanceMinor: priceMinor ~/ 1200);

  final int councilTaxMinor;
  final int buildingsInsuranceMinor;
  final int serviceChargeMinor;
  final int maintenanceMinor;

  /// Any rise or fall in bills against renting.
  final int utilitiesChangeMinor;

  int get monthlyMinor =>
      councilTaxMinor +
      buildingsInsuranceMinor +
      serviceChargeMinor +
      maintenanceMinor +
      utilitiesChangeMinor;
}

/// Whether one check is met.
enum CheckStatus { met, notMet, unknown }

/// One condition the plan tests, and how far off it is.
@immutable
final class ReadinessCheck {
  const ReadinessCheck({
    required this.id,
    required this.status,
    required this.actualMinor,
    required this.targetMinor,
    this.gapMinor,
  });

  /// Stable id: `cash-for-upfront`, `buffer-after-purchase`,
  /// `loan-to-income`, `payment-share`, `surplus-after`,
  /// `stressed-surplus`, `deposit-band`.
  final String id;
  final CheckStatus status;

  /// The measured figure. Money in minor units, except `loan-to-income`
  /// (hundredths of a multiple), `payment-share` and `deposit-band` (basis
  /// points).
  final int? actualMinor;
  final int targetMinor;

  /// How much more money would meet the check, when money closes it.
  final int? gapMinor;
}

/// What owning would mean for the household's month and savings.
@immutable
final class HomeReadiness {
  const HomeReadiness({
    required this.currencyCode,
    required this.upfrontCashMinor,
    required this.cashLeftMinor,
    required this.bufferTargetMinor,
    required this.monthlyOwningMinor,
    required this.monthlySurplusNowMinor,
    required this.monthlySurplusAfterMinor,
    required this.stressedPaymentMinor,
    required this.stressedSurplusMinor,
    required this.loanToIncomeHundredths,
    required this.paymentShareBps,
    required this.checks,
    required this.monthsUntilCashReady,
  });

  final String currencyCode;

  /// Deposit plus every buying cost.
  final int upfrontCashMinor;

  /// Cash left once the purchase completes.
  final int cashLeftMinor;

  /// The safety buffer the plan keeps: [bufferMonths] of must-pay costs
  /// and the new housing cost.
  final int bufferTargetMinor;

  /// Mortgage payment plus running costs each month.
  final int monthlyOwningMinor;
  final int monthlySurplusNowMinor;
  final int monthlySurplusAfterMinor;

  /// The payment if rates rose by [illustrativeStressBps].
  final int stressedPaymentMinor;
  final int stressedSurplusMinor;

  /// Null when gross income is unknown.
  final int? loanToIncomeHundredths;

  /// The mortgage payment as a share of take-home pay.
  final int? paymentShareBps;

  final List<ReadinessCheck> checks;

  /// Months of today's surplus until the cash covers the upfront costs and
  /// the buffer: 0 when it already does, null when the surplus is not
  /// positive.
  final int? monthsUntilCashReady;

  /// True when no check is unmet.
  bool get allMet => checks.every((c) => c.status != CheckStatus.notMet);

  /// The checks that are not met.
  Iterable<ReadinessCheck> get unmet =>
      checks.where((c) => c.status == CheckStatus.notMet);
}

/// How many months of must-pay costs the readiness check keeps as a buffer
/// after the purchase. MoneyHelper suggests three to six months of
/// essential costs for an emergency fund; the lower end is used.
const int bufferMonths = 3;

/// Tests a mortgage against the household's money: can the cash cover the
/// purchase and still leave a buffer, does the month still balance, and
/// would it survive a rate rise.
///
/// None of these checks is a lender's decision. They show the arithmetic
/// that makes a mortgage workable or not, so the person can see which one
/// to change.
HomeReadiness assessHomeReadiness({
  required MortgageResult mortgage,
  required HouseholdMoney money,
  required int buyingCostsMinor,
  required OwnershipCosts ownership,
}) {
  final scenario = mortgage.scenario;
  final upfront = scenario.depositMinor + buyingCostsMinor;
  final cashLeft = money.cashMinor - upfront;
  final owning = mortgage.initialPaymentMinor + ownership.monthlyMinor;
  final buffer = bufferMonths * (money.monthlyMustPayMinor + owning);
  final surplusNow = money.monthlySurplusMinor;
  final surplusAfter = surplusNow + money.monthlyHousingNowMinor - owning;

  final stressRate = scenario.initialRateBps + illustrativeStressBps;
  final stressedPayment = _paymentAt(mortgage, stressRate);
  final stressedSurplus =
      surplusAfter - (stressedPayment - mortgage.initialPaymentMinor);

  final gross = money.grossAnnualIncomeMinor;
  final lti = gross == null || gross <= 0
      ? null
      : (scenario.loanMinor * 100 + gross - 1) ~/ gross;
  final share = money.monthlyTakeHomeMinor <= 0
      ? null
      : mortgage.initialPaymentMinor * 10000 ~/ money.monthlyTakeHomeMinor;

  final checks = <ReadinessCheck>[
    ReadinessCheck(
      id: 'cash-for-upfront',
      status: cashLeft >= 0 ? CheckStatus.met : CheckStatus.notMet,
      actualMinor: money.cashMinor,
      targetMinor: upfront,
      gapMinor: cashLeft >= 0 ? null : -cashLeft,
    ),
    ReadinessCheck(
      id: 'buffer-after-purchase',
      status: cashLeft >= buffer ? CheckStatus.met : CheckStatus.notMet,
      actualMinor: cashLeft,
      targetMinor: buffer,
      gapMinor: cashLeft >= buffer ? null : buffer - cashLeft,
    ),
    ReadinessCheck(
      id: 'deposit-band',
      status: scenario.ltvBandBps == null
          ? CheckStatus.notMet
          : CheckStatus.met,
      actualMinor: scenario.ltvBps,
      targetMinor: ltvBandEdgesBps.last,
      gapMinor: scenario.ltvBandBps == null
          ? scenario.depositForNextBandMinor()! - scenario.depositMinor
          : null,
    ),
    ReadinessCheck(
      id: 'loan-to-income',
      status: lti == null
          ? CheckStatus.unknown
          : lti < highLoanToIncomeHundredths
          ? CheckStatus.met
          : CheckStatus.notMet,
      actualMinor: lti,
      targetMinor: highLoanToIncomeHundredths,
    ),
    ReadinessCheck(
      id: 'payment-share',
      status: share == null
          ? CheckStatus.unknown
          : share <= paymentShareThresholdBps
          ? CheckStatus.met
          : CheckStatus.notMet,
      actualMinor: share,
      targetMinor: paymentShareThresholdBps,
    ),
    ReadinessCheck(
      id: 'surplus-after',
      status: surplusAfter >= 0 ? CheckStatus.met : CheckStatus.notMet,
      actualMinor: surplusAfter,
      targetMinor: 0,
      gapMinor: surplusAfter >= 0 ? null : -surplusAfter,
    ),
    ReadinessCheck(
      id: 'stressed-surplus',
      status: stressedSurplus >= 0 ? CheckStatus.met : CheckStatus.notMet,
      actualMinor: stressedSurplus,
      targetMinor: 0,
      gapMinor: stressedSurplus >= 0 ? null : -stressedSurplus,
    ),
  ];

  final cashNeeded = upfront + buffer - money.cashMinor;
  int? monthsUntil;
  if (cashNeeded <= 0) {
    monthsUntil = 0;
  } else if (surplusNow > 0) {
    monthsUntil = (cashNeeded + surplusNow - 1) ~/ surplusNow;
  }

  return HomeReadiness(
    currencyCode: money.currencyCode,
    upfrontCashMinor: upfront,
    cashLeftMinor: cashLeft,
    bufferTargetMinor: buffer,
    monthlyOwningMinor: owning,
    monthlySurplusNowMinor: surplusNow,
    monthlySurplusAfterMinor: surplusAfter,
    stressedPaymentMinor: stressedPayment,
    stressedSurplusMinor: stressedSurplus,
    loanToIncomeHundredths: lti,
    paymentShareBps: share,
    checks: checks,
    monthsUntilCashReady: monthsUntil,
  );
}

int _paymentAt(MortgageResult mortgage, int rateBps) {
  final scenario = mortgage.scenario;
  final deferred = mortgage.scenario.loanTerms.deferredCapitalMinor;
  final amortising = scenario.loanMinor - deferred;
  return levelPaymentMinor(
        principalMinor: amortising,
        annualRateBps: rateBps,
        months: scenario.termMonths,
      ) +
      monthlyInterestMinor(deferred, rateBps);
}

/// The most a lender's income multiple would lend, for comparison with
/// the loan asked for: [grossAnnualIncomeMinor] times [multipleHundredths].
int loanAtMultiple(int grossAnnualIncomeMinor, int multipleHundredths) =>
    grossAnnualIncomeMinor * multipleHundredths ~/ 100;
