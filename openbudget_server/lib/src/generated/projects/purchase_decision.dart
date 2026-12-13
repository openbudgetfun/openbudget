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

/// Owner-private purchase drafts. Views expire independently.
abstract class PurchaseDecision
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  PurchaseDecision._({
    this.id,
    required this.userId,
    required this.entityId,
    required this.title,
    this.projectId,
    this.selectedPlan,
    required this.planJson,
    required this.revision,
    DateTime? updatedAt,
  }) : updatedAt = updatedAt ?? DateTime.now();

  factory PurchaseDecision({
    _is.UuidValue? id,
    required _is.UuidValue userId,
    required _is.UuidValue entityId,
    required String title,
    _is.UuidValue? projectId,
    String? selectedPlan,
    required String planJson,
    required int revision,
    DateTime? updatedAt,
  }) = _PurchaseDecisionImpl;

  factory PurchaseDecision.fromJson(Map<String, dynamic> jsonSerialization) {
    return PurchaseDecision(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      userId: _is.UuidValueJsonExtension.fromJson(jsonSerialization['userId']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      title: jsonSerialization['title'] as String,
      projectId: jsonSerialization['projectId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['projectId']),
      selectedPlan: jsonSerialization['selectedPlan'] as String?,
      planJson: jsonSerialization['planJson'] as String,
      revision: jsonSerialization['revision'] as int,
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  static final t = PurchaseDecisionTable();

  static const db = PurchaseDecisionRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue userId;

  _is.UuidValue entityId;

  String title;

  _is.UuidValue? projectId;

  String? selectedPlan;

  String planJson;

  int revision;

  DateTime updatedAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [PurchaseDecision]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  PurchaseDecision copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? userId,
    _is.UuidValue? entityId,
    String? title,
    _is.UuidValue? projectId = const _is.$UndefinedUuidValue(),
    String? selectedPlan,
    String? planJson,
    int? revision,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'PurchaseDecision',
      if (id != null) 'id': id?.toJson(),
      'userId': userId.toJson(),
      'entityId': entityId.toJson(),
      'title': title,
      if (projectId != null) 'projectId': projectId?.toJson(),
      if (selectedPlan != null) 'selectedPlan': selectedPlan,
      'planJson': planJson,
      'revision': revision,
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {};
  }

  static PurchaseDecisionInclude include() {
    return PurchaseDecisionInclude._();
  }

  static PurchaseDecisionIncludeList includeList({
    _is.WhereExpressionBuilder<PurchaseDecisionTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<PurchaseDecisionTable>? orderBy,
    _is.OrderByListBuilder<PurchaseDecisionTable>? orderByList,
    PurchaseDecisionInclude? include,
  }) {
    return PurchaseDecisionIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(PurchaseDecision.t),
      orderByList: orderByList?.call(PurchaseDecision.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _PurchaseDecisionImpl extends PurchaseDecision {
  _PurchaseDecisionImpl({
    _is.UuidValue? id,
    required _is.UuidValue userId,
    required _is.UuidValue entityId,
    required String title,
    _is.UuidValue? projectId,
    String? selectedPlan,
    required String planJson,
    required int revision,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         userId: userId,
         entityId: entityId,
         title: title,
         projectId: projectId,
         selectedPlan: selectedPlan,
         planJson: planJson,
         revision: revision,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [PurchaseDecision]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  PurchaseDecision copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? userId,
    _is.UuidValue? entityId,
    String? title,
    _is.UuidValue? projectId = const _is.$UndefinedUuidValue(),
    Object? selectedPlan = _Undefined,
    String? planJson,
    int? revision,
    DateTime? updatedAt,
  }) {
    return PurchaseDecision(
      id: id is _is.UndefinedSentinel ? this.id : id,
      userId: userId ?? this.userId,
      entityId: entityId ?? this.entityId,
      title: title ?? this.title,
      projectId: projectId is _is.UndefinedSentinel
          ? this.projectId
          : projectId,
      selectedPlan: selectedPlan is String? ? selectedPlan : this.selectedPlan,
      planJson: planJson ?? this.planJson,
      revision: revision ?? this.revision,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}

class PurchaseDecisionUpdateTable
    extends _is.UpdateTable<PurchaseDecisionTable> {
  PurchaseDecisionUpdateTable(super.table);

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

  _is.ColumnValue<String, String> title(String value) => _is.ColumnValue(
    table.title,
    value,
  );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> projectId(
    _is.UuidValue? value,
  ) => _is.ColumnValue(
    table.projectId,
    value,
  );

  _is.ColumnValue<String, String> selectedPlan(String? value) =>
      _is.ColumnValue(
        table.selectedPlan,
        value,
      );

  _is.ColumnValue<String, String> planJson(String value) => _is.ColumnValue(
    table.planJson,
    value,
  );

  _is.ColumnValue<int, int> revision(int value) => _is.ColumnValue(
    table.revision,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> updatedAt(DateTime value) =>
      _is.ColumnValue(
        table.updatedAt,
        value,
      );
}

class PurchaseDecisionTable extends _is.Table<_is.UuidValue?> {
  PurchaseDecisionTable({super.tableRelation})
    : super(tableName: 'purchase_decision') {
    updateTable = PurchaseDecisionUpdateTable(this);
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
    projectId = _is.ColumnUuid(
      'projectId',
      this,
    );
    selectedPlan = _is.ColumnString(
      'selectedPlan',
      this,
    );
    planJson = _is.ColumnString(
      'planJson',
      this,
    );
    revision = _is.ColumnInt(
      'revision',
      this,
    );
    updatedAt = _is.ColumnDateTime(
      'updatedAt',
      this,
      hasDefault: true,
    );
  }

  late final PurchaseDecisionUpdateTable updateTable;

  late final _is.ColumnUuid userId;

  late final _is.ColumnUuid entityId;

  late final _is.ColumnString title;

  late final _is.ColumnUuid projectId;

  late final _is.ColumnString selectedPlan;

  late final _is.ColumnString planJson;

  late final _is.ColumnInt revision;

  late final _is.ColumnDateTime updatedAt;

  @override
  List<_is.Column> get columns => [
    id,
    userId,
    entityId,
    title,
    projectId,
    selectedPlan,
    planJson,
    revision,
    updatedAt,
  ];
}

class PurchaseDecisionInclude extends _is.IncludeObject {
  PurchaseDecisionInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => PurchaseDecision.t;
}

class PurchaseDecisionIncludeList extends _is.IncludeList {
  PurchaseDecisionIncludeList._({
    _is.WhereExpressionBuilder<PurchaseDecisionTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(PurchaseDecision.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => PurchaseDecision.t;
}

class PurchaseDecisionRepository {
  const PurchaseDecisionRepository._();

  /// Returns a list of [PurchaseDecision]s matching the given query parameters.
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
  Future<List<PurchaseDecision>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<PurchaseDecisionTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<PurchaseDecisionTable>? orderBy,
    _is.OrderByListBuilder<PurchaseDecisionTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<PurchaseDecision>(
      where: where?.call(PurchaseDecision.t),
      orderBy: orderBy?.call(PurchaseDecision.t),
      orderByList: orderByList?.call(PurchaseDecision.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [PurchaseDecision]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `PurchaseDecision.t`.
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
  _ida.Stream<List<PurchaseDecision>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<PurchaseDecisionTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<PurchaseDecisionTable>? orderBy,
    _is.OrderByListBuilder<PurchaseDecisionTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<PurchaseDecision>(
      where: where?.call(PurchaseDecision.t),
      orderBy: orderBy?.call(PurchaseDecision.t),
      orderByList: orderByList?.call(PurchaseDecision.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [PurchaseDecision] matching the given query parameters.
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
  Future<PurchaseDecision?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<PurchaseDecisionTable>? where,
    int? offset,
    _is.OrderByBuilder<PurchaseDecisionTable>? orderBy,
    _is.OrderByListBuilder<PurchaseDecisionTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<PurchaseDecision>(
      where: where?.call(PurchaseDecision.t),
      orderBy: orderBy?.call(PurchaseDecision.t),
      orderByList: orderByList?.call(PurchaseDecision.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [PurchaseDecision] by its [id] or null if no such row exists.
  Future<PurchaseDecision?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<PurchaseDecision>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [PurchaseDecision]s in the list and returns the inserted rows.
  ///
  /// The returned [PurchaseDecision]s will have their `id` fields set.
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
  Future<List<PurchaseDecision>> insert(
    _is.DatabaseSession session,
    List<PurchaseDecision> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<PurchaseDecision>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [PurchaseDecision] and returns the inserted row.
  ///
  /// The returned [PurchaseDecision] will have its `id` field set.
  Future<PurchaseDecision> insertRow(
    _is.DatabaseSession session,
    PurchaseDecision row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<PurchaseDecision>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [PurchaseDecision]s in the list and returns the resulting rows.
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
  /// The returned [PurchaseDecision]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<PurchaseDecision>> upsert(
    _is.DatabaseSession session,
    List<PurchaseDecision> rows, {
    required _is.ColumnSelections<PurchaseDecisionTable> conflictColumns,
    _is.ColumnSelections<PurchaseDecisionTable>? updateColumns,
    _is.WhereExpressionBuilder<PurchaseDecisionTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<PurchaseDecision>(
      rows,
      conflictColumns: conflictColumns(PurchaseDecision.t),
      updateColumns: updateColumns?.call(PurchaseDecision.t),
      updateWhere: updateWhere?.call(PurchaseDecision.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [PurchaseDecision] and returns the resulting row.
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
  /// The returned [PurchaseDecision] will have its `id` field set.
  Future<PurchaseDecision?> upsertRow(
    _is.DatabaseSession session,
    PurchaseDecision row, {
    required _is.ColumnSelections<PurchaseDecisionTable> conflictColumns,
    _is.ColumnSelections<PurchaseDecisionTable>? updateColumns,
    _is.WhereExpressionBuilder<PurchaseDecisionTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<PurchaseDecision>(
      row,
      conflictColumns: conflictColumns(PurchaseDecision.t),
      updateColumns: updateColumns?.call(PurchaseDecision.t),
      updateWhere: updateWhere?.call(PurchaseDecision.t),
      transaction: transaction,
    );
  }

  /// Updates all [PurchaseDecision]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<PurchaseDecision>> update(
    _is.DatabaseSession session,
    List<PurchaseDecision> rows, {
    _is.ColumnSelections<PurchaseDecisionTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<PurchaseDecision>(
      rows,
      columns: columns?.call(PurchaseDecision.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [PurchaseDecision]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<PurchaseDecision> updateRow(
    _is.DatabaseSession session,
    PurchaseDecision row, {
    _is.ColumnSelections<PurchaseDecisionTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<PurchaseDecision>(
      row,
      columns: columns?.call(PurchaseDecision.t),
      transaction: transaction,
    );
  }

  /// Updates a single [PurchaseDecision] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<PurchaseDecision?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<PurchaseDecisionUpdateTable>
    columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<PurchaseDecision>(
      id,
      columnValues: columnValues(PurchaseDecision.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [PurchaseDecision]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<PurchaseDecision>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<PurchaseDecisionUpdateTable>
    columnValues,
    required _is.WhereExpressionBuilder<PurchaseDecisionTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<PurchaseDecisionTable>? orderBy,
    _is.OrderByListBuilder<PurchaseDecisionTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<PurchaseDecision>(
      columnValues: columnValues(PurchaseDecision.t.updateTable),
      where: where(PurchaseDecision.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(PurchaseDecision.t),
      orderByList: orderByList?.call(PurchaseDecision.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [PurchaseDecision]s in the list and returns the deleted rows.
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
  Future<List<PurchaseDecision>> delete(
    _is.DatabaseSession session,
    List<PurchaseDecision> rows, {
    _is.OrderByBuilder<PurchaseDecisionTable>? orderBy,
    _is.OrderByListBuilder<PurchaseDecisionTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<PurchaseDecision>(
      rows,
      orderBy: orderBy?.call(PurchaseDecision.t),
      orderByList: orderByList?.call(PurchaseDecision.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [PurchaseDecision].
  Future<PurchaseDecision> deleteRow(
    _is.DatabaseSession session,
    PurchaseDecision row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<PurchaseDecision>(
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
  Future<List<PurchaseDecision>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<PurchaseDecisionTable> where,
    _is.OrderByBuilder<PurchaseDecisionTable>? orderBy,
    _is.OrderByListBuilder<PurchaseDecisionTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<PurchaseDecision>(
      where: where(PurchaseDecision.t),
      orderBy: orderBy?.call(PurchaseDecision.t),
      orderByList: orderByList?.call(PurchaseDecision.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<PurchaseDecisionTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<PurchaseDecision>(
      where: where?.call(PurchaseDecision.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [PurchaseDecision] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<PurchaseDecisionTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<PurchaseDecision>(
      where: where(PurchaseDecision.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
