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

/// One authorization request, from the client's redirect to the code
/// exchange.
///
/// The connect screen finds it by [handle]. Approving it stores a one-time
/// code's hash; the token endpoint consumes it once.
abstract class AgentOAuthRequest
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  AgentOAuthRequest._({
    this.id,
    required this.handle,
    required this.clientId,
    required this.redirectUri,
    this.state,
    required this.codeChallenge,
    required this.scope,
    required this.resource,
    required this.createdAt,
    required this.expiresAt,
    this.userId,
    this.accessLevel,
    this.codeHash,
    this.codeExpiresAt,
    this.usedAt,
    this.deniedAt,
    this.grantId,
  });

  factory AgentOAuthRequest({
    _is.UuidValue? id,
    required String handle,
    required String clientId,
    required String redirectUri,
    String? state,
    required String codeChallenge,
    required String scope,
    required String resource,
    required DateTime createdAt,
    required DateTime expiresAt,
    _is.UuidValue? userId,
    _immzcuh0.AgentAccessLevel? accessLevel,
    String? codeHash,
    DateTime? codeExpiresAt,
    DateTime? usedAt,
    DateTime? deniedAt,
    _is.UuidValue? grantId,
  }) = _AgentOAuthRequestImpl;

  factory AgentOAuthRequest.fromJson(Map<String, dynamic> jsonSerialization) {
    return AgentOAuthRequest(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      handle: jsonSerialization['handle'] as String,
      clientId: jsonSerialization['clientId'] as String,
      redirectUri: jsonSerialization['redirectUri'] as String,
      state: jsonSerialization['state'] as String?,
      codeChallenge: jsonSerialization['codeChallenge'] as String,
      scope: jsonSerialization['scope'] as String,
      resource: jsonSerialization['resource'] as String,
      createdAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['createdAt'],
      ),
      expiresAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['expiresAt'],
      ),
      userId: jsonSerialization['userId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['userId']),
      accessLevel: jsonSerialization['accessLevel'] == null
          ? null
          : _immzcuh0.AgentAccessLevel.fromJson(
              (jsonSerialization['accessLevel'] as String),
            ),
      codeHash: jsonSerialization['codeHash'] as String?,
      codeExpiresAt: jsonSerialization['codeExpiresAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(
              jsonSerialization['codeExpiresAt'],
            ),
      usedAt: jsonSerialization['usedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['usedAt']),
      deniedAt: jsonSerialization['deniedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['deniedAt']),
      grantId: jsonSerialization['grantId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['grantId']),
    );
  }

  static final t = AgentOAuthRequestTable();

  static const db = AgentOAuthRequestRepository._();

  @override
  _is.UuidValue? id;

  /// Random handle the connect screen carries in its URL.
  String handle;

  String clientId;

  String redirectUri;

  /// The client's opaque state, echoed back on the redirect.
  String? state;

  /// S256 PKCE challenge.
  String codeChallenge;

  /// The scopes the client asked for, space separated.
  String scope;

  /// The MCP server URL the token is for (RFC 8707).
  String resource;

  DateTime createdAt;

  /// The person must approve before this time.
  DateTime expiresAt;

  /// The person who approved it.
  _is.UuidValue? userId;

  /// What the person granted.
  _immzcuh0.AgentAccessLevel? accessLevel;

  /// SHA-256 of the authorization code, once approved.
  String? codeHash;

  DateTime? codeExpiresAt;

  /// When the code was exchanged. A second exchange revokes the grant.
  DateTime? usedAt;

  DateTime? deniedAt;

  /// The grant the code produced.
  _is.UuidValue? grantId;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [AgentOAuthRequest]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  AgentOAuthRequest copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    String? handle,
    String? clientId,
    String? redirectUri,
    String? state,
    String? codeChallenge,
    String? scope,
    String? resource,
    DateTime? createdAt,
    DateTime? expiresAt,
    _is.UuidValue? userId = const _is.$UndefinedUuidValue(),
    _immzcuh0.AgentAccessLevel? accessLevel,
    String? codeHash,
    DateTime? codeExpiresAt = const _is.$UndefinedDateTime(),
    DateTime? usedAt = const _is.$UndefinedDateTime(),
    DateTime? deniedAt = const _is.$UndefinedDateTime(),
    _is.UuidValue? grantId = const _is.$UndefinedUuidValue(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AgentOAuthRequest',
      if (id != null) 'id': id?.toJson(),
      'handle': handle,
      'clientId': clientId,
      'redirectUri': redirectUri,
      if (state != null) 'state': state,
      'codeChallenge': codeChallenge,
      'scope': scope,
      'resource': resource,
      'createdAt': createdAt.toJson(),
      'expiresAt': expiresAt.toJson(),
      if (userId != null) 'userId': userId?.toJson(),
      if (accessLevel != null) 'accessLevel': accessLevel?.toJson(),
      if (codeHash != null) 'codeHash': codeHash,
      if (codeExpiresAt != null) 'codeExpiresAt': codeExpiresAt?.toJson(),
      if (usedAt != null) 'usedAt': usedAt?.toJson(),
      if (deniedAt != null) 'deniedAt': deniedAt?.toJson(),
      if (grantId != null) 'grantId': grantId?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {};
  }

  static AgentOAuthRequestInclude include() {
    return AgentOAuthRequestInclude._();
  }

  static AgentOAuthRequestIncludeList includeList({
    _is.WhereExpressionBuilder<AgentOAuthRequestTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthRequestTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthRequestTable>? orderByList,
    AgentOAuthRequestInclude? include,
  }) {
    return AgentOAuthRequestIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AgentOAuthRequest.t),
      orderByList: orderByList?.call(AgentOAuthRequest.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _AgentOAuthRequestImpl extends AgentOAuthRequest {
  _AgentOAuthRequestImpl({
    _is.UuidValue? id,
    required String handle,
    required String clientId,
    required String redirectUri,
    String? state,
    required String codeChallenge,
    required String scope,
    required String resource,
    required DateTime createdAt,
    required DateTime expiresAt,
    _is.UuidValue? userId,
    _immzcuh0.AgentAccessLevel? accessLevel,
    String? codeHash,
    DateTime? codeExpiresAt,
    DateTime? usedAt,
    DateTime? deniedAt,
    _is.UuidValue? grantId,
  }) : super._(
         id: id,
         handle: handle,
         clientId: clientId,
         redirectUri: redirectUri,
         state: state,
         codeChallenge: codeChallenge,
         scope: scope,
         resource: resource,
         createdAt: createdAt,
         expiresAt: expiresAt,
         userId: userId,
         accessLevel: accessLevel,
         codeHash: codeHash,
         codeExpiresAt: codeExpiresAt,
         usedAt: usedAt,
         deniedAt: deniedAt,
         grantId: grantId,
       );

  /// Returns a shallow copy of this [AgentOAuthRequest]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  AgentOAuthRequest copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    String? handle,
    String? clientId,
    String? redirectUri,
    Object? state = _Undefined,
    String? codeChallenge,
    String? scope,
    String? resource,
    DateTime? createdAt,
    DateTime? expiresAt,
    _is.UuidValue? userId = const _is.$UndefinedUuidValue(),
    Object? accessLevel = _Undefined,
    Object? codeHash = _Undefined,
    DateTime? codeExpiresAt = const _is.$UndefinedDateTime(),
    DateTime? usedAt = const _is.$UndefinedDateTime(),
    DateTime? deniedAt = const _is.$UndefinedDateTime(),
    _is.UuidValue? grantId = const _is.$UndefinedUuidValue(),
  }) {
    return AgentOAuthRequest(
      id: id is _is.UndefinedSentinel ? this.id : id,
      handle: handle ?? this.handle,
      clientId: clientId ?? this.clientId,
      redirectUri: redirectUri ?? this.redirectUri,
      state: state is String? ? state : this.state,
      codeChallenge: codeChallenge ?? this.codeChallenge,
      scope: scope ?? this.scope,
      resource: resource ?? this.resource,
      createdAt: createdAt ?? this.createdAt,
      expiresAt: expiresAt ?? this.expiresAt,
      userId: userId is _is.UndefinedSentinel ? this.userId : userId,
      accessLevel: accessLevel is _immzcuh0.AgentAccessLevel?
          ? accessLevel
          : this.accessLevel,
      codeHash: codeHash is String? ? codeHash : this.codeHash,
      codeExpiresAt: codeExpiresAt is _is.UndefinedSentinel
          ? this.codeExpiresAt
          : codeExpiresAt,
      usedAt: usedAt is _is.UndefinedSentinel ? this.usedAt : usedAt,
      deniedAt: deniedAt is _is.UndefinedSentinel ? this.deniedAt : deniedAt,
      grantId: grantId is _is.UndefinedSentinel ? this.grantId : grantId,
    );
  }
}

class AgentOAuthRequestUpdateTable
    extends _is.UpdateTable<AgentOAuthRequestTable> {
  AgentOAuthRequestUpdateTable(super.table);

  _is.ColumnValue<String, String> handle(String value) => _is.ColumnValue(
    table.handle,
    value,
  );

  _is.ColumnValue<String, String> clientId(String value) => _is.ColumnValue(
    table.clientId,
    value,
  );

  _is.ColumnValue<String, String> redirectUri(String value) => _is.ColumnValue(
    table.redirectUri,
    value,
  );

  _is.ColumnValue<String, String> state(String? value) => _is.ColumnValue(
    table.state,
    value,
  );

  _is.ColumnValue<String, String> codeChallenge(String value) =>
      _is.ColumnValue(
        table.codeChallenge,
        value,
      );

  _is.ColumnValue<String, String> scope(String value) => _is.ColumnValue(
    table.scope,
    value,
  );

  _is.ColumnValue<String, String> resource(String value) => _is.ColumnValue(
    table.resource,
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

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> userId(_is.UuidValue? value) =>
      _is.ColumnValue(
        table.userId,
        value,
      );

  _is.ColumnValue<_immzcuh0.AgentAccessLevel, _immzcuh0.AgentAccessLevel>
  accessLevel(_immzcuh0.AgentAccessLevel? value) => _is.ColumnValue(
    table.accessLevel,
    value,
  );

  _is.ColumnValue<String, String> codeHash(String? value) => _is.ColumnValue(
    table.codeHash,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> codeExpiresAt(DateTime? value) =>
      _is.ColumnValue(
        table.codeExpiresAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> usedAt(DateTime? value) =>
      _is.ColumnValue(
        table.usedAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> deniedAt(DateTime? value) =>
      _is.ColumnValue(
        table.deniedAt,
        value,
      );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> grantId(_is.UuidValue? value) =>
      _is.ColumnValue(
        table.grantId,
        value,
      );
}

class AgentOAuthRequestTable extends _is.Table<_is.UuidValue?> {
  AgentOAuthRequestTable({super.tableRelation})
    : super(tableName: 'agent_oauth_request') {
    updateTable = AgentOAuthRequestUpdateTable(this);
    handle = _is.ColumnString(
      'handle',
      this,
    );
    clientId = _is.ColumnString(
      'clientId',
      this,
    );
    redirectUri = _is.ColumnString(
      'redirectUri',
      this,
    );
    state = _is.ColumnString(
      'state',
      this,
    );
    codeChallenge = _is.ColumnString(
      'codeChallenge',
      this,
    );
    scope = _is.ColumnString(
      'scope',
      this,
    );
    resource = _is.ColumnString(
      'resource',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
    );
    expiresAt = _is.ColumnDateTime(
      'expiresAt',
      this,
    );
    userId = _is.ColumnUuid(
      'userId',
      this,
    );
    accessLevel = _is.ColumnEnum(
      'accessLevel',
      this,
      _is.EnumSerialization.byName,
    );
    codeHash = _is.ColumnString(
      'codeHash',
      this,
    );
    codeExpiresAt = _is.ColumnDateTime(
      'codeExpiresAt',
      this,
    );
    usedAt = _is.ColumnDateTime(
      'usedAt',
      this,
    );
    deniedAt = _is.ColumnDateTime(
      'deniedAt',
      this,
    );
    grantId = _is.ColumnUuid(
      'grantId',
      this,
    );
  }

  late final AgentOAuthRequestUpdateTable updateTable;

  /// Random handle the connect screen carries in its URL.
  late final _is.ColumnString handle;

  late final _is.ColumnString clientId;

  late final _is.ColumnString redirectUri;

  /// The client's opaque state, echoed back on the redirect.
  late final _is.ColumnString state;

  /// S256 PKCE challenge.
  late final _is.ColumnString codeChallenge;

  /// The scopes the client asked for, space separated.
  late final _is.ColumnString scope;

  /// The MCP server URL the token is for (RFC 8707).
  late final _is.ColumnString resource;

  late final _is.ColumnDateTime createdAt;

  /// The person must approve before this time.
  late final _is.ColumnDateTime expiresAt;

  /// The person who approved it.
  late final _is.ColumnUuid userId;

  /// What the person granted.
  late final _is.ColumnEnum<_immzcuh0.AgentAccessLevel> accessLevel;

  /// SHA-256 of the authorization code, once approved.
  late final _is.ColumnString codeHash;

  late final _is.ColumnDateTime codeExpiresAt;

  /// When the code was exchanged. A second exchange revokes the grant.
  late final _is.ColumnDateTime usedAt;

  late final _is.ColumnDateTime deniedAt;

  /// The grant the code produced.
  late final _is.ColumnUuid grantId;

  @override
  List<_is.Column> get columns => [
    id,
    handle,
    clientId,
    redirectUri,
    state,
    codeChallenge,
    scope,
    resource,
    createdAt,
    expiresAt,
    userId,
    accessLevel,
    codeHash,
    codeExpiresAt,
    usedAt,
    deniedAt,
    grantId,
  ];
}

class AgentOAuthRequestInclude extends _is.IncludeObject {
  AgentOAuthRequestInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => AgentOAuthRequest.t;
}

class AgentOAuthRequestIncludeList extends _is.IncludeList {
  AgentOAuthRequestIncludeList._({
    _is.WhereExpressionBuilder<AgentOAuthRequestTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(AgentOAuthRequest.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => AgentOAuthRequest.t;
}

class AgentOAuthRequestRepository {
  const AgentOAuthRequestRepository._();

  /// Returns a list of [AgentOAuthRequest]s matching the given query parameters.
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
  Future<List<AgentOAuthRequest>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthRequestTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthRequestTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthRequestTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<AgentOAuthRequest>(
      where: where?.call(AgentOAuthRequest.t),
      orderBy: orderBy?.call(AgentOAuthRequest.t),
      orderByList: orderByList?.call(AgentOAuthRequest.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [AgentOAuthRequest]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `AgentOAuthRequest.t`.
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
  _ida.Stream<List<AgentOAuthRequest>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthRequestTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthRequestTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthRequestTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<AgentOAuthRequest>(
      where: where?.call(AgentOAuthRequest.t),
      orderBy: orderBy?.call(AgentOAuthRequest.t),
      orderByList: orderByList?.call(AgentOAuthRequest.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [AgentOAuthRequest] matching the given query parameters.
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
  Future<AgentOAuthRequest?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthRequestTable>? where,
    int? offset,
    _is.OrderByBuilder<AgentOAuthRequestTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthRequestTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<AgentOAuthRequest>(
      where: where?.call(AgentOAuthRequest.t),
      orderBy: orderBy?.call(AgentOAuthRequest.t),
      orderByList: orderByList?.call(AgentOAuthRequest.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [AgentOAuthRequest] by its [id] or null if no such row exists.
  Future<AgentOAuthRequest?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<AgentOAuthRequest>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [AgentOAuthRequest]s in the list and returns the inserted rows.
  ///
  /// The returned [AgentOAuthRequest]s will have their `id` fields set.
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
  Future<List<AgentOAuthRequest>> insert(
    _is.DatabaseSession session,
    List<AgentOAuthRequest> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<AgentOAuthRequest>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [AgentOAuthRequest] and returns the inserted row.
  ///
  /// The returned [AgentOAuthRequest] will have its `id` field set.
  Future<AgentOAuthRequest> insertRow(
    _is.DatabaseSession session,
    AgentOAuthRequest row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<AgentOAuthRequest>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [AgentOAuthRequest]s in the list and returns the resulting rows.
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
  /// The returned [AgentOAuthRequest]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentOAuthRequest>> upsert(
    _is.DatabaseSession session,
    List<AgentOAuthRequest> rows, {
    required _is.ColumnSelections<AgentOAuthRequestTable> conflictColumns,
    _is.ColumnSelections<AgentOAuthRequestTable>? updateColumns,
    _is.WhereExpressionBuilder<AgentOAuthRequestTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<AgentOAuthRequest>(
      rows,
      conflictColumns: conflictColumns(AgentOAuthRequest.t),
      updateColumns: updateColumns?.call(AgentOAuthRequest.t),
      updateWhere: updateWhere?.call(AgentOAuthRequest.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [AgentOAuthRequest] and returns the resulting row.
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
  /// The returned [AgentOAuthRequest] will have its `id` field set.
  Future<AgentOAuthRequest?> upsertRow(
    _is.DatabaseSession session,
    AgentOAuthRequest row, {
    required _is.ColumnSelections<AgentOAuthRequestTable> conflictColumns,
    _is.ColumnSelections<AgentOAuthRequestTable>? updateColumns,
    _is.WhereExpressionBuilder<AgentOAuthRequestTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<AgentOAuthRequest>(
      row,
      conflictColumns: conflictColumns(AgentOAuthRequest.t),
      updateColumns: updateColumns?.call(AgentOAuthRequest.t),
      updateWhere: updateWhere?.call(AgentOAuthRequest.t),
      transaction: transaction,
    );
  }

  /// Updates all [AgentOAuthRequest]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentOAuthRequest>> update(
    _is.DatabaseSession session,
    List<AgentOAuthRequest> rows, {
    _is.ColumnSelections<AgentOAuthRequestTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<AgentOAuthRequest>(
      rows,
      columns: columns?.call(AgentOAuthRequest.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [AgentOAuthRequest]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<AgentOAuthRequest> updateRow(
    _is.DatabaseSession session,
    AgentOAuthRequest row, {
    _is.ColumnSelections<AgentOAuthRequestTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<AgentOAuthRequest>(
      row,
      columns: columns?.call(AgentOAuthRequest.t),
      transaction: transaction,
    );
  }

  /// Updates a single [AgentOAuthRequest] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<AgentOAuthRequest?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<AgentOAuthRequestUpdateTable>
    columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<AgentOAuthRequest>(
      id,
      columnValues: columnValues(AgentOAuthRequest.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [AgentOAuthRequest]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AgentOAuthRequest>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<AgentOAuthRequestUpdateTable>
    columnValues,
    required _is.WhereExpressionBuilder<AgentOAuthRequestTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AgentOAuthRequestTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthRequestTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<AgentOAuthRequest>(
      columnValues: columnValues(AgentOAuthRequest.t.updateTable),
      where: where(AgentOAuthRequest.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AgentOAuthRequest.t),
      orderByList: orderByList?.call(AgentOAuthRequest.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [AgentOAuthRequest]s in the list and returns the deleted rows.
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
  Future<List<AgentOAuthRequest>> delete(
    _is.DatabaseSession session,
    List<AgentOAuthRequest> rows, {
    _is.OrderByBuilder<AgentOAuthRequestTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthRequestTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<AgentOAuthRequest>(
      rows,
      orderBy: orderBy?.call(AgentOAuthRequest.t),
      orderByList: orderByList?.call(AgentOAuthRequest.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [AgentOAuthRequest].
  Future<AgentOAuthRequest> deleteRow(
    _is.DatabaseSession session,
    AgentOAuthRequest row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<AgentOAuthRequest>(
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
  Future<List<AgentOAuthRequest>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AgentOAuthRequestTable> where,
    _is.OrderByBuilder<AgentOAuthRequestTable>? orderBy,
    _is.OrderByListBuilder<AgentOAuthRequestTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<AgentOAuthRequest>(
      where: where(AgentOAuthRequest.t),
      orderBy: orderBy?.call(AgentOAuthRequest.t),
      orderByList: orderByList?.call(AgentOAuthRequest.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AgentOAuthRequestTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<AgentOAuthRequest>(
      where: where?.call(AgentOAuthRequest.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [AgentOAuthRequest] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AgentOAuthRequestTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<AgentOAuthRequest>(
      where: where(AgentOAuthRequest.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
