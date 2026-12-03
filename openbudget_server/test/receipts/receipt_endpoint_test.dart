import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:image/image.dart' as img;
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/accounts/account_service.dart';
import 'package:openbudget_server/src/entities/entity_realtime_notifier.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/receipts/receipt_endpoint.dart';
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
    final descriptor =
        jsonDecode(receipt.uploadDescription) as Map<String, dynamic>;
    expect(descriptor['type'], 'binary');
    final response = await _binary(
      server,
      descriptor['url'] as String,
      bytes: bytes,
    );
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
}

Future<({int status, Uint8List bytes, String? contentDisposition})> _binary(
  PgTestServer server,
  String signedUrl, {
  Uint8List? bytes,
}) async {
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
  final image = img.Image(width: 3024, height: 4032);
  img.fill(image, color: img.ColorRgb8(255, 255, 255));
  var state = 1;
  final background = image.getRange(2360, 0, 664, image.height);
  while (background.moveNext()) {
    state = (state * 1664525 + 1013904223) & 0xffffffff;
    background.current.setRgb(state >> 24, state >> 16 & 255, state >> 8 & 255);
  }
  img.compositeImage(
    image,
    img.copyResize(_receiptImage(), width: 2000),
    dstX: 120,
    dstY: 240,
  );
  final jpeg = img.encodeJpg(image, quality: 75);
  expect(jpeg.length, inInclusiveRange(524289, 4 * 1024 * 1024));
  return jpeg;
}

Uint8List _scannedPdf() {
  final image = _receiptImage();
  final jpeg = img.encodeJpg(image);
  const draw = 'q 500 0 0 400 0 0 cm /Scan Do Q';
  return _pdf([
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 500 400] /Resources << /XObject << /Scan 4 0 R >> >> /Contents 5 0 R >>',
    '<< /Type /XObject /Subtype /Image /Width ${image.width} /Height ${image.height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${jpeg.length} >>\nstream\n${latin1.decode(jpeg)}\nendstream',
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
