import 'dart:typed_data';

import 'package:image/image.dart' as img;
import 'package:openbudget_server/src/receipts/receipt_image.dart';
import 'package:openbudget_server/src/receipts/receipt_media.dart';
import 'package:test/test.dart';

void main() {
  test('recognises durable WebP framing', () {
    final webp = img.encodeWebP(_photo(width: 1200, height: 800));
    expect(isReceiptMedia(webp, 'image/webp'), isTrue);
    expect(
      isReceiptMedia(Uint8List.sublistView(webp, 0, 20), 'image/webp'),
      isFalse,
    );
  });

  test('keeps a small photo exactly', () async {
    final bytes = img.encodeJpg(_photo(width: 1200, height: 800));
    expect(await optimizeReceiptImage(bytes, 'image/jpeg'), isNull);
  });

  test('shrinks a 12 megapixel photo to a durable WebP', () async {
    final bytes = img.encodeJpg(
      _photo(width: 3024, height: 4032, amplitude: 16),
      quality: 92,
    );
    expect(bytes.length, greaterThan(2 * 1024 * 1024));

    final optimized = await optimizeReceiptImage(bytes, 'image/jpeg');
    expect(optimized, isNotNull);
    expect(optimized!.format, ReceiptImageFormat.webp);
    expect(optimized.format.mimeType, 'image/webp');
    expect(optimized.bytes.length, lessThan(bytes.length));
    expect(optimized.width, lessThanOrEqualTo(durableReceiptImageSide));
    expect(optimized.height, lessThanOrEqualTo(durableReceiptImageSide));
    expect(
      optimized.width * optimized.height,
      lessThanOrEqualTo(durableReceiptImagePixels),
    );
    expect(receiptImageSize(optimized.bytes, 'image/webp'), (
      width: optimized.width,
      height: optimized.height,
    ));
    final decoded = img.decodeWebP(optimized.bytes)!;
    expect(decoded.width, optimized.width);
    expect(decoded.height, optimized.height);
  });

  test('can still write the JPEG candidate for comparison', () async {
    final bytes = img.encodeJpg(
      _photo(width: 3024, height: 4032, amplitude: 16),
      quality: 92,
    );
    final optimized = await optimizeReceiptImage(
      bytes,
      'image/jpeg',
      format: ReceiptImageFormat.jpeg,
      quality: 82,
    );

    expect(optimized, isNotNull);
    expect(optimized!.format, ReceiptImageFormat.jpeg);
    expect(img.decodeJpg(optimized.bytes), isNotNull);
  });

  test('bakes the EXIF orientation into the pixels', () async {
    final image = _photo(width: 4000, height: 3000, amplitude: 4);
    image.exif.imageIfd.orientation = 6;
    final optimized = await optimizeReceiptImage(
      img.encodeJpg(image, quality: 92),
      'image/jpeg',
    );

    expect(optimized, isNotNull);
    expect(optimized!.height, greaterThan(optimized.width));
    expect(optimized.height, durableReceiptImageSide);
    expect(optimized.width, lessThan(optimized.height));
    expect(img.decodeWebP(optimized.bytes), isNotNull);
  });

  test('flattens a transparent PNG onto white before saving', () async {
    final image = img.Image(width: 3000, height: 1800, numChannels: 4);
    img.fill(image, color: img.ColorRgba8(0, 0, 0, 0));
    img.drawString(
      image,
      'TOTAL 12.00',
      font: img.arial48,
      x: 100,
      y: 200,
      color: img.ColorRgba8(0, 0, 0, 255),
    );

    final optimized = await optimizeReceiptImage(
      img.encodePng(image),
      'image/png',
    );
    expect(optimized, isNotNull);

    final decoded = img.decodeWebP(optimized!.bytes)!;
    final corner = decoded.getPixel(0, 0);
    expect(corner.r, greaterThan(245));
    expect(corner.g, greaterThan(245));
    expect(corner.b, greaterThan(245));
  });

  test('decodes a durable WebP to a transient PNG for OCR', () async {
    final optimized = await optimizeReceiptImage(
      img.encodeJpg(
        _photo(width: 3024, height: 4032, amplitude: 16),
        quality: 92,
      ),
      'image/jpeg',
    );

    final png = await receiptImageForReader(
      optimized!.bytes,
      'image/webp',
    );
    expect(receiptImageSize(png, 'image/png'), (
      width: optimized.width,
      height: optimized.height,
    ));
    final decoded = img.decodePng(png)!;
    expect(decoded.width, optimized.width);
    expect(decoded.height, optimized.height);
  });

  test('returns JPEG and PNG bytes unchanged to a reader', () async {
    final bytes = img.encodePng(_photo(width: 1200, height: 800));
    expect(await receiptImageForReader(bytes, 'image/png'), bytes);
  });

  test('rejects malformed and oversized images', () async {
    await expectLater(
      optimizeReceiptImage(Uint8List.fromList([1, 2, 3]), 'image/jpeg'),
      throwsA(isA<ReceiptImageException>()),
    );
    await expectLater(
      optimizeReceiptImage(
        _pngHeader(width: 8000, height: 7000),
        'image/png',
      ),
      throwsA(isA<ReceiptImageException>()),
    );
    await expectLater(
      receiptImageForReader(
        Uint8List.fromList([1, 2, 3]),
        'image/webp',
      ),
      throwsA(isA<ReceiptImageException>()),
    );
  });
}

img.Image _photo({
  required int width,
  required int height,
  int amplitude = 0,
}) {
  final image = img.Image(width: width, height: height);
  img.fill(image, color: img.ColorRgb8(252, 250, 244));
  if (amplitude > 0) {
    var state = 1;
    for (final pixel in image) {
      state = (state * 1664525 + 1013904223) & 0xffffffff;
      final delta = ((state >> 24) & (amplitude * 2 + 1)) - amplitude;
      pixel.setRgb(
        (252 + delta).clamp(0, 255),
        (250 + delta).clamp(0, 255),
        (244 + delta).clamp(0, 255),
      );
    }
  }
  img.drawString(
    image,
    'TOTAL 12.00',
    font: img.arial48,
    x: 80,
    y: 80,
    color: img.ColorRgb8(0, 0, 0),
  );
  return image;
}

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
