import 'package:openbudget_core/openbudget_core.dart' as core;
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:serverpod/serverpod.dart';

/// A customer read from another tool's export.
class ImportedContact {
  /// Creates an imported contact.
  const ImportedContact({
    required this.sourceId,
    required this.name,
    this.email,
    this.phone,
    this.taxNumber,
    this.addressLines = const [],
    this.city,
    this.region,
    this.postalCode,
    this.countryCode,
  });

  /// The contact's id in the other tool, or its name when it has none.
  final String sourceId;

  /// Name printed on invoices.
  final String name;

  /// Email address.
  final String? email;

  /// Phone number.
  final String? phone;

  /// VAT or tax number.
  final String? taxNumber;

  /// Street lines.
  final List<String> addressLines;

  /// Town or city.
  final String? city;

  /// County, state or region.
  final String? region;

  /// Postcode.
  final String? postalCode;

  /// ISO 3166-1 alpha-2 country.
  final String? countryCode;
}

/// One line of an imported invoice, as the other tool printed it.
class ImportedInvoiceLine {
  /// Creates an imported line.
  const ImportedInvoiceLine({
    required this.description,
    required this.quantity,
    required this.lineAmountMinor,
    required this.taxAmountMinor,
    this.unitAmount,
    this.taxRateBasisPoints = 0,
  });

  /// What was sold.
  final String description;

  /// Exact decimal quantity, such as `"1.5"`.
  final String quantity;

  /// Exact decimal unit price, such as `"12.3456"`. Only shown.
  final String? unitAmount;

  /// The line's net amount, as the other tool worked it out.
  final int lineAmountMinor;

  /// The line's tax, as the other tool worked it out.
  final int taxAmountMinor;

  /// The rate, when known.
  final int taxRateBasisPoints;
}

/// Lifecycle of an imported invoice, in the other tool's terms.
enum ImportedInvoiceStatus {
  /// Not yet approved.
  draft,

  /// Approved but not yet sent or approved for payment.
  awaitingApproval,

  /// Approved and unpaid or part paid.
  awaitingPayment,

  /// Paid in full.
  paid,

  /// Cancelled.
  voided,
}

/// A sales invoice read from another tool's export.
class ImportedInvoice {
  /// Creates an imported invoice.
  const ImportedInvoice({
    required this.sourceId,
    required this.status,
    required this.currencyCode,
    required this.issueDate,
    required this.dueDate,
    required this.lines,
    required this.totalMinor,
    required this.paidMinor,
    this.number,
    this.reference,
    this.contactSourceId,
    this.contactName,
    this.taxInclusive = false,
  });

  /// The invoice's id in the other tool, or its number.
  final String sourceId;

  /// The number it was issued under; kept as it is.
  final String? number;

  /// The customer's reference.
  final String? reference;

  /// The customer's [ImportedContact.sourceId].
  final String? contactSourceId;

  /// The customer's name, when no contact id is known.
  final String? contactName;

  /// Lifecycle in the other tool.
  final ImportedInvoiceStatus status;

  /// ISO 4217 code.
  final String currencyCode;

  /// Calendar dates at UTC midnight.
  final DateTime issueDate;

  /// Calendar date at UTC midnight.
  final DateTime dueDate;

  /// Whether the other tool's unit prices included tax.
  final bool taxInclusive;

  /// The lines, in order.
  final List<ImportedInvoiceLine> lines;

  /// The total, as the other tool worked it out.
  final int totalMinor;

  /// What had been paid by the time of the export.
  final int paidMinor;
}

/// What an import changed.
class InvoiceImportResult {
  /// Creates a result.
  const InvoiceImportResult({
    required this.contactsCreated,
    required this.contactsUpdated,
    required this.invoicesCreated,
    required this.invoicesSkipped,
    required this.nextNumber,
  });

  /// New customers.
  final int contactsCreated;

  /// Customers found by their source id and updated.
  final int contactsUpdated;

  /// New invoices.
  final int invoicesCreated;

  /// Invoices already imported earlier (same source id), left untouched.
  final int invoicesSkipped;

  /// The series' next counter after the import.
  final int nextNumber;
}

/// Brings past invoices and customers in from another tool, so the history
/// and the numbering carry on.
///
/// Imported invoices keep their numbers, amounts and dates exactly as the
/// other tool printed them. They are never emailed and never get reminders,
/// and no PDF is drawn until someone opens one. Importing the same export
/// twice changes nothing.
abstract final class InvoiceImportService {
  /// Imports [contacts], then [invoices], in one database transaction.
  ///
  /// Pass [transaction] to make the import part of a larger one, such as a
  /// whole-budget import that should commit or roll back together.
  static Future<InvoiceImportResult> importInvoices(
    Session session, {
    required UuidValue entityId,
    List<ImportedContact> contacts = const [],
    List<ImportedInvoice> invoices = const [],
    Transaction? transaction,
  }) {
    if (transaction != null) {
      return _import(session, entityId, contacts, invoices, transaction);
    }
    return session.db.transaction(
      (transaction) =>
          _import(session, entityId, contacts, invoices, transaction),
    );
  }

  static Future<InvoiceImportResult> _import(
    Session session,
    UuidValue entityId,
    List<ImportedContact> contacts,
    List<ImportedInvoice> invoices,
    Transaction transaction,
  ) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      transaction: transaction,
      lock: true,
      permission: EntityPermission.books,
    );
    if (entity.archivedAt != null) {
      throw ValidationException(
        message: 'An archived budget cannot import invoices.',
      );
    }

    var contactsCreated = 0;
    var contactsUpdated = 0;
    final contactIds = <String, Contact>{};
    for (final imported in contacts) {
      final name = imported.name.trim();
      if (name.isEmpty) continue;
      final address = [...imported.addressLines]
          .map((line) => line.trim())
          .where((line) => line.isNotEmpty)
          .join('\n');
      final existing = await Contact.db.findFirstRow(
        session,
        where: (table) =>
            table.entityId.equals(entityId) &
            table.sourceId.equals(imported.sourceId),
        transaction: transaction,
      );
      final fields = Contact(
        id: existing?.id,
        entityId: entityId,
        name: name,
        email: _clean(imported.email),
        phone: _clean(imported.phone),
        taxNumber: _clean(imported.taxNumber),
        addressLines: address.isEmpty ? null : address,
        city: _clean(imported.city),
        region: _clean(imported.region),
        postalCode: _clean(imported.postalCode),
        countryCode: _clean(imported.countryCode)?.toUpperCase(),
        sourceId: imported.sourceId,
        createdAt: existing?.createdAt ?? DateTime.now().toUtc(),
        updatedAt: DateTime.now().toUtc(),
      );
      final saved = existing == null
          ? await Contact.db.insertRow(
              session,
              fields,
              transaction: transaction,
            )
          : await Contact.db.updateRow(
              session,
              fields,
              transaction: transaction,
            );
      existing == null ? contactsCreated++ : contactsUpdated++;
      contactIds[imported.sourceId] = saved;
    }

    var created = 0;
    var skipped = 0;
    final numbers = <String>[];
    for (final imported in invoices) {
      if (!core.isCivilDate(imported.issueDate) ||
          !core.isCivilDate(imported.dueDate)) {
        throw ValidationException(
          message: 'Imported invoice ${imported.sourceId} has a bad date.',
        );
      }
      if (core.CurrencyCode.tryParse(imported.currencyCode) == null) {
        throw ValidationException(
          message:
              'Imported invoice ${imported.sourceId} uses an unsupported '
              'currency.',
        );
      }
      final existing = await Invoice.db.findFirstRow(
        session,
        where: (table) =>
            table.entityId.equals(entityId) &
            table.sourceId.equals(imported.sourceId),
        transaction: transaction,
      );
      if (existing != null) {
        skipped++;
        if (existing.number != null) numbers.add(existing.number!);
        continue;
      }
      final number = _clean(imported.number);
      if (number != null) {
        final clash = await Invoice.db.count(
          session,
          where: (table) =>
              table.entityId.equals(entityId) & table.number.equals(number),
          transaction: transaction,
        );
        if (clash > 0) {
          throw ValidationException(
            message:
                'Invoice number $number is already used in this budget. '
                'Rename it in the export, or remove the copy here.',
          );
        }
        numbers.add(number);
      }
      Contact? contact;
      final contactKey = imported.contactSourceId;
      if (contactKey != null) {
        contact =
            contactIds[contactKey] ??
            await Contact.db.findFirstRow(
              session,
              where: (table) =>
                  table.entityId.equals(entityId) &
                  table.sourceId.equals(contactKey),
              transaction: transaction,
            );
      }
      final status = switch (imported.status) {
        ImportedInvoiceStatus.draft ||
        ImportedInvoiceStatus.awaitingApproval => InvoiceStatus.draft,
        ImportedInvoiceStatus.voided => InvoiceStatus.voided,
        _ => InvoiceStatus.issued,
      };
      final subtotal = imported.lines.fold(
        0,
        (sum, line) => sum + line.lineAmountMinor,
      );
      final tax = imported.lines.fold(
        0,
        (sum, line) => sum + line.taxAmountMinor,
      );
      final total = imported.totalMinor;
      final paid = imported.status == ImportedInvoiceStatus.paid
          ? total
          : imported.paidMinor.clamp(0, total);
      final now = DateTime.now().toUtc();
      final invoice = await Invoice.db.insertRow(
        session,
        Invoice(
          entityId: entityId,
          contactId: contact?.id,
          status: status,
          number: status == InvoiceStatus.draft ? null : number,
          reference: _clean(imported.reference),
          currencyCode: imported.currencyCode.toUpperCase(),
          issueDate: imported.issueDate,
          dueDate: imported.dueDate,
          taxInclusive: imported.taxInclusive,
          taxRegistered: tax != 0,
          subtotalMinor: subtotal,
          taxMinor: tax,
          totalMinor: total,
          paidMinor: status == InvoiceStatus.issued ? paid : 0,
          customerName: contact?.name ?? _clean(imported.contactName),
          customerEmail: contact?.email,
          customerAddress: contact?.addressLines,
          customerTaxNumber: contact?.taxNumber,
          remindersEnabled: false,
          source: InvoiceSource.imported,
          sourceId: imported.sourceId,
          issuedAt: status == InvoiceStatus.draft ? null : now,
          // Already with the customer in the other tool.
          firstSentAt: status == InvoiceStatus.draft ? null : now,
          voidedAt: status == InvoiceStatus.voided ? now : null,
        ),
        transaction: transaction,
      );
      await InvoiceLine.db.insert(session, [
        for (var i = 0; i < imported.lines.length; i++)
          _line(invoice.id!, i, imported.lines[i], imported.currencyCode),
      ], transaction: transaction);
      if (status == InvoiceStatus.issued && paid > 0) {
        await InvoicePayment.db.insertRow(
          session,
          InvoicePayment(
            invoiceId: invoice.id!,
            amountMinor: paid,
            paidOn: imported.issueDate,
            note: 'Paid before import',
          ),
          transaction: transaction,
        );
      }
      created++;
    }

    var profile = await InvoiceProfile.db.findFirstRow(
      session,
      where: (table) => table.entityId.equals(entityId),
      transaction: transaction,
      lockMode: LockMode.forUpdate,
    );
    profile ??= await InvoiceProfile.db.insertRow(
      session,
      InvoiceProfile(entityId: entityId, tradingName: entity.name),
      transaction: transaction,
    );
    final next = core.nextCounterAfter(
      numbers,
      format: core.InvoiceNumberFormat(
        prefix: profile.numberPrefix,
        width: profile.numberWidth,
      ),
      currentNext: profile.nextNumber,
    );
    if (next != profile.nextNumber) {
      profile = await InvoiceProfile.db.updateRow(
        session,
        profile.copyWith(nextNumber: next, updatedAt: DateTime.now().toUtc()),
        transaction: transaction,
      );
    }

    return InvoiceImportResult(
      contactsCreated: contactsCreated,
      contactsUpdated: contactsUpdated,
      invoicesCreated: created,
      invoicesSkipped: skipped,
      nextNumber: profile.nextNumber,
    );
  }

  static InvoiceLine _line(
    UuidValue invoiceId,
    int position,
    ImportedInvoiceLine line,
    String currencyCode,
  ) {
    final decimals = core.CurrencyCode.tryParse(currencyCode)!.decimals;
    var quantity = core.parseQuantityThousandths(line.quantity);
    var unit = line.unitAmount == null
        ? null
        : core.parseMinorUnits(
            line.unitAmount!.replaceFirst('-', ''),
            decimals,
          );
    if (unit != null && line.unitAmount!.trim().startsWith('-')) unit = -unit;
    if (quantity == null || unit == null) {
      // A quantity or price the invoice model cannot hold exactly is shown
      // as one unit of the line amount, which keeps every total exact.
      quantity = 1000;
      unit = line.lineAmountMinor;
    }
    final kind = line.taxAmountMinor != 0 || line.taxRateBasisPoints > 0
        ? InvoiceLineTaxKind.standard
        : InvoiceLineTaxKind.noTax;
    return InvoiceLine(
      invoiceId: invoiceId,
      position: position,
      description: line.description.trim().isEmpty
          ? 'Item'
          : line.description.trim(),
      quantityThousandths: quantity,
      unitPriceMinor: unit,
      taxKind: kind,
      taxRateBasisPoints: line.taxRateBasisPoints,
      netMinor: line.lineAmountMinor,
      taxMinor: line.taxAmountMinor,
      grossMinor: line.lineAmountMinor + line.taxAmountMinor,
    );
  }

  static String? _clean(String? text) {
    final trimmed = text?.trim();
    return trimmed == null || trimmed.isEmpty ? null : trimmed;
  }
}
