import 'package:meta/meta.dart';
import 'package:openbudget_core/src/tax/tax_model.dart';

/// Who is buying, for property purchase tax.
enum HomeBuyerKind {
  /// Has never owned a home anywhere in the world, buying to live in.
  firstTime,

  /// Replacing a main home, or otherwise owning only this one afterwards.
  mover,

  /// Will own more than one home after this purchase.
  additional,
}

/// One slice of a banded property tax.
@immutable
final class PropertyTaxBand {
  const PropertyTaxBand({required this.uptoMinor, required this.rateBps});

  /// The top of the slice, or null for everything above the last edge.
  final int? uptoMinor;
  final int rateBps;
}

/// One property tax rule table and where it came from.
@immutable
final class PropertyTaxTable {
  const PropertyTaxTable({
    required this.id,
    required this.region,
    required this.from,
    required this.standard,
    required this.firstTime,
    required this.firstTimeMaxPriceMinor,
    required this.additionalSurchargeBps,
    required this.nonResidentSurchargeBps,
    required this.sourceUrl,
    required this.grade,
  });

  /// Stable identifier: `gb-eng-ni.sdlt.2025-04-01`.
  final String id;

  /// `GB-ENG-NI` (England and Northern Ireland).
  final String region;

  /// First completion date the table applies to.
  final DateTime from;

  final List<PropertyTaxBand> standard;

  /// First-time buyer relief bands.
  final List<PropertyTaxBand> firstTime;

  /// Above this price first-time buyer relief does not apply at all.
  final int firstTimeMaxPriceMinor;

  /// Added to every band for a buyer who will own more than one home.
  final int additionalSurchargeBps;

  /// Added to every band for a buyer who is not UK resident.
  final int nonResidentSurchargeBps;

  final String sourceUrl;
  final TaxEvidenceGrade grade;
}

/// Stamp Duty Land Tax for England and Northern Ireland, for purchases
/// completing from 1 April 2025. In pence.
///
/// Checked against GOV.UK on 6 December 2026. Scotland (LBTT) and Wales
/// (LTT) have their own taxes, which are not modelled yet: [propertyTax]
/// answers null for them so nothing guesses.
final PropertyTaxTable sdltEnglandNi2025 = PropertyTaxTable(
  id: 'gb-eng-ni.sdlt.2025-04-01',
  region: 'GB-ENG-NI',
  from: DateTime.utc(2025, 4),
  standard: const [
    PropertyTaxBand(uptoMinor: 12500000, rateBps: 0),
    PropertyTaxBand(uptoMinor: 25000000, rateBps: 200),
    PropertyTaxBand(uptoMinor: 92500000, rateBps: 500),
    PropertyTaxBand(uptoMinor: 150000000, rateBps: 1000),
    PropertyTaxBand(uptoMinor: null, rateBps: 1200),
  ],
  firstTime: const [
    PropertyTaxBand(uptoMinor: 30000000, rateBps: 0),
    PropertyTaxBand(uptoMinor: 50000000, rateBps: 500),
  ],
  firstTimeMaxPriceMinor: 50000000,
  additionalSurchargeBps: 500,
  nonResidentSurchargeBps: 200,
  sourceUrl:
      'https://www.gov.uk/stamp-duty-land-tax/residential-property-rates',
  grade: TaxEvidenceGrade.primary,
);

/// The day the property tax tables were last checked.
final DateTime propertyTaxVerifiedOn = DateTime.utc(2026, 12, 6);

/// Property tax on one purchase, with the table that produced it.
@immutable
final class PropertyTaxResult {
  const PropertyTaxResult({
    required this.taxMinor,
    required this.table,
    required this.firstTimeReliefApplied,
    required this.firstTimeReliefLostAbovePrice,
  });

  final int taxMinor;
  final PropertyTaxTable table;
  final bool firstTimeReliefApplied;

  /// True when the buyer is a first-time buyer but the price is above the
  /// relief's limit, so standard rates apply to the whole price.
  final bool firstTimeReliefLostAbovePrice;
}

int _banded(int priceMinor, List<PropertyTaxBand> bands, int surchargeBps) {
  var tax = 0;
  var lower = 0;
  for (final band in bands) {
    final upper = band.uptoMinor;
    final top = upper == null || priceMinor < upper ? priceMinor : upper;
    if (top > lower) {
      // Pence, rounded down per slice; HMRC rounds the total down to the
      // pound below.
      tax += (top - lower) * (band.rateBps + surchargeBps) ~/ 10000;
    }
    if (upper == null || priceMinor <= upper) break;
    lower = upper;
  }
  return tax;
}

/// Property purchase tax on a home in [region] at [priceMinor], or null
/// when no table covers that region or date.
///
/// [region] is `GB-ENG`, `GB-NIR` or `GB-ENG-NI`. Prices are in pence.
/// The total is rounded down to the whole pound, as HMRC's calculator
/// does.
PropertyTaxResult? propertyTax({
  required String region,
  required int priceMinor,
  required HomeBuyerKind buyer,
  required DateTime completion,
  bool nonResident = false,
}) {
  const covered = {'GB-ENG', 'GB-NIR', 'GB-ENG-NI'};
  if (!covered.contains(region.toUpperCase())) return null;
  final table = sdltEnglandNi2025;
  if (completion.isBefore(table.from)) return null;

  final surcharge =
      (buyer == HomeBuyerKind.additional ? table.additionalSurchargeBps : 0) +
      (nonResident ? table.nonResidentSurchargeBps : 0);
  final reliefAllowed =
      buyer == HomeBuyerKind.firstTime &&
      priceMinor <= table.firstTimeMaxPriceMinor;
  final pence = _banded(
    priceMinor,
    reliefAllowed ? table.firstTime : table.standard,
    surcharge,
  );
  return PropertyTaxResult(
    taxMinor: pence - pence % 100,
    table: table,
    firstTimeReliefApplied: reliefAllowed,
    firstTimeReliefLostAbovePrice:
        buyer == HomeBuyerKind.firstTime && !reliefAllowed,
  );
}

/// Every cash cost of buying a home besides the deposit.
@immutable
final class BuyingCosts {
  const BuyingCosts({
    required this.propertyTaxMinor,
    this.legalFeesMinor = 0,
    this.surveyMinor = 0,
    this.brokerFeeMinor = 0,
    this.productFeeUpfrontMinor = 0,
    this.movingMinor = 0,
  });

  /// Null when the tax is unknown for the region: the total then leaves it
  /// out and says so.
  final int? propertyTaxMinor;
  final int legalFeesMinor;
  final int surveyMinor;
  final int brokerFeeMinor;

  /// A lender fee paid upfront rather than added to the loan.
  final int productFeeUpfrontMinor;
  final int movingMinor;

  int get totalMinor =>
      (propertyTaxMinor ?? 0) +
      legalFeesMinor +
      surveyMinor +
      brokerFeeMinor +
      productFeeUpfrontMinor +
      movingMinor;
}
