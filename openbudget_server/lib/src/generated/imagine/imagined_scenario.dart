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

/// An imagined future the person kept, to come back to and compare.
abstract class ImaginedScenario
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  ImaginedScenario._({
    this.id,
    required this.entityId,
    required this.title,
    this.ideaId,
    required this.requestJson,
    required this.takeHomeMonthlyMinor,
    required this.leftOverMonthlyMinor,
    required this.currencyCode,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory ImaginedScenario({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required String title,
    String? ideaId,
    required String requestJson,
    required int takeHomeMonthlyMinor,
    required int leftOverMonthlyMinor,
    required String currencyCode,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _ImaginedScenarioImpl;

  factory ImaginedScenario.fromJson(Map<String, dynamic> jsonSerialization) {
    return ImaginedScenario(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      title: jsonSerialization['title'] as String,
      ideaId: jsonSerialization['ideaId'] as String?,
      requestJson: jsonSerialization['requestJson'] as String,
      takeHomeMonthlyMinor: jsonSerialization['takeHomeMonthlyMinor'] as int,
      leftOverMonthlyMinor: jsonSerialization['leftOverMonthlyMinor'] as int,
      currencyCode: jsonSerialization['currencyCode'] as String,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  static final t = ImaginedScenarioTable();

  static const db = ImaginedScenarioRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  /// The person's own name for it, at most 80 characters.
  String title;

  String? ideaId;

  /// The ImagineRequest that makes it, as JSON.
  String requestJson;

  /// Money in after tax a month, when it was kept.
  int takeHomeMonthlyMinor;

  /// Left over a month, when it was kept.
  int leftOverMonthlyMinor;

  String currencyCode;

  DateTime createdAt;

  DateTime updatedAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [ImaginedScenario]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  ImaginedScenario copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    String? title,
    String? ideaId,
    String? requestJson,
    int? takeHomeMonthlyMinor,
    int? leftOverMonthlyMinor,
    String? currencyCode,
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ImaginedScenario',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'title': title,
      if (ideaId != null) 'ideaId': ideaId,
      'requestJson': requestJson,
      'takeHomeMonthlyMinor': takeHomeMonthlyMinor,
      'leftOverMonthlyMinor': leftOverMonthlyMinor,
      'currencyCode': currencyCode,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ImaginedScenario',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'title': title,
      if (ideaId != null) 'ideaId': ideaId,
      'requestJson': requestJson,
      'takeHomeMonthlyMinor': takeHomeMonthlyMinor,
      'leftOverMonthlyMinor': leftOverMonthlyMinor,
      'currencyCode': currencyCode,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  static ImaginedScenarioInclude include() {
    return ImaginedScenarioInclude._();
  }

  static ImaginedScenarioIncludeList includeList({
    _is.WhereExpressionBuilder<ImaginedScenarioTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ImaginedScenarioTable>? orderBy,
    _is.OrderByListBuilder<ImaginedScenarioTable>? orderByList,
    ImaginedScenarioInclude? include,
  }) {
    return ImaginedScenarioIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(ImaginedScenario.t),
      orderByList: orderByList?.call(ImaginedScenario.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ImaginedScenarioImpl extends ImaginedScenario {
  _ImaginedScenarioImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required String title,
    String? ideaId,
    required String requestJson,
    required int takeHomeMonthlyMinor,
    required int leftOverMonthlyMinor,
    required String currencyCode,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         title: title,
         ideaId: ideaId,
         requestJson: requestJson,
         takeHomeMonthlyMinor: takeHomeMonthlyMinor,
         leftOverMonthlyMinor: leftOverMonthlyMinor,
         currencyCode: currencyCode,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [ImaginedScenario]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  ImaginedScenario copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    String? title,
    Object? ideaId = _Undefined,
    String? requestJson,
    int? takeHomeMonthlyMinor,
    int? leftOverMonthlyMinor,
    String? currencyCode,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return ImaginedScenario(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      title: title ?? this.title,
      ideaId: ideaId is String? ? ideaId : this.ideaId,
      requestJson: requestJson ?? this.requestJson,
      takeHomeMonthlyMinor: takeHomeMonthlyMinor ?? this.takeHomeMonthlyMinor,
      leftOverMonthlyMinor: leftOverMonthlyMinor ?? this.leftOverMonthlyMinor,
      currencyCode: currencyCode ?? this.currencyCode,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}

class ImaginedScenarioUpdateTable
    extends _is.UpdateTable<ImaginedScenarioTable> {
  ImaginedScenarioUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<String, String> title(String value) => _is.ColumnValue(
    table.title,
    value,
  );

  _is.ColumnValue<String, String> ideaId(String? value) => _is.ColumnValue(
    table.ideaId,
    value,
  );

  _is.ColumnValue<String, String> requestJson(String value) => _is.ColumnValue(
    table.requestJson,
    value,
  );

  _is.ColumnValue<int, int> takeHomeMonthlyMinor(int value) => _is.ColumnValue(
    table.takeHomeMonthlyMinor,
    value,
  );

  _is.ColumnValue<int, int> leftOverMonthlyMinor(int value) => _is.ColumnValue(
    table.leftOverMonthlyMinor,
    value,
  );

  _is.ColumnValue<String, String> currencyCode(String value) => _is.ColumnValue(
    table.currencyCode,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> updatedAt(DateTime value) =>
      _is.ColumnValue(
        table.updatedAt,
        value,
      );
}

class ImaginedScenarioTable extends _is.Table<_is.UuidValue?> {
  ImaginedScenarioTable({super.tableRelation})
    : super(tableName: 'imagined_scenario') {
    updateTable = ImaginedScenarioUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    title = _is.ColumnString(
      'title',
      this,
    );
    ideaId = _is.ColumnString(
      'ideaId',
      this,
    );
    requestJson = _is.ColumnString(
      'requestJson',
      this,
    );
    takeHomeMonthlyMinor = _is.ColumnInt(
      'takeHomeMonthlyMinor',
      this,
    );
    leftOverMonthlyMinor = _is.ColumnInt(
      'leftOverMonthlyMinor',
      this,
    );
    currencyCode = _is.ColumnString(
      'currencyCode',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
    updatedAt = _is.ColumnDateTime(
      'updatedAt',
      this,
      hasDefault: true,
    );
  }

  late final ImaginedScenarioUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  /// The person's own name for it, at most 80 characters.
  late final _is.ColumnString title;

  late final _is.ColumnString ideaId;

  /// The ImagineRequest that makes it, as JSON.
  late final _is.ColumnString requestJson;

  /// Money in after tax a month, when it was kept.
  late final _is.ColumnInt takeHomeMonthlyMinor;

  /// Left over a month, when it was kept.
  late final _is.ColumnInt leftOverMonthlyMinor;

  late final _is.ColumnString currencyCode;

  late final _is.ColumnDateTime createdAt;

  late final _is.ColumnDateTime updatedAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    title,
    ideaId,
    requestJson,
    takeHomeMonthlyMinor,
    leftOverMonthlyMinor,
    currencyCode,
    createdAt,
    updatedAt,
  ];
}

class ImaginedScenarioInclude extends _is.IncludeObject {
  ImaginedScenarioInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => ImaginedScenario.t;
}

class ImaginedScenarioIncludeList extends _is.IncludeList {
  ImaginedScenarioIncludeList._({
    _is.WhereExpressionBuilder<ImaginedScenarioTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(ImaginedScenario.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => ImaginedScenario.t;
}

class ImaginedScenarioRepository {
  const ImaginedScenarioRepository._();

  /// Returns a list of [ImaginedScenario]s matching the given query parameters.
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
  Future<List<ImaginedScenario>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ImaginedScenarioTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ImaginedScenarioTable>? orderBy,
    _is.OrderByListBuilder<ImaginedScenarioTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<ImaginedScenario>(
      where: where?.call(ImaginedScenario.t),
      orderBy: orderBy?.call(ImaginedScenario.t),
      orderByList: orderByList?.call(ImaginedScenario.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [ImaginedScenario]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `ImaginedScenario.t`.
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
  _ida.Stream<List<ImaginedScenario>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ImaginedScenarioTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ImaginedScenarioTable>? orderBy,
    _is.OrderByListBuilder<ImaginedScenarioTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<ImaginedScenario>(
      where: where?.call(ImaginedScenario.t),
      orderBy: orderBy?.call(ImaginedScenario.t),
      orderByList: orderByList?.call(ImaginedScenario.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [ImaginedScenario] matching the given query parameters.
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
  Future<ImaginedScenario?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ImaginedScenarioTable>? where,
    int? offset,
    _is.OrderByBuilder<ImaginedScenarioTable>? orderBy,
    _is.OrderByListBuilder<ImaginedScenarioTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<ImaginedScenario>(
      where: where?.call(ImaginedScenario.t),
      orderBy: orderBy?.call(ImaginedScenario.t),
      orderByList: orderByList?.call(ImaginedScenario.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [ImaginedScenario] by its [id] or null if no such row exists.
  Future<ImaginedScenario?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<ImaginedScenario>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [ImaginedScenario]s in the list and returns the inserted rows.
  ///
  /// The returned [ImaginedScenario]s will have their `id` fields set.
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
  Future<List<ImaginedScenario>> insert(
    _is.DatabaseSession session,
    List<ImaginedScenario> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<ImaginedScenario>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [ImaginedScenario] and returns the inserted row.
  ///
  /// The returned [ImaginedScenario] will have its `id` field set.
  Future<ImaginedScenario> insertRow(
    _is.DatabaseSession session,
    ImaginedScenario row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<ImaginedScenario>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [ImaginedScenario]s in the list and returns the resulting rows.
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
  /// The returned [ImaginedScenario]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<ImaginedScenario>> upsert(
    _is.DatabaseSession session,
    List<ImaginedScenario> rows, {
    required _is.ColumnSelections<ImaginedScenarioTable> conflictColumns,
    _is.ColumnSelections<ImaginedScenarioTable>? updateColumns,
    _is.WhereExpressionBuilder<ImaginedScenarioTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<ImaginedScenario>(
      rows,
      conflictColumns: conflictColumns(ImaginedScenario.t),
      updateColumns: updateColumns?.call(ImaginedScenario.t),
      updateWhere: updateWhere?.call(ImaginedScenario.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [ImaginedScenario] and returns the resulting row.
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
  /// The returned [ImaginedScenario] will have its `id` field set.
  Future<ImaginedScenario?> upsertRow(
    _is.DatabaseSession session,
    ImaginedScenario row, {
    required _is.ColumnSelections<ImaginedScenarioTable> conflictColumns,
    _is.ColumnSelections<ImaginedScenarioTable>? updateColumns,
    _is.WhereExpressionBuilder<ImaginedScenarioTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<ImaginedScenario>(
      row,
      conflictColumns: conflictColumns(ImaginedScenario.t),
      updateColumns: updateColumns?.call(ImaginedScenario.t),
      updateWhere: updateWhere?.call(ImaginedScenario.t),
      transaction: transaction,
    );
  }

  /// Updates all [ImaginedScenario]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<ImaginedScenario>> update(
    _is.DatabaseSession session,
    List<ImaginedScenario> rows, {
    _is.ColumnSelections<ImaginedScenarioTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<ImaginedScenario>(
      rows,
      columns: columns?.call(ImaginedScenario.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [ImaginedScenario]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<ImaginedScenario> updateRow(
    _is.DatabaseSession session,
    ImaginedScenario row, {
    _is.ColumnSelections<ImaginedScenarioTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<ImaginedScenario>(
      row,
      columns: columns?.call(ImaginedScenario.t),
      transaction: transaction,
    );
  }

  /// Updates a single [ImaginedScenario] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<ImaginedScenario?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<ImaginedScenarioUpdateTable>
    columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<ImaginedScenario>(
      id,
      columnValues: columnValues(ImaginedScenario.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [ImaginedScenario]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<ImaginedScenario>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<ImaginedScenarioUpdateTable>
    columnValues,
    required _is.WhereExpressionBuilder<ImaginedScenarioTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ImaginedScenarioTable>? orderBy,
    _is.OrderByListBuilder<ImaginedScenarioTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<ImaginedScenario>(
      columnValues: columnValues(ImaginedScenario.t.updateTable),
      where: where(ImaginedScenario.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(ImaginedScenario.t),
      orderByList: orderByList?.call(ImaginedScenario.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [ImaginedScenario]s in the list and returns the deleted rows.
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
  Future<List<ImaginedScenario>> delete(
    _is.DatabaseSession session,
    List<ImaginedScenario> rows, {
    _is.OrderByBuilder<ImaginedScenarioTable>? orderBy,
    _is.OrderByListBuilder<ImaginedScenarioTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<ImaginedScenario>(
      rows,
      orderBy: orderBy?.call(ImaginedScenario.t),
      orderByList: orderByList?.call(ImaginedScenario.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [ImaginedScenario].
  Future<ImaginedScenario> deleteRow(
    _is.DatabaseSession session,
    ImaginedScenario row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<ImaginedScenario>(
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
  Future<List<ImaginedScenario>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<ImaginedScenarioTable> where,
    _is.OrderByBuilder<ImaginedScenarioTable>? orderBy,
    _is.OrderByListBuilder<ImaginedScenarioTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<ImaginedScenario>(
      where: where(ImaginedScenario.t),
      orderBy: orderBy?.call(ImaginedScenario.t),
      orderByList: orderByList?.call(ImaginedScenario.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ImaginedScenarioTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<ImaginedScenario>(
      where: where?.call(ImaginedScenario.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [ImaginedScenario] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<ImaginedScenarioTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<ImaginedScenario>(
      where: where(ImaginedScenario.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
