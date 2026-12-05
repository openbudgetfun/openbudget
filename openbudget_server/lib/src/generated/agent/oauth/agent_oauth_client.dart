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

import 'package:openbudget_server/src/generated/protocol.dart' as _is0sbm8r;
import 'package:serverpod/serverpod.dart' as _is;

import '../../agent/oauth/agent_oauth_registration.dart' as _iffuzrhi;

/// An OAuth client that an outside AI app uses to connect to the MCP server.
///
/// Registered clients come from Dynamic Client Registration. Metadata
/// document clients are cached copies of the document at their client_id
/// URL and are refetched when stale.
abstract class AgentOAuthClient
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  AgentOAuthClient._({
    this.id,
    required this.clientId,
    required this.clientName,
    required this.redirectUris,
    required this.registration,
    this.clientUri,
    bool? rotateRefreshTokens,
    DateTime? createdAt,
    this.fetchedAt,
  }) : rotateRefreshTokens = rotateRefreshTokens ?? true,
       createdAt = createdAt ?? DateTime.now();

  factory AgentOAuthClient({
    _is.UuidValue? id,
    required String clientId,
    required String clientName,
    required List<String> redirectUris,
    required _iffuzrhi.AgentOAuthRegistration registration,
    String? clientUri,
    bool? rotateRefreshTokens,
    DateTime? createdAt,
    DateTime? fetchedAt,
  }) = _AgentOAuthClientImpl;

  factory AgentOAuthClient.fromJson(Map<String, dynamic> jsonSerialization) {
    return AgentOAuthClient(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      clientId: jsonSerialization['clientId'] as String,
      clientName: jsonSerialization['clientName'] as String,
      redirectUris: _is0sbm8r.Protocol().deserialize<List<String>>(
        jsonSerialization['redirectUris'],
      ),
      registration: _iffuzrhi.AgentOAuthRegistration.fromJson(
        (jsonSerialization['registration'] as String),
      ),
      clientUri: jsonSerialization['clientUri'] as String?,
      rotateRefreshTokens: jsonSerialization['rotateRefreshTokens'] == null
          ? null
          : _is.BoolJsonExtension.fromJson(
              jsonSerialization['rotateRefreshTokens'],
            ),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      fetchedAt: jsonSerialization['fetchedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['fetchedAt']),
    );
  }

  static final t = AgentOAuthClientTable();

  static const db = AgentOAuthClientRepository._();

  @override
  _is.UuidValue? id;

  /// The client_id: a generated id, or the HTTPS URL of the metadata
  /// document.
  String clientId;

  /// The name shown on the connect screen, from the client's metadata.
  String clientName;

  /// Exact redirect URIs. Loopback URIs match on any port.
  List<String> redirectUris;

  _iffuzrhi.AgentOAuthRegistration registration;

  /// The client's home page, when it gave one.
  String? clientUri;

  /// Whether refresh tokens rotate on use. Google's connected apps keep one
  /// refresh token for the life of the link.
  bool rotateRefreshTokens;

  DateTime createdAt;

  /// When a metadata document was last fetched.
  DateTime? fetchedAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [AgentOAuthClient]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  AgentOAuthClient copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    String? clientId,
    String? clientName,
    List<String>? redirectUris,
    _iffuzrhi.AgentOAuthRegistration? registration,
    String? clientUri,
    bool? rotateRefreshTokens,
    DateTime? createdAt,
    DateTime? fetchedAt = const _is.$UndefinedDateTime(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AgentOAuthClient',
      if (id != null) 'id': id?.toJson(),
      'clientId': clientId,
      'clientName': clientName,
      'redirectUris': redirectUris.toJson(),
      'registration': registration.toJson(),
      if (clientUri != null) 'clientUri': clientUri,
      'rotateRefreshTokens': rotateRefreshTokens,
      'createdAt': createdAt.toJson(),
      if (fetchedAt != null) 'fetchedAt': fetchedAt?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {};
  }

  static AgentOAuthClientInclude include() {
    return AgentOAuthClientInclude._();
  }

  static AgentOAuthClientIncludeList includeList({
    _is.WhereExpressionBuilder<AgentOAuthClientTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthClientTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthClientTable>? orderByList,
    AgentOAuthClientInclude? include,
  }) {
    return AgentOAuthClientIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AgentOAuthClient.t),
      orderByList: orderByList?.call(AgentOAuthClient.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _AgentOAuthClientImpl extends AgentOAuthClient {
  _AgentOAuthClientImpl({
    _is.UuidValue? id,
    required String clientId,
    required String clientName,
    required List<String> redirectUris,
    required _iffuzrhi.AgentOAuthRegistration registration,
    String? clientUri,
    bool? rotateRefreshTokens,
    DateTime? createdAt,
    DateTime? fetchedAt,
  }) : super._(
         id: id,
         clientId: clientId,
         clientName: clientName,
         redirectUris: redirectUris,
         registration: registration,
         clientUri: clientUri,
         rotateRefreshTokens: rotateRefreshTokens,
         createdAt: createdAt,
         fetchedAt: fetchedAt,
       );

  /// Returns a shallow copy of this [AgentOAuthClient]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  AgentOAuthClient copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    String? clientId,
    String? clientName,
    List<String>? redirectUris,
    _iffuzrhi.AgentOAuthRegistration? registration,
    Object? clientUri = _Undefined,
    bool? rotateRefreshTokens,
    DateTime? createdAt,
    DateTime? fetchedAt = const _is.$UndefinedDateTime(),
  }) {
    return AgentOAuthClient(
      id: id is _is.UndefinedSentinel ? this.id : id,
      clientId: clientId ?? this.clientId,
      clientName: clientName ?? this.clientName,
      redirectUris: redirectUris ?? this.redirectUris.map((e0) => e0).toList(),
      registration: registration ?? this.registration,
      clientUri: clientUri is String? ? clientUri : this.clientUri,
      rotateRefreshTokens: rotateRefreshTokens ?? this.rotateRefreshTokens,
      createdAt: createdAt ?? this.createdAt,
      fetchedAt: fetchedAt is _is.UndefinedSentinel
          ? this.fetchedAt
          : fetchedAt,
    );
  }
}

class AgentOAuthClientUpdateTable
    extends _is.UpdateTable<AgentOAuthClientTable> {
  AgentOAuthClientUpdateTable(super.table);

  _is.ColumnValue<String, String> clientId(String value) => _is.ColumnValue(
    table.clientId,
    value,
  );

  _is.ColumnValue<String, String> clientName(String value) => _is.ColumnValue(
    table.clientName,
    value,
  );

  _is.ColumnValue<List<String>, List<String>> redirectUris(
    List<String> value,
  ) => _is.ColumnValue(
    table.redirectUris,
    value,
  );

  _is.ColumnValue<
    _iffuzrhi.AgentOAuthRegistration,
    _iffuzrhi.AgentOAuthRegistration
  >
  registration(_iffuzrhi.AgentOAuthRegistration value) => _is.ColumnValue(
    table.registration,
    value,
  );

  _is.ColumnValue<String, String> clientUri(String? value) => _is.ColumnValue(
    table.clientUri,
    value,
  );

  _is.ColumnValue<bool, bool> rotateRefreshTokens(bool value) =>
      _is.ColumnValue(
        table.rotateRefreshTokens,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> fetchedAt(DateTime? value) =>
      _is.ColumnValue(
        table.fetchedAt,
        value,
      );
}

class AgentOAuthClientTable extends _is.Table<_is.UuidValue?> {
  AgentOAuthClientTable({super.tableRelation})
    : super(tableName: 'agent_oauth_client') {
    updateTable = AgentOAuthClientUpdateTable(this);
    clientId = _is.ColumnString(
      'clientId',
      this,
    );
    clientName = _is.ColumnString(
      'clientName',
      this,
    );
    redirectUris = _is.ColumnSerializable<List<String>>(
      'redirectUris',
      this,
    );
    registration = _is.ColumnEnum(
      'registration',
      this,
      _is.EnumSerialization.byName,
    );
    clientUri = _is.ColumnString(
      'clientUri',
      this,
    );
    rotateRefreshTokens = _is.ColumnBool(
      'rotateRefreshTokens',
      this,
      hasDefault: true,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
    fetchedAt = _is.ColumnDateTime(
      'fetchedAt',
      this,
    );
  }

  late final AgentOAuthClientUpdateTable updateTable;

  /// The client_id: a generated id, or the HTTPS URL of the metadata
  /// document.
  late final _is.ColumnString clientId;

  /// The name shown on the connect screen, from the client's metadata.
  late final _is.ColumnString clientName;

  /// Exact redirect URIs. Loopback URIs match on any port.
  late final _is.ColumnSerializable<List<String>> redirectUris;

  late final _is.ColumnEnum<_iffuzrhi.AgentOAuthRegistration> registration;

  /// The client's home page, when it gave one.
  late final _is.ColumnString clientUri;

  /// Whether refresh tokens rotate on use. Google's connected apps keep one
  /// refresh token for the life of the link.
  late final _is.ColumnBool rotateRefreshTokens;

  late final _is.ColumnDateTime createdAt;

  /// When a metadata document was last fetched.
  late final _is.ColumnDateTime fetchedAt;

  @override
  List<_is.Column> get columns => [
    id,
    clientId,
    clientName,
    redirectUris,
    registration,
    clientUri,
    rotateRefreshTokens,
    createdAt,
    fetchedAt,
  ];
}

class AgentOAuthClientInclude extends _is.IncludeObject {
  AgentOAuthClientInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => AgentOAuthClient.t;
}

class AgentOAuthClientIncludeList extends _is.IncludeList {
  AgentOAuthClientIncludeList._({
    _is.WhereExpressionBuilder<AgentOAuthClientTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(AgentOAuthClient.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => AgentOAuthClient.t;
}

class AgentOAuthClientRepository {
  const AgentOAuthClientRepository._();

  /// Returns a list of [AgentOAuthClient]s matching the given query parameters.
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
  Future<List<AgentOAuthClient>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthClientTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthClientTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthClientTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<AgentOAuthClient>(
      where: where?.call(AgentOAuthClient.t),
      orderBy: orderBy?.call(AgentOAuthClient.t),
      orderByList: orderByList?.call(AgentOAuthClient.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [AgentOAuthClient]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `AgentOAuthClient.t`.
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
  _ida.Stream<List<AgentOAuthClient>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthClientTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthClientTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthClientTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<AgentOAuthClient>(
      where: where?.call(AgentOAuthClient.t),
      orderBy: orderBy?.call(AgentOAuthClient.t),
      orderByList: orderByList?.call(AgentOAuthClient.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [AgentOAuthClient] matching the given query parameters.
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
  Future<AgentOAuthClient?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthClientTable>? where,
    int? offset,
    _is.OrderByBuilder<AgentOAuthClientTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthClientTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<AgentOAuthClient>(
      where: where?.call(AgentOAuthClient.t),
      orderBy: orderBy?.call(AgentOAuthClient.t),
      orderByList: orderByList?.call(AgentOAuthClient.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [AgentOAuthClient] by its [id] or null if no such row exists.
  Future<AgentOAuthClient?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<AgentOAuthClient>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [AgentOAuthClient]s in the list and returns the inserted rows.
  ///
  /// The returned [AgentOAuthClient]s will have their `id` fields set.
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
  Future<List<AgentOAuthClient>> insert(
    _is.DatabaseSession session,
    List<AgentOAuthClient> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<AgentOAuthClient>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [AgentOAuthClient] and returns the inserted row.
  ///
  /// The returned [AgentOAuthClient] will have its `id` field set.
  Future<AgentOAuthClient> insertRow(
    _is.DatabaseSession session,
    AgentOAuthClient row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<AgentOAuthClient>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [AgentOAuthClient]s in the list and returns the resulting rows.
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
  /// The returned [AgentOAuthClient]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentOAuthClient>> upsert(
    _is.DatabaseSession session,
    List<AgentOAuthClient> rows, {
    required _is.ColumnSelections<AgentOAuthClientTable> conflictColumns,
    _is.ColumnSelections<AgentOAuthClientTable>? updateColumns,
    _is.WhereExpressionBuilder<AgentOAuthClientTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<AgentOAuthClient>(
      rows,
      conflictColumns: conflictColumns(AgentOAuthClient.t),
      updateColumns: updateColumns?.call(AgentOAuthClient.t),
      updateWhere: updateWhere?.call(AgentOAuthClient.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [AgentOAuthClient] and returns the resulting row.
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
  /// The returned [AgentOAuthClient] will have its `id` field set.
  Future<AgentOAuthClient?> upsertRow(
    _is.DatabaseSession session,
    AgentOAuthClient row, {
    required _is.ColumnSelections<AgentOAuthClientTable> conflictColumns,
    _is.ColumnSelections<AgentOAuthClientTable>? updateColumns,
    _is.WhereExpressionBuilder<AgentOAuthClientTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<AgentOAuthClient>(
      row,
      conflictColumns: conflictColumns(AgentOAuthClient.t),
      updateColumns: updateColumns?.call(AgentOAuthClient.t),
      updateWhere: updateWhere?.call(AgentOAuthClient.t),
      transaction: transaction,
    );
  }

  /// Updates all [AgentOAuthClient]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentOAuthClient>> update(
    _is.DatabaseSession session,
    List<AgentOAuthClient> rows, {
    _is.ColumnSelections<AgentOAuthClientTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<AgentOAuthClient>(
      rows,
      columns: columns?.call(AgentOAuthClient.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [AgentOAuthClient]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<AgentOAuthClient> updateRow(
    _is.DatabaseSession session,
    AgentOAuthClient row, {
    _is.ColumnSelections<AgentOAuthClientTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<AgentOAuthClient>(
      row,
      columns: columns?.call(AgentOAuthClient.t),
      transaction: transaction,
    );
  }

  /// Updates a single [AgentOAuthClient] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<AgentOAuthClient?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<AgentOAuthClientUpdateTable>
    columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<AgentOAuthClient>(
      id,
      columnValues: columnValues(AgentOAuthClient.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [AgentOAuthClient]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentOAuthClient>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<AgentOAuthClientUpdateTable>
    columnValues,
    required _is.WhereExpressionBuilder<AgentOAuthClientTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthClientTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthClientTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<AgentOAuthClient>(
      columnValues: columnValues(AgentOAuthClient.t.updateTable),
      where: where(AgentOAuthClient.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AgentOAuthClient.t),
      orderByList: orderByList?.call(AgentOAuthClient.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [AgentOAuthClient]s in the list and returns the deleted rows.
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
  Future<List<AgentOAuthClient>> delete(
    _is.DatabaseSession session,
    List<AgentOAuthClient> rows, {
    _is.OrderByBuilder<AgentOAuthClientTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthClientTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<AgentOAuthClient>(
      rows,
      orderBy: orderBy?.call(AgentOAuthClient.t),
      orderByList: orderByList?.call(AgentOAuthClient.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [AgentOAuthClient].
  Future<AgentOAuthClient> deleteRow(
    _is.DatabaseSession session,
    AgentOAuthClient row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<AgentOAuthClient>(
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
  Future<List<AgentOAuthClient>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AgentOAuthClientTable> where,
    _is.OrderByBuilder<AgentOAuthClientTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthClientTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<AgentOAuthClient>(
      where: where(AgentOAuthClient.t),
      orderBy: orderBy?.call(AgentOAuthClient.t),
      orderByList: orderByList?.call(AgentOAuthClient.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthClientTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<AgentOAuthClient>(
      where: where?.call(AgentOAuthClient.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [AgentOAuthClient] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AgentOAuthClientTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<AgentOAuthClient>(
      where: where(AgentOAuthClient.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
