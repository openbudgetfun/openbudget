import 'package:openbudget_core/src/generated/protocol.dart';

/// Default deadlines and price stages for a fine, penalty or fee notice,
/// from the rules in `openbudget_server/knowledge/gb/fines/` and
/// `.claude/skills/fines-and-fees/`.
///
/// Day counts are conservative: "within 14 days" of the notice date gives a
/// last day 13 days after it, so a reminder is never late. A date printed
/// on the letter always wins over a default one, and amounts owed round up
/// so the cost of missing a date is never understated.

/// Days, counted from the notice date as day one, for a council PCN's
/// reduced amount when it was put on the vehicle.
const int pcnReducedDays = 14;

/// The same for a council PCN sent by post from a camera.
const int pcnReducedDaysByPost = 21;

/// Days to pay the full amount or to challenge a council PCN, and to return
/// a Section 172 notice or pay a fixed penalty.
const int noticeFullDays = 28;

/// Days for the reduced amount of a private parking charge.
const int privateReducedDays = 14;

/// Days to appeal a private parking charge to the operator.
const int privateAppealDays = 28;

/// The share of a council PCN or fixed penalty owed once it goes unpaid,
/// in basis points (a 50% increase).
const int unpaidIncreaseBasisPoints = 15000;

/// The share of a council PCN owed within the reduced period, in basis
/// points (a 50% reduction).
const int pcnReducedBasisPoints = 5000;

/// The share of a private parking charge owed within the reduced period,
/// in basis points (a 40% reduction).
const int privateReducedBasisPoints = 6000;

/// Reminder offsets in days before a deadline.
const List<int> reminderDaysBefore = <int>[7, 3, 1, 0];

/// A notice's stages and deadlines.
typedef NoticeSchedule = ({
  List<NoticeStage> stages,
  List<NoticeDeadline> deadlines,
});

/// The last civil day of a period of [days] that starts on [start].
DateTime lastDayOf(DateTime start, int days) =>
    DateTime.utc(start.year, start.month, start.day + days - 1);

/// [amountMinor] times [basisPoints] / 10000, rounded up.
int shareRoundedUp(int amountMinor, int basisPoints) =>
    (amountMinor * basisPoints + 9999) ~/ 10000;

/// The default schedule for a notice of [kind] dated [issuedOn] with a full
/// amount of [fullAmountMinor].
///
/// [reducedAmountMinor] is the reduced amount printed on the letter, which
/// wins over the default share. [byPost] marks a council PCN sent by post,
/// which keeps its reduction for 21 days. [letterStages] and
/// [letterDeadlines] are the dates printed on the letter: printed stages
/// replace the default stages, and a default deadline is only added for an
/// action the letter does not date.
NoticeSchedule defaultNoticeSchedule({
  required NoticeKind kind,
  required DateTime issuedOn,
  required int fullAmountMinor,
  int? reducedAmountMinor,
  bool byPost = false,
  List<NoticeStage> letterStages = const <NoticeStage>[],
  List<NoticeDeadline> letterDeadlines = const <NoticeDeadline>[],
}) {
  final issued = DateTime.utc(issuedOn.year, issuedOn.month, issuedOn.day);
  final full = fullAmountMinor;
  final stages = <NoticeStage>[];
  final deadlines = <NoticeDeadline>[];

  void stage(int amount, DateTime? until, {bool upTo = false}) =>
      stages.add(NoticeStage(amountMinor: amount, until: until, upTo: upTo));
  void deadline(NoticeAction action, int days) => deadlines.add(
    NoticeDeadline(action: action, dueOn: lastDayOf(issued, days)),
  );

  switch (kind) {
    case NoticeKind.councilPcn:
      final reducedDays = byPost ? pcnReducedDaysByPost : pcnReducedDays;
      stage(
        reducedAmountMinor ?? shareRoundedUp(full, pcnReducedBasisPoints),
        lastDayOf(issued, reducedDays),
      );
      stage(full, lastDayOf(issued, noticeFullDays));
      stage(shareRoundedUp(full, unpaidIncreaseBasisPoints), null);
      deadline(NoticeAction.payReduced, reducedDays);
      deadline(NoticeAction.challenge, noticeFullDays);
      deadline(NoticeAction.pay, noticeFullDays);
    case NoticeKind.privateParkingCharge:
      stage(
        reducedAmountMinor ?? shareRoundedUp(full, privateReducedBasisPoints),
        lastDayOf(issued, privateReducedDays),
      );
      stage(full, null);
      deadline(NoticeAction.payReduced, privateReducedDays);
      deadline(NoticeAction.challenge, privateAppealDays);
    case NoticeKind.speedingNotice:
      deadline(NoticeAction.nameDriver, noticeFullDays);
    case NoticeKind.fixedPenalty:
      stage(full, lastDayOf(issued, noticeFullDays));
      stage(shareRoundedUp(full, unpaidIncreaseBasisPoints), null);
      deadline(NoticeAction.pay, noticeFullDays);
    case NoticeKind.courtFine ||
        NoticeKind.latePaymentFee ||
        NoticeKind.overdraftCharge ||
        NoticeKind.bankCharge ||
        NoticeKind.other:
      if (reducedAmountMinor != null && reducedAmountMinor < full) {
        // A reduction without a printed date has no default end.
        stage(reducedAmountMinor, null);
      }
  }

  final printedActions = {
    for (final printed in letterDeadlines) printed.action,
  };
  final merged = <NoticeDeadline>[
    for (final printed in letterDeadlines) printed.copyWith(fromLetter: true),
    for (final fallback in deadlines)
      if (!printedActions.contains(fallback.action)) fallback,
  ]..sort(_byDueThenAction);

  final chosenStages = letterStages.isNotEmpty
      ? (List<NoticeStage>.of(letterStages)..sort(_byUntil))
      : stages;
  return (stages: chosenStages, deadlines: merged);
}

int _byDueThenAction(NoticeDeadline a, NoticeDeadline b) {
  final byDate = a.dueOn.compareTo(b.dueOn);
  return byDate != 0 ? byDate : a.action.index.compareTo(b.action.index);
}

/// Open-ended stages sort last.
int _byUntil(NoticeStage a, NoticeStage b) {
  final aUntil = a.until;
  final bUntil = b.until;
  if (aUntil == null) return bUntil == null ? 0 : 1;
  if (bUntil == null) return -1;
  return aUntil.compareTo(bUntil);
}

/// Where a notice stands on a given day: what is owed now, until when, what
/// missing that date costs, and the next dated action.
final class NoticeOutlook {
  const NoticeOutlook({
    required this.dueNowMinor,
    required this.dueNowUpTo,
    required this.priceHoldsUntil,
    required this.nextAmountMinor,
    required this.nextUpTo,
    required this.nextDeadline,
    required this.daysLeft,
  });

  /// The amount owed today, or null when the notice has no stages.
  final int? dueNowMinor;

  /// Whether [dueNowMinor] is a ceiling.
  final bool dueNowUpTo;

  /// The last day [dueNowMinor] applies; null when it does not change.
  final DateTime? priceHoldsUntil;

  /// The amount owed the day after [priceHoldsUntil].
  final int? nextAmountMinor;

  /// Whether [nextAmountMinor] is a ceiling.
  final bool nextUpTo;

  /// The earliest action due today or later.
  final NoticeDeadline? nextDeadline;

  /// Days from today to [nextDeadline]: 0 on the day itself.
  final int? daysLeft;

  /// What paying after [priceHoldsUntil] adds, or null when nothing changes
  /// or the figure is unknown.
  int? get missCostMinor {
    final now = dueNowMinor;
    final next = nextAmountMinor;
    if (now == null || next == null || next <= now) return null;
    return next - now;
  }
}

/// The outlook for [stages] and [deadlines] on the civil date [today].
NoticeOutlook noticeOutlook({
  required List<NoticeStage> stages,
  required List<NoticeDeadline> deadlines,
  required DateTime today,
}) {
  final day = DateTime.utc(today.year, today.month, today.day);
  final ordered = List<NoticeStage>.of(stages)..sort(_byUntil);
  NoticeStage? current;
  NoticeStage? next;
  for (var i = 0; i < ordered.length; i++) {
    final until = ordered[i].until;
    if (until == null || !until.isBefore(day)) {
      current = ordered[i];
      next = i + 1 < ordered.length ? ordered[i + 1] : null;
      break;
    }
  }
  final upcoming = deadlines.where((d) => !d.dueOn.isBefore(day)).toList()
    ..sort(_byDueThenAction);
  final nextDeadline = upcoming.isEmpty ? null : upcoming.first;
  return NoticeOutlook(
    dueNowMinor: current?.amountMinor,
    dueNowUpTo: current?.upTo ?? false,
    priceHoldsUntil: next == null ? null : current?.until,
    nextAmountMinor: next?.amountMinor,
    nextUpTo: next?.upTo ?? false,
    nextDeadline: nextDeadline,
    daysLeft: nextDeadline?.dueOn.difference(day).inDays,
  );
}

/// The deadlines that earn a reminder on [today]: those 7, 3 or 1 days
/// away, or due today.
List<NoticeDeadline> remindersDue({
  required List<NoticeDeadline> deadlines,
  required DateTime today,
}) {
  final day = DateTime.utc(today.year, today.month, today.day);
  return [
    for (final deadline in deadlines)
      if (reminderDaysBefore.contains(deadline.dueOn.difference(day).inDays))
        deadline,
  ];
}
