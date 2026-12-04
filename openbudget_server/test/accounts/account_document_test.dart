import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/accounts/account_endpoint.dart';
import 'package:openbudget_server/src/accounts/account_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:serverpod/serverpod.dart';
import 'package:test/test.dart';

import '../support/budget_test_book.dart';
import '../support/pg_test_server.dart';

/// Agreements and other originals kept with an account, in a budget that
/// has no books.
void main() {
  late PgTestServer server;
  late BudgetTestBook book;
  late AccountEndpoint endpoint;
  late Account loan;

  setUpAll(() async {
    server = await PgTestServer.start();
  });
  tearDownAll(() async => server.stop());

  setUp(() async {
    AccountService.debugPublisher = _ignore;
    book = await BudgetTestBook.create(server.anonymousSession());
    endpoint = AccountEndpoint();
    loan = await book.addAccount(
      name: 'Golf PCP',
      kind: AccountKind.loan,
      onBudget: false,
    );
  });
  tearDown(AccountService.resetForTests);

  Future<AccountDocumentUpload> stage(
    Uint8List bytes, {
    String name = 'Agreement.pdf',
    String mime = 'application/pdf',
    int? announced,
  }) async {
    final upload = await endpoint.beginDocumentUpload(
      book.session,
      loan.id!,
      name,
      mime,
      announced ?? bytes.length,
    );
    final descriptor =
        jsonDecode(upload.uploadDescription) as Map<String, dynamic>;
    expect(descriptor['type'], 'binary');
    final response = await _binary(
      server,
      descriptor['url'] as String,
      bytes: bytes,
    );
    expect(response.status, 200, reason: utf8.decode(response.bytes));
    return upload;
  }

  test('an agreement is kept, listed, downloaded whole and deleted', () async {
    final bytes = _pdf('Hire purchase agreement regulated by the CCA 1974');
    final upload = await stage(bytes);

    expect(await endpoint.listDocuments(book.session, loan.id!), isEmpty);
    await expectLater(
      endpoint.getDocumentDownload(book.session, upload.documentId),
      throwsA(isA<NotFoundException>()),
    );

    final kept = await endpoint.keepDocument(book.session, upload.documentId);
    expect(kept.fileName, 'Agreement.pdf');
    expect(kept.accountId, loan.id);
    expect(kept.sizeBytes, bytes.length);
    final again = await endpoint.keepDocument(book.session, upload.documentId);
    expect(again.id, kept.id);

    final listed = await endpoint.listDocuments(book.session, loan.id!);
    expect(listed.map((document) => document.id), [kept.id]);
    final row = await AccountDocument.db.findById(book.session, kept.id);
    expect(row!.digest, hasLength(64));
    expect(row.expiresAt, isNull);

    final url = await endpoint.getDocumentDownload(book.session, kept.id);
    final download = await _binary(server, url);
    expect(download.status, 200);
    expect(download.bytes, bytes);

    await endpoint.deleteDocument(book.session, kept.id);
    expect(await endpoint.listDocuments(book.session, loan.id!), isEmpty);
    expect(await AccountDocument.db.findById(book.session, kept.id), isNull);
  });

  test('a file that is not what it claims is never kept', () async {
    final upload = await stage(
      Uint8List.fromList(utf8.encode('not really a pdf, just text')),
    );
    await expectLater(
      endpoint.keepDocument(book.session, upload.documentId),
      throwsA(isA<ValidationException>()),
    );
    expect(await endpoint.listDocuments(book.session, loan.id!), isEmpty);
  });

  test('names, types and sizes are checked before any upload', () async {
    Future<void> rejects(String name, String mime, int size) => expectLater(
      endpoint.beginDocumentUpload(book.session, loan.id!, name, mime, size),
      throwsA(isA<ValidationException>()),
    );
    await rejects('', 'application/pdf', 10);
    await rejects('a/b.pdf', 'application/pdf', 10);
    await rejects('Agreement.docx', 'application/msword', 10);
    await rejects('Agreement.pdf', 'application/pdf', 0);
    await rejects('Agreement.pdf', 'application/pdf', 4 * 1024 * 1024 + 1);
  });

  test('another person cannot reach the documents', () async {
    final upload = await stage(_pdf('Agreement'));
    final kept = await endpoint.keepDocument(book.session, upload.documentId);

    final stranger = await BudgetTestBook.create(server.anonymousSession());
    await expectLater(
      endpoint.listDocuments(stranger.session, loan.id!),
      throwsA(anything),
    );
    await expectLater(
      endpoint.getDocumentDownload(stranger.session, kept.id),
      throwsA(anything),
    );
    await expectLater(
      endpoint.deleteDocument(stranger.session, kept.id),
      throwsA(anything),
    );
    expect(await endpoint.listDocuments(book.session, loan.id!), hasLength(1));
  });

  test('deleting the account deletes its documents', () async {
    final upload = await stage(_pdf('Agreement'));
    final kept = await endpoint.keepDocument(book.session, upload.documentId);
    await endpoint.delete(book.session, loan.id!);
    expect(await AccountDocument.db.findById(book.session, kept.id), isNull);
  });
}

Future<void> _ignore(
  Session session,
  UuidValue entityId,
  ChangeScope scope, {
  int? month,
  UuidValue? accountId,
}) async {}

Future<({int status, Uint8List bytes})> _binary(
  PgTestServer server,
  String signedUrl, {
  Uint8List? bytes,
}) async {
  final client = HttpClient();
  try {
    final url = Uri.parse(
      signedUrl,
    ).replace(host: '127.0.0.1', port: server.session.server.port);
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
    return (status: response.statusCode, bytes: result.takeBytes());
  } finally {
    client.close();
  }
}

Uint8List _pdf(String line) {
  final stream = 'BT /F1 20 Tf 40 500 Td ($line) Tj ET';
  final objects = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Count 1 /Kids [3 0 R] >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 600] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>',
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    '<< /Length ${stream.length} >>\nstream\n$stream\nendstream',
  ];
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
