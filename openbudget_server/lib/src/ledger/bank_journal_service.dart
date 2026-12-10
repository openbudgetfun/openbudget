part of 'ledger_service.dart';

/// Records a bank register movement in the ledger without changing the register.
abstract final class BankJournalService {
  static const Set<AccountKind> _bankKinds = {
    AccountKind.checking,
    AccountKind.savings,
    AccountKind.creditCard,
  };

  static Future<TransactionPage> list(
    Session session,
    UuidValue entityId,
    UuidValue accountId, {
    String? cursor,
  }) async {
    await LedgerService._requireLedgerEntity(session, entityId);
    final account = await _bankAccount(session, entityId, accountId);
    final page = await TransactionService.list(
      session,
      TransactionQuery(
        entityId: entityId,
        accountId: accountId,
        cursor: cursor,
      ),
      importedOnly: true,
    );
    final ids = [for (final item in page.items) ?item.transaction.id];
    if (ids.isEmpty) return page;
    // Which lines are already in the books, so the list can say so before
    // anyone opens one. A reversed entry no longer books its line.
    final journals = await Journal.db.find(
      session,
      where: (j) =>
          j.entityId.equals(entityId) &
          j.sourceTransactionId.inSet(ids.toSet()) &
          j.status.notEquals(JournalStatus.reversed),
    );
    final booked = {
      for (final journal in journals) ?journal.sourceTransactionId: journal.id,
    };
    final suggested = await _suggest(session, entityId, account, [
      for (final item in page.items)
        if (booked[item.transaction.id] == null) item.transaction,
    ]);
    return page.copyWith(
      items: [
        for (final item in page.items)
          item.copyWith(
            bookedJournalId: booked[item.transaction.id],
            suggestedJournalId: suggested[item.transaction.id]?.id,
            suggestedJournalReference:
                suggested[item.transaction.id]?.reference,
          ),
      ],
    );
  }

  /// How far apart a bank line and an entry booked by hand may be dated and
  /// still be offered as the same movement.
  static const _matchDays = 7;

  /// For each line not yet booked, a posted entry that is probably it: an
  /// exact match on amount against the account's book account, with no bank
  /// line of its own, dated within [_matchDays], nearest date first. Each
  /// entry is offered for one line at most. Nothing is linked or changed:
  /// the list only says so, and the person decides.
  static Future<Map<UuidValue, Journal>> _suggest(
    Session session,
    UuidValue entityId,
    Account account,
    List<model.Transaction> lines,
  ) async {
    final bankId = account.ledgerAccountId;
    final open = [
      for (final line in lines)
        if (line.id != null && line.amountMinor != 0) line,
    ];
    if (bankId == null || open.isEmpty) return {};
    final dates = [for (final line in open) line.date];
    final first = dates.reduce((a, b) => a.isBefore(b) ? a : b);
    final last = dates.reduce((a, b) => a.isAfter(b) ? a : b);
    final journals = await Journal.db.find(
      session,
      where: (j) =>
          j.entityId.equals(entityId) &
          j.status.equals(JournalStatus.posted) &
          j.sourceTransactionId.equals(null) &
          j.reversalOfJournalId.equals(null) &
          j.date.between(
            first.subtract(const Duration(days: _matchDays)),
            last.add(const Duration(days: _matchDays)),
          ),
    );
    if (journals.isEmpty) return {};
    final byId = {for (final journal in journals) journal.id!: journal};
    final bankLines = await JournalLine.db.find(
      session,
      where: (l) =>
          l.journalId.inSet(byId.keys.toSet()) &
          l.ledgerAccountId.equals(bankId),
    );
    // What each entry did to the bank account: money in is a debit.
    final moved = <UuidValue, int>{};
    for (final line in bankLines) {
      moved[line.journalId] =
          (moved[line.journalId] ?? 0) +
          line.baseDebitMinor -
          line.baseCreditMinor;
    }
    final used = <UuidValue>{};
    final result = <UuidValue, Journal>{};
    for (final line in open) {
      Journal? best;
      var bestGap = _matchDays + 1;
      for (final MapEntry(key: id, value: amount) in moved.entries) {
        if (used.contains(id) || amount != line.baseAmountMinor) continue;
        final gap = byId[id]!.date.difference(line.date).inDays.abs();
        if (gap < bestGap) {
          best = byId[id];
          bestGap = gap;
        }
      }
      if (best != null) {
        used.add(best.id!);
        result[line.id!] = best;
      }
    }
    return result;
  }

  static Future<Journal?> resolve(
    Session session,
    UuidValue entityId,
    UuidValue accountId,
    UuidValue transactionId,
    int revision, {
    UuidValue? categoryId,
  }) async {
    final actorId = EntityAccess.userId(session);
    final result = await session.db.transaction((tx) async {
      // Match ledger mutation lock order, then lock the account and its row
      // in TransactionWriter's order so the movement cannot change or vanish.
      final entity = await EntityAccess.requireAccess(
        session,
        entityId,
        transaction: tx,
        lock: true,
        permission: EntityPermission.books,
      );
      LedgerService._requireLedger(entity);
      final account = await _bankAccount(session, entityId, accountId, tx: tx);
      final movement = await model.Transaction.db.findFirstRow(
        session,
        where: (row) =>
            row.id.equals(transactionId) &
            row.entityId.equals(entityId) &
            row.accountId.equals(accountId),
        transaction: tx,
        lockMode: LockMode.forUpdate,
      );

      if (movement == null) {
        throw NotFoundException(message: 'Bank transaction not found');
      }

      if (movement.revision != revision) {
        throw ValidationException(
          message: 'This bank transaction changed. Select it again.',
        );
      }

      final existing = await Journal.db.findFirstRow(
        session,
        where: (j) =>
            j.entityId.equals(entityId) &
            j.source.equals(JournalSource.transaction) &
            j.sourceTransactionId.equals(transactionId) &
            j.sourceRevision.equals(revision),
        transaction: tx,
      );

      if (existing != null) return (journal: existing, created: false);

      if (await Journal.db.findFirstRow(
            session,
            where: (j) =>
                j.entityId.equals(entityId) &
                j.sourceTransactionId.equals(transactionId) &
                j.status.notEquals(JournalStatus.reversed),
            transaction: tx,
          ) !=
          null) {
        throw ValidationException(
          message: 'An earlier revision already has a book entry.',
        );
      }

      LedgerService._requireWritable(entity);
      await _requireSupported(session, tx, entity, account, movement);
      LedgerService._requireCivilDate(movement.date, 'date');
      LedgerService._rejectLockedDate(
        movement.date,
        await LedgerService._readLock(session, entity, tx),
      );
      final allocation = await _allocation(session, tx, movement);

      if (categoryId == null) return (journal: null, created: false);

      final category = await LedgerAccount.db.findById(
        session,
        categoryId,
        transaction: tx,
      );

      if (category == null ||
          category.entityId != entityId ||
          category.systemRole != null ||
          (category.currencyCode != null &&
              category.currencyCode != account.currencyCode) ||
          (category.type != LedgerAccountType.expense &&
              category.type != LedgerAccountType.income) ||
          (allocation.ledgerAccountId != null &&
              allocation.ledgerAccountId != categoryId)) {
        throw ValidationException(
          message: 'Choose an income or expense category for this transaction.',
        );
      }

      final payeeId = movement.payeeId;
      final payee = payeeId == null
          ? null
          : await Payee.db.findById(session, payeeId, transaction: tx);
      final narration =
          LedgerService._normaliseOptional(movement.description) ??
          (payee?.entityId == entityId ? payee?.name : null);
      final journal = await _record(
        session,
        tx,
        entity,
        account,
        movement,
        categoryId,
        actorId,
        narration,
      );
      return (journal: journal, created: true);
    });

    if (result.created) {
      await EntityRealtimeNotifier.notify(
        session,
        entityId,
        ChangeScope.ledger,
      );
    }

    return result.journal;
  }

  static Future<Account> _bankAccount(
    Session session,
    UuidValue entityId,
    UuidValue accountId, {
    Transaction? tx,
  }) async {
    final account = await Account.db.findFirstRow(
      session,
      where: (account) =>
          account.id.equals(accountId) & account.entityId.equals(entityId),
      transaction: tx,
      lockMode: tx == null ? null : LockMode.forUpdate,
    );

    if (account == null) {
      throw NotFoundException(message: 'Bank account not found');
    }

    if (account.balanceSource != AccountBalanceSource.transactions ||
        !_bankKinds.contains(account.kind)) {
      throw ValidationException(
        message: 'Choose a checking, savings or credit card register.',
      );
    }

    return account;
  }

  static Future<void> _requireSupported(
    Session session,
    Transaction tx,
    Entity entity,
    Account account,
    model.Transaction movement,
  ) async {
    if (movement.externalId == null ||
        movement.kind != TransactionKind.standard ||
        movement.amountMinor == 0 ||
        account.ledgerAccountId == null) {
      throw ValidationException(
        message: 'Only imported bank movements with a linked book account can be recorded here.',
      );
    }

    if (account.currencyCode != entity.baseCurrencyCode ||
        movement.amountMinor != movement.baseAmountMinor ||
        movement.fxRateSource != FxRateSource.identity) {
      throw ValidationException(
        message: 'This bank transaction needs foreign currency accounting.',
      );
    }

    final transfer = await Transfer.db.findFirstRow(
      session,
      where: (t) =>
          t.fromTransactionId.equals(movement.id) |
          t.toTransactionId.equals(movement.id),
      transaction: tx,
    );

    if (transfer != null) {
      throw ValidationException(
        message: 'A bank transfer needs both sides recorded together.',
      );
    }
  }

  static Future<TransactionLine> _allocation(
    Session session,
    Transaction tx,
    model.Transaction movement,
  ) async {
    final lines = await TransactionLine.db.find(
      session,
      where: (line) => line.transactionId.equals(movement.id),
      transaction: tx,
      limit: 2,
    );

    if (lines.length != 1 ||
        lines.single.amountMinor != movement.amountMinor ||
        lines.single.baseAmountMinor != movement.baseAmountMinor ||
        lines.single.taxCategoryCode != null ||
        lines.single.businessUsePercent != null ||
        lines.single.salesTaxMinor != null) {
      throw ValidationException(
        message: 'Bank transactions with splits or existing tax coding need separate review.',
      );
    }

    return lines.single;
  }

  static Future<Journal> _record(
    Session session,
    Transaction tx,
    Entity entity,
    Account account,
    model.Transaction movement,
    UuidValue categoryId,
    UuidValue actorId,
    String? narration,
  ) async {
    final bankId = account.ledgerAccountId!;
    final amount = movement.amountMinor.abs();
    final moneyIn = movement.amountMinor > 0;
    final inputs = [
      for (final (id, debit) in [(bankId, moneyIn), (categoryId, !moneyIn)])
        JournalLineInput(
          ledgerAccountId: id,
          debitMinor: debit ? amount : 0,
          creditMinor: debit ? 0 : amount,
          currencyCode: account.currencyCode,
          baseDebitMinor: debit ? amount : 0,
          baseCreditMinor: debit ? 0 : amount,
          fxRate: movement.fxRate,
          fxRateDate: movement.fxRateDate,
          fxRateSource: movement.fxRateSource,
        ),
    ];
    final lines = await LedgerService._buildDrafts(
      session,
      tx,
      entity: entity,
      journalDate: movement.date,
      lines: inputs,
    );
    final now = DateTime.now().toUtc();
    final journal = await Journal.db.insertRow(
      session,
      Journal(
        entityId: entity.id!,
        date: movement.date,
        narration: narration,
        status: JournalStatus.posted,
        source: JournalSource.transaction,
        sourceTransactionId: movement.id,
        sourceRevision: movement.revision,
        postedAt: now,
        postedBy: actorId,
        createdAt: now,
      ),
      transaction: tx,
    );
    await JournalLine.db.insert(session, [
      for (final (index, line) in lines.indexed)
        JournalLine(
          journalId: journal.id!,
          lineNumber: index,
          ledgerAccountId: line.account.id!,
          debitMinor: line.debitMinor,
          creditMinor: line.creditMinor,
          currencyCode: line.currencyCode,
          baseDebitMinor: line.baseDebitMinor,
          baseCreditMinor: line.baseCreditMinor,
          fxRate: line.fxRate,
          fxRateDate: line.fxRateDate,
          fxRateSource: line.fxRateSource,
        ),
    ], transaction: tx);
    await LedgerService._writeAudit(
      session,
      transaction: tx,
      entity: entity,
      actorId: actorId,
      action: AuditAction.journalPosted,
      subjectType: AuditSubject.journal,
      subjectId: journal.id,
      payload: {
        'status': journal.status.name,
        'sourceTransactionId': movement.id.toString(),
        'sourceRevision': movement.revision,
        'totalBaseDebitMinor': amount,
      },
    );
    return journal;
  }
}
