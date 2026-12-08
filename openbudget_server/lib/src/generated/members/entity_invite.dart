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

import '../members/entity_role.dart' as _i6ctpaku;

/// An invitation to join an entity with a role.
///
/// The link carries a random token; only its SHA-256 hash is stored. An
/// invite is single use and expires after seven days. When it names an email,
/// only an account signed in with that email can accept it.
abstract class EntityInvite
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  EntityInvite._({
    this.id,
    required this.entityId,
    this.email,
    required this.role,
    required this.tokenHash,
    this.invitedById,
    required this.expiresAt,
    this.acceptedAt,
    this.acceptedById,
    this.revokedAt,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory EntityInvite({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    String? email,
    required _i6ctpaku.EntityRole role,
    required String tokenHash,
    _is.UuidValue? invitedById,
    required DateTime expiresAt,
    DateTime? acceptedAt,
    _is.UuidValue? acceptedById,
    DateTime? revokedAt,
    DateTime? createdAt,
  }) = _EntityInviteImpl;

  factory EntityInvite.fromJson(Map<String, dynamic> jsonSerialization) {
    return EntityInvite(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      email: jsonSerialization['email'] as String?,
      role: _i6ctpaku.EntityRole.fromJson(
        (jsonSerialization['role'] as String),
      ),
      tokenHash: jsonSerialization['tokenHash'] as String,
      invitedById: jsonSerialization['invitedById'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(
              jsonSerialization['invitedById'],
            ),
      expiresAt: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['expiresAt'],
      ),
      acceptedAt: jsonSerialization['acceptedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['acceptedAt']),
      acceptedById: jsonSerialization['acceptedById'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(
              jsonSerialization['acceptedById'],
            ),
      revokedAt: jsonSerialization['revokedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['revokedAt']),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  static final t = EntityInviteTable();

  static const db = EntityInviteRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  /// Lower-case email the invite is for, or null for a link anyone signed in
  /// can accept once.
  String? email;

  /// Never `owner`.
  _i6ctpaku.EntityRole role;

  /// Lower-case hex SHA-256 of the token in the link.
  String tokenHash;

  _is.UuidValue? invitedById;

  DateTime expiresAt;

  DateTime? acceptedAt;

  _is.UuidValue? acceptedById;

  DateTime? revokedAt;

  DateTime createdAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [EntityInvite]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  EntityInvite copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    String? email,
    _i6ctpaku.EntityRole? role,
    String? tokenHash,
    _is.UuidValue? invitedById = const _is.$UndefinedUuidValue(),
    DateTime? expiresAt,
    DateTime? acceptedAt = const _is.$UndefinedDateTime(),
    _is.UuidValue? acceptedById = const _is.$UndefinedUuidValue(),
    DateTime? revokedAt = const _is.$UndefinedDateTime(),
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'EntityInvite',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      if (email != null) 'email': email,
      'role': role.toJson(),
      'tokenHash': tokenHash,
      if (invitedById != null) 'invitedById': invitedById?.toJson(),
      'expiresAt': expiresAt.toJson(),
      if (acceptedAt != null) 'acceptedAt': acceptedAt?.toJson(),
      if (acceptedById != null) 'acceptedById': acceptedById?.toJson(),
      if (revokedAt != null) 'revokedAt': revokedAt?.toJson(),
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {};
  }

  static EntityInviteInclude include() {
    return EntityInviteInclude._();
  }

  static EntityInviteIncludeList includeList({
    _is.WhereExpressionBuilder<EntityInviteTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<EntityInviteTable>? orderBy,
    _is.OrderByListBuilder<EntityInviteTable>? orderByList,
    EntityInviteInclude? include,
  }) {
    return EntityInviteIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(EntityInvite.t),
      orderByList: orderByList?.call(EntityInvite.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _EntityInviteImpl extends EntityInvite {
  _EntityInviteImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    String? email,
    required _i6ctpaku.EntityRole role,
    required String tokenHash,
    _is.UuidValue? invitedById,
    required DateTime expiresAt,
    DateTime? acceptedAt,
    _is.UuidValue? acceptedById,
    DateTime? revokedAt,
    DateTime? createdAt,
  }) : super._(
         id: id,
         entityId: entityId,
         email: email,
         role: role,
         tokenHash: tokenHash,
         invitedById: invitedById,
         expiresAt: expiresAt,
         acceptedAt: acceptedAt,
         acceptedById: acceptedById,
         revokedAt: revokedAt,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [EntityInvite]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  EntityInvite copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    Object? email = _Undefined,
    _i6ctpaku.EntityRole? role,
    String? tokenHash,
    _is.UuidValue? invitedById = const _is.$UndefinedUuidValue(),
    DateTime? expiresAt,
    DateTime? acceptedAt = const _is.$UndefinedDateTime(),
    _is.UuidValue? acceptedById = const _is.$UndefinedUuidValue(),
    DateTime? revokedAt = const _is.$UndefinedDateTime(),
    DateTime? createdAt,
  }) {
    return EntityInvite(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      email: email is String? ? email : this.email,
      role: role ?? this.role,
      tokenHash: tokenHash ?? this.tokenHash,
      invitedById: invitedById is _is.UndefinedSentinel
          ? this.invitedById
          : invitedById,
      expiresAt: expiresAt ?? this.expiresAt,
      acceptedAt: acceptedAt is _is.UndefinedSentinel
          ? this.acceptedAt
          : acceptedAt,
      acceptedById: acceptedById is _is.UndefinedSentinel
          ? this.acceptedById
          : acceptedById,
      revokedAt: revokedAt is _is.UndefinedSentinel
          ? this.revokedAt
          : revokedAt,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}

class EntityInviteUpdateTable extends _is.UpdateTable<EntityInviteTable> {
  EntityInviteUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<String, String> email(String? value) => _is.ColumnValue(
    table.email,
    value,
  );

  _is.ColumnValue<_i6ctpaku.EntityRole, _i6ctpaku.EntityRole> role(
    _i6ctpaku.EntityRole value,
  ) => _is.ColumnValue(
    table.role,
    value,
  );

  _is.ColumnValue<String, String> tokenHash(String value) => _is.ColumnValue(
    table.tokenHash,
    value,
  );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> invitedById(
    _is.UuidValue? value,
  ) => _is.ColumnValue(
    table.invitedById,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> expiresAt(DateTime value) =>
      _is.ColumnValue(
        table.expiresAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> acceptedAt(DateTime? value) =>
      _is.ColumnValue(
        table.acceptedAt,
        value,
      );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> acceptedById(
    _is.UuidValue? value,
  ) => _is.ColumnValue(
    table.acceptedById,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> revokedAt(DateTime? value) =>
      _is.ColumnValue(
        table.revokedAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );
}

class EntityInviteTable extends _is.Table<_is.UuidValue?> {
  EntityInviteTable({super.tableRelation}) : super(tableName: 'entity_invite') {
    updateTable = EntityInviteUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    email = _is.ColumnString(
      'email',
      this,
    );
    role = _is.ColumnEnum(
      'role',
      this,
      _is.EnumSerialization.byName,
    );
    tokenHash = _is.ColumnString(
      'tokenHash',
      this,
    );
    invitedById = _is.ColumnUuid(
      'invitedById',
      this,
    );
    expiresAt = _is.ColumnDateTime(
      'expiresAt',
      this,
    );
    acceptedAt = _is.ColumnDateTime(
      'acceptedAt',
      this,
    );
    acceptedById = _is.ColumnUuid(
      'acceptedById',
      this,
    );
    revokedAt = _is.ColumnDateTime(
      'revokedAt',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
  }

  late final EntityInviteUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  /// Lower-case email the invite is for, or null for a link anyone signed in
  /// can accept once.
  late final _is.ColumnString email;

  /// Never `owner`.
  late final _is.ColumnEnum<_i6ctpaku.EntityRole> role;

  /// Lower-case hex SHA-256 of the token in the link.
  late final _is.ColumnString tokenHash;

  late final _is.ColumnUuid invitedById;

  late final _is.ColumnDateTime expiresAt;

  late final _is.ColumnDateTime acceptedAt;

  late final _is.ColumnUuid acceptedById;

  late final _is.ColumnDateTime revokedAt;

  late final _is.ColumnDateTime createdAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    email,
    role,
    tokenHash,
    invitedById,
    expiresAt,
    acceptedAt,
    acceptedById,
    revokedAt,
    createdAt,
  ];
}

class EntityInviteInclude extends _is.IncludeObject {
  EntityInviteInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => EntityInvite.t;
}

class EntityInviteIncludeList extends _is.IncludeList {
  EntityInviteIncludeList._({
    _is.WhereExpressionBuilder<EntityInviteTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(EntityInvite.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => EntityInvite.t;
}

class EntityInviteRepository {
  const EntityInviteRepository._();

  /// Returns a list of [EntityInvite]s matching the given query parameters.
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
  Future<List<EntityInvite>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<EntityInviteTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<EntityInviteTable>? orderBy,
    _is.OrderByListBuilder<EntityInviteTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<EntityInvite>(
      where: where?.call(EntityInvite.t),
      orderBy: orderBy?.call(EntityInvite.t),
      orderByList: orderByList?.call(EntityInvite.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [EntityInvite]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `EntityInvite.t`.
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
  _ida.Stream<List<EntityInvite>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<EntityInviteTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<EntityInviteTable>? orderBy,
    _is.OrderByListBuilder<EntityInviteTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<EntityInvite>(
      where: where?.call(EntityInvite.t),
      orderBy: orderBy?.call(EntityInvite.t),
      orderByList: orderByList?.call(EntityInvite.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [EntityInvite] matching the given query parameters.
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
  Future<EntityInvite?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<EntityInviteTable>? where,
    int? offset,
    _is.OrderByBuilder<EntityInviteTable>? orderBy,
    _is.OrderByListBuilder<EntityInviteTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<EntityInvite>(
      where: where?.call(EntityInvite.t),
      orderBy: orderBy?.call(EntityInvite.t),
      orderByList: orderByList?.call(EntityInvite.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [EntityInvite] by its [id] or null if no such row exists.
  Future<EntityInvite?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<EntityInvite>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [EntityInvite]s in the list and returns the inserted rows.
  ///
  /// The returned [EntityInvite]s will have their `id` fields set.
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
  Future<List<EntityInvite>> insert(
    _is.DatabaseSession session,
    List<EntityInvite> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<EntityInvite>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [EntityInvite] and returns the inserted row.
  ///
  /// The returned [EntityInvite] will have its `id` field set.
  Future<EntityInvite> insertRow(
    _is.DatabaseSession session,
    EntityInvite row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<EntityInvite>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [EntityInvite]s in the list and returns the resulting rows.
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
  /// The returned [EntityInvite]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<EntityInvite>> upsert(
    _is.DatabaseSession session,
    List<EntityInvite> rows, {
    required _is.ColumnSelections<EntityInviteTable> conflictColumns,
    _is.ColumnSelections<EntityInviteTable>? updateColumns,
    _is.WhereExpressionBuilder<EntityInviteTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<EntityInvite>(
      rows,
      conflictColumns: conflictColumns(EntityInvite.t),
      updateColumns: updateColumns?.call(EntityInvite.t),
      updateWhere: updateWhere?.call(EntityInvite.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [EntityInvite] and returns the resulting row.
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
  /// The returned [EntityInvite] will have its `id` field set.
  Future<EntityInvite?> upsertRow(
    _is.DatabaseSession session,
    EntityInvite row, {
    required _is.ColumnSelections<EntityInviteTable> conflictColumns,
    _is.ColumnSelections<EntityInviteTable>? updateColumns,
    _is.WhereExpressionBuilder<EntityInviteTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<EntityInvite>(
      row,
      conflictColumns: conflictColumns(EntityInvite.t),
      updateColumns: updateColumns?.call(EntityInvite.t),
      updateWhere: updateWhere?.call(EntityInvite.t),
      transaction: transaction,
    );
  }

  /// Updates all [EntityInvite]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<EntityInvite>> update(
    _is.DatabaseSession session,
    List<EntityInvite> rows, {
    _is.ColumnSelections<EntityInviteTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<EntityInvite>(
      rows,
      columns: columns?.call(EntityInvite.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [EntityInvite]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<EntityInvite> updateRow(
    _is.DatabaseSession session,
    EntityInvite row, {
    _is.ColumnSelections<EntityInviteTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<EntityInvite>(
      row,
      columns: columns?.call(EntityInvite.t),
      transaction: transaction,
    );
  }

  /// Updates a single [EntityInvite] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<EntityInvite?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<EntityInviteUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<EntityInvite>(
      id,
      columnValues: columnValues(EntityInvite.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [EntityInvite]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<EntityInvite>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<EntityInviteUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<EntityInviteTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<EntityInviteTable>? orderBy,
    _is.OrderByListBuilder<EntityInviteTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<EntityInvite>(
      columnValues: columnValues(EntityInvite.t.updateTable),
      where: where(EntityInvite.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(EntityInvite.t),
      orderByList: orderByList?.call(EntityInvite.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [EntityInvite]s in the list and returns the deleted rows.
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
  Future<List<EntityInvite>> delete(
    _is.DatabaseSession session,
    List<EntityInvite> rows, {
    _is.OrderByBuilder<EntityInviteTable>? orderBy,
    _is.OrderByListBuilder<EntityInviteTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<EntityInvite>(
      rows,
      orderBy: orderBy?.call(EntityInvite.t),
      orderByList: orderByList?.call(EntityInvite.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [EntityInvite].
  Future<EntityInvite> deleteRow(
    _is.DatabaseSession session,
    EntityInvite row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<EntityInvite>(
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
  Future<List<EntityInvite>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<EntityInviteTable> where,
    _is.OrderByBuilder<EntityInviteTable>? orderBy,
    _is.OrderByListBuilder<EntityInviteTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<EntityInvite>(
      where: where(EntityInvite.t),
      orderBy: orderBy?.call(EntityInvite.t),
      orderByList: orderByList?.call(EntityInvite.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<EntityInviteTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<EntityInvite>(
      where: where?.call(EntityInvite.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [EntityInvite] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<EntityInviteTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<EntityInvite>(
      where: where(EntityInvite.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
