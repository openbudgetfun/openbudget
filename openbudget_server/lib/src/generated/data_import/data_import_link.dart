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

/// A record another app had, and the row an import made for it. Running the
/// same import again skips every linked record, so it adds only what is new.
abstract class DataImportLink
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  DataImportLink._({
    this.id,
    required this.entityId,
    required this.scope,
    required this.kind,
    required this.sourceId,
    this.targetId,
    required this.dataImportId,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory DataImportLink({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required String scope,
    required String kind,
    required String sourceId,
    _is.UuidValue? targetId,
    required _is.UuidValue dataImportId,
    DateTime? createdAt,
  }) = _DataImportLinkImpl;

  factory DataImportLink.fromJson(Map<String, dynamic> jsonSerialization) {
    return DataImportLink(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      scope: jsonSerialization['scope'] as String,
      kind: jsonSerialization['kind'] as String,
      sourceId: jsonSerialization['sourceId'] as String,
      targetId: jsonSerialization['targetId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['targetId']),
      dataImportId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['dataImportId'],
      ),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  static final t = DataImportLinkTable();

  static const db = DataImportLinkRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  /// The source family and its scope, such as `ynab:<plan id>` or `monarch`.
  String scope;

  /// account, category, envelope, goal, transaction, transfer, allocation,
  /// contact or invoice.
  String kind;

  String sourceId;

  /// The row made. Null when the record could not be written and was
  /// skipped, so later steps do not retry it forever.
  _is.UuidValue? targetId;

  _is.UuidValue dataImportId;

  DateTime createdAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [DataImportLink]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  DataImportLink copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    String? scope,
    String? kind,
    String? sourceId,
    _is.UuidValue? targetId = const _is.$UndefinedUuidValue(),
    _is.UuidValue? dataImportId,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DataImportLink',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'scope': scope,
      'kind': kind,
      'sourceId': sourceId,
      if (targetId != null) 'targetId': targetId?.toJson(),
      'dataImportId': dataImportId.toJson(),
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DataImportLink',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'scope': scope,
      'kind': kind,
      'sourceId': sourceId,
      if (targetId != null) 'targetId': targetId?.toJson(),
      'dataImportId': dataImportId.toJson(),
      'createdAt': createdAt.toJson(),
    };
  }

  static DataImportLinkInclude include() {
    return DataImportLinkInclude._();
  }

  static DataImportLinkIncludeList includeList({
    _is.WhereExpressionBuilder<DataImportLinkTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportLinkTable>? orderBy,
    _is.OrderByListBuilder<DataImportLinkTable>? orderByList,
    DataImportLinkInclude? include,
  }) {
    return DataImportLinkIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(DataImportLink.t),
      orderByList: orderByList?.call(DataImportLink.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _DataImportLinkImpl extends DataImportLink {
  _DataImportLinkImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required String scope,
    required String kind,
    required String sourceId,
    _is.UuidValue? targetId,
    required _is.UuidValue dataImportId,
    DateTime? createdAt,
  }) : super._(
         id: id,
         entityId: entityId,
         scope: scope,
         kind: kind,
         sourceId: sourceId,
         targetId: targetId,
         dataImportId: dataImportId,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [DataImportLink]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  DataImportLink copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    String? scope,
    String? kind,
    String? sourceId,
    _is.UuidValue? targetId = const _is.$UndefinedUuidValue(),
    _is.UuidValue? dataImportId,
    DateTime? createdAt,
  }) {
    return DataImportLink(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      scope: scope ?? this.scope,
      kind: kind ?? this.kind,
      sourceId: sourceId ?? this.sourceId,
      targetId: targetId is _is.UndefinedSentinel ? this.targetId : targetId,
      dataImportId: dataImportId ?? this.dataImportId,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}

class DataImportLinkUpdateTable extends _is.UpdateTable<DataImportLinkTable> {
  DataImportLinkUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<String, String> scope(String value) => _is.ColumnValue(
    table.scope,
    value,
  );

  _is.ColumnValue<String, String> kind(String value) => _is.ColumnValue(
    table.kind,
    value,
  );

  _is.ColumnValue<String, String> sourceId(String value) => _is.ColumnValue(
    table.sourceId,
    value,
  );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> targetId(
    _is.UuidValue? value,
  ) => _is.ColumnValue(
    table.targetId,
    value,
  );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> dataImportId(
    _is.UuidValue value,
  ) => _is.ColumnValue(
    table.dataImportId,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );
}

class DataImportLinkTable extends _is.Table<_is.UuidValue?> {
  DataImportLinkTable({super.tableRelation})
    : super(tableName: 'data_import_link') {
    updateTable = DataImportLinkUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    scope = _is.ColumnString(
      'scope',
      this,
    );
    kind = _is.ColumnString(
      'kind',
      this,
    );
    sourceId = _is.ColumnString(
      'sourceId',
      this,
    );
    targetId = _is.ColumnUuid(
      'targetId',
      this,
    );
    dataImportId = _is.ColumnUuid(
      'dataImportId',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
  }

  late final DataImportLinkUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  /// The source family and its scope, such as `ynab:<plan id>` or `monarch`.
  late final _is.ColumnString scope;

  /// account, category, envelope, goal, transaction, transfer, allocation,
  /// contact or invoice.
  late final _is.ColumnString kind;

  late final _is.ColumnString sourceId;

  /// The row made. Null when the record could not be written and was
  /// skipped, so later steps do not retry it forever.
  late final _is.ColumnUuid targetId;

  late final _is.ColumnUuid dataImportId;

  late final _is.ColumnDateTime createdAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    scope,
    kind,
    sourceId,
    targetId,
    dataImportId,
    createdAt,
  ];
}

class DataImportLinkInclude extends _is.IncludeObject {
  DataImportLinkInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => DataImportLink.t;
}

class DataImportLinkIncludeList extends _is.IncludeList {
  DataImportLinkIncludeList._({
    _is.WhereExpressionBuilder<DataImportLinkTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(DataImportLink.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => DataImportLink.t;
}

class DataImportLinkRepository {
  const DataImportLinkRepository._();

  /// Returns a list of [DataImportLink]s matching the given query parameters.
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
  Future<List<DataImportLink>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportLinkTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportLinkTable>? orderBy,
    _is.OrderByListBuilder<DataImportLinkTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<DataImportLink>(
      where: where?.call(DataImportLink.t),
      orderBy: orderBy?.call(DataImportLink.t),
      orderByList: orderByList?.call(DataImportLink.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [DataImportLink]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `DataImportLink.t`.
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
  _ida.Stream<List<DataImportLink>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportLinkTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportLinkTable>? orderBy,
    _is.OrderByListBuilder<DataImportLinkTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<DataImportLink>(
      where: where?.call(DataImportLink.t),
      orderBy: orderBy?.call(DataImportLink.t),
      orderByList: orderByList?.call(DataImportLink.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [DataImportLink] matching the given query parameters.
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
  Future<DataImportLink?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportLinkTable>? where,
    int? offset,
    _is.OrderByBuilder<DataImportLinkTable>? orderBy,
    _is.OrderByListBuilder<DataImportLinkTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<DataImportLink>(
      where: where?.call(DataImportLink.t),
      orderBy: orderBy?.call(DataImportLink.t),
      orderByList: orderByList?.call(DataImportLink.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [DataImportLink] by its [id] or null if no such row exists.
  Future<DataImportLink?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<DataImportLink>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [DataImportLink]s in the list and returns the inserted rows.
  ///
  /// The returned [DataImportLink]s will have their `id` fields set.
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
  Future<List<DataImportLink>> insert(
    _is.DatabaseSession session,
    List<DataImportLink> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<DataImportLink>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [DataImportLink] and returns the inserted row.
  ///
  /// The returned [DataImportLink] will have its `id` field set.
  Future<DataImportLink> insertRow(
    _is.DatabaseSession session,
    DataImportLink row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<DataImportLink>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [DataImportLink]s in the list and returns the resulting rows.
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
  /// The returned [DataImportLink]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<DataImportLink>> upsert(
    _is.DatabaseSession session,
    List<DataImportLink> rows, {
    required _is.ColumnSelections<DataImportLinkTable> conflictColumns,
    _is.ColumnSelections<DataImportLinkTable>? updateColumns,
    _is.WhereExpressionBuilder<DataImportLinkTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<DataImportLink>(
      rows,
      conflictColumns: conflictColumns(DataImportLink.t),
      updateColumns: updateColumns?.call(DataImportLink.t),
      updateWhere: updateWhere?.call(DataImportLink.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [DataImportLink] and returns the resulting row.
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
  /// The returned [DataImportLink] will have its `id` field set.
  Future<DataImportLink?> upsertRow(
    _is.DatabaseSession session,
    DataImportLink row, {
    required _is.ColumnSelections<DataImportLinkTable> conflictColumns,
    _is.ColumnSelections<DataImportLinkTable>? updateColumns,
    _is.WhereExpressionBuilder<DataImportLinkTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<DataImportLink>(
      row,
      conflictColumns: conflictColumns(DataImportLink.t),
      updateColumns: updateColumns?.call(DataImportLink.t),
      updateWhere: updateWhere?.call(DataImportLink.t),
      transaction: transaction,
    );
  }

  /// Updates all [DataImportLink]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<DataImportLink>> update(
    _is.DatabaseSession session,
    List<DataImportLink> rows, {
    _is.ColumnSelections<DataImportLinkTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<DataImportLink>(
      rows,
      columns: columns?.call(DataImportLink.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [DataImportLink]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<DataImportLink> updateRow(
    _is.DatabaseSession session,
    DataImportLink row, {
    _is.ColumnSelections<DataImportLinkTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<DataImportLink>(
      row,
      columns: columns?.call(DataImportLink.t),
      transaction: transaction,
    );
  }

  /// Updates a single [DataImportLink] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<DataImportLink?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<DataImportLinkUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<DataImportLink>(
      id,
      columnValues: columnValues(DataImportLink.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [DataImportLink]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<DataImportLink>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<DataImportLinkUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<DataImportLinkTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportLinkTable>? orderBy,
    _is.OrderByListBuilder<DataImportLinkTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<DataImportLink>(
      columnValues: columnValues(DataImportLink.t.updateTable),
      where: where(DataImportLink.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(DataImportLink.t),
      orderByList: orderByList?.call(DataImportLink.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [DataImportLink]s in the list and returns the deleted rows.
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
  Future<List<DataImportLink>> delete(
    _is.DatabaseSession session,
    List<DataImportLink> rows, {
    _is.OrderByBuilder<DataImportLinkTable>? orderBy,
    _is.OrderByListBuilder<DataImportLinkTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<DataImportLink>(
      rows,
      orderBy: orderBy?.call(DataImportLink.t),
      orderByList: orderByList?.call(DataImportLink.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [DataImportLink].
  Future<DataImportLink> deleteRow(
    _is.DatabaseSession session,
    DataImportLink row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<DataImportLink>(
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
  Future<List<DataImportLink>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<DataImportLinkTable> where,
    _is.OrderByBuilder<DataImportLinkTable>? orderBy,
    _is.OrderByListBuilder<DataImportLinkTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<DataImportLink>(
      where: where(DataImportLink.t),
      orderBy: orderBy?.call(DataImportLink.t),
      orderByList: orderByList?.call(DataImportLink.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportLinkTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<DataImportLink>(
      where: where?.call(DataImportLink.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [DataImportLink] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<DataImportLinkTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<DataImportLink>(
      where: where(DataImportLink.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
