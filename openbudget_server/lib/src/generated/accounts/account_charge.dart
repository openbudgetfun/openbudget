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
import 'dart:async' as _ida;

import 'package:serverpod/serverpod.dart' as _is;

import '../accounts/account_charge_kind.dart' as _in1z6yeu;

/// Why one transaction on an account is a fee or charge. The transaction
/// carries the amount and date; deleting it deletes this row.
abstract class AccountCharge
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  AccountCharge._({
    this.id,
    required this.accountId,
    required this.transactionId,
    required this.kind,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory AccountCharge({
    _is.UuidValue? id,
    required _is.UuidValue accountId,
    required _is.UuidValue transactionId,
    required _in1z6yeu.AccountChargeKind kind,
    DateTime? createdAt,
  }) = _AccountChargeImpl;

  factory AccountCharge.fromJson(Map<String, dynamic> jsonSerialization) {
    return AccountCharge(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      accountId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['accountId'],
      ),
      transactionId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['transactionId'],
      ),
      kind: _in1z6yeu.AccountChargeKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  static final t = AccountChargeTable();

  static const db = AccountChargeRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue accountId;

  _is.UuidValue transactionId;

  _in1z6yeu.AccountChargeKind kind;

  DateTime createdAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [AccountCharge]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  AccountCharge copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? accountId,
    _is.UuidValue? transactionId,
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

  static AccountChargeInclude include() {
    return AccountChargeInclude._();
  }

  static AccountChargeIncludeList includeList({
    _is.WhereExpressionBuilder<AccountChargeTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountChargeTable>? orderBy,
    _is.OrderByListBuilder<AccountChargeTable>? orderByList,
    AccountChargeInclude? include,
  }) {
    return AccountChargeIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AccountCharge.t),
      orderByList: orderByList?.call(AccountCharge.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _AccountChargeImpl extends AccountCharge {
  _AccountChargeImpl({
    _is.UuidValue? id,
    required _is.UuidValue accountId,
    required _is.UuidValue transactionId,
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
  @_is.useResult
  @override
  AccountCharge copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? accountId,
    _is.UuidValue? transactionId,
    _in1z6yeu.AccountChargeKind? kind,
    DateTime? createdAt,
  }) {
    return AccountCharge(
      id: id is _is.UndefinedSentinel ? this.id : id,
      accountId: accountId ?? this.accountId,
      transactionId: transactionId ?? this.transactionId,
      kind: kind ?? this.kind,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}

class AccountChargeUpdateTable extends _is.UpdateTable<AccountChargeTable> {
  AccountChargeUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> accountId(
    _is.UuidValue value,
  ) => _is.ColumnValue(
    table.accountId,
    value,
  );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> transactionId(
    _is.UuidValue value,
  ) => _is.ColumnValue(
    table.transactionId,
    value,
  );

  _is.ColumnValue<_in1z6yeu.AccountChargeKind, _in1z6yeu.AccountChargeKind>
  kind(_in1z6yeu.AccountChargeKind value) => _is.ColumnValue(
    table.kind,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );
}

class AccountChargeTable extends _is.Table<_is.UuidValue?> {
  AccountChargeTable({super.tableRelation})
    : super(tableName: 'account_charge') {
    updateTable = AccountChargeUpdateTable(this);
    accountId = _is.ColumnUuid(
      'accountId',
      this,
    );
    transactionId = _is.ColumnUuid(
      'transactionId',
      this,
    );
    kind = _is.ColumnEnum(
      'kind',
      this,
      _is.EnumSerialization.byName,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
  }

  late final AccountChargeUpdateTable updateTable;

  late final _is.ColumnUuid accountId;

  late final _is.ColumnUuid transactionId;

  late final _is.ColumnEnum<_in1z6yeu.AccountChargeKind> kind;

  late final _is.ColumnDateTime createdAt;

  @override
  List<_is.Column> get columns => [
    id,
    accountId,
    transactionId,
    kind,
    createdAt,
  ];
}

class AccountChargeInclude extends _is.IncludeObject {
  AccountChargeInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => AccountCharge.t;
}

class AccountChargeIncludeList extends _is.IncludeList {
  AccountChargeIncludeList._({
    _is.WhereExpressionBuilder<AccountChargeTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(AccountCharge.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => AccountCharge.t;
}

class AccountChargeRepository {
  const AccountChargeRepository._();

  /// Returns a list of [AccountCharge]s matching the given query parameters.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order of the items use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// The maximum number of items can be set by [limit]. If no limit is set,
  /// all items matching the query will be returned.
  ///
  /// [offset] defines how many items to skip, after which [limit] (or all)
  /// items are read from the database.
  ///
  /// ```dart
  /// var persons = await Persons.db.find(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.firstName,
  ///   limit: 100,
  /// );
  /// ```
  Future<List<AccountCharge>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountChargeTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountChargeTable>? orderBy,
    _is.OrderByListBuilder<AccountChargeTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<AccountCharge>(
      where: where?.call(AccountCharge.t),
      orderBy: orderBy?.call(AccountCharge.t),
      orderByList: orderByList?.call(AccountCharge.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [AccountCharge]s matching the given query parameters every time the
  /// source tables are modified.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order of the items use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// The maximum number of items can be set by [limit]. If no limit is set,
  /// all items matching the query will be returned.
  ///
  /// [offset] defines how many items to skip, after which [limit] (or all)
  /// items are read from the database.
  ///
  /// Use [throttle] to specify the minimum interval between queries. It can
  /// also be set to `null`, in which case the stream will only be throttled
  /// when its subscription is paused.
  ///
  /// Source tables are collected from the queried table, [where], [orderBy],
  /// [orderByList], and the [include] graph. [alsoTriggerOnTables] is added
  /// to that set. Pass [Table] instances such as `AccountCharge.t`.
  ///
  /// Raw [Expression] SQL is not inspected. Tables referenced only in raw
  /// SQL must be passed via [alsoTriggerOnTables].
  ///
  /// The stream always reads committed state and never joins an ambient
  /// [Transaction]. Emissions for a write fire after that write commits.
  ///
  /// Currently only supported on SQLite. Calling this method on PostgreSQL
  /// throws an [UnsupportedError].
  ///
  /// ```dart
  /// var subscription = Persons.db.watch(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.firstName,
  ///   limit: 100,
  /// ).listen((persons) {
  ///   // Handle the latest matching rows.
  /// });
  /// ```
  _ida.Stream<List<AccountCharge>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountChargeTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountChargeTable>? orderBy,
    _is.OrderByListBuilder<AccountChargeTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<AccountCharge>(
      where: where?.call(AccountCharge.t),
      orderBy: orderBy?.call(AccountCharge.t),
      orderByList: orderByList?.call(AccountCharge.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [AccountCharge] matching the given query parameters.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// [offset] defines how many items to skip, after which the next one will be picked.
  ///
  /// ```dart
  /// var youngestPerson = await Persons.db.findFirstRow(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.age,
  /// );
  /// ```
  Future<AccountCharge?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountChargeTable>? where,
    int? offset,
    _is.OrderByBuilder<AccountChargeTable>? orderBy,
    _is.OrderByListBuilder<AccountChargeTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<AccountCharge>(
      where: where?.call(AccountCharge.t),
      orderBy: orderBy?.call(AccountCharge.t),
      orderByList: orderByList?.call(AccountCharge.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [AccountCharge] by its [id] or null if no such row exists.
  Future<AccountCharge?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<AccountCharge>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [AccountCharge]s in the list and returns the inserted rows.
  ///
  /// The returned [AccountCharge]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// insert, none of the rows will be inserted.
  ///
  /// If [ignoreConflicts] is set to `true`, rows that conflict with existing
  /// rows are silently skipped, and only the successfully inserted rows are
  /// returned.
  ///
  /// If [noReturn] is set to `true`, the inserted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountCharge>> insert(
    _is.DatabaseSession session,
    List<AccountCharge> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<AccountCharge>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [AccountCharge] and returns the inserted row.
  ///
  /// The returned [AccountCharge] will have its `id` field set.
  Future<AccountCharge> insertRow(
    _is.DatabaseSession session,
    AccountCharge row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<AccountCharge>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [AccountCharge]s in the list and returns the resulting rows.
  ///
  /// If a row conflicts on the given [conflictColumns], the existing row is
  /// updated with the new values. Otherwise, a new row is inserted.
  ///
  /// If [updateColumns] is provided, only those columns will be updated on
  /// conflict. If null, all non-conflict, non-id columns are updated.
  ///
  /// If [updateWhere] is provided, the update only applies to rows matching the
  /// given expression. Conflicting rows that don't match are skipped and not
  /// returned, so the resulting list may be shorter than [rows].
  ///
  /// The returned [AccountCharge]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountCharge>> upsert(
    _is.DatabaseSession session,
    List<AccountCharge> rows, {
    required _is.ColumnSelections<AccountChargeTable> conflictColumns,
    _is.ColumnSelections<AccountChargeTable>? updateColumns,
    _is.WhereExpressionBuilder<AccountChargeTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<AccountCharge>(
      rows,
      conflictColumns: conflictColumns(AccountCharge.t),
      updateColumns: updateColumns?.call(AccountCharge.t),
      updateWhere: updateWhere?.call(AccountCharge.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [AccountCharge] and returns the resulting row.
  ///
  /// If the row conflicts on the given [conflictColumns], the existing row is
  /// updated. Otherwise, a new row is inserted.
  ///
  /// If [updateColumns] is provided, only those columns will be updated on
  /// conflict. If null, all non-conflict, non-id columns are updated.
  ///
  /// If [updateWhere] is provided, the update only applies when the existing
  /// row matches the expression. Returns `null` if no row was affected — for
  /// example when [updateWhere] does not match the conflicting row.
  ///
  /// The returned [AccountCharge] will have its `id` field set.
  Future<AccountCharge?> upsertRow(
    _is.DatabaseSession session,
    AccountCharge row, {
    required _is.ColumnSelections<AccountChargeTable> conflictColumns,
    _is.ColumnSelections<AccountChargeTable>? updateColumns,
    _is.WhereExpressionBuilder<AccountChargeTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<AccountCharge>(
      row,
      conflictColumns: conflictColumns(AccountCharge.t),
      updateColumns: updateColumns?.call(AccountCharge.t),
      updateWhere: updateWhere?.call(AccountCharge.t),
      transaction: transaction,
    );
  }

  /// Updates all [AccountCharge]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountCharge>> update(
    _is.DatabaseSession session,
    List<AccountCharge> rows, {
    _is.ColumnSelections<AccountChargeTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<AccountCharge>(
      rows,
      columns: columns?.call(AccountCharge.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [AccountCharge]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<AccountCharge> updateRow(
    _is.DatabaseSession session,
    AccountCharge row, {
    _is.ColumnSelections<AccountChargeTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<AccountCharge>(
      row,
      columns: columns?.call(AccountCharge.t),
      transaction: transaction,
    );
  }

  /// Updates a single [AccountCharge] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<AccountCharge?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<AccountChargeUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<AccountCharge>(
      id,
      columnValues: columnValues(AccountCharge.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [AccountCharge]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountCharge>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<AccountChargeUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<AccountChargeTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountChargeTable>? orderBy,
    _is.OrderByListBuilder<AccountChargeTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<AccountCharge>(
      columnValues: columnValues(AccountCharge.t.updateTable),
      where: where(AccountCharge.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AccountCharge.t),
      orderByList: orderByList?.call(AccountCharge.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [AccountCharge]s in the list and returns the deleted rows.
  ///
  /// To specify the order of the returned rows use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// This is an atomic operation, meaning that if one of the rows fail to
  /// be deleted, none of the rows will be deleted.
  ///
  /// If [noReturn] is set to `true`, the deleted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountCharge>> delete(
    _is.DatabaseSession session,
    List<AccountCharge> rows, {
    _is.OrderByBuilder<AccountChargeTable>? orderBy,
    _is.OrderByListBuilder<AccountChargeTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<AccountCharge>(
      rows,
      orderBy: orderBy?.call(AccountCharge.t),
      orderByList: orderByList?.call(AccountCharge.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [AccountCharge].
  Future<AccountCharge> deleteRow(
    _is.DatabaseSession session,
    AccountCharge row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<AccountCharge>(
      row,
      transaction: transaction,
    );
  }

  /// Deletes all rows matching the [where] expression.
  ///
  /// To specify the order of the returned rows use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// If [noReturn] is set to `true`, the deleted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountCharge>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AccountChargeTable> where,
    _is.OrderByBuilder<AccountChargeTable>? orderBy,
    _is.OrderByListBuilder<AccountChargeTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<AccountCharge>(
      where: where(AccountCharge.t),
      orderBy: orderBy?.call(AccountCharge.t),
      orderByList: orderByList?.call(AccountCharge.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountChargeTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<AccountCharge>(
      where: where?.call(AccountCharge.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [AccountCharge] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AccountChargeTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<AccountCharge>(
      where: where(AccountCharge.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
