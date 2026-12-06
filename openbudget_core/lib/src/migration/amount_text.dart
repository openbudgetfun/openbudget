/// Reads an exported money figure into exact integer minor units.
///
/// Budgeting apps write amounts with currency symbols (`$84.23`, `-€197,44`,
/// `kr 30,00`, `C$210.45`), grouping (`1,234.56`, `1.234,56`, `1 234,56`),
/// parentheses for negatives (`(58.12)`) or a trailing minus (`12.00-`). The
/// reader never goes through a `double`: it keeps the digits, finds the
/// decimal mark, and refuses a figure with more fractional digits than the
/// currency has, unless the extra digits are zeros.
library;

/// Which character separates whole units from the fraction.
enum DecimalMark {
  /// Decide from the figure: the last of `.` or `,` when both appear, and a
  /// lone `,` followed by exactly three digits is grouping.
  auto,

  /// `1,234.56`.
  point,

  /// `1.234,56`.
  comma,
}

/// Parses [text] into signed minor units with [decimals] fractional digits.
///
/// Returns null for an empty cell or anything that is not a number. A
/// figure with more significant fractional digits than [decimals] is refused
/// rather than rounded.
int? parseAmountText(
  String text, {
  required int decimals,
  DecimalMark mark = DecimalMark.auto,
}) {
  var value = text.trim();
  if (value.isEmpty) return null;

  var negative = false;
  if (value.startsWith('(') && value.endsWith(')')) {
    negative = true;
    value = value.substring(1, value.length - 1).trim();
  }

  final kept = StringBuffer();
  var signs = 0;
  for (final rune in value.runes) {
    final ch = String.fromCharCode(rune);
    if (_digit(ch) || ch == '.' || ch == ',') {
      kept.write(ch);
    } else if (ch == '-' || ch == '−') {
      signs++;
    } else if (ch == '+' || ch == ' ' || ch == ' ' || ch == ' ' || ch == "'") {
      continue;
    } else if (_letterOrSymbol(rune)) {
      continue;
    } else {
      return null;
    }
  }
  if (signs > 1) return null;
  if (signs == 1) negative = !negative;

  final figure = kept.toString();
  if (figure.isEmpty || !figure.contains(RegExp('[0-9]'))) return null;

  final decimalMark = _decimalMark(figure, mark);
  final String whole;
  final String fraction;
  if (decimalMark == null) {
    final grouping = figure.contains(',') ? ',' : '.';
    if (!_groupedWell(figure, grouping)) return null;
    whole = figure.replaceAll(',', '').replaceAll('.', '');
    fraction = '';
  } else {
    final at = figure.lastIndexOf(decimalMark);
    final grouping = decimalMark == '.' ? ',' : '.';
    final before = figure.substring(0, at);
    if (before.contains(decimalMark)) return null;
    if (!_groupedWell(before, grouping)) return null;
    whole = before.replaceAll(grouping, '');
    fraction = figure.substring(at + 1);
    if (fraction.contains(grouping)) return null;
  }
  if (!RegExp(r'^\d*$').hasMatch(whole) ||
      !RegExp(r'^\d*$').hasMatch(fraction)) {
    return null;
  }
  if (whole.isEmpty && fraction.isEmpty) return null;

  var digits = fraction;
  if (digits.length > decimals) {
    final extra = digits.substring(decimals);
    if (extra.replaceAll('0', '').isNotEmpty) return null;
    digits = digits.substring(0, decimals);
  }
  final wholeUnits = whole.isEmpty ? BigInt.zero : BigInt.parse(whole);
  final fractionUnits = digits.isEmpty
      ? BigInt.zero
      : BigInt.parse(digits.padRight(decimals, '0'));
  final minor = wholeUnits * BigInt.from(10).pow(decimals) + fractionUnits;
  if (minor > _maxSafe) return null;
  final result = minor.toInt();
  return negative ? -result : result;
}

/// Whether every group after the first has exactly three digits.
bool _groupedWell(String whole, String grouping) {
  if (!whole.contains(grouping)) return true;
  final groups = whole.split(grouping);
  return groups.first.isNotEmpty &&
      groups.first.length <= 3 &&
      groups.skip(1).every((group) => group.length == 3);
}

final _maxSafe = BigInt.from(9007199254740991);

String? _decimalMark(String figure, DecimalMark mark) {
  switch (mark) {
    case DecimalMark.point:
      return figure.contains('.') ? '.' : null;
    case DecimalMark.comma:
      return figure.contains(',') ? ',' : null;
    case DecimalMark.auto:
      final dot = figure.lastIndexOf('.');
      final comma = figure.lastIndexOf(',');
      if (dot >= 0 && comma >= 0) return dot > comma ? '.' : ',';
      if (dot >= 0) {
        // `1.234.567` groups with dots; a single dot is the decimal mark.
        return '.'.allMatches(figure).length > 1 ? null : '.';
      }
      if (comma >= 0) {
        if (','.allMatches(figure).length > 1) return null;
        final after = figure.length - comma - 1;
        return after == 3 ? null : ',';
      }
      return null;
  }
}

bool _digit(String ch) => ch.codeUnitAt(0) >= 48 && ch.codeUnitAt(0) <= 57;

/// Currency symbols and code letters that may sit around a figure.
bool _letterOrSymbol(int rune) {
  if ((rune >= 65 && rune <= 90) || (rune >= 97 && rune <= 122)) return true;
  if (rune == 36) return true; // $
  // Latin-1 currency signs, the Currency Symbols block and other letters.
  if (rune == 0xA2 || rune == 0xA3 || rune == 0xA4 || rune == 0xA5) {
    return true;
  }
  if (rune >= 0x20A0 && rune <= 0x20CF) return true;
  return rune > 0xFF && rune != 0x2212;
}
