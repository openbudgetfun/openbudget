/// Invoice line and total arithmetic in integer minor units.
///
/// Every amount is an integer in the invoice currency's minor unit. A
/// quantity is held in thousandths (`1500` is 1.5) and rates in basis points
/// (`2000` is 20%), so no binary floating point touches money. Each rounding
/// step is half up on the absolute value, the rule the double-entry-ledger
/// skill sets for documents.
library;

/// How a line is treated for VAT or sales tax.
enum InvoiceTaxKind {
  /// Taxed at the line's rate.
  standard,

  /// Taxable at 0%. Still shown on a UK VAT invoice at 0%.
  zeroRated,

  /// Exempt from VAT. A UK simplified invoice cannot include it.
  exempt,

  /// The customer accounts for the VAT; the invoice shows no tax and must say
  /// so.
  reverseCharge,

  /// Outside the scope of VAT, or the seller is not registered.
  noTax,
}

/// Whether a VAT total is rounded per line or once per rate on the invoice.
///
/// The document records its method so a reprint never changes a figure
/// (ledger skill test vector T9).
enum InvoiceTaxRounding {
  /// Round each line's tax, then add the lines.
  perLine,

  /// Add the net amounts of each rate, then round the tax once.
  perInvoice,
}

/// One line as typed: what is sold, how many, at what price and tax.
class InvoiceLineInput {
  /// Creates a line.
  const InvoiceLineInput({
    required this.quantityThousandths,
    required this.unitPriceMinor,
    this.discountBasisPoints = 0,
    this.taxRateBasisPoints = 0,
    this.taxKind = InvoiceTaxKind.standard,
  });

  /// The quantity in thousandths: `1000` is one, `1500` is one and a half.
  final int quantityThousandths;

  /// The price of one unit in minor units. Excludes tax unless the invoice
  /// is tax inclusive. May be negative for a discount line.
  final int unitPriceMinor;

  /// A percentage discount in basis points, from 0 to 10000.
  final int discountBasisPoints;

  /// The tax rate in basis points. Ignored unless [taxKind] is
  /// [InvoiceTaxKind.standard].
  final int taxRateBasisPoints;

  /// How the line is taxed.
  final InvoiceTaxKind taxKind;

  /// The rate that actually applies: zero for every kind but standard.
  int get effectiveRateBasisPoints =>
      taxKind == InvoiceTaxKind.standard ? taxRateBasisPoints : 0;
}

/// The worked amounts of one line.
class InvoiceLineAmounts {
  /// Creates worked line amounts.
  const InvoiceLineAmounts({
    required this.netMinor,
    required this.taxMinor,
  });

  /// The amount excluding tax.
  final int netMinor;

  /// The tax on the line.
  final int taxMinor;

  /// The amount including tax.
  int get grossMinor => netMinor + taxMinor;
}

/// Net and tax for one rate and kind, as a VAT summary row shows them.
class InvoiceTaxSummaryRow {
  /// Creates a summary row.
  const InvoiceTaxSummaryRow({
    required this.taxKind,
    required this.rateBasisPoints,
    required this.netMinor,
    required this.taxMinor,
  });

  /// The lines' tax kind.
  final InvoiceTaxKind taxKind;

  /// The rate in basis points (0 for every kind but standard).
  final int rateBasisPoints;

  /// The net amount at this rate.
  final int netMinor;

  /// The tax at this rate.
  final int taxMinor;

  /// The gross amount at this rate.
  int get grossMinor => netMinor + taxMinor;
}

/// An invoice's worked lines and totals.
class InvoiceTotals {
  /// Creates worked totals.
  const InvoiceTotals({
    required this.lines,
    required this.summary,
  });

  /// The worked amounts of each line, in input order.
  final List<InvoiceLineAmounts> lines;

  /// One row per tax kind and rate, in the order first used.
  final List<InvoiceTaxSummaryRow> summary;

  /// The total excluding tax.
  int get subtotalMinor => lines.fold(0, (sum, line) => sum + line.netMinor);

  /// The total tax.
  int get taxMinor => lines.fold(0, (sum, line) => sum + line.taxMinor);

  /// The total payable.
  int get totalMinor => subtotalMinor + taxMinor;
}

/// Largest quantity accepted, in thousandths (one billion units).
const maxInvoiceQuantityThousandths = 1000000000000;

/// Works out every line and the totals of an invoice.
///
/// When [taxInclusive] is true, unit prices include tax and the tax is taken
/// out of each gross amount: `gross x rate / (1 + rate)`. With
/// [InvoiceTaxRounding.perInvoice], each rate's tax is rounded once from the
/// rate's summed amount and the rounding residue goes to the rate's largest
/// line, so the lines always add up to the totals.
///
/// Throws [ArgumentError] for a negative quantity, a discount outside
/// 0..100% or a negative rate.
InvoiceTotals computeInvoiceTotals(
  List<InvoiceLineInput> inputs, {
  bool taxInclusive = false,
  InvoiceTaxRounding rounding = InvoiceTaxRounding.perLine,
}) {
  inputs.forEach(_checkLine);

  final amounts = [for (final input in inputs) lineAmountMinor(input)];
  final lineTax = <int>[
    for (var i = 0; i < inputs.length; i++)
      _taxOn(amounts[i], inputs[i].effectiveRateBasisPoints, taxInclusive),
  ];

  // Group lines by kind and rate, in first-use order.
  final groups = <(InvoiceTaxKind, int), List<int>>{};
  for (var i = 0; i < inputs.length; i++) {
    final key = (inputs[i].taxKind, inputs[i].effectiveRateBasisPoints);
    groups.putIfAbsent(key, () => <int>[]).add(i);
  }

  if (rounding == InvoiceTaxRounding.perInvoice) {
    for (final entry in groups.entries) {
      final indexes = entry.value;
      final rate = entry.key.$2;
      final groupAmount = indexes.fold(0, (sum, i) => sum + amounts[i]);
      final groupTax = _taxOn(groupAmount, rate, taxInclusive);
      final lineSum = indexes.fold(0, (sum, i) => sum + lineTax[i]);
      final residue = groupTax - lineSum;
      if (residue != 0) {
        var largest = indexes.first;
        for (final i in indexes) {
          if (amounts[i].abs() > amounts[largest].abs()) largest = i;
        }
        lineTax[largest] += residue;
      }
    }
  }

  final lines = <InvoiceLineAmounts>[
    for (var i = 0; i < inputs.length; i++)
      InvoiceLineAmounts(
        netMinor: taxInclusive ? amounts[i] - lineTax[i] : amounts[i],
        taxMinor: lineTax[i],
      ),
  ];

  final summary = <InvoiceTaxSummaryRow>[
    for (final entry in groups.entries)
      InvoiceTaxSummaryRow(
        taxKind: entry.key.$1,
        rateBasisPoints: entry.key.$2,
        netMinor: entry.value.fold(0, (sum, i) => sum + lines[i].netMinor),
        taxMinor: entry.value.fold(0, (sum, i) => sum + lines[i].taxMinor),
      ),
  ];

  return InvoiceTotals(lines: lines, summary: summary);
}

/// A line's amount before tax is split out: quantity times unit price, less
/// the discount, rounded half up once.
int lineAmountMinor(InvoiceLineInput input) {
  _checkLine(input);
  // quantity/1000 x price x (10000 - discount)/10000, as one fraction.
  final numerator =
      BigInt.from(input.quantityThousandths) *
      BigInt.from(input.unitPriceMinor) *
      BigInt.from(10000 - input.discountBasisPoints);
  return _roundHalfUpSigned(numerator, BigInt.from(1000 * 10000));
}

int _taxOn(int amountMinor, int rateBasisPoints, bool taxInclusive) {
  if (rateBasisPoints == 0 || amountMinor == 0) return 0;
  final amount = BigInt.from(amountMinor);
  final rate = BigInt.from(rateBasisPoints);
  return taxInclusive
      ? _roundHalfUpSigned(amount * rate, BigInt.from(10000) + rate)
      : _roundHalfUpSigned(amount * rate, BigInt.from(10000));
}

void _checkLine(InvoiceLineInput input) {
  if (input.quantityThousandths < 0 ||
      input.quantityThousandths > maxInvoiceQuantityThousandths) {
    throw ArgumentError.value(
      input.quantityThousandths,
      'quantityThousandths',
      'must be between 0 and $maxInvoiceQuantityThousandths',
    );
  }
  if (input.discountBasisPoints < 0 || input.discountBasisPoints > 10000) {
    throw ArgumentError.value(
      input.discountBasisPoints,
      'discountBasisPoints',
      'must be between 0 and 10000',
    );
  }
  if (input.taxRateBasisPoints < 0 || input.taxRateBasisPoints > 10000) {
    throw ArgumentError.value(
      input.taxRateBasisPoints,
      'taxRateBasisPoints',
      'must be between 0 and 10000',
    );
  }
}

/// Rounds `numerator / denominator` half up on the absolute value.
int _roundHalfUpSigned(BigInt numerator, BigInt denominator) {
  final magnitude =
      (numerator.abs() * BigInt.two + denominator) ~/
      (denominator * BigInt.two);
  final result = numerator.isNegative ? -magnitude : magnitude;
  return result.toInt();
}

/// Parses an exact decimal quantity such as `"1.5"` into thousandths.
///
/// Returns null for signs, more than three decimal places, separators or
/// anything else that is not a plain non-negative decimal.
int? parseQuantityThousandths(String text) {
  final trimmed = text.trim();
  if (!RegExp(r'^\d+(\.\d{1,3})?$').hasMatch(trimmed)) return null;
  final dot = trimmed.indexOf('.');
  final whole = int.parse(dot < 0 ? trimmed : trimmed.substring(0, dot));
  final fraction = dot < 0
      ? 0
      : int.parse(trimmed.substring(dot + 1).padRight(3, '0'));
  final value = whole * 1000 + fraction;
  return value > maxInvoiceQuantityThousandths ? null : value;
}

/// Writes a quantity in thousandths as a short decimal: `1500` is `"1.5"`.
String formatQuantityThousandths(int thousandths) {
  final whole = thousandths ~/ 1000;
  final fraction = (thousandths % 1000).toString().padLeft(3, '0');
  final trimmed = fraction.replaceFirst(RegExp(r'0+$'), '');
  return trimmed.isEmpty ? '$whole' : '$whole.$trimmed';
}

/// Writes a rate in basis points as a percentage: `2000` is `"20"`, `550`
/// is `"5.5"`.
String formatInvoiceRateBasisPoints(int basisPoints) {
  final whole = basisPoints ~/ 100;
  final fraction = (basisPoints % 100).toString().padLeft(2, '0');
  final trimmed = fraction.replaceFirst(RegExp(r'0+$'), '');
  return trimmed.isEmpty ? '$whole' : '$whole.$trimmed';
}
