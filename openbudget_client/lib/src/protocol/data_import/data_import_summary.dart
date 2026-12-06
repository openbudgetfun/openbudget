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
import 'package:openbudget_client/src/protocol/protocol.dart' as _irkl4crj;
import 'package:serverpod_client/serverpod_client.dart' as _isc;

import '../data_import/data_import_account_view.dart' as _i2y76xue;
import '../data_import/data_import_note.dart' as _ip3xzz8p;

/// What a preview found, before anything is written.
abstract class DataImportSummary
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  DataImportSummary._({
    required this.title,
    this.planCurrencyCode,
    required this.accounts,
    required this.categoryCount,
    required this.envelopeCount,
    required this.transactionCount,
    required this.transferCount,
    required this.allocationCount,
    required this.goalCount,
    required this.contactCount,
    required this.invoiceCount,
    this.firstDate,
    this.lastDate,
    required this.alreadyImportedCount,
    required this.notes,
  });

  factory DataImportSummary({
    required String title,
    String? planCurrencyCode,
    required List<_i2y76xue.DataImportAccountView> accounts,
    required int categoryCount,
    required int envelopeCount,
    required int transactionCount,
    required int transferCount,
    required int allocationCount,
    required int goalCount,
    required int contactCount,
    required int invoiceCount,
    DateTime? firstDate,
    DateTime? lastDate,
    required int alreadyImportedCount,
    required List<_ip3xzz8p.DataImportNote> notes,
  }) = _DataImportSummaryImpl;

  factory DataImportSummary.fromJson(Map<String, dynamic> jsonSerialization) {
    return DataImportSummary(
      title: jsonSerialization['title'] as String,
      planCurrencyCode: jsonSerialization['planCurrencyCode'] as String?,
      accounts: _irkl4crj.Protocol()
          .deserialize<List<_i2y76xue.DataImportAccountView>>(
            jsonSerialization['accounts'],
          ),
      categoryCount: jsonSerialization['categoryCount'] as int,
      envelopeCount: jsonSerialization['envelopeCount'] as int,
      transactionCount: jsonSerialization['transactionCount'] as int,
      transferCount: jsonSerialization['transferCount'] as int,
      allocationCount: jsonSerialization['allocationCount'] as int,
      goalCount: jsonSerialization['goalCount'] as int,
      contactCount: jsonSerialization['contactCount'] as int,
      invoiceCount: jsonSerialization['invoiceCount'] as int,
      firstDate: jsonSerialization['firstDate'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['firstDate']),
      lastDate: jsonSerialization['lastDate'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['lastDate']),
      alreadyImportedCount: jsonSerialization['alreadyImportedCount'] as int,
      notes: _irkl4crj.Protocol().deserialize<List<_ip3xzz8p.DataImportNote>>(
        jsonSerialization['notes'],
      ),
    );
  }

  /// The YNAB plan's name, or the first file's name.
  String title;

  /// The currency of plan amounts (assigned money and goals). Null when the
  /// source has no plan.
  String? planCurrencyCode;

  List<_i2y76xue.DataImportAccountView> accounts;

  int categoryCount;

  int envelopeCount;

  int transactionCount;

  int transferCount;

  int allocationCount;

  int goalCount;

  int contactCount;

  int invoiceCount;

  /// First and last transaction dates.
  DateTime? firstDate;

  DateTime? lastDate;

  /// How many of the transactions and transfers an earlier run of the same
  /// import already brought over.
  int alreadyImportedCount;

  List<_ip3xzz8p.DataImportNote> notes;

  /// Returns a shallow copy of this [DataImportSummary]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  DataImportSummary copyWith({
    String? title,
    String? planCurrencyCode,
    List<_i2y76xue.DataImportAccountView>? accounts,
    int? categoryCount,
    int? envelopeCount,
    int? transactionCount,
    int? transferCount,
    int? allocationCount,
    int? goalCount,
    int? contactCount,
    int? invoiceCount,
    DateTime? firstDate = const _isc.$UndefinedDateTime(),
    DateTime? lastDate = const _isc.$UndefinedDateTime(),
    int? alreadyImportedCount,
    List<_ip3xzz8p.DataImportNote>? notes,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DataImportSummary',
      'title': title,
      if (planCurrencyCode != null) 'planCurrencyCode': planCurrencyCode,
      'accounts': accounts.toJson(valueToJson: (v) => v.toJson()),
      'categoryCount': categoryCount,
      'envelopeCount': envelopeCount,
      'transactionCount': transactionCount,
      'transferCount': transferCount,
      'allocationCount': allocationCount,
      'goalCount': goalCount,
      'contactCount': contactCount,
      'invoiceCount': invoiceCount,
      if (firstDate != null) 'firstDate': firstDate?.toJson(),
      if (lastDate != null) 'lastDate': lastDate?.toJson(),
      'alreadyImportedCount': alreadyImportedCount,
      'notes': notes.toJson(valueToJson: (v) => v.toJson()),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DataImportSummary',
      'title': title,
      if (planCurrencyCode != null) 'planCurrencyCode': planCurrencyCode,
      'accounts': accounts.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'categoryCount': categoryCount,
      'envelopeCount': envelopeCount,
      'transactionCount': transactionCount,
      'transferCount': transferCount,
      'allocationCount': allocationCount,
      'goalCount': goalCount,
      'contactCount': contactCount,
      'invoiceCount': invoiceCount,
      if (firstDate != null) 'firstDate': firstDate?.toJson(),
      if (lastDate != null) 'lastDate': lastDate?.toJson(),
      'alreadyImportedCount': alreadyImportedCount,
      'notes': notes.toJson(valueToJson: (v) => v.toJsonForProtocol()),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _DataImportSummaryImpl extends DataImportSummary {
  _DataImportSummaryImpl({
    required String title,
    String? planCurrencyCode,
    required List<_i2y76xue.DataImportAccountView> accounts,
    required int categoryCount,
    required int envelopeCount,
    required int transactionCount,
    required int transferCount,
    required int allocationCount,
    required int goalCount,
    required int contactCount,
    required int invoiceCount,
    DateTime? firstDate,
    DateTime? lastDate,
    required int alreadyImportedCount,
    required List<_ip3xzz8p.DataImportNote> notes,
  }) : super._(
         title: title,
         planCurrencyCode: planCurrencyCode,
         accounts: accounts,
         categoryCount: categoryCount,
         envelopeCount: envelopeCount,
         transactionCount: transactionCount,
         transferCount: transferCount,
         allocationCount: allocationCount,
         goalCount: goalCount,
         contactCount: contactCount,
         invoiceCount: invoiceCount,
         firstDate: firstDate,
         lastDate: lastDate,
         alreadyImportedCount: alreadyImportedCount,
         notes: notes,
       );

  /// Returns a shallow copy of this [DataImportSummary]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  DataImportSummary copyWith({
    String? title,
    Object? planCurrencyCode = _Undefined,
    List<_i2y76xue.DataImportAccountView>? accounts,
    int? categoryCount,
    int? envelopeCount,
    int? transactionCount,
    int? transferCount,
    int? allocationCount,
    int? goalCount,
    int? contactCount,
    int? invoiceCount,
    DateTime? firstDate = const _isc.$UndefinedDateTime(),
    DateTime? lastDate = const _isc.$UndefinedDateTime(),
    int? alreadyImportedCount,
    List<_ip3xzz8p.DataImportNote>? notes,
  }) {
    return DataImportSummary(
      title: title ?? this.title,
      planCurrencyCode: planCurrencyCode is String?
          ? planCurrencyCode
          : this.planCurrencyCode,
      accounts: accounts ?? this.accounts.map((e0) => e0.copyWith()).toList(),
      categoryCount: categoryCount ?? this.categoryCount,
      envelopeCount: envelopeCount ?? this.envelopeCount,
      transactionCount: transactionCount ?? this.transactionCount,
      transferCount: transferCount ?? this.transferCount,
      allocationCount: allocationCount ?? this.allocationCount,
      goalCount: goalCount ?? this.goalCount,
      contactCount: contactCount ?? this.contactCount,
      invoiceCount: invoiceCount ?? this.invoiceCount,
      firstDate: firstDate is _isc.UndefinedSentinel
          ? this.firstDate
          : firstDate,
      lastDate: lastDate is _isc.UndefinedSentinel ? this.lastDate : lastDate,
      alreadyImportedCount: alreadyImportedCount ?? this.alreadyImportedCount,
      notes: notes ?? this.notes.map((e0) => e0.copyWith()).toList(),
    );
  }
}
