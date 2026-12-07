import 'package:meta/meta.dart';

/// A page the plan signposts or cites.
@immutable
final class PurchaseSource {
  const PurchaseSource({
    required this.id,
    required this.title,
    required this.url,
  });

  final String id;
  final String title;
  final String url;
}

/// Free, impartial pages and the regulators' own guidance, shown with
/// every home and car plan. Checked on 6 December 2026.
const List<PurchaseSource> purchaseSignposts = [
  PurchaseSource(
    id: 'moneyhelper-mortgage-advice',
    title: 'MoneyHelper: choosing a mortgage, shop around or get advice',
    url: 'https://www.moneyhelper.org.uk/en/homes/buying-a-home/choosing-a-mortgage-shop-around-or-get-advice',
  ),
  PurchaseSource(
    id: 'moneyhelper-repayment-options',
    title: 'MoneyHelper: mortgage repayment options',
    url: 'https://www.moneyhelper.org.uk/en/homes/buying-a-home/mortgage-repayment-options',
  ),
  PurchaseSource(
    id: 'fca-mortgage-advice',
    title: 'FCA: mortgage advice',
    url: 'https://www.fca.org.uk/consumers/mortgage-advice',
  ),
  PurchaseSource(
    id: 'moneyhelper-pcp',
    title: 'MoneyHelper: personal contract purchase (PCP)',
    url: 'https://www.moneyhelper.org.uk/en/everyday-money/buying-and-running-a-car/financing-buying-car-personal-contract-purchase-pcp',
  ),
  PurchaseSource(
    id: 'moneyhelper-hp',
    title: 'MoneyHelper: buying a car through hire purchase',
    url: 'https://www.moneyhelper.org.uk/en/everyday-money/buying-and-running-a-car/buying-a-car-through-hire-purchase',
  ),
];

/// Where the plans' market figures come from.
const List<PurchaseSource> purchaseEvidence = [
  PurchaseSource(
    id: 'ukhpi',
    title: 'HM Land Registry: UK House Price Index (Open Government Licence)',
    url: 'https://landregistry.data.gov.uk/app/ukhpi',
  ),
  PurchaseSource(
    id: 'sdlt-rates',
    title: 'GOV.UK: Stamp Duty Land Tax residential rates',
    url: 'https://www.gov.uk/stamp-duty-land-tax/residential-property-rates',
  ),
  PurchaseSource(
    id: 'fca-fg26-11',
    title: 'FCA FG26/11: high loan-to-income lending',
    url: 'https://www.fca.org.uk/publications/finalised-guidance/fg26-11-high-loan-income-lending',
  ),
  PurchaseSource(
    id: 'moneyfacts-low-deposit-2026-11',
    title:
        'Mortgage Solutions on Moneyfacts, 11 November 2026: average 95% LTV '
        'two-year fix 6.37%, five-year 6.33%',
    url: 'https://www.mortgagesolutions.co.uk/mortgage-news/2026/11/11/low-deposit-mortgage-availability-remains-elevated-despite-shorter-product-shelf-life/',
  ),
  PurchaseSource(
    id: 'leasing-depreciation-2026',
    title: 'Motoring Research on Leasing.com, May 2026: new cars lose 26.7% in year one',
    url: 'https://www.motoringresearch.com/car-news/average-first-new-car-depreciation/',
  ),
];

/// Typical market rates, for filling a plan before the person has a quote.
/// Averages only: no lender's product. Re-check monthly.
@immutable
final class TypicalRate {
  const TypicalRate({
    required this.id,
    required this.ltvBandBps,
    required this.fixMonths,
    required this.rateBps,
    required this.asOf,
    required this.sourceId,
  });

  final String id;
  final int ltvBandBps;
  final int fixMonths;
  final int rateBps;
  final DateTime asOf;
  final String sourceId;
}

final List<TypicalRate> typicalMortgageRates = [
  TypicalRate(
    id: 'gb.95ltv.2y',
    ltvBandBps: 9500,
    fixMonths: 24,
    rateBps: 637,
    asOf: DateTime.utc(2026, 11),
    sourceId: 'moneyfacts-low-deposit-2026-11',
  ),
  TypicalRate(
    id: 'gb.95ltv.5y',
    ltvBandBps: 9500,
    fixMonths: 60,
    rateBps: 633,
    asOf: DateTime.utc(2026, 11),
    sourceId: 'moneyfacts-low-deposit-2026-11',
  ),
  TypicalRate(
    id: 'gb.90ltv.2y',
    ltvBandBps: 9000,
    fixMonths: 24,
    rateBps: 619,
    asOf: DateTime.utc(2026, 11),
    sourceId: 'moneyfacts-low-deposit-2026-11',
  ),
  TypicalRate(
    id: 'gb.90ltv.5y',
    ltvBandBps: 9000,
    fixMonths: 60,
    rateBps: 609,
    asOf: DateTime.utc(2026, 11),
    sourceId: 'moneyfacts-low-deposit-2026-11',
  ),
];

/// The typical rate for a band and fix length, or null when none is held.
TypicalRate? typicalMortgageRate({
  required int ltvBandBps,
  required int fixMonths,
}) {
  for (final rate in typicalMortgageRates) {
    if (rate.ltvBandBps == ltvBandBps && rate.fixMonths == fixMonths) {
      return rate;
    }
  }
  return null;
}

/// The plain sentences every home plan carries, in payloads and on screen.
///
/// Recommending a particular mortgage to someone is regulated advice in the
/// UK (RAO article 53A; FCA PERG 4.6), and so is recommending a particular
/// car finance agreement through credit broking. A plan here compares the
/// person's own options side by side and never picks one.
const String _assumption1 =
    'Illustration from the figures entered, not a mortgage offer or advice. '
    'Lenders decide what they lend, at what rate, after their own checks.';

const String _assumption2 =
    'Interest is a twelfth of the yearly rate each month; lenders that '
    'charge daily differ slightly.';

const String _assumption3 =
    'House values follow the growth cases shown, which come from the local '
    'house price trend; real prices can fall.';

const String _assumption4 =
    'The stress line adds 3 percentage points to the deal rate. Lenders use '
    'their own stress rate.';

const String _assumption5 =
    'A mortgage adviser or broker can check which lenders would offer this. '
    'MoneyHelper explains the choices for free.';

const String _assumption6 =
    'Value after year one falls 15% a year unless a valuation is given; '
    'the first year uses the 26.7% average for new cars.';

const List<String> homePlanAssumptions = [
  _assumption1,
  _assumption2,
  _assumption3,
  _assumption4,
  _assumption5,
];

const List<String> carPlanAssumptions = [
  'Illustration from the figures entered, not a finance offer or advice.',
  _assumption6,
  'Payments use a twelfth of the APR each month; quotes with fees differ.',
  'A PCP handed back assumes the car is within its mileage and wear limits.',
];
