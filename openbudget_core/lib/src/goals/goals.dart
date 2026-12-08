/// Life goals: what someone wants their money to do, what it takes a
/// month, where it could come from in their own spending, and what could
/// bring more money in.
///
/// Pure and exact where it can be: amounts are integers in one currency's
/// minor units and rates are basis points. Growth compounds in floating
/// point and rounds up to the minor unit, so a plan never asks for less
/// than it needs. Nothing here reads a clock, a network or a budget.
///
/// Nothing here recommends a product, an investment or a job. Pay figures
/// and side-income ideas are general information with their sources, and
/// growth figures are illustrations at the FCA's projection rates, never a
/// forecast.
library;

export 'goal_plan.dart';
export 'goal_sources.dart';
export 'goal_suggestions.dart';
export 'goal_templates.dart';
export 'income_ideas.dart';
export 'pay_benchmarks.dart';
