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

/// A person other than the owner who belongs to an entity, with a role.
abstract class EntityMember
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  EntityMember._({
    this.id,
    required this.entityId,
    required this.userId,
    required this.role,
    this.invitedById,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory EntityMember({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required _is.UuidValue userId,
    required _i6ctpaku.EntityRole role,
    _is.UuidValue? invitedById,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _EntityMemberImpl;

  factory EntityMember.fromJson(Map<String, dynamic> jsonSerialization) {
    return EntityMember(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      userId: _is.UuidValueJsonExtension.fromJson(jsonSerialization['userId']),
      role: _i6ctpaku.EntityRole.fromJson(
        (jsonSerialization['role'] as String),
      ),
      invitedById: jsonSerialization['invitedById'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(
              jsonSerialization['invitedById'],
            ),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  static final t = EntityMemberTable();

  static const db = EntityMemberRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  _is.UuidValue userId;

  /// Never `owner`: the owner is `entity.ownerId`.
  _i6ctpaku.EntityRole role;

  /// Who invited them, kept for the people list.
  _is.UuidValue? invitedById;

  DateTime createdAt;

  DateTime updatedAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [EntityMember]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  EntityMember copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? userId,
    _i6ctpaku.EntityRole? role,
    _is.UuidValue? invitedById = const _is.$UndefinedUuidValue(),
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'EntityMember',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'userId': userId.toJson(),
      'role': role.toJson(),
      if (invitedById != null) 'invitedById': invitedById?.toJson(),
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'EntityMember',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'userId': userId.toJson(),
      'role': role.toJson(),
      if (invitedById != null) 'invitedById': invitedById?.toJson(),
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  static EntityMemberInclude include() {
    return EntityMemberInclude._();
  }

  static EntityMemberIncludeList includeList({
    _is.WhereExpressionBuilder<EntityMemberTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<EntityMemberTable>? orderBy,
    _is.OrderByListBuilder<EntityMemberTable>? orderByList,
    EntityMemberInclude? include,
  }) {
    return EntityMemberIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(EntityMember.t),
      orderByList: orderByList?.call(EntityMember.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _EntityMemberImpl extends EntityMember {
  _EntityMemberImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required _is.UuidValue userId,
    required _i6ctpaku.EntityRole role,
    _is.UuidValue? invitedById,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         userId: userId,
         role: role,
         invitedById: invitedById,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [EntityMember]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  EntityMember copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? userId,
    _i6ctpaku.EntityRole? role,
    _is.UuidValue? invitedById = const _is.$UndefinedUuidValue(),
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return EntityMember(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      userId: userId ?? this.userId,
      role: role ?? this.role,
      invitedById: invitedById is _is.UndefinedSentinel
          ? this.invitedById
          : invitedById,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}

class EntityMemberUpdateTable extends _is.UpdateTable<EntityMemberTable> {
  EntityMemberUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> userId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.userId,
        value,
      );

  _is.ColumnValue<_i6ctpaku.EntityRole, _i6ctpaku.EntityRole> role(
    _i6ctpaku.EntityRole value,
  ) => _is.ColumnValue(
    table.role,
    value,
  );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> invitedById(
    _is.UuidValue? value,
  ) => _is.ColumnValue(
    table.invitedById,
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

class EntityMemberTable extends _is.Table<_is.UuidValue?> {
  EntityMemberTable({super.tableRelation}) : super(tableName: 'entity_member') {
    updateTable = EntityMemberUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    userId = _is.ColumnUuid(
      'userId',
      this,
    );
    role = _is.ColumnEnum(
      'role',
      this,
      _is.EnumSerialization.byName,
    );
    invitedById = _is.ColumnUuid(
      'invitedById',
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

  late final EntityMemberUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  late final _is.ColumnUuid userId;

  /// Never `owner`: the owner is `entity.ownerId`.
  late final _is.ColumnEnum<_i6ctpaku.EntityRole> role;

  /// Who invited them, kept for the people list.
  late final _is.ColumnUuid invitedById;

  late final _is.ColumnDateTime createdAt;

  late final _is.ColumnDateTime updatedAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    userId,
    role,
    invitedById,
    createdAt,
    updatedAt,
  ];
}

class EntityMemberInclude extends _is.IncludeObject {
  EntityMemberInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => EntityMember.t;
}

class EntityMemberIncludeList extends _is.IncludeList {
  EntityMemberIncludeList._({
    _is.WhereExpressionBuilder<EntityMemberTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(EntityMember.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => EntityMember.t;
}

class EntityMemberRepository {
  const EntityMemberRepository._();

  /// Returns a list of [EntityMember]s matching the given query parameters.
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
  Future<List<EntityMember>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<EntityMemberTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<EntityMemberTable>? orderBy,
    _is.OrderByListBuilder<EntityMemberTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<EntityMember>(
      where: where?.call(EntityMember.t),
      orderBy: orderBy?.call(EntityMember.t),
      orderByList: orderByList?.call(EntityMember.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [EntityMember]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `EntityMember.t`.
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
  _ida.Stream<List<EntityMember>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<EntityMemberTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<EntityMemberTable>? orderBy,
    _is.OrderByListBuilder<EntityMemberTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<EntityMember>(
      where: where?.call(EntityMember.t),
      orderBy: orderBy?.call(EntityMember.t),
      orderByList: orderByList?.call(EntityMember.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [EntityMember] matching the given query parameters.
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
  Future<EntityMember?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<EntityMemberTable>? where,
    int? offset,
    _is.OrderByBuilder<EntityMemberTable>? orderBy,
    _is.OrderByListBuilder<EntityMemberTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<EntityMember>(
      where: where?.call(EntityMember.t),
      orderBy: orderBy?.call(EntityMember.t),
      orderByList: orderByList?.call(EntityMember.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [EntityMember] by its [id] or null if no such row exists.
  Future<EntityMember?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<EntityMember>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [EntityMember]s in the list and returns the inserted rows.
  ///
  /// The returned [EntityMember]s will have their `id` fields set.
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
  Future<List<EntityMember>> insert(
    _is.DatabaseSession session,
    List<EntityMember> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<EntityMember>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [EntityMember] and returns the inserted row.
  ///
  /// The returned [EntityMember] will have its `id` field set.
  Future<EntityMember> insertRow(
    _is.DatabaseSession session,
    EntityMember row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<EntityMember>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [EntityMember]s in the list and returns the resulting rows.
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
  /// The returned [EntityMember]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<EntityMember>> upsert(
    _is.DatabaseSession session,
    List<EntityMember> rows, {
    required _is.ColumnSelections<EntityMemberTable> conflictColumns,
    _is.ColumnSelections<EntityMemberTable>? updateColumns,
    _is.WhereExpressionBuilder<EntityMemberTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<EntityMember>(
      rows,
      conflictColumns: conflictColumns(EntityMember.t),
      updateColumns: updateColumns?.call(EntityMember.t),
      updateWhere: updateWhere?.call(EntityMember.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [EntityMember] and returns the resulting row.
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
  /// The returned [EntityMember] will have its `id` field set.
  Future<EntityMember?> upsertRow(
    _is.DatabaseSession session,
    EntityMember row, {
    required _is.ColumnSelections<EntityMemberTable> conflictColumns,
    _is.ColumnSelections<EntityMemberTable>? updateColumns,
    _is.WhereExpressionBuilder<EntityMemberTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<EntityMember>(
      row,
      conflictColumns: conflictColumns(EntityMember.t),
      updateColumns: updateColumns?.call(EntityMember.t),
      updateWhere: updateWhere?.call(EntityMember.t),
      transaction: transaction,
    );
  }

  /// Updates all [EntityMember]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<EntityMember>> update(
    _is.DatabaseSession session,
    List<EntityMember> rows, {
    _is.ColumnSelections<EntityMemberTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<EntityMember>(
      rows,
      columns: columns?.call(EntityMember.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [EntityMember]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<EntityMember> updateRow(
    _is.DatabaseSession session,
    EntityMember row, {
    _is.ColumnSelections<EntityMemberTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<EntityMember>(
      row,
      columns: columns?.call(EntityMember.t),
      transaction: transaction,
    );
  }

  /// Updates a single [EntityMember] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<EntityMember?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<EntityMemberUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<EntityMember>(
      id,
      columnValues: columnValues(EntityMember.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [EntityMember]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<EntityMember>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<EntityMemberUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<EntityMemberTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<EntityMemberTable>? orderBy,
    _is.OrderByListBuilder<EntityMemberTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<EntityMember>(
      columnValues: columnValues(EntityMember.t.updateTable),
      where: where(EntityMember.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(EntityMember.t),
      orderByList: orderByList?.call(EntityMember.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [EntityMember]s in the list and returns the deleted rows.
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
  Future<List<EntityMember>> delete(
    _is.DatabaseSession session,
    List<EntityMember> rows, {
    _is.OrderByBuilder<EntityMemberTable>? orderBy,
    _is.OrderByListBuilder<EntityMemberTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<EntityMember>(
      rows,
      orderBy: orderBy?.call(EntityMember.t),
      orderByList: orderByList?.call(EntityMember.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [EntityMember].
  Future<EntityMember> deleteRow(
    _is.DatabaseSession session,
    EntityMember row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<EntityMember>(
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
  Future<List<EntityMember>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<EntityMemberTable> where,
    _is.OrderByBuilder<EntityMemberTable>? orderBy,
    _is.OrderByListBuilder<EntityMemberTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<EntityMember>(
      where: where(EntityMember.t),
      orderBy: orderBy?.call(EntityMember.t),
      orderByList: orderByList?.call(EntityMember.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<EntityMemberTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<EntityMember>(
      where: where?.call(EntityMember.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [EntityMember] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<EntityMemberTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<EntityMember>(
      where: where(EntityMember.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
