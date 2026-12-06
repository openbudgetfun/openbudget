import 'package:meta/meta.dart';
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/invoices/invoice_import_service.dart';
import 'package:serverpod/serverpod.dart';

/// What handing an import's documents to invoicing did.
typedef DocumentHandOff = ({
  /// Customers invoicing created.
  int contacts,

  /// Sales invoices invoicing created. One it already had is not counted.
  int invoices,

  /// Bills and credit notes, which invoicing does not take.
  int leftOut,
});

/// Hands imported contacts and sales invoices to invoicing.
///
/// [InvoiceImportService.importInvoices] keeps each invoice's number,
/// amounts and dates as the other app printed them, never emails or
/// renumbers, moves the series' next number past the highest one imported,
/// and is idempotent on `sourceId`. It runs in the step's transaction, so
/// the documents commit with the step's progress or not at all.
///
/// Invoicing takes sales invoices only: supplier bills and credit notes are
/// counted as left out.
abstract final class DataImportDocuments {
  /// Writes [bundle]'s contacts and sales invoices to [entity].
  static Future<DocumentHandOff> handOff(
    Session session,
    Transaction transaction, {
    required Entity entity,
    required MigrationBundle bundle,
  }) async {
    final contacts = importedContacts(bundle);
    final invoices = importedInvoices(bundle);
    final leftOut = bundle.invoices.length - invoices.length;
    if (contacts.isEmpty && invoices.isEmpty) {
      return (contacts: 0, invoices: 0, leftOut: leftOut);
    }
    final result = await InvoiceImportService.importInvoices(
      session,
      entityId: entity.id!,
      contacts: contacts,
      invoices: invoices,
      transaction: transaction,
    );
    return (
      contacts: result.contactsCreated,
      invoices: result.invoicesCreated,
      leftOut: leftOut,
    );
  }

  /// The customers among [bundle]'s contacts: every contact that is not
  /// only a supplier.
  @visibleForTesting
  static List<ImportedContact> importedContacts(MigrationBundle bundle) => [
    for (final contact in bundle.contacts)
      if (contact.isCustomer || !contact.isSupplier)
        ImportedContact(
          sourceId: contact.sourceId,
          name: contact.name,
          email: contact.email,
          phone: contact.phone,
          taxNumber: contact.taxNumber,
          addressLines: [
            ...contact.addressLines,
            // A country invoicing cannot store as a code stays readable.
            if (_countryCode(contact.country) == null &&
                (contact.country?.trim().isNotEmpty ?? false))
              contact.country!.trim(),
          ],
          city: contact.city,
          region: contact.region,
          postalCode: contact.postalCode,
          countryCode: _countryCode(contact.country),
        ),
  ];

  /// [bundle]'s sales invoices, with each line's net amount.
  @visibleForTesting
  static List<ImportedInvoice> importedInvoices(MigrationBundle bundle) => [
    for (final invoice in bundle.invoices)
      if (invoice.kind == MigrationInvoiceKind.sales)
        ImportedInvoice(
          sourceId: invoice.sourceId,
          number: invoice.number,
          reference: invoice.reference,
          contactSourceId: invoice.contactSourceId,
          contactName: invoice.contactName,
          status: ImportedInvoiceStatus.values.byName(invoice.status.name),
          currencyCode: invoice.currencyCode,
          issueDate: invoice.issueDate,
          dueDate: invoice.dueDate ?? invoice.issueDate,
          taxInclusive: invoice.taxInclusive,
          lines: [
            for (final line in invoice.lines)
              ImportedInvoiceLine(
                description: line.description,
                quantity: line.quantity,
                unitAmount: line.unitAmount,
                // The bundle keeps a line as stated, which is gross on a
                // tax-inclusive invoice; invoicing takes it net.
                lineAmountMinor: invoice.taxInclusive
                    ? line.lineAmountMinor - line.taxAmountMinor
                    : line.lineAmountMinor,
                taxAmountMinor: line.taxAmountMinor,
              ),
          ],
          totalMinor: invoice.totalMinor,
          paidMinor: invoice.paidMinor,
        ),
  ];

  static String? _countryCode(String? country) {
    final text = country?.trim() ?? '';
    return RegExp(r'^[A-Za-z]{2}$').hasMatch(text) ? text.toUpperCase() : null;
  }
}
