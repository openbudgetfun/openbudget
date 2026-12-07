import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

InvoiceFacts _facts({
  String country = 'GB',
  bool registered = true,
  String? supplierAddress = '1 High Street, Leeds',
  String? vatNumber = 'GB123456789',
  String? customerAddress = '2 Low Road, York',
  String currency = 'GBP',
  List<InvoiceLineInput>? lines,
  bool sterlingKnown = true,
  int? totalInSterling,
  DateTime? issueDate,
  DateTime? supplyDate,
  bool askedForFull = false,
}) {
  final typed =
      lines ??
      const [
        InvoiceLineInput(
          quantityThousandths: 1000,
          unitPriceMinor: 120000,
          taxRateBasisPoints: 2000,
        ),
      ];
  return InvoiceFacts(
    countryCode: country,
    taxRegistered: registered,
    supplierName: 'Acme Ltd',
    supplierAddress: supplierAddress,
    supplierTaxNumber: vatNumber,
    customerName: 'Customer Co',
    customerAddress: customerAddress,
    currencyCode: currency,
    lineDescriptions: [for (final _ in typed) 'Design work'],
    lines: typed,
    totals: computeInvoiceTotals(typed),
    issueDate: issueDate ?? DateTime.utc(2026, 12, 6),
    supplyDate: supplyDate,
    taxInTaxCurrencyKnown: sterlingKnown,
    totalInTaxCurrencyMinor: totalInSterling,
    customerAskedForFull: askedForFull,
  );
}

const _gross250 = InvoiceLineInput(
  quantityThousandths: 1000,
  unitPriceMinor: 25000,
  taxKind: InvoiceTaxKind.zeroRated,
);
const _gross25001 = InvoiceLineInput(
  quantityThousandths: 1000,
  unitPriceMinor: 25001,
  taxKind: InvoiceTaxKind.zeroRated,
);

void main() {
  group('UK VAT invoices', () {
    test('a complete invoice over £250 is a full VAT invoice', () {
      final check = checkInvoice(_facts());

      expect(check.ready, isTrue);
      expect(check.form, InvoiceForm.fullVat);
    });

    test('needs the seller address and VAT number', () {
      final check = checkInvoice(_facts(supplierAddress: '', vatNumber: null));

      expect(check.missing, [
        InvoiceRequirement.supplierAddress,
        InvoiceRequirement.supplierTaxNumber,
      ]);
    });

    test('T4.1: £250.00 may be simplified, £250.01 needs a full invoice', () {
      final at250 = checkInvoice(
        _facts(customerAddress: null, lines: const [_gross250]),
      );
      final over = checkInvoice(
        _facts(customerAddress: null, lines: const [_gross25001]),
      );

      expect(at250.form, InvoiceForm.simplifiedVat);
      expect(at250.ready, isTrue);
      expect(over.form, InvoiceForm.fullVat);
      expect(over.missing, [InvoiceRequirement.customerAddress]);
    });

    test('T4.1: a customer who asks gets a full invoice at £100', () {
      final check = checkInvoice(
        _facts(
          customerAddress: null,
          askedForFull: true,
          lines: const [
            InvoiceLineInput(quantityThousandths: 1000, unitPriceMinor: 10000),
          ],
        ),
      );

      expect(check.form, InvoiceForm.fullVat);
      expect(check.missing, [InvoiceRequirement.customerAddress]);
    });

    test('exempt supplies cannot go on a simplified invoice', () {
      final check = checkInvoice(
        _facts(
          customerAddress: null,
          lines: const [
            InvoiceLineInput(
              quantityThousandths: 1000,
              unitPriceMinor: 1000,
              taxKind: InvoiceTaxKind.exempt,
            ),
          ],
        ),
      );

      expect(check.form, InvoiceForm.fullVat);
    });

    test('T4.2: a USD invoice with VAT needs the VAT in sterling', () {
      final check = checkInvoice(
        _facts(currency: 'USD', sterlingKnown: false),
      );

      expect(check.missing, contains(InvoiceRequirement.sterlingTax));
    });

    test('warns when issued more than 30 days after the tax point', () {
      final onTime = checkInvoice(
        _facts(
          supplyDate: DateTime.utc(2026, 11, 6),
          issueDate: DateTime.utc(2026, 12, 6),
        ),
      );
      final late = checkInvoice(
        _facts(
          supplyDate: DateTime.utc(2026, 11, 5),
          issueDate: DateTime.utc(2026, 12, 6),
        ),
      );

      expect(onTime.warnings, isEmpty);
      expect(late.warnings, [InvoiceWarning.issuedLate]);
    });

    test('reverse charge lines print the note', () {
      final check = checkInvoice(
        _facts(
          lines: const [
            InvoiceLineInput(
              quantityThousandths: 1000,
              unitPriceMinor: 50000,
              taxKind: InvoiceTaxKind.reverseCharge,
            ),
          ],
        ),
      );

      expect(check.notes, [ukVatInvoiceRules.reverseChargeNote]);
    });
  });

  group('plain invoices', () {
    test('a seller who is not VAT registered needs no VAT number', () {
      final check = checkInvoice(
        _facts(
          registered: false,
          vatNumber: null,
          supplierAddress: null,
          lines: const [
            InvoiceLineInput(
              quantityThousandths: 1000,
              unitPriceMinor: 1000,
              taxKind: InvoiceTaxKind.noTax,
            ),
          ],
        ),
      );

      expect(check.form, InvoiceForm.plain);
      expect(check.ready, isTrue);
    });

    test('warns when charging VAT without being registered', () {
      final check = checkInvoice(_facts(registered: false));

      expect(check.warnings, [InvoiceWarning.taxWithoutRegistration]);
    });

    test('other countries use the plain checks', () {
      final check = checkInvoice(
        _facts(country: 'US', vatNumber: null, customerAddress: null),
      );

      expect(check.form, InvoiceForm.plain);
      expect(check.ready, isTrue);
    });

    test('a zero total cannot be issued', () {
      final check = checkInvoice(
        _facts(
          lines: const [
            InvoiceLineInput(quantityThousandths: 0, unitPriceMinor: 1000),
          ],
        ),
      );

      expect(check.missing, contains(InvoiceRequirement.positiveTotal));
    });
  });
}
