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

import '../agent/agent_usage_purpose.dart' as _imnyr0po;
import '../agent/agent_usage_reservation_state.dart' as _i7javrpr;

/// A prepaid hold and replay record for one managed model attempt.
abstract class AgentUsageReservation
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  AgentUsageReservation._({
    this.id,
    required this.attemptId,
    required this.userId,
    required this.purpose,
    required this.periodStart,
    required this.periodEnd,
    required this.reservedMicroUsd,
    required this.state,
    required this.reservedAt,
    required this.expiresAt,
    required this.updatedAt,
    this.usageRecordId,
  });

  factory AgentUsageReservation({
    _is.UuidValue? id,
    required _is.UuidValue attemptId,
    required _is.UuidValue userId,
    required _imnyr0po.AgentUsagePurpose purpose,
    required DateTime periodStart,
    required DateTime periodEnd,
    required int reservedMicroUsd,
    required _i7javrpr.AgentUsageReservationState state,
    required DateTime reservedAt,
    required DateTime expiresAt,
    required DateTime updatedAt,
    _is.UuidValue? usageRecordId,
  }) = _AgentUsageReservationImpl;

  factory AgentUsageReservation.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return AgentUsageReservation(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      attemptId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['attemptId'],
      ),
      userId: _is.UuidValueJsonExtension.fromJson(jsonSerialization['userId']),
      purpose: _imnyr0po.AgentUsagePurpose.fromJson(
        (jsonSerialization['purpose'] as String),
      ),
      periodStart: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['periodStart'],
      ),
      periodEnd: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['periodEnd'],
      ),
      reservedMicroUsd: jsonSerialization['reservedMicroUsd'] as int,
      state: _i7javrpr.AgentUsageReservationState.fromJson(
        (jsonSerialization['state'] as String),
      ),
      reservedAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['reservedAt'],
      ),
      expiresAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['expiresAt'],
      ),
      updatedAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['updatedAt'],
      ),
      usageRecordId: jsonSerialization['usageRecordId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(
              jsonSerialization['usageRecordId'],
            ),
    );
  }

  static final t = AgentUsageReservationTable();

  static const db = AgentUsageReservationRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue attemptId;

  _is.UuidValue userId;

  _imnyr0po.AgentUsagePurpose purpose;

  DateTime periodStart;

  DateTime periodEnd;

  int reservedMicroUsd;

  _i7javrpr.AgentUsageReservationState state;

  DateTime reservedAt;

  DateTime expiresAt;

  DateTime updatedAt;

  _is.UuidValue? usageRecordId;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [AgentUsageReservation]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  AgentUsageReservation copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? attemptId,
    _is.UuidValue? userId,
    _imnyr0po.AgentUsagePurpose? purpose,
    DateTime? periodStart,
    DateTime? periodEnd,
    int? reservedMicroUsd,
    _i7javrpr.AgentUsageReservationState? state,
    DateTime? reservedAt,
    DateTime? expiresAt,
    DateTime? updatedAt,
    _is.UuidValue? usageRecordId = const _is.$UndefinedUuidValue(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AgentUsageReservation',
      if (id != null) 'id': id?.toJson(),
      'attemptId': attemptId.toJson(),
      'userId': userId.toJson(),
      'purpose': purpose.toJson(),
      'periodStart': periodStart.toJson(),
      'periodEnd': periodEnd.toJson(),
      'reservedMicroUsd': reservedMicroUsd,
      'state': state.toJson(),
      'reservedAt': reservedAt.toJson(),
      'expiresAt': expiresAt.toJson(),
      'updatedAt': updatedAt.toJson(),
      if (usageRecordId != null) 'usageRecordId': usageRecordId?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {};
  }

  static AgentUsageReservationInclude include() {
    return AgentUsageReservationInclude._();
  }

  static AgentUsageReservationIncludeList includeList({
    _is.WhereExpressionBuilder<AgentUsageReservationTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentUsageReservationTable>? orderBy,
    _is.OrderByListBuilder<AgentUsageReservationTable>? orderByList,
    AgentUsageReservationInclude? include,
  }) {
    return AgentUsageReservationIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AgentUsageReservation.t),
      orderByList: orderByList?.call(AgentUsageReservation.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _AgentUsageReservationImpl extends AgentUsageReservation {
  _AgentUsageReservationImpl({
    _is.UuidValue? id,
    required _is.UuidValue attemptId,
    required _is.UuidValue userId,
    required _imnyr0po.AgentUsagePurpose purpose,
    required DateTime periodStart,
    required DateTime periodEnd,
    required int reservedMicroUsd,
    required _i7javrpr.AgentUsageReservationState state,
    required DateTime reservedAt,
    required DateTime expiresAt,
    required DateTime updatedAt,
    _is.UuidValue? usageRecordId,
  }) : super._(
         id: id,
         attemptId: attemptId,
         userId: userId,
         purpose: purpose,
         periodStart: periodStart,
         periodEnd: periodEnd,
         reservedMicroUsd: reservedMicroUsd,
         state: state,
         reservedAt: reservedAt,
         expiresAt: expiresAt,
         updatedAt: updatedAt,
         usageRecordId: usageRecordId,
       );

  /// Returns a shallow copy of this [AgentUsageReservation]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  AgentUsageReservation copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? attemptId,
    _is.UuidValue? userId,
    _imnyr0po.AgentUsagePurpose? purpose,
    DateTime? periodStart,
    DateTime? periodEnd,
    int? reservedMicroUsd,
    _i7javrpr.AgentUsageReservationState? state,
    DateTime? reservedAt,
    DateTime? expiresAt,
    DateTime? updatedAt,
    _is.UuidValue? usageRecordId = const _is.$UndefinedUuidValue(),
  }) {
    return AgentUsageReservation(
      id: id is _is.UndefinedSentinel ? this.id : id,
      attemptId: attemptId ?? this.attemptId,
      userId: userId ?? this.userId,
      purpose: purpose ?? this.purpose,
      periodStart: periodStart ?? this.periodStart,
      periodEnd: periodEnd ?? this.periodEnd,
      reservedMicroUsd: reservedMicroUsd ?? this.reservedMicroUsd,
      state: state ?? this.state,
      reservedAt: reservedAt ?? this.reservedAt,
      expiresAt: expiresAt ?? this.expiresAt,
      updatedAt: updatedAt ?? this.updatedAt,
      usageRecordId: usageRecordId is _is.UndefinedSentinel
          ? this.usageRecordId
          : usageRecordId,
    );
  }
}

class AgentUsageReservationUpdateTable
    extends _is.UpdateTable<AgentUsageReservationTable> {
  AgentUsageReservationUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> attemptId(
    _is.UuidValue value,
  ) => _is.ColumnValue(
    table.attemptId,
    value,
  );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> userId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.userId,
        value,
      );

  _is.ColumnValue<_imnyr0po.AgentUsagePurpose, _imnyr0po.AgentUsagePurpose>
  purpose(_imnyr0po.AgentUsagePurpose value) => _is.ColumnValue(
    table.purpose,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> periodStart(DateTime value) =>
      _is.ColumnValue(
        table.periodStart,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> periodEnd(DateTime value) =>
      _is.ColumnValue(
        table.periodEnd,
        value,
      );

  _is.ColumnValue<int, int> reservedMicroUsd(int value) => _is.ColumnValue(
    table.reservedMicroUsd,
    value,
  );

  _is.ColumnValue<
    _i7javrpr.AgentUsageReservationState,
    _i7javrpr.AgentUsageReservationState
  >
  state(_i7javrpr.AgentUsageReservationState value) => _is.ColumnValue(
    table.state,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> reservedAt(DateTime value) =>
      _is.ColumnValue(
        table.reservedAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> expiresAt(DateTime value) =>
      _is.ColumnValue(
        table.expiresAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> updatedAt(DateTime value) =>
      _is.ColumnValue(
        table.updatedAt,
        value,
      );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> usageRecordId(
    _is.UuidValue? value,
  ) => _is.ColumnValue(
    table.usageRecordId,
    value,
  );
}

class AgentUsageReservationTable extends _is.Table<_is.UuidValue?> {
  AgentUsageReservationTable({super.tableRelation})
    : super(tableName: 'agent_usage_reservation') {
    updateTable = AgentUsageReservationUpdateTable(this);
    attemptId = _is.ColumnUuid(
      'attemptId',
      this,
    );
    userId = _is.ColumnUuid(
      'userId',
      this,
    );
    purpose = _is.ColumnEnum(
      'purpose',
      this,
      _is.EnumSerialization.byName,
    );
    periodStart = _is.ColumnDateTime(
      'periodStart',
      this,
    );
    periodEnd = _is.ColumnDateTime(
      'periodEnd',
      this,
    );
    reservedMicroUsd = _is.ColumnInt(
      'reservedMicroUsd',
      this,
    );
    state = _is.ColumnEnum(
      'state',
      this,
      _is.EnumSerialization.byName,
    );
    reservedAt = _is.ColumnDateTime(
      'reservedAt',
      this,
    );
    expiresAt = _is.ColumnDateTime(
      'expiresAt',
      this,
    );
    updatedAt = _is.ColumnDateTime(
      'updatedAt',
      this,
    );
    usageRecordId = _is.ColumnUuid(
      'usageRecordId',
      this,
    );
  }

  late final AgentUsageReservationUpdateTable updateTable;

  late final _is.ColumnUuid attemptId;

  late final _is.ColumnUuid userId;

  late final _is.ColumnEnum<_imnyr0po.AgentUsagePurpose> purpose;

  late final _is.ColumnDateTime periodStart;

  late final _is.ColumnDateTime periodEnd;

  late final _is.ColumnInt reservedMicroUsd;

  late final _is.ColumnEnum<_i7javrpr.AgentUsageReservationState> state;

  late final _is.ColumnDateTime reservedAt;

  late final _is.ColumnDateTime expiresAt;

  late final _is.ColumnDateTime updatedAt;

  late final _is.ColumnUuid usageRecordId;

  @override
  List<_is.Column> get columns => [
    id,
    attemptId,
    userId,
    purpose,
    periodStart,
    periodEnd,
    reservedMicroUsd,
    state,
    reservedAt,
    expiresAt,
    updatedAt,
    usageRecordId,
  ];
}

class AgentUsageReservationInclude extends _is.IncludeObject {
  AgentUsageReservationInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => AgentUsageReservation.t;
}

class AgentUsageReservationIncludeList extends _is.IncludeList {
  AgentUsageReservationIncludeList._({
    _is.WhereExpressionBuilder<AgentUsageReservationTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(AgentUsageReservation.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => AgentUsageReservation.t;
}

class AgentUsageReservationRepository {
  const AgentUsageReservationRepository._();

  /// Returns a list of [AgentUsageReservation]s matching the given query parameters.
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
  Future<List<AgentUsageReservation>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentUsageReservationTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentUsageReservationTable>? orderBy,
    _is.OrderByListBuilder<AgentUsageReservationTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<AgentUsageReservation>(
      where: where?.call(AgentUsageReservation.t),
      orderBy: orderBy?.call(AgentUsageReservation.t),
      orderByList: orderByList?.call(AgentUsageReservation.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [AgentUsageReservation]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `AgentUsageReservation.t`.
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
  _ida.Stream<List<AgentUsageReservation>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentUsageReservationTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentUsageReservationTable>? orderBy,
    _is.OrderByListBuilder<AgentUsageReservationTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<AgentUsageReservation>(
      where: where?.call(AgentUsageReservation.t),
      orderBy: orderBy?.call(AgentUsageReservation.t),
      orderByList: orderByList?.call(AgentUsageReservation.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [AgentUsageReservation] matching the given query parameters.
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
  Future<AgentUsageReservation?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentUsageReservationTable>? where,
    int? offset,
    _is.OrderByBuilder<AgentUsageReservationTable>? orderBy,
    _is.OrderByListBuilder<AgentUsageReservationTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<AgentUsageReservation>(
      where: where?.call(AgentUsageReservation.t),
      orderBy: orderBy?.call(AgentUsageReservation.t),
      orderByList: orderByList?.call(AgentUsageReservation.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [AgentUsageReservation] by its [id] or null if no such row exists.
  Future<AgentUsageReservation?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<AgentUsageReservation>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [AgentUsageReservation]s in the list and returns the inserted rows.
  ///
  /// The returned [AgentUsageReservation]s will have their `id` fields set.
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
  Future<List<AgentUsageReservation>> insert(
    _is.DatabaseSession session,
    List<AgentUsageReservation> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<AgentUsageReservation>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [AgentUsageReservation] and returns the inserted row.
  ///
  /// The returned [AgentUsageReservation] will have its `id` field set.
  Future<AgentUsageReservation> insertRow(
    _is.DatabaseSession session,
    AgentUsageReservation row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<AgentUsageReservation>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [AgentUsageReservation]s in the list and returns the resulting rows.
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
  /// The returned [AgentUsageReservation]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentUsageReservation>> upsert(
    _is.DatabaseSession session,
    List<AgentUsageReservation> rows, {
    required _is.ColumnSelections<AgentUsageReservationTable> conflictColumns,
    _is.ColumnSelections<AgentUsageReservationTable>? updateColumns,
    _is.WhereExpressionBuilder<AgentUsageReservationTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<AgentUsageReservation>(
      rows,
      conflictColumns: conflictColumns(AgentUsageReservation.t),
      updateColumns: updateColumns?.call(AgentUsageReservation.t),
      updateWhere: updateWhere?.call(AgentUsageReservation.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [AgentUsageReservation] and returns the resulting row.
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
  /// The returned [AgentUsageReservation] will have its `id` field set.
  Future<AgentUsageReservation?> upsertRow(
    _is.DatabaseSession session,
    AgentUsageReservation row, {
    required _is.ColumnSelections<AgentUsageReservationTable> conflictColumns,
    _is.ColumnSelections<AgentUsageReservationTable>? updateColumns,
    _is.WhereExpressionBuilder<AgentUsageReservationTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<AgentUsageReservation>(
      row,
      conflictColumns: conflictColumns(AgentUsageReservation.t),
      updateColumns: updateColumns?.call(AgentUsageReservation.t),
      updateWhere: updateWhere?.call(AgentUsageReservation.t),
      transaction: transaction,
    );
  }

  /// Updates all [AgentUsageReservation]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentUsageReservation>> update(
    _is.DatabaseSession session,
    List<AgentUsageReservation> rows, {
    _is.ColumnSelections<AgentUsageReservationTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<AgentUsageReservation>(
      rows,
      columns: columns?.call(AgentUsageReservation.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [AgentUsageReservation]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<AgentUsageReservation> updateRow(
    _is.DatabaseSession session,
    AgentUsageReservation row, {
    _is.ColumnSelections<AgentUsageReservationTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<AgentUsageReservation>(
      row,
      columns: columns?.call(AgentUsageReservation.t),
      transaction: transaction,
    );
  }

  /// Updates a single [AgentUsageReservation] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<AgentUsageReservation?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<AgentUsageReservationUpdateTable>
    columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<AgentUsageReservation>(
      id,
      columnValues: columnValues(AgentUsageReservation.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [AgentUsageReservation]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentUsageReservation>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<AgentUsageReservationUpdateTable>
    columnValues,
    required _is.WhereExpressionBuilder<AgentUsageReservationTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentUsageReservationTable>? orderBy,
    _is.OrderByListBuilder<AgentUsageReservationTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<AgentUsageReservation>(
      columnValues: columnValues(AgentUsageReservation.t.updateTable),
      where: where(AgentUsageReservation.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AgentUsageReservation.t),
      orderByList: orderByList?.call(AgentUsageReservation.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [AgentUsageReservation]s in the list and returns the deleted rows.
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
  Future<List<AgentUsageReservation>> delete(
    _is.DatabaseSession session,
    List<AgentUsageReservation> rows, {
    _is.OrderByBuilder<AgentUsageReservationTable>? orderBy,
    _is.OrderByListBuilder<AgentUsageReservationTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<AgentUsageReservation>(
      rows,
      orderBy: orderBy?.call(AgentUsageReservation.t),
      orderByList: orderByList?.call(AgentUsageReservation.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [AgentUsageReservation].
  Future<AgentUsageReservation> deleteRow(
    _is.DatabaseSession session,
    AgentUsageReservation row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<AgentUsageReservation>(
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
  Future<List<AgentUsageReservation>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AgentUsageReservationTable> where,
    _is.OrderByBuilder<AgentUsageReservationTable>? orderBy,
    _is.OrderByListBuilder<AgentUsageReservationTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<AgentUsageReservation>(
      where: where(AgentUsageReservation.t),
      orderBy: orderBy?.call(AgentUsageReservation.t),
      orderByList: orderByList?.call(AgentUsageReservation.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentUsageReservationTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<AgentUsageReservation>(
      where: where?.call(AgentUsageReservation.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [AgentUsageReservation] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AgentUsageReservationTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<AgentUsageReservation>(
      where: where(AgentUsageReservation.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
