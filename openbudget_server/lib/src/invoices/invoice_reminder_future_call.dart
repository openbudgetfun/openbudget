import 'package:openbudget_server/src/invoices/invoice_service.dart';
import 'package:serverpod/serverpod.dart';

/// Emails customers the reminders that are due: three days before the due
/// date, on the day, then one, two and four weeks late. Runs hourly.
class InvoiceReminderFutureCall extends FutureCall {
  /// The stable identifier of the hourly schedule.
  static const identifier = 'invoice-reminders-hourly';

  /// How often the call runs.
  static const interval = Duration(hours: 1);

  /// Sends every reminder due now.
  Future<void> remind(Session session) async {
    final sent = await InvoiceService.sendDueReminders(session);
    if (sent > 0) session.log('[Invoices] Sent $sent reminders.');
  }
}
