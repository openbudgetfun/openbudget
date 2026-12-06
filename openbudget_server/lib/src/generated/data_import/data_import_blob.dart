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

/// A piece of an import's working data: an uploaded file's part, base64
/// encoded, or the read bundle as JSON. Deleted when the import finishes or
/// is discarded. Never returned to clients.
abstract class DataImportBlob
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  DataImportBlob._({
    this.id,
    required this.dataImportId,
    required this.name,
    required this.partIndex,
    required this.content,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory DataImportBlob({
    _is.UuidValue? id,
    required _is.UuidValue dataImportId,
    required String name,
    required int partIndex,
    required String content,
    DateTime? createdAt,
  }) = _DataImportBlobImpl;

  factory DataImportBlob.fromJson(Map<String, dynamic> jsonSerialization) {
    return DataImportBlob(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      dataImportId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['dataImportId'],
      ),
      name: jsonSerialization['name'] as String,
      partIndex: jsonSerialization['partIndex'] as int,
      content: jsonSerialization['content'] as String,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  static final t = DataImportBlobTable();

  static const db = DataImportBlobRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue dataImportId;

  /// The file name, or `bundle` for the read bundle.
  String name;

  int partIndex;

  String content;

  DateTime createdAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [DataImportBlob]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  DataImportBlob copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? dataImportId,
    String? name,
    int? partIndex,
    String? content,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DataImportBlob',
      if (id != null) 'id': id?.toJson(),
      'dataImportId': dataImportId.toJson(),
      'name': name,
      'partIndex': partIndex,
      'content': content,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DataImportBlob',
      if (id != null) 'id': id?.toJson(),
      'dataImportId': dataImportId.toJson(),
      'name': name,
      'partIndex': partIndex,
      'content': content,
      'createdAt': createdAt.toJson(),
    };
  }

  static DataImportBlobInclude include() {
    return DataImportBlobInclude._();
  }

  static DataImportBlobIncludeList includeList({
    _is.WhereExpressionBuilder<DataImportBlobTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportBlobTable>? orderBy,
    _is.OrderByListBuilder<DataImportBlobTable>? orderByList,
    DataImportBlobInclude? include,
  }) {
    return DataImportBlobIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(DataImportBlob.t),
      orderByList: orderByList?.call(DataImportBlob.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _DataImportBlobImpl extends DataImportBlob {
  _DataImportBlobImpl({
    _is.UuidValue? id,
    required _is.UuidValue dataImportId,
    required String name,
    required int partIndex,
    required String content,
    DateTime? createdAt,
  }) : super._(
         id: id,
         dataImportId: dataImportId,
         name: name,
         partIndex: partIndex,
         content: content,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [DataImportBlob]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  DataImportBlob copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? dataImportId,
    String? name,
    int? partIndex,
    String? content,
    DateTime? createdAt,
  }) {
    return DataImportBlob(
      id: id is _is.UndefinedSentinel ? this.id : id,
      dataImportId: dataImportId ?? this.dataImportId,
      name: name ?? this.name,
      partIndex: partIndex ?? this.partIndex,
      content: content ?? this.content,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}

class DataImportBlobUpdateTable extends _is.UpdateTable<DataImportBlobTable> {
  DataImportBlobUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> dataImportId(
    _is.UuidValue value,
  ) => _is.ColumnValue(
    table.dataImportId,
    value,
  );

  _is.ColumnValue<String, String> name(String value) => _is.ColumnValue(
    table.name,
    value,
  );

  _is.ColumnValue<int, int> partIndex(int value) => _is.ColumnValue(
    table.partIndex,
    value,
  );

  _is.ColumnValue<String, String> content(String value) => _is.ColumnValue(
    table.content,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );
}

class DataImportBlobTable extends _is.Table<_is.UuidValue?> {
  DataImportBlobTable({super.tableRelation})
    : super(tableName: 'data_import_blob') {
    updateTable = DataImportBlobUpdateTable(this);
    dataImportId = _is.ColumnUuid(
      'dataImportId',
      this,
    );
    name = _is.ColumnString(
      'name',
      this,
    );
    partIndex = _is.ColumnInt(
      'partIndex',
      this,
    );
    content = _is.ColumnString(
      'content',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
  }

  late final DataImportBlobUpdateTable updateTable;

  late final _is.ColumnUuid dataImportId;

  /// The file name, or `bundle` for the read bundle.
  late final _is.ColumnString name;

  late final _is.ColumnInt partIndex;

  late final _is.ColumnString content;

  late final _is.ColumnDateTime createdAt;

  @override
  List<_is.Column> get columns => [
    id,
    dataImportId,
    name,
    partIndex,
    content,
    createdAt,
  ];
}

class DataImportBlobInclude extends _is.IncludeObject {
  DataImportBlobInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => DataImportBlob.t;
}

class DataImportBlobIncludeList extends _is.IncludeList {
  DataImportBlobIncludeList._({
    _is.WhereExpressionBuilder<DataImportBlobTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(DataImportBlob.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => DataImportBlob.t;
}

class DataImportBlobRepository {
  const DataImportBlobRepository._();

  /// Returns a list of [DataImportBlob]s matching the given query parameters.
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
  Future<List<DataImportBlob>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportBlobTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportBlobTable>? orderBy,
    _is.OrderByListBuilder<DataImportBlobTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<DataImportBlob>(
      where: where?.call(DataImportBlob.t),
      orderBy: orderBy?.call(DataImportBlob.t),
      orderByList: orderByList?.call(DataImportBlob.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [DataImportBlob]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `DataImportBlob.t`.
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
  _ida.Stream<List<DataImportBlob>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportBlobTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportBlobTable>? orderBy,
    _is.OrderByListBuilder<DataImportBlobTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<DataImportBlob>(
      where: where?.call(DataImportBlob.t),
      orderBy: orderBy?.call(DataImportBlob.t),
      orderByList: orderByList?.call(DataImportBlob.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [DataImportBlob] matching the given query parameters.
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
  Future<DataImportBlob?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportBlobTable>? where,
    int? offset,
    _is.OrderByBuilder<DataImportBlobTable>? orderBy,
    _is.OrderByListBuilder<DataImportBlobTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<DataImportBlob>(
      where: where?.call(DataImportBlob.t),
      orderBy: orderBy?.call(DataImportBlob.t),
      orderByList: orderByList?.call(DataImportBlob.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [DataImportBlob] by its [id] or null if no such row exists.
  Future<DataImportBlob?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<DataImportBlob>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [DataImportBlob]s in the list and returns the inserted rows.
  ///
  /// The returned [DataImportBlob]s will have their `id` fields set.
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
  Future<List<DataImportBlob>> insert(
    _is.DatabaseSession session,
    List<DataImportBlob> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<DataImportBlob>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [DataImportBlob] and returns the inserted row.
  ///
  /// The returned [DataImportBlob] will have its `id` field set.
  Future<DataImportBlob> insertRow(
    _is.DatabaseSession session,
    DataImportBlob row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<DataImportBlob>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [DataImportBlob]s in the list and returns the resulting rows.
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
  /// The returned [DataImportBlob]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<DataImportBlob>> upsert(
    _is.DatabaseSession session,
    List<DataImportBlob> rows, {
    required _is.ColumnSelections<DataImportBlobTable> conflictColumns,
    _is.ColumnSelections<DataImportBlobTable>? updateColumns,
    _is.WhereExpressionBuilder<DataImportBlobTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<DataImportBlob>(
      rows,
      conflictColumns: conflictColumns(DataImportBlob.t),
      updateColumns: updateColumns?.call(DataImportBlob.t),
      updateWhere: updateWhere?.call(DataImportBlob.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [DataImportBlob] and returns the resulting row.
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
  /// The returned [DataImportBlob] will have its `id` field set.
  Future<DataImportBlob?> upsertRow(
    _is.DatabaseSession session,
    DataImportBlob row, {
    required _is.ColumnSelections<DataImportBlobTable> conflictColumns,
    _is.ColumnSelections<DataImportBlobTable>? updateColumns,
    _is.WhereExpressionBuilder<DataImportBlobTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<DataImportBlob>(
      row,
      conflictColumns: conflictColumns(DataImportBlob.t),
      updateColumns: updateColumns?.call(DataImportBlob.t),
      updateWhere: updateWhere?.call(DataImportBlob.t),
      transaction: transaction,
    );
  }

  /// Updates all [DataImportBlob]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<DataImportBlob>> update(
    _is.DatabaseSession session,
    List<DataImportBlob> rows, {
    _is.ColumnSelections<DataImportBlobTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<DataImportBlob>(
      rows,
      columns: columns?.call(DataImportBlob.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [DataImportBlob]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<DataImportBlob> updateRow(
    _is.DatabaseSession session,
    DataImportBlob row, {
    _is.ColumnSelections<DataImportBlobTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<DataImportBlob>(
      row,
      columns: columns?.call(DataImportBlob.t),
      transaction: transaction,
    );
  }

  /// Updates a single [DataImportBlob] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<DataImportBlob?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<DataImportBlobUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<DataImportBlob>(
      id,
      columnValues: columnValues(DataImportBlob.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [DataImportBlob]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<DataImportBlob>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<DataImportBlobUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<DataImportBlobTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportBlobTable>? orderBy,
    _is.OrderByListBuilder<DataImportBlobTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<DataImportBlob>(
      columnValues: columnValues(DataImportBlob.t.updateTable),
      where: where(DataImportBlob.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(DataImportBlob.t),
      orderByList: orderByList?.call(DataImportBlob.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [DataImportBlob]s in the list and returns the deleted rows.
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
  Future<List<DataImportBlob>> delete(
    _is.DatabaseSession session,
    List<DataImportBlob> rows, {
    _is.OrderByBuilder<DataImportBlobTable>? orderBy,
    _is.OrderByListBuilder<DataImportBlobTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<DataImportBlob>(
      rows,
      orderBy: orderBy?.call(DataImportBlob.t),
      orderByList: orderByList?.call(DataImportBlob.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [DataImportBlob].
  Future<DataImportBlob> deleteRow(
    _is.DatabaseSession session,
    DataImportBlob row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<DataImportBlob>(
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
  Future<List<DataImportBlob>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<DataImportBlobTable> where,
    _is.OrderByBuilder<DataImportBlobTable>? orderBy,
    _is.OrderByListBuilder<DataImportBlobTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<DataImportBlob>(
      where: where(DataImportBlob.t),
      orderBy: orderBy?.call(DataImportBlob.t),
      orderByList: orderByList?.call(DataImportBlob.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportBlobTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<DataImportBlob>(
      where: where?.call(DataImportBlob.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [DataImportBlob] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<DataImportBlobTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<DataImportBlob>(
      where: where(DataImportBlob.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
