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

/// Immutable owner-local catalogue identities shared across private decisions.
abstract class PurchaseReference
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  PurchaseReference._({
    this.id,
    required this.userId,
    required this.entityId,
    required this.reference,
    required this.detailsJson,
  });

  factory PurchaseReference({
    _is.UuidValue? id,
    required _is.UuidValue userId,
    required _is.UuidValue entityId,
    required String reference,
    required String detailsJson,
  }) = _PurchaseReferenceImpl;

  factory PurchaseReference.fromJson(Map<String, dynamic> jsonSerialization) {
    return PurchaseReference(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      userId: _is.UuidValueJsonExtension.fromJson(jsonSerialization['userId']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      reference: jsonSerialization['reference'] as String,
      detailsJson: jsonSerialization['detailsJson'] as String,
    );
  }

  static final t = PurchaseReferenceTable();

  static const db = PurchaseReferenceRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue userId;

  _is.UuidValue entityId;

  String reference;

  String detailsJson;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [PurchaseReference]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  PurchaseReference copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? userId,
    _is.UuidValue? entityId,
    String? reference,
    String? detailsJson,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'PurchaseReference',
      if (id != null) 'id': id?.toJson(),
      'userId': userId.toJson(),
      'entityId': entityId.toJson(),
      'reference': reference,
      'detailsJson': detailsJson,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {};
  }

  static PurchaseReferenceInclude include() {
    return PurchaseReferenceInclude._();
  }

  static PurchaseReferenceIncludeList includeList({
    _is.WhereExpressionBuilder<PurchaseReferenceTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<PurchaseReferenceTable>? orderBy,
    _is.OrderByListBuilder<PurchaseReferenceTable>? orderByList,
    PurchaseReferenceInclude? include,
  }) {
    return PurchaseReferenceIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(PurchaseReference.t),
      orderByList: orderByList?.call(PurchaseReference.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _PurchaseReferenceImpl extends PurchaseReference {
  _PurchaseReferenceImpl({
    _is.UuidValue? id,
    required _is.UuidValue userId,
    required _is.UuidValue entityId,
    required String reference,
    required String detailsJson,
  }) : super._(
         id: id,
         userId: userId,
         entityId: entityId,
         reference: reference,
         detailsJson: detailsJson,
       );

  /// Returns a shallow copy of this [PurchaseReference]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  PurchaseReference copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? userId,
    _is.UuidValue? entityId,
    String? reference,
    String? detailsJson,
  }) {
    return PurchaseReference(
      id: id is _is.UndefinedSentinel ? this.id : id,
      userId: userId ?? this.userId,
      entityId: entityId ?? this.entityId,
      reference: reference ?? this.reference,
      detailsJson: detailsJson ?? this.detailsJson,
    );
  }
}

class PurchaseReferenceUpdateTable
    extends _is.UpdateTable<PurchaseReferenceTable> {
  PurchaseReferenceUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> userId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.userId,
        value,
      );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<String, String> reference(String value) => _is.ColumnValue(
    table.reference,
    value,
  );

  _is.ColumnValue<String, String> detailsJson(String value) => _is.ColumnValue(
    table.detailsJson,
    value,
  );
}

class PurchaseReferenceTable extends _is.Table<_is.UuidValue?> {
  PurchaseReferenceTable({super.tableRelation})
    : super(tableName: 'purchase_reference') {
    updateTable = PurchaseReferenceUpdateTable(this);
    userId = _is.ColumnUuid(
      'userId',
      this,
    );
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    reference = _is.ColumnString(
      'reference',
      this,
    );
    detailsJson = _is.ColumnString(
      'detailsJson',
      this,
    );
  }

  late final PurchaseReferenceUpdateTable updateTable;

  late final _is.ColumnUuid userId;

  late final _is.ColumnUuid entityId;

  late final _is.ColumnString reference;

  late final _is.ColumnString detailsJson;

  @override
  List<_is.Column> get columns => [
    id,
    userId,
    entityId,
    reference,
    detailsJson,
  ];
}

class PurchaseReferenceInclude extends _is.IncludeObject {
  PurchaseReferenceInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => PurchaseReference.t;
}

class PurchaseReferenceIncludeList extends _is.IncludeList {
  PurchaseReferenceIncludeList._({
    _is.WhereExpressionBuilder<PurchaseReferenceTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(PurchaseReference.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => PurchaseReference.t;
}

class PurchaseReferenceRepository {
  const PurchaseReferenceRepository._();

  /// Returns a list of [PurchaseReference]s matching the given query parameters.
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
  Future<List<PurchaseReference>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<PurchaseReferenceTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<PurchaseReferenceTable>? orderBy,
    _is.OrderByListBuilder<PurchaseReferenceTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<PurchaseReference>(
      where: where?.call(PurchaseReference.t),
      orderBy: orderBy?.call(PurchaseReference.t),
      orderByList: orderByList?.call(PurchaseReference.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [PurchaseReference]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `PurchaseReference.t`.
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
  _ida.Stream<List<PurchaseReference>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<PurchaseReferenceTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<PurchaseReferenceTable>? orderBy,
    _is.OrderByListBuilder<PurchaseReferenceTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<PurchaseReference>(
      where: where?.call(PurchaseReference.t),
      orderBy: orderBy?.call(PurchaseReference.t),
      orderByList: orderByList?.call(PurchaseReference.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [PurchaseReference] matching the given query parameters.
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
  Future<PurchaseReference?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<PurchaseReferenceTable>? where,
    int? offset,
    _is.OrderByBuilder<PurchaseReferenceTable>? orderBy,
    _is.OrderByListBuilder<PurchaseReferenceTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<PurchaseReference>(
      where: where?.call(PurchaseReference.t),
      orderBy: orderBy?.call(PurchaseReference.t),
      orderByList: orderByList?.call(PurchaseReference.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [PurchaseReference] by its [id] or null if no such row exists.
  Future<PurchaseReference?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<PurchaseReference>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [PurchaseReference]s in the list and returns the inserted rows.
  ///
  /// The returned [PurchaseReference]s will have their `id` fields set.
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
  Future<List<PurchaseReference>> insert(
    _is.DatabaseSession session,
    List<PurchaseReference> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<PurchaseReference>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [PurchaseReference] and returns the inserted row.
  ///
  /// The returned [PurchaseReference] will have its `id` field set.
  Future<PurchaseReference> insertRow(
    _is.DatabaseSession session,
    PurchaseReference row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<PurchaseReference>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [PurchaseReference]s in the list and returns the resulting rows.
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
  /// The returned [PurchaseReference]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<PurchaseReference>> upsert(
    _is.DatabaseSession session,
    List<PurchaseReference> rows, {
    required _is.ColumnSelections<PurchaseReferenceTable> conflictColumns,
    _is.ColumnSelections<PurchaseReferenceTable>? updateColumns,
    _is.WhereExpressionBuilder<PurchaseReferenceTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<PurchaseReference>(
      rows,
      conflictColumns: conflictColumns(PurchaseReference.t),
      updateColumns: updateColumns?.call(PurchaseReference.t),
      updateWhere: updateWhere?.call(PurchaseReference.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [PurchaseReference] and returns the resulting row.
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
  /// The returned [PurchaseReference] will have its `id` field set.
  Future<PurchaseReference?> upsertRow(
    _is.DatabaseSession session,
    PurchaseReference row, {
    required _is.ColumnSelections<PurchaseReferenceTable> conflictColumns,
    _is.ColumnSelections<PurchaseReferenceTable>? updateColumns,
    _is.WhereExpressionBuilder<PurchaseReferenceTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<PurchaseReference>(
      row,
      conflictColumns: conflictColumns(PurchaseReference.t),
      updateColumns: updateColumns?.call(PurchaseReference.t),
      updateWhere: updateWhere?.call(PurchaseReference.t),
      transaction: transaction,
    );
  }

  /// Updates all [PurchaseReference]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<PurchaseReference>> update(
    _is.DatabaseSession session,
    List<PurchaseReference> rows, {
    _is.ColumnSelections<PurchaseReferenceTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<PurchaseReference>(
      rows,
      columns: columns?.call(PurchaseReference.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [PurchaseReference]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<PurchaseReference> updateRow(
    _is.DatabaseSession session,
    PurchaseReference row, {
    _is.ColumnSelections<PurchaseReferenceTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<PurchaseReference>(
      row,
      columns: columns?.call(PurchaseReference.t),
      transaction: transaction,
    );
  }

  /// Updates a single [PurchaseReference] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<PurchaseReference?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<PurchaseReferenceUpdateTable>
    columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<PurchaseReference>(
      id,
      columnValues: columnValues(PurchaseReference.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [PurchaseReference]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<PurchaseReference>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<PurchaseReferenceUpdateTable>
    columnValues,
    required _is.WhereExpressionBuilder<PurchaseReferenceTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<PurchaseReferenceTable>? orderBy,
    _is.OrderByListBuilder<PurchaseReferenceTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<PurchaseReference>(
      columnValues: columnValues(PurchaseReference.t.updateTable),
      where: where(PurchaseReference.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(PurchaseReference.t),
      orderByList: orderByList?.call(PurchaseReference.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [PurchaseReference]s in the list and returns the deleted rows.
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
  Future<List<PurchaseReference>> delete(
    _is.DatabaseSession session,
    List<PurchaseReference> rows, {
    _is.OrderByBuilder<PurchaseReferenceTable>? orderBy,
    _is.OrderByListBuilder<PurchaseReferenceTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<PurchaseReference>(
      rows,
      orderBy: orderBy?.call(PurchaseReference.t),
      orderByList: orderByList?.call(PurchaseReference.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [PurchaseReference].
  Future<PurchaseReference> deleteRow(
    _is.DatabaseSession session,
    PurchaseReference row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<PurchaseReference>(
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
  Future<List<PurchaseReference>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<PurchaseReferenceTable> where,
    _is.OrderByBuilder<PurchaseReferenceTable>? orderBy,
    _is.OrderByListBuilder<PurchaseReferenceTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<PurchaseReference>(
      where: where(PurchaseReference.t),
      orderBy: orderBy?.call(PurchaseReference.t),
      orderByList: orderByList?.call(PurchaseReference.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<PurchaseReferenceTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<PurchaseReference>(
      where: where?.call(PurchaseReference.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [PurchaseReference] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<PurchaseReferenceTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<PurchaseReference>(
      where: where(PurchaseReference.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
