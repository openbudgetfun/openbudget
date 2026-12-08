import 'package:meta/meta.dart';

/// What a preference is about.
///
/// The person teaches the guide what matters to them; the plans weigh
/// reasons for a purchase by these, and the guide reads them before it
/// lays out a decision. Topics are broad on purpose, so one sentence such
/// as "driving clears my head" lands in [enjoyment] whatever the purchase.
enum PreferenceTopic {
  /// Where and how they want to live.
  home,

  /// Getting around: commuting, travel for work, reaching people.
  travel,

  /// Partner, children, parents, caring.
  family,

  /// Work and income: career moves, side projects, hours.
  work,

  /// What gives them energy: hobbies, driving, holidays.
  enjoyment,

  /// Safety nets: buffers, insurance, steady payments.
  security,

  /// Flexibility: being able to move, change jobs, take a break.
  freedom,

  /// Anything else.
  other,
}

/// How much one preference matters, from 0 (not at all) to 5 (a lot).
const int maxImportance = 5;

/// One thing the person has said matters to them.
@immutable
final class StatedPreference {
  const StatedPreference({
    required this.topic,
    required this.statement,
    required this.importance,
  }) : assert(
         importance >= 0 && importance <= maxImportance,
         'importance is 0 to 5',
       );

  final PreferenceTopic topic;

  /// The person's own words, kept short: "I need a car for work visits".
  final String statement;

  /// 0 to 5.
  final int importance;
}

/// A reason someone gives for a purchase, with what it is worth to them.
@immutable
final class PurchaseReason {
  const PurchaseReason({
    required this.topic,
    required this.label,
    this.monthlyValueMinor,
    this.importance,
  });

  final PreferenceTopic topic;
  final String label;

  /// What the reason is worth a month in money, when the person can put a
  /// figure on it: the taxi fares a car replaces, for example.
  final int? monthlyValueMinor;

  /// 0 to 5, when the person gave one. Null takes the importance of their
  /// saved preference on the same topic.
  final int? importance;
}

/// A reason with the importance the plan settled on and where it came from.
@immutable
final class WeighedReason {
  const WeighedReason({
    required this.reason,
    required this.importance,
    required this.fromPreference,
  });

  final PurchaseReason reason;
  final int importance;

  /// True when [importance] came from a saved preference rather than the
  /// reason itself.
  final bool fromPreference;
}

/// Weighs each reason by its own importance, or else by the highest saved
/// preference on its topic, or else 0. Sorted from most to least important.
List<WeighedReason> weighReasons(
  List<PurchaseReason> reasons,
  List<StatedPreference> preferences,
) {
  final byTopic = <PreferenceTopic, int>{};
  for (final preference in preferences) {
    final current = byTopic[preference.topic];
    if (current == null || preference.importance > current) {
      byTopic[preference.topic] = preference.importance;
    }
  }
  final weighed = [
    for (final reason in reasons)
      WeighedReason(
        reason: reason,
        importance: (reason.importance ?? byTopic[reason.topic] ?? 0).clamp(
          0,
          maxImportance,
        ),
        fromPreference:
            reason.importance == null && byTopic.containsKey(reason.topic),
      ),
  ]..sort((a, b) => b.importance.compareTo(a.importance));
  return weighed;
}
