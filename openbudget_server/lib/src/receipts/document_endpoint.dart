import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/receipts/document_service.dart';
import 'package:openbudget_server/src/receipts/receipt_service.dart';
import 'package:serverpod/serverpod.dart';

/// A budget's kept documents: receipts, letters and multi-page scans, what
/// each is attached to, and the transactions it probably belongs to.
///
/// Uploading and keeping go through the receipt endpoint's inbox calls.
class DocumentEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  /// Renames a kept document. An empty title shows its file name again.
  Future<InboxReceipt> rename(
    Session session,
    UuidValue entityId,
    UuidValue documentId,
    String title,
  ) => ReceiptService.renameDocument(session, entityId, documentId, title);

  /// Forgets a kept document, its attachments and its stored file.
  Future<void> delete(
    Session session,
    UuidValue entityId,
    UuidValue documentId,
  ) => ReceiptService.deleteDocument(session, entityId, documentId);

  /// Attaches a document to one transaction or one account.
  Future<DocumentLinkView> link(
    Session session,
    UuidValue entityId,
    UuidValue documentId, {
    UuidValue? transactionId,
    UuidValue? accountId,
    bool suggested = false,
  }) => DocumentService.link(
    session,
    entityId,
    documentId,
    transactionId: transactionId,
    accountId: accountId,
    suggested: suggested,
  );

  /// Removes one attachment; the document and the other side stay.
  Future<void> unlink(Session session, UuidValue entityId, UuidValue linkId) =>
      DocumentService.unlink(session, entityId, linkId);

  /// What a document is attached to.
  Future<List<DocumentLinkView>> listLinks(
    Session session,
    UuidValue entityId,
    UuidValue documentId,
  ) => DocumentService.listLinks(session, entityId, documentId);

  /// The documents attached to one transaction.
  Future<List<InboxReceipt>> listForTransaction(
    Session session,
    UuidValue entityId,
    UuidValue transactionId,
  ) => DocumentService.listForTransaction(session, entityId, transactionId);

  /// The documents attached to one account.
  Future<List<InboxReceipt>> listForAccount(
    Session session,
    UuidValue entityId,
    UuidValue accountId,
  ) => DocumentService.listForAccount(session, entityId, accountId);

  /// Reads a document once and suggests the transactions it belongs to.
  Future<DocumentReading> suggest(
    Session session,
    UuidValue entityId,
    UuidValue documentId,
  ) => DocumentService.suggest(session, entityId, documentId);
}
