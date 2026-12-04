import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

/// The largest receipt a client may stage. Phone cameras commonly produce
/// 5 to 8 MB originals, so the old 4 MB limit rejected ordinary photos.
const int maxReceiptBytes = 12 * 1024 * 1024;

/// The largest image the server will decode before shrinking it. This is a
/// safety bound, not a promise that every phone photo is readable.
const int maxReceiptImagePixels = 50000000;
const int maxReceiptImageSide = 12000;

/// The durable receipt photo: a long edge of 2400 px keeps ordinary and
/// dense receipt text readable at portrait sizes without keeping a 12 MP
/// camera frame forever.
const int durableReceiptImageSide = 2400;
const int durableReceiptImagePixels = 6000000;
const int durableReceiptImageQuality = 82;

/// One normalised JPEG ready to replace the uploaded original.
final class OptimizedReceiptImage {
  const OptimizedReceiptImage({
    required this.bytes,
    required this.width,
    required this.height,
  });

  final Uint8List bytes;
  final int width;
  final int height;
}

/// The image could not be decoded or normalised.
final class ReceiptImageException implements Exception {
  const ReceiptImageException(this.message);

  final String message;

  @override
  String toString() => message;
}

const int _maxStderrBytes = 16 * 1024;
const int _maxOutputBytes = 6 * 1024 * 1024;
const _timeLimit = Duration(seconds: 20);

/// Reads a PNG or JPEG header without decoding the image.
({int width, int height})? receiptImageSize(
  Uint8List bytes,
  String mimeType,
) => switch (mimeType) {
  'image/png' => _pngSize(bytes),
  'image/jpeg' => _jpegSize(bytes),
  _ => null,
};

/// Shrinks one receipt photo when it is large enough to matter.
///
/// libvips auto-rotates from the EXIF orientation, applies the camera's
/// orientation to the pixels, and strips metadata. A null result means the
/// uploaded bytes are already small enough and must be kept exactly as they
/// arrived. That is the path for prior originals and small scans.
///
/// [side] and [quality] are overridable for the transient copy handed to OCR;
/// durable saves use the defaults.
Future<OptimizedReceiptImage?> optimizeReceiptImage(
  Uint8List bytes,
  String mimeType, {
  int side = durableReceiptImageSide,
  int quality = durableReceiptImageQuality,
}) async {
  if (mimeType != 'image/jpeg' && mimeType != 'image/png') return null;

  final size = receiptImageSize(bytes, mimeType);
  if (size == null || size.width < 1 || size.height < 1) {
    throw ReceiptImageException(
      'The ${mimeType == 'image/png' ? 'PNG' : 'JPEG'} receipt is malformed.',
    );
  }
  if (size.width > maxReceiptImageSide ||
      size.height > maxReceiptImageSide ||
      size.width * size.height > maxReceiptImagePixels) {
    throw const ReceiptImageException(
      'Receipt image exceeds 50 megapixels or 12,000 pixels on one side.',
    );
  }

  final maxPixels = side * side;
  final needsShrinking =
      bytes.length > 2 * 1024 * 1024 ||
      size.width > side ||
      size.height > side ||
      size.width * size.height > maxPixels;
  if (!needsShrinking) return null;

  final directory = await Directory.systemTemp.createTemp('receipt-image-');

  try {
    final extension = mimeType == 'image/png' ? 'png' : 'jpg';
    final input = File('${directory.path}/input.$extension');
    await input.writeAsBytes(bytes, flush: true);
    final scaled = File('${directory.path}/scaled.v');
    final output = File('${directory.path}/output.jpg');

    await _runVips([
      'thumbnail',
      input.path,
      scaled.path,
      '$side',
      '--height',
      '$side',
      '--size',
      'down',
    ]);
    await _runVips([
      'jpegsave',
      scaled.path,
      output.path,
      '--Q=$quality',
      '--keep=none',
      '--optimize-coding',
      '--background=255 255 255',
    ]);

    if (await output.length() > _maxOutputBytes) {
      throw const ReceiptImageException(
        'The prepared receipt photo is unexpectedly large.',
      );
    }

    final normalized = await output.readAsBytes();
    if (normalized.length >= bytes.length) return null;

    final normalizedSize = receiptImageSize(normalized, 'image/jpeg');
    if (normalizedSize == null ||
        normalizedSize.width > side ||
        normalizedSize.height > side ||
        normalizedSize.width * normalizedSize.height > maxPixels) {
      throw const ReceiptImageException(
        'The prepared receipt photo has unexpected dimensions.',
      );
    }

    return OptimizedReceiptImage(
      bytes: normalized,
      width: normalizedSize.width,
      height: normalizedSize.height,
    );
  } finally {
    await directory.delete(recursive: true);
  }
}

/// Runs one libvips worker with a single thread, capped caches and one
/// deadline shared by the whole normalisation.
Future<void> _runVips(List<String> arguments) async {
  final Process process;
  try {
    process = await Process.start(
      'vips',
      [
        '--vips-concurrency=1',
        '--vips-cache-max-memory=134217728',
        '--vips-disc-threshold=67108864',
        ...arguments,
      ],
      environment: {'LC_ALL': 'C'},
    );
  } on ProcessException {
    throw const ReceiptImageException(
      'Receipt photo preparation is unavailable. Check the server installation of vips.',
    );
  }

  final errors = BytesBuilder(copy: false);

  try {
    await Future.wait<void>([
      _collect(process.stdout),
      _collect(process.stderr, errors),
      process.stdin.close().then<void>((_) {}),
      process.exitCode.then<void>((_) {}),
    ], eagerError: true).timeout(_timeLimit);
  } on TimeoutException {
    process.kill(ProcessSignal.sigkill);
    await process.exitCode;
    throw const ReceiptImageException(
      'Preparing the receipt photo timed out. Try a smaller photo.',
    );
  } on ReceiptImageException {
    process.kill(ProcessSignal.sigkill);
    await process.exitCode;
    rethrow;
  }

  if (await process.exitCode != 0) {
    throw const ReceiptImageException(
      'Could not prepare this receipt photo. Try a different JPEG or PNG.',
    );
  }
}

/// Drains a pipe so the child cannot block on a full buffer.
Future<void> _collect(Stream<List<int>> stream, [BytesBuilder? keep]) async {
  await for (final chunk in stream) {
    if (keep != null && keep.length + chunk.length > _maxStderrBytes) {
      throw const ReceiptImageException(
        'Could not prepare this receipt photo. Try a different JPEG or PNG.',
      );
    }
    keep?.add(chunk);
  }
}

/// Reads the PNG signature and mandatory initial IHDR chunk.
({int width, int height})? _pngSize(Uint8List bytes) {
  if (bytes.length < 33) return null;

  final data = ByteData.sublistView(bytes);

  if (data.getUint32(0) != 0x89504e47 ||
      data.getUint32(4) != 0x0d0a1a0a ||
      data.getUint32(8) != 13 ||
      data.getUint32(12) != 0x49484452) {
    return null;
  }

  return (width: data.getUint32(16), height: data.getUint32(20));
}

/// Searches the JPEG header segments for a Start of Frame marker.
({int width, int height})? _jpegSize(Uint8List bytes) {
  if (bytes.length < 4 || bytes[0] != 0xff || bytes[1] != 0xd8) return null;

  final data = ByteData.sublistView(bytes);
  var offset = 2;

  while (offset < bytes.length && bytes[offset++] == 0xff) {
    while (offset < bytes.length && bytes[offset] == 0xff) {
      offset++;
    }

    if (offset + 2 >= bytes.length) return null;

    final marker = bytes[offset++];
    final length = data.getUint16(offset);

    if (marker == 0xda || length < 2 || offset + length > bytes.length) {
      return null;
    }

    if (marker >= 0xc0 &&
        marker <= 0xcf &&
        marker != 0xc4 &&
        marker != 0xc8 &&
        marker != 0xcc) {
      if (length < 8) return null;

      return (
        width: data.getUint16(offset + 5),
        height: data.getUint16(offset + 3),
      );
    }

    offset += length;
  }

  return null;
}
