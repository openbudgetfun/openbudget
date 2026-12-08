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
import 'package:openbudget_core/openbudget_core.dart' as _ifz8weqz;
import 'package:serverpod_client/serverpod_client.dart' as _isc;

/// One account an import will create or reuse.
abstract class DataImportAccountView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  DataImportAccountView._({
    required this.name,
    required this.kind,
    required this.currencyCode,
    required this.onBudget,
    required this.closed,
    required this.transactionCount,
    this.sourceBalanceMinor,
    required this.alreadyImported,
  });

  factory DataImportAccountView({
    required String name,
    required _ifz8weqz.AccountKind kind,
    required String currencyCode,
    required bool onBudget,
    required bool closed,
    required int transactionCount,
    int? sourceBalanceMinor,
    required bool alreadyImported,
  }) = _DataImportAccountViewImpl;

  factory DataImportAccountView.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return DataImportAccountView(
      name: jsonSerialization['name'] as String,
      kind: _ifz8weqz.AccountKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      currencyCode: jsonSerialization['currencyCode'] as String,
      onBudget: _isc.BoolJsonExtension.fromJson(jsonSerialization['onBudget']),
      closed: _isc.BoolJsonExtension.fromJson(jsonSerialization['closed']),
      transactionCount: jsonSerialization['transactionCount'] as int,
      sourceBalanceMinor: jsonSerialization['sourceBalanceMinor'] as int?,
      alreadyImported: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['alreadyImported'],
      ),
    );
  }

  String name;

  _ifz8weqz.AccountKind kind;

  /// ISO 4217 code the account will hold.
  String currencyCode;

  bool onBudget;

  /// Whether the other app had closed it. It is closed after the import
  /// when its balance comes to zero.
  bool closed;

  /// Transactions and transfer legs on the account.
  int transactionCount;

  /// The balance the other app reported, when it reports one, to compare
  /// with OpenBudget's after the import.
  int? sourceBalanceMinor;

  /// Whether an earlier run of the same import already made it.
  bool alreadyImported;

  /// Returns a shallow copy of this [DataImportAccountView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  DataImportAccountView copyWith({
    String? name,
    _ifz8weqz.AccountKind? kind,
    String? currencyCode,
    bool? onBudget,
    bool? closed,
    int? transactionCount,
    int? sourceBalanceMinor,
    bool? alreadyImported,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DataImportAccountView',
      'name': name,
      'kind': kind.toJson(),
      'currencyCode': currencyCode,
      'onBudget': onBudget,
      'closed': closed,
      'transactionCount': transactionCount,
      if (sourceBalanceMinor != null) 'sourceBalanceMinor': sourceBalanceMinor,
      'alreadyImported': alreadyImported,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DataImportAccountView',
      'name': name,
      'kind': kind.toJson(),
      'currencyCode': currencyCode,
      'onBudget': onBudget,
      'closed': closed,
      'transactionCount': transactionCount,
      if (sourceBalanceMinor != null) 'sourceBalanceMinor': sourceBalanceMinor,
      'alreadyImported': alreadyImported,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _DataImportAccountViewImpl extends DataImportAccountView {
  _DataImportAccountViewImpl({
    required String name,
    required _ifz8weqz.AccountKind kind,
    required String currencyCode,
    required bool onBudget,
    required bool closed,
    required int transactionCount,
    int? sourceBalanceMinor,
    required bool alreadyImported,
  }) : super._(
         name: name,
         kind: kind,
         currencyCode: currencyCode,
         onBudget: onBudget,
         closed: closed,
         transactionCount: transactionCount,
         sourceBalanceMinor: sourceBalanceMinor,
         alreadyImported: alreadyImported,
       );

  /// Returns a shallow copy of this [DataImportAccountView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  DataImportAccountView copyWith({
    String? name,
    _ifz8weqz.AccountKind? kind,
    String? currencyCode,
    bool? onBudget,
    bool? closed,
    int? transactionCount,
    Object? sourceBalanceMinor = _Undefined,
    bool? alreadyImported,
  }) {
    return DataImportAccountView(
      name: name ?? this.name,
      kind: kind ?? this.kind,
      currencyCode: currencyCode ?? this.currencyCode,
      onBudget: onBudget ?? this.onBudget,
      closed: closed ?? this.closed,
      transactionCount: transactionCount ?? this.transactionCount,
      sourceBalanceMinor: sourceBalanceMinor is int?
          ? sourceBalanceMinor
          : this.sourceBalanceMinor,
      alreadyImported: alreadyImported ?? this.alreadyImported,
    );
  }
}
