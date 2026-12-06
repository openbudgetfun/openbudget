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

import '../purchase/life_preference_topic.dart' as _iblpn7e7;

/// Something the person told OpenBudget matters to them, so plans and the
/// Money guide can weigh decisions by it.
abstract class LifePreference
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  LifePreference._({
    this.id,
    required this.entityId,
    required this.topic,
    required this.statement,
    required this.importance,
    this.questionKey,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory LifePreference({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required _iblpn7e7.LifePreferenceTopic topic,
    required String statement,
    required int importance,
    String? questionKey,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _LifePreferenceImpl;

  factory LifePreference.fromJson(Map<String, dynamic> jsonSerialization) {
    return LifePreference(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      topic: _iblpn7e7.LifePreferenceTopic.fromJson(
        (jsonSerialization['topic'] as String),
      ),
      statement: jsonSerialization['statement'] as String,
      importance: jsonSerialization['importance'] as int,
      questionKey: jsonSerialization['questionKey'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  static final t = LifePreferenceTable();

  static const db = LifePreferenceRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  _iblpn7e7.LifePreferenceTopic topic;

  /// The person's own words, at most 280 characters.
  String statement;

  /// 0 (not at all) to 5 (a lot).
  int importance;

  /// Set when the preference answers one of OpenBudget's questions, such
  /// as income.tutoring or spending.<envelope id>, so a new answer replaces
  /// the old one. An importance of 3 or more reads as yes.
  String? questionKey;

  DateTime createdAt;

  DateTime updatedAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [LifePreference]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  LifePreference copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _iblpn7e7.LifePreferenceTopic? topic,
    String? statement,
    int? importance,
    String? questionKey,
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'LifePreference',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'topic': topic.toJson(),
      'statement': statement,
      'importance': importance,
      if (questionKey != null) 'questionKey': questionKey,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'LifePreference',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'topic': topic.toJson(),
      'statement': statement,
      'importance': importance,
      if (questionKey != null) 'questionKey': questionKey,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  static LifePreferenceInclude include() {
    return LifePreferenceInclude._();
  }

  static LifePreferenceIncludeList includeList({
    _is.WhereExpressionBuilder<LifePreferenceTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<LifePreferenceTable>? orderBy,
    _is.OrderByListBuilder<LifePreferenceTable>? orderByList,
    LifePreferenceInclude? include,
  }) {
    return LifePreferenceIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(LifePreference.t),
      orderByList: orderByList?.call(LifePreference.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _LifePreferenceImpl extends LifePreference {
  _LifePreferenceImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required _iblpn7e7.LifePreferenceTopic topic,
    required String statement,
    required int importance,
    String? questionKey,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         topic: topic,
         statement: statement,
         importance: importance,
         questionKey: questionKey,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [LifePreference]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  LifePreference copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _iblpn7e7.LifePreferenceTopic? topic,
    String? statement,
    int? importance,
    Object? questionKey = _Undefined,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return LifePreference(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      topic: topic ?? this.topic,
      statement: statement ?? this.statement,
      importance: importance ?? this.importance,
      questionKey: questionKey is String? ? questionKey : this.questionKey,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}

class LifePreferenceUpdateTable extends _is.UpdateTable<LifePreferenceTable> {
  LifePreferenceUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<_iblpn7e7.LifePreferenceTopic, _iblpn7e7.LifePreferenceTopic>
  topic(_iblpn7e7.LifePreferenceTopic value) => _is.ColumnValue(
    table.topic,
    value,
  );

  _is.ColumnValue<String, String> statement(String value) => _is.ColumnValue(
    table.statement,
    value,
  );

  _is.ColumnValue<int, int> importance(int value) => _is.ColumnValue(
    table.importance,
    value,
  );

  _is.ColumnValue<String, String> questionKey(String? value) => _is.ColumnValue(
    table.questionKey,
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

class LifePreferenceTable extends _is.Table<_is.UuidValue?> {
  LifePreferenceTable({super.tableRelation})
    : super(tableName: 'life_preference') {
    updateTable = LifePreferenceUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    topic = _is.ColumnEnum(
      'topic',
      this,
      _is.EnumSerialization.byName,
    );
    statement = _is.ColumnString(
      'statement',
      this,
    );
    importance = _is.ColumnInt(
      'importance',
      this,
    );
    questionKey = _is.ColumnString(
      'questionKey',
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

  late final LifePreferenceUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  late final _is.ColumnEnum<_iblpn7e7.LifePreferenceTopic> topic;

  /// The person's own words, at most 280 characters.
  late final _is.ColumnString statement;

  /// 0 (not at all) to 5 (a lot).
  late final _is.ColumnInt importance;

  /// Set when the preference answers one of OpenBudget's questions, such
  /// as income.tutoring or spending.<envelope id>, so a new answer replaces
  /// the old one. An importance of 3 or more reads as yes.
  late final _is.ColumnString questionKey;

  late final _is.ColumnDateTime createdAt;

  late final _is.ColumnDateTime updatedAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    topic,
    statement,
    importance,
    questionKey,
    createdAt,
    updatedAt,
  ];
}

class LifePreferenceInclude extends _is.IncludeObject {
  LifePreferenceInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => LifePreference.t;
}

class LifePreferenceIncludeList extends _is.IncludeList {
  LifePreferenceIncludeList._({
    _is.WhereExpressionBuilder<LifePreferenceTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(LifePreference.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => LifePreference.t;
}

class LifePreferenceRepository {
  const LifePreferenceRepository._();

  /// Returns a list of [LifePreference]s matching the given query parameters.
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
  Future<List<LifePreference>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<LifePreferenceTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<LifePreferenceTable>? orderBy,
    _is.OrderByListBuilder<LifePreferenceTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<LifePreference>(
      where: where?.call(LifePreference.t),
      orderBy: orderBy?.call(LifePreference.t),
      orderByList: orderByList?.call(LifePreference.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [LifePreference]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `LifePreference.t`.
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
  _ida.Stream<List<LifePreference>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<LifePreferenceTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<LifePreferenceTable>? orderBy,
    _is.OrderByListBuilder<LifePreferenceTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<LifePreference>(
      where: where?.call(LifePreference.t),
      orderBy: orderBy?.call(LifePreference.t),
      orderByList: orderByList?.call(LifePreference.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [LifePreference] matching the given query parameters.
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
  Future<LifePreference?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<LifePreferenceTable>? where,
    int? offset,
    _is.OrderByBuilder<LifePreferenceTable>? orderBy,
    _is.OrderByListBuilder<LifePreferenceTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<LifePreference>(
      where: where?.call(LifePreference.t),
      orderBy: orderBy?.call(LifePreference.t),
      orderByList: orderByList?.call(LifePreference.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [LifePreference] by its [id] or null if no such row exists.
  Future<LifePreference?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<LifePreference>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [LifePreference]s in the list and returns the inserted rows.
  ///
  /// The returned [LifePreference]s will have their `id` fields set.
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
  Future<List<LifePreference>> insert(
    _is.DatabaseSession session,
    List<LifePreference> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<LifePreference>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [LifePreference] and returns the inserted row.
  ///
  /// The returned [LifePreference] will have its `id` field set.
  Future<LifePreference> insertRow(
    _is.DatabaseSession session,
    LifePreference row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<LifePreference>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [LifePreference]s in the list and returns the resulting rows.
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
  /// The returned [LifePreference]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<LifePreference>> upsert(
    _is.DatabaseSession session,
    List<LifePreference> rows, {
    required _is.ColumnSelections<LifePreferenceTable> conflictColumns,
    _is.ColumnSelections<LifePreferenceTable>? updateColumns,
    _is.WhereExpressionBuilder<LifePreferenceTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<LifePreference>(
      rows,
      conflictColumns: conflictColumns(LifePreference.t),
      updateColumns: updateColumns?.call(LifePreference.t),
      updateWhere: updateWhere?.call(LifePreference.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [LifePreference] and returns the resulting row.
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
  /// The returned [LifePreference] will have its `id` field set.
  Future<LifePreference?> upsertRow(
    _is.DatabaseSession session,
    LifePreference row, {
    required _is.ColumnSelections<LifePreferenceTable> conflictColumns,
    _is.ColumnSelections<LifePreferenceTable>? updateColumns,
    _is.WhereExpressionBuilder<LifePreferenceTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<LifePreference>(
      row,
      conflictColumns: conflictColumns(LifePreference.t),
      updateColumns: updateColumns?.call(LifePreference.t),
      updateWhere: updateWhere?.call(LifePreference.t),
      transaction: transaction,
    );
  }

  /// Updates all [LifePreference]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<LifePreference>> update(
    _is.DatabaseSession session,
    List<LifePreference> rows, {
    _is.ColumnSelections<LifePreferenceTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<LifePreference>(
      rows,
      columns: columns?.call(LifePreference.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [LifePreference]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<LifePreference> updateRow(
    _is.DatabaseSession session,
    LifePreference row, {
    _is.ColumnSelections<LifePreferenceTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<LifePreference>(
      row,
      columns: columns?.call(LifePreference.t),
      transaction: transaction,
    );
  }

  /// Updates a single [LifePreference] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<LifePreference?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<LifePreferenceUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<LifePreference>(
      id,
      columnValues: columnValues(LifePreference.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [LifePreference]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<LifePreference>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<LifePreferenceUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<LifePreferenceTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<LifePreferenceTable>? orderBy,
    _is.OrderByListBuilder<LifePreferenceTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<LifePreference>(
      columnValues: columnValues(LifePreference.t.updateTable),
      where: where(LifePreference.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(LifePreference.t),
      orderByList: orderByList?.call(LifePreference.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [LifePreference]s in the list and returns the deleted rows.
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
  Future<List<LifePreference>> delete(
    _is.DatabaseSession session,
    List<LifePreference> rows, {
    _is.OrderByBuilder<LifePreferenceTable>? orderBy,
    _is.OrderByListBuilder<LifePreferenceTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<LifePreference>(
      rows,
      orderBy: orderBy?.call(LifePreference.t),
      orderByList: orderByList?.call(LifePreference.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [LifePreference].
  Future<LifePreference> deleteRow(
    _is.DatabaseSession session,
    LifePreference row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<LifePreference>(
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
  Future<List<LifePreference>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<LifePreferenceTable> where,
    _is.OrderByBuilder<LifePreferenceTable>? orderBy,
    _is.OrderByListBuilder<LifePreferenceTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<LifePreference>(
      where: where(LifePreference.t),
      orderBy: orderBy?.call(LifePreference.t),
      orderByList: orderByList?.call(LifePreference.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<LifePreferenceTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<LifePreference>(
      where: where?.call(LifePreference.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [LifePreference] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<LifePreferenceTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<LifePreference>(
      where: where(LifePreference.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
