import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/accounts/account_service.dart';
import 'package:openbudget_server/src/entities/entity_realtime_notifier.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/transactions/transaction_endpoint.dart';
import 'package:openbudget_server/src/transactions/transaction_writer.dart';
import 'package:test/test.dart';

import '../support/ledger_test_book.dart';
import '../support/pg_test_server.dart';

final _date = DateTime.utc(2026, 3, 10);
final _transaction = TransactionEndpoint();

void main() {
  late PgTestServer server;
  late LedgerTestBook book;
  late Account account;
  late LedgerAccount expense;

  setUpAll(() async {
    server = await PgTestServer.start();
    addTearDown(server.stop);
  });

  setUp(() async {
    EntityRealtimeNotifier.debugPublisher = LedgerTestBook.ignoreEvent;
    AccountService.debugPublisher = LedgerTestBook.ignoreEvent;
    TransactionWriter.debugPublisher = LedgerTestBook.ignoreEvent;
    addTearDown(() {
      EntityRealtimeNotifier.resetForTests();
      AccountService.resetForTests();
      TransactionWriter.resetForTests();
    });
    book = await LedgerTestBook.create(server);
    addTearDown(book.session.close);
    await book.enable();
    account = await book.addAccount(name: 'Synthetic checking');
    expense = (await book.chart()).firstWhere(
      (a) => a.type == LedgerAccountType.expense && a.systemRole == null,
    );
  });

  Future<TransactionView> imported({int amount = -1250}) async {
    final result = await _transaction.importRows(book.session, account.id!, [
      ImportRow(
        date: _date,
        description: 'Synthetic reference',
        payeeName: 'Synthetic merchant',
        amountMinor: amount,
        externalId: 'fixture-bank-1',
      ),
    ]);
    expect(result.insertedCount, 1);
    final register = await book.endpoint.listBankTransactions(
      book.session,
      book.entity.id!,
      account.id!,
    );
    return register.items.single;
  }

  test('the bank list says which lines are already in the books', () async {
    final view = await imported();
    expect(view.bookedJournalId, isNull);
    final row = view.transaction;
    final journal = (await book.endpoint.bankJournal(
      book.session,
      book.entity.id!,
      account.id!,
      row.id!,
      row.revision,
      categoryId: expense.id,
    ))!;
    final listed = await book.endpoint.listBankTransactions(
      book.session,
      book.entity.id!,
      account.id!,
    );
    expect(listed.items.single.bookedJournalId, journal.id);

    await book.endpoint.reverseJournal(book.session, journal.id!, _date);
    final reversed = await book.endpoint.listBankTransactions(
      book.session,
      book.entity.id!,
      account.id!,
    );
    expect(reversed.items.single.bookedJournalId, isNull);
  });

  test(
    'the bank list offers an entry booked by hand as probably the line',
    () async {
      final lines = LedgerLineBuilder(book.baseCurrency);
      final bank = await book.linkedAccount(
        await book.reloadAccount(account.id!),
      );
      // A different amount and an entry too far away are never offered.
      await book.post(
        _date.add(const Duration(days: 2)),
        [lines.debit(expense, 999), lines.credit(bank, 999)],
        reference: 'WRONG-1',
      );
      await book.post(
        _date.add(const Duration(days: 20)),
        [lines.debit(expense, 1250), lines.credit(bank, 1250)],
        reference: 'LATE-1',
      );
      final byHand = await book.post(
        _date.add(const Duration(days: 2)),
        [lines.debit(expense, 1250), lines.credit(bank, 1250)],
        reference: 'HALE-22',
      );
      final view = await imported();
      expect(view.bookedJournalId, isNull);
      expect(view.suggestedJournalId, byHand.id);
      expect(view.suggestedJournalReference, 'HALE-22');

      // Once the entry is reversed it no longer stands for the line.
      await book.endpoint.reverseJournal(book.session, byHand.id!, _date);
      final listed = await book.endpoint.listBankTransactions(
        book.session,
        book.entity.id!,
        account.id!,
      );
      expect(listed.items.single.suggestedJournalId, isNull);
    },
  );

  test(
    'concurrent selections post one ledger effect and preserve the register',
    () async {
      await _transaction.create(
        book.session,
        TransactionInput(
          accountId: account.id!,
          date: _date,
          amountMinor: 4000,
          lines: const [],
        ),
      );
      final view = await imported();
      final row = view.transaction;
      final bookId = book.entity.id!;
      final accountId = account.id!;
      final rowId = row.id!;
      final expenseId = expense.id!;
      expect(view.accountName, 'Synthetic checking');
      expect(view.payeeName, 'Synthetic merchant');
      expect(view.accountCurrencyCode, 'GBP');
      expect(row.externalId, 'fixture-bank-1');
      expect(row.date, _date);
      final before = await book.endpoint.trialBalance(
        book.session,
        bookId,
        _date,
      );
      expect(before.totalDebitMinor, 0);
      expect(before.totalCreditMinor, 0);
      expect((await book.reloadAccount(accountId)).balanceMinor, 2750);

      expect(
        await book.endpoint.bankJournal(
          book.session,
          bookId,
          accountId,
          rowId,
          row.revision,
        ),
        isNull,
      );
      final posted = await Future.wait([
        for (var i = 0; i < 2; i++)
          book.endpoint.bankJournal(
            book.newSession(),
            bookId,
            accountId,
            rowId,
            row.revision,
            categoryId: expenseId,
          ),
      ]);
      final journal = posted.first!;
      expect(posted.last!.id, journal.id);
      expect(journal.status, JournalStatus.posted);
      expect(journal.source, JournalSource.transaction);
      expect(journal.sourceTransactionId, rowId);
      expect(journal.sourceRevision, row.revision);
      expect(journal.postedBy, book.userId);
      expect(journal.date, row.date);
      expect(
        (await book.endpoint.bankJournal(
          book.session,
          bookId,
          accountId,
          rowId,
          row.revision,
        ))!.id,
        journal.id,
      );
      expect(
        await book.endpoint.listJournals(book.session, bookId),
        hasLength(1),
      );

      final after = await book.endpoint.trialBalance(
        book.session,
        bookId,
        _date,
      );
      expect(after.totalDebitMinor, 1250);
      expect(after.totalCreditMinor, 1250);
      expect(
        after.rows
            .singleWhere((line) => line.ledgerAccountId == expenseId)
            .debitMinor,
        1250,
      );
      expect(
        after.rows
            .singleWhere(
              (line) => line.ledgerAccountId == account.ledgerAccountId,
            )
            .creditMinor,
        1250,
      );
      final stored = (await _transaction.get(book.session, rowId)).transaction;
      expect(stored.externalId, row.externalId);
      expect(stored.amountMinor, row.amountMinor);
      expect(stored.revision, row.revision);
      expect((await book.reloadAccount(accountId)).balanceMinor, 2750);

      await expectLater(
        _transaction.delete(book.session, rowId),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        _transaction.update(
          book.session,
          rowId,
          TransactionInput(
            accountId: accountId,
            date: row.date,
            amountMinor: -1400,
            lines: const [],
          ),
        ),
        throwsA(isA<ValidationException>()),
      );
    },
  );

  test(
    'rejects wrong ownership, account, category and stale revisions',
    () async {
      final row = (await imported(amount: 2000)).transaction;
      final stranger = await LedgerTestBook.createStranger(server);
      addTearDown(stranger.session.close);
      await stranger.enable();
      final foreignCategory = (await stranger.chart()).firstWhere(
        (a) => a.type == LedgerAccountType.expense && a.systemRole == null,
      );
      final wrongAccount = await book.addAccount(name: 'Other checking');
      final manual = (await _transaction.create(
        book.session,
        TransactionInput(
          accountId: account.id!,
          date: _date,
          amountMinor: 3000,
          lines: const [],
        ),
      )).transaction;

      await expectLater(
        book.endpoint.listBankTransactions(
          stranger.session,
          book.entity.id!,
          account.id!,
        ),
        throwsA(isA<ForbiddenException>()),
      );
      await expectLater(
        book.endpoint.bankJournal(
          stranger.session,
          book.entity.id!,
          account.id!,
          row.id!,
          row.revision,
          categoryId: expense.id,
        ),
        throwsA(isA<ForbiddenException>()),
      );
      await expectLater(
        book.endpoint.bankJournal(
          book.session,
          book.entity.id!,
          wrongAccount.id!,
          row.id!,
          row.revision,
          categoryId: expense.id,
        ),
        throwsA(isA<NotFoundException>()),
      );
      await expectLater(
        book.endpoint.bankJournal(
          book.session,
          book.entity.id!,
          account.id!,
          row.id!,
          row.revision + 1,
          categoryId: expense.id,
        ),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        book.endpoint.bankJournal(
          book.session,
          book.entity.id!,
          account.id!,
          row.id!,
          row.revision,
          categoryId: foreignCategory.id,
        ),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        book.endpoint.bankJournal(
          book.session,
          book.entity.id!,
          account.id!,
          manual.id!,
          manual.revision,
          categoryId: expense.id,
        ),
        throwsA(isA<ValidationException>()),
      );
      expect(
        await book.endpoint.listJournals(book.session, book.entity.id!),
        isEmpty,
      );
      expect((await book.reloadAccount(account.id!)).balanceMinor, 5000);
    },
  );
}
