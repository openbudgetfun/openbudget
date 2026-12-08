/// Reads exported calendar dates without guessing a day-month order per row.
///
/// Exports write ISO dates (`2026-08-01`), month-first slashes (`8/1/2026`,
/// Mint and US YNAB plans), day-first slashes or dots (`22/06/2019`,
/// `01.08.2026`), or a month name (`Jun 2019`, `25 Dec 2026`). The order of a
/// slash date is decided once for a whole column by [DateOrder.detect], so a
/// file is never read half one way and half the other.
library;

import 'package:openbudget_core/src/time/civil_date.dart';

/// How to read a numeric date whose first two parts could be either order.
enum DateOrder {
  /// Year first, or decided by [DateOrder.detect].
  auto,

  /// `31/12/2026`.
  dayFirst,

  /// `12/31/2026`.
  monthFirst;

  /// Picks the order for a column from its values: a first part above 12
  /// means day first, a second part above 12 means month first. Returns
  /// [fallback] when every value fits both or the column conflicts.
  static DateOrder detect(Iterable<String> values, DateOrder fallback) {
    var dayFirst = false;
    var monthFirst = false;
    for (final value in values) {
      final parts = _numericParts(value.trim());
      if (parts == null || parts[0] > 31) continue;
      if (parts[0] > 12) dayFirst = true;
      if (parts[1] > 12) monthFirst = true;
    }
    if (dayFirst && !monthFirst) return DateOrder.dayFirst;
    if (monthFirst && !dayFirst) return DateOrder.monthFirst;
    return fallback;
  }
}

const _months = {
  'jan': 1,
  'feb': 2,
  'mar': 3,
  'apr': 4,
  'may': 5,
  'jun': 6,
  'jul': 7,
  'aug': 8,
  'sep': 9,
  'oct': 10,
  'nov': 11,
  'dec': 12,
};

/// Parses [text] into a civil date (UTC midnight), or null.
///
/// Numeric dates whose year is last use [order]; [DateOrder.auto] then reads
/// month first only when the first part cannot be a month. Two-digit years
/// are read as 20xx. A time after the date (`2026-08-01T10:00:00Z` or
/// `2026-08-01 10:00`) is ignored.
DateTime? parseDateText(String text, {DateOrder order = DateOrder.auto}) {
  var value = text.trim();
  if (value.isEmpty) return null;
  final cut = value.indexOf(RegExp(r'[T ]\d{1,2}:'));
  if (cut > 0) value = value.substring(0, cut).trim();

  final iso = RegExp(r'^(\d{4})[-/.](\d{1,2})[-/.](\d{1,2})$')
      .firstMatch(value);
  if (iso != null) {
    return _civil(
      int.parse(iso.group(1)!),
      int.parse(iso.group(2)!),
      int.parse(iso.group(3)!),
    );
  }

  final parts = _numericParts(value);
  if (parts != null) {
    final year = parts[2] < 100 ? 2000 + parts[2] : parts[2];
    final dayFirst = switch (order) {
      DateOrder.dayFirst => true,
      DateOrder.monthFirst => false,
      DateOrder.auto => parts[0] > 12,
    };
    return dayFirst
        ? _civil(year, parts[1], parts[0])
        : _civil(year, parts[0], parts[1]);
  }

  // `25 Dec 2026`, `Dec 25, 2026` or `December 25 2026`.
  final words = value
      .replaceAll(',', ' ')
      .split(RegExp(r'[\s\-]+'))
      .where((word) => word.isNotEmpty)
      .toList();
  if (words.length == 3) {
    final first = _monthOf(words[0]);
    final second = _monthOf(words[1]);
    final year = int.tryParse(words[2]);
    if (year == null) return null;
    final fullYear = year < 100 ? 2000 + year : year;
    if (second != null) {
      final day = int.tryParse(words[0]);
      return day == null ? null : _civil(fullYear, second, day);
    }
    if (first != null) {
      final day = int.tryParse(words[1]);
      return day == null ? null : _civil(fullYear, first, day);
    }
  }
  return null;
}

/// Parses a budget month such as `Jun 2019`, `June 2019`, `2019-06` or
/// `06/2019` into yyyymm, or null.
int? parseMonthText(String text) {
  final value = text.trim();
  final iso = RegExp(r'^(\d{4})-(\d{1,2})$').firstMatch(value);
  if (iso != null) {
    return _monthKey(int.parse(iso.group(1)!), int.parse(iso.group(2)!));
  }
  final slash = RegExp(r'^(\d{1,2})/(\d{4})$').firstMatch(value);
  if (slash != null) {
    return _monthKey(int.parse(slash.group(2)!), int.parse(slash.group(1)!));
  }
  final words = value.split(RegExp(r'\s+'));
  if (words.length == 2) {
    final month = _monthOf(words[0]);
    final year = int.tryParse(words[1]);
    if (month != null && year != null) return _monthKey(year, month);
  }
  final date = parseDateText(value);
  return date == null ? null : _monthKey(date.year, date.month);
}

int? _monthKey(int year, int month) =>
    month >= 1 && month <= 12 && year >= 1900 && year <= 9999
    ? year * 100 + month
    : null;

int? _monthOf(String word) {
  final folded = word.toLowerCase().replaceAll('.', '');
  if (folded.length < 3) return null;
  return _months[folded.substring(0, 3)];
}

List<int>? _numericParts(String value) {
  final match = RegExp(
    r'^(\d{1,2})[/.\-](\d{1,2})[/.\-](\d{2}|\d{4})$',
  ).firstMatch(value);
  if (match == null) return null;
  return [
    int.parse(match.group(1)!),
    int.parse(match.group(2)!),
    int.parse(match.group(3)!),
  ];
}

DateTime? _civil(int year, int month, int day) {
  if (month < 1 || month > 12 || day < 1 || day > 31) return null;
  final date = DateTime.utc(year, month, day);
  return date.month == month && date.day == day
      ? civilDate(year, month, day)
      : null;
}
