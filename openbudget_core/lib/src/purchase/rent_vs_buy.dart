import 'package:meta/meta.dart';
import 'package:openbudget_core/src/purchase/home_value.dart';
import 'package:openbudget_core/src/purchase/mortgage.dart';

/// One year of the rent-or-buy comparison.
@immutable
final class RentBuyYear {
  const RentBuyYear({
    required this.year,
    required this.buyWealthMinor,
    required this.rentWealthMinor,
    required this.rentPaidMinor,
    required this.interestPaidMinor,
  });

  final int year;

  /// Equity plus savings, on the buying path.
  final int buyWealthMinor;

  /// Savings, on the renting path.
  final int rentWealthMinor;

  /// Rent paid so far on the renting path.
  final int rentPaidMinor;

  /// Mortgage interest paid so far on the buying path.
  final int interestPaidMinor;

  int get differenceMinor => buyWealthMinor - rentWealthMinor;
}

/// Buying against renting, both starting with the same cash.
///
/// The buyer spends the deposit and buying costs, then pays the mortgage
/// and running costs; the renter keeps the cash invested and pays rent.
/// Whichever path costs less in a month saves the difference at
/// [savingsRateBps]. Selling costs are taken off the buyer's equity, so
/// the comparison is what each would hold if they stopped that year.
///
/// The answer depends heavily on house price growth, rent growth and the
/// savings rate, so callers show it for every growth case.
List<RentBuyYear> compareRentAndBuy({
  required MortgageResult mortgage,
  required GrowthScenario growth,
  required int upfrontCashMinor,
  required int monthlyRunningCostsMinor,
  required int monthlyRentMinor,
  required int rentGrowthBps,
  required int savingsRateBps,
  int sellingCostBps = 150,
  int years = 10,
}) {
  final rows = <RentBuyYear>[];
  // Both start with the upfront cash; the renter invests it.
  var rentSavings = upfrontCashMinor.toDouble();
  var buySavings = 0.0;
  var rent = monthlyRentMinor.toDouble();
  final monthlyGrowth = savingsRateBps / 120000;
  var rentPaid = 0.0;
  var interestPaid = 0;

  for (var month = 1; month <= years * 12; month++) {
    rentSavings *= 1 + monthlyGrowth;
    buySavings *= 1 + monthlyGrowth;
    final row = month <= mortgage.schedule.length
        ? mortgage.schedule[month - 1]
        : null;
    final buyOut = (row?.outgoingMinor ?? 0) + monthlyRunningCostsMinor;
    interestPaid += row?.interestMinor ?? 0;
    rentPaid += rent;
    final difference = buyOut - rent;
    if (difference > 0) {
      rentSavings += difference;
    } else {
      buySavings -= difference;
    }
    if (month % 12 == 0) {
      final year = month ~/ 12;
      final value = valueAfterMonths(
        mortgage.scenario.priceMinor,
        growth.annualGrowthBps,
        month,
      );
      final selling = value * sellingCostBps ~/ 10000;
      final equity = value - selling - mortgage.balanceAfter(month);
      rows.add(
        RentBuyYear(
          year: year,
          buyWealthMinor: equity + buySavings.round(),
          rentWealthMinor: rentSavings.round(),
          rentPaidMinor: rentPaid.round(),
          interestPaidMinor: interestPaid,
        ),
      );
      rent *= 1 + rentGrowthBps / 10000;
    }
  }
  return rows;
}

/// The first year buying leaves more wealth than renting, or null within
/// the years compared.
int? breakEvenYear(List<RentBuyYear> rows) {
  for (final row in rows) {
    if (row.differenceMinor >= 0) return row.year;
  }
  return null;
}
