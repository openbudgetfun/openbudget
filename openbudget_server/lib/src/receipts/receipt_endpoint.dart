import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/receipts/receipt_service.dart';
import 'package:serverpod/serverpod.dart';

/// Handles private originals and their links to an entity's journals.
class ReceiptEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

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
