/* AUTOMATICALLY GENERATED CODE DO NOT MODIFY */
/*   To generate run: "serverpod generate"    */

// ignore_for_file: implementation_imports
// ignore_for_file: library_private_types_in_public_api
// ignore_for_file: non_constant_identifier_names
// ignore_for_file: public_member_api_docs
// ignore_for_file: type_literal_in_constant_pattern
// ignore_for_file: use_super_parameters
// ignore_for_file: invalid_use_of_internal_member

// ignore_for_file: no_leading_underscores_for_library_prefixes
import 'package:serverpod_client/serverpod_client.dart' as _isc;

/// The app an import reads. Names match openbudget_core's MigrationSource.
enum DataImportSource implements _isc.SerializableModel {
  /// YNAB through its API with a personal access token.
  ynabApi,

  /// YNAB's "Export plan" files.
  ynabExport,
  monarch,
  copilot,

  /// Mint's transactions.csv, from before Mint closed in 2024.
  mint,
  rocketMoney,
  lunchMoney,
  goodbudget,

  /// Xero's contacts, invoices and bills exports.
  xero,

  /// Any other app's transactions CSV, read by its column names.
  otherCsv;

  static DataImportSource fromJson(String name) {
    switch (name) {
      case 'ynabApi':
        return DataImportSource.ynabApi;
      case 'ynabExport':
        return DataImportSource.ynabExport;
      case 'monarch':
        return DataImportSource.monarch;
      case 'copilot':
        return DataImportSource.copilot;
      case 'mint':
        return DataImportSource.mint;
      case 'rocketMoney':
        return DataImportSource.rocketMoney;
      case 'lunchMoney':
        return DataImportSource.lunchMoney;
      case 'goodbudget':
        return DataImportSource.goodbudget;
      case 'xero':
        return DataImportSource.xero;
      case 'otherCsv':
        return DataImportSource.otherCsv;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "DataImportSource"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
