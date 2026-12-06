import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

final _due = DateTime.utc(2026, 12, 31);
final _issued = DateTime.utc(2026, 12);

InvoiceDisplayStatus _status({
  InvoiceLifecycle lifecycle = InvoiceLifecycle.issued,
  int paid = 0,
  DateTime? today,
  bool sent = true,
}) => invoiceDisplayStatus(
  lifecycle: lifecycle,
  totalMinor: 10000,
  paidMinor: paid,
  dueDate: _due,
  today: today ?? DateTime.utc(2026, 12, 15),
  sent: sent,
);

void main() {
  group('invoiceDisplayStatus', () {
    test('stored states', () {
      expect(
        _status(lifecycle: InvoiceLifecycle.draft),
        InvoiceDisplayStatus.draft,
      );
      expect(
        _status(lifecycle: InvoiceLifecycle.voided),
        InvoiceDisplayStatus.voided,
      );
    });

    test('derived states', () {
      expect(_status(sent: false), InvoiceDisplayStatus.awaitingPayment);
      expect(_status(), InvoiceDisplayStatus.sent);
      expect(_status(paid: 4000), InvoiceDisplayStatus.partiallyPaid);
      expect(_status(paid: 10000), InvoiceDisplayStatus.paid);
      expect(
        _status(paid: 4000, today: DateTime.utc(2027)),
        InvoiceDisplayStatus.overdue,
      );
      // Due today is not yet late.
      expect(_status(today: _due), InvoiceDisplayStatus.sent);
    });
  });

  test('invoiceDueDate adds calendar days across a month end', () {
    expect(
      invoiceDueDate(DateTime.utc(2026, 12, 15), 30),
      DateTime.utc(2027, 1, 14),
    );
  });

  group('expectedInvoiceMoney', () {
    test('expects the unpaid part on the due date', () {
      final money = expectedInvoiceMoney(
        lifecycle: InvoiceLifecycle.issued,
        totalMinor: 10000,
        paidMinor: 2500,
        dueDate: _due,
        today: DateTime.utc(2026, 12, 15),
      )!;

      expect(money.amountMinor, 7500);
      expect(money.expectedOn, _due);
      expect(money.late, isFalse);
    });

    test('a late invoice is expected today', () {
      final today = DateTime.utc(2027, 1, 9);
      final money = expectedInvoiceMoney(
        lifecycle: InvoiceLifecycle.issued,
        totalMinor: 10000,
        paidMinor: 0,
        dueDate: _due,
        today: today,
      )!;

      expect(money.expectedOn, today);
      expect(money.late, isTrue);
    });

    test('drafts, voids and paid invoices expect nothing', () {
      for (final lifecycle in [
        InvoiceLifecycle.draft,
        InvoiceLifecycle.voided,
      ]) {
        expect(
          expectedInvoiceMoney(
            lifecycle: lifecycle,
            totalMinor: 10000,
            paidMinor: 0,
            dueDate: _due,
            today: _issued,
          ),
          isNull,
        );
      }
      expect(
        expectedInvoiceMoney(
          lifecycle: InvoiceLifecycle.issued,
          totalMinor: 10000,
          paidMinor: 10000,
          dueDate: _due,
          today: _issued,
        ),
        isNull,
      );
    });
  });

  group('dueInvoiceReminder', () {
    InvoiceReminderStep? reminder(DateTime today, int sent) =>
        dueInvoiceReminder(
          dueDate: _due,
          issueDate: _issued,
          today: today,
          sentCount: sent,
        );

    test('nothing before three days ahead of the due date', () {
      expect(reminder(DateTime.utc(2026, 12, 27), 0), isNull);
    });

    test('sends each step once, in order', () {
      final before = reminder(DateTime.utc(2026, 12, 28), 0)!;
      expect(before.offsetDays, -3);
      expect(before.send, isTrue);
      expect(before.sentCountAfter, 1);
      expect(reminder(DateTime.utc(2026, 12, 29), 1), isNull);

      final onTheDay = reminder(_due, 1)!;
      expect(onTheDay.offsetDays, 0);
      expect(onTheDay.late, isFalse);

      final week = reminder(DateTime.utc(2027, 1, 7), 2)!;
      expect(week.offsetDays, 7);
      expect(week.late, isTrue);
    });

    test('skips missed steps so the customer never gets a burst', () {
      final step = reminder(DateTime.utc(2027, 1, 20), 0)!;

      expect(step.offsetDays, 14);
      expect(step.sentCountAfter, 4);
    });

    test('a step on or before the issue date is skipped, not sent', () {
      final step = dueInvoiceReminder(
        dueDate: DateTime.utc(2026, 12, 3),
        issueDate: DateTime.utc(2026, 12, 2),
        today: DateTime.utc(2026, 12, 2),
        sentCount: 0,
      )!;

      expect(step.send, isFalse);
      expect(step.sentCountAfter, 1);
    });
  });
}
