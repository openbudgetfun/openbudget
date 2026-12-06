/// Reads Xero's contacts and invoice or bill exports.
///
/// DRAFT: Xero's own export headers are unverified. The column names below
/// come from Xero's import templates and third-party copies of exports (see
/// `.claude/skills/xero-migration/references/xero-exports.md`). Columns are
/// matched by name through alias lists and a file without a required column
/// is refused with the headers it has. Replace the aliases with headers from
/// a Xero Demo Company export before calling this final.
///
/// - Contacts (Contacts > All contacts > Export): `ContactName`,
///   `EmailAddress`, `FirstName`, `LastName`, `AccountNumber`, `TaxNumber`,
///   `PhoneNumber`, `POAddressLine1-4`, `POCity`, `PORegion`,
///   `POPostalCode`, `POCountry`, and the same `SA` street address columns.
/// - Invoices and bills (Business > Invoices or Bills to pay > Export): one
///   row per line, rows sharing an `InvoiceNumber` are one document:
///   `ContactName`, `InvoiceNumber`, `Reference`, `InvoiceDate`, `DueDate`,
///   `Total`, `TaxTotal`, `InvoiceAmountPaid`, `InvoiceAmountDue`,
///   `InventoryItemCode`, `Description`, `Quantity`, `UnitAmount`,
///   `Discount`, `LineAmount`, `AccountCode`, `TaxType`, `TaxAmount`,
///   `Currency`, `Type`, `Status`.
///
/// Amounts are kept as stated: tax is never recomputed from a rate, and
/// whether line amounts include tax is decided from the stated totals.
library;

import 'package:openbudget_core/src/constants/currencies.dart';
import 'package:openbudget_core/src/migration/amount_text.dart';
import 'package:openbudget_core/src/migration/csv_table.dart';
import 'package:openbudget_core/src/migration/date_text.dart';
import 'package:openbudget_core/src/migration/migration_bundle.dart';

/// Reads Xero contact and invoice exports.
abstract final class XeroReader {
  /// Whether [table] is a contacts export.
  static bool isContacts(CsvTable table) =>
      table.column(const ['ContactName', 'Contact Name', 'Name']) != null &&
      table.column(const ['InvoiceNumber', 'Invoice Number']) == null &&
      table.column(const [
            'EmailAddress',
            'Email Address',
            'POAddressLine1',
            'AccountNumber',
            'TaxNumber',
          ]) !=
          null;

  /// Whether [table] is an invoice or bill export.
  static bool isInvoices(CsvTable table) =>
      table.column(const ['ContactName', 'Contact Name', 'Contact']) != null &&
      table.column(const ['InvoiceNumber', 'Invoice Number', 'Number']) !=
          null &&
      table.column(const ['InvoiceDate', 'Invoice Date', 'Date']) != null;

  /// Reads any mix of contacts and invoice files into one bundle.
  ///
  /// [billsFiles] says which invoice files hold bills when the export has no
  /// `Type` column; it holds indexes into [invoiceTables].
  static MigrationBundle read({
    required List<CsvTable> contactTables,
    required List<CsvTable> invoiceTables,
    required String currencyCode,
    Set<int> billsFiles = const {},
    DateOrder dateOrder = DateOrder.dayFirst,
  }) {
    final notes = MigrationNotes();
    final contacts = <String, MigrationContact>{};
    for (final table in contactTables) {
      for (final contact in _contacts(table)) {
        contacts.putIfAbsent(contact.sourceId, () => contact);
      }
    }

    final invoices = <MigrationInvoice>[];
    for (var i = 0; i < invoiceTables.length; i++) {
      invoices.addAll(
        _invoices(
          invoiceTables[i],
          currencyCode: currencyCode,
          bills: billsFiles.contains(i),
          dateOrder: dateOrder,
          notes: notes,
        ),
      );
    }

    // Every invoice's contact exists, made from the invoice when the
    // contacts file did not have it, and is marked customer or supplier.
    final linked = <MigrationInvoice>[];
    for (final invoice in invoices) {
      final id = _contactId(invoice.contactName);
      final sales =
          invoice.kind == MigrationInvoiceKind.sales ||
          invoice.kind == MigrationInvoiceKind.salesCredit;
      final existing = contacts[id];
      contacts[id] = MigrationContact(
        sourceId: id,
        name: existing?.name ?? invoice.contactName,
        email: existing?.email,
        firstName: existing?.firstName,
        lastName: existing?.lastName,
        phone: existing?.phone,
        taxNumber: existing?.taxNumber,
        accountNumber: existing?.accountNumber,
        addressLines: existing?.addressLines ?? const [],
        city: existing?.city,
        region: existing?.region,
        postalCode: existing?.postalCode,
        country: existing?.country,
        isCustomer: (existing?.isCustomer ?? false) || sales,
        isSupplier: (existing?.isSupplier ?? false) || !sales,
      );
      linked.add(
        MigrationInvoice(
          sourceId: invoice.sourceId,
          kind: invoice.kind,
          number: invoice.number,
          contactName: invoice.contactName,
          contactSourceId: id,
          issueDate: invoice.issueDate,
          dueDate: invoice.dueDate,
          currencyCode: invoice.currencyCode,
          reference: invoice.reference,
          status: invoice.status,
          taxInclusive: invoice.taxInclusive,
          lines: invoice.lines,
          subtotalMinor: invoice.subtotalMinor,
          taxMinor: invoice.taxMinor,
          totalMinor: invoice.totalMinor,
          paidMinor: invoice.paidMinor,
          dueMinor: invoice.dueMinor,
        ),
      );
    }
    if (contactTables.isEmpty && invoiceTables.isEmpty) {
      throw const MigrationFormatException(
        "These files aren't Xero contact or invoice exports. In Xero, export "
        'Contacts, and Invoices or Bills, as CSV.',
      );
    }
    linked.sort((a, b) => a.issueDate.compareTo(b.issueDate));
    return MigrationBundle(
      source: MigrationSource.xero,
      currencyCode: currencyCode,
      contacts: contacts.values.toList(),
      invoices: linked,
      notes: notes.toList(),
    );
  }

  static String _contactId(String name) =>
      'contact:${name.trim().toLowerCase().replaceAll(RegExp(r'\s+'), ' ')}';

  static List<MigrationContact> _contacts(CsvTable table) {
    final name = table.column(const ['ContactName', 'Contact Name', 'Name']);
    if (name == null) {
      throw MigrationFormatException(
        'This contacts file has no ContactName column. It has: '
        '${table.header.join(', ')}.',
      );
    }
    final email = table.column(const [
      'EmailAddress',
      'Email Address',
      'Email',
    ]);
    final first = table.column(const ['FirstName', 'First Name']);
    final last = table.column(const ['LastName', 'Last Name']);
    final phone = table.column(const [
      'PhoneNumber',
      'Phone Number',
      'Phone',
      'MobileNumber',
      'Mobile Number',
    ]);
    final tax = table.column(const ['TaxNumber', 'Tax Number', 'VAT Number']);
    final account = table.column(const ['AccountNumber', 'Account Number']);
    final isCustomer = table.column(const ['IsCustomer']);
    final isSupplier = table.column(const ['IsSupplier']);

    List<int?> address(String prefix) => [
      for (var i = 1; i <= 4; i++) table.column(['${prefix}AddressLine$i']),
    ];
    final po = address('PO');
    final sa = address('SA');
    final poUsed = po.any((index) => index != null);

    String? text(CsvRecord record, int? index) {
      final value = CsvTable.cell(record, index);
      return value.isEmpty ? null : value;
    }

    return [
      for (final record in table.records)
        if (CsvTable.cell(record, name).isNotEmpty)
          () {
            final usePo =
                poUsed &&
                po.any((index) => CsvTable.cell(record, index).isNotEmpty);
            final prefix = usePo ? 'PO' : 'SA';
            final lines = [
              for (final index in usePo ? po : sa)
                if (CsvTable.cell(record, index).isNotEmpty)
                  CsvTable.cell(record, index),
            ];
            final contactName = CsvTable.cell(record, name);
            return MigrationContact(
              sourceId: _contactId(contactName),
              name: contactName,
              email: text(record, email),
              firstName: text(record, first),
              lastName: text(record, last),
              phone: text(record, phone),
              taxNumber: text(record, tax),
              accountNumber: text(record, account),
              addressLines: lines,
              city: text(record, table.column(['${prefix}City'])),
              region: text(record, table.column(['${prefix}Region'])),
              postalCode: text(record, table.column(['${prefix}PostalCode'])),
              country: text(record, table.column(['${prefix}Country'])),
              isCustomer: _yes(CsvTable.cell(record, isCustomer)),
              isSupplier: _yes(CsvTable.cell(record, isSupplier)),
            );
          }(),
    ];
  }

  static bool _yes(String value) =>
      const {'true', 'yes', 'y', '1'}.contains(value.toLowerCase());

  static List<MigrationInvoice> _invoices(
    CsvTable table, {
    required String currencyCode,
    required bool bills,
    required DateOrder dateOrder,
    required MigrationNotes notes,
  }) {
    int need(List<String> names) {
      final index = table.column(names);
      if (index == null) {
        throw MigrationFormatException(
          'This invoice file has no ${names.first} column. It has: '
          '${table.header.join(', ')}.',
        );
      }
      return index;
    }

    final contact = need(const ['ContactName', 'Contact Name', 'Contact']);
    final number = need(const ['InvoiceNumber', 'Invoice Number', 'Number']);
    final issued = need(const ['InvoiceDate', 'Invoice Date', 'Date']);
    final due = table.column(const ['DueDate', 'Due Date']);
    final reference = table.column(const ['Reference']);
    final description = table.column(const ['Description']);
    final quantity = table.column(const ['Quantity']);
    final unit = table.column(const [
      'UnitAmount',
      'Unit Amount',
      'Unit Price',
    ]);
    final discount = table.column(const ['Discount', 'Discount %']);
    final lineAmount = table.column(const ['LineAmount', 'Line Amount']);
    final accountCode = table.column(const ['AccountCode', 'Account Code']);
    final taxType = table.column(const ['TaxType', 'Tax Type', 'Tax Rate']);
    final taxAmount = table.column(const ['TaxAmount', 'Tax Amount']);
    final item = table.column(const ['InventoryItemCode', 'Item Code']);
    final total = table.column(const ['Total', 'InvoiceTotal']);
    final taxTotal = table.column(const ['TaxTotal', 'Tax Total']);
    final paid = table.column(const [
      'InvoiceAmountPaid',
      'AmountPaid',
      'Paid',
    ]);
    final owed = table.column(const ['InvoiceAmountDue', 'AmountDue', 'Due']);
    final currency = table.column(const ['Currency', 'CurrencyCode']);
    final type = table.column(const ['Type']);
    final status = table.column(const ['Status']);
    if (unit == null && lineAmount == null) {
      throw MigrationFormatException(
        'This invoice file has no UnitAmount or LineAmount column. It has: '
        '${table.header.join(', ')}.',
      );
    }

    final order = DateOrder.detect(
      table.records.map((record) => CsvTable.cell(record, issued)),
      dateOrder,
    );

    final groups = <String, List<CsvRecord>>{};
    for (final record in table.records) {
      final key = CsvTable.cell(record, number);
      if (key.isEmpty) continue;
      final kindText = CsvTable.cell(record, type);
      groups.putIfAbsent('$kindText|$key', () => []).add(record);
    }

    final invoices = <MigrationInvoice>[];
    for (final rows in groups.values) {
      final head = rows.first;
      final code =
          (CsvTable.cell(head, currency).isEmpty
                  ? currencyCode
                  : CsvTable.cell(head, currency))
              .toUpperCase();
      final money = CurrencyCode.tryParse(code);
      final date = parseDateText(CsvTable.cell(head, issued), order: order);
      if (money == null || date == null) {
        notes.add(
          'invoiceUnreadable',
          "Some invoices had a date or currency OpenBudget couldn't read, so "
              'they were left out.',
        );
        continue;
      }
      int? amount(CsvRecord record, int? index) => index == null
          ? null
          : parseAmountText(
              CsvTable.cell(record, index),
              decimals: money.decimals,
            );

      final kind = _kind(CsvTable.cell(head, type), bills: bills);
      final lines = <MigrationInvoiceLine>[];
      var unreadable = false;
      for (final row in rows) {
        final qty = _decimal(CsvTable.cell(row, quantity)) ?? '1';
        final price = _decimal(CsvTable.cell(row, unit));
        var stated = amount(row, lineAmount);
        if (stated == null && price != null) {
          stated = _lineAmount(
            qty,
            price,
            _decimal(CsvTable.cell(row, discount)),
            money.decimals,
          );
        }
        if (stated == null) {
          unreadable = true;
          break;
        }
        lines.add(
          MigrationInvoiceLine(
            description: CsvTable.cell(row, description),
            quantity: qty,
            unitAmount: price ?? _minorText(stated, money.decimals),
            lineAmountMinor: _credit(kind) ? stated.abs() : stated,
            taxAmountMinor: (amount(row, taxAmount) ?? 0).abs(),
            accountCode: _orNull(CsvTable.cell(row, accountCode)),
            taxName: _orNull(CsvTable.cell(row, taxType)),
            itemCode: _orNull(CsvTable.cell(row, item)),
          ),
        );
      }
      if (unreadable || lines.isEmpty) {
        notes.add(
          'invoiceUnreadable',
          "Some invoices had a line amount OpenBudget couldn't read, so they "
              'were left out.',
        );
        continue;
      }

      final lineSum = lines.fold<int>(
        0,
        (sum, line) => sum + line.lineAmountMinor,
      );
      final lineTax = lines.fold<int>(
        0,
        (sum, line) => sum + line.taxAmountMinor,
      );
      final statedTotal = amount(head, total)?.abs();
      final statedTax = amount(head, taxTotal)?.abs() ?? lineTax;
      final bool inclusive;
      if (statedTotal == null) {
        inclusive = false;
        notes.add(
          'invoiceTaxAssumed',
          'Some invoice files have no Total column, so their line amounts '
              'were read as before tax.',
        );
      } else {
        inclusive = statedTotal == lineSum && lineTax > 0;
      }
      final totalMinor = statedTotal ?? lineSum + statedTax;
      final subtotal = inclusive ? lineSum - statedTax : lineSum;
      if (statedTotal != null &&
          statedTotal != lineSum &&
          statedTotal != lineSum + lineTax) {
        notes.add(
          'invoiceRounding',
          "Some invoices' lines don't add up to their stated total exactly. "
              'The stated total is kept.',
        );
      }

      final paidMinor = amount(head, paid)?.abs() ?? 0;
      final dueMinor = amount(head, owed)?.abs();
      final number0 = CsvTable.cell(head, number);
      invoices.add(
        MigrationInvoice(
          sourceId: '${kind.name}:$number0',
          kind: kind,
          number: number0,
          contactName: CsvTable.cell(head, contact),
          issueDate: date,
          dueDate: due == null
              ? null
              : parseDateText(CsvTable.cell(head, due), order: order),
          currencyCode: money.code,
          reference: _orNull(CsvTable.cell(head, reference)),
          status: _status(
            CsvTable.cell(head, status),
            paid: paidMinor,
            due: dueMinor,
          ),
          taxInclusive: inclusive,
          lines: lines,
          subtotalMinor: subtotal,
          taxMinor: statedTax,
          totalMinor: totalMinor,
          paidMinor: paidMinor,
          dueMinor: dueMinor,
        ),
      );
    }
    return invoices;
  }

  static bool _credit(MigrationInvoiceKind kind) =>
      kind == MigrationInvoiceKind.salesCredit ||
      kind == MigrationInvoiceKind.billCredit;

  static MigrationInvoiceKind _kind(String type, {required bool bills}) {
    final folded = type.toLowerCase().replaceAll(RegExp('[^a-z]'), '');
    return switch (folded) {
      'accrec' || 'salesinvoice' || 'invoice' => MigrationInvoiceKind.sales,
      'accreccredit' ||
      'salescreditnote' ||
      'creditnote' => MigrationInvoiceKind.salesCredit,
      'accpay' || 'bill' || 'purchaseinvoice' => MigrationInvoiceKind.bill,
      'accpaycredit' ||
      'billcreditnote' ||
      'purchasecreditnote' => MigrationInvoiceKind.billCredit,
      _ => bills ? MigrationInvoiceKind.bill : MigrationInvoiceKind.sales,
    };
  }

  static MigrationInvoiceStatus _status(
    String text, {
    required int paid,
    required int? due,
  }) {
    final folded = text.toLowerCase().replaceAll(RegExp('[^a-z]'), '');
    return switch (folded) {
      'draft' => MigrationInvoiceStatus.draft,
      'submitted' ||
      'awaitingapproval' => MigrationInvoiceStatus.awaitingApproval,
      'paid' => MigrationInvoiceStatus.paid,
      'voided' || 'void' || 'deleted' => MigrationInvoiceStatus.voided,
      'authorised' ||
      'authorized' ||
      'awaitingpayment' => MigrationInvoiceStatus.awaitingPayment,
      _ =>
        due == 0 && paid > 0
            ? MigrationInvoiceStatus.paid
            : MigrationInvoiceStatus.awaitingPayment,
    };
  }

  /// Exact decimal text, or null when [value] is not a plain number.
  static String? _decimal(String value) {
    final cleaned = value.replaceAll(',', '').trim();
    if (cleaned.isEmpty) return null;
    return RegExp(r'^-?\d+(\.\d+)?$').hasMatch(cleaned) ? cleaned : null;
  }

  /// quantity x unit price less a percentage discount, rounded half away
  /// from zero to the currency's places, the way Xero rounds line amounts.
  static int? _lineAmount(
    String quantity,
    String unitPrice,
    String? discountPercent,
    int decimals,
  ) {
    final (qty, qtyScale) = _scaled(quantity);
    final (price, priceScale) = _scaled(unitPrice);
    var value = qty * price;
    var scale = qtyScale + priceScale;
    if (discountPercent != null) {
      final (discount, discountScale) = _scaled(discountPercent);
      final hundred = BigInt.from(100) * BigInt.from(10).pow(discountScale);
      value = value * (hundred - discount);
      scale += discountScale + 2;
    }
    if (scale <= decimals) {
      return (value * BigInt.from(10).pow(decimals - scale)).toInt();
    }
    final divisor = BigInt.from(10).pow(scale - decimals);
    final negative = value.isNegative;
    final magnitude = value.abs();
    var rounded = magnitude ~/ divisor;
    if ((magnitude % divisor) * BigInt.two >= divisor) rounded += BigInt.one;
    return (negative ? -rounded : rounded).toInt();
  }

  static (BigInt, int) _scaled(String decimal) {
    final parts = decimal.split('.');
    final fraction = parts.length > 1 ? parts[1] : '';
    return (BigInt.parse('${parts[0]}$fraction'), fraction.length);
  }

  static String _minorText(int minor, int decimals) {
    if (decimals == 0) return '$minor';
    final digits = minor.abs().toString().padLeft(decimals + 1, '0');
    final cut = digits.length - decimals;
    return '${minor < 0 ? '-' : ''}${digits.substring(0, cut)}.${digits.substring(cut)}';
  }

  static String? _orNull(String value) => value.isEmpty ? null : value;
}
