import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:openbudget_core/openbudget_core.dart' show CurrencyCode;
import 'package:openbudget_server/src/receipts/receipt_image.dart';

/// Fields read from a receipt for human review. Null indicates missing or
/// ambiguous evidence. Amounts use the minor units of [currencyCode].
final class ReceiptExtraction {
  const ReceiptExtraction({
    required this.supplier,
    required this.date,
    required this.currencyCode,
    required this.netMinor,
    required this.taxMinor,
    required this.totalMinor,
    required this.lines,
    required this.rawText,
  });

  final String? supplier;

  /// The purchase date as an ISO civil date (YYYY-MM-DD).
  final String? date;
  final String? currencyCode;
  final int? netMinor;
  final int? taxMinor;
  final int? totalMinor;

  /// Nonblank text lines in reading order, including headings and totals.
  final List<String> lines;

  /// Unmodified recognized text with form feeds separating PDF pages.
  final String rawText;
}

/// A receipt could not be read. The message omits source text and file paths.
final class ReceiptExtractionException implements Exception {
  const ReceiptExtractionException(this.message);

  final String message;

  @override
  String toString() => message;
}

const int _maxInputBytes = maxReceiptBytes;
const int _maxImagePixels = maxReceiptImagePixels;
const int _maxImageSide = maxReceiptImageSide;
const _maxPdfPages = 5;
const _maxRasterSide = 2400;
const int _maxTextBytes = 256 * 1024;
const int _maxErrorBytes = 16 * 1024;
const _timeLimit = Duration(seconds: 25);
final _readableText = RegExp(r'[\p{L}\p{N}]', unicode: true);

/// Recognizes a PNG, JPEG, WebP or PDF receipt locally. [baseCurrencyCode] can
/// resolve a matching ambiguous currency symbol when one is printed.
Future<ReceiptExtraction> extractReceipt(
  Uint8List bytes, {
  required String mimeType,
  required String baseCurrencyCode,
}) async {
  if (bytes.isEmpty || bytes.length > _maxInputBytes) {
    throw const ReceiptExtractionException(
      'Receipt must be nonempty and no larger than 12 MiB.',
    );
  }

  final mime = mimeType.trim().toLowerCase();
  final extension = switch (mime) {
    'image/png' => 'png',
    'image/jpeg' => 'jpg',
    'image/webp' => 'webp',
    'application/pdf' => 'pdf',
    _ => throw const ReceiptExtractionException(
      'Upload a PNG, JPEG or PDF receipt.',
    ),
  };

  _validateFile(bytes, mime);

  final clock = Stopwatch()..start();

  try {
    final directory = await Directory.systemTemp.createTemp('receipt-');

    try {
      // Leptonica rejects absolute image paths through symlinked directories.
      final path = await directory.resolveSymbolicLinks();
      final prepared = switch (mime) {
        'application/pdf' => bytes,
        'image/webp' => await _webpForReading(bytes),
        _ => await _shrinkForReading(bytes, mime),
      };
      final readableExtension = mime == 'image/webp' ? 'png' : extension;
      final file = await File(
        '$path/input.$readableExtension',
      ).writeAsBytes(prepared);
      final rawText = extension == 'pdf'
          ? await _readPdf(file, clock)
          : await _recognizeImage(file, clock);

      if (!_readableText.hasMatch(rawText)) {
        throw const ReceiptExtractionException(
          'No readable receipt text was found. Try a clearer image or PDF.',
        );
      }

      return _readFields(rawText, baseCurrencyCode);
    } finally {
      await directory.delete(recursive: true);
    }
  } on FileSystemException {
    throw const ReceiptExtractionException(
      'The server could not use temporary storage for receipt recognition.',
    );
  }
}

/// Checks the MIME signature and bounds raster dimensions before native decode.
void _validateFile(Uint8List bytes, String mimeType) {
  if (mimeType == 'application/pdf' &&
      bytes.length >= 5 &&
      ascii.decode(bytes.sublist(0, 5), allowInvalid: true) == '%PDF-') {
    return;
  }

  final size = switch (mimeType) {
    'image/png' || 'image/jpeg' || 'image/webp' => receiptImageSize(
      bytes,
      mimeType,
    ),
    _ => null,
  };

  if (size == null || size.width == 0 || size.height == 0) {
    throw ReceiptExtractionException(
      'The ${_imageLabel(mimeType)} receipt is malformed.',
    );
  }

  if (size.width > _maxImageSide ||
      size.height > _maxImageSide ||
      size.width * size.height > _maxImagePixels) {
    throw const ReceiptExtractionException(
      'Receipt image exceeds 50 megapixels or 12,000 pixels on one side. '
      'Resize it and try again.',
    );
  }
}

String _imageLabel(String mimeType) => switch (mimeType) {
  'image/png' => 'PNG',
  'image/jpeg' => 'JPEG',
  'image/webp' => 'WebP',
  _ => 'image',
};

/// Sends the reader a bounded JPEG, rather than decoding a 5 to 8 MB camera
/// frame that Tesseract does not need.
Future<Uint8List> _shrinkForReading(Uint8List bytes, String mimeType) async {
  try {
    return (await optimizeReceiptImage(
          bytes,
          mimeType,
          side: 2600,
          quality: 90,
          format: ReceiptImageFormat.jpeg,
        ))?.bytes ??
        bytes;
  } on ReceiptImageException {
    throw const ReceiptExtractionException(
      'Could not prepare this receipt photo. Try a different JPEG or PNG.',
    );
  }
}

/// Decodes a durable WebP receipt to a transient PNG. Tesseract builds vary in
/// WebP support, so recognition never depends on the native loader.
Future<Uint8List> _webpForReading(Uint8List bytes) async {
  try {
    return await receiptImageForReader(bytes, 'image/webp');
  } on ReceiptImageException catch (error) {
    throw ReceiptExtractionException(error.message);
  }
}

/// Keeps searchable text on each page and OCRs pages without readable text.
Future<String> _readPdf(File file, Stopwatch clock) async {
  final info = utf8.decode(
    await _runTool('pdfinfo', [file.path], clock, _maxTextBytes),
    allowMalformed: true,
  );
  // pdfinfo writes document metadata before the structural page count.
  final pageCounts = RegExp(
    r'^Pages:[ \t]+(\d+)$',
    multiLine: true,
  ).allMatches(info);
  final pageCount = pageCounts.isEmpty
      ? null
      : int.tryParse(pageCounts.last[1]!);

  if (pageCount == null || pageCount < 1) {
    throw const ReceiptExtractionException('The PDF has no readable pages.');
  }

  if (pageCount > _maxPdfPages) {
    throw const ReceiptExtractionException(
      'Receipt PDF must contain at most 5 pages.',
    );
  }

  final text = utf8.decode(
    await _runTool(
      'pdftotext',
      [
        '-f',
        '1',
        '-l',
        '$pageCount',
        '-layout',
        '-enc',
        'UTF-8',
        file.path,
        '-',
      ],
      clock,
      _maxTextBytes,
    ),
    allowMalformed: true,
  );
  final pages = text.split('\f');

  if (pages.length != pageCount + 1 || pages.last.isNotEmpty) {
    throw const ReceiptExtractionException('Could not read the PDF page text.');
  }

  var textBytes = 0;

  for (var index = 0; index < pageCount; index++) {
    if (!_readableText.hasMatch(pages[index])) {
      pages[index] = await _recognizePdfPage(file, index + 1, clock);
    }

    textBytes += utf8.encode(pages[index]).length + 1;

    if (textBytes > _maxTextBytes) throw _tooMuchOutput;
  }

  return pages.join('\f');
}

/// Renders a single PDF page to bounded grayscale pixels for OCR.
Future<String> _recognizePdfPage(File file, int page, Stopwatch clock) async {
  final pixels = await _runTool(
    'pdftoppm',
    [
      '-f',
      '$page',
      '-l',
      '$page',
      '-singlefile',
      '-gray',
      '-scale-to',
      '$_maxRasterSide',
      file.path,
    ],
    clock,
    _maxRasterSide * _maxRasterSide + 64,
  );
  final raster = await File('${file.parent.path}/page.pgm')
      .writeAsBytes(pixels);

  return _recognizeImage(raster, clock);
}

/// Uses Tesseract's single-column page layout for receipt OCR.
Future<String> _recognizeImage(File file, Stopwatch clock) async => utf8.decode(
  await _runTool(
    'tesseract',
    [file.path, 'stdout', '-l', 'eng', '--psm', '6'],
    clock,
    _maxTextBytes,
  ),
  allowMalformed: true,
);

const _tooMuchOutput = ReceiptExtractionException(
  'Receipt recognition exceeded its output limit. Try a smaller document.',
);
const _timedOut = ReceiptExtractionException(
  'Receipt recognition timed out. Try a smaller or clearer document.',
);

/// Caps both pipes while the process runs and shares one timeout across pages.
Future<Uint8List> _runTool(
  String tool,
  List<String> arguments,
  Stopwatch clock,
  int maxOutput,
) async {
  if (clock.elapsed >= _timeLimit) throw _timedOut;

  final Process process;

  try {
    // On Linux, cap native allocations even when a small PDF embeds a large
    // compressed image. Positional arguments pass paths directly to exec.
    process = await Process.start(
      Platform.isLinux ? '/bin/sh' : tool,
      Platform.isLinux
          ? [
              '-c',
              r'ulimit -v 524288 || exit 125; exec "$@"',
              'receipt',
              tool,
              ...arguments,
            ]
          : arguments,
      environment: {'LC_ALL': 'C', 'OMP_THREAD_LIMIT': '1'},
    );
  } on ProcessException {
    throw ReceiptExtractionException(
      'Receipt recognition is unavailable. Check the server installation of $tool.',
    );
  }

  final output = BytesBuilder(copy: false);
  final errors = BytesBuilder(copy: false);

  try {
    await Future.wait<void>([
      _collect(process.stdout, output, maxOutput),
      _collect(process.stderr, errors, _maxErrorBytes),
      process.stdin.close().then<void>((_) {}),
      process.exitCode.then<void>((_) {}),
    ], eagerError: true).timeout(_timeLimit - clock.elapsed);
  } on TimeoutException {
    process.kill(ProcessSignal.sigkill);
    await process.exitCode;
    throw _timedOut;
  } on ReceiptExtractionException {
    process.kill(ProcessSignal.sigkill);
    await process.exitCode;
    rethrow;
  }

  final exitCode = await process.exitCode;

  if (exitCode != 0) {
    final diagnostic = utf8.decode(errors.takeBytes(), allowMalformed: true);

    if (exitCode == 125 ||
        exitCode == 126 ||
        exitCode == 127 ||
        diagnostic.contains('Failed loading language')) {
      throw ReceiptExtractionException(
        'Receipt recognition is unavailable. Check the server installation of $tool.',
      );
    }

    if (diagnostic.contains('Incorrect password')) {
      throw const ReceiptExtractionException(
        'The receipt PDF is password protected. Upload an unlocked copy.',
      );
    }

    throw ReceiptExtractionException(
      'Could not read the receipt with $tool. Try a valid, clearer copy.',
    );
  }

  return output.takeBytes();
}

/// Buffers at most [limit] output bytes, including the last received chunk.
Future<void> _collect(
  Stream<List<int>> stream,
  BytesBuilder buffer,
  int limit,
) async {
  await for (final chunk in stream) {
    if (buffer.length + chunk.length > limit) throw _tooMuchOutput;

    buffer.add(chunk);
  }
}

enum _AmountField { net, tax, total }

typedef _PrintedAmount = ({String value, List<String> currencyMarks});

final Map<_AmountField, RegExp> _fieldLabels = {
  _AmountField.net: _label(
    r'net(?: amount| total)?|sub[ -]?total|total excl\.? (?:vat|tax)',
  ),
  _AmountField.tax: _label(
    '(?:total )?(?:sales tax|vat|gst|tax)(?: amount| total)?',
  ),
  _AmountField.total: _label(
    r'total[ \t]+paid|(?:grand |receipt )?total(?: incl\.? (?:vat|tax))?|amount due|total due',
  ),
};
final RegExp _supplierLabel = _label('merchant|supplier|sold by');
final RegExp _dateLabel = _label(
  '(?:purchase |transaction |receipt |invoice )?date',
);
final RegExp _currencyLabel = _label('currency');
final _receiptTitle = RegExp(
  r'^(?:(?:tax |sales |payment |customer |card )?(?:receipt|invoice)|customer copy)$',
  caseSensitive: false,
);
final RegExp _receiptMetadata = _label(
  r'(?:invoice|receipt|order|registration|vat|tax) (?:no\.?|number|id)|cashier|terminal|telephone|phone',
);
final _supplierName = RegExp(
  r"^[\p{L}][\p{L}\p{N} &.+,()’'/-]{1,119}$",
  unicode: true,
);
final _taxRate = RegExp(r'^@?\s*\(?\d+(?:[.,]\d+)?\s*%\)?(?:\s*[:=]\s*|\s+)');
const _currencyMark =
    r'(?:[A-Z]{3}|(?:CA|AU|NZ|US|HK|SG|MX|EC|NT|A|S)\$|CN[¥￥]|[€£$¥￥₦₹₩₽₺₱₫₴₪฿₿])';
final _money = RegExp(
  r'^(-\s*)?(' +
      _currencyMark +
      r')?\s*(\(\s*)?(-?(?:\d(?:[\d., \u00A0\u202F]*\d)?|[.,]\d+))\s*(\))?\s*(' +
      _currencyMark +
      r')?$',
);
final _standaloneCurrency = RegExp('^$_currencyMark\$');

/// Requires a complete label at the start of a line.
RegExp _label(String pattern) =>
    RegExp('^(?:$pattern)(?:\\s*[:=]\\s*|\\s+|\$)', caseSensitive: false);

/// Extracts independent candidates without deriving amounts from each other.
ReceiptExtraction _readFields(String rawText, String baseCurrencyCode) {
  final lines = rawText
      .split(RegExp(r'[\r\n\f]+'))
      .map((line) => line.trim())
      .where((line) => line.isNotEmpty)
      .toList(growable: false);
  final amounts = <_AmountField, List<_PrintedAmount?>>{};
  final currencyMarks = <String>{};

  for (final line in lines.where((line) => line.length <= 512)) {
    final currency = _currencyLabel.firstMatch(line);

    if (currency != null) {
      final mark = line.substring(currency.end).toUpperCase();

      if (_standaloneCurrency.hasMatch(mark)) currencyMarks.add(mark);
    }

    for (final entry in _fieldLabels.entries) {
      final label = entry.value.firstMatch(line);

      if (label == null) continue;

      var value = line.substring(label.end);

      if (entry.key == _AmountField.tax) {
        value = value.replaceFirst(_taxRate, '');
      }

      final printed = _readPrintedAmount(value);

      if (printed != null) currencyMarks.addAll(printed.currencyMarks);
      // A bare label may introduce a wrapped figure. Its value is unknown.
      if (value.isEmpty || printed != null) {
        (amounts[entry.key] ??= []).add(printed);
      }
      break;
    }
  }

  final currency = _chooseCurrency(currencyMarks, baseCurrencyCode);

  return ReceiptExtraction(
    supplier: _readSupplier(lines),
    date: _readDate(lines),
    currencyCode: currency?.code,
    netMinor: _amountMinor(amounts[_AmountField.net], currency),
    taxMinor: _amountMinor(amounts[_AmountField.tax], currency),
    totalMinor: _amountMinor(amounts[_AmountField.total], currency),
    lines: List.unmodifiable(lines),
    rawText: rawText,
  );
}

/// Reads a whole amount, preserving signs and explicit currency evidence.
_PrintedAmount? _readPrintedAmount(String text) {
  final parenthesized = text.startsWith('(') && text.endsWith(')');
  final value = parenthesized
      ? text.substring(1, text.length - 1).trim()
      : text;
  final match = _money.firstMatch(value);

  if (match == null) return null;

  final amountParenthesized = match[3] != null;
  final signed = match[4]!;
  final hasLeadingSign = match[1] != null;
  final accountingSign = parenthesized || amountParenthesized;

  if (amountParenthesized != (match[5] != null) ||
      (amountParenthesized && parenthesized) ||
      (accountingSign && hasLeadingSign) ||
      ((accountingSign || hasLeadingSign) && signed.startsWith('-'))) {
    return null;
  }

  return (
    value: accountingSign || hasLeadingSign ? '-$signed' : signed,
    currencyMarks: [?match[2], ?match[6]],
  );
}

/// Intersects printed codes and symbols, using the hint only for a match.
CurrencyCode? _chooseCurrency(Set<String> marks, String baseCurrencyCode) {
  if (marks.isEmpty) return null;

  final candidates = marks
      .map(_currenciesForMark)
      .reduce((a, b) => a.intersection(b));

  if (candidates.length == 1) return candidates.single;

  final base = CurrencyCode.tryParse(baseCurrencyCode);
  return candidates.contains(base) ? base : null;
}

/// Maps explicit codes and the symbols recognized in money fields.
Set<CurrencyCode> _currenciesForMark(String mark) {
  final code = CurrencyCode.tryParse(mark);

  if (code != null) return {code};

  final codes = switch (mark) {
    r'$' => 'USD CAD AUD NZD HKD SGD MXN ARS CLP COP UYU TWD JMD BBD BSD BMD BZD KYD FJD NAD SBD GYD LRD TTD XCD',
    '£' => 'GBP FKP GIP SHP',
    '¥' || '￥' => 'JPY CNY',
    'CN¥' || 'CN￥' => 'CNY',
    r'US$' => 'USD',
    r'AU$' || r'A$' => 'AUD',
    r'SG$' || r'S$' => 'SGD',
    r'MX$' => 'MXN',
    _ => null,
  };

  if (codes != null) {
    return codes.split(' ').map((code) => CurrencyCode.tryParse(code)!).toSet();
  }

  return CurrencyCode.values
      .where((code) => code.symbol.trim() == mark)
      .toSet();
}

/// Accepts a field only when its printed values resolve to one minor amount.
int? _amountMinor(List<_PrintedAmount?>? amounts, CurrencyCode? currency) {
  if (currency == null || amounts == null) return null;

  final values = amounts
      .map(
        (amount) => amount == null
            ? null
            : _parseMinor(amount.value, currency.decimals),
      )
      .toSet();
  return values.length == 1 ? values.single : null;
}

/// Validates grouping and decimal interpretations before exact conversion.
int? _parseMinor(String printed, int decimals) {
  final signed = printed.startsWith('-');
  final number = (signed ? printed.substring(1) : printed).replaceAll(
    RegExp(r'[\u00A0\u202F]'),
    ' ',
  );
  final candidates = <BigInt>{};

  for (final separator in [null, '.', ',']) {
    final position = separator == null ? -1 : number.lastIndexOf(separator);

    if (separator != null && position < 0) continue;

    final fraction = position < 0 ? '' : number.substring(position + 1);

    if (position >= 0 &&
        (fraction.length > decimals || !_digits.hasMatch(fraction))) {
      continue;
    }

    final whole = position < 0 ? number : number.substring(0, position);
    final digits = _wholeDigits(whole, decimalSeparator: separator);

    if (digits == null) continue;

    final minor = BigInt.parse('$digits${fraction.padRight(decimals, '0')}');
    candidates.add(signed ? -minor : minor);
  }

  if (candidates.length != 1 || !candidates.single.isValidInt) return null;

  return candidates.single.toInt();
}

final _digits = RegExp(r'^\d+$');
final _groupedWhole = RegExp(r'^[1-9]\d{0,2}([., ])\d{3}(?:\1\d{3})*$');

/// Rejects mixed grouping separators and repeated decimal separators.
String? _wholeDigits(String text, {required String? decimalSeparator}) {
  if (text.isEmpty) return '0';
  if (_digits.hasMatch(text)) return text;

  final grouping = _groupedWhole.firstMatch(text)?[1];

  return grouping == null || grouping == decimalSeparator
      ? null
      : text.replaceAll(grouping, '');
}

/// Prefers an explicitly identified supplier to a plausible first heading.
String? _readSupplier(List<String> lines) {
  final labels = <String>{};

  for (final line in lines) {
    final label = _supplierLabel.firstMatch(line);

    if (label != null) labels.add(line.substring(label.end));
  }

  if (labels.isNotEmpty) {
    return labels.length == 1 && _supplierName.hasMatch(labels.single)
        ? labels.single
        : null;
  }

  for (final line in lines) {
    if (_receiptTitle.hasMatch(line)) continue;

    return _supplierName.hasMatch(line) &&
            !_dateLabel.hasMatch(line) &&
            _dateCandidates(line).isEmpty &&
            !_receiptMetadata.hasMatch(line) &&
            !_currencyLabel.hasMatch(line) &&
            !_fieldLabels.values.any((label) => label.hasMatch(line))
        ? line
        : null;
  }

  return null;
}

final _yearFirst = RegExp(r'^(\d{4})([-/])(\d{1,2})\2(\d{1,2})$');
final _yearLast = RegExp(r'^(\d{1,2})([-/.])(\d{1,2})\2(\d{4})$');
final _dayFirst = RegExp(
  r'^(\d{1,2})[ -]([a-z]+)[ -](\d{4})$',
  caseSensitive: false,
);
final _monthFirst = RegExp(
  r'^([a-z]+) (\d{1,2}),? (\d{4})$',
  caseSensitive: false,
);
final _clockSuffix = RegExp(
  r'[ T]\d{1,2}:\d{2}(?::\d{2})?(?:\s*[AP]M)?$',
  caseSensitive: false,
);
const _months = [
  'january',
  'february',
  'march',
  'april',
  'may',
  'june',
  'july',
  'august',
  'september',
  'october',
  'november',
  'december',
];

/// Prefers an explicit purchase date and rejects conflicting/ambiguous dates.
String? _readDate(List<String> lines) {
  final labeled = <String?>{};
  final standalone = <String?>{};

  for (final line in lines.where((line) => line.length <= 128)) {
    final label = _dateLabel.firstMatch(line);
    final printed = line
        .substring(label?.end ?? 0)
        .replaceFirst(_clockSuffix, '');
    final dates = _dateCandidates(printed);

    if (label != null) {
      labeled.addAll(dates.isEmpty ? [null] : dates);
    } else {
      standalone.addAll(dates);
    }
  }

  final candidates = labeled.isEmpty ? standalone : labeled;

  return candidates.length == 1 ? candidates.single : null;
}

/// Maps an exact date string to every calendar-valid interpretation.
Set<String> _dateCandidates(String text) {
  final yearFirst = _yearFirst.firstMatch(text);

  if (yearFirst != null) {
    return {
      ?_civilDate(
        int.parse(yearFirst[1]!),
        int.parse(yearFirst[3]!),
        int.parse(yearFirst[4]!),
      ),
    };
  }

  final yearLast = _yearLast.firstMatch(text);

  if (yearLast != null) {
    final year = int.parse(yearLast[4]!);
    final first = int.parse(yearLast[1]!);
    final second = int.parse(yearLast[3]!);

    return {?_civilDate(year, first, second), ?_civilDate(year, second, first)};
  }

  final dayFirst = _dayFirst.firstMatch(text);
  final namedMonth = dayFirst ?? _monthFirst.firstMatch(text);

  if (namedMonth == null) return {};

  final name = namedMonth[dayFirst == null ? 1 : 2]!.toLowerCase();
  final month =
      _months.indexWhere(
        (month) => month == name || month.substring(0, 3) == name,
      ) +
      1;
  final day = int.parse(namedMonth[dayFirst == null ? 2 : 1]!);

  return {?_civilDate(int.parse(namedMonth[3]!), month, day)};
}

/// Refuses overflowed civil dates (e.g. 31 February).
String? _civilDate(int year, int month, int day) {
  if (year < 1 || month < 1 || day < 1) return null;

  final date = DateTime.utc(year, month, day);

  return date.year == year && date.month == month && date.day == day
      ? date.toIso8601String().substring(0, 10)
      : null;
}
