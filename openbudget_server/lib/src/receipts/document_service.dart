import 'dart:typed_data';

import 'package:meta/meta.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/generated/protocol.dart' as protocol;
import 'package:openbudget_server/src/receipts/receipt_extractor.dart';
import 'package:openbudget_server/src/receipts/receipt_service.dart';
import 'package:serverpod/serverpod.dart';

/// Reads a kept document's bytes into the fields a suggestion needs.
typedef DocumentReader = Future<ReceiptExtraction> Function(
  Uint8List bytes, {
  required String mimeType,
  String? baseCurrencyCode,
});

/// Attaches kept documents to transactions and accounts, and suggests the
/// transactions a document probably belongs to.
///
/// Nothing is attached without the person's say: a suggestion only names
/// the transactions, and [link] records the one they accept.
abstract final class DocumentService {
  static const _maxLinksPerDocument = 25;
  static const _maxSuggestions = 3;
  static const _windowDays = 10;
  static const _undatedDays = 45;
  static const _candidateLimit = 400;
  static int _activeReads = 0;

  /// Replaces the local OCR reader in tests.
  @visibleForTesting
  static DocumentReader? debugReader;

  /// Attaches [documentId] to one transaction or one account of [entityId].
  ///
  /// Attaching twice returns the first link.
  static Future<DocumentLinkView> link(
    Session session,
    UuidValue entityId,
    UuidValue documentId, {
    UuidValue? transactionId,
    UuidValue? accountId,
    bool suggested = false,
  }) async {
    if ((transactionId == null) == (accountId == null)) {
      throw ValidationException(
        message: 'Attach a document to one transaction or one account.',
      );
    }
    final link = await session.db.transaction((transaction) async {
      await _entity(session, entityId, transaction);
      await ReceiptService.keptDocument(
        session,
        entityId,
        documentId,
        transaction: transaction,
      );
      if (transactionId != null) {
        final row = await protocol.Transaction.db.findById(
          session,
          transactionId,
          transaction: transaction,
        );
        if (row == null || row.entityId != entityId) {
          throw NotFoundException(message: 'Transaction not found.');
        }
      }
      if (accountId != null) {
        final row = await Account.db.findById(
          session,
          accountId,
          transaction: transaction,
        );
        if (row == null || row.entityId != entityId) {
          throw NotFoundException(message: 'Account not found.');
        }
      }
      final links = await DocumentLink.db.find(
        session,
        where: (t) => t.documentId.equals(documentId),
        transaction: transaction,
      );
      for (final link in links) {
        if (link.transactionId == transactionId &&
            link.accountId == accountId) {
          return link;
        }
      }
      if (links.length >= _maxLinksPerDocument) {
        throw ValidationException(
          message:
              'This document is attached to $_maxLinksPerDocument things '
              'already.',
        );
      }
      return DocumentLink.db.insertRow(
        session,
        DocumentLink(
          entityId: entityId,
          documentId: documentId,
          transactionId: transactionId,
          accountId: accountId,
          suggested: suggested,
        ),
        transaction: transaction,
      );
    });
    return (await _views(session, [link])).single;
  }

  /// Removes one link. The document and the transaction or account stay.
  static Future<void> unlink(
    Session session,
    UuidValue entityId,
    UuidValue linkId,
  ) => session.db.transaction((transaction) async {
    await _entity(session, entityId, transaction);
    final link = await DocumentLink.db.findById(
      session,
      linkId,
      transaction: transaction,
    );
    if (link == null || link.entityId != entityId) {
      throw NotFoundException(message: 'Attachment not found.');
    }
    await DocumentLink.db.deleteRow(session, link, transaction: transaction);
  });

  /// What [documentId] is attached to, oldest first.
  static Future<List<DocumentLinkView>> listLinks(
    Session session,
    UuidValue entityId,
    UuidValue documentId,
  ) async {
    await _entity(session, entityId);
    await ReceiptService.keptDocument(session, entityId, documentId);
    final links = await DocumentLink.db.find(
      session,
      where: (t) => t.documentId.equals(documentId),
      orderBy: (t) => t.createdAt,
      limit: _maxLinksPerDocument,
    );
    return _views(session, links);
  }

  /// The documents attached to one transaction, oldest attachment first.
  static Future<List<InboxReceipt>> listForTransaction(
    Session session,
    UuidValue entityId,
    UuidValue transactionId,
  ) => _attached(
    session,
    entityId,
    (t) => t.entityId.equals(entityId) & t.transactionId.equals(transactionId),
  );

  /// The documents attached to one account, oldest attachment first.
  static Future<List<InboxReceipt>> listForAccount(
    Session session,
    UuidValue entityId,
    UuidValue accountId,
  ) => _attached(
    session,
    entityId,
    (t) => t.entityId.equals(entityId) & t.accountId.equals(accountId),
  );

  static Future<List<InboxReceipt>> _attached(
    Session session,
    UuidValue entityId,
    WhereExpressionBuilder<DocumentLinkTable> where,
  ) async {
    await _entity(session, entityId);
    final links = await DocumentLink.db.find(
      session,
      where: where,
      orderBy: (t) => t.createdAt,
      limit: 50,
    );
    if (links.isEmpty) return const [];
    final ids = [for (final link in links) link.documentId];
    final documents = {
      for (final document in await ReceiptAttachment.db.find(
        session,
        where: (t) => t.id.inSet(ids.toSet()),
      ))
        document.id!: document,
    };
    return ReceiptService.summaries(session, [
      for (final id in ids.toSet()) ?documents[id],
    ]);
  }

  /// Reads [documentId] and names the transactions it probably belongs to.
  ///
  /// The document is read once with the server's own OCR; later calls reuse
  /// what it read. Transactions it is already attached to are left out.
  static Future<DocumentReading> suggest(
    Session session,
    UuidValue entityId,
    UuidValue documentId,
  ) async {
    final entity = await _entity(session, entityId);
    var (document, bytes) = await ReceiptService.keptDocumentBytes(
      session,
      entityId,
      documentId,
    );
    if (!document.read) {
      if (_activeReads >= 2) {
        throw ValidationException(
          message: 'Reading is busy. Try again in a moment.',
        );
      }
      _activeReads++;
      ReceiptExtraction? read;
      try {
        read = await (debugReader ?? extractReceipt)(
          bytes,
          mimeType: document.mimeType,
          baseCurrencyCode: entity.baseCurrencyCode,
        );
      } on ReceiptExtractionException {
        read = null;
      } finally {
        _activeReads--;
      }
      document = await ReceiptAttachment.db.updateRow(
        session,
        document.copyWith(
          read: true,
          readDate: read?.date == null ? null : _civilDate(read!.date!),
          review: read == null
              ? document.review
              : ReceiptReview(
                  supplier: _clip(read.supplier, 200),
                  currencyCode: read.currencyCode,
                  netMinor: read.netMinor,
                  taxMinor: read.taxMinor,
                  totalMinor: read.totalMinor,
                ),
        ),
      );
    }

    final review = document.review;
    final supplier = review?.supplier;
    final total = review?.totalMinor;
    final currency = review?.currencyCode;
    final date = document.readDate;
    final suggestions = (total == null && supplier == null)
        ? const <DocumentSuggestion>[]
        : await _suggestions(
            session,
            entityId,
            documentId,
            date: date,
            totalMinor: total,
            currencyCode: currency,
            supplier: supplier,
            today: DateTime.now().toUtc(),
          );
    return DocumentReading(
      supplier: supplier,
      date: date,
      totalMinor: total,
      currencyCode: currency,
      suggestions: suggestions,
    );
  }

  static Future<List<DocumentSuggestion>> _suggestions(
    Session session,
    UuidValue entityId,
    UuidValue documentId, {
    required DateTime? date,
    required int? totalMinor,
    required String? currencyCode,
    required String? supplier,
    required DateTime today,
  }) async {
    final from = date == null
        ? today.subtract(const Duration(days: _undatedDays))
        : date.subtract(const Duration(days: _windowDays));
    final to = date == null
        ? today.add(const Duration(days: 1))
        : date.add(const Duration(days: _windowDays));
    final candidates = await protocol.Transaction.db.find(
      session,
      where: (t) =>
          t.entityId.equals(entityId) &
          (t.date >= from) &
          (t.date <= to) &
          t.kind.equals(TransactionKind.standard),
      orderByList: (t) => [t.date.desc(), t.id.desc()],
      limit: _candidateLimit,
    );
    if (candidates.isEmpty) return const [];

    final linked = {
      for (final link in await DocumentLink.db.find(
        session,
        where: (t) => t.documentId.equals(documentId),
      ))
        ?link.transactionId,
    };
    final accounts = await _accounts(session, candidates);
    final payees = await _payees(session, candidates);
    final scored = <(int, DocumentSuggestion)>[];
    for (final row in candidates) {
      if (linked.contains(row.id)) continue;
      final account = accounts[row.accountId];
      if (account == null) continue;
      final label = _label(row, payees, account);
      final match = scoreMatch(
        totalMinor: totalMinor,
        currencyCode: currencyCode,
        documentDate: date,
        supplier: supplier,
        amountMinor: row.amountMinor,
        accountCurrencyCode: account.currencyCode,
        date: row.date,
        names: [?payees[row.payeeId], row.description],
      );
      if (match == null) continue;
      scored.add((
        match.score,
        DocumentSuggestion(
          transactionId: row.id!,
          label: label,
          date: row.date,
          amountMinor: row.amountMinor,
          currencyCode: account.currencyCode,
          amountMatches: match.amountMatches,
          daysApart: match.daysApart,
          nameMatches: match.nameMatches,
        ),
      ));
    }
    scored.sort((a, b) {
      final byScore = b.$1.compareTo(a.$1);
      if (byScore != 0) return byScore;
      return (a.$2.daysApart ?? 999).compareTo(b.$2.daysApart ?? 999);
    });
    return [for (final (_, s) in scored.take(_maxSuggestions)) s];
  }

  /// How well one transaction fits what was read from a document, or null
  /// when it is not worth suggesting.
  ///
  /// An exact amount in the same currency is the strongest sign, then the
  /// supplier's name in the payee or description, then a close date. A name
  /// alone needs a date within a few days; a date alone is never enough.
  @visibleForTesting
  static ({int score, bool amountMatches, int? daysApart, bool nameMatches})?
  scoreMatch({
    required int? totalMinor,
    required String? currencyCode,
    required DateTime? documentDate,
    required String? supplier,
    required int amountMinor,
    required String accountCurrencyCode,
    required DateTime date,
    required List<String> names,
  }) {
    final amountMatches =
        totalMinor != null &&
        totalMinor > 0 &&
        amountMinor.abs() == totalMinor &&
        (currencyCode == null || currencyCode == accountCurrencyCode);
    final daysApart = documentDate == null
        ? null
        : date.difference(documentDate).inDays.abs();
    final nameMatches = supplier != null && _namesMatch(supplier, names);
    final close = daysApart != null && daysApart <= 3;
    if (!amountMatches && !(nameMatches && close)) return null;

    var score = 0;
    if (amountMatches) score += 6;
    if (nameMatches) score += 3;
    if (daysApart != null) {
      score += switch (daysApart) {
        0 => 3,
        <= 3 => 2,
        <= 7 => 1,
        _ => 0,
      };
    }
    return (
      score: score,
      amountMatches: amountMatches,
      daysApart: daysApart,
      nameMatches: nameMatches,
    );
  }

  /// True when a word of at least three letters from [supplier] starts a word
  /// in one of [names], ignoring case: "TESCO STORES 2041" matches "Tesco".
  static bool _namesMatch(String supplier, List<String> names) {
    final words = _words(supplier).where((word) => word.length >= 3).toSet();
    if (words.isEmpty) return false;
    for (final name in names) {
      for (final word in _words(name)) {
        if (word.length < 3) continue;
        for (final wanted in words) {
          if (word.startsWith(wanted) || wanted.startsWith(word)) return true;
        }
      }
    }
    return false;
  }

  static Iterable<String> _words(String text) => text
      .toLowerCase()
      .split(RegExp(r'[^\p{L}\p{N}]+', unicode: true))
      .where((word) => word.isNotEmpty && !_ignored.contains(word));

  static const _ignored = {
    'ltd',
    'limited',
    'plc',
    'inc',
    'llc',
    'gmbh',
    'the',
    'and',
    'store',
    'stores',
    'receipt',
    'invoice',
    'card',
    'payment',
  };

  static Future<List<DocumentLinkView>> _views(
    Session session,
    List<DocumentLink> links,
  ) async {
    final transactionIds = {for (final l in links) ?l.transactionId};
    final transactions = transactionIds.isEmpty
        ? const <UuidValue, protocol.Transaction>{}
        : {
            for (final row in await protocol.Transaction.db.find(
              session,
              where: (t) => t.id.inSet(transactionIds),
            ))
              row.id!: row,
          };
    final accountIds = {
      for (final l in links) ?l.accountId,
      for (final row in transactions.values) row.accountId,
    };
    final accounts = accountIds.isEmpty
        ? const <UuidValue, Account>{}
        : {
            for (final row in await Account.db.find(
              session,
              where: (t) => t.id.inSet(accountIds),
            ))
              row.id!: row,
          };
    final payees = await _payees(session, transactions.values);
    final views = <DocumentLinkView>[];
    for (final link in links) {
      if (link.transactionId case final id?) {
        final row = transactions[id];
        if (row == null) continue;
        views.add(
          DocumentLinkView(
            id: link.id!,
            documentId: link.documentId,
            transactionId: id,
            label: _label(row, payees, accounts[row.accountId]),
            date: row.date,
            amountMinor: row.amountMinor,
            currencyCode: accounts[row.accountId]?.currencyCode,
            suggested: link.suggested,
          ),
        );
      } else if (accounts[link.accountId] case final account?) {
        views.add(
          DocumentLinkView(
            id: link.id!,
            documentId: link.documentId,
            accountId: account.id,
            label: account.name,
            suggested: link.suggested,
          ),
        );
      }
    }
    return views;
  }

  static String _label(
    protocol.Transaction row,
    Map<UuidValue, String> payees,
    Account? account,
  ) {
    if (payees[row.payeeId] case final payee?) return payee;
    if (row.description.trim().isNotEmpty) return row.description.trim();
    return account?.name ?? '';
  }

  static Future<Map<UuidValue, Account>> _accounts(
    Session session,
    Iterable<protocol.Transaction> rows,
  ) async {
    final ids = {for (final row in rows) row.accountId};
    if (ids.isEmpty) return const {};
    return {
      for (final account in await Account.db.find(
        session,
        where: (t) => t.id.inSet(ids),
      ))
        account.id!: account,
    };
  }

  static Future<Map<UuidValue, String>> _payees(
    Session session,
    Iterable<protocol.Transaction> rows,
  ) async {
    final ids = {for (final row in rows) ?row.payeeId};
    if (ids.isEmpty) return const {};
    return {
      for (final payee in await Payee.db.find(
        session,
        where: (t) => t.id.inSet(ids),
      ))
        payee.id!: payee.name,
    };
  }

  static Future<Entity> _entity(
    Session session,
    UuidValue entityId, [
    Transaction? transaction,
  ]) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      transaction: transaction,
    );
    if (transaction != null && entity.archivedAt != null) {
      throw ValidationException(message: 'This entity is archived.');
    }
    return entity;
  }

  static DateTime? _civilDate(String date) {
    final parsed = DateTime.tryParse(date);
    if (parsed == null) return null;
    return DateTime.utc(parsed.year, parsed.month, parsed.day);
  }

  static String? _clip(String? text, int length) =>
      text != null && text.length > length ? text.substring(0, length) : text;
}
