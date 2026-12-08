import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/receipts/receipt_service.dart';
import 'package:serverpod/serverpod.dart';

/// Handles private originals for personal inboxes and journal attachments.
class ReceiptEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  /// Issues a staged direct-upload capability for a personal receipt.
  Future<ReceiptUpload> beginInboxUpload(
    Session session,
    UuidValue entityId,
    String fileName,
    String mimeType,
    int sizeBytes,
  ) => ReceiptService.beginInboxUpload(
    session,
    entityId,
    fileName,
    mimeType,
    sizeBytes,
  );

  /// Keeps the verified original and returns the same receipt on a retry.
  ///
  /// [title] names it in Documents; [pageCount] records a PDF scan's pages.
  Future<InboxReceipt> keepInInbox(
    Session session,
    UuidValue entityId,
    UuidValue receiptId, {
    String? title,
    int? pageCount,
  }) => ReceiptService.keepInInbox(
    session,
    entityId,
    receiptId,
    title: title,
    pageCount: pageCount,
  );

  /// Lists up to 50 saved originals, newest kept first.
  Future<List<InboxReceipt>> listInbox(
    Session session,
    UuidValue entityId, {
    UuidValue? beforeReceiptId,
  }) => ReceiptService.listInbox(session, entityId, beforeReceiptId);

  /// Issues a short-lived private download URL for a kept original.
  Future<String> getInboxDownload(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
  ) => ReceiptService.getInboxDownload(session, entityId, receiptId);

  /// Cancels a staged inbox upload. Kept originals are unaffected.
  Future<void> discardInboxUpload(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
  ) => ReceiptService.discardInboxUpload(session, entityId, receiptId);

  Future<ReceiptUpload> beginUpload(
    Session session,
    UuidValue entityId,
    String fileName,
    String mimeType,
    int sizeBytes,
  ) => ReceiptService.beginUpload(
    session,
    entityId,
    fileName,
    mimeType,
    sizeBytes,
  );

  Future<ReceiptSuggestions> extract(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
  ) => ReceiptService.extract(session, entityId, receiptId);

  Future<Journal> saveDraft(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
    DateTime date,
    List<JournalLineInput> lines,
    ReceiptReview review,
  ) => ReceiptService.saveDraft(
    session,
    entityId,
    receiptId,
    date,
    lines,
    review,
  );

  Future<ReceiptSummary> attach(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
    UuidValue journalId,
  ) => ReceiptService.attach(session, entityId, receiptId, journalId);

  Future<void> discard(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
  ) => ReceiptService.discard(session, entityId, receiptId);

  Future<List<ReceiptSummary>> listForJournal(
    Session session,
    UuidValue entityId,
    UuidValue journalId,
  ) => ReceiptService.listForJournal(session, entityId, journalId);

  Future<String> getDownload(
    Session session,
    UuidValue entityId,
    UuidValue receiptId,
  ) => ReceiptService.getDownload(session, entityId, receiptId);
}
