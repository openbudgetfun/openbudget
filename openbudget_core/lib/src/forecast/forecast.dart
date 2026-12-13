/// Forecasts of the household's money under what-if scenarios: windfalls,
/// bonuses, raises, new costs and investments, side by side with today's
/// path.
///
/// Amounts are integers in one currency's minor units and rates are basis
/// points, as in `purchase`. The server fills the baseline from the ledger;
/// the Money guide, MCP and the app show the same results.
library;

export 'project.dart';
export 'what_if_events.dart';
