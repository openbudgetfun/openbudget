import 'dart:convert';

import 'package:archive/archive.dart';
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/data_import/ynab_client.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:serverpod/serverpod.dart';

/// Starts imports, takes their files, reads them, and keeps the history.
///
/// Files arrive in base64 parts small enough for one request each, are kept
/// only until the preview reads them, and the read bundle is kept only until
/// the import is applied or discarded. Applying is `DataImportApplier`'s job.
abstract final class DataImportService {
  static final _log = ObLogger('DataImportService');

  /// The most files one import takes.
  static const int maxFiles = 12;

  /// The largest part of a file, before base64, in one request.
  static const int maxPartBytes = 300 * 1024;

  /// The most bytes all of an import's files may hold together.
  static const int maxTotalBytes = 40 * 1024 * 1024;

  /// The blob name of the read bundle.
  static const bundleBlob = 'bundle';

  /// Starts an import of [source] into an owned entity.
  static Future<DataImport> start(
    Session session,
    UuidValue entityId,
    DataImportSource source,
  ) async {
    final userId = EntityAccess.userId(session);
    final entity = await EntityAccess.requireAccess(session, entityId);
    _requireWritable(entity);
    final now = DateTime.now().toUtc();
    return DataImport.db.insertRow(
      session,
      DataImport(
        entityId: entity.id!,
        userId: userId,
        source: source,
        status: DataImportStatus.collecting,
        fileNames: const [],
        createdAt: now,
        updatedAt: now,
      ),
    );
  }

  /// Adds one part of one file. Parts of a file are numbered from 0.
  static Future<DataImport> addFilePart(
    Session session,
    UuidValue importId,
    String fileName,
    int partIndex,
    String base64Part,
  ) async {
    final name = _requireFileName(fileName);
    if (partIndex < 0 || partIndex > 999) {
      throw ValidationException(message: 'A file has at most 1,000 parts');
    }
    final List<int> bytes;
    try {
      bytes = base64Decode(base64Part);
    } on FormatException {
      throw ValidationException(message: 'A file part is not base64');
    }
    if (bytes.length > maxPartBytes) {
      throw ValidationException(
        message: 'Send files in parts of at most $maxPartBytes bytes',
      );
    }

    return session.db.transaction((tx) async {
      final record = await _lockOwned(session, importId, tx);
      if (record.status != DataImportStatus.collecting) {
        throw ValidationException(
          message: 'This import has already read its files',
        );
      }
      final names = {...record.fileNames, name};
      if (names.length > maxFiles) {
        throw ValidationException(
          message: 'An import takes at most $maxFiles files',
        );
      }
      final existing = await DataImportBlob.db.find(
        session,
        where: (t) => t.dataImportId.equals(importId),
        transaction: tx,
      );
      var total = bytes.length;
      for (final blob in existing) {
        if (blob.name == name && blob.partIndex == partIndex) continue;
        total += blob.content.length * 3 ~/ 4;
      }
      if (total > maxTotalBytes) {
        throw ValidationException(
          message: 'An import takes at most 40 MB of files',
        );
      }
      await DataImportBlob.db.deleteWhere(
        session,
        where: (t) =>
            t.dataImportId.equals(importId) &
            t.name.equals(name) &
            t.partIndex.equals(partIndex),
        transaction: tx,
      );
      await DataImportBlob.db.insertRow(
        session,
        DataImportBlob(
          dataImportId: importId,
          name: name,
          partIndex: partIndex,
          content: base64Part,
        ),
        transaction: tx,
      );
      return DataImport.db.updateRow(
        session,
        record.copyWith(
          fileNames: names.toList(),
          updatedAt: DateTime.now().toUtc(),
        ),
        transaction: tx,
      );
    });
  }

  /// Reads the import's files and summarises them without writing to the
  /// budget. [dayFirst] reads dates like 01/02/2026 as 1 February when the
  /// files themselves cannot tell; null uses the budget's country.
  static Future<DataImport> preview(
    Session session,
    UuidValue importId, {
    bool? dayFirst,
  }) async {
    final record = await _owned(session, importId);
    if (record.source == DataImportSource.ynabApi) {
      throw ValidationException(
        message: 'Connect YNAB with a personal access token to preview it',
      );
    }
    if (record.status != DataImportStatus.collecting &&
        record.status != DataImportStatus.previewed) {
      throw ValidationException(message: 'This import has already started');
    }
    final entity = await EntityAccess.requireAccess(session, record.entityId);
    final blobs = await DataImportBlob.db.find(
      session,
      where: (t) =>
          t.dataImportId.equals(importId) & t.name.notEquals(bundleBlob),
      orderBy: (t) => t.partIndex,
    );
    if (blobs.isEmpty) {
      throw ValidationException(message: 'Add the exported files first');
    }
    final order = switch (dayFirst) {
      true => DateOrder.dayFirst,
      false => DateOrder.monthFirst,
      null =>
        _monthFirstCountries.contains(entity.countryCode.toUpperCase())
            ? DateOrder.monthFirst
            : DateOrder.dayFirst,
    };

    final MigrationBundle bundle;
    try {
      bundle = MigrationReader.read(
        MigrationSource.byName(record.source.name)!,
        _files(blobs),
        currencyCode: entity.baseCurrencyCode,
        dateOrder: order,
      );
    } on MigrationFormatException catch (error) {
      return _failRead(session, record, error.message);
    } on ValidationException catch (error) {
      return _failRead(session, record, error.message);
    }
    return _savePreview(
      session,
      record,
      entity,
      bundle,
      title: record.fileNames.isEmpty ? 'Import' : record.fileNames.first,
      keepFiles: true,
    );
  }

  /// Lists the YNAB plans a personal access token can read, or says why
  /// YNAB could not be read.
  static Future<YnabPlanList> ynabPlans(Session session, String token) async {
    EntityAccess.userId(session);
    try {
      return YnabPlanList(plans: await YnabClient.plans(token));
    } on ValidationException catch (error) {
      return YnabPlanList(plans: const [], error: error.message);
    } on MigrationFormatException catch (error) {
      return YnabPlanList(plans: const [], error: error.message);
    }
  }

  /// Reads one YNAB plan through the API and summarises it. The token is
  /// used for this request only.
  static Future<DataImport> previewYnab(
    Session session,
    UuidValue importId,
    String token,
    String planId,
  ) async {
    final record = await _owned(session, importId);
    if (record.source != DataImportSource.ynabApi) {
      throw ValidationException(message: 'This import reads files');
    }
    if (record.status != DataImportStatus.collecting &&
        record.status != DataImportStatus.previewed) {
      throw ValidationException(message: 'This import has already started');
    }
    final entity = await EntityAccess.requireAccess(session, record.entityId);
    final Map<String, Object?> response;
    final MigrationBundle bundle;
    try {
      response = await YnabClient.plan(token, planId);
      bundle = YnabPlanReader.read(response);
    } on MigrationFormatException catch (error) {
      return _failRead(session, record, error.message);
    } on ValidationException catch (error) {
      return _failRead(session, record, error.message);
    }
    final data = response['data'];
    final plan = data is Map ? (data['plan'] ?? data['budget']) : null;
    final title = plan is Map ? (plan['name'] as String? ?? 'YNAB') : 'YNAB';
    _log.info(
      'Read YNAB plan for import=$importId: '
      '${bundle.transactions.length} transactions',
    );
    return _savePreview(
      session,
      record,
      entity,
      bundle,
      title: title,
      keepFiles: false,
    );
  }

  /// Keeps why the files or plan could not be read on the import, where
  /// the app can show it, and leaves the import as it was otherwise.
  static Future<DataImport> _failRead(
    Session session,
    DataImport record,
    String message,
  ) {
    _log.info('Import ${record.id} could not be read: $message');
    return DataImport.db.updateRow(
      session,
      record.copyWith(error: message, updatedAt: DateTime.now().toUtc()),
    );
  }

  /// Throws an import away before it is applied, deleting its files.
  static Future<DataImport> discard(Session session, UuidValue importId) =>
      session.db.transaction((tx) async {
        final record = await _lockOwned(session, importId, tx);
        if (record.status == DataImportStatus.applying ||
            record.status == DataImportStatus.applied) {
          throw ValidationException(
            message:
                'This import has started writing. Delete what it made '
                'instead.',
          );
        }
        await DataImportBlob.db.deleteWhere(
          session,
          where: (t) => t.dataImportId.equals(importId),
          transaction: tx,
        );
        return DataImport.db.updateRow(
          session,
          record.copyWith(
            status: DataImportStatus.discarded,
            updatedAt: DateTime.now().toUtc(),
          ),
          transaction: tx,
        );
      });

  /// One owned import.
  static Future<DataImport> get(Session session, UuidValue importId) =>
      _owned(session, importId);

  /// An entity's imports, newest first.
  static Future<List<DataImport>> list(
    Session session,
    UuidValue entityId,
  ) async {
    await EntityAccess.requireAccess(session, entityId);
    return DataImport.db.find(
      session,
      where: (t) => t.entityId.equals(entityId),
      orderByList: (t) => [t.createdAt.desc(), t.id.desc()],
      limit: 50,
    );
  }

  /// Reads the stored bundle of an import.
  static Future<MigrationBundle> loadBundle(
    Session session,
    UuidValue importId, {
    Transaction? transaction,
  }) async {
    final parts = await DataImportBlob.db.find(
      session,
      where: (t) => t.dataImportId.equals(importId) & t.name.equals(bundleBlob),
      orderBy: (t) => t.partIndex,
      transaction: transaction,
    );
    if (parts.isEmpty) {
      throw ValidationException(message: 'Preview this import again');
    }
    final json = parts.map((part) => part.content).join();
    return MigrationBundle.fromJson(
      (jsonDecode(json) as Map).cast<String, Object?>(),
    );
  }

  /// Loads an owned import, locking its row for the rest of [transaction].
  static Future<DataImport> lockOwned(
    Session session,
    UuidValue importId,
    Transaction transaction,
  ) => _lockOwned(session, importId, transaction);

  static Future<DataImport> _savePreview(
    Session session,
    DataImport record,
    Entity entity,
    MigrationBundle bundle, {
    required String title,
    required bool keepFiles,
  }) async {
    final links = await DataImportLink.db.find(
      session,
      where: (t) =>
          t.entityId.equals(entity.id) & t.scope.equals(bundle.linkScope),
    );
    final summary = summarise(bundle, entity, links, title: title);
    final json = jsonEncode(bundle.toJson());
    const chunk = 1 << 20;

    return session.db.transaction((tx) async {
      final locked = await _lockOwned(session, record.id!, tx);
      if (locked.status != DataImportStatus.collecting &&
          locked.status != DataImportStatus.previewed) {
        throw ValidationException(message: 'This import has already started');
      }
      await DataImportBlob.db.deleteWhere(
        session,
        where: (t) => keepFiles
            ? t.dataImportId.equals(record.id) & t.name.equals(bundleBlob)
            : t.dataImportId.equals(record.id),
        transaction: tx,
      );
      await DataImportBlob.db.insert(session, [
        for (
          var start = 0, index = 0;
          start < json.length;
          start += chunk, index++
        )
          DataImportBlob(
            dataImportId: record.id!,
            name: bundleBlob,
            partIndex: index,
            content: json.substring(
              start,
              start + chunk > json.length ? json.length : start + chunk,
            ),
          ),
      ], transaction: tx);
      return DataImport.db.updateRow(
        session,
        locked.copyWith(
          status: DataImportStatus.previewed,
          summary: summary,
          // Clearing the last failure; null is not this field's default.
          // ignore: avoid_redundant_argument_values
          error: null,
          updatedAt: DateTime.now().toUtc(),
        ),
        transaction: tx,
      );
    });
  }

  /// Summarises [bundle] for the preview, counting what [links] show an
  /// earlier run already brought over.
  static DataImportSummary summarise(
    MigrationBundle bundle,
    Entity entity,
    List<DataImportLink> links, {
    required String title,
  }) {
    final linked = <String, Set<String>>{};
    for (final link in links) {
      linked.putIfAbsent(link.kind, () => {}).add(link.sourceId);
    }
    bool seen(String kind, String id) => linked[kind]?.contains(id) ?? false;

    final counts = <String, int>{};
    for (final row in bundle.transactions) {
      counts[row.accountSourceId] = (counts[row.accountSourceId] ?? 0) + 1;
    }
    for (final row in bundle.transfers) {
      counts[row.fromAccountSourceId] =
          (counts[row.fromAccountSourceId] ?? 0) + 1;
      counts[row.toAccountSourceId] = (counts[row.toAccountSourceId] ?? 0) + 1;
    }
    final already =
        bundle.transactions
            .where((row) => seen('transaction', row.sourceId))
            .length +
        bundle.transfers.where((row) => seen('transfer', row.sourceId)).length;
    final span = bundle.span;
    return DataImportSummary(
      title: title,
      planCurrencyCode: bundle.allocations.isEmpty && bundle.goals.isEmpty
          ? null
          : bundle.currencyCode ?? entity.baseCurrencyCode,
      accounts: [
        for (final account in bundle.accounts)
          DataImportAccountView(
            name: account.name,
            kind: account.kind,
            currencyCode: account.currencyCode ?? entity.baseCurrencyCode,
            onBudget: account.onBudget,
            closed: account.closed,
            transactionCount: counts[account.sourceId] ?? 0,
            sourceBalanceMinor: account.balanceMinor,
            alreadyImported: seen('account', account.sourceId),
          ),
      ],
      categoryCount: bundle.groups.length,
      envelopeCount: bundle.envelopes.length,
      transactionCount: bundle.transactions.length,
      transferCount: bundle.transfers.length,
      allocationCount: bundle.allocations.length,
      goalCount: bundle.goals.length,
      contactCount: bundle.contacts.length,
      invoiceCount: bundle.invoices.length,
      firstDate: span?.$1,
      lastDate: span?.$2,
      alreadyImportedCount: already,
      notes: [
        for (final note in bundle.notes)
          DataImportNote(
            code: note.code,
            message: note.message,
            count: note.count,
          ),
        if (bundle.currencyCode != null &&
            bundle.currencyCode != entity.baseCurrencyCode &&
            (bundle.allocations.isNotEmpty || bundle.goals.isNotEmpty))
          DataImportNote(
            code: 'planCurrency',
            message:
                'This plan is in ${bundle.currencyCode} and this budget is in '
                '${entity.baseCurrencyCode}, so assigned money and targets '
                'stay behind. Import into a ${bundle.currencyCode} budget to '
                'keep them.',
            count: bundle.allocations.length + bundle.goals.length,
          ),
      ],
    );
  }

  static List<MigrationFile> _files(List<DataImportBlob> blobs) {
    final byName = <String, List<DataImportBlob>>{};
    for (final blob in blobs) {
      byName.putIfAbsent(blob.name, () => []).add(blob);
    }
    final files = <MigrationFile>[];
    for (final entry in byName.entries) {
      final parts = entry.value
        ..sort((a, b) => a.partIndex.compareTo(b.partIndex));
      for (var i = 0; i < parts.length; i++) {
        if (parts[i].partIndex != i) {
          throw ValidationException(
            message: '${entry.key} is missing a part. Add it again.',
          );
        }
      }
      final bytes = <int>[
        for (final part in parts) ...base64Decode(part.content),
      ];
      final name = entry.key;
      if (name.toLowerCase().endsWith('.zip')) {
        files.addAll(_unzip(name, bytes));
      } else {
        files.add(MigrationFile(name, _text(bytes)));
      }
    }
    return files;
  }

  static List<MigrationFile> _unzip(String name, List<int> bytes) {
    final Archive archive;
    try {
      archive = ZipDecoder().decodeBytes(bytes);
    } on Object {
      throw ValidationException(message: '$name isn’t a zip file');
    }
    final files = <MigrationFile>[];
    var total = 0;
    for (final entry in archive) {
      if (!entry.isFile) continue;
      final lower = entry.name.toLowerCase();
      if (lower.contains('__macosx') ||
          !(lower.endsWith('.csv') ||
              lower.endsWith('.tsv') ||
              lower.endsWith('.txt'))) {
        continue;
      }
      total += entry.size;
      if (total > maxTotalBytes) {
        throw ValidationException(
          message: 'The files in $name are larger than 40 MB together',
        );
      }
      files.add(MigrationFile(entry.name, _text(entry.content)));
    }
    if (files.isEmpty) {
      throw ValidationException(message: '$name has no CSV files in it');
    }
    return files;
  }

  static String _text(List<int> bytes) {
    try {
      return utf8.decode(bytes);
    } on FormatException {
      // Older Windows exports are Windows-1252; Latin-1 keeps every byte.
      return latin1.decode(bytes);
    }
  }

  static String _requireFileName(String raw) {
    final name = raw.trim().split(RegExp(r'[/\\]')).last;
    if (name.isEmpty || name.length > 200 || name == bundleBlob) {
      throw ValidationException(message: 'Give each file a name');
    }
    return name;
  }

  static void _requireWritable(Entity entity) {
    if (entity.archivedAt != null) {
      throw ValidationException(message: 'An archived budget takes no imports');
    }
  }

  static Future<DataImport> _owned(Session session, UuidValue importId) async {
    final record = await DataImport.db.findById(session, importId);
    if (record == null) throw NotFoundException(message: 'Import not found');
    await EntityAccess.requireAccess(session, record.entityId);
    return record;
  }

  static Future<DataImport> _lockOwned(
    Session session,
    UuidValue importId,
    Transaction tx,
  ) async {
    final found = await DataImport.db.findById(
      session,
      importId,
      transaction: tx,
    );
    if (found == null) throw NotFoundException(message: 'Import not found');
    await EntityAccess.requireAccess(session, found.entityId, transaction: tx);
    final record = await DataImport.db.findById(
      session,
      importId,
      transaction: tx,
      lockMode: LockMode.forUpdate,
    );
    if (record == null) throw NotFoundException(message: 'Import not found');
    return record;
  }

  /// Countries whose people write the month first.
  static const _monthFirstCountries = {'US', 'PH', 'FM', 'MH', 'PW', 'BZ'};
}
