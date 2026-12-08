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

import '../invoices/invoice_line_tax_kind.dart' as _iy90swe7;

/// One line of an invoice. Amounts are worked out by openbudget_core and
/// stored, so a reprint never changes a figure.
abstract class InvoiceLine
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  InvoiceLine._({
    this.id,
    required this.invoiceId,
    required this.position,
    required this.description,
    required this.quantityThousandths,
    required this.unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
    required this.netMinor,
    required this.taxMinor,
    required this.grossMinor,
  }) : discountBasisPoints = discountBasisPoints ?? 0,
       taxKind = taxKind ?? _iy90swe7.InvoiceLineTaxKind.standard,
       taxRateBasisPoints = taxRateBasisPoints ?? 0;

  factory InvoiceLine({
    _is.UuidValue? id,
    required _is.UuidValue invoiceId,
    required int position,
    required String description,
    required int quantityThousandths,
    required int unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
    required int netMinor,
    required int taxMinor,
    required int grossMinor,
  }) = _InvoiceLineImpl;

  factory InvoiceLine.fromJson(Map<String, dynamic> jsonSerialization) {
    return InvoiceLine(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      invoiceId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['invoiceId'],
      ),
      position: jsonSerialization['position'] as int,
      description: jsonSerialization['description'] as String,
      quantityThousandths: jsonSerialization['quantityThousandths'] as int,
      unitPriceMinor: jsonSerialization['unitPriceMinor'] as int,
      discountBasisPoints: jsonSerialization['discountBasisPoints'] as int?,
      taxKind: jsonSerialization['taxKind'] == null
          ? null
          : _iy90swe7.InvoiceLineTaxKind.fromJson(
              (jsonSerialization['taxKind'] as String),
            ),
      taxRateBasisPoints: jsonSerialization['taxRateBasisPoints'] as int?,
      netMinor: jsonSerialization['netMinor'] as int,
      taxMinor: jsonSerialization['taxMinor'] as int,
      grossMinor: jsonSerialization['grossMinor'] as int,
    );
  }

  static final t = InvoiceLineTable();

  static const db = InvoiceLineRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue invoiceId;

  int position;

  String description;

  /// Thousandths: 1500 is one and a half.
  int quantityThousandths;

  int unitPriceMinor;

  int discountBasisPoints;

  _iy90swe7.InvoiceLineTaxKind taxKind;

  int taxRateBasisPoints;

  int netMinor;

  int taxMinor;

  int grossMinor;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [InvoiceLine]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  InvoiceLine copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? invoiceId,
    int? position,
    String? description,
    int? quantityThousandths,
    int? unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
    int? netMinor,
    int? taxMinor,
    int? grossMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'InvoiceLine',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'position': position,
      'description': description,
      'quantityThousandths': quantityThousandths,
      'unitPriceMinor': unitPriceMinor,
      'discountBasisPoints': discountBasisPoints,
      'taxKind': taxKind.toJson(),
      'taxRateBasisPoints': taxRateBasisPoints,
      'netMinor': netMinor,
      'taxMinor': taxMinor,
      'grossMinor': grossMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'InvoiceLine',
      if (id != null) 'id': id?.toJson(),
      'invoiceId': invoiceId.toJson(),
      'position': position,
      'description': description,
      'quantityThousandths': quantityThousandths,
      'unitPriceMinor': unitPriceMinor,
      'discountBasisPoints': discountBasisPoints,
      'taxKind': taxKind.toJson(),
      'taxRateBasisPoints': taxRateBasisPoints,
      'netMinor': netMinor,
      'taxMinor': taxMinor,
      'grossMinor': grossMinor,
    };
  }

  static InvoiceLineInclude include() {
    return InvoiceLineInclude._();
  }

  static InvoiceLineIncludeList includeList({
    _is.WhereExpressionBuilder<InvoiceLineTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceLineTable>? orderBy,
    _is.OrderByListBuilder<InvoiceLineTable>? orderByList,
    InvoiceLineInclude? include,
  }) {
    return InvoiceLineIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(InvoiceLine.t),
      orderByList: orderByList?.call(InvoiceLine.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _InvoiceLineImpl extends InvoiceLine {
  _InvoiceLineImpl({
    _is.UuidValue? id,
    required _is.UuidValue invoiceId,
    required int position,
    required String description,
    required int quantityThousandths,
    required int unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
    required int netMinor,
    required int taxMinor,
    required int grossMinor,
  }) : super._(
         id: id,
         invoiceId: invoiceId,
         position: position,
         description: description,
         quantityThousandths: quantityThousandths,
         unitPriceMinor: unitPriceMinor,
         discountBasisPoints: discountBasisPoints,
         taxKind: taxKind,
         taxRateBasisPoints: taxRateBasisPoints,
         netMinor: netMinor,
         taxMinor: taxMinor,
         grossMinor: grossMinor,
       );

  /// Returns a shallow copy of this [InvoiceLine]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  InvoiceLine copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? invoiceId,
    int? position,
    String? description,
    int? quantityThousandths,
    int? unitPriceMinor,
    int? discountBasisPoints,
    _iy90swe7.InvoiceLineTaxKind? taxKind,
    int? taxRateBasisPoints,
    int? netMinor,
    int? taxMinor,
    int? grossMinor,
  }) {
    return InvoiceLine(
      id: id is _is.UndefinedSentinel ? this.id : id,
      invoiceId: invoiceId ?? this.invoiceId,
      position: position ?? this.position,
      description: description ?? this.description,
      quantityThousandths: quantityThousandths ?? this.quantityThousandths,
      unitPriceMinor: unitPriceMinor ?? this.unitPriceMinor,
      discountBasisPoints: discountBasisPoints ?? this.discountBasisPoints,
      taxKind: taxKind ?? this.taxKind,
      taxRateBasisPoints: taxRateBasisPoints ?? this.taxRateBasisPoints,
      netMinor: netMinor ?? this.netMinor,
      taxMinor: taxMinor ?? this.taxMinor,
      grossMinor: grossMinor ?? this.grossMinor,
    );
  }
}

class InvoiceLineUpdateTable extends _is.UpdateTable<InvoiceLineTable> {
  InvoiceLineUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> invoiceId(
    _is.UuidValue value,
  ) => _is.ColumnValue(
    table.invoiceId,
    value,
  );

  _is.ColumnValue<int, int> position(int value) => _is.ColumnValue(
    table.position,
    value,
  );

  _is.ColumnValue<String, String> description(String value) => _is.ColumnValue(
    table.description,
    value,
  );

  _is.ColumnValue<int, int> quantityThousandths(int value) => _is.ColumnValue(
    table.quantityThousandths,
    value,
  );

  _is.ColumnValue<int, int> unitPriceMinor(int value) => _is.ColumnValue(
    table.unitPriceMinor,
    value,
  );

  _is.ColumnValue<int, int> discountBasisPoints(int value) => _is.ColumnValue(
    table.discountBasisPoints,
    value,
  );

  _is.ColumnValue<_iy90swe7.InvoiceLineTaxKind, _iy90swe7.InvoiceLineTaxKind>
  taxKind(_iy90swe7.InvoiceLineTaxKind value) => _is.ColumnValue(
    table.taxKind,
    value,
  );

  _is.ColumnValue<int, int> taxRateBasisPoints(int value) => _is.ColumnValue(
    table.taxRateBasisPoints,
    value,
  );

  _is.ColumnValue<int, int> netMinor(int value) => _is.ColumnValue(
    table.netMinor,
    value,
  );

  _is.ColumnValue<int, int> taxMinor(int value) => _is.ColumnValue(
    table.taxMinor,
    value,
  );

  _is.ColumnValue<int, int> grossMinor(int value) => _is.ColumnValue(
    table.grossMinor,
    value,
  );
}

class InvoiceLineTable extends _is.Table<_is.UuidValue?> {
  InvoiceLineTable({super.tableRelation}) : super(tableName: 'invoice_line') {
    updateTable = InvoiceLineUpdateTable(this);
    invoiceId = _is.ColumnUuid(
      'invoiceId',
      this,
    );
    position = _is.ColumnInt(
      'position',
      this,
    );
    description = _is.ColumnString(
      'description',
      this,
    );
    quantityThousandths = _is.ColumnInt(
      'quantityThousandths',
      this,
    );
    unitPriceMinor = _is.ColumnInt(
      'unitPriceMinor',
      this,
    );
    discountBasisPoints = _is.ColumnInt(
      'discountBasisPoints',
      this,
      hasDefault: true,
    );
    taxKind = _is.ColumnEnum(
      'taxKind',
      this,
      _is.EnumSerialization.byName,
      hasDefault: true,
    );
    taxRateBasisPoints = _is.ColumnInt(
      'taxRateBasisPoints',
      this,
      hasDefault: true,
    );
    netMinor = _is.ColumnInt(
      'netMinor',
      this,
    );
    taxMinor = _is.ColumnInt(
      'taxMinor',
      this,
    );
    grossMinor = _is.ColumnInt(
      'grossMinor',
      this,
    );
  }

  late final InvoiceLineUpdateTable updateTable;

  late final _is.ColumnUuid invoiceId;

  late final _is.ColumnInt position;

  late final _is.ColumnString description;

  /// Thousandths: 1500 is one and a half.
  late final _is.ColumnInt quantityThousandths;

  late final _is.ColumnInt unitPriceMinor;

  late final _is.ColumnInt discountBasisPoints;

  late final _is.ColumnEnum<_iy90swe7.InvoiceLineTaxKind> taxKind;

  late final _is.ColumnInt taxRateBasisPoints;

  late final _is.ColumnInt netMinor;

  late final _is.ColumnInt taxMinor;

  late final _is.ColumnInt grossMinor;

  @override
  List<_is.Column> get columns => [
    id,
    invoiceId,
    position,
    description,
    quantityThousandths,
    unitPriceMinor,
    discountBasisPoints,
    taxKind,
    taxRateBasisPoints,
    netMinor,
    taxMinor,
    grossMinor,
  ];
}

class InvoiceLineInclude extends _is.IncludeObject {
  InvoiceLineInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => InvoiceLine.t;
}

class InvoiceLineIncludeList extends _is.IncludeList {
  InvoiceLineIncludeList._({
    _is.WhereExpressionBuilder<InvoiceLineTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(InvoiceLine.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => InvoiceLine.t;
}

class InvoiceLineRepository {
  const InvoiceLineRepository._();

  /// Returns a list of [InvoiceLine]s matching the given query parameters.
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
  Future<List<InvoiceLine>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceLineTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceLineTable>? orderBy,
    _is.OrderByListBuilder<InvoiceLineTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<InvoiceLine>(
      where: where?.call(InvoiceLine.t),
      orderBy: orderBy?.call(InvoiceLine.t),
      orderByList: orderByList?.call(InvoiceLine.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [InvoiceLine]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `InvoiceLine.t`.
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
  _ida.Stream<List<InvoiceLine>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceLineTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceLineTable>? orderBy,
    _is.OrderByListBuilder<InvoiceLineTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<InvoiceLine>(
      where: where?.call(InvoiceLine.t),
      orderBy: orderBy?.call(InvoiceLine.t),
      orderByList: orderByList?.call(InvoiceLine.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [InvoiceLine] matching the given query parameters.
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
  Future<InvoiceLine?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceLineTable>? where,
    int? offset,
    _is.OrderByBuilder<InvoiceLineTable>? orderBy,
    _is.OrderByListBuilder<InvoiceLineTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<InvoiceLine>(
      where: where?.call(InvoiceLine.t),
      orderBy: orderBy?.call(InvoiceLine.t),
      orderByList: orderByList?.call(InvoiceLine.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [InvoiceLine] by its [id] or null if no such row exists.
  Future<InvoiceLine?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<InvoiceLine>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [InvoiceLine]s in the list and returns the inserted rows.
  ///
  /// The returned [InvoiceLine]s will have their `id` fields set.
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
  Future<List<InvoiceLine>> insert(
    _is.DatabaseSession session,
    List<InvoiceLine> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<InvoiceLine>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [InvoiceLine] and returns the inserted row.
  ///
  /// The returned [InvoiceLine] will have its `id` field set.
  Future<InvoiceLine> insertRow(
    _is.DatabaseSession session,
    InvoiceLine row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<InvoiceLine>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [InvoiceLine]s in the list and returns the resulting rows.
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
  /// The returned [InvoiceLine]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceLine>> upsert(
    _is.DatabaseSession session,
    List<InvoiceLine> rows, {
    required _is.ColumnSelections<InvoiceLineTable> conflictColumns,
    _is.ColumnSelections<InvoiceLineTable>? updateColumns,
    _is.WhereExpressionBuilder<InvoiceLineTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<InvoiceLine>(
      rows,
      conflictColumns: conflictColumns(InvoiceLine.t),
      updateColumns: updateColumns?.call(InvoiceLine.t),
      updateWhere: updateWhere?.call(InvoiceLine.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [InvoiceLine] and returns the resulting row.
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
  /// The returned [InvoiceLine] will have its `id` field set.
  Future<InvoiceLine?> upsertRow(
    _is.DatabaseSession session,
    InvoiceLine row, {
    required _is.ColumnSelections<InvoiceLineTable> conflictColumns,
    _is.ColumnSelections<InvoiceLineTable>? updateColumns,
    _is.WhereExpressionBuilder<InvoiceLineTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<InvoiceLine>(
      row,
      conflictColumns: conflictColumns(InvoiceLine.t),
      updateColumns: updateColumns?.call(InvoiceLine.t),
      updateWhere: updateWhere?.call(InvoiceLine.t),
      transaction: transaction,
    );
  }

  /// Updates all [InvoiceLine]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceLine>> update(
    _is.DatabaseSession session,
    List<InvoiceLine> rows, {
    _is.ColumnSelections<InvoiceLineTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<InvoiceLine>(
      rows,
      columns: columns?.call(InvoiceLine.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [InvoiceLine]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<InvoiceLine> updateRow(
    _is.DatabaseSession session,
    InvoiceLine row, {
    _is.ColumnSelections<InvoiceLineTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<InvoiceLine>(
      row,
      columns: columns?.call(InvoiceLine.t),
      transaction: transaction,
    );
  }

  /// Updates a single [InvoiceLine] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<InvoiceLine?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<InvoiceLineUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<InvoiceLine>(
      id,
      columnValues: columnValues(InvoiceLine.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [InvoiceLine]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<InvoiceLine>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<InvoiceLineUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<InvoiceLineTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<InvoiceLineTable>? orderBy,
    _is.OrderByListBuilder<InvoiceLineTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<InvoiceLine>(
      columnValues: columnValues(InvoiceLine.t.updateTable),
      where: where(InvoiceLine.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(InvoiceLine.t),
      orderByList: orderByList?.call(InvoiceLine.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [InvoiceLine]s in the list and returns the deleted rows.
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
  Future<List<InvoiceLine>> delete(
    _is.DatabaseSession session,
    List<InvoiceLine> rows, {
    _is.OrderByBuilder<InvoiceLineTable>? orderBy,
    _is.OrderByListBuilder<InvoiceLineTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<InvoiceLine>(
      rows,
      orderBy: orderBy?.call(InvoiceLine.t),
      orderByList: orderByList?.call(InvoiceLine.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [InvoiceLine].
  Future<InvoiceLine> deleteRow(
    _is.DatabaseSession session,
    InvoiceLine row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<InvoiceLine>(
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
  Future<List<InvoiceLine>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<InvoiceLineTable> where,
    _is.OrderByBuilder<InvoiceLineTable>? orderBy,
    _is.OrderByListBuilder<InvoiceLineTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<InvoiceLine>(
      where: where(InvoiceLine.t),
      orderBy: orderBy?.call(InvoiceLine.t),
      orderByList: orderByList?.call(InvoiceLine.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<InvoiceLineTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<InvoiceLine>(
      where: where?.call(InvoiceLine.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [InvoiceLine] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<InvoiceLineTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<InvoiceLine>(
      where: where(InvoiceLine.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
