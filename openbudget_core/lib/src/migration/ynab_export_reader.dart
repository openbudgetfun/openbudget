/// Reads YNAB's "Export plan" files.
///
/// The export is a zip of two files (support.ynab.com, "How to Export Plan
/// Data"): a register with one row per transaction or split part,
///
///   Account, Flag, Date, Payee, Category Group/Category, Category Group,
///   Category, Memo, Outflow, Inflow, Cleared
///
/// and a plan with one row per category per month,
///
///   Month, Category Group/Category, Category Group, Category,
///   Assigned (Budgeted before 2023), Activity, Available
///
/// Both are comma-separated, or tab-separated when the plan's currency uses a
/// decimal comma. Amounts carry the currency sign (`$84.23`, `-€197,44`) and
/// the unused side of Outflow/Inflow is `0.00`. Transfers have the payee
/// `Transfer : <account>` and split parts have memos `Split (1/2) ...`
/// (headers from parse-ynab-export and the YNAB register template used by
/// several open-source importers, read 2026-12-06).
library;

import 'package:openbudget_core/src/generated/account_kind.dart';
import 'package:openbudget_core/src/migration/amount_text.dart';
import 'package:openbudget_core/src/migration/csv_table.dart';
import 'package:openbudget_core/src/migration/date_text.dart';
import 'package:openbudget_core/src/migration/flat_rows.dart';
import 'package:openbudget_core/src/migration/migration_bundle.dart';

/// Reads a YNAB register file and, optionally, its plan file.
abstract final class YnabExportReader {
  static const _register = [
    'Account',
    'Date',
    'Payee',
    'Category Group',
    'Category',
    'Memo',
    'Outflow',
    'Inflow',
  ];

  /// Whether [table] is a YNAB register.
  static bool isRegister(CsvTable table) => table.hasAll(_register);

  /// Whether [table] is a YNAB plan file.
  static bool isPlan(CsvTable table) =>
      table.hasAll(const ['Month', 'Category Group', 'Category']) &&
      table.column(const ['Assigned', 'Budgeted']) != null;

  /// Reads [register] and [plan] with amounts in [currencyCode], which has
  /// [decimals] places. [dateOrder] is used only when every date in the file
  /// fits both day-first and month-first.
  static MigrationBundle read({
    required CsvTable? register,
    required CsvTable? plan,
    required String currencyCode,
    required int decimals,
    DateOrder dateOrder = DateOrder.monthFirst,
  }) {
    if (register == null && plan == null) {
      throw const MigrationFormatException(
        "These files aren't a YNAB export. In YNAB on the web, open the plan "
        'menu, choose Export plan, and add both files from the zip.',
      );
    }
    final builder = FlatRowBuilder(MigrationSource.ynabExport);

    if (plan != null) _readPlan(plan, builder, decimals);
    if (register != null) {
      _readRegister(register, builder, decimals, dateOrder);
    }
    return builder.build(currencyCode: currencyCode);
  }

  static DecimalMark _mark(CsvTable table) =>
      table.delimiter == ',' ? DecimalMark.auto : DecimalMark.comma;

  static void _readPlan(CsvTable table, FlatRowBuilder builder, int decimals) {
    final month = table.column(const ['Month']);
    final group = table.column(const ['Category Group']);
    final category = table.column(const ['Category']);
    final assigned = table.column(const ['Assigned', 'Budgeted']);
    final mark = _mark(table);
    for (final record in table.records) {
      final groupName = CsvTable.cell(record, group);
      final name = CsvTable.cell(record, category);
      if (name.isEmpty ||
          _skippedGroup(groupName) ||
          _income(groupName, name)) {
        continue;
      }
      final hidden = groupName == 'Hidden Categories';
      final envelopeId = builder.envelope(
        hidden ? 'Hidden' : groupName,
        name,
        hidden: hidden,
      );
      final key = parseMonthText(CsvTable.cell(record, month));
      final amount = parseAmountText(
        CsvTable.cell(record, assigned),
        decimals: decimals,
        mark: mark,
      );
      if (key == null || amount == null) continue;
      builder.allocate(envelopeId, key, amount);
    }
  }

  static void _readRegister(
    CsvTable table,
    FlatRowBuilder builder,
    int decimals,
    DateOrder fallback,
  ) {
    final account = table.column(const ['Account']);
    final date = table.column(const ['Date']);
    final payee = table.column(const ['Payee']);
    final group = table.column(const ['Category Group']);
    final category = table.column(const ['Category']);
    final memo = table.column(const ['Memo']);
    final outflow = table.column(const ['Outflow']);
    final inflow = table.column(const ['Inflow']);
    final cleared = table.column(const ['Cleared']);
    final mark = _mark(table);
    final order = DateOrder.detect(
      table.records.map((record) => CsvTable.cell(record, date)),
      fallback,
    );

    final categorisedAccounts = <String>{};
    final allAccounts = <String>{};
    List<FlatPart>? splitParts;
    FlatRow? splitHead;
    String? splitKey;
    var splitTotal = 0;

    void finishSplit() {
      final head = splitHead;
      final parts = splitParts;
      if (head != null && parts != null) {
        builder.add(
          FlatRow(
            line: head.line,
            account: head.account,
            date: head.date,
            amountMinor: splitTotal,
            payee: head.payee,
            clearing: head.clearing,
            parts: parts,
          ),
        );
      }
      splitHead = null;
      splitKey = null;
      splitParts = null;
      splitTotal = 0;
    }

    for (final record in table.records) {
      final accountName = CsvTable.cell(record, account);
      final day = parseDateText(CsvTable.cell(record, date), order: order);
      final out = parseAmountText(
        CsvTable.cell(record, outflow),
        decimals: decimals,
        mark: mark,
      );
      final inn = parseAmountText(
        CsvTable.cell(record, inflow),
        decimals: decimals,
        mark: mark,
      );
      if (accountName.isEmpty || day == null || out == null || inn == null) {
        builder.notes.add(
          'rowUnreadable',
          "Some rows had a date or amount OpenBudget couldn't read, so they "
              'were left out.',
        );
        continue;
      }
      allAccounts.add(accountName);
      final amount = inn.abs() - out.abs();
      final payeeName = CsvTable.cell(record, payee);
      final groupName = CsvTable.cell(record, group);
      final categoryName = CsvTable.cell(record, category);
      var memoText = CsvTable.cell(record, memo);
      final clearing = switch (CsvTable.cell(record, cleared).toLowerCase()) {
        'reconciled' => MigrationClearing.reconciled,
        'cleared' => MigrationClearing.cleared,
        _ => MigrationClearing.uncleared,
      };
      if (categoryName.isNotEmpty) categorisedAccounts.add(accountName);

      final split = RegExp(r'^Split \((\d+)/(\d+)\)\s*').firstMatch(memoText);
      if (split != null) {
        final count = int.parse(split.group(2)!);
        memoText = memoText.substring(split.end);
        // Parts of one split are adjacent, in either order.
        final key = '$accountName|${day.toIso8601String()}|$payeeName|$count';
        if (splitHead == null || splitKey != key) {
          finishSplit();
          splitKey = key;
          splitHead = FlatRow(
            line: record.line,
            account: accountName,
            date: day,
            amountMinor: 0,
            payee: _payeeName(payeeName),
            clearing: clearing,
          );
          splitParts = [];
        }
        splitParts!.add(
          FlatPart(
            amountMinor: amount,
            group: groupName,
            category: categoryName.isEmpty ? null : categoryName,
            income: _income(groupName, categoryName),
            memo: memoText.isEmpty ? null : memoText,
          ),
        );
        splitTotal += amount;
        if (splitParts!.length == count) finishSplit();
        continue;
      }
      finishSplit();

      final transferTo = _transferAccount(payeeName);
      if (transferTo != null) {
        builder.add(
          FlatRow(
            line: record.line,
            account: accountName,
            date: day,
            amountMinor: amount,
            kind: FlatRowKind.transfer,
            counterAccount: transferTo,
            memo: memoText,
            clearing: clearing,
            group: groupName.isEmpty ? null : groupName,
            category: categoryName.isEmpty ? null : categoryName,
          ),
        );
        continue;
      }
      final income = _income(groupName, categoryName);
      builder.add(
        FlatRow(
          line: record.line,
          account: accountName,
          date: day,
          amountMinor: amount,
          kind: income ? FlatRowKind.income : FlatRowKind.regular,
          payee: _payeeName(payeeName),
          memo: memoText,
          group: groupName.isEmpty ? null : groupName,
          category: categoryName.isEmpty || income ? null : categoryName,
          clearing: clearing,
        ),
      );
    }
    finishSplit();

    // An account whose rows are never categorised is a tracking account in
    // YNAB, unless it is a kind YNAB only allows on budget.
    for (final name in allAccounts.difference(categorisedAccounts)) {
      final kind = FlatRowBuilder.guessAccountKind(name);
      if (kind == AccountKind.checking || kind == AccountKind.savings) {
        continue;
      }
      builder.offBudgetAccounts.add(name);
    }
  }

  static bool _skippedGroup(String group) =>
      group == 'Credit Card Payments' || group == 'Internal Master Category';

  static bool _income(String group, String category) =>
      group == 'Inflow' ||
      category.startsWith('Inflow:') ||
      category == 'Ready to Assign' ||
      category == 'To be Budgeted';

  static String? _transferAccount(String payee) {
    final match = RegExp(r'^Transfer\s*:\s*(.+)$').firstMatch(payee);
    return match?.group(1)?.trim();
  }

  static String? _payeeName(String payee) => payee.isEmpty ? null : payee;
}
