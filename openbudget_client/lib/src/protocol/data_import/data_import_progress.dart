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

/// How far applying an import has got.
abstract class DataImportProgress
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  DataImportProgress._({
    required this.phase,
    required this.done,
    required this.total,
    required this.accountsCreated,
    required this.envelopesCreated,
    required this.transactionsCreated,
    required this.transfersCreated,
    required this.allocationsCreated,
    required this.goalsCreated,
    required this.skippedDuplicates,
    required this.contactsCreated,
    required this.invoicesCreated,
    required this.errors,
    required this.errorCount,
  });

  factory DataImportProgress({
    required String phase,
    required int done,
    required int total,
    required int accountsCreated,
    required int envelopesCreated,
    required int transactionsCreated,
    required int transfersCreated,
    required int allocationsCreated,
    required int goalsCreated,
    required int skippedDuplicates,
    required int contactsCreated,
    required int invoicesCreated,
    required List<String> errors,
    required int errorCount,
  }) = _DataImportProgressImpl;

  factory DataImportProgress.fromJson(Map<String, dynamic> jsonSerialization) {
    return DataImportProgress(
      phase: jsonSerialization['phase'] as String,
      done: jsonSerialization['done'] as int,
      total: jsonSerialization['total'] as int,
      accountsCreated: jsonSerialization['accountsCreated'] as int,
      envelopesCreated: jsonSerialization['envelopesCreated'] as int,
      transactionsCreated: jsonSerialization['transactionsCreated'] as int,
      transfersCreated: jsonSerialization['transfersCreated'] as int,
      allocationsCreated: jsonSerialization['allocationsCreated'] as int,
      goalsCreated: jsonSerialization['goalsCreated'] as int,
      skippedDuplicates: jsonSerialization['skippedDuplicates'] as int,
      contactsCreated: jsonSerialization['contactsCreated'] as int,
      invoicesCreated: jsonSerialization['invoicesCreated'] as int,
      errors: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['errors'],
      ),
      errorCount: jsonSerialization['errorCount'] as int,
    );
  }

  /// accounts, plan, transactions, transfers, allocations, documents,
  /// finish or done.
  String phase;

  /// Records handled so far, out of total, across every phase.
  int done;

  int total;

  int accountsCreated;

  int envelopesCreated;

  int transactionsCreated;

  int transfersCreated;

  int allocationsCreated;

  int goalsCreated;

  /// Records an earlier run already brought over.
  int skippedDuplicates;

  /// Customers and sales invoices handed to invoicing.
  int contactsCreated;

  int invoicesCreated;

  /// Records that could not be written, each with its reason. At most 50.
  List<String> errors;

  /// Count of records that could not be written, including ones past 50.
  int errorCount;

  /// Returns a shallow copy of this [DataImportProgress]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  DataImportProgress copyWith({
    String? phase,
    int? done,
    int? total,
    int? accountsCreated,
    int? envelopesCreated,
    int? transactionsCreated,
    int? transfersCreated,
    int? allocationsCreated,
    int? goalsCreated,
    int? skippedDuplicates,
    int? contactsCreated,
    int? invoicesCreated,
    List<String>? errors,
    int? errorCount,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DataImportProgress',
      'phase': phase,
      'done': done,
      'total': total,
      'accountsCreated': accountsCreated,
      'envelopesCreated': envelopesCreated,
      'transactionsCreated': transactionsCreated,
      'transfersCreated': transfersCreated,
      'allocationsCreated': allocationsCreated,
      'goalsCreated': goalsCreated,
      'skippedDuplicates': skippedDuplicates,
      'contactsCreated': contactsCreated,
      'invoicesCreated': invoicesCreated,
      'errors': errors.toJson(),
      'errorCount': errorCount,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DataImportProgress',
      'phase': phase,
      'done': done,
      'total': total,
      'accountsCreated': accountsCreated,
      'envelopesCreated': envelopesCreated,
      'transactionsCreated': transactionsCreated,
      'transfersCreated': transfersCreated,
      'allocationsCreated': allocationsCreated,
      'goalsCreated': goalsCreated,
      'skippedDuplicates': skippedDuplicates,
      'contactsCreated': contactsCreated,
      'invoicesCreated': invoicesCreated,
      'errors': errors.toJson(),
      'errorCount': errorCount,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _DataImportProgressImpl extends DataImportProgress {
  _DataImportProgressImpl({
    required String phase,
    required int done,
    required int total,
    required int accountsCreated,
    required int envelopesCreated,
    required int transactionsCreated,
    required int transfersCreated,
    required int allocationsCreated,
    required int goalsCreated,
    required int skippedDuplicates,
    required int contactsCreated,
    required int invoicesCreated,
    required List<String> errors,
    required int errorCount,
  }) : super._(
         phase: phase,
         done: done,
         total: total,
         accountsCreated: accountsCreated,
         envelopesCreated: envelopesCreated,
         transactionsCreated: transactionsCreated,
         transfersCreated: transfersCreated,
         allocationsCreated: allocationsCreated,
         goalsCreated: goalsCreated,
         skippedDuplicates: skippedDuplicates,
         contactsCreated: contactsCreated,
         invoicesCreated: invoicesCreated,
         errors: errors,
         errorCount: errorCount,
       );

  /// Returns a shallow copy of this [DataImportProgress]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  DataImportProgress copyWith({
    String? phase,
    int? done,
    int? total,
    int? accountsCreated,
    int? envelopesCreated,
    int? transactionsCreated,
    int? transfersCreated,
    int? allocationsCreated,
    int? goalsCreated,
    int? skippedDuplicates,
    int? contactsCreated,
    int? invoicesCreated,
    List<String>? errors,
    int? errorCount,
  }) {
    return DataImportProgress(
      phase: phase ?? this.phase,
      done: done ?? this.done,
      total: total ?? this.total,
      accountsCreated: accountsCreated ?? this.accountsCreated,
      envelopesCreated: envelopesCreated ?? this.envelopesCreated,
      transactionsCreated: transactionsCreated ?? this.transactionsCreated,
      transfersCreated: transfersCreated ?? this.transfersCreated,
      allocationsCreated: allocationsCreated ?? this.allocationsCreated,
      goalsCreated: goalsCreated ?? this.goalsCreated,
      skippedDuplicates: skippedDuplicates ?? this.skippedDuplicates,
      contactsCreated: contactsCreated ?? this.contactsCreated,
      invoicesCreated: invoicesCreated ?? this.invoicesCreated,
      errors: errors ?? this.errors.map((e0) => e0).toList(),
      errorCount: errorCount ?? this.errorCount,
    );
  }
}
