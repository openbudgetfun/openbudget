/// One entry point that reads exported files for a chosen app.
library;

import 'package:openbudget_core/src/constants/currencies.dart';
import 'package:openbudget_core/src/migration/app_csv_reader.dart';
import 'package:openbudget_core/src/migration/csv_table.dart';
import 'package:openbudget_core/src/migration/date_text.dart';
import 'package:openbudget_core/src/migration/migration_bundle.dart';
import 'package:openbudget_core/src/migration/xero_reader.dart';
import 'package:openbudget_core/src/migration/ynab_export_reader.dart';

/// A text file the person exported, by its name.
final class MigrationFile {
  /// Creates a file.
  const MigrationFile(this.name, this.text);

  /// The file's name, used only to tell bills from sales invoices.
  final String name;

  /// The file's UTF-8 text.
  final String text;
}

/// Reads exported files into a [MigrationBundle].
abstract final class MigrationReader {
  /// The app whose export [files] look like, or null when none matches.
  static MigrationSource? detect(List<MigrationFile> files) {
    for (final file in files) {
      final table = CsvTable.parse(file.text);
      if (table == null) continue;
      if (YnabExportReader.isRegister(table) ||
          YnabExportReader.isPlan(table)) {
        return MigrationSource.ynabExport;
      }
      if (XeroReader.isInvoices(table) || XeroReader.isContacts(table)) {
        return MigrationSource.xero;
      }
      final app = AppCsvReader.detect(table);
      if (app != null) return app;
    }
    return null;
  }

  /// Reads [files] as [source]'s export. Amounts without a currency are in
  /// [currencyCode], the budget's base currency. A file whose header matches
  /// another app's known export is read as that app's, so choosing "another
  /// app" for a Monarch file still reads its signs right.
  static MigrationBundle read(
    MigrationSource source,
    List<MigrationFile> files, {
    required String currencyCode,
    DateOrder dateOrder = DateOrder.monthFirst,
  }) {
    final currency = CurrencyCode.tryParse(currencyCode);
    if (currency == null) {
      throw MigrationFormatException(
        "OpenBudget doesn't support the currency $currencyCode.",
      );
    }
    final tables = <(MigrationFile, CsvTable)>[
      for (final file in files)
        if (CsvTable.parse(file.text) case final table?) (file, table),
    ];
    if (tables.isEmpty) {
      throw const MigrationFormatException(
        'These files are empty. Export them again and add them here.',
      );
    }

    switch (source) {
      case MigrationSource.ynabApi:
        throw const MigrationFormatException(
          'Connect YNAB with a personal access token instead of files.',
        );
      case MigrationSource.ynabExport:
        CsvTable? register;
        CsvTable? plan;
        for (final (_, table) in tables) {
          if (YnabExportReader.isRegister(table)) register ??= table;
          if (YnabExportReader.isPlan(table)) plan ??= table;
        }
        return YnabExportReader.read(
          register: register,
          plan: plan,
          currencyCode: currency.code,
          decimals: currency.decimals,
          dateOrder: dateOrder,
        );
      case MigrationSource.xero:
        final contacts = <CsvTable>[];
        final invoices = <CsvTable>[];
        final bills = <int>{};
        for (final (file, table) in tables) {
          if (XeroReader.isInvoices(table)) {
            final name = file.name.toLowerCase();
            if (name.contains('bill') || name.contains('purchase')) {
              bills.add(invoices.length);
            }
            invoices.add(table);
          } else if (XeroReader.isContacts(table)) {
            contacts.add(table);
          }
        }
        return XeroReader.read(
          contactTables: contacts,
          invoiceTables: invoices,
          currencyCode: currency.code,
          billsFiles: bills,
          dateOrder: dateOrder == DateOrder.auto
              ? DateOrder.dayFirst
              : dateOrder,
        );
      case MigrationSource.monarch:
      case MigrationSource.copilot:
      case MigrationSource.mint:
      case MigrationSource.rocketMoney:
      case MigrationSource.lunchMoney:
      case MigrationSource.goodbudget:
      case MigrationSource.otherCsv:
        final detected = AppCsvReader.detect(tables.first.$2);
        final profile = source == MigrationSource.otherCsv
            ? detected ?? MigrationSource.otherCsv
            : source;
        if (YnabExportReader.isRegister(tables.first.$2)) {
          return read(
            MigrationSource.ynabExport,
            files,
            currencyCode: currencyCode,
            dateOrder: dateOrder,
          );
        }
        return AppCsvReader.read(
          [for (final (_, table) in tables) table],
          source: profile,
          currencyCode: currency.code,
          dateOrder: dateOrder,
        );
    }
  }
}
