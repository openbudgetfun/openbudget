/// Invoice numbers: one series per budget, a prefix and a zero-padded
/// counter, such as `INV-0042`.
///
/// HMRC asks for "a sequential number based on one or more series which
/// uniquely identifies the document" (VAT Notice 700/21 section 4.1). A
/// series need not start at 1, so a business moving from another tool
/// carries on from its last number. Numbers are given out only when an
/// invoice is issued, and a voided number is never used again.
library;

/// A series' look: the text before the counter and the counter's width.
class InvoiceNumberFormat {
  /// Creates a format. [prefix] may be empty; [width] pads the counter with
  /// zeros and is between 1 and 12.
  const InvoiceNumberFormat({this.prefix = 'INV-', this.width = 4});

  /// Text before the counter, such as `INV-` or `2026/`.
  final String prefix;

  /// The counter's minimum number of digits.
  final int width;

  /// The number for counter value [value].
  String format(int value) {
    if (value < 1) throw ArgumentError.value(value, 'value', 'must be >= 1');
    return '$prefix${value.toString().padLeft(width, '0')}';
  }

  /// The counter in [number] when it belongs to this series, otherwise null.
  ///
  /// `INV-0042` gives 42 for prefix `INV-`. Numbers with another prefix, or
  /// with anything but digits after it, are not part of the series.
  int? counterOf(String number) {
    final text = number.trim();
    if (!text.startsWith(prefix)) return null;
    final digits = text.substring(prefix.length);
    if (digits.isEmpty || digits.length > 15) return null;
    if (!RegExp(r'^\d+$').hasMatch(digits)) return null;
    return int.parse(digits);
  }
}

/// Longest prefix accepted for a series.
const maxInvoicePrefixLength = 20;

/// Whether [prefix] is safe to print and to compare: printable, no leading
/// or trailing space and at most [maxInvoicePrefixLength] characters.
bool isValidInvoicePrefix(String prefix) =>
    prefix.length <= maxInvoicePrefixLength &&
    prefix.trim() == prefix &&
    !RegExp(r'[\x00-\x1F\x7F]').hasMatch(prefix);

/// The counter that should come next after importing or typing [numbers].
///
/// Keeps [currentNext] when it is already past every number in the series,
/// so an owner who set a higher next number is never moved back.
int nextCounterAfter(
  Iterable<String> numbers, {
  required InvoiceNumberFormat format,
  required int currentNext,
}) {
  var next = currentNext < 1 ? 1 : currentNext;
  for (final number in numbers) {
    final counter = format.counterOf(number);
    if (counter != null && counter >= next) next = counter + 1;
  }
  return next;
}

/// Guesses a series from a business's last invoice number, so "my last
/// invoice was ACME-2026-117" sets prefix `ACME-2026-`, width 3 and a next
/// counter of 118.
///
/// Returns null when [lastNumber] does not end in digits.
({InvoiceNumberFormat format, int next})? seriesFromLastNumber(
  String lastNumber,
) {
  final text = lastNumber.trim();
  final match = RegExp(r'^(.*?)(\d{1,15})$').firstMatch(text);
  if (match == null) return null;
  final prefix = match.group(1)!;
  final digits = match.group(2)!;
  if (!isValidInvoicePrefix(prefix)) return null;
  return (
    format: InvoiceNumberFormat(prefix: prefix, width: digits.length),
    next: int.parse(digits) + 1,
  );
}
