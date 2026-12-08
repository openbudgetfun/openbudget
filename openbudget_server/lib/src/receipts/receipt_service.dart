import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:meta/meta.dart';
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/entities/entity_realtime_notifier.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/ledger/ledger_service.dart';
import 'package:openbudget_server/src/receipts/receipt_extractor.dart';
import 'package:openbudget_server/src/receipts/receipt_image.dart';
import 'package:openbudget_server/src/receipts/receipt_media.dart';
import 'package:serverpod/serverpod.dart';

abstract final class ReceiptService {
  static const int maxBytes = maxReceiptBytes;
  static const _storage = 'private';
  static const _uploadLifetime = Duration(minutes: 5);
  static const _reviewLifetime = Duration(hours: 2);
  static const _maxPending = 8;
  static const _maxPerJournal = 25;
  static const _inboxPageSize = 50;
  static const _maxTextLength = 16000;
  static int _activeExtractions = 0;

  /// Fires after the durable object is written but before the row records it.
  ///
  /// Tests use it to simulate a rollback or a process stop at the one point
  /// where the storage write is not covered by the database transaction.
  @visibleForTesting
  static void Function()? debugAfterDurableWrite;

  /// Fires after the row commits but before the superseded upload is removed.
  ///
  /// Throwing simulates the process stopping at the one point the database can
  /// no longer undo; the next save retries the cleanup.
  @visibleForTesting
  static void Function()? debugAfterCommit;

  /// Fires just before the superseded upload is deleted.
  ///
  /// Throwing simulates a storage failure after the row is already committed;
  /// the next save retries the cleanup.
  @visibleForTesting
  static void Function()? debugBeforeSourceDelete;

  static Future<ReceiptUpload> beginUpload(
    Session session,
    UuidValue entityId,
    String fileName,
    String mimeType,
    int sizeBytes,
  ) => _beginUpload(session, entityId, fileName, mimeType, sizeBytes);

  static Future<ReceiptUpload> beginInboxUpload(
    Session session,
    UuidValue entityId,
    String fileName,
    String mimeType,
    int sizeBytes,
  ) => _beginUpload(
    session,
    entityId,
    fileName,
    mimeType,
    sizeBytes,
    inboxUpload: true,
  );

  static Future<ReceiptUpload> _beginUpload(
    Session session,
    UuidValue entityId,
    String fileName,
    String mimeType,
    int sizeBytes, {
    bool inboxUpload = false,
  }) => session.db.transaction((transaction) async {
    if (inboxUpload) {
      await _inboxEntity(session, entityId, transaction);
    } else {
      await _entity(session, entityId, transaction);
    }

    final name = fileName.trim();
    if (name.isEmpty ||
        name.length > 150 ||
        RegExp(r'[/\\\x00-\x1f\x7f]').hasMatch(name)) {
      throw ValidationException(
        message: 'Use a file name with 1 to 150 characters.',
      );
    }
    if (!receiptMediaTypes.contains(mimeType)) {
      throw ValidationException(message: 'Choose a JPEG, PNG or PDF.');
    }
    if (sizeBytes < 1 || sizeBytes > maxBytes) {
      throw ValidationException(message: 'Choose a receipt up to 12 MB.');
    }

    final now = DateTime.now().toUtc();
    final expired = await ReceiptAttachment.db.find(
      session,
      where: (t) => t.entityId.equals(entityId) & (t.expiresAt < now),
      transaction: transaction,
    );
    for (final upload in expired) {
      await _deleteTemporary(session, upload, transaction);
    }
    final pending = await ReceiptAttachment.db.count(
      session,
      where: (t) => t.entityId.equals(entityId) & (t.expiresAt > now),
      transaction: transaction,
    );
    if (pending >= _maxPending) {
      throw ValidationException(
        message: 'Finish or discard a pending receipt before choosing another.',
      );
    }

    final receipt = await ReceiptAttachment.db.insertRow(
      session,
      ReceiptAttachment(
        entityId: entityId,
        fileName: name,
        mimeType: mimeType,
        sizeBytes: sizeBytes,
        expiresAt: now.add(_reviewLifetime),
        inboxUpload: inboxUpload,
      ),
      transaction: transaction,
    );
    final description = await session.storage.createUploadDescription(
      storageId: _storage,
      path: _path(receipt),
      options: UploadOptions(
        expirationDuration: _uploadLifetime,
        maxFileSize: sizeBytes,
        contentLength: sizeBytes,
        preventOverwrite: true,
        metadata: const FileMetadata(cacheControl: 'private, no-store'),
      ),
    );
    return ReceiptUpload(
      receiptId: receipt.id!,
      uploadDescription: description,
    );
  });

  static Future<InboxReceipt> keepInInbox(
    Session session,
    UuidValue entityId,
    UuidValue receiptId, {
    String? title,
    int? pageCount,
  }) async {
    final name = documentTitle(title);
    if (pageCount != null && (pageCount < 1 || pageCount > maxScanPages)) {
      throw ValidationException(
        message: 'A scan can have 1 to $maxScanPages pages.',
      );
    }
    final kept = await session.db.transaction((transaction) async {
      await _inboxEntity(session, entityId, transaction);
      final receipt = await _receipt(
        session,
        entityId,
        receiptId,
        transaction: transaction,
        inboxUpload: true,
      );

      if (receipt.inboxKeptAt != null) return receipt;

      _requirePending(receipt);
      if (pageCount != null && receipt.mimeType != 'application/pdf') {
        throw ValidationException(message: 'Only a PDF scan has pages.');
      }
      final bytes = await _validatedBytes(session, receipt);
      return _storeDurable(
        session,
        receipt.copyWith(title: name, pageCount: pageCount),
        bytes,
        inboxKeptAt: DateTime.now().toUtc(),
        transaction: transaction,
      );
    });

    await _discardSupersededSource(session, kept);
    return _inboxSummary(kept, await _linkCounts(session, [kept.id!]));
  }

  /// The most pages one scan may keep. The Kit reader reads at most 20 pages,
  /// and a 12 MB file holds about 40 phone-camera pages.
  static const maxScanPages = 40;

  /// A trimmed document title, or null to show the file name.
  ///
  /// Throws a [ValidationException] for a title that is too long or holds
  /// control characters.
  static String? documentTitle(String? title) {
    final name = title?.trim();
    if (name == null || name.isEmpty) return null;
    if (name.length > 150 || RegExp(r'[\x00-\x1f\x7f]').hasMatch(name)) {
      throw ValidationException(
        message: 'Use a title with 1 to 150 characters.',
      );
    }
    return name;
  }

  /// Renames a kept document. An empty title shows its file name again.
  static Future<InboxReceipt> renameDocument(
    Session session,
    UuidValue entityId,
    UuidValue documentId,
    String title,
  ) async {
    final name = documentTitle(title);
    final renamed = await session.db.transaction((transaction) async {
      await _inboxEntity(session, entityId, transaction);
      final document = await _keptInboxReceipt(
        session,
        entityId,
        documentId,
        transaction: transaction,
      );
      return ReceiptAttachment.db.updateRow(
        session,
        document.copyWith(title: name),
        transaction: transaction,
      );
    });
    return _inboxSummary(renamed, await _linkCounts(session, [renamed.id!]));
  }

  /// Forgets a kept document: its row, its links and its stored bytes.
  static Future<void> deleteDocument(
    Session session,
    UuidValue entityId,
    UuidValue documentId,
  ) async {
    final document = await session.db.transaction((transaction) async {
      await _inboxEntity(session, entityId, transaction);
      final document = await _keptInboxReceipt(
        session,
        entityId,
        documentId,
        transaction: transaction,
      );
      await ReceiptAttachment.db.deleteRow(
        session,
        document,
        transaction: transaction,
      );
      return document;
    });
    // Outside the transaction: a failed delete leaves an unreferenced object
    // rather than a row that points at nothing.
    for (final path in {_storedPath(document), _path(document)}) {
      try {
        await session.storage.deleteFile(storageId: _storage, path: path);
      } on Object catch (error, stackTrace) {
        session.log(
          'Could not remove a deleted document.',
          level: LogLevel.warning,
          exception: error,
          stackTrace: stackTrace,
        );
      }
    }
  }

  /// The kept bytes of a document, checked against their framing.
  static Future<(ReceiptAttachment, Uint8List)> keptDocumentBytes(
    Session session,
    UuidValue entityId,
    UuidValue documentId,
  ) async {
    await _inboxEntity(session, entityId);
    final document = await _keptInboxReceipt(session, entityId, documentId);
    return (document, await _validatedBytes(session, document));
  }

  /// A kept document of [entityId], or a [NotFoundException].
  static Future<ReceiptAttachment> keptDocument(
    Session session,
    UuidValue entityId,
    UuidValue documentId, {
    Transaction? transaction,
  }) => _keptInboxReceipt(
    session,
    entityId,
    documentId,
    transaction: transaction,
  );

  /// [documents] as the client sees them, each with how many things it is
  /// attached to.
  static Future<List<InboxReceipt>> summaries(
    Session session,
    List<ReceiptAttachment> documents,
  ) async {
    final counts = await _linkCounts(
      session,
      [for (final document in documents) document.id!],
    );
    return [
      for (final document in documents) _inboxSummary(document, counts),
    ];
  }

  static Future<Map<UuidValue, int>> _linkCounts(
    Session session,
    List<UuidValue> ids,
  ) async {
    if (ids.isEmpty) return const {};
    final links = await DocumentLink.db.find(
      session,
      where: (t) => t.documentId.inSet(ids.toSet()),
    );
    final counts = <UuidValue, int>{};
    for (final link in links) {
      counts.update(link.documentId, (count) => count + 1, ifAbsent: () => 1);
    }
    return counts;
  }

  static Future<List<InboxReceipt>> listInbox(
    Session session,
    UuidValue entityId,
    UuidValue? beforeReceiptId,
  ) async {
    await _inboxEntity(session, entityId, null, EntityPermission.read);
    final before = beforeReceiptId == null
        ? null
        : await _keptInboxReceipt(session, entityId, beforeReceiptId);
    final receipts = await ReceiptAttachment.db.find(
      session,
      where: (t) {
        final kept =
            t.entityId.equals(entityId) &
            t.inboxUpload.equals(true) &
            t.inboxKeptAt.notEquals(null);
        if (before == null) return kept;

        return kept &
            ((t.inboxKeptAt < before.inboxKeptAt) |
                (t.inboxKeptAt.equals(before.inboxKeptAt) &
                    (t.id < before.id)));
      },
      orderByList: (t) => [t.inboxKeptAt.desc(), t.id.desc()],
      limit: _inboxPageSize,
    );

    return summaries(session, receipts);
  }

  static Future<String> getInboxDownload(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
  ) async {
    await _inboxEntity(session, entityId, null, EntityPermission.read);
    final receipt = await _keptInboxReceipt(session, entityId, receiptId);

    try {
      return await _temporaryDownload(session, receipt);
    } on CloudStorageFileNotFoundException {
      throw NotFoundException(message: 'Receipt not found.');
    }
  }

  static Future<void> discardInboxUpload(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
  ) => session.db.transaction((transaction) async {
    await _inboxEntity(session, entityId, transaction);
    final receipt = await _receipt(
      session,
      entityId,
      receiptId,
      transaction: transaction,
      inboxUpload: true,
    );
    await _discardTemporary(session, receipt, transaction);
  });

  static Future<ReceiptSuggestions> extract(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
  ) async {
    final entity = await _entity(session, entityId);
    final receipt = await _receipt(session, entityId, receiptId);
    _requirePending(receipt);
    if (_activeExtractions >= 2) {
      return ReceiptSuggestions(
        details: ReceiptReview(),
        message:
            'Receipt reading is busy. Try again or enter the details yourself.',
      );
    }

    _activeExtractions++;
    try {
      final bytes = await _validatedBytes(session, receipt);
      final extracted = await extractReceipt(
        bytes,
        mimeType: receipt.mimeType,
        baseCurrencyCode: entity.baseCurrencyCode,
      );
      return ReceiptSuggestions(
        details: ReceiptReview(
          supplier: _clip(extracted.supplier, 200),
          currencyCode: extracted.currencyCode,
          netMinor: extracted.netMinor,
          taxMinor: extracted.taxMinor,
          totalMinor: extracted.totalMinor,
          lines: extracted.lines
              .take(50)
              .map((line) => _clip(line, 240)!)
              .toList(),
        ),
        date: extracted.date,
        rawText: _clip(extracted.rawText, _maxTextLength),
      );
    } on ReceiptExtractionException {
      return ReceiptSuggestions(
        details: ReceiptReview(),
        message: 'We could not read this receipt. You can enter the details yourself.',
      );
    } finally {
      _activeExtractions--;
    }
  }

  static Future<Journal> saveDraft(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
    DateTime date,
    List<JournalLineInput> lines,
    ReceiptReview review,
  ) async {
    final result = await session.db.transaction((transaction) async {
      await _entity(session, entityId, transaction);
      final receipt = await _receipt(
        session,
        entityId,
        receiptId,
        transaction: transaction,
      );
      if (receipt.journalId case final existingId?) {
        final journal = await _journal(
          session,
          entityId,
          existingId,
          transaction,
        );
        if (receipt.review == null) {
          throw ValidationException(
            message: 'This receipt is already attached to a journal.',
          );
        }
        return (journal: journal, created: false, receipt: receipt);
      }
      _requirePending(receipt);
      _requireReview(review, lines);
      final bytes = await _validatedBytes(session, receipt);
      final journal = await LedgerService.saveDraftJournal(
        session,
        entityId,
        date,
        lines,
        narration: review.supplier,
        transaction: transaction,
      );
      final linked = await _link(
        session,
        receipt,
        journal.id!,
        bytes,
        review,
        transaction,
      );
      return (journal: journal, created: true, receipt: linked);
    });
    await _discardSupersededSource(session, result.receipt);
    if (result.created) {
      await EntityRealtimeNotifier.notify(
        session,
        entityId,
        ChangeScope.ledger,
      );
    }
    return result.journal;
  }

  static Future<ReceiptSummary> attach(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
    UuidValue journalId,
  ) async {
    final receipt = await session.db.transaction((transaction) async {
      await _entity(session, entityId, transaction);
      final receipt = await _receipt(
        session,
        entityId,
        receiptId,
        transaction: transaction,
      );
      await _journal(session, entityId, journalId, transaction);
      if (receipt.journalId == journalId) return receipt;
      _requirePending(receipt);
      final count = await ReceiptAttachment.db.count(
        session,
        where: (t) => t.journalId.equals(journalId),
        transaction: transaction,
      );
      if (count >= _maxPerJournal) {
        throw ValidationException(
          message: 'This journal has reached its receipt limit.',
        );
      }
      final bytes = await _validatedBytes(session, receipt);
      return _link(session, receipt, journalId, bytes, null, transaction);
    });
    await _discardSupersededSource(session, receipt);
    return _summary(receipt);
  }

  static Future<void> discard(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
  ) => session.db.transaction((transaction) async {
    await _entity(session, entityId, transaction);
    final receipt = await _receipt(
      session,
      entityId,
      receiptId,
      transaction: transaction,
    );
    await _discardTemporary(session, receipt, transaction);
  });

  static Future<void> _discardTemporary(
    Session session,
    ReceiptAttachment receipt,
    Transaction transaction,
  ) async {
    if (receipt.expiresAt == null) return;

    // A capability used just before expiry can still be writing. Retain a
    // tombstone for the cleanup on the next upload; a cancelled file is never
    // linkable again.
    await _deleteTemporaryObjects(session, receipt);
    await ReceiptAttachment.db.updateRow(
      session,
      receipt.copyWith(expiresAt: DateTime.now().toUtc()),
      transaction: transaction,
    );
  }

  static Future<List<ReceiptSummary>> listForJournal(
    Session session,
    UuidValue entityId,
    UuidValue journalId,
  ) async {
    await _entity(session, entityId, null, EntityPermission.read);
    await _journal(session, entityId, journalId);
    final receipts = await ReceiptAttachment.db.find(
      session,
      where: (t) => t.entityId.equals(entityId) & t.journalId.equals(journalId),
      orderBy: (t) => t.createdAt,
      limit: _maxPerJournal,
    );
    return receipts.map(_summary).toList();
  }

  static Future<String> getDownload(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
  ) async {
    await _entity(session, entityId, null, EntityPermission.read);
    final receipt = await _receipt(session, entityId, receiptId);
    if (receipt.journalId == null) {
      throw NotFoundException(message: 'Receipt not found.');
    }

    return _temporaryDownload(session, receipt);
  }

  static Future<String> _temporaryDownload(
    Session session,
    ReceiptAttachment receipt,
  ) async {
    // The kept bytes were checked against their declared framing, so the
    // viewer receives the media type it can display. Images open inline;
    // a PDF keeps its file name as a download for the system document viewer.
    final url = await session.storage.temporaryDownloadUrl(
      storageId: _storage,
      path: _storedPath(receipt),
      options: TemporaryDownloadUrlOptions(
        expirationDuration: const Duration(minutes: 2),
        contentType: receipt.mimeType,
        downloadFileName: receipt.mimeType == 'application/pdf'
            ? receipt.fileName
            : null,
      ),
    );
    return url.toString();
  }

  static Future<Entity> _entity(
    Session session,
    UuidValue id, [
    Transaction? transaction,
    EntityPermission permission = EntityPermission.books,
  ]) async {
    final entity = await EntityAccess.requireAccess(
      session,
      id,
      permission: permission,
      transaction: transaction,
      lock: transaction != null,
    );
    if (entity.accountingMode != AccountingMode.ledger) {
      throw ValidationException(message: 'This entity does not have books.');
    }
    if (transaction != null && entity.archivedAt != null) {
      throw ValidationException(message: 'This entity is archived.');
    }
    return entity;
  }

  static Future<void> _inboxEntity(
    Session session,
    UuidValue id, [
    Transaction? transaction,
    EntityPermission permission = EntityPermission.write,
  ]) async {
    // Every budget keeps documents: a personal one and a business one alike.
    final entity = await EntityAccess.requireAccess(
      session,
      id,
      permission: permission,
      transaction: transaction,
      lock: transaction != null,
    );

    if (transaction != null && entity.archivedAt != null) {
      throw ValidationException(message: 'This entity is archived.');
    }
  }

  static Future<ReceiptAttachment> _keptInboxReceipt(
    Session session,
    UuidValue entityId,
    UuidValue receiptId, {
    Transaction? transaction,
  }) async {
    final receipt = await _receipt(
      session,
      entityId,
      receiptId,
      transaction: transaction,
      inboxUpload: true,
    );

    if (receipt.inboxKeptAt == null) {
      throw NotFoundException(message: 'Receipt not found.');
    }

    return receipt;
  }

  static Future<ReceiptAttachment> _receipt(
    Session session,
    UuidValue entityId,
    UuidValue receiptId, {
    Transaction? transaction,
    bool inboxUpload = false,
  }) async {
    final receipt = await ReceiptAttachment.db.findById(
      session,
      receiptId,
      transaction: transaction,
    );
    if (receipt == null ||
        receipt.entityId != entityId ||
        receipt.inboxUpload != inboxUpload) {
      throw NotFoundException(message: 'Receipt not found.');
    }
    return receipt;
  }

  static Future<Journal> _journal(
    Session session,
    UuidValue entityId,
    UuidValue journalId, [
    Transaction? transaction,
  ]) async {
    final journal = await Journal.db.findById(
      session,
      journalId,
      transaction: transaction,
    );
    if (journal == null || journal.entityId != entityId) {
      throw NotFoundException(message: 'Journal not found.');
    }
    return journal;
  }

  static void _requirePending(ReceiptAttachment receipt) {
    if (receipt.expiresAt?.isAfter(DateTime.now().toUtc()) != true) {
      throw ValidationException(
        message: 'This receipt was already saved or expired.',
      );
    }
  }

  static void _requireReview(
    ReceiptReview review,
    List<JournalLineInput> lines,
  ) {
    final total = review.totalMinor;
    final currency = review.currencyCode;
    if (total == null ||
        total <= 0 ||
        currency == null ||
        lines.length != 2 ||
        lines.any((line) => line.currencyCode != currency) ||
        lines.fold<int>(0, (sum, line) => sum + line.debitMinor) != total ||
        lines.fold<int>(0, (sum, line) => sum + line.creditMinor) != total) {
      throw ValidationException(
        message: 'Confirm the paid total, currency, account and category.',
      );
    }
    if ((review.supplier?.length ?? 0) > 200 ||
        (review.lines?.length ?? 0) > 50 ||
        (review.lines?.any((line) => line.length > 240) ?? false) ||
        (review.netMinor ?? 0) < 0 ||
        (review.taxMinor ?? 0) < 0 ||
        (review.netMinor ?? 0) > total ||
        (review.taxMinor ?? 0) > total) {
      throw ValidationException(
        message: 'Check the receipt details and amounts.',
      );
    }
    if (review.netMinor case final net?) {
      if (review.taxMinor case final tax? when net != total - tax) {
        throw ValidationException(
          message: 'The net amount and tax must add up to the total.',
        );
      }
    }
  }

  static Future<Uint8List> _validatedBytes(
    Session session,
    ReceiptAttachment receipt,
  ) async {
    final path = _storedPath(receipt);
    await session.storage.verifyUpload(storageId: _storage, path: path);
    final ByteData file;
    try {
      file = await session.storage.retrieveFile(
        storageId: _storage,
        path: path,
      );
    } on CloudStorageFileNotFoundException {
      throw ValidationException(
        message: 'Upload the receipt before continuing.',
      );
    }
    final bytes = Uint8List.sublistView(file);
    if (bytes.length != receipt.sizeBytes ||
        !isReceiptMedia(bytes, receipt.mimeType)) {
      throw ValidationException(
        message: 'This file is not a supported JPEG, PNG or PDF.',
      );
    }
    return bytes;
  }

  /// Stores the bytes that will live beside a book entry or in the inbox.
  ///
  /// A new phone photo is written to its own compact object; the uploaded
  /// original is never overwritten. The row starts pointing at the compact
  /// object, and only after that row commits is the original removed. A
  /// rollback or a stop before the commit therefore leaves the staged upload
  /// exactly as it arrived and fully retriable. A null optimisation keeps the
  /// uploaded bytes in place, which is the path for prior originals, small
  /// scans and PDFs.
  static Future<ReceiptAttachment> _storeDurable(
    Session session,
    ReceiptAttachment receipt,
    Uint8List bytes, {
    ReceiptReview? review,
    UuidValue? journalId,
    DateTime? inboxKeptAt,
    Transaction? transaction,
  }) async {
    final OptimizedReceiptImage? optimized;
    try {
      optimized = await optimizeReceiptImage(bytes, receipt.mimeType);
    } on ReceiptImageException catch (error) {
      throw ValidationException(message: error.message);
    }

    String? storagePath;
    if (optimized != null) {
      storagePath = _compactPath(receipt, optimized.format);
      await session.storage.storeFile(
        storageId: _storage,
        path: storagePath,
        byteData: ByteData.sublistView(optimized.bytes),
        options: StoreFileOptions(
          metadata: FileMetadata(
            contentType: optimized.format.mimeType,
            cacheControl: 'private, no-store',
          ),
        ),
      );
      debugAfterDurableWrite?.call();
    }

    final stored = optimized?.bytes ?? bytes;
    final updated = receipt.copyWith(
      journalId: journalId,
      fileName: optimized == null
          ? receipt.fileName
          : _withExtension(receipt.fileName, optimized.format.extension),
      mimeType: optimized?.format.mimeType ?? receipt.mimeType,
      sizeBytes: stored.length,
      storagePath: storagePath,
      expiresAt: null,
      digest: sha256.convert(stored).toString(),
      optimized: optimized != null,
      originalSizeBytes: optimized == null ? null : bytes.length,
      review: review,
      inboxKeptAt: inboxKeptAt,
    );

    return ReceiptAttachment.db.updateRow(
      session,
      updated,
      transaction: transaction,
    );
  }

  static Future<ReceiptAttachment> _link(
    Session session,
    ReceiptAttachment receipt,
    UuidValue journalId,
    Uint8List bytes,
    ReceiptReview? review,
    Transaction transaction,
  ) => _storeDurable(
    session,
    receipt,
    bytes,
    review: review,
    journalId: journalId,
    transaction: transaction,
  );

  /// Removes the staged upload after the row that points at its compact
  /// replacement has committed.
  ///
  /// The delete is deliberately outside the transaction: a rollback before
  /// this point keeps the original for a retry. A stop between commit and
  /// delete leaves an unreferenced object, and a repeated save runs this
  /// cleanup again.
  static Future<void> _discardSupersededSource(
    Session session,
    ReceiptAttachment receipt,
  ) async {
    final storagePath = receipt.storagePath;
    if (storagePath == null || storagePath == _path(receipt)) return;

    debugAfterCommit?.call();

    try {
      debugBeforeSourceDelete?.call();
      await session.storage.deleteFile(
        storageId: _storage,
        path: _path(receipt),
      );
    } on Object catch (error, stackTrace) {
      session.log(
        'Could not remove the superseded receipt upload.',
        level: LogLevel.warning,
        exception: error,
        stackTrace: stackTrace,
      );
    }
  }

  static String _withExtension(String name, String extension) {
    final dot = name.lastIndexOf('.');
    return '${dot > 0 ? name.substring(0, dot) : name}.$extension';
  }

  static Future<void> _deleteTemporary(
    Session session,
    ReceiptAttachment receipt,
    Transaction transaction,
  ) async {
    // Wait beyond the capability lifetime in case a transfer started near expiry.
    if (DateTime.now().toUtc().difference(receipt.createdAt) <
        _uploadLifetime * 2) {
      return;
    }
    await _deleteTemporaryObjects(session, receipt);
    await ReceiptAttachment.db.deleteRow(
      session,
      receipt,
      transaction: transaction,
    );
  }

  /// Removes a staged object and any compact object left by a stopped save.
  ///
  /// Pending rows never reference a compact object themselves: their bytes
  /// live at [_path]. A durable object can only exist there when an earlier
  /// save wrote it and then failed before its row committed, so deleting the
  /// candidate paths reclaims that abandoned attempt.
  static Future<void> _deleteTemporaryObjects(
    Session session,
    ReceiptAttachment receipt,
  ) async {
    await session.storage.deleteFile(storageId: _storage, path: _path(receipt));
    for (final format in ReceiptImageFormat.values) {
      await session.storage.deleteFile(
        storageId: _storage,
        path: _compactPath(receipt, format),
      );
    }
  }

  static ReceiptSummary _summary(ReceiptAttachment receipt) => ReceiptSummary(
    id: receipt.id!,
    fileName: receipt.fileName,
    mimeType: receipt.mimeType,
    sizeBytes: receipt.sizeBytes,
    optimized: receipt.optimized,
    originalSizeBytes: receipt.originalSizeBytes,
    review: receipt.review,
  );

  static InboxReceipt _inboxSummary(
    ReceiptAttachment receipt,
    Map<UuidValue, int> linkCounts,
  ) => InboxReceipt(
    id: receipt.id!,
    fileName: receipt.fileName,
    mimeType: receipt.mimeType,
    sizeBytes: receipt.sizeBytes,
    keptAt: receipt.inboxKeptAt!,
    optimized: receipt.optimized,
    originalSizeBytes: receipt.originalSizeBytes,
    title: receipt.title,
    pageCount: receipt.pageCount,
    linkCount: linkCounts[receipt.id] ?? 0,
  );

  static String _path(ReceiptAttachment receipt) =>
      'receipts/${receipt.entityId}/${receipt.id}';

  /// The object a committed receipt reads from. Rows kept before compact
  /// storage existed have no [ReceiptAttachment.storagePath] and stay at the
  /// original upload path.
  static String _storedPath(ReceiptAttachment receipt) =>
      receipt.storagePath ?? _path(receipt);

  /// The compact object for one normalisation attempt. The path is stable so a
  /// retry overwrites its own abandoned object instead of accumulating copies.
  static String _compactPath(
    ReceiptAttachment receipt,
    ReceiptImageFormat format,
  ) => '${_path(receipt)}.${format.extension}';

  static String? _clip(String? text, int length) =>
      text != null && text.length > length ? text.substring(0, length) : text;
}
