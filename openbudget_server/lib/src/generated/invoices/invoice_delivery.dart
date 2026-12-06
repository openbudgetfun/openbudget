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

import '../invoices/invoice_delivery_kind.dart' as _ixpfhbsz;

/// Each time an invoice or a reminder was emailed, or marked as sent by
/// hand. Sent is a delivery log, not a state.
abstract class InvoiceDelivery
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  InvoiceDelivery._({
    this.id,
    required this.invoiceId,
    required this.kind,
    this.toEmail,
    this.subject,
    required this.succeeded,
    this.failure,
    this.pdfSha256,
    DateTime? createdAt,
  }) : createdAt = createdAt ?? DateTime.now();

  factory InvoiceDelivery({
    _is.UuidValue? id,
    required _is.UuidValue invoiceId,
    required _ixpfhbsz.InvoiceDeliveryKind kind,
    String? toEmail,
    String? subject,
    required bool succeeded,
    String? failure,
    String? pdfSha256,
    DateTime? createdAt,
  }) = _InvoiceDeliveryImpl;

  factory InvoiceDelivery.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceDelivery(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      invoiceId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['invoiceId'],
      ),
      kind: _ixpfhbsz.InvoiceDeliveryKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      toEmail: jsonSerialization['toEmail'] as String?,
      subject: jsonSerialization['subject'] as String?,
      succeeded: _is.BoolJsonExtension.fromJson(jsonSerialization['succeeded']),
      failure: jsonSerialization['failure'] as String?,
      pdfSha256: jsonSerialization['pdfSha256'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  static final t = InvoiceDeliveryTable();

  static const db = InvoiceDeliveryRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue invoiceId;

  _ixpfhbsz.InvoiceDeliveryKind kind;

  /// Empty when the owner marked it sent themselves.
  String? toEmail;

  String? subject;

  bool succeeded;

  /// A short reason when the mail service refused, never a provider body.
  String? failure;

  /// SHA-256 of the PDF the link pointed at.
  String? pdfSha256;

  DateTime createdAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [InvoiceDelivery]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  InvoiceDelivery copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? invoiceId,
    _ixpfhbsz.InvoiceDeliveryKind? kind,
    String? toEmail,
    String? subject,
    bool? succeeded,
    String? failure,
    String? pdfSha256,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceDelivery',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'kind': kind.toJson(),
      if (toEmail != null) 'toEmail': toEmail,
      if (subject != null) 'subject': subject,
      'succeeded': succeeded,
      if (failure != null) 'failure': failure,
      if (pdfSha256 != null) 'pdfSha256': pdfSha256,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceDelivery',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'kind': kind.toJson(),
      if (toEmail != null) 'toEmail': toEmail,
      if (subject != null) 'subject': subject,
      'succeeded': succeeded,
      if (failure != null) 'failure': failure,
      if (pdfSha256 != null) 'pdfSha256': pdfSha256,
      'createdAt': createdAt.toJson(),
    };
  }

  static InvoiceDeliveryInclude include() {
    return InvoiceDeliveryInclude._();
  }

  static InvoiceDeliveryIncludeList includeList({
    _is.WhereExpressionBuilder<InvoiceDeliveryTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceDeliveryTable>? orderBy,
    _is.OrderByListBuilder<InvoiceDeliveryTable>? orderByList,
    InvoiceDeliveryInclude? include,
  }) {
    return InvoiceDeliveryIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(InvoiceDelivery.t),
      orderByList: orderByList?.call(InvoiceDelivery.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _InvoiceDeliveryImpl extends InvoiceDelivery {
  _InvoiceDeliveryImpl({
    _is.UuidValue? id,
    required _is.UuidValue invoiceId,
    required _ixpfhbsz.InvoiceDeliveryKind kind,
    String? toEmail,
    String? subject,
    required bool succeeded,
    String? failure,
    String? pdfSha256,
    DateTime? createdAt,
  }) : super._(
         id: id,
         invoiceId: invoiceId,
         kind: kind,
         toEmail: toEmail,
         subject: subject,
         succeeded: succeeded,
         failure: failure,
         pdfSha256: pdfSha256,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [InvoiceDelivery]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  InvoiceDelivery copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? invoiceId,
    _ixpfhbsz.InvoiceDeliveryKind? kind,
    Object? toEmail = _Undefined,
    Object? subject = _Undefined,
    bool? succeeded,
    Object? failure = _Undefined,
    Object? pdfSha256 = _Undefined,
    DateTime? createdAt,
  }) {
    return InvoiceDelivery(
      id: id is _is.UndefinedSentinel ? this.id : id,
      invoiceId: invoiceId ?? this.invoiceId,
      kind: kind ?? this.kind,
      toEmail: toEmail is String? ? toEmail : this.toEmail,
      subject: subject is String? ? subject : this.subject,
      succeeded: succeeded ?? this.succeeded,
      failure: failure is String? ? failure : this.failure,
      pdfSha256: pdfSha256 is String? ? pdfSha256 : this.pdfSha256,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}

class InvoiceDeliveryUpdateTable extends _is.UpdateTable<InvoiceDeliveryTable> {
  InvoiceDeliveryUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> invoiceId(
    _is.UuidValue value,
  ) => _is.ColumnValue(
    table.invoiceId,
    value,
  );

  _is.ColumnValue<_ixpfhbsz.InvoiceDeliveryKind, _ixpfhbsz.InvoiceDeliveryKind>
  kind(_ixpfhbsz.InvoiceDeliveryKind value) => _is.ColumnValue(
    table.kind,
    value,
  );

  _is.ColumnValue<String, String> toEmail(String? value) => _is.ColumnValue(
    table.toEmail,
    value,
  );

  _is.ColumnValue<String, String> subject(String? value) => _is.ColumnValue(
    table.subject,
    value,
  );

  _is.ColumnValue<bool, bool> succeeded(bool value) => _is.ColumnValue(
    table.succeeded,
    value,
  );

  _is.ColumnValue<String, String> failure(String? value) => _is.ColumnValue(
    table.failure,
    value,
  );

  _is.ColumnValue<String, String> pdfSha256(String? value) => _is.ColumnValue(
    table.pdfSha256,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );
}

class InvoiceDeliveryTable extends _is.Table<_is.UuidValue?> {
  InvoiceDeliveryTable({super.tableRelation})
    : super(tableName: 'invoice_delivery') {
    updateTable = InvoiceDeliveryUpdateTable(this);
    invoiceId = _is.ColumnUuid(
      'invoiceId',
      this,
    );
    kind = _is.ColumnEnum(
      'kind',
      this,
      _is.EnumSerialization.byName,
    );
    toEmail = _is.ColumnString(
      'toEmail',
      this,
    );
    subject = _is.ColumnString(
      'subject',
      this,
    );
    succeeded = _is.ColumnBool(
      'succeeded',
      this,
    );
    failure = _is.ColumnString(
      'failure',
      this,
    );
    pdfSha256 = _is.ColumnString(
      'pdfSha256',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
  }

  late final InvoiceDeliveryUpdateTable updateTable;

  late final _is.ColumnUuid invoiceId;

  late final _is.ColumnEnum<_ixpfhbsz.InvoiceDeliveryKind> kind;

  /// Empty when the owner marked it sent themselves.
  late final _is.ColumnString toEmail;

  late final _is.ColumnString subject;

  late final _is.ColumnBool succeeded;

  /// A short reason when the mail service refused, never a provider body.
  late final _is.ColumnString failure;

  /// SHA-256 of the PDF the link pointed at.
  late final _is.ColumnString pdfSha256;

  late final _is.ColumnDateTime createdAt;

  @override
  List<_is.Column> get columns => [
    id,
    invoiceId,
    kind,
    toEmail,
    subject,
    succeeded,
    failure,
    pdfSha256,
    createdAt,
  ];
}

class InvoiceDeliveryInclude extends _is.IncludeObject {
  InvoiceDeliveryInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => InvoiceDelivery.t;
}

class InvoiceDeliveryIncludeList extends _is.IncludeList {
  InvoiceDeliveryIncludeList._({
    _is.WhereExpressionBuilder<InvoiceDeliveryTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(InvoiceDelivery.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => InvoiceDelivery.t;
}

class InvoiceDeliveryRepository {
  const InvoiceDeliveryRepository._();

  /// Returns a list of [InvoiceDelivery]s matching the given query parameters.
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
  Future<List<InvoiceDelivery>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceDeliveryTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceDeliveryTable>? orderBy,
    _is.OrderByListBuilder<InvoiceDeliveryTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<InvoiceDelivery>(
      where: where?.call(InvoiceDelivery.t),
      orderBy: orderBy?.call(InvoiceDelivery.t),
      orderByList: orderByList?.call(InvoiceDelivery.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [InvoiceDelivery]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `InvoiceDelivery.t`.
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
  _ida.Stream<List<InvoiceDelivery>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceDeliveryTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceDeliveryTable>? orderBy,
    _is.OrderByListBuilder<InvoiceDeliveryTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<InvoiceDelivery>(
      where: where?.call(InvoiceDelivery.t),
      orderBy: orderBy?.call(InvoiceDelivery.t),
      orderByList: orderByList?.call(InvoiceDelivery.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [InvoiceDelivery] matching the given query parameters.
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
  Future<InvoiceDelivery?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceDeliveryTable>? where,
    int? offset,
    _is.OrderByBuilder<InvoiceDeliveryTable>? orderBy,
    _is.OrderByListBuilder<InvoiceDeliveryTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<InvoiceDelivery>(
      where: where?.call(InvoiceDelivery.t),
      orderBy: orderBy?.call(InvoiceDelivery.t),
      orderByList: orderByList?.call(InvoiceDelivery.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [InvoiceDelivery] by its [id] or null if no such row exists.
  Future<InvoiceDelivery?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<InvoiceDelivery>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [InvoiceDelivery]s in the list and returns the inserted rows.
  ///
  /// The returned [InvoiceDelivery]s will have their `id` fields set.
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
  Future<List<InvoiceDelivery>> insert(
    _is.DatabaseSession session,
    List<InvoiceDelivery> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<InvoiceDelivery>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [InvoiceDelivery] and returns the inserted row.
  ///
  /// The returned [InvoiceDelivery] will have its `id` field set.
  Future<InvoiceDelivery> insertRow(
    _is.DatabaseSession session,
    InvoiceDelivery row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<InvoiceDelivery>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [InvoiceDelivery]s in the list and returns the resulting rows.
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
  /// The returned [InvoiceDelivery]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceDelivery>> upsert(
    _is.DatabaseSession session,
    List<InvoiceDelivery> rows, {
    required _is.ColumnSelections<InvoiceDeliveryTable> conflictColumns,
    _is.ColumnSelections<InvoiceDeliveryTable>? updateColumns,
    _is.WhereExpressionBuilder<InvoiceDeliveryTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<InvoiceDelivery>(
      rows,
      conflictColumns: conflictColumns(InvoiceDelivery.t),
      updateColumns: updateColumns?.call(InvoiceDelivery.t),
      updateWhere: updateWhere?.call(InvoiceDelivery.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [InvoiceDelivery] and returns the resulting row.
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
  /// The returned [InvoiceDelivery] will have its `id` field set.
  Future<InvoiceDelivery?> upsertRow(
    _is.DatabaseSession session,
    InvoiceDelivery row, {
    required _is.ColumnSelections<InvoiceDeliveryTable> conflictColumns,
    _is.ColumnSelections<InvoiceDeliveryTable>? updateColumns,
    _is.WhereExpressionBuilder<InvoiceDeliveryTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<InvoiceDelivery>(
      row,
      conflictColumns: conflictColumns(InvoiceDelivery.t),
      updateColumns: updateColumns?.call(InvoiceDelivery.t),
      updateWhere: updateWhere?.call(InvoiceDelivery.t),
      transaction: transaction,
    );
  }

  /// Updates all [InvoiceDelivery]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceDelivery>> update(
    _is.DatabaseSession session,
    List<InvoiceDelivery> rows, {
    _is.ColumnSelections<InvoiceDeliveryTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<InvoiceDelivery>(
      rows,
      columns: columns?.call(InvoiceDelivery.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [InvoiceDelivery]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<InvoiceDelivery> updateRow(
    _is.DatabaseSession session,
    InvoiceDelivery row, {
    _is.ColumnSelections<InvoiceDeliveryTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<InvoiceDelivery>(
      row,
      columns: columns?.call(InvoiceDelivery.t),
      transaction: transaction,
    );
  }

  /// Updates a single [InvoiceDelivery] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<InvoiceDelivery?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<InvoiceDeliveryUpdateTable>
    columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<InvoiceDelivery>(
      id,
      columnValues: columnValues(InvoiceDelivery.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [InvoiceDelivery]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceDelivery>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<InvoiceDeliveryUpdateTable>
    columnValues,
    required _is.WhereExpressionBuilder<InvoiceDeliveryTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceDeliveryTable>? orderBy,
    _is.OrderByListBuilder<InvoiceDeliveryTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<InvoiceDelivery>(
      columnValues: columnValues(InvoiceDelivery.t.updateTable),
      where: where(InvoiceDelivery.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(InvoiceDelivery.t),
      orderByList: orderByList?.call(InvoiceDelivery.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [InvoiceDelivery]s in the list and returns the deleted rows.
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
  Future<List<InvoiceDelivery>> delete(
    _is.DatabaseSession session,
    List<InvoiceDelivery> rows, {
    _is.OrderByBuilder<InvoiceDeliveryTable>? orderBy,
    _is.OrderByListBuilder<InvoiceDeliveryTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<InvoiceDelivery>(
      rows,
      orderBy: orderBy?.call(InvoiceDelivery.t),
      orderByList: orderByList?.call(InvoiceDelivery.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [InvoiceDelivery].
  Future<InvoiceDelivery> deleteRow(
    _is.DatabaseSession session,
    InvoiceDelivery row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<InvoiceDelivery>(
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
  Future<List<InvoiceDelivery>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<InvoiceDeliveryTable> where,
    _is.OrderByBuilder<InvoiceDeliveryTable>? orderBy,
    _is.OrderByListBuilder<InvoiceDeliveryTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<InvoiceDelivery>(
      where: where(InvoiceDelivery.t),
      orderBy: orderBy?.call(InvoiceDelivery.t),
      orderByList: orderByList?.call(InvoiceDelivery.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceDeliveryTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<InvoiceDelivery>(
      where: where?.call(InvoiceDelivery.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [InvoiceDelivery] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<InvoiceDeliveryTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<InvoiceDelivery>(
      where: where(InvoiceDelivery.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
