import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

void main() {
  const format = InvoiceNumberFormat();

  test('formats a zero-padded counter after the prefix', () {
    expect(format.format(42), 'INV-0042');
    expect(format.format(12345), 'INV-12345');
    expect(() => format.format(0), throwsArgumentError);
  });

  test('reads the counter back only from the same series', () {
    expect(format.counterOf('INV-0042'), 42);
    expect(format.counterOf('INV-42A'), isNull);
    expect(format.counterOf('CR-0042'), isNull);
    expect(format.counterOf('INV-'), isNull);
  });

  test('carries on after imported numbers, never moving back', () {
    expect(
      nextCounterAfter(
        ['INV-0007', 'INV-0042', 'CR-0099', 'old-1'],
        format: format,
        currentNext: 1,
      ),
      43,
    );
    expect(
      nextCounterAfter(['INV-0042'], format: format, currentNext: 100),
      100,
    );
  });

  test('guesses a series from the last number used elsewhere', () {
    final series = seriesFromLastNumber('ACME-2026-117')!;

    expect(series.format.prefix, 'ACME-2026-');
    expect(series.format.width, 3);
    expect(series.next, 118);
    expect(series.format.format(series.next), 'ACME-2026-118');
    expect(seriesFromLastNumber('no digits'), isNull);
  });

  test('prefixes must be short and printable', () {
    expect(isValidInvoicePrefix('INV-'), isTrue);
    expect(isValidInvoicePrefix(''), isTrue);
    expect(isValidInvoicePrefix(' INV'), isFalse);
    expect(isValidInvoicePrefix('A' * 21), isFalse);
    expect(isValidInvoicePrefix('IN\nV'), isFalse);
  });
}
