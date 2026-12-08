import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:openbudget_core/openbudget_core.dart' as core;
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/fx_rates/fx_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/invoices/invoice_format.dart';
import 'package:openbudget_server/src/invoices/invoice_mail.dart';
import 'package:openbudget_server/src/invoices/invoice_pdf.dart';
import 'package:serverpod/serverpod.dart';

/// Invoices, their customers and the business details they print.
///
/// Every call checks the caller owns the entity. Drafts are freely edited;
/// issuing takes the next number from the profile row locked `FOR UPDATE`,
/// fixes the lines, amounts and both parties' details, and stores the PDF.
/// After that only payments, reminders and voiding change an invoice.
abstract final class InvoiceService {
  static const _storage = 'private';
  static const _maxLines = 200;
  static const _maxText = 2000;
  static const _maxDescription = 500;
  static const int _maxLogoBytes = 1024 * 1024;
  static final Random _random = Random.secure();

  // ---------------------------------------------------------------------------
  // Profile

  /// The entity's invoice profile, or an unsaved default built from the
  /// entity when the owner has not set one up yet.
  static Future<InvoiceProfileView> profile(
    Session session,
    UuidValue entityId,
  ) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    final saved = await _profileRow(session, entityId);
    return _profileView(
      session,
      saved ?? _defaultProfile(entity),
      saved != null,
    );
  }

  /// Creates or replaces the profile.
  static Future<InvoiceProfileView> saveProfile(
    Session session,
    UuidValue entityId,
    InvoiceProfileInput input,
  ) async {
    _checkProfile(input);
    final row = await session.db.transaction((transaction) async {
      final entity = await _writableEntity(
        session,
        entityId,
        transaction: transaction,
      );
      final existing = await _profileRow(
        session,
        entityId,
        transaction: transaction,
        lock: true,
      );
      final lowest = await _lowestNextNumber(
        session,
        entityId,
        prefix: input.numberPrefix,
        width: input.numberWidth,
        transaction: transaction,
      );
      if (input.nextNumber < lowest) {
        throw ValidationException(
          message:
              'The next invoice number must be $lowest or higher, because '
              'lower numbers in this series are already used.',
        );
      }
      final base = existing ?? _defaultProfile(entity);
      final updated = base.copyWith(
        tradingName: input.tradingName.trim(),
        legalName: _clean(input.legalName),
        address: _clean(input.address),
        email: _clean(input.email),
        phone: _clean(input.phone),
        website: _clean(input.website),
        taxRegistered: input.taxRegistered,
        taxNumber: _clean(input.taxNumber),
        companyNumber: _clean(input.companyNumber),
        paymentDetails: _clean(input.paymentDetails),
        footer: _clean(input.footer),
        accentColor: input.accentColor.trim().toUpperCase(),
        paymentTermsDays: input.paymentTermsDays,
        defaultTaxRateBasisPoints: input.defaultTaxRateBasisPoints,
        taxRounding: input.taxRounding,
        numberPrefix: input.numberPrefix,
        numberWidth: input.numberWidth,
        nextNumber: input.nextNumber,
        remindersEnabled: input.remindersEnabled,
        updatedAt: DateTime.now().toUtc(),
      );
      return existing == null
          ? InvoiceProfile.db.insertRow(
              session,
              updated,
              transaction: transaction,
            )
          : InvoiceProfile.db.updateRow(
              session,
              updated,
              transaction: transaction,
            );
    });
    return _profileView(session, row, true);
  }

  /// Sets the logo: a PNG or JPEG of at most 1 MB.
  static Future<InvoiceProfileView> setLogo(
    Session session,
    UuidValue entityId,
    ByteData bytes,
  ) async {
    final data = Uint8List.sublistView(bytes);
    if (data.isEmpty || data.length > _maxLogoBytes) {
      throw ValidationException(message: 'A logo must be at most 1 MB.');
    }
    final mime = _imageMime(data);
    if (mime == null) {
      throw ValidationException(message: 'A logo must be a PNG or JPEG.');
    }
    final entity = await _writableEntity(session, entityId);
    final token = _token();
    final path =
        'invoice-logos/${entity.id}/$token.${mime == 'image/png' ? 'png' : 'jpg'}';
    await session.storage.storeFile(
      storageId: _storage,
      path: path,
      byteData: bytes,
    );
    final row = await session.db.transaction((transaction) async {
      final existing = await _profileRow(
        session,
        entityId,
        transaction: transaction,
        lock: true,
      );
      final base = existing ?? _defaultProfile(entity);
      final updated = base.copyWith(
        logoPath: path,
        logoMimeType: mime,
        logoToken: token,
        updatedAt: DateTime.now().toUtc(),
      );
      return existing == null
          ? InvoiceProfile.db.insertRow(
              session,
              updated,
              transaction: transaction,
            )
          : InvoiceProfile.db.updateRow(
              session,
              updated,
              transaction: transaction,
            );
    });
    return _profileView(session, row, true);
  }

  /// Removes the logo. Invoices already issued keep theirs in their PDF.
  static Future<InvoiceProfileView> clearLogo(
    Session session,
    UuidValue entityId,
  ) async {
    await _writableEntity(session, entityId);
    final existing = await _profileRow(session, entityId);
    if (existing == null) return profile(session, entityId);
    final row = await InvoiceProfile.db.updateRow(
      session,
      existing.copyWith(
        // Serverpod's copyWith clears a field given an explicit null.
        // ignore: avoid_redundant_argument_values
        logoPath: null,
        // Clears the field, as above.
        // ignore: avoid_redundant_argument_values
        logoMimeType: null,
        // Clears the field, as above.
        // ignore: avoid_redundant_argument_values
        logoToken: null,
        updatedAt: DateTime.now().toUtc(),
      ),
    );
    return _profileView(session, row, true);
  }

  // ---------------------------------------------------------------------------
  // Contacts

  /// The entity's customers, by name.
  static Future<List<Contact>> contacts(
    Session session,
    UuidValue entityId,
  ) async {
    await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return Contact.db.find(
      session,
      where: (table) =>
          table.entityId.equals(entityId) &
          table.archivedAt.equals(null) &
          table.isCustomer.equals(true),
      orderBy: (table) => table.name,
    );
  }

  /// Creates or updates a customer.
  static Future<Contact> saveContact(
    Session session,
    UuidValue entityId,
    ContactInput input,
  ) async {
    final name = input.name.trim();
    if (name.isEmpty || name.length > 200) {
      throw ValidationException(message: 'A customer needs a name.');
    }
    final email = _clean(input.email);
    if (email != null && !_looksLikeEmail(email)) {
      throw ValidationException(message: 'That email address looks wrong.');
    }
    for (final text in [input.addressLines, input.phone, input.taxNumber]) {
      if (text != null && text.length > _maxText) {
        throw ValidationException(message: 'A customer detail is too long.');
      }
    }
    final country = _clean(input.countryCode)?.toUpperCase();
    if (country != null && !RegExp(r'^[A-Z]{2}$').hasMatch(country)) {
      throw ValidationException(message: 'Use a two-letter country code.');
    }
    await _writableEntity(session, entityId);
    final now = DateTime.now().toUtc();
    if (input.contactId == null) {
      return Contact.db.insertRow(
        session,
        Contact(
          entityId: entityId,
          name: name,
          email: email,
          phone: _clean(input.phone),
          taxNumber: _clean(input.taxNumber),
          addressLines: _clean(input.addressLines),
          city: _clean(input.city),
          region: _clean(input.region),
          postalCode: _clean(input.postalCode),
          countryCode: country,
        ),
      );
    }
    final existing = await Contact.db.findById(session, input.contactId!);
    if (existing == null || existing.entityId != entityId) {
      throw NotFoundException();
    }
    return Contact.db.updateRow(
      session,
      existing.copyWith(
        name: name,
        email: email,
        phone: _clean(input.phone),
        taxNumber: _clean(input.taxNumber),
        addressLines: _clean(input.addressLines),
        city: _clean(input.city),
        region: _clean(input.region),
        postalCode: _clean(input.postalCode),
        countryCode: country,
        updatedAt: now,
      ),
    );
  }

  /// Hides a customer from pickers. Their invoices keep their details.
  static Future<void> archiveContact(
    Session session,
    UuidValue contactId,
  ) async {
    final contact = await Contact.db.findById(session, contactId);
    if (contact == null) throw NotFoundException();
    await _writableEntity(session, contact.entityId);
    await Contact.db.updateRow(
      session,
      contact.copyWith(archivedAt: DateTime.now().toUtc()),
    );
  }

  // ---------------------------------------------------------------------------
  // Reading

  /// Every invoice of the entity, newest first, and what is owed.
  static Future<InvoiceListView> list(
    Session session,
    UuidValue entityId,
  ) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    final today = EntityClock.today(entity);
    final rows = await Invoice.db.find(
      session,
      where: (table) => table.entityId.equals(entityId),
      orderByList: (table) => [
        table.issueDate.desc(),
        table.createdAt.desc(),
      ],
    );
    final items = <InvoiceListItem>[];
    final totals = <String, (int, int, int)>{};
    for (final invoice in rows) {
      final state = _state(invoice, today);
      final due = invoice.status == InvoiceStatus.issued
          ? invoice.totalMinor - invoice.paidMinor
          : 0;
      items.add(
        InvoiceListItem(
          id: invoice.id!,
          number: invoice.number,
          customerName: invoice.customerName,
          currencyCode: invoice.currencyCode,
          totalMinor: invoice.totalMinor,
          amountDueMinor: due < 0 ? 0 : due,
          issueDate: invoice.issueDate,
          dueDate: invoice.dueDate,
          state: state,
        ),
      );
      final (outstanding, overdue, draft) =
          totals[invoice.currencyCode] ?? (0, 0, 0);
      totals[invoice.currencyCode] = (
        outstanding + (due > 0 ? due : 0),
        overdue + (state == InvoiceDisplayState.overdue ? due : 0),
        draft +
            (invoice.status == InvoiceStatus.draft ? invoice.totalMinor : 0),
      );
    }
    final codes = totals.keys.toList()..sort();
    return InvoiceListView(
      items: items,
      totals: [
        for (final code in codes)
          InvoiceCurrencyTotalView(
            currencyCode: code,
            outstandingMinor: totals[code]!.$1,
            overdueMinor: totals[code]!.$2,
            draftMinor: totals[code]!.$3,
          ),
      ],
    );
  }

  /// One invoice with its lines, payments, deliveries and checks.
  static Future<InvoiceView> get(Session session, UuidValue invoiceId) async {
    final (invoice, entity) = await _ownedInvoice(session, invoiceId);
    return _view(session, invoice, entity);
  }

  /// Money issued invoices are still expected to bring in, soonest first.
  /// A late invoice is expected today.
  static Future<List<ExpectedInvoiceIncomeView>> expectedIncome(
    Session session,
    UuidValue entityId, {
    DateTime? until,
  }) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    final today = EntityClock.today(entity);
    final rows = await Invoice.db.find(
      session,
      where: (table) =>
          table.entityId.equals(entityId) &
          table.status.equals(InvoiceStatus.issued),
    );
    final expected = <ExpectedInvoiceIncomeView>[];
    for (final invoice in rows) {
      final money = core.expectedInvoiceMoney(
        lifecycle: core.InvoiceLifecycle.issued,
        totalMinor: invoice.totalMinor,
        paidMinor: invoice.paidMinor,
        dueDate: invoice.dueDate,
        today: today,
      );
      if (money == null) continue;
      if (until != null && money.expectedOn.isAfter(until)) continue;
      expected.add(
        ExpectedInvoiceIncomeView(
          invoiceId: invoice.id!,
          number: invoice.number,
          customerName: invoice.customerName,
          currencyCode: invoice.currencyCode,
          amountMinor: money.amountMinor,
          expectedOn: money.expectedOn,
          late: money.late,
        ),
      );
    }
    expected.sort((a, b) => a.expectedOn.compareTo(b.expectedOn));
    return expected;
  }

  // ---------------------------------------------------------------------------
  // Drafts

  /// Creates a draft or replaces a draft's content.
  static Future<InvoiceView> saveDraft(
    Session session,
    UuidValue entityId,
    InvoiceDraftInput input,
  ) async {
    if (input.lines.length > _maxLines) {
      throw ValidationException(
        message: 'An invoice can have at most $_maxLines lines.',
      );
    }
    input.lines.forEach(_checkLineInput);
    for (final text in [input.reference, input.notes]) {
      if (text != null && text.length > _maxText) {
        throw ValidationException(message: 'A note or reference is too long.');
      }
    }
    final saved = await session.db.transaction((transaction) async {
      final entity = await _writableEntity(
        session,
        entityId,
        transaction: transaction,
      );
      final profile =
          await _profileRow(session, entityId, transaction: transaction) ??
          _defaultProfile(entity);
      Invoice? existing;
      if (input.invoiceId != null) {
        existing = await Invoice.db.findById(
          session,
          input.invoiceId!,
          transaction: transaction,
          lockMode: LockMode.forUpdate,
        );
        if (existing == null || existing.entityId != entityId) {
          throw NotFoundException();
        }
        if (existing.status != InvoiceStatus.draft) {
          throw ValidationException(
            message:
                'An issued invoice cannot be edited. Void it and make a new '
                'one instead.',
          );
        }
      }
      Contact? contact;
      if (input.contactId != null) {
        contact = await Contact.db.findById(
          session,
          input.contactId!,
          transaction: transaction,
        );
        if (contact == null || contact.entityId != entityId) {
          throw NotFoundException();
        }
      }
      final currency = (input.currencyCode ?? entity.baseCurrencyCode)
          .trim()
          .toUpperCase();
      if (core.CurrencyCode.tryParse(currency) == null) {
        throw ValidationException(message: 'Unsupported currency $currency.');
      }
      final today = EntityClock.today(entity);
      final issueDate = input.issueDate ?? today;
      _requireDate(issueDate, 'issue date');
      if (input.supplyDate != null) {
        _requireDate(input.supplyDate!, 'tax point');
      }
      final dueDate =
          input.dueDate ??
          core.invoiceDueDate(issueDate, profile.paymentTermsDays);
      _requireDate(dueDate, 'due date');
      if (dueDate.isBefore(issueDate)) {
        throw ValidationException(
          message: 'The due date cannot be before the issue date.',
        );
      }

      final totals = _totals(
        input.lines,
        input.taxInclusive,
        profile.taxRounding,
      );
      final now = DateTime.now().toUtc();
      final fields = Invoice(
        id: existing?.id,
        entityId: entityId,
        contactId: contact?.id,
        currencyCode: currency,
        issueDate: issueDate,
        supplyDate: input.supplyDate,
        dueDate: dueDate,
        reference: _clean(input.reference),
        notes: _clean(input.notes),
        taxInclusive: input.taxInclusive,
        taxRounding: profile.taxRounding,
        taxRegistered: profile.taxRegistered,
        subtotalMinor: totals.subtotalMinor,
        taxMinor: totals.taxMinor,
        totalMinor: totals.totalMinor,
        customerName: contact?.name,
        customerEmail: contact?.email,
        customerAddress: contact == null ? null : _contactAddress(contact),
        customerTaxNumber: contact?.taxNumber,
        remindersEnabled:
            input.remindersEnabled ??
            existing?.remindersEnabled ??
            profile.remindersEnabled,
        createdAt: existing?.createdAt ?? now,
        updatedAt: now,
      );
      final invoice = existing == null
          ? await Invoice.db.insertRow(
              session,
              fields,
              transaction: transaction,
            )
          : await Invoice.db.updateRow(
              session,
              fields,
              transaction: transaction,
            );
      await InvoiceLine.db.deleteWhere(
        session,
        where: (table) => table.invoiceId.equals(invoice.id),
        transaction: transaction,
      );
      await InvoiceLine.db.insert(session, [
        for (var i = 0; i < input.lines.length; i++)
          InvoiceLine(
            invoiceId: invoice.id!,
            position: i,
            description: input.lines[i].description.trim(),
            quantityThousandths: input.lines[i].quantityThousandths,
            unitPriceMinor: input.lines[i].unitPriceMinor,
            discountBasisPoints: input.lines[i].discountBasisPoints,
            taxKind: input.lines[i].taxKind,
            taxRateBasisPoints: input.lines[i].taxRateBasisPoints,
            netMinor: totals.lines[i].netMinor,
            taxMinor: totals.lines[i].taxMinor,
            grossMinor: totals.lines[i].grossMinor,
          ),
      ], transaction: transaction);
      return (invoice, entity);
    });
    return _view(session, saved.$1, saved.$2);
  }

  /// Deletes a draft. Issued invoices are voided instead.
  static Future<void> deleteDraft(Session session, UuidValue invoiceId) async {
    await session.db.transaction((transaction) async {
      final (invoice, _) = await _ownedInvoice(
        session,
        invoiceId,
        transaction: transaction,
        lock: true,
        write: true,
      );
      if (invoice.status != InvoiceStatus.draft) {
        throw ValidationException(
          message: 'Only a draft can be deleted. Void an issued invoice.',
        );
      }
      await Invoice.db.deleteRow(session, invoice, transaction: transaction);
    });
  }

  // ---------------------------------------------------------------------------
  // Issuing

  /// Numbers and fixes a draft, then draws and stores its PDF.
  static Future<InvoiceView> issue(Session session, UuidValue invoiceId) async {
    final issued = await session.db.transaction((transaction) async {
      final (invoice, entity) = await _ownedInvoice(
        session,
        invoiceId,
        transaction: transaction,
        lock: true,
        write: true,
      );
      if (invoice.status != InvoiceStatus.draft) {
        throw ValidationException(message: 'This invoice is already issued.');
      }
      final profile = await _profileRow(
        session,
        entity.id!,
        transaction: transaction,
        lock: true,
      );
      if (profile == null) {
        throw ValidationException(
          message:
              'Add your business details before issuing your first invoice.',
        );
      }
      final contact = invoice.contactId == null
          ? null
          : await Contact.db.findById(
              session,
              invoice.contactId!,
              transaction: transaction,
            );
      final lines = await _lines(
        session,
        invoice.id!,
        transaction: transaction,
      );
      final inputs = [for (final line in lines) _coreLine(line)];
      final totals = core.computeInvoiceTotals(
        inputs,
        taxInclusive: invoice.taxInclusive,
        rounding: _coreRounding(profile.taxRounding),
      );

      final sterling = await _taxCurrency(
        session,
        entity: entity,
        taxRegistered: profile.taxRegistered,
        currencyCode: invoice.currencyCode,
        taxPoint: invoice.supplyDate ?? invoice.issueDate,
        taxMinor: totals.taxMinor,
        totalMinor: totals.totalMinor,
        transaction: transaction,
      );

      final customerAddress = contact == null
          ? invoice.customerAddress
          : _contactAddress(contact);
      final check = core.checkInvoice(
        core.InvoiceFacts(
          countryCode: entity.countryCode,
          taxRegistered: profile.taxRegistered,
          supplierName: profile.tradingName,
          supplierAddress: profile.address,
          supplierTaxNumber: profile.taxNumber,
          customerName: contact?.name ?? invoice.customerName,
          customerAddress: customerAddress,
          currencyCode: invoice.currencyCode,
          lineDescriptions: [for (final line in lines) line.description],
          lines: inputs,
          totals: totals,
          issueDate: invoice.issueDate,
          supplyDate: invoice.supplyDate,
          taxInTaxCurrencyKnown: sterling.known,
          totalInTaxCurrencyMinor: sterling.totalMinor,
        ),
      );
      if (!check.ready) {
        throw ValidationException(
          message:
              'This invoice still needs: '
              '${check.missing.map(_requirementText).join(', ')}.',
        );
      }

      final format = core.InvoiceNumberFormat(
        prefix: profile.numberPrefix,
        width: profile.numberWidth,
      );
      var counter = profile.nextNumber;
      var number = format.format(counter);
      // An imported invoice may already hold the number; move past it.
      while (await Invoice.db.count(
            session,
            where: (table) =>
                table.entityId.equals(entity.id) & table.number.equals(number),
            transaction: transaction,
          ) >
          0) {
        counter++;
        number = format.format(counter);
      }
      await InvoiceProfile.db.updateRow(
        session,
        profile.copyWith(
          nextNumber: counter + 1,
          updatedAt: DateTime.now().toUtc(),
        ),
        transaction: transaction,
      );

      final now = DateTime.now().toUtc();
      final updated = await Invoice.db.updateRow(
        session,
        invoice.copyWith(
          status: InvoiceStatus.issued,
          number: number,
          taxRounding: profile.taxRounding,
          taxRegistered: profile.taxRegistered,
          subtotalMinor: totals.subtotalMinor,
          taxMinor: totals.taxMinor,
          totalMinor: totals.totalMinor,
          taxInTaxCurrencyMinor: sterling.taxMinor,
          taxCurrencyRate: sterling.rate,
          taxCurrencyRateDate: sterling.rateDate,
          customerName: contact?.name ?? invoice.customerName,
          customerEmail: contact?.email ?? invoice.customerEmail,
          customerAddress: customerAddress,
          customerTaxNumber: contact?.taxNumber ?? invoice.customerTaxNumber,
          supplierName: profile.tradingName,
          supplierAddress: profile.address,
          supplierTaxNumber: profile.taxRegistered ? profile.taxNumber : null,
          publicToken: _token(),
          issuedAt: now,
          updatedAt: now,
        ),
        transaction: transaction,
      );
      // Rounding per invoice may move pennies between lines: keep the stored
      // lines equal to what was issued.
      for (var i = 0; i < lines.length; i++) {
        final worked = totals.lines[i];
        if (lines[i].netMinor != worked.netMinor ||
            lines[i].taxMinor != worked.taxMinor) {
          await InvoiceLine.db.updateRow(
            session,
            lines[i].copyWith(
              netMinor: worked.netMinor,
              taxMinor: worked.taxMinor,
              grossMinor: worked.grossMinor,
            ),
            transaction: transaction,
          );
        }
      }
      return (updated, entity, profile);
    });
    final withPdf = await _storePdf(session, issued.$1, issued.$3);
    return _view(session, withPdf, issued.$2);
  }

  /// Emails the invoice, issuing it first when it is a draft.
  ///
  /// [toEmail] replaces the customer's address for this and later emails.
  static Future<InvoiceView> send(
    Session session,
    UuidValue invoiceId, {
    String? toEmail,
    String? message,
  }) async {
    var (invoice, entity) = await _ownedInvoice(
      session,
      invoiceId,
      write: true,
    );
    if (invoice.status == InvoiceStatus.voided) {
      throw ValidationException(message: 'A void invoice cannot be sent.');
    }
    final recipient = _clean(toEmail) ?? invoice.customerEmail;
    if (recipient == null || !_looksLikeEmail(recipient)) {
      throw ValidationException(
        message: 'Add the customer’s email address to send the invoice.',
      );
    }
    if (message != null && message.length > _maxText) {
      throw ValidationException(message: 'The message is too long.');
    }
    final mailer = InvoiceMailers.mailerFor(session);
    if (mailer == null) {
      throw ValidationException(
        message:
            'Invoice email is not set up yet. Download the PDF to send it '
            'yourself, then mark it as sent.',
      );
    }
    if (invoice.status == InvoiceStatus.draft) {
      await issue(session, invoiceId);
      (invoice, entity) = await _ownedInvoice(session, invoiceId);
    }
    if (recipient != invoice.customerEmail) {
      invoice = await Invoice.db.updateRow(
        session,
        invoice.copyWith(customerEmail: recipient),
      );
    }
    final profile =
        await _profileRow(session, entity.id!) ?? _defaultProfile(entity);
    invoice = await _ensurePdf(session, invoice, profile);
    await _deliver(
      session,
      mailer: mailer,
      invoice: invoice,
      entity: entity,
      profile: profile,
      kind: InvoiceDeliveryKind.invoice,
      message: _clean(message),
    );
    final fresh = await Invoice.db.findById(session, invoiceId);
    return _view(session, fresh!, entity);
  }

  /// Records that the owner sent the invoice another way.
  static Future<InvoiceView> markSent(
    Session session,
    UuidValue invoiceId,
  ) async {
    var (invoice, entity) = await _ownedInvoice(
      session,
      invoiceId,
      write: true,
    );
    if (invoice.status == InvoiceStatus.draft) {
      await issue(session, invoiceId);
      (invoice, entity) = await _ownedInvoice(session, invoiceId);
    }
    if (invoice.status == InvoiceStatus.voided) {
      throw ValidationException(message: 'A void invoice cannot be sent.');
    }
    await InvoiceDelivery.db.insertRow(
      session,
      InvoiceDelivery(
        invoiceId: invoice.id!,
        kind: InvoiceDeliveryKind.markedSent,
        succeeded: true,
        pdfSha256: invoice.pdfSha256,
      ),
    );
    final updated = await Invoice.db.updateRow(
      session,
      invoice.copyWith(
        firstSentAt: invoice.firstSentAt ?? DateTime.now().toUtc(),
        updatedAt: DateTime.now().toUtc(),
      ),
    );
    return _view(session, updated, entity);
  }

  /// Turns the customer's reminders on or off.
  static Future<InvoiceView> setReminders(
    Session session,
    UuidValue invoiceId, {
    required bool enabled,
  }) async {
    final (invoice, entity) = await _ownedInvoice(
      session,
      invoiceId,
      write: true,
    );
    final updated = await Invoice.db.updateRow(
      session,
      invoice.copyWith(
        remindersEnabled: enabled,
        updatedAt: DateTime.now().toUtc(),
      ),
    );
    return _view(session, updated, entity);
  }

  // ---------------------------------------------------------------------------
  // Payments and voiding

  /// Records money received. Overpayments are refused for now.
  static Future<InvoiceView> recordPayment(
    Session session,
    UuidValue invoiceId, {
    required int amountMinor,
    required DateTime paidOn,
    UuidValue? transactionId,
    String? note,
  }) async {
    _requireDate(paidOn, 'payment date');
    if (amountMinor <= 0) {
      throw ValidationException(message: 'A payment must be above zero.');
    }
    if (note != null && note.length > _maxText) {
      throw ValidationException(message: 'The note is too long.');
    }
    final result = await session.db.transaction((transaction) async {
      final (invoice, entity) = await _ownedInvoice(
        session,
        invoiceId,
        transaction: transaction,
        lock: true,
        write: true,
      );
      if (invoice.status != InvoiceStatus.issued) {
        throw ValidationException(
          message: 'Only an issued invoice can be paid.',
        );
      }
      final owed = invoice.totalMinor - invoice.paidMinor;
      if (amountMinor > owed) {
        throw ValidationException(
          message:
              'That is more than the '
              '${InvoiceFormat.money(owed, invoice.currencyCode)} still owed.',
        );
      }
      if (transactionId != null) {
        final rows = await session.db.unsafeQuery(
          'SELECT "entityId", "amountMinor" FROM "transaction" '
          'WHERE id = @id::uuid',
          parameters: QueryParameters.named({'id': transactionId.toString()}),
          transaction: transaction,
        );
        if (rows.isEmpty || rows.first[0].toString() != entity.id.toString()) {
          throw NotFoundException();
        }
        if ((rows.first[1]! as int) <= 0) {
          throw ValidationException(
            message: 'Link a payment to money coming in, not going out.',
          );
        }
      }
      await InvoicePayment.db.insertRow(
        session,
        InvoicePayment(
          invoiceId: invoice.id!,
          amountMinor: amountMinor,
          paidOn: paidOn,
          transactionId: transactionId,
          note: _clean(note),
        ),
        transaction: transaction,
      );
      final updated = await Invoice.db.updateRow(
        session,
        invoice.copyWith(
          paidMinor: invoice.paidMinor + amountMinor,
          updatedAt: DateTime.now().toUtc(),
        ),
        transaction: transaction,
      );
      return (updated, entity);
    });
    return _view(session, result.$1, result.$2);
  }

  /// Removes a payment, restoring what is owed exactly.
  static Future<InvoiceView> removePayment(
    Session session,
    UuidValue paymentId,
  ) async {
    final result = await session.db.transaction((transaction) async {
      final payment = await InvoicePayment.db.findById(
        session,
        paymentId,
        transaction: transaction,
      );
      if (payment == null) throw NotFoundException();
      final (invoice, entity) = await _ownedInvoice(
        session,
        payment.invoiceId,
        transaction: transaction,
        lock: true,
        write: true,
      );
      await InvoicePayment.db.deleteRow(
        session,
        payment,
        transaction: transaction,
      );
      final updated = await Invoice.db.updateRow(
        session,
        invoice.copyWith(
          paidMinor: invoice.paidMinor - payment.amountMinor,
          updatedAt: DateTime.now().toUtc(),
        ),
        transaction: transaction,
      );
      return (updated, entity);
    });
    return _view(session, result.$1, result.$2);
  }

  /// Cancels an issued invoice. Its number stays used.
  static Future<InvoiceView> voidInvoice(
    Session session,
    UuidValue invoiceId, {
    String? reason,
  }) async {
    final result = await session.db.transaction((transaction) async {
      final (invoice, entity) = await _ownedInvoice(
        session,
        invoiceId,
        transaction: transaction,
        lock: true,
        write: true,
      );
      if (invoice.status != InvoiceStatus.issued) {
        throw ValidationException(
          message: 'Only an issued invoice can be voided.',
        );
      }
      if (invoice.paidMinor != 0) {
        throw ValidationException(
          message: 'Remove its payments before voiding this invoice.',
        );
      }
      final updated = await Invoice.db.updateRow(
        session,
        invoice.copyWith(
          status: InvoiceStatus.voided,
          voidedAt: DateTime.now().toUtc(),
          voidReason: _clean(reason),
          remindersEnabled: false,
          updatedAt: DateTime.now().toUtc(),
        ),
        transaction: transaction,
      );
      return (updated, entity);
    });
    final profile =
        await _profileRow(session, result.$2.id!) ?? _defaultProfile(result.$2);
    final withPdf = await _storePdf(session, result.$1, profile);
    return _view(session, withPdf, result.$2);
  }

  // ---------------------------------------------------------------------------
  // Public links and reminders

  /// The stored PDF behind a customer's private link, or null.
  static Future<({Uint8List bytes, String filename})?> pdfForToken(
    Session session,
    String token,
  ) async {
    if (!_validToken(token)) return null;
    final invoice = await Invoice.db.findFirstRow(
      session,
      where: (table) => table.publicToken.equals(token),
    );
    if (invoice == null || invoice.status == InvoiceStatus.draft) return null;
    final entity = await Entity.db.findById(session, invoice.entityId);
    if (entity == null) return null;
    final profile =
        await _profileRow(session, entity.id!) ?? _defaultProfile(entity);
    final ready = await _ensurePdf(session, invoice, profile);
    final file = await _readFile(session, ready.pdfPath!);
    if (file == null) return null;
    final name = (ready.number ?? 'invoice').replaceAll(
      RegExp('[^A-Za-z0-9._-]'),
      '-',
    );
    return (bytes: file, filename: '$name.pdf');
  }

  /// A profile's logo behind its public name, or null.
  static Future<({Uint8List bytes, String mimeType})?> logoForToken(
    Session session,
    String token,
  ) async {
    if (!_validToken(token)) return null;
    final profile = await InvoiceProfile.db.findFirstRow(
      session,
      where: (table) => table.logoToken.equals(token),
    );
    final path = profile?.logoPath;
    if (profile == null || path == null) return null;
    final file = await _readFile(session, path);
    if (file == null) return null;
    return (
      bytes: file,
      mimeType: profile.logoMimeType ?? 'image/png',
    );
  }

  /// Sends every reminder due now. Run hourly by a future call; returns how
  /// many reminders went out.
  static Future<int> sendDueReminders(
    Session session, {
    DateTime? now,
  }) async {
    final mailer = InvoiceMailers.mailerFor(session);
    if (mailer == null) return 0;
    final instant = (now ?? DateTime.now()).toUtc();
    // The earliest step is three days before the due date; a day of slack
    // covers every time zone.
    final horizon = DateTime.utc(
      instant.year,
      instant.month,
      instant.day + 4,
    );
    final candidates = await Invoice.db.find(
      session,
      where: (table) =>
          table.status.equals(InvoiceStatus.issued) &
          table.remindersEnabled.equals(true) &
          table.customerEmail.notEquals(null) &
          table.firstSentAt.notEquals(null) &
          (table.dueDate <= horizon),
      limit: 500,
    );
    var sent = 0;
    for (final invoice in candidates) {
      if (invoice.paidMinor >= invoice.totalMinor) continue;
      final entity = await Entity.db.findById(session, invoice.entityId);
      if (entity == null || entity.archivedAt != null) continue;
      final today = EntityClock.today(entity, now: instant);
      final step = core.dueInvoiceReminder(
        dueDate: invoice.dueDate,
        issueDate: invoice.issueDate,
        today: today,
        sentCount: invoice.remindersSent,
      );
      if (step == null) continue;
      if (step.send) {
        final profile =
            await _profileRow(session, entity.id!) ?? _defaultProfile(entity);
        try {
          final ready = await _ensurePdf(session, invoice, profile);
          await _deliver(
            session,
            mailer: mailer,
            invoice: ready,
            entity: entity,
            profile: profile,
            kind: InvoiceDeliveryKind.reminder,
            today: today,
          );
          sent++;
        } on ValidationException {
          // Recorded as a failed delivery; try the next step later.
          continue;
        }
      }
      final fresh = await Invoice.db.findById(session, invoice.id!);
      if (fresh == null) continue;
      await Invoice.db.updateRow(
        session,
        fresh.copyWith(
          remindersSent: step.sentCountAfter,
          lastReminderAt: step.send ? instant : fresh.lastReminderAt,
        ),
      );
    }
    return sent;
  }

  // ---------------------------------------------------------------------------
  // Internals

  static Future<void> _deliver(
    Session session, {
    required InvoiceMailer mailer,
    required Invoice invoice,
    required Entity entity,
    required InvoiceProfile profile,
    required InvoiceDeliveryKind kind,
    String? message,
    DateTime? today,
  }) async {
    final viewUrl = _publicUrl(session, '/invoices/${invoice.publicToken}.pdf');
    if (viewUrl == null) {
      throw ValidationException(
        message:
            'The web server is not configured, so no invoice link can '
            'be made.',
      );
    }
    final day = today ?? EntityClock.today(entity);
    final owed = invoice.totalMinor - invoice.paidMinor;
    final late = invoice.dueDate.isBefore(day);
    final number = invoice.number ?? '';
    final name = invoice.supplierName ?? profile.tradingName;
    final amountDue = InvoiceFormat.money(owed, invoice.currencyCode);
    final dueText = InvoiceFormat.date(invoice.dueDate);
    final subject = switch (kind) {
      InvoiceDeliveryKind.reminder when late =>
        'Overdue: invoice $number from $name',
      InvoiceDeliveryKind.reminder =>
        'Reminder: invoice $number is due on $dueText',
      _ => 'Invoice $number from $name',
    };
    final preview = late
        ? '$amountDue was due on $dueText.'
        : '$amountDue due on $dueText.';
    final footer = [
      if (profile.legalName != null) profile.legalName!,
      if (profile.companyNumber != null)
        'Company number ${profile.companyNumber}',
      if (invoice.supplierTaxNumber != null)
        'VAT number ${invoice.supplierTaxNumber}',
    ].join(' · ');
    final mail = InvoiceMail(
      kind: kind == InvoiceDeliveryKind.reminder ? 'reminder' : 'invoice',
      to: invoice.customerEmail!,
      replyTo: profile.email,
      subject: subject,
      preview: preview,
      businessName: name,
      accentColor: profile.accentColor,
      logoUrl: profile.logoToken == null
          ? null
          : _publicUrl(session, '/invoices/logo/${profile.logoToken}'),
      customerName: invoice.customerName ?? '',
      invoiceNumber: number,
      total: InvoiceFormat.money(invoice.totalMinor, invoice.currencyCode),
      amountDue: amountDue,
      dueDate: dueText,
      late: late,
      viewUrl: viewUrl,
      message: message,
      paymentDetails: profile.paymentDetails,
      footer: footer.isEmpty ? null : footer,
    );
    String? failure;
    try {
      await mailer.send(mail);
    } on InvoiceMailException catch (error) {
      failure = error.reason;
    }
    await InvoiceDelivery.db.insertRow(
      session,
      InvoiceDelivery(
        invoiceId: invoice.id!,
        kind: kind,
        toEmail: mail.to,
        subject: subject,
        succeeded: failure == null,
        failure: failure,
        pdfSha256: invoice.pdfSha256,
      ),
    );
    if (failure != null) {
      throw ValidationException(
        message: 'The email could not be sent: $failure.',
      );
    }
    if (invoice.firstSentAt == null) {
      final fresh = await Invoice.db.findById(session, invoice.id!);
      if (fresh != null) {
        await Invoice.db.updateRow(
          session,
          fresh.copyWith(firstSentAt: DateTime.now().toUtc()),
        );
      }
    }
  }

  static Future<Invoice> _ensurePdf(
    Session session,
    Invoice invoice,
    InvoiceProfile profile,
  ) async {
    if (invoice.pdfPath != null) return invoice;
    return _storePdf(session, invoice, profile);
  }

  /// Draws the invoice's PDF and stores it under its own SHA-256, so every
  /// version sent stays kept.
  static Future<Invoice> _storePdf(
    Session session,
    Invoice invoice,
    InvoiceProfile profile,
  ) async {
    final bytes = await renderPdf(session, invoice, profile);
    final digest = sha256.convert(bytes).toString();
    final path = 'invoices/${invoice.entityId}/${invoice.id}/$digest.pdf';
    await session.storage.storeFile(
      storageId: _storage,
      path: path,
      byteData: ByteData.sublistView(bytes),
    );
    final fresh = await Invoice.db.findById(session, invoice.id!) ?? invoice;
    return Invoice.db.updateRow(
      session,
      fresh.copyWith(pdfPath: path, pdfSha256: digest),
    );
  }

  /// The PDF bytes for [invoice], drawn now.
  static Future<Uint8List> renderPdf(
    Session session,
    Invoice invoice,
    InvoiceProfile profile,
  ) async {
    final lines = await _lines(session, invoice.id!);
    final entity = await Entity.db.findById(session, invoice.entityId);
    final check = _check(invoice, lines, entity?.countryCode ?? '');
    Uint8List? logo;
    if (profile.logoPath != null) {
      logo = await _readFile(session, profile.logoPath!);
    }
    return InvoicePdf.render(
      InvoicePdfData(
        invoice: invoice,
        lines: lines,
        taxSummary: _summary(lines),
        profile: profile,
        form: check.form.name,
        notes: check.notes,
        logo: logo,
      ),
    );
  }

  static Future<InvoiceView> _view(
    Session session,
    Invoice invoice,
    Entity entity,
  ) async {
    final lines = await _lines(session, invoice.id!);
    final payments = await InvoicePayment.db.find(
      session,
      where: (table) => table.invoiceId.equals(invoice.id),
      orderBy: (table) => table.paidOn,
    );
    final deliveries = await InvoiceDelivery.db.find(
      session,
      where: (table) => table.invoiceId.equals(invoice.id),
      orderBy: (table) => table.createdAt,
    );
    var facts = invoice;
    if (invoice.status == InvoiceStatus.draft) {
      // A draft is checked against today's business and customer details.
      final profile = await _profileRow(session, entity.id!);
      final contact = invoice.contactId == null
          ? null
          : await Contact.db.findById(session, invoice.contactId!);
      facts = invoice.copyWith(
        taxRegistered: profile?.taxRegistered ?? false,
        supplierName: profile?.tradingName,
        supplierAddress: profile?.address,
        supplierTaxNumber: profile?.taxNumber,
        customerName: contact?.name ?? invoice.customerName,
        customerAddress: contact == null
            ? invoice.customerAddress
            : _contactAddress(contact),
      );
    }
    final check = _check(facts, lines, entity.countryCode);
    final today = EntityClock.today(entity);
    final owed = invoice.status == InvoiceStatus.issued
        ? invoice.totalMinor - invoice.paidMinor
        : 0;
    return InvoiceView(
      invoice: invoice,
      lines: lines,
      payments: payments,
      deliveries: deliveries,
      taxSummary: _summary(lines),
      state: _state(invoice, today),
      amountDueMinor: owed < 0 ? 0 : owed,
      form: check.form.name,
      missing: [for (final item in check.missing) item.name],
      warnings: [for (final item in check.warnings) item.name],
      notes: check.notes,
      pdfUrl: invoice.publicToken == null
          ? null
          : _publicUrl(session, '/invoices/${invoice.publicToken}.pdf'),
    );
  }

  static core.InvoiceCheck _check(
    Invoice invoice,
    List<InvoiceLine> lines,
    String countryCode,
  ) {
    final inputs = [for (final line in lines) _coreLine(line)];
    return core.checkInvoice(
      core.InvoiceFacts(
        countryCode: countryCode,
        taxRegistered: invoice.taxRegistered,
        supplierName: invoice.supplierName,
        supplierAddress: invoice.supplierAddress,
        supplierTaxNumber: invoice.supplierTaxNumber,
        customerName: invoice.customerName,
        customerAddress: invoice.customerAddress,
        currencyCode: invoice.currencyCode,
        lineDescriptions: [for (final line in lines) line.description],
        lines: inputs,
        totals: core.InvoiceTotals(
          lines: [
            for (final line in lines)
              core.InvoiceLineAmounts(
                netMinor: line.netMinor,
                taxMinor: line.taxMinor,
              ),
          ],
          summary: const [],
        ),
        issueDate: invoice.issueDate,
        supplyDate: invoice.supplyDate,
        totalInTaxCurrencyMinor: invoice.taxInTaxCurrencyMinor == null
            ? null
            : invoice.totalMinor,
      ),
    );
  }

  static InvoiceDisplayState _state(Invoice invoice, DateTime today) {
    final status = core.invoiceDisplayStatus(
      lifecycle: core.InvoiceLifecycle.values.byName(invoice.status.name),
      totalMinor: invoice.totalMinor,
      paidMinor: invoice.paidMinor,
      dueDate: invoice.dueDate,
      today: today,
      sent: invoice.firstSentAt != null,
    );
    return InvoiceDisplayState.values.byName(status.name);
  }

  static List<InvoiceTaxSummaryView> _summary(List<InvoiceLine> lines) {
    final groups = <(InvoiceLineTaxKind, int), (int, int)>{};
    for (final line in lines) {
      final rate = line.taxKind == InvoiceLineTaxKind.standard
          ? line.taxRateBasisPoints
          : 0;
      final key = (line.taxKind, rate);
      final (net, tax) = groups[key] ?? (0, 0);
      groups[key] = (net + line.netMinor, tax + line.taxMinor);
    }
    return [
      for (final entry in groups.entries)
        InvoiceTaxSummaryView(
          taxKind: entry.key.$1,
          rateBasisPoints: entry.key.$2,
          netMinor: entry.value.$1,
          taxMinor: entry.value.$2,
        ),
    ];
  }

  static core.InvoiceTotals _totals(
    List<InvoiceLineInput> lines,
    bool taxInclusive,
    InvoiceTaxRoundingMethod rounding,
  ) => core.computeInvoiceTotals(
    [
      for (final line in lines)
        core.InvoiceLineInput(
          quantityThousandths: line.quantityThousandths,
          unitPriceMinor: line.unitPriceMinor,
          discountBasisPoints: line.discountBasisPoints,
          taxRateBasisPoints: line.taxRateBasisPoints,
          taxKind: core.InvoiceTaxKind.values.byName(line.taxKind.name),
        ),
    ],
    taxInclusive: taxInclusive,
    rounding: _coreRounding(rounding),
  );

  static core.InvoiceLineInput _coreLine(InvoiceLine line) =>
      core.InvoiceLineInput(
        quantityThousandths: line.quantityThousandths,
        unitPriceMinor: line.unitPriceMinor,
        discountBasisPoints: line.discountBasisPoints,
        taxRateBasisPoints: line.taxRateBasisPoints,
        taxKind: core.InvoiceTaxKind.values.byName(line.taxKind.name),
      );

  static core.InvoiceTaxRounding _coreRounding(
    InvoiceTaxRoundingMethod method,
  ) => core.InvoiceTaxRounding.values.byName(method.name);

  /// The VAT in sterling for a UK VAT invoice in another currency.
  static Future<
    ({
      bool known,
      int? taxMinor,
      int? totalMinor,
      String? rate,
      DateTime? rateDate,
    })
  >
  _taxCurrency(
    Session session, {
    required Entity entity,
    required bool taxRegistered,
    required String currencyCode,
    required DateTime taxPoint,
    required int taxMinor,
    required int totalMinor,
    Transaction? transaction,
  }) async {
    final rules = core.vatInvoiceRulesFor(entity.countryCode);
    if (!taxRegistered ||
        rules == null ||
        currencyCode.toUpperCase() == rules.taxCurrencyCode) {
      return (
        known: true,
        taxMinor: null,
        totalMinor: null,
        rate: null,
        rateDate: null,
      );
    }
    final quote = await FxService.rateOn(
      session,
      currencyCode,
      rules.taxCurrencyCode,
      taxPoint,
      transaction: transaction,
    );
    final rate = quote == null ? null : core.ExactDecimal.tryParse(quote.rate);
    final from = core.exponentForCurrency(currencyCode);
    final to = core.exponentForCurrency(rules.taxCurrencyCode);
    if (quote == null || rate == null || from == null || to == null) {
      return (
        known: taxMinor == 0,
        taxMinor: null,
        totalMinor: null,
        rate: null,
        rateDate: null,
      );
    }
    int convert(int amount) => core.convertMinorUnits(
      amountMinor: amount,
      exchangeRate: rate,
      transactionExponent: from,
      functionalExponent: to,
    );
    return (
      known: true,
      taxMinor: convert(taxMinor),
      totalMinor: convert(totalMinor),
      rate: quote.rate,
      rateDate: quote.rateDate,
    );
  }

  static Future<(Invoice, Entity)> _ownedInvoice(
    Session session,
    UuidValue invoiceId, {
    Transaction? transaction,
    bool lock = false,
    bool write = false,
  }) async {
    final invoice = await Invoice.db.findById(
      session,
      invoiceId,
      transaction: transaction,
      lockMode: lock ? LockMode.forUpdate : null,
    );
    if (invoice == null) throw NotFoundException();
    final entity = write
        ? await _writableEntity(
            session,
            invoice.entityId,
            transaction: transaction,
          )
        : await EntityAccess.requireAccess(
            session,
            invoice.entityId,
            transaction: transaction,
            permission: EntityPermission.books,
          );
    return (invoice, entity);
  }

  static Future<Entity> _writableEntity(
    Session session,
    UuidValue entityId, {
    Transaction? transaction,
  }) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      transaction: transaction,
      permission: EntityPermission.books,
    );
    if (entity.archivedAt != null) {
      throw ValidationException(
        message: 'An archived budget cannot change its invoices.',
      );
    }
    return entity;
  }

  static Future<InvoiceProfile?> _profileRow(
    Session session,
    UuidValue entityId, {
    Transaction? transaction,
    bool lock = false,
  }) => InvoiceProfile.db.findFirstRow(
    session,
    where: (table) => table.entityId.equals(entityId),
    transaction: transaction,
    lockMode: lock ? LockMode.forUpdate : null,
  );

  static Future<List<InvoiceLine>> _lines(
    Session session,
    UuidValue invoiceId, {
    Transaction? transaction,
  }) => InvoiceLine.db.find(
    session,
    where: (table) => table.invoiceId.equals(invoiceId),
    orderBy: (table) => table.position,
    transaction: transaction,
  );

  static InvoiceProfile _defaultProfile(Entity entity) => InvoiceProfile(
    entityId: entity.id!,
    tradingName: entity.name,
  );

  static Future<InvoiceProfileView> _profileView(
    Session session,
    InvoiceProfile profile,
    bool saved,
  ) async {
    final lowest = await _lowestNextNumber(
      session,
      profile.entityId,
      prefix: profile.numberPrefix,
      width: profile.numberWidth,
    );
    final next = profile.nextNumber < lowest ? lowest : profile.nextNumber;
    return InvoiceProfileView(
      profile: profile.copyWith(nextNumber: next),
      saved: saved,
      nextNumberPreview: core.InvoiceNumberFormat(
        prefix: profile.numberPrefix,
        width: profile.numberWidth,
      ).format(next),
      lowestNextNumber: lowest,
      logoUrl: profile.logoToken == null
          ? null
          : _publicUrl(session, '/invoices/logo/${profile.logoToken}'),
    );
  }

  /// One more than the highest counter already used in the series.
  static Future<int> _lowestNextNumber(
    Session session,
    UuidValue entityId, {
    required String prefix,
    required int width,
    Transaction? transaction,
  }) async {
    final rows = await session.db.unsafeQuery(
      'SELECT number FROM invoice WHERE "entityId" = @entity::uuid '
      'AND number IS NOT NULL',
      parameters: QueryParameters.named({'entity': entityId.toString()}),
      transaction: transaction,
    );
    final format = core.InvoiceNumberFormat(prefix: prefix, width: width);
    final used = core.nextCounterAfter(
      [for (final row in rows) row[0]! as String],
      format: format,
      currentNext: 1,
    );
    // Voided invoices keep their numbers, so they count as used too.
    return used;
  }

  static void _checkProfile(InvoiceProfileInput input) {
    final name = input.tradingName.trim();
    if (name.isEmpty || name.length > 200) {
      throw ValidationException(message: 'Add your business’s name.');
    }
    for (final text in [
      input.legalName,
      input.address,
      input.phone,
      input.website,
      input.taxNumber,
      input.companyNumber,
      input.paymentDetails,
      input.footer,
    ]) {
      if (text != null && text.length > _maxText) {
        throw ValidationException(message: 'A business detail is too long.');
      }
    }
    final email = _clean(input.email);
    if (email != null && !_looksLikeEmail(email)) {
      throw ValidationException(message: 'That email address looks wrong.');
    }
    if (!RegExp(r'^#[0-9a-fA-F]{6}$').hasMatch(input.accentColor.trim())) {
      throw ValidationException(message: 'Pick a colour like #0F766E.');
    }
    if (input.paymentTermsDays < 0 || input.paymentTermsDays > 365) {
      throw ValidationException(
        message: 'Payment terms must be between 0 and 365 days.',
      );
    }
    if (input.defaultTaxRateBasisPoints < 0 ||
        input.defaultTaxRateBasisPoints > 10000) {
      throw ValidationException(message: 'A tax rate must be 0% to 100%.');
    }
    if (!core.isValidInvoicePrefix(input.numberPrefix)) {
      throw ValidationException(
        message: 'An invoice number prefix is at most 20 characters.',
      );
    }
    if (input.numberWidth < 1 || input.numberWidth > 12) {
      throw ValidationException(
        message: 'Invoice numbers need 1 to 12 digits.',
      );
    }
    if (input.nextNumber < 1 || input.nextNumber > 999999999999) {
      throw ValidationException(message: 'The next number must be 1 or more.');
    }
    if (input.taxRegistered && _clean(input.taxNumber) == null) {
      throw ValidationException(
        message: 'Add your VAT number, or turn off VAT registration.',
      );
    }
  }

  static void _checkLineInput(InvoiceLineInput line) {
    final description = line.description.trim();
    if (description.length > _maxDescription) {
      throw ValidationException(
        message: 'A line description is at most $_maxDescription characters.',
      );
    }
    if (line.quantityThousandths < 0 ||
        line.quantityThousandths > core.maxInvoiceQuantityThousandths) {
      throw ValidationException(message: 'A quantity is out of range.');
    }
    if (line.unitPriceMinor.abs() > 1000000000000) {
      throw ValidationException(message: 'A price is out of range.');
    }
    if (line.discountBasisPoints < 0 || line.discountBasisPoints > 10000) {
      throw ValidationException(message: 'A discount must be 0% to 100%.');
    }
    if (line.taxRateBasisPoints < 0 || line.taxRateBasisPoints > 10000) {
      throw ValidationException(message: 'A tax rate must be 0% to 100%.');
    }
  }

  static String _requirementText(core.InvoiceRequirement requirement) =>
      switch (requirement) {
        core.InvoiceRequirement.supplierName => 'your business name',
        core.InvoiceRequirement.supplierAddress => 'your business address',
        core.InvoiceRequirement.supplierTaxNumber => 'your VAT number',
        core.InvoiceRequirement.customerName => 'a customer',
        core.InvoiceRequirement.customerAddress => 'the customer’s address',
        core.InvoiceRequirement.lines => 'at least one line',
        core.InvoiceRequirement.lineDescription =>
          'a description on every line',
        core.InvoiceRequirement.positiveTotal => 'a total above zero',
        core.InvoiceRequirement.sterlingTax =>
          'an exchange rate to show the VAT in sterling',
      };

  static String _contactAddress(Contact contact) => [
    contact.addressLines,
    contact.city,
    contact.region,
    contact.postalCode,
    contact.countryCode,
  ].whereType<String>().where((part) => part.trim().isNotEmpty).join('\n');

  static void _requireDate(DateTime date, String what) {
    if (!core.isCivilDate(date)) {
      throw ValidationException(message: 'The $what must be a calendar date.');
    }
  }

  static String? _clean(String? text) {
    final trimmed = text?.trim();
    return trimmed == null || trimmed.isEmpty ? null : trimmed;
  }

  static bool _looksLikeEmail(String email) =>
      email.length <= 254 &&
      RegExp(r'^[^\s@<>,;]+@[^\s@<>,;]+\.[^\s@<>,;]+$').hasMatch(email);

  static String? _imageMime(Uint8List data) {
    if (data.length > 8 &&
        data[0] == 0x89 &&
        data[1] == 0x50 &&
        data[2] == 0x4E &&
        data[3] == 0x47) {
      return 'image/png';
    }
    if (data.length > 3 &&
        data[0] == 0xFF &&
        data[1] == 0xD8 &&
        data[2] == 0xFF) {
      return 'image/jpeg';
    }
    return null;
  }

  static Future<Uint8List?> _readFile(Session session, String path) async {
    try {
      final file = await session.storage.retrieveFile(
        storageId: _storage,
        path: path,
      );
      return Uint8List.sublistView(file);
    } on CloudStorageFileNotFoundException {
      return null;
    }
  }

  static String _token() => base64Url
      .encode(List<int>.generate(32, (_) => _random.nextInt(256)))
      .replaceAll('=', '');

  static bool _validToken(String token) =>
      token.length == 43 && RegExp(r'^[A-Za-z0-9_-]+$').hasMatch(token);

  static String? _publicUrl(Session session, String path) {
    final web = session.server.serverpod.config.webServer;
    if (web == null) return null;
    return Uri(
      scheme: web.publicScheme,
      host: web.publicHost,
      port: web.publicPort,
      path: path,
    ).toString();
  }
}
