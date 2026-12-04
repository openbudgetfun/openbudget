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

import '../accounts/account_charge_kind.dart' as _in1z6yeu;

/// One fee or charge with the transaction that records it.
abstract class AccountChargeView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  AccountChargeView._({
    required this.id,
    required this.accountId,
    required this.transactionId,
    required this.kind,
    required this.date,
    required this.amountMinor,
    required this.description,
    this.memo,
  });

  factory AccountChargeView({
    required _isc.UuidValue id,
    required _isc.UuidValue accountId,
    required _isc.UuidValue transactionId,
    required _in1z6yeu.AccountChargeKind kind,
    required DateTime date,
    required int amountMinor,
    required String description,
    String? memo,
  }) = _AccountChargeViewImpl;

  factory AccountChargeView.fromJson(Map<String, dynamic> jsonSerialization) {
    return AccountChargeView(
      id: _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      accountId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['accountId'],
      ),
      transactionId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['transactionId'],
      ),
      kind: _in1z6yeu.AccountChargeKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      date: _isc.DateTimeJsonExtension.fromJson(jsonSerialization['date']),
      amountMinor: jsonSerialization['amountMinor'] as int,
      description: jsonSerialization['description'] as String,
      memo: jsonSerialization['memo'] as String?,
    );
  }

  _isc.UuidValue id;

  _isc.UuidValue accountId;

  _isc.UuidValue transactionId;

  _in1z6yeu.AccountChargeKind kind;

  /// Calendar date, at UTC midnight.
  DateTime date;

  /// What it added to the balance, as a positive amount in account minor
  /// units.
  int amountMinor;

  String description;

  String? memo;

  /// Returns a shallow copy of this [AccountChargeView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  AccountChargeView copyWith({
    _isc.UuidValue? id,
    _isc.UuidValue? accountId,
    _isc.UuidValue? transactionId,
    _in1z6yeu.AccountChargeKind? kind,
    DateTime? date,
    int? amountMinor,
    String? description,
    String? memo,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AccountChargeView',
      'id': id.toJson(),
      'accountId': accountId.toJson(),
      'transactionId': transactionId.toJson(),
      'kind': kind.toJson(),
      'date': date.toJson(),
      'amountMinor': amountMinor,
      'description': description,
      if (memo != null) 'memo': memo,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'AccountChargeView',
      'id': id.toJson(),
      'accountId': accountId.toJson(),
      'transactionId': transactionId.toJson(),
      'kind': kind.toJson(),
      'date': date.toJson(),
      'amountMinor': amountMinor,
      'description': description,
      if (memo != null) 'memo': memo,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _AccountChargeViewImpl extends AccountChargeView {
  _AccountChargeViewImpl({
    required _isc.UuidValue id,
    required _isc.UuidValue accountId,
    required _isc.UuidValue transactionId,
    required _in1z6yeu.AccountChargeKind kind,
    required DateTime date,
    required int amountMinor,
    required String description,
    String? memo,
  }) : super._(
         id: id,
         accountId: accountId,
         transactionId: transactionId,
         kind: kind,
         date: date,
         amountMinor: amountMinor,
         description: description,
         memo: memo,
       );

  /// Returns a shallow copy of this [AccountChargeView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  AccountChargeView copyWith({
    _isc.UuidValue? id,
    _isc.UuidValue? accountId,
    _isc.UuidValue? transactionId,
    _in1z6yeu.AccountChargeKind? kind,
    DateTime? date,
    int? amountMinor,
    String? description,
    Object? memo = _Undefined,
  }) {
    return AccountChargeView(
      id: id ?? this.id,
      accountId: accountId ?? this.accountId,
      transactionId: transactionId ?? this.transactionId,
      kind: kind ?? this.kind,
      date: date ?? this.date,
      amountMinor: amountMinor ?? this.amountMinor,
      description: description ?? this.description,
      memo: memo is String? ? memo : this.memo,
    );
  }
}
