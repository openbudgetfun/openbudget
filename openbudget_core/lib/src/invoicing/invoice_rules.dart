/// What an invoice must show before it can be issued, by country.
///
/// Rule data carries its source and the date it was checked, as the
/// double-entry-ledger skill asks. Only the UK has VAT invoice rules here;
/// every other country gets the plain checks any invoice needs (who is
/// selling, who is buying, what, and a total). German e-invoices and
/// Nigerian clearance are later work (`docs/accounting-roadmap.md`).
library;

import 'package:openbudget_core/src/invoicing/invoice_math.dart';

/// Something an invoice is missing.
enum InvoiceRequirement {
  /// The seller's trading or legal name.
  supplierName,

  /// The seller's address. UK VAT invoices need it.
  supplierAddress,

  /// The seller's VAT registration number. UK VAT invoices need it.
  supplierTaxNumber,

  /// Who the invoice is to.
  customerName,

  /// The customer's address. A full UK VAT invoice needs it.
  customerAddress,

  /// At least one line.
  lines,

  /// Every line needs a description.
  lineDescription,

  /// The total must be above zero; a negative invoice is a credit note.
  positiveTotal,

  /// A UK VAT invoice in another currency must show the VAT in sterling,
  /// and no exchange rate was found.
  sterlingTax,
}

/// A point the person should know about that does not stop the invoice.
enum InvoiceWarning {
  /// A UK VAT invoice is due within 30 days of the tax point.
  issuedLate,

  /// The invoice has a VAT rate but the business is not VAT registered.
  taxWithoutRegistration,
}

/// The form of invoice the rules produce.
enum InvoiceForm {
  /// A UK full VAT invoice.
  fullVat,

  /// A UK simplified VAT invoice (£250 or less including VAT).
  simplifiedVat,

  /// Any other invoice: no VAT invoice rules apply.
  plain,
}

/// One country's VAT invoice rules, with where they come from.
class VatInvoiceRules {
  /// Creates a rule set.
  const VatInvoiceRules({
    required this.countryCode,
    required this.taxCurrencyCode,
    required this.simplifiedLimitMinor,
    required this.issueWithinDays,
    required this.reverseChargeNote,
    required this.sources,
    required this.checkedOn,
  });

  /// ISO country code.
  final String countryCode;

  /// The currency the VAT total must be shown in.
  final String taxCurrencyCode;

  /// The largest VAT-inclusive total a simplified invoice may have.
  final int simplifiedLimitMinor;

  /// Days after the tax point by which the invoice is due.
  final int issueWithinDays;

  /// Printed on an invoice with reverse-charge lines.
  final String reverseChargeNote;

  /// Where each rule comes from.
  final List<String> sources;

  /// When the sources were read.
  final DateTime checkedOn;
}

/// UK VAT invoice rules, read on 6 December 2026.
///
/// - Full invoice particulars: VATREC5010 (primary).
/// - Simplified invoice at £250 or less including VAT, no exempt supplies:
///   VATREC16042 (primary).
/// - VAT total in sterling, other amounts in any currency; sequential
///   number from one or more series: Notice 700/21 section 4.1 (primary).
/// - 30 days from the tax point to issue: VAT Regulations 1995 reg 13(5),
///   VATREC6010 (primary).
/// - Reverse charge wording follows HMRC's construction reverse charge
///   guidance (secondary for other reverse-charge supplies).
final ukVatInvoiceRules = VatInvoiceRules(
  countryCode: 'GB',
  taxCurrencyCode: 'GBP',
  simplifiedLimitMinor: 25000,
  issueWithinDays: 30,
  reverseChargeNote: 'Reverse charge: customer to pay the VAT to HMRC',
  sources: const [
    'https://www.gov.uk/hmrc-internal-manuals/vat-trader-records/vatrec5010',
    'https://www.gov.uk/hmrc-internal-manuals/vat-trader-records/vatrec16042',
    'https://www.gov.uk/guidance/record-keeping-for-vat-notice-70021',
    'https://www.gov.uk/hmrc-internal-manuals/vat-trader-records/vatrec6010',
  ],
  checkedOn: DateTime.utc(2026, 12, 6),
);

/// The VAT invoice rules for [countryCode], or null where none are kept.
VatInvoiceRules? vatInvoiceRulesFor(String countryCode) =>
    countryCode.toUpperCase() == 'GB' ? ukVatInvoiceRules : null;

/// The facts the checks read.
class InvoiceFacts {
  /// Creates facts.
  const InvoiceFacts({
    required this.countryCode,
    required this.taxRegistered,
    required this.supplierName,
    required this.supplierAddress,
    required this.supplierTaxNumber,
    required this.customerName,
    required this.customerAddress,
    required this.currencyCode,
    required this.lineDescriptions,
    required this.lines,
    required this.totals,
    required this.issueDate,
    this.supplyDate,
    this.taxInTaxCurrencyKnown = true,
    this.totalInTaxCurrencyMinor,
    this.customerAskedForFull = false,
  });

  /// The seller's country.
  final String countryCode;

  /// Whether the seller is VAT registered.
  final bool taxRegistered;

  /// Seller's name, address and VAT number. Blank counts as missing.
  final String? supplierName;

  /// Seller's address.
  final String? supplierAddress;

  /// Seller's VAT number.
  final String? supplierTaxNumber;

  /// Customer's name.
  final String? customerName;

  /// Customer's address.
  final String? customerAddress;

  /// Invoice currency.
  final String currencyCode;

  /// Each line's description, in order.
  final List<String> lineDescriptions;

  /// Each line as typed.
  final List<InvoiceLineInput> lines;

  /// The worked totals.
  final InvoiceTotals totals;

  /// Date of issue.
  final DateTime issueDate;

  /// Tax point, when it differs from the issue date.
  final DateTime? supplyDate;

  /// Whether the VAT total in the tax currency could be worked out.
  final bool taxInTaxCurrencyKnown;

  /// The total in the tax currency, when the invoice is in another one.
  final int? totalInTaxCurrencyMinor;

  /// A UK customer may always ask for a full VAT invoice.
  final bool customerAskedForFull;
}

/// The outcome of checking an invoice.
class InvoiceCheck {
  /// Creates a check outcome.
  const InvoiceCheck({
    required this.form,
    required this.missing,
    required this.warnings,
    this.notes = const [],
  });

  /// The form the invoice takes.
  final InvoiceForm form;

  /// What must be added before the invoice can be issued.
  final List<InvoiceRequirement> missing;

  /// What the person should know.
  final List<InvoiceWarning> warnings;

  /// Wording the invoice must print, such as a reverse-charge note.
  final List<String> notes;

  /// Whether the invoice can be issued.
  bool get ready => missing.isEmpty;
}

bool _blank(String? text) => text == null || text.trim().isEmpty;

/// Checks an invoice against the plain rules and, where the seller is
/// VAT registered in a country with rules here, its VAT invoice rules.
InvoiceCheck checkInvoice(InvoiceFacts facts) {
  final missing = <InvoiceRequirement>[];
  final warnings = <InvoiceWarning>[];
  final notes = <String>[];

  if (_blank(facts.supplierName)) missing.add(InvoiceRequirement.supplierName);
  if (_blank(facts.customerName)) missing.add(InvoiceRequirement.customerName);
  if (facts.lines.isEmpty) missing.add(InvoiceRequirement.lines);
  if (facts.lineDescriptions.any(_blank)) {
    missing.add(InvoiceRequirement.lineDescription);
  }
  if (facts.totals.totalMinor <= 0) {
    missing.add(InvoiceRequirement.positiveTotal);
  }

  final charged = facts.lines.any(
    (line) =>
        line.taxKind == InvoiceTaxKind.standard && line.taxRateBasisPoints > 0,
  );
  final rules = vatInvoiceRulesFor(facts.countryCode);
  if (!facts.taxRegistered) {
    if (charged) warnings.add(InvoiceWarning.taxWithoutRegistration);
    return InvoiceCheck(
      form: InvoiceForm.plain,
      missing: missing,
      warnings: warnings,
    );
  }
  if (rules == null) {
    return InvoiceCheck(
      form: InvoiceForm.plain,
      missing: missing,
      warnings: warnings,
    );
  }

  if (_blank(facts.supplierAddress)) {
    missing.add(InvoiceRequirement.supplierAddress);
  }
  if (_blank(facts.supplierTaxNumber)) {
    missing.add(InvoiceRequirement.supplierTaxNumber);
  }
  if (facts.currencyCode.toUpperCase() != rules.taxCurrencyCode &&
      facts.totals.taxMinor != 0 &&
      !facts.taxInTaxCurrencyKnown) {
    missing.add(InvoiceRequirement.sterlingTax);
  }

  final hasExempt = facts.lines.any(
    (line) => line.taxKind == InvoiceTaxKind.exempt,
  );
  final totalInTaxCurrency =
      facts.currencyCode.toUpperCase() == rules.taxCurrencyCode
      ? facts.totals.totalMinor
      : facts.totalInTaxCurrencyMinor;
  final simplified =
      !facts.customerAskedForFull &&
      !hasExempt &&
      totalInTaxCurrency != null &&
      totalInTaxCurrency <= rules.simplifiedLimitMinor &&
      _blank(facts.customerAddress);
  if (!simplified && _blank(facts.customerAddress)) {
    missing.add(InvoiceRequirement.customerAddress);
  }

  final taxPoint = facts.supplyDate ?? facts.issueDate;
  final deadline = DateTime.utc(
    taxPoint.year,
    taxPoint.month,
    taxPoint.day + rules.issueWithinDays,
  );
  if (facts.issueDate.isAfter(deadline)) {
    warnings.add(InvoiceWarning.issuedLate);
  }

  if (facts.lines.any((line) => line.taxKind == InvoiceTaxKind.reverseCharge)) {
    notes.add(rules.reverseChargeNote);
  }

  return InvoiceCheck(
    form: simplified ? InvoiceForm.simplifiedVat : InvoiceForm.fullVat,
    missing: missing,
    warnings: warnings,
    notes: notes,
  );
}
