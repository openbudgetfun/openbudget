import 'dart:typed_data';

import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/invoices/invoice_service.dart';
import 'package:serverpod/serverpod.dart';

/// Sales invoices: the business's details and brand, customers, drafts,
/// issuing, email, payments and voiding.
///
/// Every method requires sign-in and delegates to [InvoiceService], which
/// checks the caller owns the budget.
class InvoiceEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  /// The budget's invoice details, or unsaved defaults.
  Future<InvoiceProfileView> profile(Session session, UuidValue entityId) =>
      InvoiceService.profile(session, entityId);

  /// Saves the budget's invoice details.
  Future<InvoiceProfileView> saveProfile(
    Session session,
    UuidValue entityId,
    InvoiceProfileInput input,
  ) => InvoiceService.saveProfile(session, entityId, input);

  /// Sets the logo, a PNG or JPEG of at most 1 MB.
  Future<InvoiceProfileView> setLogo(
    Session session,
    UuidValue entityId,
    ByteData bytes,
  ) => InvoiceService.setLogo(session, entityId, bytes);

  /// Removes the logo.
  Future<InvoiceProfileView> clearLogo(Session session, UuidValue entityId) =>
      InvoiceService.clearLogo(session, entityId);

  /// The budget's customers.
  Future<List<Contact>> contacts(Session session, UuidValue entityId) =>
      InvoiceService.contacts(session, entityId);

  /// Creates or updates a customer.
  Future<Contact> saveContact(
    Session session,
    UuidValue entityId,
    ContactInput input,
  ) => InvoiceService.saveContact(session, entityId, input);

  /// Hides a customer from pickers.
  Future<void> archiveContact(Session session, UuidValue contactId) =>
      InvoiceService.archiveContact(session, contactId);

  /// Every invoice, newest first, with what is owed per currency.
  Future<InvoiceListView> list(Session session, UuidValue entityId) =>
      InvoiceService.list(session, entityId);

  /// One invoice.
  Future<InvoiceView> get(Session session, UuidValue invoiceId) =>
      InvoiceService.get(session, invoiceId);

  /// Creates or replaces a draft.
  Future<InvoiceView> saveDraft(
    Session session,
    UuidValue entityId,
    InvoiceDraftInput input,
  ) => InvoiceService.saveDraft(session, entityId, input);

  /// Deletes a draft.
  Future<void> deleteDraft(Session session, UuidValue invoiceId) =>
      InvoiceService.deleteDraft(session, invoiceId);

  /// Numbers and fixes a draft and stores its PDF.
  Future<InvoiceView> issue(Session session, UuidValue invoiceId) =>
      InvoiceService.issue(session, invoiceId);

  /// Emails the invoice to the customer, issuing a draft first.
  Future<InvoiceView> send(
    Session session,
    UuidValue invoiceId, {
    String? toEmail,
    String? message,
  }) => InvoiceService.send(
    session,
    invoiceId,
    toEmail: toEmail,
    message: message,
  );

  /// Records that the invoice was sent another way.
  Future<InvoiceView> markSent(Session session, UuidValue invoiceId) =>
      InvoiceService.markSent(session, invoiceId);

  /// Turns reminders to the customer on or off.
  Future<InvoiceView> setReminders(
    Session session,
    UuidValue invoiceId, {
    required bool enabled,
  }) => InvoiceService.setReminders(session, invoiceId, enabled: enabled);

  /// Records money received against the invoice.
  Future<InvoiceView> recordPayment(
    Session session,
    UuidValue invoiceId,
    int amountMinor,
    DateTime paidOn, {
    UuidValue? transactionId,
    String? note,
  }) => InvoiceService.recordPayment(
    session,
    invoiceId,
    amountMinor: amountMinor,
    paidOn: paidOn,
    transactionId: transactionId,
    note: note,
  );

  /// Removes a payment.
  Future<InvoiceView> removePayment(Session session, UuidValue paymentId) =>
      InvoiceService.removePayment(session, paymentId);

  /// Cancels an issued invoice, keeping its number.
  Future<InvoiceView> voidInvoice(
    Session session,
    UuidValue invoiceId, {
    String? reason,
  }) => InvoiceService.voidInvoice(session, invoiceId, reason: reason);

  /// Money issued invoices are still expected to bring in, for forecasts.
  Future<List<ExpectedInvoiceIncomeView>> expectedIncome(
    Session session,
    UuidValue entityId, {
    DateTime? until,
  }) => InvoiceService.expectedIncome(session, entityId, until: until);
}
