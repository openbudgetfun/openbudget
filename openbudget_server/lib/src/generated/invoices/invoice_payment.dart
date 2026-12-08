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

/// Money received against an invoice. The bank movement itself is an
/// ordinary income transaction; this row only says which invoice it paid.
abstract class InvoicePayment
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  InvoicePayment._({
    this.id,
    required this.invoiceId,
    required this.amountMinor,
    required this.paidOn,
    this.transactionId,
    this.note,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory InvoicePayment({
    _is.UuidValue? id,
    required _is.UuidValue invoiceId,
    required int amountMinor,
    required DateTime paidOn,
    _is.UuidValue? transactionId,
    String? note,
    DateTime? createdAt,
  }) = _InvoicePaymentImpl;

  factory InvoicePayment.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoicePayment(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      invoiceId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['invoiceId'],
      ),
      amountMinor: jsonSerialization['amountMinor'] as int,
      paidOn: _is.DateTimeJsonExtension.fromJson(jsonSerialization['paidOn']),
      transactionId: jsonSerialization['transactionId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(
              jsonSerialization['transactionId'],
            ),
      note: jsonSerialization['note'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  static final t = InvoicePaymentTable();

  static const db = InvoicePaymentRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue invoiceId;

  /// In the invoice currency.
  int amountMinor;

  /// Calendar date at UTC midnight.
  DateTime paidOn;

  /// The income transaction that brought the money in, when known.
  _is.UuidValue? transactionId;

  String? note;

  DateTime createdAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [InvoicePayment]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  InvoicePayment copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? invoiceId,
    int? amountMinor,
    DateTime? paidOn,
    _is.UuidValue? transactionId = const _is.$UndefinedUuidValue(),
    String? note,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoicePayment',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'amountMinor': amountMinor,
      'paidOn': paidOn.toJson(),
      if (transactionId != null) 'transactionId': transactionId?.toJson(),
      if (note != null) 'note': note,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoicePayment',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'amountMinor': amountMinor,
      'paidOn': paidOn.toJson(),
      if (transactionId != null) 'transactionId': transactionId?.toJson(),
      if (note != null) 'note': note,
      'createdAt': createdAt.toJson(),
    };
  }

  static InvoicePaymentInclude include() {
    return InvoicePaymentInclude._();
  }

  static InvoicePaymentIncludeList includeList({
    _is.WhereExpressionBuilder<InvoicePaymentTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoicePaymentTable>? orderBy,
    _is.OrderByListBuilder<InvoicePaymentTable>? orderByList,
    InvoicePaymentInclude? include,
  }) {
    return InvoicePaymentIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(InvoicePayment.t),
      orderByList: orderByList?.call(InvoicePayment.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoicePaymentImpl extends InvoicePayment {
  _InvoicePaymentImpl({
    _is.UuidValue? id,
    required _is.UuidValue invoiceId,
    required int amountMinor,
    required DateTime paidOn,
    _is.UuidValue? transactionId,
    String? note,
    DateTime? createdAt,
  }) : super._(
         id: id,
         invoiceId: invoiceId,
         amountMinor: amountMinor,
         paidOn: paidOn,
         transactionId: transactionId,
         note: note,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [InvoicePayment]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  InvoicePayment copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? invoiceId,
    int? amountMinor,
    DateTime? paidOn,
    _is.UuidValue? transactionId = const _is.$UndefinedUuidValue(),
    Object? note = _Undefined,
    DateTime? createdAt,
  }) {
    return InvoicePayment(
      id: id is _is.UndefinedSentinel ? this.id : id,
      invoiceId: invoiceId ?? this.invoiceId,
      amountMinor: amountMinor ?? this.amountMinor,
      paidOn: paidOn ?? this.paidOn,
      transactionId: transactionId is _is.UndefinedSentinel
          ? this.transactionId
          : transactionId,
      note: note is String? ? note : this.note,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}

class InvoicePaymentUpdateTable extends _is.UpdateTable<InvoicePaymentTable> {
  InvoicePaymentUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> invoiceId(
    _is.UuidValue value,
  ) => _is.ColumnValue(
    table.invoiceId,
    value,
  );

  _is.ColumnValue<int, int> amountMinor(int value) => _is.ColumnValue(
    table.amountMinor,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> paidOn(DateTime value) => _is.ColumnValue(
    table.paidOn,
    value,
  );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> transactionId(
    _is.UuidValue? value,
  ) => _is.ColumnValue(
    table.transactionId,
    value,
  );

  _is.ColumnValue<String, String> note(String? value) => _is.ColumnValue(
    table.note,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );
}

class InvoicePaymentTable extends _is.Table<_is.UuidValue?> {
  InvoicePaymentTable({super.tableRelation})
    : super(tableName: 'invoice_payment') {
    updateTable = InvoicePaymentUpdateTable(this);
    invoiceId = _is.ColumnUuid(
      'invoiceId',
      this,
    );
    amountMinor = _is.ColumnInt(
      'amountMinor',
      this,
    );
    paidOn = _is.ColumnDateTime(
      'paidOn',
      this,
    );
    transactionId = _is.ColumnUuid(
      'transactionId',
      this,
    );
    note = _is.ColumnString(
      'note',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
  }

  late final InvoicePaymentUpdateTable updateTable;

  late final _is.ColumnUuid invoiceId;

  /// In the invoice currency.
  late final _is.ColumnInt amountMinor;

  /// Calendar date at UTC midnight.
  late final _is.ColumnDateTime paidOn;

  /// The income transaction that brought the money in, when known.
  late final _is.ColumnUuid transactionId;

  late final _is.ColumnString note;

  late final _is.ColumnDateTime createdAt;

  @override
  List<_is.Column> get columns => [
    id,
    invoiceId,
    amountMinor,
    paidOn,
    transactionId,
    note,
    createdAt,
  ];
}

class InvoicePaymentInclude extends _is.IncludeObject {
  InvoicePaymentInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => InvoicePayment.t;
}

class InvoicePaymentIncludeList extends _is.IncludeList {
  InvoicePaymentIncludeList._({
    _is.WhereExpressionBuilder<InvoicePaymentTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(InvoicePayment.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => InvoicePayment.t;
}

class InvoicePaymentRepository {
  const InvoicePaymentRepository._();

  /// Returns a list of [InvoicePayment]s matching the given query parameters.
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
  Future<List<InvoicePayment>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoicePaymentTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoicePaymentTable>? orderBy,
    _is.OrderByListBuilder<InvoicePaymentTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<InvoicePayment>(
      where: where?.call(InvoicePayment.t),
      orderBy: orderBy?.call(InvoicePayment.t),
      orderByList: orderByList?.call(InvoicePayment.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [InvoicePayment]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `InvoicePayment.t`.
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
  _ida.Stream<List<InvoicePayment>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoicePaymentTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoicePaymentTable>? orderBy,
    _is.OrderByListBuilder<InvoicePaymentTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<InvoicePayment>(
      where: where?.call(InvoicePayment.t),
      orderBy: orderBy?.call(InvoicePayment.t),
      orderByList: orderByList?.call(InvoicePayment.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [InvoicePayment] matching the given query parameters.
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
  Future<InvoicePayment?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoicePaymentTable>? where,
    int? offset,
    _is.OrderByBuilder<InvoicePaymentTable>? orderBy,
    _is.OrderByListBuilder<InvoicePaymentTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<InvoicePayment>(
      where: where?.call(InvoicePayment.t),
      orderBy: orderBy?.call(InvoicePayment.t),
      orderByList: orderByList?.call(InvoicePayment.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [InvoicePayment] by its [id] or null if no such row exists.
  Future<InvoicePayment?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<InvoicePayment>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [InvoicePayment]s in the list and returns the inserted rows.
  ///
  /// The returned [InvoicePayment]s will have their `id` fields set.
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
  Future<List<InvoicePayment>> insert(
    _is.DatabaseSession session,
    List<InvoicePayment> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<InvoicePayment>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [InvoicePayment] and returns the inserted row.
  ///
  /// The returned [InvoicePayment] will have its `id` field set.
  Future<InvoicePayment> insertRow(
    _is.DatabaseSession session,
    InvoicePayment row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<InvoicePayment>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [InvoicePayment]s in the list and returns the resulting rows.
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
  /// The returned [InvoicePayment]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoicePayment>> upsert(
    _is.DatabaseSession session,
    List<InvoicePayment> rows, {
    required _is.ColumnSelections<InvoicePaymentTable> conflictColumns,
    _is.ColumnSelections<InvoicePaymentTable>? updateColumns,
    _is.WhereExpressionBuilder<InvoicePaymentTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<InvoicePayment>(
      rows,
      conflictColumns: conflictColumns(InvoicePayment.t),
      updateColumns: updateColumns?.call(InvoicePayment.t),
      updateWhere: updateWhere?.call(InvoicePayment.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [InvoicePayment] and returns the resulting row.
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
  /// The returned [InvoicePayment] will have its `id` field set.
  Future<InvoicePayment?> upsertRow(
    _is.DatabaseSession session,
    InvoicePayment row, {
    required _is.ColumnSelections<InvoicePaymentTable> conflictColumns,
    _is.ColumnSelections<InvoicePaymentTable>? updateColumns,
    _is.WhereExpressionBuilder<InvoicePaymentTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<InvoicePayment>(
      row,
      conflictColumns: conflictColumns(InvoicePayment.t),
      updateColumns: updateColumns?.call(InvoicePayment.t),
      updateWhere: updateWhere?.call(InvoicePayment.t),
      transaction: transaction,
    );
  }

  /// Updates all [InvoicePayment]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoicePayment>> update(
    _is.DatabaseSession session,
    List<InvoicePayment> rows, {
    _is.ColumnSelections<InvoicePaymentTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<InvoicePayment>(
      rows,
      columns: columns?.call(InvoicePayment.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [InvoicePayment]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<InvoicePayment> updateRow(
    _is.DatabaseSession session,
    InvoicePayment row, {
    _is.ColumnSelections<InvoicePaymentTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<InvoicePayment>(
      row,
      columns: columns?.call(InvoicePayment.t),
      transaction: transaction,
    );
  }

  /// Updates a single [InvoicePayment] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<InvoicePayment?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<InvoicePaymentUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<InvoicePayment>(
      id,
      columnValues: columnValues(InvoicePayment.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [InvoicePayment]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoicePayment>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<InvoicePaymentUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<InvoicePaymentTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoicePaymentTable>? orderBy,
    _is.OrderByListBuilder<InvoicePaymentTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<InvoicePayment>(
      columnValues: columnValues(InvoicePayment.t.updateTable),
      where: where(InvoicePayment.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(InvoicePayment.t),
      orderByList: orderByList?.call(InvoicePayment.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [InvoicePayment]s in the list and returns the deleted rows.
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
  Future<List<InvoicePayment>> delete(
    _is.DatabaseSession session,
    List<InvoicePayment> rows, {
    _is.OrderByBuilder<InvoicePaymentTable>? orderBy,
    _is.OrderByListBuilder<InvoicePaymentTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<InvoicePayment>(
      rows,
      orderBy: orderBy?.call(InvoicePayment.t),
      orderByList: orderByList?.call(InvoicePayment.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [InvoicePayment].
  Future<InvoicePayment> deleteRow(
    _is.DatabaseSession session,
    InvoicePayment row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<InvoicePayment>(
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
  Future<List<InvoicePayment>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<InvoicePaymentTable> where,
    _is.OrderByBuilder<InvoicePaymentTable>? orderBy,
    _is.OrderByListBuilder<InvoicePaymentTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<InvoicePayment>(
      where: where(InvoicePayment.t),
      orderBy: orderBy?.call(InvoicePayment.t),
      orderByList: orderByList?.call(InvoicePayment.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoicePaymentTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<InvoicePayment>(
      where: where?.call(InvoicePayment.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [InvoicePayment] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<InvoicePaymentTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<InvoicePayment>(
      where: where(InvoicePayment.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
