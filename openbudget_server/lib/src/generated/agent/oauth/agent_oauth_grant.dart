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

import '../../agent/oauth/agent_access_level.dart' as _immzcuh0;

/// One connection between a person and an outside AI app.
///
/// Access tokens are signed and short-lived; they name this grant, so
/// revoking it ends every token at once. The refresh token's hash lives here
/// and rotates on use unless the client keeps one refresh token.
abstract class AgentOAuthGrant
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  AgentOAuthGrant._({
    this.id,
    required this.userId,
    required this.clientId,
    required this.clientName,
    required this.accessLevel,
    required this.resource,
    required this.refreshTokenHash,
    required this.refreshExpiresAt,
    required this.createdAt,
    this.lastUsedAt,
    this.revokedAt,
  });

  factory AgentOAuthGrant({
    _is.UuidValue? id,
    required _is.UuidValue userId,
    required String clientId,
    required String clientName,
    required _immzcuh0.AgentAccessLevel accessLevel,
    required String resource,
    required String refreshTokenHash,
    required DateTime refreshExpiresAt,
    required DateTime createdAt,
    DateTime? lastUsedAt,
    DateTime? revokedAt,
  }) = _AgentOAuthGrantImpl;

  factory AgentOAuthGrant.fromJson(Map<String, dynamic> jsonSerialization) {
    return AgentOAuthGrant(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      userId: _is.UuidValueJsonExtension.fromJson(jsonSerialization['userId']),
      clientId: jsonSerialization['clientId'] as String,
      clientName: jsonSerialization['clientName'] as String,
      accessLevel: _immzcuh0.AgentAccessLevel.fromJson(
        (jsonSerialization['accessLevel'] as String),
      ),
      resource: jsonSerialization['resource'] as String,
      refreshTokenHash: jsonSerialization['refreshTokenHash'] as String,
      refreshExpiresAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['refreshExpiresAt'],
      ),
      createdAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['createdAt'],
      ),
      lastUsedAt: jsonSerialization['lastUsedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['lastUsedAt']),
      revokedAt: jsonSerialization['revokedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['revokedAt']),
    );
  }

  static final t = AgentOAuthGrantTable();

  static const db = AgentOAuthGrantRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue userId;

  String clientId;

  /// The app's name when the person connected it.
  String clientName;

  _immzcuh0.AgentAccessLevel accessLevel;

  /// The MCP server URL the tokens are for.
  String resource;

  /// SHA-256 of the current refresh token.
  String refreshTokenHash;

  DateTime refreshExpiresAt;

  DateTime createdAt;

  DateTime? lastUsedAt;

  DateTime? revokedAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [AgentOAuthGrant]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  AgentOAuthGrant copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? userId,
    String? clientId,
    String? clientName,
    _immzcuh0.AgentAccessLevel? accessLevel,
    String? resource,
    String? refreshTokenHash,
    DateTime? refreshExpiresAt,
    DateTime? createdAt,
    DateTime? lastUsedAt = const _is.$UndefinedDateTime(),
    DateTime? revokedAt = const _is.$UndefinedDateTime(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AgentOAuthGrant',
      if (id != null) 'id': id?.toJson(),
      'userId': userId.toJson(),
      'clientId': clientId,
      'clientName': clientName,
      'accessLevel': accessLevel.toJson(),
      'resource': resource,
      'refreshTokenHash': refreshTokenHash,
      'refreshExpiresAt': refreshExpiresAt.toJson(),
      'createdAt': createdAt.toJson(),
      if (lastUsedAt != null) 'lastUsedAt': lastUsedAt?.toJson(),
      if (revokedAt != null) 'revokedAt': revokedAt?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {};
  }

  static AgentOAuthGrantInclude include() {
    return AgentOAuthGrantInclude._();
  }

  static AgentOAuthGrantIncludeList includeList({
    _is.WhereExpressionBuilder<AgentOAuthGrantTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthGrantTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthGrantTable>? orderByList,
    AgentOAuthGrantInclude? include,
  }) {
    return AgentOAuthGrantIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AgentOAuthGrant.t),
      orderByList: orderByList?.call(AgentOAuthGrant.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _AgentOAuthGrantImpl extends AgentOAuthGrant {
  _AgentOAuthGrantImpl({
    _is.UuidValue? id,
    required _is.UuidValue userId,
    required String clientId,
    required String clientName,
    required _immzcuh0.AgentAccessLevel accessLevel,
    required String resource,
    required String refreshTokenHash,
    required DateTime refreshExpiresAt,
    required DateTime createdAt,
    DateTime? lastUsedAt,
    DateTime? revokedAt,
  }) : super._(
         id: id,
         userId: userId,
         clientId: clientId,
         clientName: clientName,
         accessLevel: accessLevel,
         resource: resource,
         refreshTokenHash: refreshTokenHash,
         refreshExpiresAt: refreshExpiresAt,
         createdAt: createdAt,
         lastUsedAt: lastUsedAt,
         revokedAt: revokedAt,
       );

  /// Returns a shallow copy of this [AgentOAuthGrant]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  AgentOAuthGrant copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? userId,
    String? clientId,
    String? clientName,
    _immzcuh0.AgentAccessLevel? accessLevel,
    String? resource,
    String? refreshTokenHash,
    DateTime? refreshExpiresAt,
    DateTime? createdAt,
    DateTime? lastUsedAt = const _is.$UndefinedDateTime(),
    DateTime? revokedAt = const _is.$UndefinedDateTime(),
  }) {
    return AgentOAuthGrant(
      id: id is _is.UndefinedSentinel ? this.id : id,
      userId: userId ?? this.userId,
      clientId: clientId ?? this.clientId,
      clientName: clientName ?? this.clientName,
      accessLevel: accessLevel ?? this.accessLevel,
      resource: resource ?? this.resource,
      refreshTokenHash: refreshTokenHash ?? this.refreshTokenHash,
      refreshExpiresAt: refreshExpiresAt ?? this.refreshExpiresAt,
      createdAt: createdAt ?? this.createdAt,
      lastUsedAt: lastUsedAt is _is.UndefinedSentinel
          ? this.lastUsedAt
          : lastUsedAt,
      revokedAt: revokedAt is _is.UndefinedSentinel
          ? this.revokedAt
          : revokedAt,
    );
  }
}

class AgentOAuthGrantUpdateTable extends _is.UpdateTable<AgentOAuthGrantTable> {
  AgentOAuthGrantUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> userId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.userId,
        value,
      );

  _is.ColumnValue<String, String> clientId(String value) => _is.ColumnValue(
    table.clientId,
    value,
  );

  _is.ColumnValue<String, String> clientName(String value) => _is.ColumnValue(
    table.clientName,
    value,
  );

  _is.ColumnValue<_immzcuh0.AgentAccessLevel, _immzcuh0.AgentAccessLevel>
  accessLevel(_immzcuh0.AgentAccessLevel value) => _is.ColumnValue(
    table.accessLevel,
    value,
  );

  _is.ColumnValue<String, String> resource(String value) => _is.ColumnValue(
    table.resource,
    value,
  );

  _is.ColumnValue<String, String> refreshTokenHash(String value) =>
      _is.ColumnValue(
        table.refreshTokenHash,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> refreshExpiresAt(DateTime value) =>
      _is.ColumnValue(
        table.refreshExpiresAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> lastUsedAt(DateTime? value) =>
      _is.ColumnValue(
        table.lastUsedAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> revokedAt(DateTime? value) =>
      _is.ColumnValue(
        table.revokedAt,
        value,
      );
}

class AgentOAuthGrantTable extends _is.Table<_is.UuidValue?> {
  AgentOAuthGrantTable({super.tableRelation})
    : super(tableName: 'agent_oauth_grant') {
    updateTable = AgentOAuthGrantUpdateTable(this);
    userId = _is.ColumnUuid(
      'userId',
      this,
    );
    clientId = _is.ColumnString(
      'clientId',
      this,
    );
    clientName = _is.ColumnString(
      'clientName',
      this,
    );
    accessLevel = _is.ColumnEnum(
      'accessLevel',
      this,
      _is.EnumSerialization.byName,
    );
    resource = _is.ColumnString(
      'resource',
      this,
    );
    refreshTokenHash = _is.ColumnString(
      'refreshTokenHash',
      this,
    );
    refreshExpiresAt = _is.ColumnDateTime(
      'refreshExpiresAt',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
    );
    lastUsedAt = _is.ColumnDateTime(
      'lastUsedAt',
      this,
    );
    revokedAt = _is.ColumnDateTime(
      'revokedAt',
      this,
    );
  }

  late final AgentOAuthGrantUpdateTable updateTable;

  late final _is.ColumnUuid userId;

  late final _is.ColumnString clientId;

  /// The app's name when the person connected it.
  late final _is.ColumnString clientName;

  late final _is.ColumnEnum<_immzcuh0.AgentAccessLevel> accessLevel;

  /// The MCP server URL the tokens are for.
  late final _is.ColumnString resource;

  /// SHA-256 of the current refresh token.
  late final _is.ColumnString refreshTokenHash;

  late final _is.ColumnDateTime refreshExpiresAt;

  late final _is.ColumnDateTime createdAt;

  late final _is.ColumnDateTime lastUsedAt;

  late final _is.ColumnDateTime revokedAt;

  @override
  List<_is.Column> get columns => [
    id,
    userId,
    clientId,
    clientName,
    accessLevel,
    resource,
    refreshTokenHash,
    refreshExpiresAt,
    createdAt,
    lastUsedAt,
    revokedAt,
  ];
}

class AgentOAuthGrantInclude extends _is.IncludeObject {
  AgentOAuthGrantInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => AgentOAuthGrant.t;
}

class AgentOAuthGrantIncludeList extends _is.IncludeList {
  AgentOAuthGrantIncludeList._({
    _is.WhereExpressionBuilder<AgentOAuthGrantTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(AgentOAuthGrant.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => AgentOAuthGrant.t;
}

class AgentOAuthGrantRepository {
  const AgentOAuthGrantRepository._();

  /// Returns a list of [AgentOAuthGrant]s matching the given query parameters.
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
  Future<List<AgentOAuthGrant>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthGrantTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthGrantTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthGrantTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<AgentOAuthGrant>(
      where: where?.call(AgentOAuthGrant.t),
      orderBy: orderBy?.call(AgentOAuthGrant.t),
      orderByList: orderByList?.call(AgentOAuthGrant.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [AgentOAuthGrant]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `AgentOAuthGrant.t`.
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
  _ida.Stream<List<AgentOAuthGrant>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthGrantTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthGrantTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthGrantTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<AgentOAuthGrant>(
      where: where?.call(AgentOAuthGrant.t),
      orderBy: orderBy?.call(AgentOAuthGrant.t),
      orderByList: orderByList?.call(AgentOAuthGrant.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [AgentOAuthGrant] matching the given query parameters.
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
  Future<AgentOAuthGrant?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthGrantTable>? where,
    int? offset,
    _is.OrderByBuilder<AgentOAuthGrantTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthGrantTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<AgentOAuthGrant>(
      where: where?.call(AgentOAuthGrant.t),
      orderBy: orderBy?.call(AgentOAuthGrant.t),
      orderByList: orderByList?.call(AgentOAuthGrant.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [AgentOAuthGrant] by its [id] or null if no such row exists.
  Future<AgentOAuthGrant?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<AgentOAuthGrant>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [AgentOAuthGrant]s in the list and returns the inserted rows.
  ///
  /// The returned [AgentOAuthGrant]s will have their `id` fields set.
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
  Future<List<AgentOAuthGrant>> insert(
    _is.DatabaseSession session,
    List<AgentOAuthGrant> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<AgentOAuthGrant>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [AgentOAuthGrant] and returns the inserted row.
  ///
  /// The returned [AgentOAuthGrant] will have its `id` field set.
  Future<AgentOAuthGrant> insertRow(
    _is.DatabaseSession session,
    AgentOAuthGrant row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<AgentOAuthGrant>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [AgentOAuthGrant]s in the list and returns the resulting rows.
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
  /// The returned [AgentOAuthGrant]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentOAuthGrant>> upsert(
    _is.DatabaseSession session,
    List<AgentOAuthGrant> rows, {
    required _is.ColumnSelections<AgentOAuthGrantTable> conflictColumns,
    _is.ColumnSelections<AgentOAuthGrantTable>? updateColumns,
    _is.WhereExpressionBuilder<AgentOAuthGrantTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<AgentOAuthGrant>(
      rows,
      conflictColumns: conflictColumns(AgentOAuthGrant.t),
      updateColumns: updateColumns?.call(AgentOAuthGrant.t),
      updateWhere: updateWhere?.call(AgentOAuthGrant.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [AgentOAuthGrant] and returns the resulting row.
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
  /// The returned [AgentOAuthGrant] will have its `id` field set.
  Future<AgentOAuthGrant?> upsertRow(
    _is.DatabaseSession session,
    AgentOAuthGrant row, {
    required _is.ColumnSelections<AgentOAuthGrantTable> conflictColumns,
    _is.ColumnSelections<AgentOAuthGrantTable>? updateColumns,
    _is.WhereExpressionBuilder<AgentOAuthGrantTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<AgentOAuthGrant>(
      row,
      conflictColumns: conflictColumns(AgentOAuthGrant.t),
      updateColumns: updateColumns?.call(AgentOAuthGrant.t),
      updateWhere: updateWhere?.call(AgentOAuthGrant.t),
      transaction: transaction,
    );
  }

  /// Updates all [AgentOAuthGrant]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentOAuthGrant>> update(
    _is.DatabaseSession session,
    List<AgentOAuthGrant> rows, {
    _is.ColumnSelections<AgentOAuthGrantTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<AgentOAuthGrant>(
      rows,
      columns: columns?.call(AgentOAuthGrant.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [AgentOAuthGrant]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<AgentOAuthGrant> updateRow(
    _is.DatabaseSession session,
    AgentOAuthGrant row, {
    _is.ColumnSelections<AgentOAuthGrantTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<AgentOAuthGrant>(
      row,
      columns: columns?.call(AgentOAuthGrant.t),
      transaction: transaction,
    );
  }

  /// Updates a single [AgentOAuthGrant] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<AgentOAuthGrant?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<AgentOAuthGrantUpdateTable>
    columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<AgentOAuthGrant>(
      id,
      columnValues: columnValues(AgentOAuthGrant.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [AgentOAuthGrant]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentOAuthGrant>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<AgentOAuthGrantUpdateTable>
    columnValues,
    required _is.WhereExpressionBuilder<AgentOAuthGrantTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthGrantTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthGrantTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<AgentOAuthGrant>(
      columnValues: columnValues(AgentOAuthGrant.t.updateTable),
      where: where(AgentOAuthGrant.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AgentOAuthGrant.t),
      orderByList: orderByList?.call(AgentOAuthGrant.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [AgentOAuthGrant]s in the list and returns the deleted rows.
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
  Future<List<AgentOAuthGrant>> delete(
    _is.DatabaseSession session,
    List<AgentOAuthGrant> rows, {
    _is.OrderByBuilder<AgentOAuthGrantTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthGrantTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<AgentOAuthGrant>(
      rows,
      orderBy: orderBy?.call(AgentOAuthGrant.t),
      orderByList: orderByList?.call(AgentOAuthGrant.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [AgentOAuthGrant].
  Future<AgentOAuthGrant> deleteRow(
    _is.DatabaseSession session,
    AgentOAuthGrant row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<AgentOAuthGrant>(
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
  Future<List<AgentOAuthGrant>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AgentOAuthGrantTable> where,
    _is.OrderByBuilder<AgentOAuthGrantTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthGrantTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<AgentOAuthGrant>(
      where: where(AgentOAuthGrant.t),
      orderBy: orderBy?.call(AgentOAuthGrant.t),
      orderByList: orderByList?.call(AgentOAuthGrant.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthGrantTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<AgentOAuthGrant>(
      where: where?.call(AgentOAuthGrant.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [AgentOAuthGrant] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AgentOAuthGrantTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<AgentOAuthGrant>(
      where: where(AgentOAuthGrant.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
