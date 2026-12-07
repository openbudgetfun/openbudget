import 'package:meta/meta.dart';
import 'package:openbudget_core/src/goals/goal_templates.dart';
import 'package:openbudget_core/src/purchase/what_if.dart';

/// Why a goal is suggested, so the app can say it in its own words.
enum GoalSuggestionReason {
  /// Cash covers fewer months of bills and needs than MoneyHelper suggests.
  thinSafetyNet,

  /// Some spending already goes on travel and holidays.
  travelSpending,

  /// Rent is paid each month.
  paysRent,

  /// There is a safety net, no debt and money left over each month.
  spareMoney,
}

/// A goal the budget's own habits point to.
@immutable
final class GoalSuggestion {
  const GoalSuggestion({
    required this.kind,
    required this.reason,
    required this.sentence,
    this.amountMinor,
  });

  final GoalKind kind;
  final GoalSuggestionReason reason;

  /// Why, in one sentence without money formatting.
  final String sentence;

  /// The amount the sentence is about, a month, for the app to show.
  final int? amountMinor;
}

/// Months of bills and needs MoneyHelper suggests keeping.
const int safetyNetMonths = 3;

final RegExp _travel = RegExp(
  r'\b(holiday|travel(?! ?card)|flight|trip|vacation|hotel)',
  caseSensitive: false,
);
final RegExp _rent = RegExp(r'\brent\b', caseSensitive: false);

/// Goals [baseline] points to, most pressing first, leaving out any kind
/// in [existing].
List<GoalSuggestion> suggestGoals(
  Baseline baseline, {
  Set<GoalKind> existing = const {},
}) {
  final essentials = baseline.spending
      .where((l) => l.essential)
      .fold<int>(0, (sum, l) => sum + l.monthlyMinor);
  final surplus =
      baseline.monthlyIncomeMinor -
      baseline.monthlySpendingMinor -
      baseline.debts.fold<int>(0, (sum, d) => sum + d.monthlyPaymentMinor);
  final net = essentials > 0 && baseline.cashMinor >= 0
      ? baseline.cashMinor ~/ essentials
      : 0;
  final suggestions = <GoalSuggestion>[];

  if (essentials > 0 && net < safetyNetMonths) {
    suggestions.add(
      GoalSuggestion(
        kind: GoalKind.emergencyFund,
        reason: GoalSuggestionReason.thinSafetyNet,
        sentence: net == 0
            ? 'Your cash covers less than a month of bills and needs. '
                  'MoneyHelper suggests at least $safetyNetMonths.'
            : 'Your cash covers about $net '
                  '${net == 1 ? 'month' : 'months'} of bills and needs. '
                  'MoneyHelper suggests at least $safetyNetMonths.',
        amountMinor: essentials,
      ),
    );
  }

  final travel = baseline.spending
      .where((l) => _travel.hasMatch(l.name))
      .fold<int>(0, (sum, l) => sum + l.monthlyMinor);
  if (travel > 0) {
    suggestions.add(
      GoalSuggestion(
        kind: GoalKind.travel,
        reason: GoalSuggestionReason.travelSpending,
        sentence:
            'You already spend on travel each month. A goal turns it into '
            'the trips you want most.',
        amountMinor: travel,
      ),
    );
  }

  final rent = baseline.spending
      .where((l) => _rent.hasMatch(l.name))
      .fold<int>(0, (sum, l) => sum + l.monthlyMinor);
  if (rent > 0) {
    suggestions.add(
      GoalSuggestion(
        kind: GoalKind.firstHome,
        reason: GoalSuggestionReason.paysRent,
        sentence:
            'You pay rent each month. A deposit goal shows how long a first '
            'home would take.',
        amountMinor: rent,
      ),
    );
  }

  final owes = baseline.debts.any((d) => d.balanceMinor > 0);
  if (surplus > 0 && essentials > 0 && net >= safetyNetMonths && !owes) {
    suggestions.add(
      GoalSuggestion(
        kind: GoalKind.invest,
        reason: GoalSuggestionReason.spareMoney,
        sentence:
            'You have a safety net, no debts showing and money left over '
            'each month: the things MoneyHelper says to check before '
            'investing.',
        amountMinor: surplus,
      ),
    );
  }

  return [
    for (final suggestion in suggestions)
      if (!existing.contains(suggestion.kind)) suggestion,
  ];
}
