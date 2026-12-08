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

/// An interface an outside AI app wrote for the person: a document in the
/// agent views language and the data it reads. The person opens it inside
/// the AI app or at /views/<id> in OpenBudget.
abstract class AgentView
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  AgentView._({
    this.id,
    required this.userId,
    this.entityId,
    required this.title,
    required this.source,
    required this.dataJson,
    this.appName,
    DateTime? createdAt,
    required this.expiresAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory AgentView({
    _is.UuidValue? id,
    required _is.UuidValue userId,
    _is.UuidValue? entityId,
    required String title,
    required String source,
    required String dataJson,
    String? appName,
    DateTime? createdAt,
    required DateTime expiresAt,
  }) = _AgentViewImpl;

  factory AgentView.fromJson(Map<String, dynamic> jsonSerialization) {
    return AgentView(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      userId: _is.UuidValueJsonExtension.fromJson(jsonSerialization['userId']),
      entityId: jsonSerialization['entityId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['entityId']),
      title: jsonSerialization['title'] as String,
      source: jsonSerialization['source'] as String,
      dataJson: jsonSerialization['dataJson'] as String,
      appName: jsonSerialization['appName'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      expiresAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['expiresAt'],
      ),
    );
  }

  static final t = AgentViewTable();

  static const db = AgentViewRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue userId;

  /// The budget the view is about, when the agent named one.
  _is.UuidValue? entityId;

  String title;

  /// The document: Markdown with components, variables and formulas.
  String source;

  /// The data the document reads, as a JSON object.
  String dataJson;

  /// The AI app that made it, such as "Claude".
  String? appName;

  DateTime createdAt;

  /// Views are kept for a while, then removed.
  DateTime expiresAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [AgentView]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  AgentView copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? userId,
    _is.UuidValue? entityId = const _is.$UndefinedUuidValue(),
    String? title,
    String? source,
    String? dataJson,
    String? appName,
    DateTime? createdAt,
    DateTime? expiresAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AgentView',
      if (id != null) 'id': id?.toJson(),
      'userId': userId.toJson(),
      if (entityId != null) 'entityId': entityId?.toJson(),
      'title': title,
      'source': source,
      'dataJson': dataJson,
      if (appName != null) 'appName': appName,
      'createdAt': createdAt.toJson(),
      'expiresAt': expiresAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {};
  }

  static AgentViewInclude include() {
    return AgentViewInclude._();
  }

  static AgentViewIncludeList includeList({
    _is.WhereExpressionBuilder<AgentViewTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentViewTable>? orderBy,
    _is.OrderByListBuilder<AgentViewTable>? orderByList,
    AgentViewInclude? include,
  }) {
    return AgentViewIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AgentView.t),
      orderByList: orderByList?.call(AgentView.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _AgentViewImpl extends AgentView {
  _AgentViewImpl({
    _is.UuidValue? id,
    required _is.UuidValue userId,
    _is.UuidValue? entityId,
    required String title,
    required String source,
    required String dataJson,
    String? appName,
    DateTime? createdAt,
    required DateTime expiresAt,
  }) : super._(
         id: id,
         userId: userId,
         entityId: entityId,
         title: title,
         source: source,
         dataJson: dataJson,
         appName: appName,
         createdAt: createdAt,
         expiresAt: expiresAt,
       );

  /// Returns a shallow copy of this [AgentView]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  AgentView copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? userId,
    _is.UuidValue? entityId = const _is.$UndefinedUuidValue(),
    String? title,
    String? source,
    String? dataJson,
    Object? appName = _Undefined,
    DateTime? createdAt,
    DateTime? expiresAt,
  }) {
    return AgentView(
      id: id is _is.UndefinedSentinel ? this.id : id,
      userId: userId ?? this.userId,
      entityId: entityId is _is.UndefinedSentinel ? this.entityId : entityId,
      title: title ?? this.title,
      source: source ?? this.source,
      dataJson: dataJson ?? this.dataJson,
      appName: appName is String? ? appName : this.appName,
      createdAt: createdAt ?? this.createdAt,
      expiresAt: expiresAt ?? this.expiresAt,
    );
  }
}

class AgentViewUpdateTable extends _is.UpdateTable<AgentViewTable> {
  AgentViewUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> userId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.userId,
        value,
      );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(
    _is.UuidValue? value,
  ) => _is.ColumnValue(
    table.entityId,
    value,
  );

  _is.ColumnValue<String, String> title(String value) => _is.ColumnValue(
    table.title,
    value,
  );

  _is.ColumnValue<String, String> source(String value) => _is.ColumnValue(
    table.source,
    value,
  );

  _is.ColumnValue<String, String> dataJson(String value) => _is.ColumnValue(
    table.dataJson,
    value,
  );

  _is.ColumnValue<String, String> appName(String? value) => _is.ColumnValue(
    table.appName,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> expiresAt(DateTime value) =>
      _is.ColumnValue(
        table.expiresAt,
        value,
      );
}

class AgentViewTable extends _is.Table<_is.UuidValue?> {
  AgentViewTable({super.tableRelation}) : super(tableName: 'agent_view') {
    updateTable = AgentViewUpdateTable(this);
    userId = _is.ColumnUuid(
      'userId',
      this,
    );
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    title = _is.ColumnString(
      'title',
      this,
    );
    source = _is.ColumnString(
      'source',
      this,
    );
    dataJson = _is.ColumnString(
      'dataJson',
      this,
    );
    appName = _is.ColumnString(
      'appName',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
    expiresAt = _is.ColumnDateTime(
      'expiresAt',
      this,
    );
  }

  late final AgentViewUpdateTable updateTable;

  late final _is.ColumnUuid userId;

  /// The budget the view is about, when the agent named one.
  late final _is.ColumnUuid entityId;

  late final _is.ColumnString title;

  /// The document: Markdown with components, variables and formulas.
  late final _is.ColumnString source;

  /// The data the document reads, as a JSON object.
  late final _is.ColumnString dataJson;

  /// The AI app that made it, such as "Claude".
  late final _is.ColumnString appName;

  late final _is.ColumnDateTime createdAt;

  /// Views are kept for a while, then removed.
  late final _is.ColumnDateTime expiresAt;

  @override
  List<_is.Column> get columns => [
    id,
    userId,
    entityId,
    title,
    source,
    dataJson,
    appName,
    createdAt,
    expiresAt,
  ];
}

class AgentViewInclude extends _is.IncludeObject {
  AgentViewInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => AgentView.t;
}

class AgentViewIncludeList extends _is.IncludeList {
  AgentViewIncludeList._({
    _is.WhereExpressionBuilder<AgentViewTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(AgentView.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => AgentView.t;
}

class AgentViewRepository {
  const AgentViewRepository._();

  /// Returns a list of [AgentView]s matching the given query parameters.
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
  Future<List<AgentView>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentViewTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentViewTable>? orderBy,
    _is.OrderByListBuilder<AgentViewTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<AgentView>(
      where: where?.call(AgentView.t),
      orderBy: orderBy?.call(AgentView.t),
      orderByList: orderByList?.call(AgentView.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [AgentView]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `AgentView.t`.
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
  _ida.Stream<List<AgentView>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentViewTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentViewTable>? orderBy,
    _is.OrderByListBuilder<AgentViewTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<AgentView>(
      where: where?.call(AgentView.t),
      orderBy: orderBy?.call(AgentView.t),
      orderByList: orderByList?.call(AgentView.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [AgentView] matching the given query parameters.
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
  Future<AgentView?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentViewTable>? where,
    int? offset,
    _is.OrderByBuilder<AgentViewTable>? orderBy,
    _is.OrderByListBuilder<AgentViewTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<AgentView>(
      where: where?.call(AgentView.t),
      orderBy: orderBy?.call(AgentView.t),
      orderByList: orderByList?.call(AgentView.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [AgentView] by its [id] or null if no such row exists.
  Future<AgentView?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<AgentView>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [AgentView]s in the list and returns the inserted rows.
  ///
  /// The returned [AgentView]s will have their `id` fields set.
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
  Future<List<AgentView>> insert(
    _is.DatabaseSession session,
    List<AgentView> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<AgentView>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [AgentView] and returns the inserted row.
  ///
  /// The returned [AgentView] will have its `id` field set.
  Future<AgentView> insertRow(
    _is.DatabaseSession session,
    AgentView row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<AgentView>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [AgentView]s in the list and returns the resulting rows.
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
  /// The returned [AgentView]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentView>> upsert(
    _is.DatabaseSession session,
    List<AgentView> rows, {
    required _is.ColumnSelections<AgentViewTable> conflictColumns,
    _is.ColumnSelections<AgentViewTable>? updateColumns,
    _is.WhereExpressionBuilder<AgentViewTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<AgentView>(
      rows,
      conflictColumns: conflictColumns(AgentView.t),
      updateColumns: updateColumns?.call(AgentView.t),
      updateWhere: updateWhere?.call(AgentView.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [AgentView] and returns the resulting row.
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
  /// The returned [AgentView] will have its `id` field set.
  Future<AgentView?> upsertRow(
    _is.DatabaseSession session,
    AgentView row, {
    required _is.ColumnSelections<AgentViewTable> conflictColumns,
    _is.ColumnSelections<AgentViewTable>? updateColumns,
    _is.WhereExpressionBuilder<AgentViewTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<AgentView>(
      row,
      conflictColumns: conflictColumns(AgentView.t),
      updateColumns: updateColumns?.call(AgentView.t),
      updateWhere: updateWhere?.call(AgentView.t),
      transaction: transaction,
    );
  }

  /// Updates all [AgentView]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentView>> update(
    _is.DatabaseSession session,
    List<AgentView> rows, {
    _is.ColumnSelections<AgentViewTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<AgentView>(
      rows,
      columns: columns?.call(AgentView.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [AgentView]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<AgentView> updateRow(
    _is.DatabaseSession session,
    AgentView row, {
    _is.ColumnSelections<AgentViewTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<AgentView>(
      row,
      columns: columns?.call(AgentView.t),
      transaction: transaction,
    );
  }

  /// Updates a single [AgentView] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<AgentView?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<AgentViewUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<AgentView>(
      id,
      columnValues: columnValues(AgentView.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [AgentView]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentView>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<AgentViewUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<AgentViewTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentViewTable>? orderBy,
    _is.OrderByListBuilder<AgentViewTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<AgentView>(
      columnValues: columnValues(AgentView.t.updateTable),
      where: where(AgentView.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AgentView.t),
      orderByList: orderByList?.call(AgentView.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [AgentView]s in the list and returns the deleted rows.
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
  Future<List<AgentView>> delete(
    _is.DatabaseSession session,
    List<AgentView> rows, {
    _is.OrderByBuilder<AgentViewTable>? orderBy,
    _is.OrderByListBuilder<AgentViewTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<AgentView>(
      rows,
      orderBy: orderBy?.call(AgentView.t),
      orderByList: orderByList?.call(AgentView.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [AgentView].
  Future<AgentView> deleteRow(
    _is.DatabaseSession session,
    AgentView row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<AgentView>(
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
  Future<List<AgentView>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AgentViewTable> where,
    _is.OrderByBuilder<AgentViewTable>? orderBy,
    _is.OrderByListBuilder<AgentViewTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<AgentView>(
      where: where(AgentView.t),
      orderBy: orderBy?.call(AgentView.t),
      orderByList: orderByList?.call(AgentView.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentViewTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<AgentView>(
      where: where?.call(AgentView.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [AgentView] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AgentViewTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<AgentView>(
      where: where(AgentView.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
