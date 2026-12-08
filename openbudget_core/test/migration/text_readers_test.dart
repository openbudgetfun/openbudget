import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

void main() {
  group('parseAmountText', () {
    int? read(String text, {int decimals = 2, DecimalMark? mark}) =>
        parseAmountText(
          text,
          decimals: decimals,
          mark: mark ?? DecimalMark.auto,
        );

    test('reads symbols, grouping and signs exactly', () {
      expect(read(r'$84.23'), 8423);
      expect(read(r'-$1,234.56'), -123456);
      expect(read('-€197,44'), -19744);
      expect(read('kr 30,00'), 3000);
      expect(read(r'C$210.45'), 21045);
      expect(read('(58.12)'), -5812);
      expect(read('12.00-'), -1200);
      expect(read('1.234,56'), 123456);
      expect(read('1 234,56'), 123456);
      expect(read('£0.00'), 0);
      expect(read('1,234', decimals: 0), 1234);
      expect(read('2500'), 250000);
    });

    test('takes the decimal mark it is told', () {
      expect(read('1,5', mark: DecimalMark.comma), 150);
      expect(read('1.234', mark: DecimalMark.comma), 123400);
      expect(read('1,234', mark: DecimalMark.point), 123400);
    });

    test('refuses rounding and nonsense', () {
      expect(read('1.005'), isNull);
      expect(read('1.500'), 150);
      expect(read(''), isNull);
      expect(read('abc'), isNull);
      expect(read('1.2.3,4'), isNull);
      expect(read('--5'), isNull);
    });
  });

  group('parseDateText', () {
    test('reads ISO, slashes, dots and month names', () {
      expect(parseDateText('2026-08-01'), DateTime.utc(2026, 8));
      expect(parseDateText('2026-08-01T10:15:00Z'), DateTime.utc(2026, 8));
      expect(
        parseDateText('8/1/2026', order: DateOrder.monthFirst),
        DateTime.utc(2026, 8),
      );
      expect(
        parseDateText('01.08.2026', order: DateOrder.dayFirst),
        DateTime.utc(2026, 8),
      );
      expect(parseDateText('22/06/2019'), DateTime.utc(2019, 6, 22));
      expect(parseDateText('25 Dec 2026'), DateTime.utc(2026, 12, 25));
      expect(parseDateText('Dec 25, 2026'), DateTime.utc(2026, 12, 25));
      expect(
        parseDateText('8/1/26', order: DateOrder.monthFirst),
        DateTime.utc(2026, 8),
      );
      expect(parseDateText('2026-02-30'), isNull);
      expect(parseDateText('soon'), isNull);
    });

    test('decides one order for a whole column', () {
      expect(
        DateOrder.detect(['01/02/2026', '13/02/2026'], DateOrder.monthFirst),
        DateOrder.dayFirst,
      );
      expect(
        DateOrder.detect(['01/02/2026', '02/13/2026'], DateOrder.dayFirst),
        DateOrder.monthFirst,
      );
      expect(
        DateOrder.detect(['01/02/2026'], DateOrder.dayFirst),
        DateOrder.dayFirst,
      );
    });

    test('reads budget months', () {
      expect(parseMonthText('Jun 2019'), 201906);
      expect(parseMonthText('June 2019'), 201906);
      expect(parseMonthText('2019-06'), 201906);
      expect(parseMonthText('06/2019'), 201906);
      expect(parseMonthText('nope'), isNull);
    });
  });

  group('CsvTable', () {
    test('strips a BOM, keeps quoted line breaks and finds columns', () {
      final table = CsvTable.parse(
        '﻿"*Name","Memo"\r\n"Ann","line one\nline two"\r\n,\r\n"Bo","say ""hi"""',
      )!;
      expect(table.header, ['*Name', 'Memo']);
      expect(table.column(['name']), 0);
      expect(table.records, hasLength(2));
      expect(table.records.first.cells[1], 'line one\nline two');
      expect(table.records.last.line, 5);
      expect(table.records.last.cells[1], 'say "hi"');
    });

    test('picks tab and semicolon delimiters from the header', () {
      expect(CsvTable.parse('a\tb\n1,5\t2')!.records.single.cells, [
        '1,5',
        '2',
      ]);
      expect(CsvTable.parse('a;b\n1,5;2')!.delimiter, ';');
    });

    test('has no table without a header', () {
      expect(CsvTable.parse('  \n'), isNull);
    });
  });
}
