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

/// An original kept with one account: the credit agreement, a finance
/// contract, a statement of terms. The file lives in private storage.
abstract class AccountDocument
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  AccountDocument._({
    this.id,
    required this.entityId,
    required this.accountId,
    required this.fileName,
    required this.mimeType,
    required this.sizeBytes,
    this.expiresAt,
    this.digest,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory AccountDocument({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required _is.UuidValue accountId,
    required String fileName,
    required String mimeType,
    required int sizeBytes,
    DateTime? expiresAt,
    String? digest,
    DateTime? createdAt,
  }) = _AccountDocumentImpl;

  factory AccountDocument.fromJson(Map<String, dynamic> jsonSerialization) {
    return AccountDocument(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      accountId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['accountId'],
      ),
      fileName: jsonSerialization['fileName'] as String,
      mimeType: jsonSerialization['mimeType'] as String,
      sizeBytes: jsonSerialization['sizeBytes'] as int,
      expiresAt: jsonSerialization['expiresAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['expiresAt']),
      digest: jsonSerialization['digest'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  static final t = AccountDocumentTable();

  static const db = AccountDocumentRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  _is.UuidValue accountId;

  String fileName;

  String mimeType;

  int sizeBytes;

  /// Set while an upload waits to be kept. Null once the file is kept.
  DateTime? expiresAt;

  /// SHA-256 of the kept original.
  String? digest;

  DateTime createdAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [AccountDocument]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  AccountDocument copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? accountId,
    String? fileName,
    String? mimeType,
    int? sizeBytes,
    DateTime? expiresAt = const _is.$UndefinedDateTime(),
    String? digest,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AccountDocument',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'accountId': accountId.toJson(),
      'fileName': fileName,
      'mimeType': mimeType,
      'sizeBytes': sizeBytes,
      if (expiresAt != null) 'expiresAt': expiresAt?.toJson(),
      if (digest != null) 'digest': digest,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {};
  }

  static AccountDocumentInclude include() {
    return AccountDocumentInclude._();
  }

  static AccountDocumentIncludeList includeList({
    _is.WhereExpressionBuilder<AccountDocumentTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountDocumentTable>? orderBy,
    _is.OrderByListBuilder<AccountDocumentTable>? orderByList,
    AccountDocumentInclude? include,
  }) {
    return AccountDocumentIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AccountDocument.t),
      orderByList: orderByList?.call(AccountDocument.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _AccountDocumentImpl extends AccountDocument {
  _AccountDocumentImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required _is.UuidValue accountId,
    required String fileName,
    required String mimeType,
    required int sizeBytes,
    DateTime? expiresAt,
    String? digest,
    DateTime? createdAt,
  }) : super._(
         id: id,
         entityId: entityId,
         accountId: accountId,
         fileName: fileName,
         mimeType: mimeType,
         sizeBytes: sizeBytes,
         expiresAt: expiresAt,
         digest: digest,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [AccountDocument]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  AccountDocument copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? accountId,
    String? fileName,
    String? mimeType,
    int? sizeBytes,
    DateTime? expiresAt = const _is.$UndefinedDateTime(),
    Object? digest = _Undefined,
    DateTime? createdAt,
  }) {
    return AccountDocument(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      accountId: accountId ?? this.accountId,
      fileName: fileName ?? this.fileName,
      mimeType: mimeType ?? this.mimeType,
      sizeBytes: sizeBytes ?? this.sizeBytes,
      expiresAt: expiresAt is _is.UndefinedSentinel
          ? this.expiresAt
          : expiresAt,
      digest: digest is String? ? digest : this.digest,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}

class AccountDocumentUpdateTable extends _is.UpdateTable<AccountDocumentTable> {
  AccountDocumentUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> accountId(
    _is.UuidValue value,
  ) => _is.ColumnValue(
    table.accountId,
    value,
  );

  _is.ColumnValue<String, String> fileName(String value) => _is.ColumnValue(
    table.fileName,
    value,
  );

  _is.ColumnValue<String, String> mimeType(String value) => _is.ColumnValue(
    table.mimeType,
    value,
  );

  _is.ColumnValue<int, int> sizeBytes(int value) => _is.ColumnValue(
    table.sizeBytes,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> expiresAt(DateTime? value) =>
      _is.ColumnValue(
        table.expiresAt,
        value,
      );

  _is.ColumnValue<String, String> digest(String? value) => _is.ColumnValue(
    table.digest,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );
}

class AccountDocumentTable extends _is.Table<_is.UuidValue?> {
  AccountDocumentTable({super.tableRelation})
    : super(tableName: 'account_document') {
    updateTable = AccountDocumentUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    accountId = _is.ColumnUuid(
      'accountId',
      this,
    );
    fileName = _is.ColumnString(
      'fileName',
      this,
    );
    mimeType = _is.ColumnString(
      'mimeType',
      this,
    );
    sizeBytes = _is.ColumnInt(
      'sizeBytes',
      this,
    );
    expiresAt = _is.ColumnDateTime(
      'expiresAt',
      this,
    );
    digest = _is.ColumnString(
      'digest',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
  }

  late final AccountDocumentUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  late final _is.ColumnUuid accountId;

  late final _is.ColumnString fileName;

  late final _is.ColumnString mimeType;

  late final _is.ColumnInt sizeBytes;

  /// Set while an upload waits to be kept. Null once the file is kept.
  late final _is.ColumnDateTime expiresAt;

  /// SHA-256 of the kept original.
  late final _is.ColumnString digest;

  late final _is.ColumnDateTime createdAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    accountId,
    fileName,
    mimeType,
    sizeBytes,
    expiresAt,
    digest,
    createdAt,
  ];
}

class AccountDocumentInclude extends _is.IncludeObject {
  AccountDocumentInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => AccountDocument.t;
}

class AccountDocumentIncludeList extends _is.IncludeList {
  AccountDocumentIncludeList._({
    _is.WhereExpressionBuilder<AccountDocumentTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(AccountDocument.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => AccountDocument.t;
}

class AccountDocumentRepository {
  const AccountDocumentRepository._();

  /// Returns a list of [AccountDocument]s matching the given query parameters.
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
  Future<List<AccountDocument>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountDocumentTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountDocumentTable>? orderBy,
    _is.OrderByListBuilder<AccountDocumentTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<AccountDocument>(
      where: where?.call(AccountDocument.t),
      orderBy: orderBy?.call(AccountDocument.t),
      orderByList: orderByList?.call(AccountDocument.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [AccountDocument]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `AccountDocument.t`.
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
  _ida.Stream<List<AccountDocument>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountDocumentTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountDocumentTable>? orderBy,
    _is.OrderByListBuilder<AccountDocumentTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<AccountDocument>(
      where: where?.call(AccountDocument.t),
      orderBy: orderBy?.call(AccountDocument.t),
      orderByList: orderByList?.call(AccountDocument.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [AccountDocument] matching the given query parameters.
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
  Future<AccountDocument?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountDocumentTable>? where,
    int? offset,
    _is.OrderByBuilder<AccountDocumentTable>? orderBy,
    _is.OrderByListBuilder<AccountDocumentTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<AccountDocument>(
      where: where?.call(AccountDocument.t),
      orderBy: orderBy?.call(AccountDocument.t),
      orderByList: orderByList?.call(AccountDocument.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [AccountDocument] by its [id] or null if no such row exists.
  Future<AccountDocument?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<AccountDocument>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [AccountDocument]s in the list and returns the inserted rows.
  ///
  /// The returned [AccountDocument]s will have their `id` fields set.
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
  Future<List<AccountDocument>> insert(
    _is.DatabaseSession session,
    List<AccountDocument> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<AccountDocument>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [AccountDocument] and returns the inserted row.
  ///
  /// The returned [AccountDocument] will have its `id` field set.
  Future<AccountDocument> insertRow(
    _is.DatabaseSession session,
    AccountDocument row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<AccountDocument>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [AccountDocument]s in the list and returns the resulting rows.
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
  /// The returned [AccountDocument]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountDocument>> upsert(
    _is.DatabaseSession session,
    List<AccountDocument> rows, {
    required _is.ColumnSelections<AccountDocumentTable> conflictColumns,
    _is.ColumnSelections<AccountDocumentTable>? updateColumns,
    _is.WhereExpressionBuilder<AccountDocumentTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<AccountDocument>(
      rows,
      conflictColumns: conflictColumns(AccountDocument.t),
      updateColumns: updateColumns?.call(AccountDocument.t),
      updateWhere: updateWhere?.call(AccountDocument.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [AccountDocument] and returns the resulting row.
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
  /// The returned [AccountDocument] will have its `id` field set.
  Future<AccountDocument?> upsertRow(
    _is.DatabaseSession session,
    AccountDocument row, {
    required _is.ColumnSelections<AccountDocumentTable> conflictColumns,
    _is.ColumnSelections<AccountDocumentTable>? updateColumns,
    _is.WhereExpressionBuilder<AccountDocumentTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<AccountDocument>(
      row,
      conflictColumns: conflictColumns(AccountDocument.t),
      updateColumns: updateColumns?.call(AccountDocument.t),
      updateWhere: updateWhere?.call(AccountDocument.t),
      transaction: transaction,
    );
  }

  /// Updates all [AccountDocument]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountDocument>> update(
    _is.DatabaseSession session,
    List<AccountDocument> rows, {
    _is.ColumnSelections<AccountDocumentTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<AccountDocument>(
      rows,
      columns: columns?.call(AccountDocument.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [AccountDocument]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<AccountDocument> updateRow(
    _is.DatabaseSession session,
    AccountDocument row, {
    _is.ColumnSelections<AccountDocumentTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<AccountDocument>(
      row,
      columns: columns?.call(AccountDocument.t),
      transaction: transaction,
    );
  }

  /// Updates a single [AccountDocument] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<AccountDocument?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<AccountDocumentUpdateTable>
    columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<AccountDocument>(
      id,
      columnValues: columnValues(AccountDocument.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [AccountDocument]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountDocument>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<AccountDocumentUpdateTable>
    columnValues,
    required _is.WhereExpressionBuilder<AccountDocumentTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountDocumentTable>? orderBy,
    _is.OrderByListBuilder<AccountDocumentTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<AccountDocument>(
      columnValues: columnValues(AccountDocument.t.updateTable),
      where: where(AccountDocument.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AccountDocument.t),
      orderByList: orderByList?.call(AccountDocument.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [AccountDocument]s in the list and returns the deleted rows.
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
  Future<List<AccountDocument>> delete(
    _is.DatabaseSession session,
    List<AccountDocument> rows, {
    _is.OrderByBuilder<AccountDocumentTable>? orderBy,
    _is.OrderByListBuilder<AccountDocumentTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<AccountDocument>(
      rows,
      orderBy: orderBy?.call(AccountDocument.t),
      orderByList: orderByList?.call(AccountDocument.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [AccountDocument].
  Future<AccountDocument> deleteRow(
    _is.DatabaseSession session,
    AccountDocument row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<AccountDocument>(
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
  Future<List<AccountDocument>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AccountDocumentTable> where,
    _is.OrderByBuilder<AccountDocumentTable>? orderBy,
    _is.OrderByListBuilder<AccountDocumentTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<AccountDocument>(
      where: where(AccountDocument.t),
      orderBy: orderBy?.call(AccountDocument.t),
      orderByList: orderByList?.call(AccountDocument.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountDocumentTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<AccountDocument>(
      where: where?.call(AccountDocument.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [AccountDocument] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AccountDocumentTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<AccountDocument>(
      where: where(AccountDocument.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
