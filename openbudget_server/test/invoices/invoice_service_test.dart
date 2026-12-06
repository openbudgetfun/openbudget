import 'dart:convert';
import 'dart:typed_data';

import 'package:openbudget_core/openbudget_core.dart' show EntityKind;
import 'package:openbudget_server/src/fx_rates/fx_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/invoices/invoice_endpoint.dart';
import 'package:openbudget_server/src/invoices/invoice_import_service.dart';
import 'package:openbudget_server/src/invoices/invoice_mail.dart';
import 'package:openbudget_server/src/invoices/invoice_service.dart';
import 'package:test/test.dart';

import '../support/budget_test_book.dart';
import '../support/pg_test_server.dart';

/// Keeps every email instead of sending it, or refuses them all.
class _RecordingMailer implements InvoiceMailer {
  final sent = <InvoiceMail>[];
  bool refuse = false;

  @override
  Future<void> send(InvoiceMail mail) async {
    if (refuse) throw InvoiceMailException('the mail service answered 503');
    sent.add(mail);
  }
}

InvoiceProfileInput _profileInput({
  bool taxRegistered = true,
  String? taxNumber = 'GB123456789',
  String? address = '1 High Street\nLeeds LS1 1AA',
  int nextNumber = 1,
  String prefix = 'INV-',
}) => InvoiceProfileInput(
  tradingName: 'Acme Studio',
  legalName: 'Acme Studio Ltd',
  address: address,
  email: 'hello@acme.example',
  taxRegistered: taxRegistered,
  taxNumber: taxNumber,
  companyNumber: '01234567',
  paymentDetails: 'Acme Studio Ltd\nSort code 00-00-00\nAccount 12345678',
  footer: 'Thank you for your business.',
  accentColor: '#7C3AED',
  paymentTermsDays: 30,
  defaultTaxRateBasisPoints: 2000,
  taxRounding: InvoiceTaxRoundingMethod.perLine,
  numberPrefix: prefix,
  numberWidth: 4,
  nextNumber: nextNumber,
  remindersEnabled: true,
);

InvoiceLineInput _line(int unitPriceMinor, {int quantity = 1000}) =>
    InvoiceLineInput(
      description: 'Design work',
      quantityThousandths: quantity,
      unitPriceMinor: unitPriceMinor,
      taxRateBasisPoints: 2000,
    );

final _issueDay = DateTime.utc(2026, 12);
final _dueDay = DateTime.utc(2026, 12, 31);

/// A one-pixel PNG.
final List<int> _png = base64.decode(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA'
  '60e6kgAAAABJRU5ErkJggg==',
);

void main() {
  late PgTestServer server;
  late InvoiceEndpoint endpoint;
  late _RecordingMailer mailer;
  var serverStarted = false;

  setUpAll(() async {
    server = await PgTestServer.start();
    serverStarted = true;
  });

  tearDownAll(() async {
    if (serverStarted) await server.stop();
  });

  setUp(() {
    endpoint = InvoiceEndpoint();
    mailer = _RecordingMailer();
    InvoiceMailers.debugMailer = mailer;
    FxService.configure(
      apiKey: null,
      baseUrl: null,
      backfillScheduler: (_, _) async {},
    );
  });

  tearDown(() {
    InvoiceMailers.debugMailer = null;
    FxService.resetForTests();
  });

  Future<BudgetTestBook> newBook() => BudgetTestBook.create(
    server.anonymousSession(),
    kind: EntityKind.soleTrader,
  );

  Future<Contact> customer(
    BudgetTestBook book, {
    String? address = '2 Low Road',
    String? email = 'accounts@customer.example',
  }) => endpoint.saveContact(
    book.session,
    book.entity.id!,
    ContactInput(
      name: 'Customer Co',
      email: email,
      addressLines: address,
      city: address == null ? null : 'York',
      postalCode: address == null ? null : 'YO1 1AA',
      countryCode: address == null ? null : 'gb',
    ),
  );

  Future<InvoiceView> draft(
    BudgetTestBook book, {
    Contact? contact,
    List<InvoiceLineInput>? lines,
    String? currency,
  }) => endpoint.saveDraft(
    book.session,
    book.entity.id!,
    InvoiceDraftInput(
      contactId: contact?.id,
      currencyCode: currency,
      issueDate: _issueDay,
      dueDate: _dueDay,
      lines: lines ?? [_line(120000)],
    ),
  );

  group('Given an invoice profile', () {
    test('when none is saved then a default comes from the budget', () async {
      final book = await newBook();

      final view = await endpoint.profile(book.session, book.entity.id!);

      expect(view.saved, isFalse);
      expect(view.profile.tradingName, 'Test book');
      expect(view.nextNumberPreview, 'INV-0001');
    });

    test('when saved then it previews the next number', () async {
      final book = await newBook();

      final view = await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(nextNumber: 118, prefix: 'ACME-'),
      );

      expect(view.saved, isTrue);
      expect(view.nextNumberPreview, 'ACME-0118');
      expect(view.profile.accentColor, '#7C3AED');
    });

    test('when VAT registered without a VAT number then refuses', () async {
      final book = await newBook();

      expect(
        () => endpoint.saveProfile(
          book.session,
          book.entity.id!,
          _profileInput(taxNumber: null),
        ),
        throwsA(isA<ValidationException>()),
      );
    });

    test('when a logo is a PNG then it is kept, otherwise refused', () async {
      final book = await newBook();

      final view = await endpoint.setLogo(
        book.session,
        book.entity.id!,
        ByteData.sublistView(Uint8List.fromList(_png)),
      );
      final served = await InvoiceService.logoForToken(
        book.session,
        view.profile.logoToken!,
      );

      expect(view.logoUrl, contains('/invoices/logo/'));
      expect(served!.mimeType, 'image/png');
      expect(served.bytes, _png);
      expect(
        () => endpoint.setLogo(
          book.session,
          book.entity.id!,
          ByteData.sublistView(Uint8List.fromList(utf8.encode('<svg/>'))),
        ),
        throwsA(isA<ValidationException>()),
      );
    });
  });

  group('Given a draft', () {
    test('then totals come from openbudget_core and can be edited', () async {
      final book = await newBook();
      final contact = await customer(book);

      final first = await draft(book, contact: contact);
      final edited = await endpoint.saveDraft(
        book.session,
        book.entity.id!,
        InvoiceDraftInput(
          invoiceId: first.invoice.id,
          contactId: contact.id,
          issueDate: _issueDay,
          lines: [_line(10000, quantity: 2500)],
        ),
      );

      expect(first.invoice.totalMinor, 144000);
      expect(first.invoice.taxMinor, 24000);
      expect(first.state, InvoiceDisplayState.draft);
      expect(edited.invoice.id, first.invoice.id);
      expect(edited.invoice.subtotalMinor, 25000);
      expect(edited.lines, hasLength(1));
      // Due date defaults to the issue date plus 30 days of terms.
      expect(edited.invoice.dueDate, DateTime.utc(2026, 12, 31));
      expect(edited.invoice.customerAddress, '2 Low Road\nYork\nYO1 1AA\nGB');
    });

    test('then another user cannot read or change it', () async {
      final book = await newBook();
      final view = await draft(book);
      final stranger = await newBook();

      expect(
        () => endpoint.get(stranger.session, view.invoice.id!),
        throwsA(isA<ForbiddenException>()),
      );
      expect(
        () => endpoint.deleteDraft(stranger.session, view.invoice.id!),
        throwsA(isA<ForbiddenException>()),
      );
    });

    test('then it can be deleted', () async {
      final book = await newBook();
      final view = await draft(book);

      await endpoint.deleteDraft(book.session, view.invoice.id!);

      expect(
        () => endpoint.get(book.session, view.invoice.id!),
        throwsA(isA<NotFoundException>()),
      );
    });
  });

  group('Given issuing', () {
    test('when no business details are saved then refuses', () async {
      final book = await newBook();
      final view = await draft(book, contact: await customer(book));

      expect(
        () => endpoint.issue(book.session, view.invoice.id!),
        throwsA(isA<ValidationException>()),
      );
    });

    test('when a full VAT invoice lacks the customer address then says '
        'so', () async {
      final book = await newBook();
      await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(),
      );
      final view = await draft(
        book,
        contact: await customer(book, address: null),
      );

      expect(view.missing, ['customerAddress']);
      await expectLater(
        () => endpoint.issue(book.session, view.invoice.id!),
        throwsA(
          isA<ValidationException>().having(
            (error) => error.message,
            'message',
            contains('customer’s address'),
          ),
        ),
      );
    });

    test('then numbers run in sequence, the details are fixed and a PDF '
        'is kept', () async {
      final book = await newBook();
      await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(),
      );
      final contact = await customer(book);

      final first = await endpoint.issue(
        book.session,
        (await draft(book, contact: contact)).invoice.id!,
      );
      final second = await endpoint.issue(
        book.session,
        (await draft(book, contact: contact)).invoice.id!,
      );

      expect(first.invoice.number, 'INV-0001');
      expect(second.invoice.number, 'INV-0002');
      expect(first.form, 'fullVat');
      expect(first.state, InvoiceDisplayState.awaitingPayment);
      expect(first.invoice.supplierTaxNumber, 'GB123456789');
      expect(first.invoice.pdfSha256, hasLength(64));
      expect(first.pdfUrl, endsWith('.pdf'));

      final token = first.invoice.publicToken!;
      final pdf = await InvoiceService.pdfForToken(book.session, token);
      expect(utf8.decode(pdf!.bytes.sublist(0, 5)), '%PDF-');
      expect(pdf.filename, 'INV-0001.pdf');
      expect(await InvoiceService.pdfForToken(book.session, 'x' * 43), isNull);

      // An issued invoice cannot be edited.
      expect(
        () => endpoint.saveDraft(
          book.session,
          book.entity.id!,
          InvoiceDraftInput(invoiceId: first.invoice.id, lines: [_line(1)]),
        ),
        throwsA(isA<ValidationException>()),
      );
    });

    test('when an imported invoice holds the next number then skips past '
        'it', () async {
      final book = await newBook();
      await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(),
      );
      await InvoiceImportService.importInvoices(
        book.session,
        entityId: book.entity.id!,
        invoices: [
          ImportedInvoice(
            sourceId: 'x-1',
            number: 'INV-0001',
            status: ImportedInvoiceStatus.paid,
            currencyCode: 'GBP',
            issueDate: _issueDay,
            dueDate: _dueDay,
            lines: const [
              ImportedInvoiceLine(
                description: 'Old work',
                quantity: '1',
                unitAmount: '100.00',
                lineAmountMinor: 10000,
                taxAmountMinor: 2000,
              ),
            ],
            totalMinor: 12000,
            paidMinor: 12000,
          ),
        ],
      );

      final issued = await endpoint.issue(
        book.session,
        (await draft(book, contact: await customer(book))).invoice.id!,
      );

      expect(issued.invoice.number, 'INV-0002');
    });
  });

  group('Given sending', () {
    test('then the branded email carries the link, amount and due '
        'date', () async {
      final book = await newBook();
      await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(),
      );
      final view = await draft(book, contact: await customer(book));

      final sent = await endpoint.send(
        book.session,
        view.invoice.id!,
        message: 'Thanks for a great project.',
      );

      expect(mailer.sent, hasLength(1));
      final mail = mailer.sent.single;
      expect(mail.to, 'accounts@customer.example');
      expect(mail.replyTo, 'hello@acme.example');
      expect(mail.subject, 'Invoice INV-0001 from Acme Studio');
      expect(mail.amountDue, '£1,440.00');
      expect(mail.dueDate, '31 Dec 2026');
      expect(mail.accentColor, '#7C3AED');
      expect(mail.viewUrl, sent.pdfUrl);
      expect(mail.message, 'Thanks for a great project.');
      expect(sent.invoice.firstSentAt, isNotNull);
      expect(sent.deliveries.single.succeeded, isTrue);
      expect(sent.deliveries.single.pdfSha256, sent.invoice.pdfSha256);
    });

    test('when the mail service refuses then the failure is kept and '
        'reported', () async {
      final book = await newBook();
      await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(),
      );
      final view = await draft(book, contact: await customer(book));
      mailer.refuse = true;

      await expectLater(
        () => endpoint.send(book.session, view.invoice.id!),
        throwsA(isA<ValidationException>()),
      );
      final after = await endpoint.get(book.session, view.invoice.id!);

      expect(after.deliveries.single.succeeded, isFalse);
      expect(after.deliveries.single.failure, contains('503'));
      expect(after.invoice.firstSentAt, isNull);
    });

    test('when there is no email address then asks for one', () async {
      final book = await newBook();
      await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(),
      );
      final view = await draft(
        book,
        contact: await customer(book, email: null),
      );

      expect(
        () => endpoint.send(book.session, view.invoice.id!),
        throwsA(isA<ValidationException>()),
      );
      final marked = await endpoint.markSent(book.session, view.invoice.id!);
      expect(marked.state, InvoiceDisplayState.sent);
      expect(marked.deliveries.single.kind, InvoiceDeliveryKind.markedSent);
    });
  });

  group('Given payments', () {
    test('then part paid, paid and removing a payment are exact', () async {
      final book = await newBook();
      await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(),
      );
      final issued = await endpoint.send(
        book.session,
        (await draft(book, contact: await customer(book))).invoice.id!,
      );
      final id = issued.invoice.id!;

      final part = await endpoint.recordPayment(
        book.session,
        id,
        50000,
        DateTime.utc(2026, 12, 10),
      );
      expect(part.state, InvoiceDisplayState.partiallyPaid);
      expect(part.amountDueMinor, 94000);

      expect(
        () => endpoint.recordPayment(
          book.session,
          id,
          94001,
          DateTime.utc(2026, 12, 11),
        ),
        throwsA(isA<ValidationException>()),
      );

      final paid = await endpoint.recordPayment(
        book.session,
        id,
        94000,
        DateTime.utc(2026, 12, 11),
      );
      expect(paid.state, InvoiceDisplayState.paid);
      expect(paid.amountDueMinor, 0);

      final restored = await endpoint.removePayment(
        book.session,
        paid.payments.last.id!,
      );
      expect(restored.amountDueMinor, 94000);
    });

    test('then a paid invoice cannot be voided until its payments go, and '
        'its number stays used', () async {
      final book = await newBook();
      await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(),
      );
      final contact = await customer(book);
      final issued = await endpoint.issue(
        book.session,
        (await draft(book, contact: contact)).invoice.id!,
      );
      final paid = await endpoint.recordPayment(
        book.session,
        issued.invoice.id!,
        1000,
        DateTime.utc(2026, 12, 2),
      );

      expect(
        () => endpoint.voidInvoice(book.session, issued.invoice.id!),
        throwsA(isA<ValidationException>()),
      );
      await endpoint.removePayment(book.session, paid.payments.single.id!);
      final voided = await endpoint.voidInvoice(
        book.session,
        issued.invoice.id!,
        reason: 'Wrong customer',
      );
      final next = await endpoint.issue(
        book.session,
        (await draft(book, contact: contact)).invoice.id!,
      );

      expect(voided.state, InvoiceDisplayState.voided);
      expect(voided.invoice.number, 'INV-0001');
      expect(voided.invoice.pdfSha256, isNot(issued.invoice.pdfSha256));
      expect(next.invoice.number, 'INV-0002');
      expect(
        () => endpoint.saveProfile(
          book.session,
          book.entity.id!,
          _profileInput(),
        ),
        throwsA(isA<ValidationException>()),
        reason: 'the series cannot move back over used numbers',
      );
    });
  });

  group('Given money still owed', () {
    test('then expected income lists it and the list totals it', () async {
      final book = await newBook();
      await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(),
      );
      final contact = await customer(book);
      final issued = await endpoint.issue(
        book.session,
        (await draft(book, contact: contact)).invoice.id!,
      );
      await draft(book, contact: contact);

      final expected = await endpoint.expectedIncome(
        book.session,
        book.entity.id!,
      );
      final list = await endpoint.list(book.session, book.entity.id!);

      expect(expected.single.invoiceId, issued.invoice.id);
      expect(expected.single.amountMinor, 144000);
      expect(list.items, hasLength(2));
      expect(list.totals.single.outstandingMinor, 144000);
      expect(list.totals.single.draftMinor, 144000);
    });
  });

  group('Given reminders', () {
    test('then each step goes once, from three days before the due '
        'date', () async {
      final book = await newBook();
      await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(),
      );
      final sent = await endpoint.send(
        book.session,
        (await draft(book, contact: await customer(book))).invoice.id!,
      );
      // The database is shared, so count this invoice's reminders only.
      Future<List<InvoiceDelivery>> reminders() async =>
          (await endpoint.get(book.session, sent.invoice.id!)).deliveries
              .where(
                (delivery) => delivery.kind == InvoiceDeliveryKind.reminder,
              )
              .toList();

      await InvoiceService.sendDueReminders(
        book.session,
        now: DateTime.utc(2026, 12, 27, 12),
      );
      expect(await reminders(), isEmpty);

      await InvoiceService.sendDueReminders(
        book.session,
        now: DateTime.utc(2026, 12, 28, 12),
      );
      await InvoiceService.sendDueReminders(
        book.session,
        now: DateTime.utc(2026, 12, 28, 13),
      );
      final first = await reminders();
      expect(first, hasLength(1));
      expect(first.single.subject, startsWith('Reminder: invoice'));

      await InvoiceService.sendDueReminders(
        book.session,
        now: DateTime.utc(2027, 1, 7, 12),
      );
      final late = await reminders();
      expect(late, hasLength(2));
      expect(late.last.subject, startsWith('Overdue: invoice'));
      final after = await endpoint.get(book.session, sent.invoice.id!);
      expect(after.invoice.remindersSent, 3);
    });

    test('then reminders that are turned off never go', () async {
      final book = await newBook();
      await endpoint.saveProfile(
        book.session,
        book.entity.id!,
        _profileInput(),
      );
      final sent = await endpoint.send(
        book.session,
        (await draft(book, contact: await customer(book))).invoice.id!,
      );
      await endpoint.setReminders(
        book.session,
        sent.invoice.id!,
        enabled: false,
      );

      await InvoiceService.sendDueReminders(
        book.session,
        now: DateTime.utc(2027, 1, 7, 12),
      );
      final after = await endpoint.get(book.session, sent.invoice.id!);

      expect(
        after.deliveries.where(
          (delivery) => delivery.kind == InvoiceDeliveryKind.reminder,
        ),
        isEmpty,
      );
    });
  });

  group('Given an import from another tool', () {
    test('then numbers, amounts and customers carry on, and a second '
        'import changes nothing', () async {
      final book = await newBook();
      final contacts = [
        const ImportedContact(
          sourceId: 'c-1',
          name: 'Old Customer',
          email: 'old@customer.example',
          addressLines: ['3 Side Street'],
          countryCode: 'gb',
        ),
      ];
      final invoices = [
        for (final (index, number) in ['INV-0040', 'INV-0041'].indexed)
          ImportedInvoice(
            sourceId: 'x-$index',
            number: number,
            contactSourceId: 'c-1',
            status: index == 0
                ? ImportedInvoiceStatus.paid
                : ImportedInvoiceStatus.awaitingPayment,
            currencyCode: 'GBP',
            issueDate: DateTime.utc(2026, 10),
            dueDate: DateTime.utc(2026, 10, 31),
            lines: const [
              ImportedInvoiceLine(
                description: 'Retainer',
                quantity: '1.25',
                unitAmount: '80.00',
                lineAmountMinor: 10000,
                taxAmountMinor: 2000,
                taxRateBasisPoints: 2000,
              ),
            ],
            totalMinor: 12000,
            paidMinor: index == 0 ? 12000 : 0,
          ),
      ];

      final first = await InvoiceImportService.importInvoices(
        book.session,
        entityId: book.entity.id!,
        contacts: contacts,
        invoices: invoices,
      );
      final second = await InvoiceImportService.importInvoices(
        book.session,
        entityId: book.entity.id!,
        contacts: contacts,
        invoices: invoices,
      );
      final list = await endpoint.list(book.session, book.entity.id!);
      final profile = await endpoint.profile(book.session, book.entity.id!);

      expect(first.invoicesCreated, 2);
      expect(first.contactsCreated, 1);
      expect(first.nextNumber, 42);
      expect(second.invoicesCreated, 0);
      expect(second.invoicesSkipped, 2);
      expect(second.contactsUpdated, 1);
      expect(profile.nextNumberPreview, 'INV-0042');
      expect(
        list.items.map((item) => item.state),
        containsAll([InvoiceDisplayState.paid, InvoiceDisplayState.overdue]),
      );
      expect(list.totals.single.outstandingMinor, 12000);
      // Imported invoices never email the customer.
      await InvoiceService.sendDueReminders(
        book.session,
        now: DateTime.utc(2026, 11, 7),
      );
      for (final item in list.items) {
        final view = await endpoint.get(book.session, item.id);
        expect(view.deliveries, isEmpty);
      }
    });

    test(
      'then an import inside a larger transaction rolls back with it',
      () async {
        final book = await newBook();

        await expectLater(
          book.session.db.transaction((transaction) async {
            final result = await InvoiceImportService.importInvoices(
              book.session,
              entityId: book.entity.id!,
              contacts: const [
                ImportedContact(sourceId: 'c-9', name: 'Rolled Back'),
              ],
              transaction: transaction,
            );
            expect(result.contactsCreated, 1);
            throw StateError('the larger import failed');
          }),
          throwsStateError,
        );
        final contacts = await endpoint.contacts(book.session, book.entity.id!);

        expect(
          contacts.where((contact) => contact.name == 'Rolled Back'),
          isEmpty,
        );
      },
    );
  });
}
