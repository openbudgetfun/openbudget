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

import '../data_import/data_import_progress.dart' as _iznmoc74;
import '../data_import/data_import_source.dart' as _i5xqhetd;
import '../data_import/data_import_status.dart' as _ixat69rg;
import '../data_import/data_import_summary.dart' as _iigwczsl;

/// One import of another app's data into an entity, from its first file to
/// the last record written.
abstract class DataImport
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  DataImport._({
    this.id,
    required this.entityId,
    required this.userId,
    required this.source,
    required this.status,
    required this.fileNames,
    this.summary,
    this.progress,
    this.error,
    DateTime? createdAt,
    DateTime? updatedAt,
    this.appliedAt,
  }) : createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory DataImport({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required _is.UuidValue userId,
    required _i5xqhetd.DataImportSource source,
    required _ixat69rg.DataImportStatus status,
    required List<String> fileNames,
    _iigwczsl.DataImportSummary? summary,
    _iznmoc74.DataImportProgress? progress,
    String? error,
    DateTime? createdAt,
    DateTime? updatedAt,
    DateTime? appliedAt,
  }) = _DataImportImpl;

  factory DataImport.fromJson(Map<String, dynamic> jsonSerialization) {
    return DataImport(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      userId: _is.UuidValueJsonExtension.fromJson(jsonSerialization['userId']),
      source: _i5xqhetd.DataImportSource.fromJson(
        (jsonSerialization['source'] as String),
      ),
      status: _ixat69rg.DataImportStatus.fromJson(
        (jsonSerialization['status'] as String),
      ),
      fileNames: _is0sbm8r.Protocol().deserialize<List<String>>(
        jsonSerialization['fileNames'],
      ),
      summary: jsonSerialization['summary'] == null
          ? null
          : _is0sbm8r.Protocol().deserialize<_iigwczsl.DataImportSummary>(
              jsonSerialization['summary'],
            ),
      progress: jsonSerialization['progress'] == null
          ? null
          : _is0sbm8r.Protocol().deserialize<_iznmoc74.DataImportProgress>(
              jsonSerialization['progress'],
            ),
      error: jsonSerialization['error'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
      appliedAt: jsonSerialization['appliedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['appliedAt']),
    );
  }

  static final t = DataImportTable();

  static const db = DataImportRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  /// The signed-in user who started it.
  _is.UuidValue userId;

  _i5xqhetd.DataImportSource source;

  _ixat69rg.DataImportStatus status;

  /// File names as added, for the history list. Empty for the YNAB API.
  List<String> fileNames;

  /// What the preview found; null until previewed.
  _iigwczsl.DataImportSummary? summary;

  /// What applying has done; null until applying starts.
  _iznmoc74.DataImportProgress? progress;

  /// Why the last step failed.
  String? error;

  DateTime createdAt;

  DateTime updatedAt;

  DateTime? appliedAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [DataImport]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  DataImport copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? userId,
    _i5xqhetd.DataImportSource? source,
    _ixat69rg.DataImportStatus? status,
    List<String>? fileNames,
    _iigwczsl.DataImportSummary? summary = const _UndefinedDataImport$summary(),
    _iznmoc74.DataImportProgress? progress =
        const _UndefinedDataImport$progress(),
    String? error,
    DateTime? createdAt,
    DateTime? updatedAt,
    DateTime? appliedAt = const _is.$UndefinedDateTime(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DataImport',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'userId': userId.toJson(),
      'source': source.toJson(),
      'status': status.toJson(),
      'fileNames': fileNames.toJson(),
      if (summary != null) 'summary': summary?.toJson(),
      if (progress != null) 'progress': progress?.toJson(),
      if (error != null) 'error': error,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
      if (appliedAt != null) 'appliedAt': appliedAt?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DataImport',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'userId': userId.toJson(),
      'source': source.toJson(),
      'status': status.toJson(),
      'fileNames': fileNames.toJson(),
      if (summary != null) 'summary': summary?.toJsonForProtocol(),
      if (progress != null) 'progress': progress?.toJsonForProtocol(),
      if (error != null) 'error': error,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
      if (appliedAt != null) 'appliedAt': appliedAt?.toJson(),
    };
  }

  static DataImportInclude include() {
    return DataImportInclude._();
  }

  static DataImportIncludeList includeList({
    _is.WhereExpressionBuilder<DataImportTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportTable>? orderBy,
    _is.OrderByListBuilder<DataImportTable>? orderByList,
    DataImportInclude? include,
  }) {
    return DataImportIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(DataImport.t),
      orderByList: orderByList?.call(DataImport.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _UndefinedDataImport$summary extends _is.UndefinedSentinel
    implements _iigwczsl.DataImportSummary {
  const _UndefinedDataImport$summary();
}

class _UndefinedDataImport$progress extends _is.UndefinedSentinel
    implements _iznmoc74.DataImportProgress {
  const _UndefinedDataImport$progress();
}

class _DataImportImpl extends DataImport {
  _DataImportImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required _is.UuidValue userId,
    required _i5xqhetd.DataImportSource source,
    required _ixat69rg.DataImportStatus status,
    required List<String> fileNames,
    _iigwczsl.DataImportSummary? summary,
    _iznmoc74.DataImportProgress? progress,
    String? error,
    DateTime? createdAt,
    DateTime? updatedAt,
    DateTime? appliedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         userId: userId,
         source: source,
         status: status,
         fileNames: fileNames,
         summary: summary,
         progress: progress,
         error: error,
         createdAt: createdAt,
         updatedAt: updatedAt,
         appliedAt: appliedAt,
       );

  /// Returns a shallow copy of this [DataImport]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  DataImport copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? userId,
    _i5xqhetd.DataImportSource? source,
    _ixat69rg.DataImportStatus? status,
    List<String>? fileNames,
    _iigwczsl.DataImportSummary? summary = const _UndefinedDataImport$summary(),
    _iznmoc74.DataImportProgress? progress =
        const _UndefinedDataImport$progress(),
    Object? error = _Undefined,
    DateTime? createdAt,
    DateTime? updatedAt,
    DateTime? appliedAt = const _is.$UndefinedDateTime(),
  }) {
    return DataImport(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      userId: userId ?? this.userId,
      source: source ?? this.source,
      status: status ?? this.status,
      fileNames: fileNames ?? this.fileNames.map((e0) => e0).toList(),
      summary: summary is _is.UndefinedSentinel
          ? this.summary?.copyWith()
          : summary,
      progress: progress is _is.UndefinedSentinel
          ? this.progress?.copyWith()
          : progress,
      error: error is String? ? error : this.error,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      appliedAt: appliedAt is _is.UndefinedSentinel
          ? this.appliedAt
          : appliedAt,
    );
  }
}

class DataImportUpdateTable extends _is.UpdateTable<DataImportTable> {
  DataImportUpdateTable(super.table);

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

  _is.ColumnValue<_i5xqhetd.DataImportSource, _i5xqhetd.DataImportSource>
  source(_i5xqhetd.DataImportSource value) => _is.ColumnValue(
    table.source,
    value,
  );

  _is.ColumnValue<_ixat69rg.DataImportStatus, _ixat69rg.DataImportStatus>
  status(_ixat69rg.DataImportStatus value) => _is.ColumnValue(
    table.status,
    value,
  );

  _is.ColumnValue<List<String>, List<String>> fileNames(List<String> value) =>
      _is.ColumnValue(
        table.fileNames,
        value,
      );

  _is.ColumnValue<_iigwczsl.DataImportSummary, _iigwczsl.DataImportSummary>
  summary(_iigwczsl.DataImportSummary? value) => _is.ColumnValue(
    table.summary,
    value,
  );

  _is.ColumnValue<_iznmoc74.DataImportProgress, _iznmoc74.DataImportProgress>
  progress(_iznmoc74.DataImportProgress? value) => _is.ColumnValue(
    table.progress,
    value,
  );

  _is.ColumnValue<String, String> error(String? value) => _is.ColumnValue(
    table.error,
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

  _is.ColumnValue<DateTime, DateTime> appliedAt(DateTime? value) =>
      _is.ColumnValue(
        table.appliedAt,
        value,
      );
}

class DataImportTable extends _is.Table<_is.UuidValue?> {
  DataImportTable({super.tableRelation}) : super(tableName: 'data_import') {
    updateTable = DataImportUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    userId = _is.ColumnUuid(
      'userId',
      this,
    );
    source = _is.ColumnEnum(
      'source',
      this,
      _is.EnumSerialization.byName,
    );
    status = _is.ColumnEnum(
      'status',
      this,
      _is.EnumSerialization.byName,
    );
    fileNames = _is.ColumnSerializable<List<String>>(
      'fileNames',
      this,
    );
    summary = _is.ColumnSerializable<_iigwczsl.DataImportSummary>(
      'summary',
      this,
    );
    progress = _is.ColumnSerializable<_iznmoc74.DataImportProgress>(
      'progress',
      this,
    );
    error = _is.ColumnString(
      'error',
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
    appliedAt = _is.ColumnDateTime(
      'appliedAt',
      this,
    );
  }

  late final DataImportUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  /// The signed-in user who started it.
  late final _is.ColumnUuid userId;

  late final _is.ColumnEnum<_i5xqhetd.DataImportSource> source;

  late final _is.ColumnEnum<_ixat69rg.DataImportStatus> status;

  /// File names as added, for the history list. Empty for the YNAB API.
  late final _is.ColumnSerializable<List<String>> fileNames;

  /// What the preview found; null until previewed.
  late final _is.ColumnSerializable<_iigwczsl.DataImportSummary> summary;

  /// What applying has done; null until applying starts.
  late final _is.ColumnSerializable<_iznmoc74.DataImportProgress> progress;

  /// Why the last step failed.
  late final _is.ColumnString error;

  late final _is.ColumnDateTime createdAt;

  late final _is.ColumnDateTime updatedAt;

  late final _is.ColumnDateTime appliedAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    userId,
    source,
    status,
    fileNames,
    summary,
    progress,
    error,
    createdAt,
    updatedAt,
    appliedAt,
  ];
}

class DataImportInclude extends _is.IncludeObject {
  DataImportInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => DataImport.t;
}

class DataImportIncludeList extends _is.IncludeList {
  DataImportIncludeList._({
    _is.WhereExpressionBuilder<DataImportTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(DataImport.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => DataImport.t;
}

class DataImportRepository {
  const DataImportRepository._();

  /// Returns a list of [DataImport]s matching the given query parameters.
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
  Future<List<DataImport>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportTable>? orderBy,
    _is.OrderByListBuilder<DataImportTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<DataImport>(
      where: where?.call(DataImport.t),
      orderBy: orderBy?.call(DataImport.t),
      orderByList: orderByList?.call(DataImport.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [DataImport]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `DataImport.t`.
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
  _ida.Stream<List<DataImport>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportTable>? orderBy,
    _is.OrderByListBuilder<DataImportTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<DataImport>(
      where: where?.call(DataImport.t),
      orderBy: orderBy?.call(DataImport.t),
      orderByList: orderByList?.call(DataImport.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [DataImport] matching the given query parameters.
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
  Future<DataImport?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportTable>? where,
    int? offset,
    _is.OrderByBuilder<DataImportTable>? orderBy,
    _is.OrderByListBuilder<DataImportTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<DataImport>(
      where: where?.call(DataImport.t),
      orderBy: orderBy?.call(DataImport.t),
      orderByList: orderByList?.call(DataImport.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [DataImport] by its [id] or null if no such row exists.
  Future<DataImport?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<DataImport>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [DataImport]s in the list and returns the inserted rows.
  ///
  /// The returned [DataImport]s will have their `id` fields set.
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
  Future<List<DataImport>> insert(
    _is.DatabaseSession session,
    List<DataImport> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<DataImport>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [DataImport] and returns the inserted row.
  ///
  /// The returned [DataImport] will have its `id` field set.
  Future<DataImport> insertRow(
    _is.DatabaseSession session,
    DataImport row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<DataImport>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [DataImport]s in the list and returns the resulting rows.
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
  /// The returned [DataImport]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<DataImport>> upsert(
    _is.DatabaseSession session,
    List<DataImport> rows, {
    required _is.ColumnSelections<DataImportTable> conflictColumns,
    _is.ColumnSelections<DataImportTable>? updateColumns,
    _is.WhereExpressionBuilder<DataImportTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<DataImport>(
      rows,
      conflictColumns: conflictColumns(DataImport.t),
      updateColumns: updateColumns?.call(DataImport.t),
      updateWhere: updateWhere?.call(DataImport.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [DataImport] and returns the resulting row.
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
  /// The returned [DataImport] will have its `id` field set.
  Future<DataImport?> upsertRow(
    _is.DatabaseSession session,
    DataImport row, {
    required _is.ColumnSelections<DataImportTable> conflictColumns,
    _is.ColumnSelections<DataImportTable>? updateColumns,
    _is.WhereExpressionBuilder<DataImportTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<DataImport>(
      row,
      conflictColumns: conflictColumns(DataImport.t),
      updateColumns: updateColumns?.call(DataImport.t),
      updateWhere: updateWhere?.call(DataImport.t),
      transaction: transaction,
    );
  }

  /// Updates all [DataImport]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<DataImport>> update(
    _is.DatabaseSession session,
    List<DataImport> rows, {
    _is.ColumnSelections<DataImportTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<DataImport>(
      rows,
      columns: columns?.call(DataImport.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [DataImport]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<DataImport> updateRow(
    _is.DatabaseSession session,
    DataImport row, {
    _is.ColumnSelections<DataImportTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<DataImport>(
      row,
      columns: columns?.call(DataImport.t),
      transaction: transaction,
    );
  }

  /// Updates a single [DataImport] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<DataImport?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<DataImportUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<DataImport>(
      id,
      columnValues: columnValues(DataImport.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [DataImport]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<DataImport>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<DataImportUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<DataImportTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<DataImportTable>? orderBy,
    _is.OrderByListBuilder<DataImportTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<DataImport>(
      columnValues: columnValues(DataImport.t.updateTable),
      where: where(DataImport.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(DataImport.t),
      orderByList: orderByList?.call(DataImport.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [DataImport]s in the list and returns the deleted rows.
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
  Future<List<DataImport>> delete(
    _is.DatabaseSession session,
    List<DataImport> rows, {
    _is.OrderByBuilder<DataImportTable>? orderBy,
    _is.OrderByListBuilder<DataImportTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<DataImport>(
      rows,
      orderBy: orderBy?.call(DataImport.t),
      orderByList: orderByList?.call(DataImport.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [DataImport].
  Future<DataImport> deleteRow(
    _is.DatabaseSession session,
    DataImport row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<DataImport>(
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
  Future<List<DataImport>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<DataImportTable> where,
    _is.OrderByBuilder<DataImportTable>? orderBy,
    _is.OrderByListBuilder<DataImportTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<DataImport>(
      where: where(DataImport.t),
      orderBy: orderBy?.call(DataImport.t),
      orderByList: orderByList?.call(DataImport.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<DataImportTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<DataImport>(
      where: where?.call(DataImport.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [DataImport] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<DataImportTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<DataImport>(
      where: where(DataImport.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
