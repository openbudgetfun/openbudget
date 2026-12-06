import 'dart:io';
import 'dart:typed_data';

import 'package:openbudget_core/openbudget_core.dart'
    show formatQuantityThousandths, ukVatInvoiceRules;
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/invoices/invoice_format.dart';
import 'package:pdf/pdf.dart';
import 'package:pdf/widgets.dart' as pw;

/// Everything one invoice PDF prints.
class InvoicePdfData {
  /// Creates the data for one PDF.
  const InvoicePdfData({
    required this.invoice,
    required this.lines,
    required this.taxSummary,
    required this.profile,
    required this.form,
    required this.notes,
    this.logo,
  });

  /// The issued (or voided) invoice, with its supplier and customer copies.
  final Invoice invoice;

  /// Its lines, in order.
  final List<InvoiceLine> lines;

  /// One row per tax kind and rate.
  final List<InvoiceTaxSummaryView> taxSummary;

  /// Brand, contact and payment details.
  final InvoiceProfile profile;

  /// `fullVat`, `simplifiedVat` or `plain`.
  final String form;

  /// Wording the invoice must print, such as a reverse-charge note.
  final List<String> notes;

  /// The logo's bytes, a PNG or JPEG.
  final Uint8List? logo;
}

/// The face the PDF embeds. Loaded once per process.
///
/// Skribble Noto covers Latin, Greek and Cyrillic and every currency symbol
/// the app supports. The Recursive-based Skribble faces overflow the `pdf`
/// package's glyph reader, so headings use size and colour, not weight.
class InvoicePdfFonts {
  InvoicePdfFonts._(this.regular);

  /// Every piece of text.
  final pw.Font regular;

  static InvoicePdfFonts? _cached;

  /// Loads the face from `assets/fonts`, relative to the server's working
  /// directory (the package root, or `/app` in the image).
  static Future<InvoicePdfFonts> load() async {
    final cached = _cached;
    if (cached != null) return cached;
    final regular = await File(
      'assets/fonts/SkribbleNoto-Regular.ttf',
    ).readAsBytes();
    return _cached = InvoicePdfFonts._(
      pw.Font.ttf(ByteData.sublistView(regular)),
    );
  }
}

/// Draws a branded A4 invoice.
abstract final class InvoicePdf {
  static const _ink = PdfColor.fromInt(0xFF1F1A2E);
  static const _muted = PdfColor.fromInt(0xFF6B6478);
  static const _rule = PdfColor.fromInt(0xFFE4DFEA);

  /// The PDF's bytes.
  static Future<Uint8List> render(InvoicePdfData data) async {
    final fonts = await InvoicePdfFonts.load();
    final accent = _accent(data.profile.accentColor);
    final invoice = data.invoice;
    final currency = invoice.currencyCode;
    String money(int minor) => InvoiceFormat.money(minor, currency);

    final document = pw.Document(
      title: 'Invoice ${invoice.number ?? ''}'.trim(),
      author: invoice.supplierName ?? data.profile.tradingName,
      creator: 'OpenBudget',
      theme: pw.ThemeData.withFont(base: fonts.regular, bold: fonts.regular),
    );

    final title = switch (data.form) {
      'fullVat' || 'simplifiedVat' => 'VAT invoice',
      _ => 'Invoice',
    };
    final voided = invoice.status == InvoiceStatus.voided;
    final logo = data.logo == null ? null : pw.MemoryImage(data.logo!);

    pw.Widget label(String text) => pw.Text(
      text.toUpperCase(),
      style: const pw.TextStyle(
        fontSize: 7.5,
        color: _muted,
        letterSpacing: 0.8,
      ),
    );
    pw.Widget body(String text, {bool bold = false, PdfColor? color}) =>
        pw.Text(
          text,
          style: pw.TextStyle(
            fontSize: 9.5,
            fontWeight: bold ? pw.FontWeight.bold : pw.FontWeight.normal,
            color: color ?? _ink,
          ),
        );

    final meta = <(String, String)>[
      ('Invoice number', invoice.number ?? 'Draft'),
      ('Date of issue', InvoiceFormat.date(invoice.issueDate)),
      if (invoice.supplyDate != null && invoice.supplyDate != invoice.issueDate)
        ('Tax point', InvoiceFormat.date(invoice.supplyDate!)),
      ('Due', InvoiceFormat.date(invoice.dueDate)),
      if (invoice.reference != null && invoice.reference!.trim().isNotEmpty)
        ('Reference', invoice.reference!),
    ];

    final showTax =
        invoice.taxRegistered ||
        data.lines.any((line) => line.taxRateBasisPoints > 0);

    String taxLabel(InvoiceLine line) => switch (line.taxKind) {
      InvoiceLineTaxKind.standard => InvoiceFormat.rate(
        line.taxRateBasisPoints,
      ),
      InvoiceLineTaxKind.zeroRated => '0%',
      InvoiceLineTaxKind.exempt => 'Exempt',
      InvoiceLineTaxKind.reverseCharge => 'RC',
      InvoiceLineTaxKind.noTax => '-',
    };

    String summaryLabel(InvoiceTaxSummaryView row) => switch (row.taxKind) {
      InvoiceLineTaxKind.standard =>
        'VAT at ${InvoiceFormat.rate(row.rateBasisPoints)}',
      InvoiceLineTaxKind.zeroRated => 'VAT at 0%',
      InvoiceLineTaxKind.exempt => 'Exempt',
      InvoiceLineTaxKind.reverseCharge => 'Reverse charge',
      InvoiceLineTaxKind.noTax => 'No VAT',
    };

    final headers = [
      'Description',
      'Qty',
      'Unit price',
      if (showTax) 'VAT',
      'Amount',
    ];
    final rows = [
      for (final line in data.lines)
        [
          line.description,
          formatQuantityThousandths(line.quantityThousandths),
          money(line.unitPriceMinor) +
              (line.discountBasisPoints > 0
                  ? ' (-${InvoiceFormat.rate(line.discountBasisPoints)})'
                  : ''),
          if (showTax) taxLabel(line),
          money(invoice.taxInclusive ? line.grossMinor : line.netMinor),
        ],
    ];

    final owed = invoice.totalMinor - invoice.paidMinor;
    final totals = <(String, String, bool)>[
      (
        'Subtotal${invoice.taxInclusive ? ' (excl. VAT)' : ''}',
        money(invoice.subtotalMinor),
        false,
      ),
      if (showTax)
        for (final row in data.taxSummary)
          if (row.taxKind == InvoiceLineTaxKind.standard)
            (
              '${summaryLabel(row)} on ${money(row.netMinor)}',
              money(row.taxMinor),
              false,
            ),
      if (showTax) ('Total VAT', money(invoice.taxMinor), false),
      ('Total', money(invoice.totalMinor), true),
      if (invoice.paidMinor > 0) ('Paid', money(-invoice.paidMinor), false),
      if (invoice.paidMinor > 0) ('Amount due', money(owed), true),
    ];

    final sterlingTax = invoice.taxInTaxCurrencyMinor;
    final notes = [
      ...data.notes,
      if (sterlingTax != null &&
          invoice.currencyCode.toUpperCase() !=
              ukVatInvoiceRules.taxCurrencyCode)
        _sterlingNote(invoice, sterlingTax, currency),
      if (invoice.notes != null && invoice.notes!.trim().isNotEmpty)
        invoice.notes!.trim(),
    ];

    final footerParts = [
      if (data.profile.legalName != null &&
          data.profile.legalName!.trim().isNotEmpty)
        data.profile.legalName!.trim(),
      if (data.profile.companyNumber != null &&
          data.profile.companyNumber!.trim().isNotEmpty)
        'Company number ${data.profile.companyNumber!.trim()}',
      if (invoice.supplierTaxNumber != null &&
          invoice.supplierTaxNumber!.trim().isNotEmpty)
        'VAT number ${invoice.supplierTaxNumber!.trim()}',
      if (data.profile.footer != null && data.profile.footer!.trim().isNotEmpty)
        data.profile.footer!.trim(),
    ];

    document.addPage(
      pw.MultiPage(
        pageFormat: PdfPageFormat.a4,
        margin: const pw.EdgeInsets.fromLTRB(40, 36, 40, 40),
        header: (context) => context.pageNumber == 1
            ? pw.SizedBox()
            : pw.Container(
                alignment: pw.Alignment.centerRight,
                margin: const pw.EdgeInsets.only(bottom: 12),
                child: body(
                  '${invoice.number ?? ''} · page ${context.pageNumber}',
                  color: _muted,
                ),
              ),
        footer: (context) => pw.Column(
          crossAxisAlignment: pw.CrossAxisAlignment.start,
          children: [
            pw.Divider(color: _rule, thickness: 0.6),
            pw.Text(
              footerParts.join('  ·  '),
              style: const pw.TextStyle(fontSize: 7.5, color: _muted),
            ),
          ],
        ),
        build: (context) => [
          pw.Container(height: 5, color: accent),
          pw.SizedBox(height: 18),
          pw.Row(
            crossAxisAlignment: pw.CrossAxisAlignment.start,
            children: [
              pw.Expanded(
                child: pw.Column(
                  crossAxisAlignment: pw.CrossAxisAlignment.start,
                  children: [
                    if (logo != null)
                      pw.Container(
                        height: 48,
                        width: 160,
                        alignment: pw.Alignment.centerLeft,
                        child: pw.Image(logo),
                      )
                    else
                      pw.Text(
                        invoice.supplierName ?? data.profile.tradingName,
                        style: pw.TextStyle(
                          fontSize: 18,
                          fontWeight: pw.FontWeight.bold,
                          color: accent,
                        ),
                      ),
                    pw.SizedBox(height: 14),
                    pw.Text(
                      title,
                      style: const pw.TextStyle(
                        fontSize: 24,
                        fontWeight: pw.FontWeight.bold,
                        color: _ink,
                      ),
                    ),
                    if (voided)
                      pw.Padding(
                        padding: const pw.EdgeInsets.only(top: 4),
                        child: pw.Text(
                          'VOID: this invoice was cancelled',
                          style: const pw.TextStyle(
                            fontSize: 11,
                            fontWeight: pw.FontWeight.bold,
                            color: PdfColors.red700,
                          ),
                        ),
                      ),
                  ],
                ),
              ),
              pw.SizedBox(width: 24),
              pw.Container(
                width: 190,
                child: pw.Column(
                  crossAxisAlignment: pw.CrossAxisAlignment.start,
                  children: [
                    body(
                      invoice.supplierName ?? data.profile.tradingName,
                      bold: true,
                    ),
                    if (invoice.supplierAddress != null)
                      body(invoice.supplierAddress!, color: _muted),
                    if (data.profile.email != null) body(data.profile.email!),
                    if (data.profile.phone != null) body(data.profile.phone!),
                    if (data.profile.website != null)
                      body(data.profile.website!),
                  ],
                ),
              ),
            ],
          ),
          pw.SizedBox(height: 22),
          pw.Row(
            crossAxisAlignment: pw.CrossAxisAlignment.start,
            children: [
              pw.Expanded(
                child: pw.Column(
                  crossAxisAlignment: pw.CrossAxisAlignment.start,
                  children: [
                    label('Bill to'),
                    pw.SizedBox(height: 4),
                    body(invoice.customerName ?? '', bold: true),
                    if (invoice.customerAddress != null)
                      body(invoice.customerAddress!, color: _muted),
                    if (invoice.customerTaxNumber != null)
                      body('VAT number ${invoice.customerTaxNumber}'),
                  ],
                ),
              ),
              pw.SizedBox(width: 24),
              pw.Container(
                width: 190,
                child: pw.Table(
                  columnWidths: const {
                    0: pw.FlexColumnWidth(1.1),
                    1: pw.FlexColumnWidth(),
                  },
                  children: [
                    for (final (name, value) in meta)
                      pw.TableRow(
                        children: [
                          pw.Padding(
                            padding: const pw.EdgeInsets.only(bottom: 3),
                            child: label(name),
                          ),
                          pw.Padding(
                            padding: const pw.EdgeInsets.only(bottom: 3),
                            child: body(value, bold: name == 'Due'),
                          ),
                        ],
                      ),
                  ],
                ),
              ),
            ],
          ),
          pw.SizedBox(height: 22),
          pw.TableHelper.fromTextArray(
            headers: headers,
            data: rows,
            border: null,
            headerStyle: const pw.TextStyle(
              fontSize: 8,
              fontWeight: pw.FontWeight.bold,
              color: PdfColors.white,
            ),
            headerDecoration: pw.BoxDecoration(color: accent),
            cellStyle: const pw.TextStyle(fontSize: 9.5, color: _ink),
            rowDecoration: const pw.BoxDecoration(
              border: pw.Border(
                bottom: pw.BorderSide(color: _rule, width: 0.6),
              ),
            ),
            cellPadding: const pw.EdgeInsets.symmetric(
              horizontal: 6,
              vertical: 6,
            ),
            columnWidths: {
              0: const pw.FlexColumnWidth(4),
              1: const pw.FlexColumnWidth(0.8),
              2: const pw.FlexColumnWidth(1.6),
              if (showTax) 3: const pw.FlexColumnWidth(0.9),
              (showTax ? 4 : 3): const pw.FlexColumnWidth(1.5),
            },
            cellAlignments: {
              1: pw.Alignment.centerRight,
              2: pw.Alignment.centerRight,
              3: pw.Alignment.centerRight,
              4: pw.Alignment.centerRight,
            },
            headerAlignments: {
              0: pw.Alignment.centerLeft,
              1: pw.Alignment.centerRight,
              2: pw.Alignment.centerRight,
              3: pw.Alignment.centerRight,
              4: pw.Alignment.centerRight,
            },
          ),
          pw.SizedBox(height: 12),
          pw.Row(
            children: [
              pw.Spacer(),
              pw.Container(
                width: 240,
                child: pw.Column(
                  children: [
                    for (final (name, value, strong) in totals)
                      pw.Container(
                        padding: const pw.EdgeInsets.symmetric(vertical: 3),
                        decoration: strong
                            ? const pw.BoxDecoration(
                                border: pw.Border(
                                  top: pw.BorderSide(color: _rule, width: 0.6),
                                ),
                              )
                            : null,
                        child: pw.Row(
                          children: [
                            pw.Expanded(child: body(name, bold: strong)),
                            pw.Text(
                              value,
                              style: pw.TextStyle(
                                fontSize: strong ? 12 : 9.5,
                                fontWeight: strong
                                    ? pw.FontWeight.bold
                                    : pw.FontWeight.normal,
                                color: strong ? accent : _ink,
                              ),
                            ),
                          ],
                        ),
                      ),
                  ],
                ),
              ),
            ],
          ),
          if (notes.isNotEmpty) ...[
            pw.SizedBox(height: 18),
            for (final note in notes)
              pw.Padding(
                padding: const pw.EdgeInsets.only(bottom: 4),
                child: body(note),
              ),
          ],
          if (data.profile.paymentDetails != null &&
              data.profile.paymentDetails!.trim().isNotEmpty) ...[
            pw.SizedBox(height: 18),
            pw.Container(
              padding: const pw.EdgeInsets.all(12),
              decoration: pw.BoxDecoration(
                border: pw.Border(left: pw.BorderSide(color: accent, width: 3)),
                color: const PdfColor.fromInt(0xFFF7F5FA),
              ),
              child: pw.Column(
                crossAxisAlignment: pw.CrossAxisAlignment.start,
                children: [
                  label('How to pay'),
                  pw.SizedBox(height: 4),
                  body(data.profile.paymentDetails!.trim()),
                  pw.SizedBox(height: 4),
                  body(
                    'Please use ${invoice.number ?? 'the invoice number'} '
                    'as the payment reference.',
                    color: _muted,
                  ),
                ],
              ),
            ),
          ],
        ],
      ),
    );

    return document.save();
  }

  static String _sterlingNote(Invoice invoice, int taxMinor, String currency) {
    final rate = invoice.taxCurrencyRate;
    final date = invoice.taxCurrencyRateDate;
    return [
      'VAT in sterling: ${InvoiceFormat.money(taxMinor, 'GBP')}',
      if (rate != null) ' at $rate GBP per $currency',
      if (date != null) ' (${InvoiceFormat.date(date)})',
    ].join();
  }

  static PdfColor _accent(String hex) {
    final match = RegExp(r'^#([0-9a-fA-F]{6})$').firstMatch(hex.trim());
    if (match == null) return const PdfColor.fromInt(0xFF0F766E);
    return PdfColor.fromInt(0xFF000000 | int.parse(match.group(1)!, radix: 16));
  }
}
