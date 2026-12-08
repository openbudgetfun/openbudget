/// Planning big purchases: mortgages, homes, cars, and what each would do
/// to the household's months and years.
///
/// Pure and exact where it can be: amounts are integers in one currency's
/// minor units and rates are basis points. Growth and depreciation compound
/// in floating point and round to the minor unit. Nothing here reads a
/// clock, a network or a budget; the server fills the inputs from the
/// ledger and market data, and the Money guide, MCP and the app all show
/// the same results.
///
/// Nothing here recommends a product. Results lay options side by side
/// with their assumptions and signposts (see `homePlanAssumptions`).
library;

export 'amortisation.dart';
export 'buying_costs.dart';
export 'car.dart';
export 'home_readiness.dart';
export 'home_value.dart';
export 'mortgage.dart';
export 'preferences.dart';
export 'purchase_guidance.dart';
export 'rent_vs_buy.dart';
export 'what_if.dart';
