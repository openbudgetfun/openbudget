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

import '../goals/life_goal_kind.dart' as _igpbji5o;

/// Something the person is saving towards, backed by an envelope whose
/// target-by-date goal holds the money. The envelope's available balance
/// is how much is saved; deleting the goal keeps the envelope and its money.
abstract class LifeGoal
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  LifeGoal._({
    this.id,
    required this.entityId,
    this.envelopeId,
    required this.kind,
    required this.title,
    required this.targetMinor,
    required this.currencyCode,
    required this.targetDate,
    required this.answersJson,
    int? growthBps,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : growthBps = growthBps ?? 0,
       createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory LifeGoal({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    _is.UuidValue? envelopeId,
    required _igpbji5o.LifeGoalKind kind,
    required String title,
    required int targetMinor,
    required String currencyCode,
    required DateTime targetDate,
    required String answersJson,
    int? growthBps,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _LifeGoalImpl;

  factory LifeGoal.fromJson(Map<String, dynamic> jsonSerialization) {
    return LifeGoal(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      envelopeId: jsonSerialization['envelopeId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(
              jsonSerialization['envelopeId'],
            ),
      kind: _igpbji5o.LifeGoalKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      title: jsonSerialization['title'] as String,
      targetMinor: jsonSerialization['targetMinor'] as int,
      currencyCode: jsonSerialization['currencyCode'] as String,
      targetDate: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['targetDate'],
      ),
      answersJson: jsonSerialization['answersJson'] as String,
      growthBps: jsonSerialization['growthBps'] as int?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  static final t = LifeGoalTable();

  static const db = LifeGoalRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  /// The envelope the money is kept in. Null once that envelope is deleted.
  _is.UuidValue? envelopeId;

  _igpbji5o.LifeGoalKind kind;

  /// The person's own name for it, at most 80 characters.
  String title;

  /// Base-currency minor units.
  int targetMinor;

  /// ISO 4217 base currency of the entity when the goal was set.
  String currencyCode;

  /// UTC calendar date the goal is for.
  DateTime targetDate;

  /// The template answers that made the target, as a JSON object of
  /// integers keyed by input id.
  String answersJson;

  /// Yearly growth assumed on the savings, in basis points. 0 for cash.
  int growthBps;

  DateTime createdAt;

  DateTime updatedAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [LifeGoal]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  LifeGoal copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? envelopeId = const _is.$UndefinedUuidValue(),
    _igpbji5o.LifeGoalKind? kind,
    String? title,
    int? targetMinor,
    String? currencyCode,
    DateTime? targetDate,
    String? answersJson,
    int? growthBps,
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'LifeGoal',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      if (envelopeId != null) 'envelopeId': envelopeId?.toJson(),
      'kind': kind.toJson(),
      'title': title,
      'targetMinor': targetMinor,
      'currencyCode': currencyCode,
      'targetDate': targetDate.toJson(),
      'answersJson': answersJson,
      'growthBps': growthBps,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'LifeGoal',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      if (envelopeId != null) 'envelopeId': envelopeId?.toJson(),
      'kind': kind.toJson(),
      'title': title,
      'targetMinor': targetMinor,
      'currencyCode': currencyCode,
      'targetDate': targetDate.toJson(),
      'answersJson': answersJson,
      'growthBps': growthBps,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  static LifeGoalInclude include() {
    return LifeGoalInclude._();
  }

  static LifeGoalIncludeList includeList({
    _is.WhereExpressionBuilder<LifeGoalTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<LifeGoalTable>? orderBy,
    _is.OrderByListBuilder<LifeGoalTable>? orderByList,
    LifeGoalInclude? include,
  }) {
    return LifeGoalIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(LifeGoal.t),
      orderByList: orderByList?.call(LifeGoal.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _LifeGoalImpl extends LifeGoal {
  _LifeGoalImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    _is.UuidValue? envelopeId,
    required _igpbji5o.LifeGoalKind kind,
    required String title,
    required int targetMinor,
    required String currencyCode,
    required DateTime targetDate,
    required String answersJson,
    int? growthBps,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         envelopeId: envelopeId,
         kind: kind,
         title: title,
         targetMinor: targetMinor,
         currencyCode: currencyCode,
         targetDate: targetDate,
         answersJson: answersJson,
         growthBps: growthBps,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [LifeGoal]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  LifeGoal copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? envelopeId = const _is.$UndefinedUuidValue(),
    _igpbji5o.LifeGoalKind? kind,
    String? title,
    int? targetMinor,
    String? currencyCode,
    DateTime? targetDate,
    String? answersJson,
    int? growthBps,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return LifeGoal(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      envelopeId: envelopeId is _is.UndefinedSentinel
          ? this.envelopeId
          : envelopeId,
      kind: kind ?? this.kind,
      title: title ?? this.title,
      targetMinor: targetMinor ?? this.targetMinor,
      currencyCode: currencyCode ?? this.currencyCode,
      targetDate: targetDate ?? this.targetDate,
      answersJson: answersJson ?? this.answersJson,
      growthBps: growthBps ?? this.growthBps,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}

class LifeGoalUpdateTable extends _is.UpdateTable<LifeGoalTable> {
  LifeGoalUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> envelopeId(
    _is.UuidValue? value,
  ) => _is.ColumnValue(
    table.envelopeId,
    value,
  );

  _is.ColumnValue<_igpbji5o.LifeGoalKind, _igpbji5o.LifeGoalKind> kind(
    _igpbji5o.LifeGoalKind value,
  ) => _is.ColumnValue(
    table.kind,
    value,
  );

  _is.ColumnValue<String, String> title(String value) => _is.ColumnValue(
    table.title,
    value,
  );

  _is.ColumnValue<int, int> targetMinor(int value) => _is.ColumnValue(
    table.targetMinor,
    value,
  );

  _is.ColumnValue<String, String> currencyCode(String value) => _is.ColumnValue(
    table.currencyCode,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> targetDate(DateTime value) =>
      _is.ColumnValue(
        table.targetDate,
        value,
      );

  _is.ColumnValue<String, String> answersJson(String value) => _is.ColumnValue(
    table.answersJson,
    value,
  );

  _is.ColumnValue<int, int> growthBps(int value) => _is.ColumnValue(
    table.growthBps,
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

class LifeGoalTable extends _is.Table<_is.UuidValue?> {
  LifeGoalTable({super.tableRelation}) : super(tableName: 'life_goal') {
    updateTable = LifeGoalUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    envelopeId = _is.ColumnUuid(
      'envelopeId',
      this,
    );
    kind = _is.ColumnEnum(
      'kind',
      this,
      _is.EnumSerialization.byName,
    );
    title = _is.ColumnString(
      'title',
      this,
    );
    targetMinor = _is.ColumnInt(
      'targetMinor',
      this,
    );
    currencyCode = _is.ColumnString(
      'currencyCode',
      this,
    );
    targetDate = _is.ColumnDateTime(
      'targetDate',
      this,
    );
    answersJson = _is.ColumnString(
      'answersJson',
      this,
    );
    growthBps = _is.ColumnInt(
      'growthBps',
      this,
      hasDefault: true,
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

  late final LifeGoalUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  /// The envelope the money is kept in. Null once that envelope is deleted.
  late final _is.ColumnUuid envelopeId;

  late final _is.ColumnEnum<_igpbji5o.LifeGoalKind> kind;

  /// The person's own name for it, at most 80 characters.
  late final _is.ColumnString title;

  /// Base-currency minor units.
  late final _is.ColumnInt targetMinor;

  /// ISO 4217 base currency of the entity when the goal was set.
  late final _is.ColumnString currencyCode;

  /// UTC calendar date the goal is for.
  late final _is.ColumnDateTime targetDate;

  /// The template answers that made the target, as a JSON object of
  /// integers keyed by input id.
  late final _is.ColumnString answersJson;

  /// Yearly growth assumed on the savings, in basis points. 0 for cash.
  late final _is.ColumnInt growthBps;

  late final _is.ColumnDateTime createdAt;

  late final _is.ColumnDateTime updatedAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    envelopeId,
    kind,
    title,
    targetMinor,
    currencyCode,
    targetDate,
    answersJson,
    growthBps,
    createdAt,
    updatedAt,
  ];
}

class LifeGoalInclude extends _is.IncludeObject {
  LifeGoalInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => LifeGoal.t;
}

class LifeGoalIncludeList extends _is.IncludeList {
  LifeGoalIncludeList._({
    _is.WhereExpressionBuilder<LifeGoalTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(LifeGoal.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => LifeGoal.t;
}

class LifeGoalRepository {
  const LifeGoalRepository._();

  /// Returns a list of [LifeGoal]s matching the given query parameters.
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
  Future<List<LifeGoal>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<LifeGoalTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<LifeGoalTable>? orderBy,
    _is.OrderByListBuilder<LifeGoalTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<LifeGoal>(
      where: where?.call(LifeGoal.t),
      orderBy: orderBy?.call(LifeGoal.t),
      orderByList: orderByList?.call(LifeGoal.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [LifeGoal]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `LifeGoal.t`.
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
  _ida.Stream<List<LifeGoal>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<LifeGoalTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<LifeGoalTable>? orderBy,
    _is.OrderByListBuilder<LifeGoalTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<LifeGoal>(
      where: where?.call(LifeGoal.t),
      orderBy: orderBy?.call(LifeGoal.t),
      orderByList: orderByList?.call(LifeGoal.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [LifeGoal] matching the given query parameters.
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
  Future<LifeGoal?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<LifeGoalTable>? where,
    int? offset,
    _is.OrderByBuilder<LifeGoalTable>? orderBy,
    _is.OrderByListBuilder<LifeGoalTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<LifeGoal>(
      where: where?.call(LifeGoal.t),
      orderBy: orderBy?.call(LifeGoal.t),
      orderByList: orderByList?.call(LifeGoal.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [LifeGoal] by its [id] or null if no such row exists.
  Future<LifeGoal?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<LifeGoal>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [LifeGoal]s in the list and returns the inserted rows.
  ///
  /// The returned [LifeGoal]s will have their `id` fields set.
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
  Future<List<LifeGoal>> insert(
    _is.DatabaseSession session,
    List<LifeGoal> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<LifeGoal>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [LifeGoal] and returns the inserted row.
  ///
  /// The returned [LifeGoal] will have its `id` field set.
  Future<LifeGoal> insertRow(
    _is.DatabaseSession session,
    LifeGoal row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<LifeGoal>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [LifeGoal]s in the list and returns the resulting rows.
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
  /// The returned [LifeGoal]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<LifeGoal>> upsert(
    _is.DatabaseSession session,
    List<LifeGoal> rows, {
    required _is.ColumnSelections<LifeGoalTable> conflictColumns,
    _is.ColumnSelections<LifeGoalTable>? updateColumns,
    _is.WhereExpressionBuilder<LifeGoalTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<LifeGoal>(
      rows,
      conflictColumns: conflictColumns(LifeGoal.t),
      updateColumns: updateColumns?.call(LifeGoal.t),
      updateWhere: updateWhere?.call(LifeGoal.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [LifeGoal] and returns the resulting row.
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
  /// The returned [LifeGoal] will have its `id` field set.
  Future<LifeGoal?> upsertRow(
    _is.DatabaseSession session,
    LifeGoal row, {
    required _is.ColumnSelections<LifeGoalTable> conflictColumns,
    _is.ColumnSelections<LifeGoalTable>? updateColumns,
    _is.WhereExpressionBuilder<LifeGoalTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<LifeGoal>(
      row,
      conflictColumns: conflictColumns(LifeGoal.t),
      updateColumns: updateColumns?.call(LifeGoal.t),
      updateWhere: updateWhere?.call(LifeGoal.t),
      transaction: transaction,
    );
  }

  /// Updates all [LifeGoal]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<LifeGoal>> update(
    _is.DatabaseSession session,
    List<LifeGoal> rows, {
    _is.ColumnSelections<LifeGoalTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<LifeGoal>(
      rows,
      columns: columns?.call(LifeGoal.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [LifeGoal]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<LifeGoal> updateRow(
    _is.DatabaseSession session,
    LifeGoal row, {
    _is.ColumnSelections<LifeGoalTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<LifeGoal>(
      row,
      columns: columns?.call(LifeGoal.t),
      transaction: transaction,
    );
  }

  /// Updates a single [LifeGoal] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<LifeGoal?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<LifeGoalUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<LifeGoal>(
      id,
      columnValues: columnValues(LifeGoal.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [LifeGoal]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<LifeGoal>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<LifeGoalUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<LifeGoalTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<LifeGoalTable>? orderBy,
    _is.OrderByListBuilder<LifeGoalTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<LifeGoal>(
      columnValues: columnValues(LifeGoal.t.updateTable),
      where: where(LifeGoal.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(LifeGoal.t),
      orderByList: orderByList?.call(LifeGoal.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [LifeGoal]s in the list and returns the deleted rows.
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
  Future<List<LifeGoal>> delete(
    _is.DatabaseSession session,
    List<LifeGoal> rows, {
    _is.OrderByBuilder<LifeGoalTable>? orderBy,
    _is.OrderByListBuilder<LifeGoalTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<LifeGoal>(
      rows,
      orderBy: orderBy?.call(LifeGoal.t),
      orderByList: orderByList?.call(LifeGoal.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [LifeGoal].
  Future<LifeGoal> deleteRow(
    _is.DatabaseSession session,
    LifeGoal row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<LifeGoal>(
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
  Future<List<LifeGoal>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<LifeGoalTable> where,
    _is.OrderByBuilder<LifeGoalTable>? orderBy,
    _is.OrderByListBuilder<LifeGoalTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<LifeGoal>(
      where: where(LifeGoal.t),
      orderBy: orderBy?.call(LifeGoal.t),
      orderByList: orderByList?.call(LifeGoal.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<LifeGoalTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<LifeGoal>(
      where: where?.call(LifeGoal.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [LifeGoal] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<LifeGoalTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<LifeGoal>(
      where: where(LifeGoal.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
