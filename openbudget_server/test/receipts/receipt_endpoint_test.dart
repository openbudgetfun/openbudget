import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:image/image.dart' as img;
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/accounts/account_service.dart';
import 'package:openbudget_server/src/entities/entity_realtime_notifier.dart';
import 'package:openbudget_server/src/entities/entity_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/receipts/document_endpoint.dart';
import 'package:openbudget_server/src/receipts/document_service.dart';
import 'package:openbudget_server/src/receipts/receipt_endpoint.dart';
import 'package:openbudget_server/src/receipts/receipt_extractor.dart';
import 'package:openbudget_server/src/receipts/receipt_image.dart';
import 'package:openbudget_server/src/receipts/receipt_service.dart';
import 'package:serverpod/serverpod.dart' show UuidValue;
import 'package:test/test.dart';

import '../support/ledger_test_book.dart';
import '../support/pg_test_server.dart';

void main() {
  final endpoint = ReceiptEndpoint();
  final date = DateTime.utc(2026, 11, 29);
  late PgTestServer server;
  late LedgerTestBook book;
  late UuidValue entityId;
  late LedgerAccount expense;
  late LedgerAccount checking;

  setUpAll(() async {
    server = await PgTestServer.start();
  });
  tearDownAll(() async => server.stop());

  setUp(() async {
    EntityRealtimeNotifier.debugPublisher = LedgerTestBook.ignoreEvent;
    AccountService.debugPublisher = LedgerTestBook.ignoreEvent;
    book = await LedgerTestBook.create(server);
    addTearDown(book.session.close);
    entityId = book.entity.id!;
    final account = await book.addAccount();
    await book.enable();
    checking = await book.linkedAccount(await book.reloadAccount(account.id!));
    expense = (await book.chart()).firstWhere(
      (account) => account.type == LedgerAccountType.expense,
    );
  });
  tearDown(() {
    EntityRealtimeNotifier.resetForTests();
    AccountService.resetForTests();
    ReceiptService.debugAfterDurableWrite = null;
    ReceiptService.debugAfterCommit = null;
    ReceiptService.debugBeforeSourceDelete = null;
  });

  List<JournalLineInput> lines(int amount) {
    final builder = LedgerLineBuilder('GBP');
    return [builder.debit(expense, amount), builder.credit(checking, amount)];
  }

  Future<ReceiptUpload> stage(Uint8List bytes, String mime, String name) async {
    final receipt = await endpoint.beginUpload(
      book.session,
      entityId,
      name,
      mime,
      bytes.length,
    );
    final response = await _binary(server, _uploadUrl(receipt), bytes: bytes);
    expect(response.status, 200, reason: utf8.decode(response.bytes));
    return receipt;
  }

  test('suggests from real upload, retries the reviewed draft and downloads the same original', () async {
    final bytes = _textPdf(['RECEIPT', 'Date: 2026-11-29', 'Total: GBP 24.00']);
    final stageId = (await stage(
      bytes,
      'application/pdf',
      'Receipt.pdf',
    )).receiptId;
    final suggestion = await endpoint.extract(book.session, entityId, stageId);
    expect(suggestion.date, '2026-11-29');
    expect(suggestion.details.totalMinor, 2400);
    expect(suggestion.details.supplier, isNull);
    expect(suggestion.details.lines, contains('Total: GBP 24.00'));
    expect(await book.endpoint.listJournals(book.session, entityId), isEmpty);
    await expectLater(
      endpoint.getDownload(book.session, entityId, stageId),
      throwsA(isA<NotFoundException>()),
    );

    final review = ReceiptReview(currencyCode: 'GBP', totalMinor: 2900);
    final results = await Future.wait([
      endpoint.saveDraft(
        book.session,
        entityId,
        stageId,
        date,
        lines(2900),
        review,
      ),
      endpoint.saveDraft(
        book.newSession(),
        entityId,
        stageId,
        date,
        lines(2900),
        review,
      ),
    ]);
    final journal = results.first;
    expect(results.last.id, journal.id);
    expect(journal.status, JournalStatus.draft);
    expect(journal.reference, isEmpty);
    expect(journal.narration, isNull);
    expect(journal.date, date);
    expect(
      await book.endpoint.listJournals(book.session, entityId),
      hasLength(1),
    );
    final written = await book.endpoint.listJournalLines(
      book.session,
      journal.id!,
    );
    expect(written.map((line) => line.debitMinor), [2900, 0]);
    expect(written.map((line) => line.creditMinor), [0, 2900]);

    final reopened = book.newSession();
    final original = (await endpoint.listForJournal(
      reopened,
      entityId,
      journal.id!,
    )).single;
    expect(original.fileName, 'Receipt.pdf');
    expect(original.review?.totalMinor, 2900);
    expect(original.review?.supplier, isNull);
    final url = await endpoint.getDownload(reopened, entityId, original.id);
    final download = await _binary(server, url);
    expect(download.status, 200);
    expect(download.bytes, bytes);
    expect(download.contentType, 'application/pdf');
    expect(download.contentDisposition, contains('attachment'));
    final publicUrl = Uri.parse(url).replace(
      queryParameters: {
        'method': 'file',
        'path': Uri.parse(url).queryParameters['path'],
      },
    );
    expect((await _binary(server, publicUrl.toString())).status, 404);
  });

  test(
    'attaches to a posted entry without another journal or ledger effect',
    () async {
      final posted = await book.post(date, lines(2400));
      final before = await book.endpoint.listJournalLines(
        book.session,
        posted.id!,
      );
      final file = img.encodeJpg(_receiptImage());
      final stageId = (await stage(
        file,
        'image/jpeg',
        'Receipt.jpg',
      )).receiptId;
      final attached = await endpoint.attach(
        book.session,
        entityId,
        stageId,
        posted.id!,
      );
      final retry = await endpoint.attach(
        book.session,
        entityId,
        stageId,
        posted.id!,
      );
      expect(retry.id, attached.id);
      expect(attached.review, isNull);
      expect(
        await book.endpoint.listJournals(book.session, entityId),
        hasLength(1),
      );
      final after = await book.endpoint.listJournalLines(
        book.session,
        posted.id!,
      );
      expect(
        after.map((line) => line.toJson()),
        before.map((line) => line.toJson()),
      );
      await expectLater(
        endpoint.saveDraft(
          book.session,
          entityId,
          stageId,
          date,
          lines(2400),
          ReceiptReview(currencyCode: 'GBP', totalMinor: 2400),
        ),
        throwsA(isA<ValidationException>()),
      );
      expect(
        await book.endpoint.listJournals(book.session, entityId),
        hasLength(1),
      );
    },
  );

  test(
    'authorizes uploads and both sides of a link within the same entity',
    () async {
      final stranger = await LedgerTestBook.createStranger(server);
      addTearDown(stranger.session.close);
      await stranger.enable();
      final strangerExpense = (await stranger.chart()).firstWhere(
        (a) => a.type == LedgerAccountType.expense,
      );
      final strangerChecking = await stranger.linkedAccount(
        await stranger.addAccount(),
      );
      final builder = LedgerLineBuilder('GBP');
      final strangerJournal = await stranger.post(date, [
        builder.debit(strangerExpense, 2400),
        builder.credit(strangerChecking, 2400),
      ]);
      final ownerJournal = await book.post(date, lines(2400));
      final file = img.encodePng(_receiptImage());
      final stageId = (await stage(file, 'image/png', 'Receipt.png')).receiptId;
      final anonymous = server.anonymousSession();
      addTearDown(anonymous.close);
      expect(endpoint.requireLogin, isTrue);
      await expectLater(
        endpoint.beginUpload(
          anonymous,
          entityId,
          'Receipt.png',
          'image/png',
          file.length,
        ),
        throwsA(isA<AuthenticationRequiredException>()),
      );
      await expectLater(
        endpoint.beginUpload(
          stranger.session,
          entityId,
          'Receipt.png',
          'image/png',
          file.length,
        ),
        throwsA(isA<ForbiddenException>()),
      );
      await expectLater(
        endpoint.extract(stranger.session, stranger.entity.id!, stageId),
        throwsA(isA<NotFoundException>()),
      );
      await expectLater(
        endpoint.attach(book.session, entityId, stageId, strangerJournal.id!),
        throwsA(isA<NotFoundException>()),
      );
      await endpoint.attach(book.session, entityId, stageId, ownerJournal.id!);
      await expectLater(
        endpoint.getDownload(stranger.session, entityId, stageId),
        throwsA(isA<ForbiddenException>()),
      );
      await expectLater(
        endpoint.listForJournal(stranger.session, entityId, ownerJournal.id!),
        throwsA(isA<ForbiddenException>()),
      );
      await expectLater(
        endpoint.listForJournal(
          stranger.session,
          stranger.entity.id!,
          ownerJournal.id!,
        ),
        throwsA(isA<NotFoundException>()),
      );
    },
  );

  test('cancelling a staged receipt and rejecting mismatched media cause no ledger writes', () async {
    final bytes = img.encodePng(_receiptImage());
    final pendingId = (await stage(
      bytes,
      'image/png',
      'Cancelled.png',
    )).receiptId;
    await endpoint.discard(book.session, entityId, pendingId);
    final review = ReceiptReview(currencyCode: 'GBP', totalMinor: 2400);
    await expectLater(
      endpoint.saveDraft(
        book.session,
        entityId,
        pendingId,
        date,
        lines(2400),
        review,
      ),
      throwsA(isA<ValidationException>()),
    );
    final invalidId = (await stage(
      bytes,
      'application/pdf',
      'Wrong.pdf',
    )).receiptId;
    await expectLater(
      endpoint.saveDraft(
        book.session,
        entityId,
        invalidId,
        date,
        lines(2400),
        review,
      ),
      throwsA(isA<ValidationException>()),
    );
    expect(await book.endpoint.listJournals(book.session, entityId), isEmpty);
  });

  test('uploads real receipt bytes above the JSON request limit', () async {
    final image = img.Image(width: 520, height: 540);
    var state = 1;
    for (final pixel in image) {
      state = (state * 1664525 + 1013904223) & 0xffffffff;
      pixel.setRgb(state >> 24, state >> 16 & 255, state >> 8 & 255);
    }
    final bytes = img.encodePng(image);
    expect(bytes.length, greaterThan(524288));
    final stageId = (await stage(bytes, 'image/png', 'Large.png')).receiptId;
    expect(stageId, isNotNull);
    expect(await book.endpoint.listJournals(book.session, entityId), isEmpty);
  });

  for (final (fileName, mimeType, original) in [
    ('Phone photo.jpg', 'image/jpeg', _phonePhoto),
    ('Scanned receipt.pdf', 'application/pdf', _scannedPdf),
  ]) {
    test('reads and keeps the original $fileName', () async {
      final bytes = original();
      final pending = await stage(bytes, mimeType, fileName);
      final suggestions = await endpoint.extract(
        book.session,
        entityId,
        pending.receiptId,
      );
      expect(suggestions.details.totalMinor, 2400, reason: suggestions.message);
      expect(suggestions.details.currencyCode, 'GBP');
      final draft = await endpoint.saveDraft(
        book.session,
        entityId,
        pending.receiptId,
        date,
        lines(2400),
        ReceiptReview(currencyCode: 'GBP', totalMinor: 2400),
      );
      final receipt = (await endpoint.listForJournal(
        book.newSession(),
        entityId,
        draft.id!,
      )).single;
      expect(receipt.sizeBytes, bytes.length);
      expect(receipt.mimeType, mimeType);
      expect(receipt.fileName, fileName);
      final url = await endpoint.getDownload(
        book.session,
        entityId,
        receipt.id,
      );
      expect((await _binary(server, url)).bytes, bytes);
    });
  }

  group('personal receipt inbox', () {
    late UuidValue personalId;

    Future<UuidValue> createPersonal(String name) async =>
        (await EntityService.create(
          book.session,
          name,
          EntityKind.individual,
          'GB',
          'GBP',
          'Europe/London',
        )).id!;

    setUp(() async => personalId = await createPersonal('Personal budget'));

    Future<ReceiptUpload> beginInbox(
      String name,
      String mime,
      int size,
    ) => endpoint.beginInboxUpload(book.session, personalId, name, mime, size);

    Future<ReceiptUpload> uploadInbox(
      Uint8List bytes,
      String mime,
      String name,
    ) async {
      final pending = await beginInbox(name, mime, bytes.length);
      final response = await _binary(server, _uploadUrl(pending), bytes: bytes);
      expect(
        response.status,
        HttpStatus.ok,
        reason: utf8.decode(response.bytes),
      );
      return pending;
    }

    for (final (name, mime, original) in [
      ('Camera photo.jpg', 'image/jpeg', () => img.encodeJpg(_receiptImage())),
      ('Saved scan.png', 'image/png', () => img.encodePng(_receiptImage())),
      ('Receipt scan.pdf', 'application/pdf', _scannedPdf),
    ]) {
      test(
        'keeps $mime once and reopens the original in a later session',
        () async {
          final bytes = original();
          final upload = await uploadInbox(bytes, mime, ' $name ');
          final id = upload.receiptId;
          expect(await endpoint.listInbox(book.session, personalId), isEmpty);
          await expectLater(
            endpoint.getInboxDownload(book.session, personalId, id),
            throwsA(isA<NotFoundException>()),
          );

          final results = await Future.wait([
            endpoint.keepInInbox(book.session, personalId, id),
            endpoint.keepInInbox(book.newSession(), personalId, id),
          ]);
          final kept = results.first;
          expect(results.last.toJson(), kept.toJson());
          expect(kept.id, id);
          expect(kept.fileName, name);
          expect(kept.mimeType, mime);
          expect(kept.sizeBytes, bytes.length);
          expect(kept.optimized, isFalse);
          expect(kept.originalSizeBytes, isNull);

          final stored = (await ReceiptAttachment.db.findById(
            server.session,
            id,
          ))!;
          expect(stored.journalId, isNull);
          expect(stored.expiresAt, isNull);
          expect(stored.digest, sha256.convert(bytes).toString());
          expect(
            await Journal.db.count(
              server.session,
              where: (t) => t.entityId.equals(personalId),
            ),
            0,
          );
          expect(
            await Transaction.db.count(
              server.session,
              where: (t) => t.entityId.equals(personalId),
            ),
            0,
          );

          final replay = await _binary(
            server,
            _uploadUrl(upload),
            bytes: Uint8List(bytes.length),
          );
          expect(replay.status, isNot(HttpStatus.ok));
          await endpoint.discardInboxUpload(book.session, personalId, id);

          final reopened = book.newSession();
          final list = await endpoint.listInbox(reopened, personalId);
          expect(list.single.toJson(), kept.toJson());
          final url = await endpoint.getInboxDownload(reopened, personalId, id);
          final download = await _binary(server, url);
          expect(download.status, HttpStatus.ok);
          expect(download.contentType, mime);
          if (mime == 'application/pdf') {
            expect(
              Uri.decodeComponent(download.contentDisposition!),
              contains(name),
            );
          } else {
            // Browsers and native viewers render an image whose response is
            // not an attachment.
            expect(download.contentDisposition, isNull);
          }
          expect(download.bytes, bytes);
        },
      );
    }

    test(
      'rejects foreign owners and other entities, and keeps business documents',
      () async {
        final otherId = await createPersonal('Other owned budget');
        final stranger = await server.insertAuthUser();
        final otherUser = server.authenticatedSession(stranger);
        addTearDown(otherUser.close);
        final anonymous = server.anonymousSession();
        addTearDown(anonymous.close);
        final bytes = _scannedPdf();
        final length = bytes.length;
        final id = (await uploadInbox(
          bytes,
          'application/pdf',
          'Scan.pdf',
        )).receiptId;

        await expectLater(
          endpoint.beginInboxUpload(
            anonymous,
            personalId,
            'Scan.pdf',
            'application/pdf',
            length,
          ),
          throwsA(isA<AuthenticationRequiredException>()),
        );
        await expectLater(
          endpoint.beginInboxUpload(
            otherUser,
            personalId,
            'Scan.pdf',
            'application/pdf',
            length,
          ),
          throwsA(isA<ForbiddenException>()),
        );
        await expectLater(
          endpoint.keepInInbox(otherUser, personalId, id),
          throwsA(isA<ForbiddenException>()),
        );
        await expectLater(
          endpoint.keepInInbox(book.session, otherId, id),
          throwsA(isA<NotFoundException>()),
        );
        // A business budget keeps documents too.
        final business = await endpoint.beginInboxUpload(
          book.session,
          entityId,
          'Scan.pdf',
          'application/pdf',
          length,
        );
        await endpoint.discardInboxUpload(
          book.session,
          entityId,
          business.receiptId,
        );
        await expectLater(
          endpoint.listInbox(
            book.session,
            UuidValue.fromString('00000000-0000-0000-0000-000000000000'),
          ),
          throwsA(isA<NotFoundException>()),
        );

        await endpoint.keepInInbox(book.session, personalId, id);
        await expectLater(
          endpoint.getInboxDownload(otherUser, personalId, id),
          throwsA(isA<ForbiddenException>()),
        );
        await expectLater(
          endpoint.getInboxDownload(book.session, otherId, id),
          throwsA(isA<NotFoundException>()),
        );
        expect(await endpoint.listInbox(book.session, otherId), isEmpty);
        await expectLater(
          endpoint.listInbox(book.session, otherId, beforeReceiptId: id),
          throwsA(isA<NotFoundException>()),
        );
      },
    );

    test('archived budgets reopen a kept compact WebP exactly', () async {
      final bytes = _retriablePhoto();
      final upload = await uploadInbox(bytes, 'image/jpeg', 'Saved photo.jpg');
      final kept = await endpoint.keepInInbox(
        book.session,
        personalId,
        upload.receiptId,
      );
      expect(kept.mimeType, 'image/webp');
      final stored = (await ReceiptAttachment.db.findById(
        server.session,
        kept.id,
      ))!;
      await EntityService.setArchived(book.session, personalId, archived: true);

      final reopened = book.newSession();
      final listed = await endpoint.listInbox(reopened, personalId);
      expect(listed.single.toJson(), kept.toJson());
      final url = await endpoint.getInboxDownload(
        reopened,
        personalId,
        kept.id,
      );
      final download = await _binary(server, url);
      expect(download.status, HttpStatus.ok);
      expect(download.bytes.length, kept.sizeBytes);
      expect(sha256.convert(download.bytes).toString(), stored.digest);
      expect(download.contentType, 'image/webp');
      expect(download.contentDisposition, isNull);
      expect(img.decodeWebP(download.bytes), isNotNull);
      expect(
        await server.session.storage.fileExists(
          storageId: 'private',
          path: stored.storagePath!,
        ),
        isTrue,
      );
    });

    test('archived budgets let their owner reopen kept receipts', () async {
      final bytes = _scannedPdf();
      final savedId = (await uploadInbox(
        bytes,
        'application/pdf',
        'Saved.pdf',
      )).receiptId;
      final pendingId = (await uploadInbox(
        bytes,
        'application/pdf',
        'Staged.pdf',
      )).receiptId;
      await endpoint.keepInInbox(book.session, personalId, savedId);
      await EntityService.setArchived(book.session, personalId, archived: true);

      final reopened = book.newSession();
      final receipts = await endpoint.listInbox(reopened, personalId);
      expect(receipts.single.id, savedId);
      final url = await endpoint.getInboxDownload(
        reopened,
        personalId,
        savedId,
      );
      final original = await _binary(server, url);
      expect(original.status, HttpStatus.ok);
      expect(original.bytes, bytes);

      await expectLater(
        beginInbox('New.pdf', 'application/pdf', bytes.length),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        endpoint.keepInInbox(reopened, personalId, pendingId),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        endpoint.discardInboxUpload(reopened, personalId, pendingId),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        endpoint.getInboxDownload(reopened, personalId, pendingId),
        throwsA(isA<NotFoundException>()),
      );
    });

    test('cancels a temporary upload and rejects invalid media and byte counts', () async {
      final bytes = _scannedPdf();
      final kept = await uploadInbox(bytes, 'application/pdf', 'Kept.pdf');
      await endpoint.keepInInbox(book.session, personalId, kept.receiptId);
      final cancelled = await uploadInbox(
        bytes,
        'application/pdf',
        'Cancelled.pdf',
      );
      final invalid = await uploadInbox(bytes, 'image/jpeg', 'Mismatch.jpg');
      final wrongSize = await beginInbox(
        'Wrong size.pdf',
        'application/pdf',
        bytes.length + 1,
      );
      final sizeRejected = await _binary(
        server,
        _uploadUrl(wrongSize),
        bytes: bytes,
      );
      expect(sizeRejected.status, HttpStatus.badRequest);
      await expectLater(
        endpoint.keepInInbox(book.session, personalId, wrongSize.receiptId),
        throwsA(isA<ValidationException>()),
      );
      // The keep boundary also checks the stored length independently of HTTP.
      await server.session.storage.storeFile(
        storageId: 'private',
        path: Uri.parse(_uploadUrl(wrongSize)).queryParameters['path']!,
        byteData: ByteData.sublistView(bytes),
      );

      await endpoint.discardInboxUpload(
        book.session,
        personalId,
        cancelled.receiptId,
      );
      for (final upload in [cancelled, invalid, wrongSize]) {
        await expectLater(
          endpoint.keepInInbox(book.session, personalId, upload.receiptId),
          throwsA(isA<ValidationException>()),
        );
      }

      for (final (name, size) in [
        ('../Scan.pdf', bytes.length),
        ('Scan.pdf', 0),
        ('Scan.pdf', 12 * 1024 * 1024 + 1),
      ]) {
        await expectLater(
          beginInbox(name, 'application/pdf', size),
          throwsA(isA<ValidationException>()),
        );
      }

      final early = DateTime.now().toUtc().subtract(const Duration(hours: 3));
      for (final upload in [cancelled, invalid]) {
        final row = (await ReceiptAttachment.db.findById(
          server.session,
          upload.receiptId,
        ))!;
        await ReceiptAttachment.db.updateRow(
          server.session,
          row.copyWith(createdAt: early, expiresAt: early),
        );
      }
      await beginInbox('Next.pdf', 'application/pdf', bytes.length);
      for (final upload in [cancelled, invalid]) {
        expect(
          await ReceiptAttachment.db.findById(server.session, upload.receiptId),
          isNull,
        );
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: Uri.parse(_uploadUrl(upload)).queryParameters['path']!,
          ),
          isFalse,
        );
      }
      final inbox = await endpoint.listInbox(book.session, personalId);
      expect(inbox.map((receipt) => receipt.id), [kept.receiptId]);
      final url = await endpoint.getInboxDownload(
        book.session,
        personalId,
        kept.receiptId,
      );
      expect((await _binary(server, url)).bytes, bytes);
    });

    test('pages saved originals and excludes journal orphans', () async {
      final keptAt = DateTime.utc(2026, 12, 4);
      final rows = await ReceiptAttachment.db.insert(server.session, [
        for (var i = 0; i < 51; i++)
          ReceiptAttachment(
            entityId: personalId,
            fileName: 'Kept.pdf',
            mimeType: 'application/pdf',
            sizeBytes: 100,
            inboxUpload: true,
            inboxKeptAt: keptAt,
            digest: 'synthetic',
          ),
        ReceiptAttachment(
          entityId: personalId,
          fileName: 'Orphan.pdf',
          mimeType: 'application/pdf',
          sizeBytes: 100,
          digest: 'synthetic',
        ),
      ]);
      final orphanId = rows.last.id!;
      await expectLater(
        endpoint.keepInInbox(book.session, personalId, orphanId),
        throwsA(isA<NotFoundException>()),
      );
      await expectLater(
        endpoint.getInboxDownload(book.session, personalId, orphanId),
        throwsA(isA<NotFoundException>()),
      );
      final page = await endpoint.listInbox(book.session, personalId);
      expect(page, hasLength(50));
      final next = await endpoint.listInbox(
        book.newSession(),
        personalId,
        beforeReceiptId: page.last.id,
      );
      expect(next, hasLength(1));
      expect(
        [...page, ...next].map((receipt) => receipt.id),
        unorderedEquals(rows.take(51).map((row) => row.id)),
      );
    });

    test(
      'keeps a 5 to 8 MB phone photo as one compact readable WebP',
      timeout: const Timeout(Duration(minutes: 2)),
      () async {
        final bytes = _largePhonePhoto();
        expect(
          bytes.length,
          inInclusiveRange(5 * 1024 * 1024, 8 * 1024 * 1024),
        );
        final upload = await uploadInbox(
          bytes,
          'image/jpeg',
          'Camera photo.jpg',
        );
        final sourcePath = Uri.parse(
          _uploadUrl(upload),
        ).queryParameters['path']!;

        final kept = await endpoint.keepInInbox(
          book.session,
          personalId,
          upload.receiptId,
        );
        expect(kept.optimized, isTrue);
        expect(kept.originalSizeBytes, bytes.length);
        expect(kept.sizeBytes, lessThan(bytes.length ~/ 2));
        expect(kept.fileName, 'Camera photo.webp');
        expect(kept.mimeType, 'image/webp');

        final url = await endpoint.getInboxDownload(
          book.newSession(),
          personalId,
          kept.id,
        );
        expect(
          Uri.parse(url).queryParameters['path'],
          isNot(sourcePath),
        );
        final download = await _binary(server, url);
        expect(download.status, HttpStatus.ok);
        expect(download.bytes.length, kept.sizeBytes);
        // The viewer renders the kept bytes because the response carries the
        // compact photo's own media type and is not an attachment.
        expect(download.contentType, 'image/webp');
        expect(download.contentDisposition, isNull);
        final decoded = img.decodeWebP(download.bytes)!;
        expect(decoded.width, lessThanOrEqualTo(durableReceiptImageSide));
        expect(decoded.height, lessThanOrEqualTo(durableReceiptImageSide));
        expect(
          decoded.width * decoded.height,
          lessThanOrEqualTo(durableReceiptImagePixels),
        );

        final read = await extractReceipt(
          download.bytes,
          mimeType: kept.mimeType,
          baseCurrencyCode: 'GBP',
        );
        expect(read.totalMinor, 2400, reason: read.rawText);

        final stored = (await ReceiptAttachment.db.findById(
          server.session,
          kept.id,
        ))!;
        expect(stored.optimized, isTrue);
        expect(stored.originalSizeBytes, bytes.length);
        expect(stored.storagePath, isNotNull);
        expect(stored.storagePath, isNot(sourcePath));
        expect(stored.digest, sha256.convert(download.bytes).toString());
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: sourcePath,
          ),
          isFalse,
        );
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: stored.storagePath!,
          ),
          isTrue,
        );

        // A repeated keep returns the same row and does not recreate the
        // superseded upload or a second durable copy.
        final replay = await endpoint.keepInInbox(
          book.newSession(),
          personalId,
          upload.receiptId,
        );
        expect(replay.toJson(), kept.toJson());
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: sourcePath,
          ),
          isFalse,
        );
        expect(
          (await endpoint.listInbox(
            book.newSession(),
            personalId,
          )).single.toJson(),
          kept.toJson(),
        );
      },
    );

    test(
      'turns a large PNG photo into the same compact WebP',
      timeout: const Timeout(Duration(minutes: 2)),
      () async {
        final bytes = _largePngPhoto();
        expect(bytes.length, greaterThan(4 * 1024 * 1024));
        final upload = await uploadInbox(bytes, 'image/png', 'Photo.png');

        final kept = await endpoint.keepInInbox(
          book.session,
          personalId,
          upload.receiptId,
        );
        expect(kept.optimized, isTrue);
        expect(kept.originalSizeBytes, bytes.length);
        expect(kept.mimeType, 'image/webp');
        expect(kept.fileName, 'Photo.webp');
        expect(kept.sizeBytes, lessThan(bytes.length ~/ 2));

        final download = await _binary(
          server,
          await endpoint.getInboxDownload(
            book.newSession(),
            personalId,
            kept.id,
          ),
        );
        expect(img.decodeWebP(download.bytes), isNotNull);
      },
    );

    test(
      'a rollback after the durable write leaves the upload retriable',
      timeout: const Timeout(Duration(minutes: 2)),
      () async {
        final bytes = _retriablePhoto();
        expect(bytes.length, greaterThan(2 * 1024 * 1024));
        final upload = await uploadInbox(bytes, 'image/jpeg', 'Retry.jpg');
        final sourcePath = Uri.parse(
          _uploadUrl(upload),
        ).queryParameters['path']!;
        final compactPath = '$sourcePath.webp';
        final staged = (await ReceiptAttachment.db.findById(
          server.session,
          upload.receiptId,
        ))!;

        var interrupted = false;
        ReceiptService.debugAfterDurableWrite = () {
          if (interrupted) return;
          interrupted = true;
          throw StateError('simulated process interruption');
        };
        await expectLater(
          endpoint.keepInInbox(book.session, personalId, upload.receiptId),
          throwsA(isA<StateError>()),
        );
        expect(interrupted, isTrue);
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: sourcePath,
          ),
          isTrue,
        );
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: compactPath,
          ),
          isTrue,
        );

        final unchanged = (await ReceiptAttachment.db.findById(
          server.session,
          upload.receiptId,
        ))!;
        expect(unchanged.expiresAt, staged.expiresAt);
        expect(unchanged.storagePath, isNull);
        expect(unchanged.optimized, isFalse);
        expect(unchanged.sizeBytes, bytes.length);
        expect(unchanged.mimeType, 'image/jpeg');

        ReceiptService.debugAfterDurableWrite = null;
        final kept = await endpoint.keepInInbox(
          book.session,
          personalId,
          upload.receiptId,
        );
        expect(kept.mimeType, 'image/webp');
        final stored = (await ReceiptAttachment.db.findById(
          server.session,
          kept.id,
        ))!;
        expect(stored.storagePath, compactPath);
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: sourcePath,
          ),
          isFalse,
        );
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: compactPath,
          ),
          isTrue,
        );
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: '$sourcePath.jpg',
          ),
          isFalse,
        );

        final download = await _binary(
          server,
          await endpoint.getInboxDownload(
            book.newSession(),
            personalId,
            kept.id,
          ),
        );
        expect(download.bytes.length, kept.sizeBytes);
        expect(img.decodeWebP(download.bytes), isNotNull);
        expect(sha256.convert(download.bytes).toString(), stored.digest);
      },
    );

    test(
      'a stop after the row commits cleans the source on the next keep',
      timeout: const Timeout(Duration(minutes: 2)),
      () async {
        final bytes = _retriablePhoto();
        final upload = await uploadInbox(bytes, 'image/jpeg', 'Stopped.jpg');
        final sourcePath = Uri.parse(
          _uploadUrl(upload),
        ).queryParameters['path']!;
        final compactPath = '$sourcePath.webp';

        var stopped = false;
        ReceiptService.debugAfterCommit = () {
          if (stopped) return;
          stopped = true;
          throw StateError('simulated stop after commit');
        };
        await expectLater(
          endpoint.keepInInbox(book.session, personalId, upload.receiptId),
          throwsA(isA<StateError>()),
        );
        expect(stopped, isTrue);

        // The database already points at the compact object, so the interrupted
        // call cannot undo it; only the superseded upload is left behind.
        final committed = (await ReceiptAttachment.db.findById(
          server.session,
          upload.receiptId,
        ))!;
        expect(committed.inboxKeptAt, isNotNull);
        expect(committed.optimized, isTrue);
        expect(committed.storagePath, compactPath);
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: sourcePath,
          ),
          isTrue,
        );
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: compactPath,
          ),
          isTrue,
        );

        // The retry returns the same committed row and finishes the cleanup.
        ReceiptService.debugAfterCommit = null;
        final kept = await endpoint.keepInInbox(
          book.newSession(),
          personalId,
          upload.receiptId,
        );
        expect(kept.id, upload.receiptId);
        expect(kept.mimeType, 'image/webp');
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: sourcePath,
          ),
          isFalse,
        );
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: compactPath,
          ),
          isTrue,
        );

        final download = await _binary(
          server,
          await endpoint.getInboxDownload(
            book.newSession(),
            personalId,
            kept.id,
          ),
        );
        expect(download.status, HttpStatus.ok);
        expect(download.contentType, 'image/webp');
        expect(download.contentDisposition, isNull);
        expect(download.bytes.length, kept.sizeBytes);
        expect(img.decodeWebP(download.bytes), isNotNull);
      },
    );

    test(
      'a failed source delete keeps the receipt and retries later',
      timeout: const Timeout(Duration(minutes: 2)),
      () async {
        final bytes = _retriablePhoto();
        final upload = await uploadInbox(
          bytes,
          'image/jpeg',
          'Failed delete.jpg',
        );
        final sourcePath = Uri.parse(
          _uploadUrl(upload),
        ).queryParameters['path']!;
        final compactPath = '$sourcePath.webp';

        var failed = false;
        ReceiptService.debugBeforeSourceDelete = () {
          if (failed) return;
          failed = true;
          throw StateError('simulated storage failure');
        };
        final kept = await endpoint.keepInInbox(
          book.session,
          personalId,
          upload.receiptId,
        );
        expect(failed, isTrue);
        expect(kept.mimeType, 'image/webp');
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: sourcePath,
          ),
          isTrue,
        );

        ReceiptService.debugBeforeSourceDelete = null;
        final replay = await endpoint.keepInInbox(
          book.newSession(),
          personalId,
          upload.receiptId,
        );
        expect(replay.toJson(), kept.toJson());
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: sourcePath,
          ),
          isFalse,
        );
        expect(
          await server.session.storage.fileExists(
            storageId: 'private',
            path: compactPath,
          ),
          isTrue,
        );

        final download = await _binary(
          server,
          await endpoint.getInboxDownload(
            book.newSession(),
            personalId,
            kept.id,
          ),
        );
        expect(download.status, HttpStatus.ok);
        expect(download.contentType, 'image/webp');
        expect(download.contentDisposition, isNull);
        expect(download.bytes.length, kept.sizeBytes);
        expect(img.decodeWebP(download.bytes), isNotNull);
      },
    );

    test(
      'keeps a large PDF source byte for byte',
      timeout: const Timeout(Duration(minutes: 2)),
      () async {
        final bytes = _largeScannedPdf();
        expect(bytes.length, greaterThan(4 * 1024 * 1024));
        final upload = await uploadInbox(bytes, 'application/pdf', 'Lease.pdf');

        final kept = await endpoint.keepInInbox(
          book.session,
          personalId,
          upload.receiptId,
        );
        expect(kept.optimized, isFalse);
        expect(kept.originalSizeBytes, isNull);
        expect(kept.sizeBytes, bytes.length);
        expect(kept.mimeType, 'application/pdf');

        final download = await _binary(
          server,
          await endpoint.getInboxDownload(
            book.newSession(),
            personalId,
            kept.id,
          ),
        );
        expect(download.bytes, bytes);
      },
    );
  });

  test(
    'upgrades existing receipt rows without adding them to the inbox',
    () async {
      final migrations = Directory('migrations')
          .listSync()
          .whereType<Directory>();
      final previous = migrations.singleWhere(
        (dir) => dir.path.endsWith('-reader-usage'),
      );
      final inbox = migrations.singleWhere(
        (dir) => dir.path.endsWith('-receipt-inbox'),
      );
      final psql = server.postgresBin.isEmpty
          ? 'psql'
          : '${server.postgresBin}/psql';
      const database = 'receipt_inbox_upgrade';

      Future<String> runSql(String db, List<String> command) async {
        final result = await Process.run(psql, [
          '-X',
          '-qAt',
          '-v',
          'ON_ERROR_STOP=1',
          '-h',
          '127.0.0.1',
          '-p',
          '${server.port}',
          '-U',
          'postgres',
          '-d',
          db,
          ...command,
        ]);
        expect(result.exitCode, 0, reason: '${result.stderr}');
        return (result.stdout as String).trim();
      }

      await runSql('postgres', ['-c', 'CREATE DATABASE $database']);
      await runSql(database, ['-f', '${previous.path}/definition.sql']);
      await runSql(database, [
        '-c',
        '''
      WITH owner AS (
        INSERT INTO serverpod_auth_core_user ("createdAt", "scopeNames", blocked)
          VALUES (now(), '[]', false) RETURNING id
      ), budget AS (
        INSERT INTO entity ("ownerId", name, kind, "countryCode",
          "baseCurrencyCode", "timeZone", "fiscalYearEndMonth", "fiscalYearEndDay")
          SELECT id, 'Fixture', 'company', 'GB', 'GBP', 'Europe/London', 12, 31
          FROM owner RETURNING id
      ), book_entry AS (
        INSERT INTO journal ("entityId", date)
          SELECT id, now() FROM budget RETURNING id, "entityId"
      )
      INSERT INTO receipt_attachment
        ("entityId", "journalId", "fileName", "mimeType", "sizeBytes", "expiresAt", digest)
      SELECT id, NULL::uuid, 'Staged.pdf', 'application/pdf', 100, now(), NULL FROM budget
      UNION ALL
      SELECT id, NULL::uuid, 'Orphan.pdf', 'application/pdf', 100, NULL, 'existing' FROM budget
      UNION ALL
      SELECT "entityId", id, 'Linked.pdf', 'application/pdf', 100, NULL, 'linked' FROM book_entry;
    ''',
      ]);
      await runSql(database, ['-f', '${inbox.path}/migration.sql']);

      final rows = await runSql(database, [
        '-c',
        '''
      SELECT "fileName", "journalId" IS NULL, "expiresAt" IS NULL, digest,
        "inboxUpload", "inboxKeptAt" IS NULL
      FROM receipt_attachment ORDER BY "fileName";
    ''',
      ]);
      expect(rows.split('\n'), [
        'Linked.pdf|f|t|linked|f|t',
        'Orphan.pdf|t|t|existing|f|t',
        'Staged.pdf|t|f||f|t',
      ]);
    },
  );

  group('documents', () {
    final documents = DocumentEndpoint();
    late UuidValue personalId;
    late Account card;
    late Account savings;

    setUp(() async {
      personalId = (await EntityService.create(
        book.session,
        'Personal budget',
        EntityKind.individual,
        'GB',
        'GBP',
        'Europe/London',
      )).id!;
      Future<Account> account(String name, String currency) =>
          Account.db.insertRow(
            server.session,
            Account(
              entityId: personalId,
              name: name,
              kind: AccountKind.checking,
              currencyCode: currency,
              balanceSource: AccountBalanceSource.transactions,
            ),
          );
      card = await account('Everyday card', 'GBP');
      savings = await account('Euro savings', 'EUR');
    });
    tearDown(() => DocumentService.debugReader = null);

    Future<InboxReceipt> keep(
      Uint8List bytes, {
      String name = 'Scan.pdf',
      String mime = 'application/pdf',
      String? title,
      int? pageCount,
      UuidValue? entity,
    }) async {
      final owner = entity ?? personalId;
      final pending = await endpoint.beginInboxUpload(
        book.session,
        owner,
        name,
        mime,
        bytes.length,
      );
      final response = await _binary(
        server,
        _uploadUrl(pending),
        bytes: bytes,
      );
      expect(response.status, HttpStatus.ok);
      return endpoint.keepInInbox(
        book.session,
        owner,
        pending.receiptId,
        title: title,
        pageCount: pageCount,
      );
    }

    Future<Transaction> spend(
      Account account,
      int minor,
      DateTime date, {
      String description = '',
      String? payee,
    }) async {
      final payeeId = payee == null
          ? null
          : (await Payee.db.insertRow(
              server.session,
              Payee(entityId: personalId, name: payee),
            )).id;
      return Transaction.db.insertRow(
        server.session,
        Transaction(
          entityId: personalId,
          accountId: account.id!,
          date: date,
          amountMinor: -minor,
          baseAmountMinor: -minor,
          fxRateDate: date,
          description: description,
          payeeId: payeeId,
        ),
      );
    }

    ReceiptExtraction reading({
      String? supplier,
      String? date,
      String? currency,
      int? total,
    }) => ReceiptExtraction(
      supplier: supplier,
      date: date,
      currencyCode: currency,
      netMinor: null,
      taxMinor: null,
      totalMinor: total,
      lines: const [],
      rawText: '',
    );

    test(
      'keeps a titled multi-page scan in a personal or business budget',
      () async {
        final scan = await keep(
          _scannedPdf(),
          title: '  Car insurance renewal  ',
          pageCount: 3,
        );
        expect(scan.title, 'Car insurance renewal');
        expect(scan.pageCount, 3);
        expect(scan.linkCount, 0);
        expect(
          (await endpoint.listInbox(book.session, personalId)).single.toJson(),
          scan.toJson(),
        );

        final business = await keep(_scannedPdf(), entity: entityId);
        expect(business.title, isNull);
        expect(
          (await endpoint.listInbox(book.session, entityId)).single.id,
          business.id,
        );

        final renamed = await documents.rename(
          book.session,
          personalId,
          scan.id,
          'Insurance 2027',
        );
        expect(renamed.title, 'Insurance 2027');
        expect(
          (await documents.rename(
            book.session,
            personalId,
            scan.id,
            ' ',
          )).title,
          isNull,
        );
      },
    );

    test('refuses pages on a photo, too many pages and long titles', () async {
      await expectLater(
        keep(_scannedPdf(), pageCount: 0),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        keep(_scannedPdf(), pageCount: ReceiptService.maxScanPages + 1),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        keep(_scannedPdf(), title: 'x' * 151),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        keep(
          img.encodePng(_receiptImage()),
          name: 'Photo.png',
          mime: 'image/png',
          pageCount: 1,
        ),
        throwsA(isA<ValidationException>()),
      );
    });

    test(
      'attaches to transactions and accounts, once each, and detaches',
      () async {
        final scan = await keep(_scannedPdf(), title: 'Laptop invoice');
        final bought = await spend(
          card,
          89900,
          DateTime.utc(2026, 11, 20),
          payee: 'Laptop Shop',
        );

        final link = await documents.link(
          book.session,
          personalId,
          scan.id,
          transactionId: bought.id,
        );
        expect(link.label, 'Laptop Shop');
        expect(link.amountMinor, -89900);
        expect(link.currencyCode, 'GBP');
        expect(link.date, DateTime.utc(2026, 11, 20));
        expect(link.suggested, isFalse);
        final again = await documents.link(
          book.session,
          personalId,
          scan.id,
          transactionId: bought.id,
          suggested: true,
        );
        expect(again.id, link.id);

        final onAccount = await documents.link(
          book.session,
          personalId,
          scan.id,
          accountId: card.id,
        );
        expect(onAccount.label, 'Everyday card');
        expect(
          (await documents.listLinks(
            book.session,
            personalId,
            scan.id,
          )).map((link) => link.id),
          [link.id, onAccount.id],
        );
        expect(
          (await documents.listForTransaction(
            book.session,
            personalId,
            bought.id!,
          )).single.linkCount,
          2,
        );
        expect(
          (await documents.listForAccount(
            book.session,
            personalId,
            card.id!,
          )).single.id,
          scan.id,
        );

        await expectLater(
          documents.link(book.session, personalId, scan.id),
          throwsA(isA<ValidationException>()),
        );
        await expectLater(
          documents.link(
            book.session,
            personalId,
            scan.id,
            transactionId: bought.id,
            accountId: card.id,
          ),
          throwsA(isA<ValidationException>()),
        );

        await documents.unlink(book.session, personalId, link.id);
        expect(
          await documents.listForTransaction(
            book.session,
            personalId,
            bought.id!,
          ),
          isEmpty,
        );

        // Deleting the transaction's account removes the remaining link, not
        // the document.
        await Transaction.db.deleteRow(server.session, bought);
        await Account.db.deleteRow(server.session, card);
        expect(
          await documents.listLinks(book.session, personalId, scan.id),
          isEmpty,
        );
        expect(
          (await endpoint.listInbox(book.session, personalId)).single.linkCount,
          0,
        );
      },
    );

    test(
      'keeps documents and links within their own budget and owner',
      () async {
        final scan = await keep(_scannedPdf());
        final elsewhere = await Account.db.insertRow(
          server.session,
          Account(
            entityId: entityId,
            name: 'Business current',
            kind: AccountKind.checking,
            currencyCode: 'GBP',
            balanceSource: AccountBalanceSource.transactions,
          ),
        );
        await expectLater(
          documents.link(
            book.session,
            personalId,
            scan.id,
            accountId: elsewhere.id,
          ),
          throwsA(isA<NotFoundException>()),
        );
        await expectLater(
          documents.listLinks(book.session, entityId, scan.id),
          throwsA(isA<NotFoundException>()),
        );
        final stranger = server.authenticatedSession(
          await server.insertAuthUser(),
        );
        addTearDown(stranger.close);
        await expectLater(
          documents.listLinks(stranger, personalId, scan.id),
          throwsA(isA<ForbiddenException>()),
        );
        await expectLater(
          documents.suggest(stranger, personalId, scan.id),
          throwsA(isA<ForbiddenException>()),
        );
        await expectLater(
          documents.delete(stranger, personalId, scan.id),
          throwsA(isA<ForbiddenException>()),
        );
      },
    );

    test(
      'suggests the matching transaction once, and reuses the reading',
      () async {
        final scan = await keep(_scannedPdf(), title: 'Tesco shop');
        final match = await spend(
          card,
          2450,
          DateTime.utc(2026, 11, 28),
          payee: 'TESCO STORES 2041',
        );
        // The same amount a week away ranks next: an exact amount says more
        // than a name.
        final sameAmount = await spend(
          card,
          2450,
          DateTime.utc(2026, 11, 22),
          description: 'Corner shop',
        );
        // The name the same day with another amount still counts, last.
        final sameName = await spend(
          card,
          310,
          DateTime.utc(2026, 11, 29),
          description: 'Tesco Express',
        );
        // Not suggested: another currency, too far away, or a date alone.
        await spend(savings, 2450, DateTime.utc(2026, 11, 29));
        await spend(card, 2450, DateTime.utc(2026, 10, 2), payee: 'Tesco');
        await spend(card, 999, DateTime.utc(2026, 11, 29));

        var reads = 0;
        DocumentService.debugReader =
            (bytes, {required mimeType, baseCurrencyCode}) async {
              reads++;
              expect(mimeType, 'application/pdf');
              expect(baseCurrencyCode, 'GBP');
              return reading(
                supplier: 'Tesco Stores Ltd',
                date: '2026-11-29',
                currency: 'GBP',
                total: 2450,
              );
            };

        final first = await documents.suggest(
          book.session,
          personalId,
          scan.id,
        );
        expect(first.supplier, 'Tesco Stores Ltd');
        expect(first.date, DateTime.utc(2026, 11, 29));
        expect(first.totalMinor, 2450);
        expect(first.currencyCode, 'GBP');
        expect(first.suggestions.map((s) => s.transactionId), [
          match.id,
          sameAmount.id,
          sameName.id,
        ]);
        final best = first.suggestions.first;
        expect(best.amountMatches, isTrue);
        expect(best.nameMatches, isTrue);
        expect(best.daysApart, 1);
        expect(best.label, 'TESCO STORES 2041');
        expect(best.amountMinor, -2450);
        expect(best.currencyCode, 'GBP');

        await documents.link(
          book.session,
          personalId,
          scan.id,
          transactionId: match.id,
          suggested: true,
        );
        final second = await documents.suggest(
          book.session,
          personalId,
          scan.id,
        );
        expect(reads, 1);
        expect(second.suggestions.map((s) => s.transactionId), [
          sameAmount.id,
          sameName.id,
        ]);
        final links = await documents.listLinks(
          book.session,
          personalId,
          scan.id,
        );
        expect(links.single.suggested, isTrue);
      },
    );

    test(
      'a document that cannot be read suggests nothing and is not read again',
      () async {
        final scan = await keep(_scannedPdf());
        await spend(card, 2450, DateTime.now().toUtc());
        var reads = 0;
        DocumentService.debugReader =
            (bytes, {required mimeType, baseCurrencyCode}) async {
              reads++;
              throw const ReceiptExtractionException('unreadable');
            };
        final reading = await documents.suggest(
          book.session,
          personalId,
          scan.id,
        );
        expect(reading.suggestions, isEmpty);
        expect(reading.totalMinor, isNull);
        await documents.suggest(book.session, personalId, scan.id);
        expect(reads, 1);
      },
    );

    test('an undated total looks back over recent spending', () async {
      final scan = await keep(_scannedPdf());
      final today = DateTime.now().toUtc();
      final recent = await spend(
        card,
        1299,
        DateTime.utc(today.year, today.month, today.day).subtract(
          const Duration(days: 20),
        ),
      );
      DocumentService.debugReader = (
        bytes, {
        required mimeType,
        baseCurrencyCode,
      }) async => reading(total: 1299);
      final found = await documents.suggest(book.session, personalId, scan.id);
      expect(found.suggestions.single.transactionId, recent.id);
      expect(found.suggestions.single.daysApart, isNull);
    });

    test('deleting a document removes its file and its links', () async {
      final scan = await keep(_scannedPdf());
      await documents.link(
        book.session,
        personalId,
        scan.id,
        accountId: card.id,
      );
      final stored = (await ReceiptAttachment.db.findById(
        server.session,
        scan.id,
      ))!;
      await documents.delete(book.session, personalId, scan.id);
      expect(await endpoint.listInbox(book.session, personalId), isEmpty);
      expect(
        await DocumentLink.db.count(
          server.session,
          where: (t) => t.documentId.equals(scan.id),
        ),
        0,
      );
      expect(
        await server.session.storage.fileExists(
          storageId: 'private',
          path: 'receipts/$personalId/${stored.id}',
        ),
        isFalse,
      );
      await expectLater(
        endpoint.getInboxDownload(book.session, personalId, scan.id),
        throwsA(isA<NotFoundException>()),
      );
    });
  });
}

String _uploadUrl(ReceiptUpload receipt) {
  final descriptor =
      jsonDecode(receipt.uploadDescription) as Map<String, Object?>;
  expect(descriptor['type'], 'binary');
  return descriptor['url']! as String;
}

Future<
  ({
    int status,
    Uint8List bytes,
    String? contentType,
    String? contentDisposition,
  })
>
_binary(PgTestServer server, String signedUrl, {Uint8List? bytes}) async {
  final client = HttpClient();
  try {
    final url = Uri.parse(signedUrl)
        .replace(host: '127.0.0.1', port: server.session.server.port);
    final request = await client.openUrl(bytes == null ? 'GET' : 'POST', url);
    if (bytes != null) {
      request.headers.contentType = ContentType.binary;
      request
        ..contentLength = bytes.length
        ..add(bytes);
    }
    final response = await request.close();
    final result = await response.fold(
      BytesBuilder(),
      (output, chunk) => output..add(chunk),
    );
    return (
      status: response.statusCode,
      bytes: result.takeBytes(),
      contentType: response.headers.contentType?.mimeType,
      contentDisposition: response.headers.value('content-disposition'),
    );
  } finally {
    client.close();
  }
}

img.Image _receiptImage() {
  final image = img.Image(width: 500, height: 400);
  img.fill(image, color: img.ColorRgb8(255, 255, 255));
  img.drawString(
    image,
    'Total: GBP 24.00',
    font: img.arial48,
    x: 20,
    y: 50,
    color: img.ColorRgb8(0, 0, 0),
  );
  return image;
}

Uint8List _textPdf(List<String> lines) {
  final stream =
      'BT /F1 26 Tf 45 550 Td 36 TL ${lines.map((line) => '($line) Tj T*').join(' ')} ET';
  return _pdf([
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 600] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>',
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    '<< /Length ${stream.length} >>\nstream\n$stream\nendstream',
  ]);
}

Uint8List _phonePhoto() {
  // A 12-megapixel camera frame with a receipt on a high-detail background.
  final image = img.Image(width: 1800, height: 2400);
  img.fill(image, color: img.ColorRgb8(255, 255, 255));
  var state = 1;
  final background = image.getRange(0, 2000, image.width, 400);
  while (background.moveNext()) {
    state = (state * 1664525 + 1013904223) & 0xffffffff;
    background.current.setRgb(state >> 24, state >> 16 & 255, state >> 8 & 255);
  }
  // A white paper margin keeps the high-detail background from touching the
  // printed total, as a real photo of paper would.
  final paper = img.Image(width: 1480, height: 1180);
  img.fill(paper, color: img.ColorRgb8(255, 255, 255));
  img.compositeImage(
    paper,
    img.copyResize(_receiptImage(), width: 1400),
    dstX: 40,
    dstY: 40,
  );
  img.compositeImage(image, paper, dstX: 60, dstY: 120);
  final jpeg = img.encodeJpg(image, quality: 75);
  expect(jpeg.length, inInclusiveRange(524289, 2 * 1024 * 1024));
  return jpeg;
}

/// A photo above the 2 MB shrink threshold, small enough to keep the rollback
/// test quick.
Uint8List _retriablePhoto() {
  final image = img.Image(width: 2400, height: 1800);
  var state = 1;
  for (final pixel in image) {
    state = (state * 1664525 + 1013904223) & 0xffffffff;
    final red = ((state >> 24) & 49) - 24;
    final green = ((state >> 16) & 49) - 24;
    final blue = ((state >> 8) & 49) - 24;
    pixel.setRgb(
      (160 + red).clamp(0, 255),
      (150 + green).clamp(0, 255),
      (140 + blue).clamp(0, 255),
    );
  }
  img.compositeImage(
    image,
    img.copyResize(_receiptImage(), width: 1400),
    dstX: 100,
    dstY: 100,
  );
  return img.encodeJpg(image, quality: 96);
}

/// A 12-megapixel photo with enough camera-like texture to land in the
/// 5 to 8 MB range that ordinary phones produce.
Uint8List _largePhonePhoto() {
  final image = img.Image(width: 3024, height: 4032);
  var state = 1;
  for (final pixel in image) {
    state = (state * 1664525 + 1013904223) & 0xffffffff;
    final red = ((state >> 24) & 25) - 12;
    final green = ((state >> 16) & 25) - 12;
    final blue = ((state >> 8) & 25) - 12;
    pixel.setRgb(
      (160 + red).clamp(0, 255),
      (150 + green).clamp(0, 255),
      (140 + blue).clamp(0, 255),
    );
  }
  img.compositeImage(
    image,
    img.copyResize(_receiptImage(), width: 2000),
    dstX: 120,
    dstY: 240,
  );
  return img.encodeJpg(image, quality: 92);
}

/// A wide, noisy PNG that is too large to keep as a PNG duplicate.
Uint8List _largePngPhoto() {
  final image = img.Image(width: 3000, height: 2000);
  var state = 1;
  for (final pixel in image) {
    state = (state * 1664525 + 1013904223) & 0xffffffff;
    final red = ((state >> 24) & 9) - 4;
    final green = ((state >> 16) & 9) - 4;
    final blue = ((state >> 8) & 9) - 4;
    pixel.setRgb(
      (160 + red).clamp(0, 255),
      (150 + green).clamp(0, 255),
      (140 + blue).clamp(0, 255),
    );
  }
  return img.encodePng(image);
}

Uint8List _scannedPdf() => _scannedPdfOf(
  img.encodeJpg(_receiptImage()),
  width: 500,
  height: 400,
);

/// A source PDF large enough to prove that PDFs are never re-encoded.
Uint8List _largeScannedPdf() {
  final jpeg = _largePhonePhoto();
  return _scannedPdfOf(jpeg, width: 3024, height: 4032);
}

Uint8List _scannedPdfOf(
  Uint8List jpeg, {
  required int width,
  required int height,
}) {
  const draw = 'q 500 0 0 400 0 0 cm /Scan Do Q';
  return _pdf([
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 500 400] /Resources << /XObject << /Scan 4 0 R >> >> /Contents 5 0 R >>',
    '<< /Type /XObject /Subtype /Image /Width $width /Height $height /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${jpeg.length} >>\nstream\n${latin1.decode(jpeg)}\nendstream',
    '<< /Length ${draw.length} >>\nstream\n$draw\nendstream',
  ]);
}

Uint8List _pdf(List<String> objects) {
  final pdf = StringBuffer('%PDF-1.4\n');
  final positions = <int>[];
  for (final (index, object) in objects.indexed) {
    positions.add(pdf.length);
    pdf.write('${index + 1} 0 obj\n$object\nendobj\n');
  }
  final offset = pdf.length;
  pdf.write('xref\n0 ${objects.length + 1}\n0000000000 65535 f \n');
  for (final position in positions) {
    pdf.write('${position.toString().padLeft(10, '0')} 00000 n \n');
  }
  pdf.write(
    'trailer\n<< /Root 1 0 R /Size ${objects.length + 1} >>\nstartxref\n$offset\n%%EOF\n',
  );
  return latin1.encode(pdf.toString());
}
