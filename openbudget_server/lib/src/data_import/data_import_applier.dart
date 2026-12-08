import 'dart:convert';

import 'package:crypto/crypto.dart';
import 'package:meta/meta.dart';
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/accounts/account_service.dart';
import 'package:openbudget_server/src/data_import/data_import_documents.dart';
import 'package:openbudget_server/src/data_import/data_import_service.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/entities/entity_realtime_notifier.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/generated/transactions/transaction.dart'
    as model;
import 'package:openbudget_server/src/transactions/transaction_writer.dart';
import 'package:serverpod/serverpod.dart';

/// Writes a previewed import into its budget, one bounded step at a time.
///
/// Each [step] runs in one database transaction and commits on its own, so
/// a long YNAB history is written across many short requests the app makes
/// in a row, and an import the person leaves continues where it stopped.
/// Every record written is linked to its source id in [DataImportLink];
/// a step skips linked records, so retrying a step, or running the same
/// import again months later, adds only what is new.
///
/// Phases, in order: accounts, plan (envelope groups, envelopes and goals),
/// transactions, transfers, allocations (assigned money), documents
/// (contacts and invoices) and finish (closing accounts the other app had
/// closed). Transactions go through [TransactionWriter], so balances, FX
/// rates, period locks and ledger links follow the same rules as any other
/// write.
abstract final class DataImportApplier {
  static final _log = ObLogger('DataImportApplier');

  /// Transactions or transfers written per step.
  @visibleForTesting
  static int batchSize = 150;

  /// Allocations written per step.
  static const allocationBatch = 2000;

  static const _maxErrors = 50;

  static const _phases = [
    'accounts',
    'plan',
    'transactions',
    'transfers',
    'allocations',
    'documents',
    'finish',
    'done',
  ];

  /// Writes the next batch and returns the import as it now stands.
  static Future<DataImport> step(Session session, UuidValue importId) async {
    final changed = <ChangeScope>{};
    final DataImport result;
    try {
      result = await TransactionWriter.inTransaction(
        session,
        (tx) => _step(session, importId, tx, changed),
      );
    } on ValidationException {
      rethrow;
    } on NotFoundException {
      rethrow;
    } on Exception catch (error, stack) {
      _log.severe('Import step failed import=$importId', error, stack);
      await _markFailed(
        session,
        importId,
        'Something went wrong while writing. Try again to continue.',
      );
      rethrow;
    }
    for (final scope in changed) {
      await EntityRealtimeNotifier.notify(session, result.entityId, scope);
    }
    return result;
  }

  static Future<DataImport> _step(
    Session session,
    UuidValue importId,
    Transaction tx,
    Set<ChangeScope> changed,
  ) async {
    final record = await DataImportService.lockOwned(session, importId, tx);
    switch (record.status) {
      case DataImportStatus.previewed:
      case DataImportStatus.applying:
      case DataImportStatus.failed:
        break;
      case DataImportStatus.applied:
        return record;
      case DataImportStatus.collecting:
        throw ValidationException(message: 'Preview this import first');
      case DataImportStatus.discarded:
        throw ValidationException(message: 'This import was discarded');
    }
    final entity = await EntityAccess.requireAccess(
      session,
      record.entityId,
      transaction: tx,
    );
    if (entity.archivedAt != null) {
      throw ValidationException(message: 'An archived budget takes no imports');
    }
    final bundle = await DataImportService.loadBundle(
      session,
      importId,
      transaction: tx,
    );
    final run = _Run(
      session: session,
      tx: tx,
      record: record,
      entity: entity,
      bundle: bundle,
      progress: record.progress ?? _startProgress(bundle),
    );
    await run.loadLinks();

    var phase = run.progress.phase;
    // Phases with nothing left fall through to the next within one step,
    // until one does real work.
    while (phase != 'done') {
      final worked = switch (phase) {
        'accounts' => await run.accounts(changed),
        'plan' => await run.plan(changed),
        'transactions' => await run.transactions(changed),
        'transfers' => await run.transfers(changed),
        'allocations' => await run.allocations(changed),
        'documents' => await run.documents(),
        'finish' => await run.finish(changed),
        _ => false,
      };
      if (worked) break;
      phase = _phases[_phases.indexOf(phase) + 1];
      run.progress = run.progress.copyWith(phase: phase);
    }

    final done = phase == 'done';
    final progress = run.progress.copyWith(done: run.doneCount());
    final now = DateTime.now().toUtc();
    if (done) {
      await DataImportBlob.db.deleteWhere(
        session,
        where: (t) => t.dataImportId.equals(importId),
        transaction: tx,
      );
    }
    return DataImport.db.updateRow(
      session,
      record.copyWith(
        status: done ? DataImportStatus.applied : DataImportStatus.applying,
        progress: progress,
        // Clearing the last failure; null is not this field's default.
        // ignore: avoid_redundant_argument_values
        error: null,
        updatedAt: now,
        appliedAt: done ? now : null,
      ),
      transaction: tx,
    );
  }

  static DataImportProgress _startProgress(MigrationBundle bundle) =>
      DataImportProgress(
        phase: 'accounts',
        done: 0,
        total:
            bundle.accounts.length +
            bundle.groups.length +
            bundle.envelopes.length +
            bundle.goals.length +
            bundle.transactions.length +
            bundle.transfers.length +
            bundle.allocations.length +
            bundle.contacts.length +
            bundle.invoices.length,
        accountsCreated: 0,
        envelopesCreated: 0,
        transactionsCreated: 0,
        transfersCreated: 0,
        allocationsCreated: 0,
        goalsCreated: 0,
        skippedDuplicates: 0,
        contactsCreated: 0,
        invoicesCreated: 0,
        errors: const [],
        errorCount: 0,
      );

  static Future<void> _markFailed(
    Session session,
    UuidValue importId,
    String message,
  ) async {
    final record = await DataImport.db.findById(session, importId);
    if (record == null) return;
    await DataImport.db.updateRow(
      session,
      record.copyWith(
        status: DataImportStatus.failed,
        error: message,
        updatedAt: DateTime.now().toUtc(),
      ),
    );
  }

  /// The transaction `externalId` for an imported record: short, stable and
  /// unique per budget, whatever the length of the source id.
  static String externalId(String scope, String sourceId) {
    final digest = sha256.convert(utf8.encode('$scope|$sourceId')).toString();
    return 'import:${digest.substring(0, 40)}';
  }
}

final class _Run {
  _Run({
    required this.session,
    required this.tx,
    required this.record,
    required this.entity,
    required this.bundle,
    required this.progress,
  });

  final Session session;
  final Transaction tx;
  final DataImport record;
  final Entity entity;
  final MigrationBundle bundle;
  DataImportProgress progress;

  /// kind -> source id -> target id (null when skipped).
  final links = <String, Map<String, UuidValue?>>{};

  String get scope => bundle.linkScope;

  Future<void> loadLinks() async {
    final rows = await DataImportLink.db.find(
      session,
      where: (t) => t.entityId.equals(entity.id) & t.scope.equals(scope),
      transaction: tx,
    );
    for (final row in rows) {
      links.putIfAbsent(row.kind, () => {})[row.sourceId] = row.targetId;
    }
  }

  bool linked(String kind, String sourceId) =>
      links[kind]?.containsKey(sourceId) ?? false;

  UuidValue? target(String kind, String? sourceId) =>
      sourceId == null ? null : links[kind]?[sourceId];

  Future<void> link(String kind, String sourceId, UuidValue? targetId) async {
    links.putIfAbsent(kind, () => {})[sourceId] = targetId;
    await DataImportLink.db.insertRow(
      session,
      DataImportLink(
        entityId: entity.id!,
        scope: scope,
        kind: kind,
        sourceId: sourceId,
        targetId: targetId,
        dataImportId: record.id!,
      ),
      transaction: tx,
    );
  }

  void error(String message) {
    progress = progress.copyWith(
      errorCount: progress.errorCount + 1,
      errors: progress.errors.length >= DataImportApplier._maxErrors
          ? progress.errors
          : [...progress.errors, message],
    );
  }

  int doneCount() {
    var count = 0;
    int linkedOf(String kind, Iterable<String> ids) =>
        ids.where((id) => linked(kind, id)).length;
    count += linkedOf('account', bundle.accounts.map((a) => a.sourceId));
    count += linkedOf('category', bundle.groups.map((g) => g.sourceId));
    count += linkedOf('envelope', bundle.envelopes.map((e) => e.sourceId));
    count += linkedOf('goal', bundle.goals.map((g) => g.envelopeSourceId));
    count += linkedOf(
      'transaction',
      bundle.transactions.map((t) => t.sourceId),
    );
    count += linkedOf('transfer', bundle.transfers.map((t) => t.sourceId));
    count += linkedOf('allocation', bundle.allocations.map(_allocationId));
    if (progress.phase == 'finish' || progress.phase == 'done') {
      count += bundle.contacts.length + bundle.invoices.length;
    }
    return count;
  }

  bool get planCurrencyMatches =>
      (bundle.currencyCode ?? entity.baseCurrencyCode) ==
      entity.baseCurrencyCode;

  // ── accounts ──

  Future<bool> accounts(Set<ChangeScope> changed) async {
    final pending = [
      for (final account in bundle.accounts)
        if (!linked('account', account.sourceId)) account,
    ];
    if (pending.isEmpty) return false;
    final existing = await Account.db.find(
      session,
      where: (t) => t.entityId.equals(entity.id),
      transaction: tx,
    );
    final names = {for (final account in existing) account.name.toLowerCase()};
    var created = 0;
    for (final source in pending) {
      var name = source.name.isEmpty ? 'Imported account' : source.name;
      if (names.contains(name.toLowerCase())) {
        name = '$name (${bundle.source.appName})';
      }
      if (name.length > 100) name = name.substring(0, 100);
      try {
        final account = await AccountService.createInTransaction(
          session,
          tx,
          entityId: entity.id!,
          name: name,
          kind: source.kind,
          currencyCode: source.currencyCode ?? entity.baseCurrencyCode,
          balanceSource: AccountBalanceSource.transactions,
          onBudget: source.onBudget,
          note: source.note,
        );
        names.add(name.toLowerCase());
        await link('account', source.sourceId, account.id);
        created++;
      } on ValidationException catch (failure) {
        await link('account', source.sourceId, null);
        error('Account "${source.name}": ${failure.message}');
      }
    }
    progress = progress.copyWith(
      accountsCreated: progress.accountsCreated + created,
    );
    changed.add(ChangeScope.accounts);
    return true;
  }

  // ── plan: groups, envelopes and goals ──

  Future<bool> plan(Set<ChangeScope> changed) async {
    final groups = [
      for (final group in bundle.groups)
        if (!linked('category', group.sourceId)) group,
    ];
    final envelopes = [
      for (final envelope in bundle.envelopes)
        if (!linked('envelope', envelope.sourceId)) envelope,
    ];
    final goals = [
      for (final goal in bundle.goals)
        if (!linked('goal', goal.envelopeSourceId)) goal,
    ];
    if (groups.isEmpty && envelopes.isEmpty && goals.isEmpty) return false;

    final now = DateTime.now().toUtc();
    final categories = await Category.db.find(
      session,
      where: (t) => t.entityId.equals(entity.id),
      transaction: tx,
    );
    final categoryByName = {
      for (final category in categories) _fold(category.name): category,
    };
    var categoryOrder = categories.fold<int>(
      -1,
      (max, row) => row.sortOrder > max ? row.sortOrder : max,
    );
    for (final group in groups) {
      final name = _name(group.name, 'Imported');
      var category = categoryByName[_fold(name)];
      category ??= await Category.db.insertRow(
        session,
        Category(
          entityId: entity.id!,
          name: name,
          sortOrder: ++categoryOrder,
          isHidden: group.hidden,
          createdAt: now,
          updatedAt: now,
        ),
        transaction: tx,
      );
      categoryByName[_fold(name)] = category;
      await link('category', group.sourceId, category.id);
    }

    final existingEnvelopes = await Envelope.db.find(
      session,
      where: (t) => t.entityId.equals(entity.id),
      transaction: tx,
    );
    final envelopeByKey = {
      for (final envelope in existingEnvelopes)
        '${envelope.categoryId}|${_fold(envelope.name)}': envelope,
    };
    final orderByCategory = <UuidValue, int>{};
    for (final envelope in existingEnvelopes) {
      final current = orderByCategory[envelope.categoryId] ?? -1;
      if (envelope.sortOrder > current) {
        orderByCategory[envelope.categoryId] = envelope.sortOrder;
      }
    }
    var created = 0;
    for (final source in envelopes) {
      final categoryId = target('category', source.groupSourceId);
      if (categoryId == null) {
        await link('envelope', source.sourceId, null);
        continue;
      }
      final name = _name(source.name, 'Imported');
      final key = '$categoryId|${_fold(name)}';
      var envelope = envelopeByKey[key];
      if (envelope == null) {
        final order = (orderByCategory[categoryId] ?? -1) + 1;
        orderByCategory[categoryId] = order;
        envelope = await Envelope.db.insertRow(
          session,
          Envelope(
            entityId: entity.id!,
            categoryId: categoryId,
            name: name,
            sortOrder: order,
            note: source.note,
            isHidden: source.hidden,
            createdAt: now,
            updatedAt: now,
          ),
          transaction: tx,
        );
        envelopeByKey[key] = envelope;
        created++;
      }
      await link('envelope', source.sourceId, envelope.id);
    }

    var goalsCreated = 0;
    if (goals.isNotEmpty) {
      final envelopeIds = {
        for (final goal in goals) target('envelope', goal.envelopeSourceId),
      }.whereType<UuidValue>().toSet();
      final existingGoals = envelopeIds.isEmpty
          ? const <EnvelopeGoal>[]
          : await EnvelopeGoal.db.find(
              session,
              where: (t) => t.envelopeId.inSet(envelopeIds),
              transaction: tx,
            );
      final hasGoal = {for (final goal in existingGoals) goal.envelopeId};
      for (final goal in goals) {
        final envelopeId = target('envelope', goal.envelopeSourceId);
        if (!planCurrencyMatches ||
            envelopeId == null ||
            hasGoal.contains(envelopeId)) {
          await link('goal', goal.envelopeSourceId, null);
          continue;
        }
        final row = await EnvelopeGoal.db.insertRow(
          session,
          EnvelopeGoal(
            entityId: entity.id!,
            envelopeId: envelopeId,
            kind: switch (goal.kind) {
              MigrationGoalKind.targetBalance => EnvelopeGoalKind.targetBalance,
              MigrationGoalKind.monthlyFunding =>
                EnvelopeGoalKind.monthlyFunding,
              MigrationGoalKind.targetByDate => EnvelopeGoalKind.targetByDate,
            },
            amountMinor: goal.amountMinor,
            targetDate: goal.kind == MigrationGoalKind.targetByDate
                ? goal.targetDate
                : null,
            createdAt: now,
            updatedAt: now,
          ),
          transaction: tx,
        );
        hasGoal.add(envelopeId);
        await link('goal', goal.envelopeSourceId, row.id);
        goalsCreated++;
      }
    }
    progress = progress.copyWith(
      envelopesCreated: progress.envelopesCreated + created,
      goalsCreated: progress.goalsCreated + goalsCreated,
    );
    changed.add(ChangeScope.plan);
    return true;
  }

  // ── transactions ──

  Future<bool> transactions(Set<ChangeScope> changed) async {
    final pending = <MigrationTransaction>[];
    var duplicates = 0;
    for (final row in bundle.transactions) {
      if (linked('transaction', row.sourceId)) continue;
      pending.add(row);
      if (pending.length >= DataImportApplier.batchSize) break;
    }
    if (pending.isEmpty) return false;

    final accounts = await _accounts();
    final byAccount = <UuidValue, List<String>>{};
    for (final row in pending) {
      final accountId = target('account', row.accountSourceId);
      if (accountId == null) continue;
      byAccount
          .putIfAbsent(accountId, () => [])
          .add(DataImportApplier.externalId(scope, row.sourceId));
    }
    final existing = <String, UuidValue>{};
    for (final entry in byAccount.entries) {
      existing.addAll(await _existingExternalIds(entry.key, entry.value));
    }

    var created = 0;
    for (final row in pending) {
      final accountId = target('account', row.accountSourceId);
      final account = accountId == null ? null : accounts[accountId];
      if (account == null) {
        await link('transaction', row.sourceId, null);
        error(
          '${_describe(row.date, row.amountMinor)}: its account was not imported',
        );
        continue;
      }
      final externalId = DataImportApplier.externalId(scope, row.sourceId);
      final already = existing[externalId];
      if (already != null) {
        await link('transaction', row.sourceId, already);
        duplicates++;
        continue;
      }
      final input = TransactionInput(
        accountId: account.id!,
        date: row.date,
        amountMinor: row.amountMinor,
        payeeName: _payee(row.payeeName),
        description: _payee(row.payeeName) ?? '',
        memo: _memo(row.memo),
        status: _status(row.clearing),
        lines: [
          for (final line in row.lines)
            TransactionLineInput(
              amountMinor: line.amountMinor,
              envelopeId: account.onBudget
                  ? target('envelope', line.envelopeSourceId)
                  : null,
              memo: _memo(line.memo),
            ),
        ],
      );
      try {
        final view = await TransactionWriter.create(
          session,
          input,
          transaction: tx,
          metadata: TransactionWriteMetadata(externalId: externalId),
        );
        await link('transaction', row.sourceId, view.transaction.id);
        created++;
      } on ValidationException catch (failure) {
        await link('transaction', row.sourceId, null);
        error(
          '${_describe(row.date, row.amountMinor, account)}: ${failure.message}',
        );
      } on FxRateUnavailableException catch (failure) {
        await link('transaction', row.sourceId, null);
        error(
          '${_describe(row.date, row.amountMinor, account)}: ${failure.message}',
        );
      }
    }
    progress = progress.copyWith(
      transactionsCreated: progress.transactionsCreated + created,
      skippedDuplicates: progress.skippedDuplicates + duplicates,
    );
    changed.add(ChangeScope.transactions);
    return true;
  }

  // ── transfers ──

  Future<bool> transfers(Set<ChangeScope> changed) async {
    final pending = <MigrationTransfer>[];
    for (final row in bundle.transfers) {
      if (linked('transfer', row.sourceId)) continue;
      pending.add(row);
      if (pending.length >= DataImportApplier.batchSize) break;
    }
    if (pending.isEmpty) return false;
    final accounts = await _accounts();

    var created = 0;
    for (final row in pending) {
      final from = accounts[target('account', row.fromAccountSourceId)];
      final to = accounts[target('account', row.toAccountSourceId)];
      if (from == null || to == null || from.id == to.id) {
        await link('transfer', row.sourceId, null);
        error(
          '${_describe(row.date, -row.fromAmountMinor)}: a transfer whose '
          'accounts were not both imported',
        );
        continue;
      }
      final leavesPlan = from.onBudget && !to.onBudget;
      try {
        final legs = await TransactionWriter.createTransfer(
          session,
          TransferInput(
            fromAccountId: from.id!,
            toAccountId: to.id!,
            date: row.date,
            fromAmountMinor: row.fromAmountMinor,
            toAmountMinor: from.currencyCode == to.currencyCode
                ? null
                : row.toAmountMinor,
            envelopeId: leavesPlan
                ? target('envelope', row.envelopeSourceId)
                : null,
            memo: _memo(row.memo),
            status: _status(row.clearing),
          ),
          transaction: tx,
        );
        await link('transfer', row.sourceId, legs.first.transaction.id);
        created++;
      } on ValidationException catch (failure) {
        await link('transfer', row.sourceId, null);
        error(
          '${_describe(row.date, -row.fromAmountMinor, from)}: ${failure.message}',
        );
      } on FxRateUnavailableException catch (failure) {
        await link('transfer', row.sourceId, null);
        error(
          '${_describe(row.date, -row.fromAmountMinor, from)}: ${failure.message}',
        );
      }
    }
    progress = progress.copyWith(
      transfersCreated: progress.transfersCreated + created,
    );
    changed.add(ChangeScope.transactions);
    return true;
  }

  // ── allocations ──

  Future<bool> allocations(Set<ChangeScope> changed) async {
    final pending = <MigrationAllocation>[];
    for (final row in bundle.allocations) {
      if (linked('allocation', _allocationId(row))) continue;
      pending.add(row);
      if (pending.length >= DataImportApplier.allocationBatch) break;
    }
    if (pending.isEmpty) return false;

    final rows = <MonthlyAllocation>[];
    final sources = <String, String>{};
    final now = DateTime.now().toUtc();
    for (final row in pending) {
      final envelopeId = target('envelope', row.envelopeSourceId);
      if (!planCurrencyMatches ||
          envelopeId == null ||
          !MonthKey.isValid(row.month) ||
          row.amountMinor == 0) {
        await link('allocation', _allocationId(row), null);
        continue;
      }
      final key = '$envelopeId|${row.month}';
      if (sources.containsKey(key)) {
        await link('allocation', _allocationId(row), null);
        continue;
      }
      sources[key] = _allocationId(row);
      rows.add(
        MonthlyAllocation(
          entityId: entity.id!,
          envelopeId: envelopeId,
          month: row.month,
          allocatedMinor: row.amountMinor,
          createdAt: now,
          updatedAt: now,
        ),
      );
    }
    // A month the person already assigned in OpenBudget keeps their figure.
    final inserted = rows.isEmpty
        ? const <MonthlyAllocation>[]
        : await MonthlyAllocation.db.insert(
            session,
            rows,
            transaction: tx,
            ignoreConflicts: true,
          );
    final insertedKeys = {
      for (final row in inserted) '${row.envelopeId}|${row.month}': row.id,
    };
    for (final entry in sources.entries) {
      await link('allocation', entry.value, insertedKeys[entry.key]);
    }
    progress = progress.copyWith(
      allocationsCreated: progress.allocationsCreated + inserted.length,
      skippedDuplicates:
          progress.skippedDuplicates + rows.length - inserted.length,
    );
    changed.add(ChangeScope.plan);
    return true;
  }

  // ── documents ──

  Future<bool> documents() async {
    if (bundle.contacts.isEmpty && bundle.invoices.isEmpty) return false;
    final handed = await DataImportDocuments.handOff(
      session,
      tx,
      entity: entity,
      bundle: bundle,
    );
    progress = progress.copyWith(
      contactsCreated: handed.contacts,
      invoicesCreated: handed.invoices,
      phase: 'finish',
    );
    if (handed.leftOut > 0) {
      error(
        '${handed.leftOut} supplier bills and credit notes were left out: '
        'invoicing takes sales invoices only.',
      );
    }
    return true;
  }

  // ── finish ──

  Future<bool> finish(Set<ChangeScope> changed) async {
    final now = DateTime.now().toUtc();
    var closed = 0;
    final accounts = await _accounts();
    for (final source in bundle.accounts.where((account) => account.closed)) {
      final account = accounts[target('account', source.sourceId)];
      if (account == null || account.closedAt != null) continue;
      if (account.balanceMinor != 0) continue;
      await Account.db.updateRow(
        session,
        account.copyWith(closedAt: now, updatedAt: now),
        transaction: tx,
      );
      closed++;
    }
    if (closed > 0) changed.add(ChangeScope.accounts);
    progress = progress.copyWith(phase: 'done');
    return false;
  }

  // ── helpers ──

  /// Import ids already on an account, from a run whose links were lost.
  Future<Map<String, UuidValue>> _existingExternalIds(
    UuidValue accountId,
    List<String> externalIds,
  ) async {
    if (externalIds.isEmpty) return const {};
    final rows = await model.Transaction.db.find(
      session,
      where: (t) =>
          t.accountId.equals(accountId) &
          t.externalId.inSet(externalIds.toSet()),
      transaction: tx,
    );
    return {
      for (final row in rows)
        if (row.externalId != null) row.externalId!: row.id!,
    };
  }

  Future<Map<UuidValue?, Account>> _accounts() async {
    final rows = await Account.db.find(
      session,
      where: (t) => t.entityId.equals(entity.id),
      transaction: tx,
    );
    return {for (final row in rows) row.id: row};
  }

  static String _allocationId(MigrationAllocation row) =>
      '${row.envelopeSourceId}@${row.month}';

  static TransactionStatus _status(MigrationClearing clearing) =>
      switch (clearing) {
        MigrationClearing.uncleared => TransactionStatus.uncleared,
        MigrationClearing.cleared => TransactionStatus.cleared,
        MigrationClearing.reconciled => TransactionStatus.reconciled,
      };

  static String _fold(String value) =>
      value.trim().toLowerCase().replaceAll(RegExp(r'\s+'), ' ');

  static String _name(String value, String fallback) {
    final trimmed = value.trim();
    if (trimmed.isEmpty) return fallback;
    return trimmed.length > 100 ? trimmed.substring(0, 100) : trimmed;
  }

  static String? _payee(String? value) {
    final trimmed = value?.trim();
    if (trimmed == null || trimmed.isEmpty) return null;
    return trimmed.length > 200 ? trimmed.substring(0, 200) : trimmed;
  }

  static String? _memo(String? value) {
    final trimmed = value?.trim();
    if (trimmed == null || trimmed.isEmpty) return null;
    return trimmed.length > 1000 ? trimmed.substring(0, 1000) : trimmed;
  }

  String _describe(DateTime date, int amountMinor, [Account? account]) {
    final day =
        '${date.year}-${date.month.toString().padLeft(2, '0')}-'
        '${date.day.toString().padLeft(2, '0')}';
    final where = account == null ? '' : ' in ${account.name}';
    final decimals =
        CurrencyCode.tryParse(
          account?.currencyCode ?? entity.baseCurrencyCode,
        )?.decimals ??
        2;
    return '$day, ${formatMinorUnits(amountMinor, decimals)}$where';
  }
}
