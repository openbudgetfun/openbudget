import 'dart:typed_data';

const receiptMediaTypes = {'image/jpeg', 'image/png', 'application/pdf'};

/// Checks the file framing independently of the picker claim and the OCR result.
bool isReceiptMedia(Uint8List bytes, String mimeType) {
  bool at(int offset, List<int> signature) {
    if (offset < 0 || offset + signature.length > bytes.length) return false;
    for (var i = 0; i < signature.length; i++) {
      if (bytes[offset + i] != signature[i]) return false;
    }
    return true;
  }

  return switch (mimeType) {
    'image/jpeg' =>
      bytes.length > 10 &&
          at(0, [0xff, 0xd8, 0xff]) &&
          at(bytes.length - 2, [0xff, 0xd9]),
    'image/png' =>
      bytes.length > 45 &&
          at(0, [137, 80, 78, 71, 13, 10, 26, 10]) &&
          at(8, [0, 0, 0, 13, 73, 72, 68, 82]) &&
          at(bytes.length - 12, [0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130]),
    'image/webp' =>
      bytes.length > 30 &&
          at(0, [82, 73, 70, 70]) &&
          at(8, [87, 69, 66, 80]) &&
          (at(12, [86, 80, 56, 32]) ||
              at(12, [86, 80, 56, 76]) ||
              at(12, [86, 80, 56, 88])),
    'application/pdf' =>
      bytes.length > 16 &&
          at(0, [37, 80, 68, 70, 45]) &&
          String.fromCharCodes(
            bytes.skip(bytes.length > 1024 ? bytes.length - 1024 : 0),
          ).trimRight().endsWith('%%EOF'),
    _ => false,
  };
}
