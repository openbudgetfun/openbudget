import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

InvoiceLineInput _line(
  int unitPriceMinor, {
  int quantity = 1000,
  int rate = 2000,
  int discount = 0,
  InvoiceTaxKind kind = InvoiceTaxKind.standard,
}) => InvoiceLineInput(
  quantityThousandths: quantity,
  unitPriceMinor: unitPriceMinor,
  taxRateBasisPoints: rate,
  discountBasisPoints: discount,
  taxKind: kind,
);

void main() {
  group('computeInvoiceTotals', () {
    test('T3.1: net 1,200.00 at 20% is VAT 240.00 and gross 1,440.00', () {
      final totals = computeInvoiceTotals([_line(120000)]);

      expect(totals.subtotalMinor, 120000);
      expect(totals.taxMinor, 24000);
      expect(totals.totalMinor, 144000);
    });

    test('T4.4: two rates keep their own net bases and tax', () {
      final totals = computeInvoiceTotals([
        _line(10000, rate: 1900),
        _line(5000, rate: 700),
      ]);

      expect(totals.taxMinor, 1900 + 350);
      expect(totals.totalMinor, 17250);
      expect(totals.summary, hasLength(2));
      expect(totals.summary[0].netMinor, 10000);
      expect(totals.summary[0].taxMinor, 1900);
      expect(totals.summary[1].netMinor, 5000);
      expect(totals.summary[1].taxMinor, 350);
    });

    test('T9: three 0.10 lines at 5% round per line to 0.03, per invoice '
        'to 0.02', () {
      final lines = [
        _line(10, rate: 500),
        _line(10, rate: 500),
        _line(10, rate: 500),
      ];

      final perLine = computeInvoiceTotals(lines);
      final perInvoice = computeInvoiceTotals(
        lines,
        rounding: InvoiceTaxRounding.perInvoice,
      );

      expect(perLine.taxMinor, 3);
      expect(perInvoice.taxMinor, 2);
      // The lines still add up to the totals.
      expect(
        perInvoice.lines.fold<int>(0, (sum, line) => sum + line.taxMinor),
        2,
      );
    });

    test('quantity in thousandths and a discount round once, half up', () {
      // 2.5 x 3.33 = 8.325, less 10% = 7.4925 -> 7.49.
      final totals = computeInvoiceTotals([
        _line(333, quantity: 2500, discount: 1000, rate: 0),
      ]);

      expect(totals.subtotalMinor, 749);
    });

    test('tax inclusive prices take the VAT out of the gross', () {
      // 120.00 gross at 20%: VAT 20.00, net 100.00.
      final totals = computeInvoiceTotals([_line(12000)], taxInclusive: true);

      expect(totals.totalMinor, 12000);
      expect(totals.taxMinor, 2000);
      expect(totals.subtotalMinor, 10000);
    });

    test('zero rated, exempt and reverse charge lines carry no tax', () {
      final totals = computeInvoiceTotals([
        _line(1000, kind: InvoiceTaxKind.zeroRated),
        _line(1000, kind: InvoiceTaxKind.exempt),
        _line(1000, kind: InvoiceTaxKind.reverseCharge),
      ]);

      expect(totals.taxMinor, 0);
      expect(totals.summary.map((row) => row.taxKind), [
        InvoiceTaxKind.zeroRated,
        InvoiceTaxKind.exempt,
        InvoiceTaxKind.reverseCharge,
      ]);
    });

    test('a discount line may be negative', () {
      final totals = computeInvoiceTotals([_line(10000), _line(-1000)]);

      expect(totals.subtotalMinor, 9000);
      expect(totals.taxMinor, 1800);
    });

    test('refuses a discount over 100%', () {
      expect(
        () => computeInvoiceTotals([_line(100, discount: 10001)]),
        throwsArgumentError,
      );
    });
  });

  group('quantities and rates', () {
    test('parse and format exact quantities', () {
      expect(parseQuantityThousandths('1'), 1000);
      expect(parseQuantityThousandths('1.5'), 1500);
      expect(parseQuantityThousandths('0.125'), 125);
      expect(parseQuantityThousandths('1.2345'), isNull);
      expect(parseQuantityThousandths('-1'), isNull);
      expect(parseQuantityThousandths('1,000'), isNull);
      expect(formatQuantityThousandths(1500), '1.5');
      expect(formatQuantityThousandths(2000), '2');
      expect(formatQuantityThousandths(125), '0.125');
    });

    test('format rates', () {
      expect(formatInvoiceRateBasisPoints(2000), '20');
      expect(formatInvoiceRateBasisPoints(550), '5.5');
      expect(formatInvoiceRateBasisPoints(0), '0');
    });
  });
}
