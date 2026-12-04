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

/// Why one transaction on an account is a fee or charge. The transaction
/// carries the amount and date; deleting it deletes this row.
abstract class AccountCharge
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  AccountCharge._({
    this.id,
    required this.accountId,
    required this.transactionId,
    required this.kind,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory AccountCharge({
    _isc.UuidValue? id,
    required _isc.UuidValue accountId,
    required _isc.UuidValue transactionId,
    required _in1z6yeu.AccountChargeKind kind,
    DateTime? createdAt,
  }) = _AccountChargeImpl;

  factory AccountCharge.fromJson(Map<String, dynamic> jsonSerialization) {
    return AccountCharge(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      accountId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['accountId'],
      ),
      transactionId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['transactionId'],
      ),
      kind: _in1z6yeu.AccountChargeKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  /// The database id, set if the object has been inserted into the
  /// database or if it has been fetched from the database. Otherwise,
  /// the id will be null.
  _isc.UuidValue? id;

  _isc.UuidValue accountId;

  _isc.UuidValue transactionId;

  _in1z6yeu.AccountChargeKind kind;

  DateTime createdAt;

  /// Returns a shallow copy of this [AccountCharge]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  AccountCharge copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? accountId,
    _isc.UuidValue? transactionId,
    _in1z6yeu.AccountChargeKind? kind,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AccountCharge',
      if (id != null) 'id': id?.toJson(),
      'accountId': accountId.toJson(),
      'transactionId': transactionId.toJson(),
      'kind': kind.toJson(),
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'AccountCharge',
      if (id != null) 'id': id?.toJson(),
      'accountId': accountId.toJson(),
      'transactionId': transactionId.toJson(),
      'kind': kind.toJson(),
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _AccountChargeImpl extends AccountCharge {
  _AccountChargeImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue accountId,
    required _isc.UuidValue transactionId,
    required _in1z6yeu.AccountChargeKind kind,
    DateTime? createdAt,
  }) : super._(
         id: id,
         accountId: accountId,
         transactionId: transactionId,
         kind: kind,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [AccountCharge]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  AccountCharge copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? accountId,
    _isc.UuidValue? transactionId,
    _in1z6yeu.AccountChargeKind? kind,
    DateTime? createdAt,
  }) {
    return AccountCharge(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      accountId: accountId ?? this.accountId,
      transactionId: transactionId ?? this.transactionId,
      kind: kind ?? this.kind,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}
