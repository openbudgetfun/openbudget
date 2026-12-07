import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart';

/// The words of a deadline reminder email: what is due, by when, and what
/// missing it costs, taken from the notice's own stages and deadlines.
abstract final class NoticeReminder {
  /// The subject and plain text for [notice] on the civil date [today], or
  /// null when no deadline earns a reminder that day.
  static ({String subject, String text})? compose(
    Notice notice, {
    required DateTime today,
  }) {
    final due = remindersDue(deadlines: notice.deadlines, today: today);
    if (due.isEmpty) return null;
    final outlook = noticeOutlook(
      stages: notice.stages,
      deadlines: notice.deadlines,
      today: today,
    );
    final deadline = due.first;
    final days = deadline.dueOn.difference(today).inDays;
    final when = days == 0
        ? 'today'
        : days == 1
        ? 'tomorrow'
        : 'in $days days';
    final date = civilLabel(deadline.dueOn);
    String money(int minor) => amountLabel(minor, notice.currencyCode);

    final action = actionLabel(deadline.action);
    final subject = '${_capitalised(action)} by $date: ${notice.issuer}';
    final lines = <String>[
      '${_capitalised(action)} $when, by $date.',
      if (outlook.dueNowMinor case final now?)
        'Due now: ${outlook.dueNowUpTo ? 'up to ' : ''}${money(now)}.',
      if (outlook.missCostMinor case final cost?)
        _missLine(
          after: civilLabel(outlook.priceHoldsUntil!),
          next:
              '${outlook.nextUpTo ? 'up to ' : ''}'
              '${money(outlook.nextAmountMinor!)}',
          cost: money(cost),
        ),
      if (deadline.action == NoticeAction.nameDriver) _section172Line,
      if (deadline.action == NoticeAction.challenge)
        'Paying ends a challenge, so a challenge goes in before any payment.',
      if (notice.reference case final reference?) 'Reference: $reference.',
      '',
      _guideLine,
      '',
      _whyLine,
      _guidanceLine,
    ];
    return (subject: subject, text: lines.join('\n'));
  }

  static String _missLine({
    required String after,
    required String next,
    required String cost,
  }) => 'After $after it becomes $next: missing the date costs $cost.';

  static const String _section172Line =
      'Not returning the Section 172 notice can mean 6 penalty points (MS90) '
      'and a court case.';
  static const String _guideLine =
      'OpenBudget shows the step-by-step guide on the notice. It never pays '
      'or submits anything for you.';
  static const String _whyLine =
      'You get this email because you asked OpenBudget to remind you about '
      'this notice. Turn reminders off on the notice to stop them.';
  static const String _guidanceLine =
      'This is guidance, not legal advice. Citizens Advice can help with your '
      'case for free.';

  /// What a deadline asks for, in lower case.
  static String actionLabel(NoticeAction action) => switch (action) {
    NoticeAction.payReduced => 'pay the reduced amount',
    NoticeAction.challenge => 'challenge or appeal',
    NoticeAction.appeal => 'appeal to the independent tribunal',
    NoticeAction.nameDriver => 'return the Section 172 notice',
    NoticeAction.respond => 'respond',
    NoticeAction.complain => 'complain to the business',
    NoticeAction.ombudsman => 'take the complaint to the ombudsman',
    NoticeAction.pay => 'pay',
  };

  /// A civil date such as "Mon 14 Dec 2026".
  static String civilLabel(DateTime date) {
    const days = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
    const months = [
      'Jan',
      'Feb',
      'Mar',
      'Apr',
      'May',
      'Jun',
      'Jul',
      'Aug',
      'Sep',
      'Oct',
      'Nov',
      'Dec',
    ];
    return '${days[date.weekday - 1]} ${date.day} ${months[date.month - 1]} '
        '${date.year}';
  }

  /// An amount with its currency code, such as "35.00 GBP".
  static String amountLabel(int minor, String currencyCode) {
    final decimals = CurrencyCode.tryParse(currencyCode)?.decimals ?? 2;
    return '${formatMinorUnits(minor, decimals)} $currencyCode';
  }

  static String _capitalised(String text) =>
      text.isEmpty ? text : '${text[0].toUpperCase()}${text.substring(1)}';
}
