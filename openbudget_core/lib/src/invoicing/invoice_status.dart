/// What an invoice's state means to the person who sent it, and when its
/// money is expected.
///
/// Only draft, issued and voided are stored. Sent, part paid, paid and
/// overdue are worked out from deliveries, payments and the due date, as the
/// double-entry-ledger skill asks ("status is derived where possible").
library;

/// The state stored on an invoice.
enum InvoiceLifecycle {
  /// Editable, no number, not sent.
  draft,

  /// Numbered and fixed. Only notes and reminders can change.
  issued,

  /// Cancelled after issue. The number is kept and never used again.
  voided,
}

/// What the invoice list shows.
enum InvoiceDisplayStatus {
  /// Still being written.
  draft,

  /// Issued but not yet emailed or marked as sent.
  awaitingPayment,

  /// Sent to the customer, not yet due, nothing paid.
  sent,

  /// Some of it is paid.
  partiallyPaid,

  /// Paid in full.
  paid,

  /// Past its due date with money still owed.
  overdue,

  /// Cancelled.
  voided,
}

/// Works out the status to show.
///
/// [today] and [dueDate] are calendar dates (UTC midnight) in the budget's
/// time zone. Overdue wins over part paid, because the money owed is late.
InvoiceDisplayStatus invoiceDisplayStatus({
  required InvoiceLifecycle lifecycle,
  required int totalMinor,
  required int paidMinor,
  required DateTime dueDate,
  required DateTime today,
  required bool sent,
}) {
  switch (lifecycle) {
    case InvoiceLifecycle.draft:
      return InvoiceDisplayStatus.draft;
    case InvoiceLifecycle.voided:
      return InvoiceDisplayStatus.voided;
    case InvoiceLifecycle.issued:
      final due = totalMinor - paidMinor;
      if (due <= 0) return InvoiceDisplayStatus.paid;
      if (dueDate.isBefore(today)) return InvoiceDisplayStatus.overdue;
      if (paidMinor > 0) return InvoiceDisplayStatus.partiallyPaid;
      return sent
          ? InvoiceDisplayStatus.sent
          : InvoiceDisplayStatus.awaitingPayment;
  }
}

/// The due date for payment terms of [termsDays] days after [issueDate].
DateTime invoiceDueDate(DateTime issueDate, int termsDays) {
  if (termsDays < 0) {
    throw ArgumentError.value(termsDays, 'termsDays', 'must be >= 0');
  }
  return DateTime.utc(
    issueDate.year,
    issueDate.month,
    issueDate.day + termsDays,
  );
}

/// Money an invoice is still expected to bring in.
class ExpectedInvoiceMoney {
  /// Creates an expectation.
  const ExpectedInvoiceMoney({
    required this.expectedOn,
    required this.amountMinor,
    required this.late,
  });

  /// The calendar date the money is expected: the due date, or today when it
  /// is already late.
  final DateTime expectedOn;

  /// What is still owed, in the invoice currency.
  final int amountMinor;

  /// Whether the due date has passed.
  final bool late;
}

/// When an issued invoice's unpaid money is expected, or null when nothing
/// more is expected (draft, void or paid).
///
/// A forecast treats a late invoice as arriving today rather than in the
/// past, and shows it as late so the person can chase it.
ExpectedInvoiceMoney? expectedInvoiceMoney({
  required InvoiceLifecycle lifecycle,
  required int totalMinor,
  required int paidMinor,
  required DateTime dueDate,
  required DateTime today,
}) {
  if (lifecycle != InvoiceLifecycle.issued) return null;
  final owed = totalMinor - paidMinor;
  if (owed <= 0) return null;
  final late = dueDate.isBefore(today);
  return ExpectedInvoiceMoney(
    expectedOn: late ? today : dueDate,
    amountMinor: owed,
    late: late,
  );
}

/// Days relative to the due date when a reminder goes to the customer:
/// three days before, on the day, then one, two and four weeks late.
const defaultInvoiceReminderOffsets = <int>[-3, 0, 7, 14, 28];

/// The reminder to send today, if any.
class InvoiceReminderStep {
  /// Creates a step.
  const InvoiceReminderStep({
    required this.offsetDays,
    required this.sentCountAfter,
    this.send = true,
  });

  /// Days from the due date of the step being sent: negative is before.
  final int offsetDays;

  /// The invoice's sent-reminder count once this one goes out. Missed
  /// earlier steps are skipped, so a customer never gets a burst.
  final int sentCountAfter;

  /// False when the step is only being skipped: it fell on or before the
  /// issue date, so the invoice itself already told the customer.
  final bool send;

  /// Whether this reminder is about a late payment.
  bool get late => offsetDays > 0;
}

/// Works out whether a reminder is due.
///
/// [sentCount] is how many steps have already gone, or been skipped. A step
/// before the invoice was issued is skipped, because the invoice itself
/// told the customer.
InvoiceReminderStep? dueInvoiceReminder({
  required DateTime dueDate,
  required DateTime issueDate,
  required DateTime today,
  required int sentCount,
  List<int> offsets = defaultInvoiceReminderOffsets,
}) {
  var reached = 0;
  for (final offset in offsets) {
    final on = DateTime.utc(dueDate.year, dueDate.month, dueDate.day + offset);
    if (!on.isAfter(today)) reached++;
  }
  if (reached <= sentCount) return null;
  final offset = offsets[reached - 1];
  final on = DateTime.utc(dueDate.year, dueDate.month, dueDate.day + offset);
  if (!on.isAfter(issueDate)) {
    // The step falls on or before the issue date: skip without sending.
    return InvoiceReminderStep(
      offsetDays: offset,
      sentCountAfter: reached,
      send: false,
    );
  }
  return InvoiceReminderStep(offsetDays: offset, sentCountAfter: reached);
}
