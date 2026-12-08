import 'package:openbudget_core/src/generated/protocol.dart';
import 'package:openbudget_core/src/notices/notice_schedule.dart';

/// Reads past payments for fines and fees and works out what paying early
/// or on time could have kept, and what tracked notices did keep.
///
/// Every figure is per currency and never summed across currencies. A
/// saving is a ceiling ("up to") and rounds down, because a payment alone
/// does not say whether it was already the reduced amount.

/// One outgoing payment to read: a positive magnitude in minor units.
typedef FeePayment = ({
  DateTime date,
  int amountMinor,
  String currencyCode,
  String text,
});

/// A tracked notice as the review needs it.
typedef TrackedNotice = ({
  NoticeKind kind,
  NoticeStatus status,
  String currencyCode,
  int fullAmountMinor,
  int? paidMinor,
  DateTime issuedOn,
  DateTime? paidOn,
});

/// Patterns that place a payment's description or payee in a kind, checked
/// in order. Each is matched case-insensitively against the text with runs
/// of spaces collapsed.
final List<(NoticeKind, RegExp)> feePatterns = <(NoticeKind, RegExp)>[
  (
    NoticeKind.privateParkingCharge,
    RegExp(
      'parking ?eye|euro ?car ?parks|horizon parking|smart parking|'
      r'parking control management|\bukpc\b|uk parking control|'
      'excel parking|civil enforcement ltd|vehicle control services|'
      'premier park|met parking|highview parking|now parking|'
      r'\bapcoa\b.*charge|parking charge notice|private parking',
      caseSensitive: false,
    ),
  ),
  (
    NoticeKind.councilPcn,
    RegExp(
      r'\bpcns?\b|penalty charge|parking (fine|penalty|services)|'
      'bus lane|traffic enforcement|moving traffic|congestion charge|'
      r'\bulez\b|low emission|dart ?charge|london tribunals|'
      'council.*parking|parking.*council',
      caseSensitive: false,
    ),
  ),
  (
    NoticeKind.fixedPenalty,
    RegExp(
      r'fixed penalty|\bfpn\b|speeding|speed awareness|\bndors\b|'
      'penaltynotice|police.*penalty',
      caseSensitive: false,
    ),
  ),
  (
    NoticeKind.courtFine,
    RegExp(
      r'\bhmcts\b|magistrates|court fine|courts? service',
      caseSensitive: false,
    ),
  ),
  (
    NoticeKind.overdraftCharge,
    RegExp(
      r'overdraft|\bo/?d (interest|fee|charge)|unarranged',
      caseSensitive: false,
    ),
  ),
  (
    NoticeKind.latePaymentFee,
    RegExp(
      'late (payment )?(fee|charge)|late payment|default (fee|charge)|'
      'missed payment|over ?limit (fee|charge)',
      caseSensitive: false,
    ),
  ),
  (
    NoticeKind.bankCharge,
    RegExp(
      '(refused|unpaid|returned|bounced) (payment|item|transaction|'
      'direct debit|dd)s? (fee|charge)|(paid|unpaid) item (fee|charge)|'
      'returned (direct debit|dd|cheque)',
      caseSensitive: false,
    ),
  ),
];

/// The kind of fine or fee [text] names, or null when it names none.
NoticeKind? classifyFeeText(String text) {
  final flat = text.replaceAll(RegExp(r'\s+'), ' ');
  for (final (kind, pattern) in feePatterns) {
    if (pattern.hasMatch(flat)) return kind;
  }
  return null;
}

/// What the saving for a kind assumes. The review only offers a figure where
/// the rule makes the reduction a fixed share of what was paid.
String feeSavingAssumption(NoticeKind kind) => switch (kind) {
  NoticeKind.councilPcn =>
    'Council penalty charges are halved when paid within 14 days (21 by '
        'post). Up to half of each one paid at the full charge.',
  NoticeKind.privateParkingCharge =>
    'Private parking charges are reduced by 40% when paid within 14 days. '
        'Up to 40% of each one paid at the full charge.',
  NoticeKind.latePaymentFee =>
    'A late, missed or over-limit fee is avoided by paying on time, so the '
        'whole fee counts.',
  NoticeKind.bankCharge =>
    'A refused or unpaid payment fee is avoided by having the money in the '
        'account on the day, so the whole fee counts.',
  NoticeKind.fixedPenalty =>
    'A fixed penalty is a set amount. Only the 50% added after 28 days '
        'unpaid could have been kept, which a payment alone does not show.',
  NoticeKind.speedingNotice ||
  NoticeKind.courtFine ||
  NoticeKind.overdraftCharge ||
  NoticeKind.other => 'No saving can be read from the payments alone.',
};

/// Basis points of a paid amount that early or on-time action could have
/// kept, or null when no share follows from the rules.
int? _savingBasisPoints(NoticeKind kind) => switch (kind) {
  NoticeKind.councilPcn => 10000 - pcnReducedBasisPoints,
  NoticeKind.privateParkingCharge => 10000 - privateReducedBasisPoints,
  NoticeKind.latePaymentFee || NoticeKind.bankCharge => 10000,
  _ => null,
};

/// One kind's totals in one currency.
final class FeeLine {
  FeeLine(this.kind);

  final NoticeKind kind;
  int count = 0;
  int spentMinor = 0;

  /// Null when no saving follows from the rules for this kind.
  int? savingUpToMinor;
}

/// One currency's totals.
final class FeeCurrencyReview {
  FeeCurrencyReview(this.currencyCode);

  final String currencyCode;
  final Map<NoticeKind, FeeLine> lines = <NoticeKind, FeeLine>{};
  int hasSavedMinor = 0;

  int get spentMinor =>
      lines.values.fold(0, (total, line) => total + line.spentMinor);

  int get couldHaveSavedUpToMinor => lines.values.fold(
    0,
    (total, line) => total + (line.savingUpToMinor ?? 0),
  );

  /// [couldHaveSavedUpToMinor] per month over [months], rounded down.
  int monthlyUpToMinor(int months) =>
      months <= 0 ? 0 : couldHaveSavedUpToMinor ~/ months;
}

/// Reviews [payments] and [notices] between [from] and [to], both civil
/// dates and inclusive.
///
/// A payment that matches a tracked notice (same currency and amount, paid
/// on or after the notice date and within 120 days) counts as spent but not
/// as a missed saving, because the notice's own outcome says what it kept.
List<FeeCurrencyReview> reviewFinesAndFees({
  required Iterable<FeePayment> payments,
  required Iterable<TrackedNotice> notices,
  required DateTime from,
  required DateTime to,
}) {
  final byCurrency = <String, FeeCurrencyReview>{};
  FeeCurrencyReview review(String code) =>
      byCurrency.putIfAbsent(code, () => FeeCurrencyReview(code));
  bool inWindow(DateTime date) => !date.isBefore(from) && !date.isAfter(to);

  final tracked = [
    for (final notice in notices)
      if (inWindow(notice.paidOn ?? notice.issuedOn)) notice,
  ];
  final matched = <TrackedNotice>{};

  for (final payment in payments) {
    if (payment.amountMinor <= 0 || !inWindow(payment.date)) continue;
    final kind = classifyFeeText(payment.text);
    if (kind == null) continue;
    final line = review(payment.currencyCode).lines.putIfAbsent(
      kind,
      () => FeeLine(kind),
    );
    final notice = _matchingNotice(tracked, matched, payment);
    if (notice != null) matched.add(notice);
    final share = _savingBasisPoints(kind);
    // A matched payment's saving is the notice's own outcome, counted below.
    final saving = share == null
        ? null
        : notice != null
        ? 0
        : payment.amountMinor * share ~/ 10000;
    line
      ..count += 1
      ..spentMinor += payment.amountMinor
      ..savingUpToMinor = saving == null
          ? line.savingUpToMinor
          : (line.savingUpToMinor ?? 0) + saving;
  }

  for (final notice in tracked) {
    final kept = keptByNotice(notice);
    if (kept > 0) review(notice.currencyCode).hasSavedMinor += kept;
  }

  return byCurrency.values.toList()
    ..sort((a, b) => a.currencyCode.compareTo(b.currencyCode));
}

/// What a tracked notice kept against its full amount: the reduction taken
/// when paid below it, or the whole amount when cancelled.
int keptByNotice(TrackedNotice notice) => switch (notice.status) {
  NoticeStatus.cancelled => notice.fullAmountMinor,
  NoticeStatus.paid =>
    notice.paidMinor != null && notice.paidMinor! < notice.fullAmountMinor
        ? notice.fullAmountMinor - notice.paidMinor!
        : 0,
  NoticeStatus.open || NoticeStatus.challenged || NoticeStatus.closed => 0,
};

TrackedNotice? _matchingNotice(
  List<TrackedNotice> tracked,
  Set<TrackedNotice> matched,
  FeePayment payment,
) {
  for (final notice in tracked) {
    if (matched.contains(notice) ||
        notice.currencyCode != payment.currencyCode ||
        notice.paidMinor != payment.amountMinor) {
      continue;
    }
    final days = payment.date.difference(notice.issuedOn).inDays;
    if (days >= 0 && days <= 120) return notice;
  }
  return null;
}
