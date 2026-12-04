import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/receipts/receipt_media.dart';
import 'package:serverpod/serverpod.dart';

/// Keeps originals with an account: the signed credit agreement, a car
/// finance contract, a statement of terms.
///
/// The bytes go straight to private storage through a one-file upload
/// capability and never enter JSON. A document is staged by
/// [beginUpload], and kept by [keep] once its bytes check out. A staged
/// document that is never kept expires.
abstract final class AccountDocumentService {
  static const int maxBytes = 4 * 1024 * 1024;
  static const int maxPerAccount = 20;
  static const _storage = 'private';
  static const _uploadLifetime = Duration(minutes: 5);
  static const _stageLifetime = Duration(hours: 2);
  static const _maxPending = 8;

  static Future<AccountDocumentUpload> beginUpload(
    Session session,
    UuidValue accountId,
    String fileName,
    String mimeType,
    int sizeBytes,
  ) => session.db.transaction((transaction) async {
    final account = await _writable(session, accountId, transaction);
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
      throw ValidationException(message: 'Choose a document up to 4 MB.');
    }

    final now = DateTime.now().toUtc();
    final expired = await AccountDocument.db.find(
      session,
      where: (t) => t.entityId.equals(account.entityId) & (t.expiresAt < now),
      transaction: transaction,
    );
    for (final stage in expired) {
      await _deleteExpired(session, stage, transaction);
    }
    final pending = await AccountDocument.db.count(
      session,
      where: (t) => t.entityId.equals(account.entityId) & (t.expiresAt > now),
      transaction: transaction,
    );
    if (pending >= _maxPending) {
      throw ValidationException(
        message: 'Finish the documents already on their way first.',
      );
    }
    final kept = await AccountDocument.db.count(
      session,
      where: (t) => t.accountId.equals(accountId) & t.expiresAt.equals(null),
      transaction: transaction,
    );
    if (kept >= maxPerAccount) {
      throw ValidationException(
        message: 'This account already keeps $maxPerAccount documents.',
      );
    }

    final document = await AccountDocument.db.insertRow(
      session,
      AccountDocument(
        entityId: account.entityId,
        accountId: accountId,
        fileName: name,
        mimeType: mimeType,
        sizeBytes: sizeBytes,
        expiresAt: now.add(_stageLifetime),
      ),
      transaction: transaction,
    );
    final description = await session.storage.createUploadDescription(
      storageId: _storage,
      path: _path(document),
      options: UploadOptions(
        expirationDuration: _uploadLifetime,
        maxFileSize: sizeBytes,
        contentLength: sizeBytes,
        preventOverwrite: true,
        metadata: const FileMetadata(cacheControl: 'private, no-store'),
      ),
    );
    return AccountDocumentUpload(
      documentId: document.id!,
      uploadDescription: description,
    );
  });

  /// Keeps an uploaded document once its bytes match what was announced.
  /// Keeping a kept document again returns it unchanged.
  static Future<AccountDocumentView> keep(
    Session session,
    UuidValue documentId,
  ) => session.db.transaction((transaction) async {
    final document = await _document(session, documentId, transaction);
    await _writable(session, document.accountId, transaction);
    if (document.expiresAt == null) return _view(document);
    if (!document.expiresAt!.isAfter(DateTime.now().toUtc())) {
      throw ValidationException(
        message: 'This upload expired. Choose the file again.',
      );
    }
    final bytes = await _validatedBytes(session, document);
    final kept = await AccountDocument.db.updateRow(
      session,
      document.copyWith(
        expiresAt: null,
        digest: sha256.convert(bytes).toString(),
      ),
      transaction: transaction,
    );
    return _view(kept);
  });

  /// The documents kept with one account, oldest first.
  static Future<List<AccountDocumentView>> list(
    Session session,
    UuidValue accountId,
  ) async {
    final account = await Account.db.findById(session, accountId);
    if (account == null) {
      throw NotFoundException(message: 'Account not found');
    }
    await EntityAccess.requireOwned(session, account.entityId);
    final documents = await AccountDocument.db.find(
      session,
      where: (t) => t.accountId.equals(accountId) & t.expiresAt.equals(null),
      orderBy: (t) => t.createdAt,
      limit: maxPerAccount,
    );
    return documents.map(_view).toList();
  }

  /// A short-lived address to download one kept document.
  static Future<String> download(Session session, UuidValue documentId) async {
    final document = await _document(session, documentId);
    await _owned(session, document.accountId);
    if (document.expiresAt != null) {
      throw NotFoundException(message: 'Document not found');
    }
    final url = await session.storage.temporaryDownloadUrl(
      storageId: _storage,
      path: _path(document),
      options: TemporaryDownloadUrlOptions(
        expirationDuration: const Duration(minutes: 2),
        downloadFileName: document.fileName,
        contentType: 'application/octet-stream',
      ),
    );
    return url.toString();
  }

  /// Deletes one document, staged or kept, and its file.
  static Future<void> delete(Session session, UuidValue documentId) =>
      session.db.transaction((transaction) async {
        final document = await _document(session, documentId, transaction);
        await _writable(session, document.accountId, transaction);
        await AccountDocument.db.deleteRow(
          session,
          document,
          transaction: transaction,
        );
        await session.storage.deleteFile(
          storageId: _storage,
          path: _path(document),
        );
      });

  /// Deletes the files of every document of [accountId]. The rows go with
  /// the account; called by the account's own delete.
  static Future<void> deleteFilesOf(
    Session session,
    UuidValue accountId,
    Transaction transaction,
  ) async {
    final documents = await AccountDocument.db.find(
      session,
      where: (t) => t.accountId.equals(accountId),
      transaction: transaction,
    );
    for (final document in documents) {
      await session.storage.deleteFile(
        storageId: _storage,
        path: _path(document),
      );
    }
  }

  static Future<Account> _owned(Session session, UuidValue accountId) async {
    final account = await Account.db.findById(session, accountId);
    if (account == null) {
      throw NotFoundException(message: 'Account not found');
    }
    await EntityAccess.requireOwned(session, account.entityId);
    return account;
  }

  static Future<Account> _writable(
    Session session,
    UuidValue accountId,
    Transaction transaction,
  ) async {
    final account = await Account.db.findById(
      session,
      accountId,
      transaction: transaction,
    );
    if (account == null) {
      throw NotFoundException(message: 'Account not found');
    }
    final entity = await EntityAccess.requireOwned(
      session,
      account.entityId,
      transaction: transaction,
    );
    if (entity.archivedAt != null) {
      throw ValidationException(
        message: 'An archived entity rejects account changes',
      );
    }
    return account;
  }

  static Future<AccountDocument> _document(
    Session session,
    UuidValue documentId, [
    Transaction? transaction,
  ]) async {
    final document = await AccountDocument.db.findById(
      session,
      documentId,
      transaction: transaction,
    );
    if (document == null) {
      throw NotFoundException(message: 'Document not found');
    }
    return document;
  }

  static Future<Uint8List> _validatedBytes(
    Session session,
    AccountDocument document,
  ) async {
    final path = _path(document);
    await session.storage.verifyUpload(storageId: _storage, path: path);
    final ByteData file;
    try {
      file = await session.storage.retrieveFile(
        storageId: _storage,
        path: path,
      );
    } on CloudStorageFileNotFoundException {
      throw ValidationException(
        message: 'Upload the document before keeping it.',
      );
    }
    final bytes = Uint8List.sublistView(file);
    if (bytes.length != document.sizeBytes ||
        !isReceiptMedia(bytes, document.mimeType)) {
      throw ValidationException(
        message: 'This file is not a supported JPEG, PNG or PDF.',
      );
    }
    return bytes;
  }

  static Future<void> _deleteExpired(
    Session session,
    AccountDocument document,
    Transaction transaction,
  ) async {
    // Wait beyond the capability lifetime in case a transfer started near
    // expiry.
    if (DateTime.now().toUtc().difference(document.createdAt) <
        _uploadLifetime * 2) {
      return;
    }
    await session.storage.deleteFile(
      storageId: _storage,
      path: _path(document),
    );
    await AccountDocument.db.deleteRow(
      session,
      document,
      transaction: transaction,
    );
  }

  static AccountDocumentView _view(AccountDocument document) =>
      AccountDocumentView(
        id: document.id!,
        accountId: document.accountId,
        fileName: document.fileName,
        mimeType: document.mimeType,
        sizeBytes: document.sizeBytes,
        createdAt: document.createdAt,
      );

  static String _path(AccountDocument document) =>
      'account-documents/${document.entityId}/${document.id}';
}
