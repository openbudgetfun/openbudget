/// A delimited text file read into a header and its records.
///
/// Exports from budgeting apps are comma-separated, but YNAB writes a
/// tab-separated file for currencies that use a comma as the decimal mark, and
/// some European exports use semicolons. [CsvTable.parse] picks the delimiter
/// from the header line, strips a UTF-8 byte order mark, accepts CRLF, CR and
/// LF line ends, and keeps quoted fields that span lines.
library;

/// One record and the 1-based line it started on.
final class CsvRecord {
  /// Creates a record.
  const CsvRecord(this.line, this.cells);

  /// The physical line the record starts on, counting the header as line 1.
  final int line;

  /// Cell text, trimmed, with surrounding quotes and doubled quotes undone.
  final List<String> cells;
}

/// A header row and the records under it.
final class CsvTable {
  CsvTable._(this.header, this.records, this.delimiter);

  /// Reads [text], or returns null when it has no header line.
  static CsvTable? parse(String text) {
    var body = text.startsWith('﻿') ? text.substring(1) : text;
    body = body.replaceAll('\r\n', '\n').replaceAll('\r', '\n');
    final firstLine = body
        .split('\n')
        .firstWhere(
          (line) => line.trim().isNotEmpty,
          orElse: () => '',
        );
    if (firstLine.isEmpty) return null;
    final delimiter = _delimiterFor(firstLine);
    final rows = _records(body, delimiter);
    if (rows.isEmpty) return null;
    final header = rows.first.cells;
    final records = [
      for (final row in rows.skip(1))
        if (row.cells.any((cell) => cell.isNotEmpty)) row,
    ];
    return CsvTable._(header, records, delimiter);
  }

  /// Header cells in file order, trimmed.
  final List<String> header;

  /// Records with at least one non-empty cell.
  final List<CsvRecord> records;

  /// The delimiter the file uses.
  final String delimiter;

  /// Header names folded for matching: lower case, with a leading `*` and
  /// surrounding spaces removed.
  late final List<String> keys = [for (final name in header) foldHeader(name)];

  /// The column of the first alias present in the header, or null.
  int? column(Iterable<String> aliases) {
    for (final alias in aliases) {
      final index = keys.indexOf(foldHeader(alias));
      if (index >= 0) return index;
    }
    return null;
  }

  /// Whether every one of [names] is a header.
  bool hasAll(Iterable<String> names) =>
      names.every((name) => keys.contains(foldHeader(name)));

  /// The trimmed cell at [index], or an empty string when the record is short
  /// or [index] is null.
  static String cell(CsvRecord record, int? index) {
    if (index == null || index < 0 || index >= record.cells.length) return '';
    return record.cells[index];
  }

  /// Folds a header name for matching.
  static String foldHeader(String name) {
    var folded = name.trim().toLowerCase();
    if (folded.startsWith('﻿')) folded = folded.substring(1);
    if (folded.startsWith('*')) folded = folded.substring(1).trim();
    return folded.replaceAll(RegExp(r'\s+'), ' ');
  }

  static String _delimiterFor(String header) {
    final counts = {
      for (final candidate in const ['\t', ',', ';'])
        candidate: _unquotedCount(header, candidate),
    };
    var best = ',';
    var bestCount = 0;
    for (final entry in counts.entries) {
      if (entry.value > bestCount) {
        best = entry.key;
        bestCount = entry.value;
      }
    }
    return best;
  }

  static int _unquotedCount(String line, String delimiter) {
    var quoted = false;
    var count = 0;
    for (var i = 0; i < line.length; i++) {
      final ch = line[i];
      if (ch == '"') {
        quoted = !quoted;
      } else if (!quoted && ch == delimiter) {
        count++;
      }
    }
    return count;
  }

  static List<CsvRecord> _records(String body, String delimiter) {
    final records = <CsvRecord>[];
    var cells = <String>[];
    final value = StringBuffer();
    var quoted = false;
    var line = 1;
    var start = 1;
    var i = 0;
    void endCell() {
      cells.add(value.toString().trim());
      value.clear();
    }

    while (i < body.length) {
      final ch = body[i];
      if (quoted) {
        if (ch == '"') {
          if (i + 1 < body.length && body[i + 1] == '"') {
            value.write('"');
            i += 2;
            continue;
          }
          quoted = false;
        } else {
          if (ch == '\n') line++;
          value.write(ch);
        }
        i++;
        continue;
      }
      if (ch == '"' && value.toString().trim().isEmpty) {
        value.clear();
        quoted = true;
      } else if (ch == delimiter) {
        endCell();
      } else if (ch == '\n') {
        endCell();
        records.add(CsvRecord(start, cells));
        cells = <String>[];
        line++;
        start = line;
      } else {
        value.write(ch);
      }
      i++;
    }
    if (value.isNotEmpty || cells.isNotEmpty) {
      endCell();
      records.add(CsvRecord(start, cells));
    }
    return records;
  }
}
