import 'dart:convert';

import 'package:archive/archive.dart';
import 'package:http/http.dart' as http;
import 'package:openbudget_core/openbudget_core.dart' show AccountKind;
import 'package:openbudget_server/src/data_import/data_import_applier.dart';
import 'package:openbudget_server/src/data_import/data_import_service.dart';
import 'package:openbudget_server/src/data_import/ynab_client.dart';
import 'package:openbudget_server/src/entities/entity_realtime_notifier.dart';
import 'package:openbudget_server/src/fx_rates/fx_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/generated/transactions/transaction.dart'
    as model;
import 'package:openbudget_server/src/transactions/transaction_writer.dart';
import 'package:serverpod/serverpod.dart';
import 'package:test/test.dart';

import '../support/budget_test_book.dart';
import '../support/pg_test_server.dart';

/// A constructed YNAB plan in the API's shape; not real YNAB output.
Map<String, Object?> _ynabPlan({List<Map<String, Object?>> extra = const []}) =>
    {
      'data': {
        'server_knowledge': 7,
        'plan': {
          'id': 'plan-1',
          'name': 'Household',
          'currency_format': {'iso_code': 'USD', 'decimal_digits': 2},
          'accounts': [
            {
              'id': 'chk',
              'name': 'Checking',
              'type': 'checking',
              'on_budget': true,
              'closed': false,
              'balance': 2425000,
              'deleted': false,
            },
            {
              'id': 'card',
              'name': 'Visa',
              'type': 'creditCard',
              'on_budget': true,
              'closed': false,
              'balance': -25000,
              'deleted': false,
            },
            {
              'id': 'loan',
              'name': 'Car loan',
              'type': 'autoLoan',
              'on_budget': false,
              'closed': false,
              'balance': 150000,
              'deleted': false,
            },
            {
              'id': 'old',
              'name': 'Old savings',
              'type': 'savings',
              'on_budget': true,
              'closed': true,
              'balance': 0,
              'deleted': false,
            },
          ],
          'payees': [
            {'id': 'p-boss', 'name': 'Employer', 'deleted': false},
            {'id': 'p-shop', 'name': 'Corner Shop', 'deleted': false},
          ],
          'category_groups': [
            {
              'id': 'g-int',
              'name': 'Internal Master Category',
              'hidden': false,
              'internal': true,
              'deleted': false,
            },
            {
              'id': 'g-bills',
              'name': 'Bills',
              'hidden': false,
              'internal': false,
              'deleted': false,
            },
          ],
          'categories': [
            {
              'id': 'c-rta',
              'category_group_id': 'g-int',
              'name': 'Inflow: Ready to Assign',
              'internal': true,
              'hidden': false,
              'deleted': false,
            },
            {
              'id': 'c-food',
              'category_group_id': 'g-bills',
              'name': 'Groceries',
              'internal': false,
              'hidden': false,
              'deleted': false,
              'goal_type': 'MF',
              'goal_target': 400000,
            },
            {
              'id': 'c-car',
              'category_group_id': 'g-bills',
              'name': 'Car payment',
              'internal': false,
              'hidden': false,
              'deleted': false,
            },
          ],
          'months': [
            {
              'month': '2026-11-01',
              'categories': [
                {'id': 'c-food', 'budgeted': 400000, 'deleted': false},
                {'id': 'c-car', 'budgeted': 150000, 'deleted': false},
              ],
            },
          ],
          'transactions': [
            {
              'id': 't-pay',
              'date': '2026-11-01',
              'amount': 3000000,
              'account_id': 'chk',
              'payee_id': 'p-boss',
              'category_id': 'c-rta',
              'cleared': 'reconciled',
              'deleted': false,
            },
            {
              'id': 't-shop',
              'date': '2026-11-02',
              'amount': -25000,
              'account_id': 'card',
              'payee_id': 'p-shop',
              'category_id': 'c-food',
              'cleared': 'cleared',
              'deleted': false,
            },
            {
              'id': 't-split',
              'date': '2026-11-03',
              'amount': -75000,
              'account_id': 'chk',
              'payee_id': 'p-shop',
              'cleared': 'uncleared',
              'deleted': false,
            },
            {
              'id': 't-car',
              'date': '2026-11-04',
              'amount': -150000,
              'account_id': 'chk',
              'category_id': 'c-car',
              'transfer_account_id': 'loan',
              'transfer_transaction_id': 't-car-in',
              'cleared': 'cleared',
              'deleted': false,
            },
            {
              'id': 't-car-in',
              'date': '2026-11-04',
              'amount': 150000,
              'account_id': 'loan',
              'transfer_account_id': 'chk',
              'transfer_transaction_id': 't-car',
              'cleared': 'cleared',
              'deleted': false,
            },
            ...extra,
          ],
          'subtransactions': [
            {
              'id': 's1',
              'transaction_id': 't-split',
              'amount': -50000,
              'category_id': 'c-food',
              'deleted': false,
            },
            {
              'id': 's2',
              'transaction_id': 't-split',
              'amount': -25000,
              'category_id': null,
              'memo': 'Cash back',
              'deleted': false,
            },
          ],
        },
      },
    };

void main() {
  late PgTestServer server;
  late BudgetTestBook book;
  var serverStarted = false;
  final requests = <Uri>[];
  final tokens = <String>[];
  var plan = _ynabPlan();

  setUpAll(() async {
    server = await PgTestServer.start();
    serverStarted = true;
  });

  tearDownAll(() async {
    if (serverStarted) await server.stop();
  });

  setUp(() async {
    TransactionWriter.debugPublisher = (
      session,
      entityId,
      scope, {
      month,
      accountId,
    }) async {};
    EntityRealtimeNotifier.debugPublisher = (
      session,
      entityId,
      scope, {
      month,
      accountId,
    }) async {};
    FxService.configure(
      apiKey: null,
      baseUrl: null,
      backfillScheduler: (_, _) async {},
    );
    plan = _ynabPlan();
    requests.clear();
    tokens.clear();
    YnabClient.debugGet = (uri, headers) async {
      requests.add(uri);
      tokens.add(headers['Authorization']!);
      if (headers['Authorization'] != 'Bearer good-token') {
        return http.Response('{"error":{"id":"401"}}', 401);
      }
      if (uri.path == '/v1/plans') {
        return http.Response(
          jsonEncode({
            'data': {
              'plans': [
                {
                  'id': 'plan-1',
                  'name': 'Household',
                  'last_modified_on': '2026-12-01T10:00:00Z',
                },
              ],
            },
          }),
          200,
        );
      }
      return http.Response(jsonEncode(plan), 200);
    };
    book = await BudgetTestBook.create(
      server.anonymousSession(),
      baseCurrencyCode: 'USD',
      countryCode: 'US',
      timeZone: 'America/New_York',
    );
    DataImportApplier.batchSize = 2;
    addTearDown(() async {
      await book.expectBalancesConsistent();
    });
  });

  tearDown(() {
    TransactionWriter.resetForTests();
    EntityRealtimeNotifier.resetForTests();
    FxService.resetForTests();
    YnabClient.resetForTests();
    DataImportApplier.batchSize = 150;
  });

  Future<DataImport> applyAll(UuidValue id) async {
    var steps = 0;
    var record = await DataImportApplier.step(book.session, id);
    while (record.status == DataImportStatus.applying) {
      steps++;
      expect(steps, lessThan(50), reason: 'an import must finish');
      record = await DataImportApplier.step(book.session, id);
    }
    return record;
  }

  Future<int> transactionCount() => model.Transaction.db.count(
    book.session,
    where: (t) => t.entityId.equals(book.entity.id),
  );

  Future<Account> account(String name) async => (await Account.db.findFirstRow(
    book.session,
    where: (t) => t.entityId.equals(book.entity.id) & t.name.equals(name),
  ))!;

  group('YNAB through the API', () {
    test('lists plans with the token and never stores it', () async {
      final plans = await DataImportService.ynabPlans(
        book.session,
        'good-token',
      );
      expect(plans.error, isNull);
      expect(plans.plans.single.name, 'Household');
      expect(requests.single.toString(), 'https://api.ynab.com/v1/plans');

      final refused = await DataImportService.ynabPlans(
        book.session,
        'wrong-token',
      );
      expect(refused.plans, isEmpty);
      expect(refused.error, contains('didn’t accept that token'));
    });

    test('previews without writing, then applies in steps', () async {
      final started = await DataImportService.start(
        book.session,
        book.entity.id!,
        DataImportSource.ynabApi,
      );
      final previewed = await DataImportService.previewYnab(
        book.session,
        started.id!,
        'good-token',
        'plan-1',
      );
      expect(previewed.status, DataImportStatus.previewed);
      final summary = previewed.summary!;
      expect(summary.title, 'Household');
      expect(summary.accounts.map((a) => a.name), [
        'Checking',
        'Visa',
        'Car loan',
        'Old savings',
      ]);
      expect(summary.transactionCount, 3);
      expect(summary.transferCount, 1);
      expect(summary.allocationCount, 2);
      expect(summary.goalCount, 1);
      expect(summary.alreadyImportedCount, 0);
      expect(await transactionCount(), 0);
      expect(
        jsonEncode(previewed.toJson()),
        isNot(contains('good-token')),
      );
      final stored = await DataImportBlob.db.find(book.session);
      expect(
        stored.map((b) => b.content).join(),
        isNot(contains('good-token')),
      );

      final applied = await applyAll(started.id!);
      expect(applied.status, DataImportStatus.applied);
      final progress = applied.progress!;
      expect(progress.accountsCreated, 4);
      expect(progress.transactionsCreated, 3);
      expect(progress.transfersCreated, 1);
      expect(progress.allocationsCreated, 2);
      expect(progress.goalsCreated, 1);
      expect(progress.errorCount, 0, reason: progress.errors.join('\n'));
      expect(progress.done, progress.total);

      final checking = await account('Checking');
      expect(checking.onBudget, isTrue);
      expect(await book.cachedBalanceMinor(checking), 300000 - 7500 - 15000);
      final loan = await account('Car loan');
      expect(loan.kind, AccountKind.loan);
      expect(loan.onBudget, isFalse);
      expect(await book.cachedBalanceMinor(loan), 15000);
      final closed = await account('Old savings');
      expect(closed.closedAt, isNotNull);

      final groceries = (await Envelope.db.findFirstRow(
        book.session,
        where: (t) =>
            t.entityId.equals(book.entity.id) & t.name.equals('Groceries'),
      ))!;
      final visa = await account('Visa');
      final shop = (await model.Transaction.db.findFirstRow(
        book.session,
        where: (t) => t.accountId.equals(visa.id),
      ))!;
      final shopLines = await TransactionLine.db.find(
        book.session,
        where: (t) => t.transactionId.equals(shop.id),
      );
      expect(shopLines.single.envelopeId, groceries.id);
      expect(shop.status, TransactionStatus.cleared);

      final split = (await model.Transaction.db.findFirstRow(
        book.session,
        where: (t) =>
            t.accountId.equals(checking.id) & t.amountMinor.equals(-7500),
      ))!;
      final splitLines = await TransactionLine.db.find(
        book.session,
        where: (t) => t.transactionId.equals(split.id),
        orderBy: (t) => t.sortOrder,
      );
      expect(splitLines.map((l) => l.amountMinor), [-5000, -2500]);
      expect(splitLines.map((l) => l.envelopeId), [groceries.id, null]);

      final goal = (await EnvelopeGoal.db.findFirstRow(
        book.session,
        where: (t) => t.envelopeId.equals(groceries.id),
      ))!;
      expect(goal.kind, EnvelopeGoalKind.monthlyFunding);
      expect(goal.amountMinor, 40000);
      final allocation = (await MonthlyAllocation.db.findFirstRow(
        book.session,
        where: (t) => t.envelopeId.equals(groceries.id),
      ))!;
      expect(allocation.month, 202611);
      expect(allocation.allocatedMinor, 40000);

      final carLeg = (await model.Transaction.db.findFirstRow(
        book.session,
        where: (t) =>
            t.accountId.equals(checking.id) & t.amountMinor.equals(-15000),
      ))!;
      expect(
        await Transfer.db.count(
          book.session,
          where: (t) =>
              t.fromTransactionId.equals(carLeg.id) |
              t.toTransactionId.equals(carLeg.id),
        ),
        1,
      );
      expect(carLeg.accountId, checking.id);
      final carLines = await TransactionLine.db.find(
        book.session,
        where: (t) => t.transactionId.equals(carLeg.id),
      );
      expect(carLines.single.envelopeId, isNotNull);

      expect(await DataImportBlob.db.count(book.session), 0);
    });

    test('running the same plan again adds only what is new', () async {
      final first = await DataImportService.start(
        book.session,
        book.entity.id!,
        DataImportSource.ynabApi,
      );
      await DataImportService.previewYnab(
        book.session,
        first.id!,
        'good-token',
        'plan-1',
      );
      await applyAll(first.id!);
      final transactions = await transactionCount();

      plan = _ynabPlan(
        extra: [
          {
            'id': 't-new',
            'date': '2026-12-01',
            'amount': -1000,
            'account_id': 'chk',
            'category_id': 'c-food',
            'cleared': 'uncleared',
            'deleted': false,
          },
        ],
      );
      final second = await DataImportService.start(
        book.session,
        book.entity.id!,
        DataImportSource.ynabApi,
      );
      final previewed = await DataImportService.previewYnab(
        book.session,
        second.id!,
        'good-token',
        'plan-1',
      );
      expect(previewed.summary!.alreadyImportedCount, 4);
      expect(
        previewed.summary!.accounts.every((a) => a.alreadyImported),
        isTrue,
      );
      final applied = await applyAll(second.id!);
      expect(applied.progress!.accountsCreated, 0);
      expect(applied.progress!.transactionsCreated, 1);
      expect(applied.progress!.envelopesCreated, 0);
      expect(await transactionCount(), transactions + 1);
      expect(
        await Account.db.count(
          book.session,
          where: (t) => t.entityId.equals(book.entity.id),
        ),
        4,
      );
    });
  });

  group('exported files', () {
    Future<DataImport> upload(
      DataImportSource source,
      Map<String, List<int>> files, {
      int partSize = 300 * 1024,
    }) async {
      final started = await DataImportService.start(
        book.session,
        book.entity.id!,
        source,
      );
      for (final entry in files.entries) {
        final bytes = entry.value;
        for (var i = 0, part = 0; i < bytes.length; i += partSize, part++) {
          final end = i + partSize > bytes.length ? bytes.length : i + partSize;
          await DataImportService.addFilePart(
            book.session,
            started.id!,
            entry.key,
            part,
            base64Encode(bytes.sublist(i, end)),
          );
        }
      }
      return started;
    }

    test('Monarch CSV in parts: pairs card payments as transfers', () async {
      const csv =
          'Date,Merchant,Category,Account,Original Statement,Notes,Amount,Tags\n'
          '2026-11-01,Acme,Paychecks,Chase Checking,ACME,,2500.00,\n'
          '2026-11-02,Whole Foods,Groceries,Sapphire Card,WFM,,-84.23,\n'
          '2026-11-03,Chase,Credit Card Payment,Chase Checking,PAY,,-84.23,\n'
          '2026-11-03,Chase,Credit Card Payment,Sapphire Card,THANKS,,84.23,\n';
      final started = await upload(DataImportSource.monarch, {
        'Transactions.csv': utf8.encode(csv),
      }, partSize: 50);
      expect(
        await DataImportBlob.db.count(
          book.session,
          where: (t) => t.dataImportId.equals(started.id),
        ),
        greaterThan(1),
      );
      final previewed = await DataImportService.preview(
        book.session,
        started.id!,
      );
      expect(previewed.summary!.transactionCount, 2);
      expect(previewed.summary!.transferCount, 1);
      final applied = await applyAll(started.id!);
      expect(
        applied.progress!.errorCount,
        0,
        reason: applied.progress!.errors.join(),
      );
      expect(await book.cachedBalanceMinor(await account('Sapphire Card')), 0);
      expect(
        await book.cachedBalanceMinor(await account('Chase Checking')),
        250000 - 8423,
      );
      expect(
        (await Envelope.db.find(
          book.session,
          where: (t) => t.entityId.equals(book.entity.id),
        )).map((e) => e.name),
        ['Groceries'],
      );
      expect(await DataImportBlob.db.count(book.session), 0);
    });

    test('YNAB export zip with register and plan', () async {
      const register =
          '"Account","Flag","Date","Payee","Category Group/Category","Category Group","Category","Memo","Outflow","Inflow","Cleared"\n'
          '"Checking","","11/15/2026","Employer","Inflow: Ready to Assign","Inflow","Ready to Assign","","\$0.00","\$1,000.00","Reconciled"\n'
          '"Checking","","11/16/2026","Shop","Bills: Groceries","Bills","Groceries","","\$12.50","\$0.00","Cleared"\n';
      const planCsv =
          '"Month","Category Group/Category","Category Group","Category","Assigned","Activity","Available"\n'
          '"Nov 2026","Bills: Groceries","Bills","Groceries","\$100.00","-\$12.50","\$87.50"\n';
      final archive = Archive()
        ..addFile(
          ArchiveFile.bytes(
            'Household as of 2026-12-01 Register.csv',
            utf8.encode(register),
          ),
        )
        ..addFile(
          ArchiveFile.bytes(
            'Household as of 2026-12-01 Plan.csv',
            utf8.encode(planCsv),
          ),
        );
      final started = await upload(DataImportSource.ynabExport, {
        'YNAB Export - Household.zip': ZipEncoder().encode(archive),
      });
      final previewed = await DataImportService.preview(
        book.session,
        started.id!,
      );
      expect(previewed.summary!.allocationCount, 1);
      final applied = await applyAll(started.id!);
      expect(applied.progress!.allocationsCreated, 1);
      expect(applied.progress!.transactionsCreated, 2);
      expect(
        await book.cachedBalanceMinor(await account('Checking')),
        100000 - 1250,
      );
    });

    test(
      'a bad file is refused with its columns, and discard deletes it',
      () async {
        final started = await upload(DataImportSource.monarch, {
          'wrong.csv': utf8.encode('Date,Merchant\n2026-11-01,Bus\n'),
        });
        final refused = await DataImportService.preview(
          book.session,
          started.id!,
        );
        expect(refused.status, DataImportStatus.collecting);
        expect(refused.error, contains('It has: Date, Merchant'));
        final discarded = await DataImportService.discard(
          book.session,
          started.id!,
        );
        expect(discarded.status, DataImportStatus.discarded);
        expect(await DataImportBlob.db.count(book.session), 0);
        await expectLater(
          DataImportApplier.step(book.session, started.id!),
          throwsA(isA<ValidationException>()),
        );
      },
    );

    test('Xero contacts and sales invoices go to invoicing', () async {
      const contacts =
          '*ContactName,EmailAddress,POAddressLine1,POCity,POPostalCode,POCountry,TaxNumber\n'
          'Acme Ltd,accounts@acme.example,1 High Street,London,EC1A 1AA,United Kingdom,GB123456789\n'
          'Paper Co,,,,,,\n';
      const invoices =
          'ContactName,InvoiceNumber,Reference,InvoiceDate,DueDate,Total,TaxTotal,InvoiceAmountPaid,InvoiceAmountDue,Description,Quantity,UnitAmount,LineAmount,AccountCode,TaxType,TaxAmount,Currency,Type,Status\n'
          'Acme Ltd,INV-0041,PO-9,01/11/2026,15/11/2026,120.00,20.00,120.00,0.00,Design work,2,50.00,100.00,200,20% (VAT on Income),20.00,GBP,Sales invoice,Paid\n'
          'Acme Ltd,INV-0042,,13/11/2026,27/11/2026,60.00,10.00,0.00,60.00,Hosting,1,60.00,60.00,200,20% (VAT on Income),10.00,GBP,Sales invoice,Awaiting Payment\n'
          'Acme Ltd,CN-0001,,20/11/2026,,12.00,2.00,0.00,12.00,Refund,1,-10.00,-10.00,200,20% (VAT on Income),-2.00,GBP,Sales credit note,Awaiting Payment\n';
      const bills =
          'ContactName,InvoiceNumber,InvoiceDate,DueDate,Description,Quantity,UnitAmount,AccountCode,TaxType,TaxAmount,Currency\n'
          'Paper Co,B-77,02/11/2026,30/11/2026,Paper,3,1.333,429,No VAT,0.00,GBP\n';
      final started = await upload(DataImportSource.xero, {
        'Contacts.csv': utf8.encode(contacts),
        'Invoices.csv': utf8.encode(invoices),
        'Bills.csv': utf8.encode(bills),
      });
      final previewed = await DataImportService.preview(
        book.session,
        started.id!,
        dayFirst: true,
      );
      expect(previewed.error, isNull);
      expect(previewed.summary!.invoiceCount, 4);

      var applied = previewed;
      while (applied.status != DataImportStatus.applied) {
        applied = await DataImportApplier.step(book.session, started.id!);
      }
      expect(applied.progress!.contactsCreated, 1);
      expect(applied.progress!.invoicesCreated, 2);
      expect(applied.progress!.errors.single, contains('2 supplier bills'));

      final acme = await Contact.db.findFirstRow(
        book.session,
        where: (t) =>
            t.entityId.equals(book.entity.id) & t.name.equals('Acme Ltd'),
      );
      expect(acme!.email, 'accounts@acme.example');
      expect(acme.addressLines, '1 High Street\nUnited Kingdom');
      expect(acme.taxNumber, 'GB123456789');
      expect(
        await Contact.db.count(
          book.session,
          where: (t) =>
              t.entityId.equals(book.entity.id) & t.name.equals('Paper Co'),
        ),
        0,
      );

      final imported = await Invoice.db.find(
        book.session,
        where: (t) => t.entityId.equals(book.entity.id),
        orderBy: (t) => t.number,
      );
      expect(imported.map((i) => i.number), ['INV-0041', 'INV-0042']);
      expect(imported.first.contactId, acme.id);
      expect(imported.first.totalMinor, 12000);
      expect(imported.first.paidMinor, 12000);
      expect(imported.last.taxInclusive, isTrue);
      expect(imported.last.totalMinor, 6000);
      final lines = await InvoiceLine.db.find(
        book.session,
        where: (t) => t.invoiceId.equals(imported.last.id),
      );
      // Xero states an inclusive line gross; invoicing keeps it net.
      expect(lines.single.netMinor, 5000);
      expect(lines.single.taxMinor, 1000);
    });

    test('another person cannot see or apply an import', () async {
      final started = await upload(DataImportSource.monarch, {
        'a.csv': utf8.encode(
          'Date,Merchant,Category,Account,Original Statement,Notes,Amount,Tags\n'
          '2026-11-01,Bus,Transport,Card,,,-2.00,\n',
        ),
      });
      final stranger = await server.insertAuthUser();
      final strangerSession = server.authenticatedSession(stranger);
      await expectLater(
        DataImportService.get(strangerSession, started.id!),
        throwsA(isA<Exception>()),
      );
      await expectLater(
        DataImportApplier.step(strangerSession, started.id!),
        throwsA(isA<Exception>()),
      );
    });
  });
}
