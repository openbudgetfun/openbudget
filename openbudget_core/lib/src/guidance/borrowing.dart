import 'package:meta/meta.dart';
import 'package:openbudget_core/src/tax/tax_model.dart';

/// Borrowing against drawing taxed income, and the benchmark rates that
/// price a loan from a company to its owner.
///
/// A loan is not income, but it is repaid from income taxed later. So
/// borrowing instead of drawing income now only lowers the tax when the
/// person's marginal rate will genuinely fall before the loan is repaid, by
/// more than the interest costs. Everything else is timing or liquidity.
/// The comparison here shows both cases side by side, the rate falling and
/// the rate staying, and never says which to choose. A loan from the
/// person's own company also carries the anti-avoidance costs in
/// [ownerLoanBenchmarks], and repeated borrowing to avoid dividend tax is
/// on the never-suggest list (`director-loan-bed-and-breakfast`).
///
/// Sources: the deep research report "Debt tax rules and finance skills"
/// (4 December 2026). Re-check every benchmark each quarter.

/// What a loan from a company to its owner costs under one country's rules,
/// for one period.
@immutable
final class OwnerLoanBenchmark {
  const OwnerLoanBenchmark({
    required this.country,
    required this.id,
    required this.mechanism,
    required this.rateBps,
    required this.from,
    required this.until,
    required this.sourceUrl,
    required this.grade,
  });

  /// ISO 3166 alpha-2 code.
  final String country;

  /// Stable identifier: `gb.official-rate`.
  final String id;

  /// What the rule does, in one sentence.
  final String mechanism;

  /// The rate in basis points, or null where the rule is not one rate
  /// (Singapore's SORA plus 1.5 points, the Netherlands' threshold).
  final int? rateBps;

  /// First day the rate applies, inclusive.
  final DateTime from;

  /// Last day it applies, inclusive, or null while current.
  final DateTime? until;

  final String sourceUrl;
  final TaxEvidenceGrade grade;

  /// Whether this benchmark applies on [day].
  bool appliesOn(DateTime day) =>
      !day.isBefore(from) && (until == null || !day.isAfter(until!));
}

/// The day every benchmark below was last checked.
final DateTime ownerLoanBenchmarksVerifiedOn = DateTime.utc(2026, 12, 4);

/// Benchmarks that price a loan from a company to its owner, by country and
/// period. A lookup with no match means the rate is unknown for that day:
/// say so, never guess.
final List<OwnerLoanBenchmark> ownerLoanBenchmarks = [
  OwnerLoanBenchmark(
    country: 'GB',
    id: 'gb.s455',
    mechanism:
        "s455 tax on a director's loan still owed 9 months and 1 day after "
        'the period end, refunded 9 months and 1 day after the period in '
        'which it is repaid.',
    rateBps: 3375,
    from: DateTime.utc(2022, 4, 6),
    until: DateTime.utc(2026, 4, 5),
    sourceUrl: 'https://www.gov.uk/hmrc-internal-manuals/company-taxation-manual/ctm61505',
    grade: TaxEvidenceGrade.primary,
  ),
  OwnerLoanBenchmark(
    country: 'GB',
    id: 'gb.s455',
    mechanism:
        "s455 tax on a director's loan made from 6 April 2026 and still owed "
        '9 months and 1 day after the period end. HMRC online filing applies '
        'it only from 6 April 2027, and the GOV.UK consumer page still shows '
        '33.75%.',
    rateBps: 3575,
    from: DateTime.utc(2026, 4, 6),
    until: null,
    sourceUrl: 'https://www.gov.uk/guidance/changes-and-issues-affecting-the-corporation-tax-online-service',
    grade: TaxEvidenceGrade.primary,
  ),
  OwnerLoanBenchmark(
    country: 'GB',
    id: 'gb.official-rate',
    mechanism:
        'A loan over £10,000 to a director or employee at less than the '
        'official rate is a taxable benefit on the difference, with Class 1A '
        'NIC for the company.',
    rateBps: 375,
    from: DateTime.utc(2025, 4, 6),
    until: DateTime.utc(2027, 4, 5),
    sourceUrl: 'https://www.gov.uk/government/publications/rates-and-allowances-beneficial-loan-arrangements-hmrc-official-rates',
    grade: TaxEvidenceGrade.primary,
  ),
  OwnerLoanBenchmark(
    country: 'US',
    id: 'us.afr-short',
    mechanism:
        r'A below-market loan over $10,000 between a corporation and a '
        'shareholder imputes interest at the applicable federal rate '
        '(IRC §7872); a loan that is not bona fide is recast as wages or a '
        'dividend.',
    rateBps: 460,
    from: DateTime.utc(2026, 12),
    until: DateTime.utc(2026, 12, 31),
    sourceUrl: 'https://www.irs.gov/pub/irs-drop/rr-26-24.pdf',
    grade: TaxEvidenceGrade.primary,
  ),
  OwnerLoanBenchmark(
    country: 'CA',
    id: 'ca.prescribed',
    mechanism:
        'A shareholder or employee loan below the prescribed rate gives an '
        'imputed interest benefit (s80.4).',
    rateBps: 300,
    from: DateTime.utc(2026, 10),
    until: DateTime.utc(2026, 12, 31),
    sourceUrl: 'https://www.canada.ca/en/revenue-agency/services/tax/prescribed-interest-rates/2026-q4.html',
    grade: TaxEvidenceGrade.primary,
  ),
  OwnerLoanBenchmark(
    country: 'AU',
    id: 'au.div7a',
    mechanism:
        'A private company loan to a shareholder is an unfranked deemed '
        'dividend unless repaid or put on a complying Division 7A loan by '
        'the lodgment day.',
    rateBps: 837,
    from: DateTime.utc(2025, 7),
    until: DateTime.utc(2026, 6, 30),
    sourceUrl: 'https://www.ato.gov.au/tax-rates-and-codes/division-7a-benchmark-interest-rate',
    grade: TaxEvidenceGrade.primary,
  ),
  OwnerLoanBenchmark(
    country: 'AU',
    id: 'au.div7a',
    mechanism:
        'A private company loan to a shareholder is an unfranked deemed '
        'dividend unless repaid or put on a complying Division 7A loan by '
        'the lodgment day.',
    rateBps: 877,
    from: DateTime.utc(2026, 7),
    until: DateTime.utc(2027, 6, 30),
    sourceUrl: 'https://www.ato.gov.au/tax-rates-and-codes/division-7a-benchmark-interest-rate',
    grade: TaxEvidenceGrade.primary,
  ),
  OwnerLoanBenchmark(
    country: 'IE',
    id: 'ie.s438',
    mechanism:
        'A close company loan to a participator is taxed at 20% of the '
        'grossed-up loan, refundable when it is repaid.',
    rateBps: 2000,
    from: DateTime.utc(1997),
    until: null,
    sourceUrl: 'https://www.charteredaccountants.ie/taxsource/1997/en/act/pub/0039/nfg/sec0438-nfg.html',
    grade: TaxEvidenceGrade.primary,
  ),
  OwnerLoanBenchmark(
    country: 'JP',
    id: 'jp.officer-loan',
    mechanism:
        'Interest below the benchmark on a loan to an officer or employee is '
        'taxed as salary, with a ¥5,000 de minimis.',
    rateBps: 130,
    from: DateTime.utc(2026),
    until: DateTime.utc(2026, 12, 31),
    sourceUrl:
        'https://www.nta.go.jp/taxes/shiraberu/taxanswer/gensen/2606.htm',
    grade: TaxEvidenceGrade.primary,
  ),
  OwnerLoanBenchmark(
    country: 'ZA',
    id: 'za.official-rate',
    mechanism:
        'The official rate drives the deemed dividend on low-interest '
        'shareholder loans (s64E(4)), s7C and the fringe benefit.',
    rateBps: 825,
    from: DateTime.utc(2026, 10),
    until: null,
    sourceUrl:
        'https://www.sars.gov.za/legal-pub-irt-03-interest-rates-table-3',
    grade: TaxEvidenceGrade.primary,
  ),
  OwnerLoanBenchmark(
    country: 'SG',
    id: 'sg.director-loan',
    mechanism:
        'An interest-free loan to a director is employment income at '
        '3-month compounded SORA plus 1.5 points; a loan made purely as a '
        'shareholder is not.',
    rateBps: null,
    from: DateTime.utc(2026),
    until: null,
    sourceUrl: 'https://www.iras.gov.sg/media/docs/default-source/e-tax/etaxguide_iit_benefits_to_company_directors_from_interestfreeloan_2026-01-30.pdf',
    grade: TaxEvidenceGrade.primary,
  ),
  OwnerLoanBenchmark(
    country: 'FR',
    id: 'fr.tmp',
    mechanism:
        'Interest on a shareholder current account is deductible only up to '
        'the maximum rate, and only once the capital is fully paid up.',
    rateBps: 445,
    from: DateTime.utc(2026, 11, 30),
    until: DateTime.utc(2026, 12, 30),
    sourceUrl: 'https://www.legifiscal.fr/actualites-fiscales/4750-comptes-courants-associes-taux-maximum-deduction-interets-clotures-4e-trimestre-2026.html',
    grade: TaxEvidenceGrade.secondary,
  ),
  OwnerLoanBenchmark(
    country: 'NL',
    id: 'nl.excessive-borrowing',
    mechanism:
        'Debts to your own BVs above €500,000 on 31 December are taxed in '
        'box 2 as if distributed.',
    rateBps: null,
    from: DateTime.utc(2023),
    until: null,
    sourceUrl: 'https://www.sra.nl/nieuws/259001/advieswijzers/advieswijzer-dga-taks-lenen-bij-vennootschap-wet-excessief-lenen-2026',
    grade: TaxEvidenceGrade.secondary,
  ),
];

/// The benchmarks for [country] that apply on [day].
List<OwnerLoanBenchmark> ownerLoanBenchmarksOn(
  String country,
  DateTime day,
) => [
  for (final benchmark in ownerLoanBenchmarks)
    if (benchmark.country == country.toUpperCase() && benchmark.appliesOn(day))
      benchmark,
];

/// Drawing income now against borrowing now and drawing later to repay,
/// for the same amount in hand. Amounts are minor units of one currency.
@immutable
final class BorrowVersusDraw {
  const BorrowVersusDraw({
    required this.netNeedMinor,
    required this.grossNowMinor,
    required this.interestMinor,
    required this.grossLaterIfRateFallsMinor,
    required this.grossLaterIfRateStaysMinor,
  });

  /// What the person needs in hand.
  final int netNeedMinor;

  /// What must be drawn now, before tax, to have [netNeedMinor].
  final int grossNowMinor;

  /// Interest on the loan until it is repaid.
  final int interestMinor;

  /// What must be drawn later, before tax, to repay the loan and its
  /// interest, if the marginal rate falls as assumed.
  final int grossLaterIfRateFallsMinor;

  /// The same, if the marginal rate stays as it is now.
  final int grossLaterIfRateStaysMinor;

  int get taxNowMinor => grossNowMinor - netNeedMinor;
  int get taxLaterIfRateFallsMinor =>
      grossLaterIfRateFallsMinor - netNeedMinor - interestMinor;
  int get taxLaterIfRateStaysMinor =>
      grossLaterIfRateStaysMinor - netNeedMinor - interestMinor;

  /// What borrowing saves against drawing now if the rate falls: tax now,
  /// less tax and interest later. Negative when borrowing costs more.
  int get differenceIfRateFallsMinor =>
      grossNowMinor - grossLaterIfRateFallsMinor;

  /// The same if the rate does not fall: the interest, and the tax on the
  /// income drawn to pay it. Never positive.
  int get differenceIfRateStaysMinor =>
      grossNowMinor - grossLaterIfRateStaysMinor;
}

/// The gross amount that leaves [netMinor] after tax at [rateBps], rounded
/// up to a whole minor unit.
int grossForNet(int netMinor, int rateBps) {
  if (rateBps < 0 || rateBps >= 10000) {
    throw ArgumentError.value(rateBps, 'rateBps', 'must be 0 to 9999');
  }
  final keep = 10000 - rateBps;
  return (netMinor * 10000 + keep - 1) ~/ keep;
}

/// Compares drawing [netNeedMinor] now, taxed at [marginalRateNowBps],
/// with borrowing it at [loanRateBps] simple interest for [months] and
/// drawing the repayment later at [marginalRateLaterBps].
///
/// The result shows the rate-falls case and the rate-stays case together:
/// the saving depends entirely on the fall being real.
BorrowVersusDraw compareBorrowVersusDraw({
  required int netNeedMinor,
  required int marginalRateNowBps,
  required int marginalRateLaterBps,
  required int loanRateBps,
  required int months,
}) {
  if (netNeedMinor <= 0) {
    throw ArgumentError.value(netNeedMinor, 'netNeedMinor', 'must be > 0');
  }
  if (months <= 0 || loanRateBps < 0) {
    throw ArgumentError('A loan needs a term and a rate of 0 or more.');
  }
  // Simple interest, rounded half up.
  final interest = (netNeedMinor * loanRateBps * months + 60000) ~/ 120000;
  final repay = netNeedMinor + interest;
  return BorrowVersusDraw(
    netNeedMinor: netNeedMinor,
    grossNowMinor: grossForNet(netNeedMinor, marginalRateNowBps),
    interestMinor: interest,
    grossLaterIfRateFallsMinor: grossForNet(repay, marginalRateLaterBps),
    grossLaterIfRateStaysMinor: grossForNet(repay, marginalRateNowBps),
  );
}
