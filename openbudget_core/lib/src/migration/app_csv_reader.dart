/// Reads transaction exports from budgeting apps by their column names.
///
/// Each app writes one row per transaction but names and signs its columns
/// differently. A profile per app records its header and sign convention,
/// with where they were checked. Headers are matched by name (case and a
/// leading `*` ignored), never by position, and a file that lacks a column a
/// profile needs is refused with the columns that were found.
///
/// | App | Header | Money out is |
/// |---|---|---|
/// | Monarch | Date, Merchant, Category, Account, Original Statement, Notes, Amount, Tags (+ Owner, Business Entity) | negative |
/// | Copilot | date, name, amount, status, category, parent category, excluded, tags, type, account, account mask, note, recurring | positive |
/// | Mint | Date, Description, Original Description, Amount, Transaction Type, Category, Account Name, Labels, Notes | `debit` |
/// | Rocket Money | Date, Original Date, Account Type, Account Name, Account Number, Institution Name, Name, Custom Name, Amount, Description, Category, Note, Ignored From, Tax Deductible, Transaction Tags | positive |
/// | Lunch Money | Date, Category Group, Category, Payee, Amount, Currency, Notes, Tags, Account Name, ... | positive (Lunch Money's default) |
/// | Goodbudget | Date, Envelope, Account, Name, Notes, Check #, Amount, Status, Details | negative |
///
/// Sources, read 2026-12-06: help.monarch.com "Importing Transactions
/// Manually" and open-source Monarch importers; help.copilot.money
/// "Exporting your transaction data" and open-source Copilot importers that
/// record the sign flip; beancount.io's Mint preset; Rocket Money exports in
/// open-source tools; support.lunchmoney.app "Other features"; Goodbudget
/// history files in open-source tools. Emma, Snoop and other apps go through
/// [MigrationSource.otherCsv], which reads common column names.
library;

import 'package:openbudget_core/src/constants/currencies.dart';
import 'package:openbudget_core/src/generated/account_kind.dart';
import 'package:openbudget_core/src/migration/amount_text.dart';
import 'package:openbudget_core/src/migration/csv_table.dart';
import 'package:openbudget_core/src/migration/date_text.dart';
import 'package:openbudget_core/src/migration/flat_rows.dart';
import 'package:openbudget_core/src/migration/migration_bundle.dart';

/// Reads one app's transactions CSV.
abstract final class AppCsvReader {
  /// The source whose profile matches [table]'s header, or null.
  static MigrationSource? detect(CsvTable table) {
    if (table.hasAll(const ['Date', 'Merchant', 'Account', 'Amount']) &&
        table.hasAll(const ['Original Statement'])) {
      return MigrationSource.monarch;
    }
    if (table.hasAll(const [
      'date',
      'name',
      'amount',
      'parent category',
      'account',
    ])) {
      return MigrationSource.copilot;
    }
    if (table.hasAll(const [
      'Date',
      'Description',
      'Amount',
      'Transaction Type',
      'Account Name',
    ])) {
      return MigrationSource.mint;
    }
    if (table.hasAll(const [
      'Date',
      'Account Name',
      'Name',
      'Custom Name',
      'Amount',
    ])) {
      return MigrationSource.rocketMoney;
    }
    if (table.hasAll(const [
      'Date',
      'Category Group',
      'Payee',
      'Amount',
      'Currency',
      'Account Name',
    ])) {
      return MigrationSource.lunchMoney;
    }
    if (table.hasAll(const ['Date', 'Envelope', 'Account', 'Name', 'Amount'])) {
      return MigrationSource.goodbudget;
    }
    return null;
  }

  /// Reads [tables] as [source]'s export, with amounts in [currencyCode]
  /// unless a row names its own currency. [dateOrder] is used only when
  /// every date in a file fits both orders. Several files, such as one per
  /// account, become one import.
  static MigrationBundle read(
    List<CsvTable> tables, {
    required MigrationSource source,
    required String currencyCode,
    DateOrder dateOrder = DateOrder.monthFirst,
  }) {
    final base = CurrencyCode.tryParse(currencyCode);
    if (base == null) {
      throw MigrationFormatException(
        "OpenBudget doesn't support the currency $currencyCode.",
      );
    }
    final builder = FlatRowBuilder(
      source,
      defaultGroup: 'From ${source.appName}',
    );
    for (final table in tables) {
      _readTable(table, builder, source, base, dateOrder);
    }
    return builder.build(currencyCode: base.code);
  }

  static void _readTable(
    CsvTable table,
    FlatRowBuilder builder,
    MigrationSource source,
    CurrencyCode base,
    DateOrder dateOrder,
  ) {
    final columns = _Columns.forSource(table, source);
    final order = DateOrder.detect(
      table.records.map((record) => CsvTable.cell(record, columns.date)),
      dateOrder,
    );
    final mark = table.delimiter == ';' ? DecimalMark.comma : DecimalMark.auto;
    // A file of only positive amounts with no direction column is a list of
    // spending, as banks' and apps' "expenses" exports are.
    final flipAll =
        columns.signUnknown &&
        table.records.isNotEmpty &&
        table.records.every((record) {
          final value = parseAmountText(
            CsvTable.cell(record, columns.amount),
            decimals: base.decimals,
            mark: mark,
          );
          return value == null || value >= 0;
        }) &&
        columns.type == null;

    for (final record in table.records) {
      String cell(int? index) => CsvTable.cell(record, index);
      final rowCurrency = cell(columns.currency).toUpperCase();
      final currency = rowCurrency.isEmpty
          ? base
          : CurrencyCode.tryParse(rowCurrency);
      if (currency == null) {
        builder.notes.add(
          'currencyUnknown',
          "Some rows were in a currency OpenBudget doesn't support, so they "
              'were left out.',
        );
        continue;
      }
      final date = parseDateText(cell(columns.date), order: order);
      final amount = _amount(record, columns, currency.decimals, mark);
      if (date == null || amount == null) {
        builder.notes.add(
          'rowUnreadable',
          "Some rows had a date or amount OpenBudget couldn't read, so they "
              'were left out.',
        );
        continue;
      }
      var signed = columns.outflowPositive || flipAll ? -amount : amount;
      final direction = cell(columns.type).toLowerCase();
      if (direction == 'debit' || direction == 'credit') {
        signed = direction == 'debit' ? -amount.abs() : amount.abs();
      }

      final accountName = cell(columns.account).isEmpty
          ? 'Imported from ${source.appName}'
          : cell(columns.account);
      final accountType = cell(columns.accountType);
      if (accountType.isNotEmpty) {
        builder.accountKinds.putIfAbsent(
          accountName,
          () => _kindFromType(accountType),
        );
      }

      final category = cell(columns.category);
      final group = cell(columns.group);
      final type = cell(columns.type).toLowerCase();
      final kind = _kind(source, category, group, type);
      final payee = _firstNonEmpty([
        cell(columns.customPayee),
        cell(columns.payee),
      ]);
      final memo = _firstNonEmpty([cell(columns.memo)]);
      final status = cell(columns.status).toLowerCase();

      if (source == MigrationSource.goodbudget &&
          cell(columns.account).isEmpty) {
        builder.notes.add(
          'envelopeFills',
          "Goodbudget's envelope fills and moves aren't transactions, so they "
              'stay behind. Assign money in Plan after the import.',
        );
        continue;
      }

      final parts = source == MigrationSource.goodbudget
          ? _goodbudgetParts(cell(columns.details), currency.decimals, mark)
          : const <FlatPart>[];

      builder.add(
        FlatRow(
          line: record.line,
          account: accountName,
          date: date,
          amountMinor: signed,
          kind: kind,
          payee: payee,
          memo: memo,
          group: group.isEmpty ? null : group,
          category: category.isEmpty || kind != FlatRowKind.regular
              ? null
              : category,
          clearing: status == 'pending' || status == 'uncleared'
              ? MigrationClearing.uncleared
              : MigrationClearing.cleared,
          sourceId: _firstNonEmpty([cell(columns.id)]),
          parts: parts,
          currencyCode: currency.code,
        ),
      );
    }

    if (flipAll) {
      builder.notes.add(
        'signsUnknown',
        'Every amount in this file is positive, so OpenBudget read them all '
            "as money out. If that's wrong, choose the app that made the file.",
      );
    }
  }

  static int? _amount(
    CsvRecord record,
    _Columns columns,
    int decimals,
    DecimalMark mark,
  ) {
    if (columns.amount != null) {
      return parseAmountText(
        CsvTable.cell(record, columns.amount),
        decimals: decimals,
        mark: mark,
      );
    }
    final out = CsvTable.cell(record, columns.outflow);
    final inn = CsvTable.cell(record, columns.inflow);
    final outAmount = out.isEmpty
        ? 0
        : parseAmountText(out, decimals: decimals, mark: mark);
    final inAmount = inn.isEmpty
        ? 0
        : parseAmountText(inn, decimals: decimals, mark: mark);
    if (outAmount == null || inAmount == null) return null;
    return inAmount.abs() - outAmount.abs();
  }

  static FlatRowKind _kind(
    MigrationSource source,
    String category,
    String group,
    String type,
  ) {
    final folded = category.toLowerCase();
    final groupFolded = group.toLowerCase();
    if (type == 'internal transfer' || type == 'transfer') {
      return FlatRowKind.transfer;
    }
    if (type == 'income') return FlatRowKind.income;
    if (_transferCategories.contains(folded) ||
        groupFolded == 'transfers' ||
        groupFolded == 'transfer') {
      return FlatRowKind.transfer;
    }
    if (source == MigrationSource.goodbudget &&
        (folded == '[available]' || folded == '[unallocated]')) {
      return FlatRowKind.income;
    }
    if (_incomeCategories.contains(folded) || groupFolded == 'income') {
      return FlatRowKind.income;
    }
    return FlatRowKind.regular;
  }

  static const _transferCategories = {
    'transfer',
    'transfers',
    'internal transfer',
    'internal transfers',
    'credit card payment',
    'credit card payments',
    'transfer for cash spending',
    'payment, transfer',
    'balance adjustments',
  };

  static const _incomeCategories = {
    'income',
    'paycheck',
    'paychecks',
    'salary',
    'wages',
    'interest',
    'interest income',
    'business income',
    'other income',
    'bonus',
    'dividends',
    'rental income',
  };

  static AccountKind _kindFromType(String type) {
    final folded = type.toLowerCase();
    if (folded.contains('credit')) return AccountKind.creditCard;
    if (folded.contains('saving')) return AccountKind.savings;
    if (folded.contains('mortgage')) return AccountKind.mortgage;
    if (folded.contains('loan')) return AccountKind.loan;
    if (folded.contains('invest') || folded.contains('brokerage')) {
      return AccountKind.investment;
    }
    if (folded.contains('cash')) return AccountKind.cash;
    return AccountKind.checking;
  }

  /// Goodbudget's split detail: `Envelope|Amount||Envelope|Amount`.
  static List<FlatPart> _goodbudgetParts(
    String details,
    int decimals,
    DecimalMark mark,
  ) {
    if (details.isEmpty || !details.contains('|')) return const [];
    final parts = <FlatPart>[];
    for (final chunk in details.split('||')) {
      final fields = chunk.split('|');
      if (fields.length < 2) return const [];
      final amount = parseAmountText(fields[1], decimals: decimals, mark: mark);
      if (amount == null) return const [];
      final envelope = fields[0].trim();
      final income =
          envelope.toLowerCase() == '[available]' ||
          envelope.toLowerCase() == '[unallocated]';
      parts.add(
        FlatPart(
          amountMinor: amount,
          category: envelope.isEmpty || income ? null : envelope,
          income: income,
        ),
      );
    }
    return parts;
  }

  static String? _firstNonEmpty(List<String> values) {
    for (final value in values) {
      if (value.trim().isNotEmpty) return value.trim();
    }
    return null;
  }
}

final class _Columns {
  _Columns({
    required this.date,
    this.amount,
    this.outflow,
    this.inflow,
    this.account,
    this.accountType,
    this.payee,
    this.customPayee,
    this.memo,
    this.category,
    this.group,
    this.type,
    this.status,
    this.id,
    this.currency,
    this.details,
    this.outflowPositive = false,
    this.signUnknown = false,
  });

  factory _Columns.forSource(CsvTable table, MigrationSource source) {
    int need(List<String> names) {
      final index = table.column(names);
      if (index == null) {
        throw MigrationFormatException(
          "This file doesn't look like a ${source.appName} export: it has no "
          '"${names.first}" column. It has: ${table.header.join(', ')}.',
        );
      }
      return index;
    }

    switch (source) {
      case MigrationSource.monarch:
        return _Columns(
          date: need(const ['Date']),
          amount: need(const ['Amount']),
          account: table.column(const ['Account']),
          payee: table.column(const ['Merchant']),
          memo: table.column(const ['Notes']),
          category: table.column(const ['Category']),
          id: table.column(const ['Id', 'Transaction ID']),
        );
      case MigrationSource.copilot:
        return _Columns(
          date: need(const ['date']),
          amount: need(const ['amount']),
          account: table.column(const ['account']),
          payee: table.column(const ['name']),
          memo: table.column(const ['note']),
          category: table.column(const ['category']),
          group: table.column(const ['parent category']),
          type: table.column(const ['type']),
          status: table.column(const ['status']),
          outflowPositive: true,
        );
      case MigrationSource.mint:
        return _Columns(
          date: need(const ['Date']),
          amount: need(const ['Amount']),
          type: need(const ['Transaction Type']),
          account: table.column(const ['Account Name']),
          payee: table.column(const ['Description']),
          memo: table.column(const ['Notes']),
          category: table.column(const ['Category']),
        );
      case MigrationSource.rocketMoney:
        return _Columns(
          date: need(const ['Date']),
          amount: need(const ['Amount']),
          account: table.column(const ['Account Name']),
          accountType: table.column(const ['Account Type']),
          payee: table.column(const ['Name']),
          customPayee: table.column(const ['Custom Name']),
          memo: table.column(const ['Note']),
          category: table.column(const ['Category']),
          outflowPositive: true,
        );
      case MigrationSource.lunchMoney:
        return _Columns(
          date: need(const ['Date']),
          amount: need(const ['Amount']),
          account: table.column(const ['Account Name', 'Account']),
          payee: table.column(const ['Payee']),
          memo: table.column(const ['Notes']),
          category: table.column(const ['Category']),
          group: table.column(const ['Category Group']),
          currency: table.column(const ['Currency']),
          id: table.column(const ['Transaction number', 'ID']),
          outflowPositive: true,
        );
      case MigrationSource.goodbudget:
        return _Columns(
          date: need(const ['Date']),
          amount: need(const ['Amount']),
          account: table.column(const ['Account']),
          payee: table.column(const ['Name']),
          memo: table.column(const ['Notes']),
          category: table.column(const ['Envelope']),
          status: table.column(const ['Status']),
          details: table.column(const ['Details']),
        );
      case MigrationSource.ynabApi:
      case MigrationSource.ynabExport:
      case MigrationSource.xero:
      case MigrationSource.otherCsv:
        final date = need(const [
          'Date',
          'Transaction Date',
          'Posted Date',
          'Posting Date',
          'Booking Date',
          'Value Date',
          'Created',
          'Timestamp',
        ]);
        final amount = table.column(const [
          'Amount',
          'Value',
          'Transaction Amount',
          'Amount (GBP)',
          'Amount (USD)',
          'Amount (EUR)',
        ]);
        final outflow = table.column(const [
          'Outflow',
          'Debit',
          'Money Out',
          'Paid Out',
          'Withdrawal',
          'Withdrawals',
          'Spent',
        ]);
        final inflow = table.column(const [
          'Inflow',
          'Credit',
          'Money In',
          'Paid In',
          'Deposit',
          'Deposits',
          'Received',
        ]);
        if (amount == null && outflow == null && inflow == null) {
          throw MigrationFormatException(
            'This file has no amount column OpenBudget recognises. It has: '
            '${table.header.join(', ')}.',
          );
        }
        final payee = table.column(const [
          'Payee',
          'Merchant',
          'Merchant Name',
          'Counterparty',
          'Name',
          'Description',
        ]);
        final description = table.column(const ['Description']);
        return _Columns(
          date: date,
          amount: amount,
          outflow: amount == null ? outflow : null,
          inflow: amount == null ? inflow : null,
          account: table.column(const ['Account', 'Account Name']),
          accountType: table.column(const ['Account Type']),
          payee: payee,
          memo:
              table.column(const ['Notes', 'Note', 'Memo', 'Reference']) ??
              (description != payee ? description : null),
          category: table.column(const [
            'Category',
            'Envelope',
            'Category Name',
            'Sub Category',
            'Subcategory',
          ]),
          group: table.column(const [
            'Category Group',
            'Parent Category',
            'Master Category',
            'Group',
          ]),
          type: table.column(const ['Type', 'Transaction Type']),
          currency: table.column(const ['Currency']),
          id: table.column(const ['Transaction ID', 'ID', 'Id']),
          signUnknown: amount != null,
        );
    }
  }

  final int date;
  final int? amount;
  final int? outflow;
  final int? inflow;
  final int? account;
  final int? accountType;
  final int? payee;
  final int? customPayee;
  final int? memo;
  final int? category;
  final int? group;
  final int? type;
  final int? status;
  final int? id;
  final int? currency;
  final int? details;
  final bool outflowPositive;
  final bool signUnknown;
}
