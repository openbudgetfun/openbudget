import 'dart:convert';
import 'dart:typed_data';

import 'package:image/image.dart' as img;
import 'package:openbudget_server/src/receipts/receipt_extractor.dart';
import 'package:test/test.dart';

void main() {
  group('receipt recognition', () {
    test('reads a PNG receipt with explicit net and VAT', () async {
      final receipt = await extractReceipt(
        img.encodePng(
          _picture([
            'Linden Market',
            'Date: 2026-11-29',
            'Paper notebook',
            'Net: GBP 41.25',
            'VAT: GBP 8.25',
            'Total: GBP 49.50',
          ]),
        ),
        mimeType: 'image/png',
        baseCurrencyCode: 'EUR',
      );

      expect(receipt.supplier, 'Linden Market');
      expect(receipt.date, '2026-11-29');
      expect(receipt.currencyCode, 'GBP');
      expect(receipt.netMinor, 4125);
      expect(receipt.taxMinor, 825);
      expect(receipt.totalMinor, 4950);
      expect(receipt.lines, contains('Paper notebook'));
      expect(receipt.rawText, contains('Paper notebook\n'));
    });

    test('reads JPEG and keeps explicitly printed zero tax', () async {
      final receipt = await extractReceipt(
        img.encodeJpg(
          _picture([
            'Beacon Books',
            'Date: 29 November 2026',
            'Net: CAD 18.00',
            'VAT: CAD 0.00',
            'Total: CAD 18.00',
          ]),
        ),
        mimeType: 'image/jpeg',
        baseCurrencyCode: 'GBP',
      );

      expect(receipt.supplier, 'Beacon Books');
      expect(receipt.date, '2026-11-29');
      expect(receipt.currencyCode, 'CAD');
      expect(receipt.netMinor, 1800);
      expect(receipt.taxMinor, 0);
      expect(receipt.totalMinor, 1800);
    });

    test('reads a durable WebP through a transient PNG', () async {
      final receipt = await extractReceipt(
        img.encodeWebP(
          _picture([
            'Juniper Market',
            'Date: 2026-12-01',
            'Net: GBP 20.00',
            'Total: GBP 24.00',
          ]),
        ),
        mimeType: 'image/webp',
        baseCurrencyCode: 'GBP',
      );

      expect(receipt.supplier, 'Juniper Market');
      expect(receipt.date, '2026-12-01');
      expect(receipt.currencyCode, 'GBP');
      expect(receipt.netMinor, 2000);
      expect(receipt.totalMinor, 2400);
    });

    test('reads text-layer PDF pages in document order', () async {
      final receipt = await _extractPdf(
        _pdf([
          ['Merchant: Alder Supplies', 'Date: 13/11/2026', 'Map and compass'],
          ['Subtotal: EUR 28,40', 'VAT (10%): EUR 2,84', 'Total: EUR 31,24'],
        ]),
      );

      expect(receipt.supplier, 'Alder Supplies');
      expect(receipt.date, '2026-11-13');
      expect(receipt.currencyCode, 'EUR');
      expect(receipt.netMinor, 2840);
      expect(receipt.taxMinor, 284);
      expect(receipt.totalMinor, 3124);
      expect(
        receipt.lines,
        containsAllInOrder(['Map and compass', 'Total: EUR 31,24']),
      );
      expect(
        receipt.rawText.split('\f').where((page) => page.trim().isNotEmpty),
        hasLength(2),
      );
    });

    test('OCRs a scanned page after a searchable PDF page', () async {
      final receipt = await _extractPdf(
        _pdf(
          [
            ['Willow Cafe', 'Date: 2026-11-30', 'Lunch'],
          ],
          scans: [
            _picture(['Net: EUR 10.00', 'VAT: EUR 1.90', 'Total: EUR 11.90']),
          ],
        ),
      );

      expect(receipt.supplier, 'Willow Cafe');
      expect(receipt.date, '2026-11-30');
      expect(receipt.currencyCode, 'EUR');
      expect(receipt.netMinor, 1000);
      expect(receipt.taxMinor, 190);
      expect(receipt.totalMinor, 1190);
      expect(receipt.rawText.split('\f')[1], contains('Total: EUR 11.90'));
    });

    test('OCRs a PDF whose only page is a scan', () async {
      final receipt = await _extractPdf(
        _pdf(
          [],
          scans: [
            _picture(['Juniper Cafe', 'Date: 2026-11-28', 'Total: EUR 27.08']),
          ],
        ),
      );

      expect(receipt.supplier, 'Juniper Cafe');
      expect(receipt.date, '2026-11-28');
      expect(receipt.totalMinor, 2708);
      expect(receipt.taxMinor, isNull);
      expect(receipt.netMinor, isNull);
    });

    test('requires currency evidence and never infers absent fields', () async {
      final receipt = await _extractPdf(
        _pdf([
          ['RECEIPT', 'Total: 23.62', 'Tax rate: 20%'],
        ]),
      );

      expect(receipt.supplier, isNull);
      expect(receipt.date, isNull);
      expect(receipt.currencyCode, isNull);
      expect(receipt.totalMinor, isNull);
      expect(receipt.taxMinor, isNull);
      expect(receipt.netMinor, isNull);
      expect(receipt.rawText, contains('Total: 23.62'));
    });

    test(
      'uses the base currency only for a matching ambiguous symbol',
      () async {
        final bytes = _pdf([
          ['Alder Supplies', r'Total: $19.40'],
        ]);
        final matched = await _extractPdf(bytes, base: 'CAD');
        final unmatched = await _extractPdf(bytes);

        expect(matched.currencyCode, 'CAD');
        expect(matched.totalMinor, 1940);
        expect(unmatched.currencyCode, isNull);
        expect(unmatched.totalMinor, isNull);
      },
    );

    test('reads total paid with subtotal and VAT', () async {
      final receipt = await _extractPdf(
        _pdf([
          [
            'Paper Kite Cafe',
            'SUBTOTAL  20.00 GBP',
            'VAT 4.00 GBP',
            'TOTAL PAID  24.00 GBP',
          ],
        ]),
      );

      expect(receipt.currencyCode, 'GBP');
      expect(receipt.netMinor, 2000);
      expect(receipt.taxMinor, 400);
      expect(receipt.totalMinor, 2400);
    });

    test('withholds ambiguous dates, suppliers and differing totals', () async {
      final receipt = await _extractPdf(
        _pdf([
          [
            'Merchant: Alder Supplies',
            'Supplier: Birch Supplies',
            'Date: 02/03/2026',
            'VAT: 20%',
            'Total paid: GBP 13.00',
            'Amount due: GBP 15.00',
          ],
        ]),
      );

      expect(receipt.supplier, isNull);
      expect(receipt.date, isNull);
      expect(receipt.currencyCode, 'GBP');
      expect(receipt.taxMinor, isNull);
      expect(receipt.totalMinor, isNull);
    });

    test('withholds amounts when their printed currencies conflict', () async {
      final receipt = await _extractPdf(
        _pdf([
          ['Alder Supplies', 'Currency: GBP', 'Total: USD 20.00'],
        ]),
      );

      expect(receipt.currencyCode, isNull);
      expect(receipt.totalMinor, isNull);
    });

    test(
      'uses exact zero-, three-, and four-place currency precision',
      () async {
        final jpy = await _extractPdf(
          _pdf([
            ['Alder Supplies', 'Total: JPY 12,345', 'VAT: JPY 1.50'],
          ]),
        );
        final kwd = await _extractPdf(
          _pdf([
            ['Alder Supplies', 'Total: KWD 0.125', 'VAT: KWD 1.234'],
          ]),
        );
        final clf = await _extractPdf(
          _pdf([
            ['Alder Supplies', 'Total: CLF (1.234,5678)'],
          ]),
        );

        expect(jpy.totalMinor, 12345);
        expect(jpy.taxMinor, isNull);
        expect(kwd.totalMinor, 125);
        expect(kwd.taxMinor, isNull);
        expect(clf.totalMinor, -12345678);
      },
    );

    test('refuses to wrap overflow or normalize impossible dates', () async {
      final receipt = await _extractPdf(
        _pdf([
          [
            'Alder Supplies',
            'Date: 2026-02-29',
            'Total: EUR 92233720368547758.08',
          ],
        ]),
      );

      expect(receipt.date, isNull);
      expect(receipt.totalMinor, isNull);
    });

    test('rejects mismatched MIME types and malformed PDFs', () async {
      final pdf = _pdf([
        ['Alder Supplies'],
      ]);

      await expectLater(
        extractReceipt(pdf, mimeType: 'image/jpeg', baseCurrencyCode: 'GBP'),
        throwsA(_error(contains('malformed'))),
      );
      await expectLater(
        _extractPdf(ascii.encode('%PDF-1.4\nNot a document\n')),
        throwsA(_error(contains('valid, clearer copy'))),
      );
      await expectLater(
        extractReceipt(pdf, mimeType: 'image/gif', baseCurrencyCode: 'GBP'),
        throwsA(_error(contains('PNG, JPEG or PDF'))),
      );
    });

    test('reports blank images as unreadable', () async {
      await expectLater(
        extractReceipt(
          img.encodePng(_picture([])),
          mimeType: 'image/png',
          baseCurrencyCode: 'GBP',
        ),
        throwsA(_error(contains('No readable receipt text'))),
      );
    });

    test('rejects oversized native text output', () async {
      final longText = 'X' * 690;
      final lines = List.generate(400, (index) => '$index $longText');

      await expectLater(
        _extractPdf(_pdf([lines], textPageWidth: 12000, textPageHeight: 11000)),
        throwsA(_error(contains('output limit'))),
      );
    });

    test('checks byte, page and pixel limits', () async {
      await expectLater(
        _extractPdf(Uint8List(12 * 1024 * 1024 + 1)),
        throwsA(_error(contains('12 MiB'))),
      );

      await expectLater(
        _extractPdf(_pdf(List.generate(6, (_) => ['Receipt']))),
        throwsA(_error(contains('at most 5 pages'))),
      );

      // A header can claim more pixels than the decoder is allowed to unpack.
      await expectLater(
        extractReceipt(
          _pngHeader(width: 7200, height: 7200),
          mimeType: 'image/png',
          baseCurrencyCode: 'GBP',
        ),
        throwsA(_error(contains('50 megapixels'))),
      );
    });
  });
}

Matcher _error(Matcher message) => isA<ReceiptExtractionException>().having(
  (error) => error.message,
  'message',
  message,
);

Future<ReceiptExtraction> _extractPdf(Uint8List bytes, {String base = 'GBP'}) =>
    extractReceipt(bytes, mimeType: 'application/pdf', baseCurrencyCode: base);

/// A valid PNG signature and IHDR header, enough to reach the pixel cap
/// without encoding a 50-megapixel bitmap in a test.
Uint8List _pngHeader({required int width, required int height}) {
  final bytes = Uint8List(33)..setAll(0, [137, 80, 78, 71, 13, 10, 26, 10]);
  ByteData.sublistView(bytes)
    ..setUint32(8, 13)
    ..setUint32(12, 0x49484452)
    ..setUint32(16, width)
    ..setUint32(20, height)
    ..setUint8(24, 8)
    ..setUint8(25, 0);
  return bytes;
}

img.Image _picture(List<String> lines) {
  final image = img.fill(
    img.Image(width: 1100, height: 700),
    color: img.ColorRgb8(255, 255, 255),
  );

  for (final (index, line) in lines.indexed) {
    img.drawString(
      image,
      line,
      font: img.arial48,
      x: 55,
      y: 45 + index * 86,
      color: img.ColorRgb8(0, 0, 0),
    );
  }

  return image;
}

/// Produces real PDF text streams and JPEG-backed scanned pages in memory.
Uint8List _pdf(
  List<List<String>> textPages, {
  List<img.Image> scans = const [],
  int textPageWidth = 612,
  int textPageHeight = 792,
}) {
  final objects = <List<int>>[[], [], []];
  final pageIds = <int>[];

  int add(List<int> object) {
    objects.add(object);
    return objects.length;
  }

  int stream(String dictionary, List<int> body) => add([
    ...ascii.encode('<< $dictionary /Length ${body.length} >>\nstream\n'),
    ...body,
    ...ascii.encode('\nendstream'),
  ]);

  void page(String resources, int contents, {String box = '0 0 612 792'}) {
    pageIds.add(
      add(
        ascii.encode(
          '<< /Type /Page /Parent 2 0 R /MediaBox [$box] '
          '/Resources << $resources >> /Contents $contents 0 R >>',
        ),
      ),
    );
  }

  for (final lines in textPages) {
    final top = textPageHeight - 52;
    final commands = StringBuffer('BT /F1 16 Tf 50 $top Td 26 TL ');
    for (final line in lines) {
      final escaped = line
          .replaceAll(r'\', r'\\')
          .replaceAll('(', r'\(')
          .replaceAll(')', r'\)');
      commands.write('($escaped) Tj T* ');
    }
    commands.write('ET');
    page(
      '/Font << /F1 3 0 R >>',
      stream('', ascii.encode(commands.toString())),
      box: '0 0 $textPageWidth $textPageHeight',
    );
  }

  for (final scan in scans) {
    final jpg = stream(
      '/Type /XObject /Subtype /Image /Width ${scan.width} /Height ${scan.height} '
      '/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode',
      img.encodeJpg(scan, quality: 95),
    );
    page(
      '/XObject << /Scan $jpg 0 R >>',
      stream(
        '',
        ascii.encode('q ${scan.width} 0 0 ${scan.height} 0 0 cm /Scan Do Q'),
      ),
      box: '0 0 ${scan.width} ${scan.height}',
    );
  }

  final kids = pageIds.map((id) => '$id 0 R').join(' ');
  objects[0] = ascii.encode('<< /Type /Catalog /Pages 2 0 R >>');
  objects[1] = ascii.encode(
    '<< /Type /Pages /Kids [$kids] /Count ${pageIds.length} >>',
  );
  objects[2] = ascii.encode(
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
  );
  final pdf = BytesBuilder()..add(ascii.encode('%PDF-1.4\n'));
  final offsets = <int>[];

  for (final (index, object) in objects.indexed) {
    offsets.add(pdf.length);
    pdf
      ..add(ascii.encode('${index + 1} 0 obj\n'))
      ..add(object)
      ..add(ascii.encode('\nendobj\n'));
  }

  final xref = pdf.length;
  final table = StringBuffer(
    'xref\n0 ${objects.length + 1}\n0000000000 65535 f \n',
  );
  for (final offset in offsets) {
    table.writeln('${offset.toString().padLeft(10, '0')} 00000 n ');
  }
  table.write(
    'trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\n'
    'startxref\n$xref\n%%EOF\n',
  );
  pdf.add(ascii.encode(table.toString()));

  return pdf.takeBytes();
}
