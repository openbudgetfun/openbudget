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

/// A customer or supplier of an entity: who an invoice is to.
///
/// Invoices copy the customer's details when they are issued, so editing or
/// archiving a contact never changes an invoice already sent.
abstract class Contact
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  Contact._({
    this.id,
    required this.entityId,
    required this.name,
    this.email,
    this.phone,
    this.taxNumber,
    this.addressLines,
    this.city,
    this.region,
    this.postalCode,
    this.countryCode,
    bool? isCustomer,
    bool? isSupplier,
    this.sourceId,
    this.archivedAt,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : isCustomer = isCustomer ?? true,
       isSupplier = isSupplier ?? false,
       createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory Contact({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required String name,
    String? email,
    String? phone,
    String? taxNumber,
    String? addressLines,
    String? city,
    String? region,
    String? postalCode,
    String? countryCode,
    bool? isCustomer,
    bool? isSupplier,
    String? sourceId,
    DateTime? archivedAt,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _ContactImpl;

  factory Contact.fromJson(Map<String, dynamic> jsonSerialization) {
    return Contact(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      name: jsonSerialization['name'] as String,
      email: jsonSerialization['email'] as String?,
      phone: jsonSerialization['phone'] as String?,
      taxNumber: jsonSerialization['taxNumber'] as String?,
      addressLines: jsonSerialization['addressLines'] as String?,
      city: jsonSerialization['city'] as String?,
      region: jsonSerialization['region'] as String?,
      postalCode: jsonSerialization['postalCode'] as String?,
      countryCode: jsonSerialization['countryCode'] as String?,
      isCustomer: jsonSerialization['isCustomer'] == null
          ? null
          : _is.BoolJsonExtension.fromJson(jsonSerialization['isCustomer']),
      isSupplier: jsonSerialization['isSupplier'] == null
          ? null
          : _is.BoolJsonExtension.fromJson(jsonSerialization['isSupplier']),
      sourceId: jsonSerialization['sourceId'] as String?,
      archivedAt: jsonSerialization['archivedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['archivedAt']),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  static final t = ContactTable();

  static const db = ContactRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  /// The name printed on invoices: a person or a business.
  String name;

  /// Where invoices and reminders are emailed.
  String? email;

  String? phone;

  /// The customer's VAT or tax number, for business customers.
  String? taxNumber;

  /// Street lines, one per line.
  String? addressLines;

  String? city;

  String? region;

  String? postalCode;

  /// ISO 3166-1 alpha-2, upper case.
  String? countryCode;

  bool isCustomer;

  bool isSupplier;

  /// The record's id in the tool it was imported from, so a second import
  /// updates instead of duplicating.
  String? sourceId;

  DateTime? archivedAt;

  DateTime createdAt;

  DateTime updatedAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [Contact]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  Contact copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    String? name,
    String? email,
    String? phone,
    String? taxNumber,
    String? addressLines,
    String? city,
    String? region,
    String? postalCode,
    String? countryCode,
    bool? isCustomer,
    bool? isSupplier,
    String? sourceId,
    DateTime? archivedAt = const _is.$UndefinedDateTime(),
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'Contact',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'name': name,
      if (email != null) 'email': email,
      if (phone != null) 'phone': phone,
      if (taxNumber != null) 'taxNumber': taxNumber,
      if (addressLines != null) 'addressLines': addressLines,
      if (city != null) 'city': city,
      if (region != null) 'region': region,
      if (postalCode != null) 'postalCode': postalCode,
      if (countryCode != null) 'countryCode': countryCode,
      'isCustomer': isCustomer,
      'isSupplier': isSupplier,
      if (sourceId != null) 'sourceId': sourceId,
      if (archivedAt != null) 'archivedAt': archivedAt?.toJson(),
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'Contact',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'name': name,
      if (email != null) 'email': email,
      if (phone != null) 'phone': phone,
      if (taxNumber != null) 'taxNumber': taxNumber,
      if (addressLines != null) 'addressLines': addressLines,
      if (city != null) 'city': city,
      if (region != null) 'region': region,
      if (postalCode != null) 'postalCode': postalCode,
      if (countryCode != null) 'countryCode': countryCode,
      'isCustomer': isCustomer,
      'isSupplier': isSupplier,
      if (sourceId != null) 'sourceId': sourceId,
      if (archivedAt != null) 'archivedAt': archivedAt?.toJson(),
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  static ContactInclude include() {
    return ContactInclude._();
  }

  static ContactIncludeList includeList({
    _is.WhereExpressionBuilder<ContactTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ContactTable>? orderBy,
    _is.OrderByListBuilder<ContactTable>? orderByList,
    ContactInclude? include,
  }) {
    return ContactIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(Contact.t),
      orderByList: orderByList?.call(Contact.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ContactImpl extends Contact {
  _ContactImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required String name,
    String? email,
    String? phone,
    String? taxNumber,
    String? addressLines,
    String? city,
    String? region,
    String? postalCode,
    String? countryCode,
    bool? isCustomer,
    bool? isSupplier,
    String? sourceId,
    DateTime? archivedAt,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         name: name,
         email: email,
         phone: phone,
         taxNumber: taxNumber,
         addressLines: addressLines,
         city: city,
         region: region,
         postalCode: postalCode,
         countryCode: countryCode,
         isCustomer: isCustomer,
         isSupplier: isSupplier,
         sourceId: sourceId,
         archivedAt: archivedAt,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [Contact]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  Contact copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    String? name,
    Object? email = _Undefined,
    Object? phone = _Undefined,
    Object? taxNumber = _Undefined,
    Object? addressLines = _Undefined,
    Object? city = _Undefined,
    Object? region = _Undefined,
    Object? postalCode = _Undefined,
    Object? countryCode = _Undefined,
    bool? isCustomer,
    bool? isSupplier,
    Object? sourceId = _Undefined,
    DateTime? archivedAt = const _is.$UndefinedDateTime(),
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return Contact(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      name: name ?? this.name,
      email: email is String? ? email : this.email,
      phone: phone is String? ? phone : this.phone,
      taxNumber: taxNumber is String? ? taxNumber : this.taxNumber,
      addressLines: addressLines is String? ? addressLines : this.addressLines,
      city: city is String? ? city : this.city,
      region: region is String? ? region : this.region,
      postalCode: postalCode is String? ? postalCode : this.postalCode,
      countryCode: countryCode is String? ? countryCode : this.countryCode,
      isCustomer: isCustomer ?? this.isCustomer,
      isSupplier: isSupplier ?? this.isSupplier,
      sourceId: sourceId is String? ? sourceId : this.sourceId,
      archivedAt: archivedAt is _is.UndefinedSentinel
          ? this.archivedAt
          : archivedAt,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}

class ContactUpdateTable extends _is.UpdateTable<ContactTable> {
  ContactUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<String, String> name(String value) => _is.ColumnValue(
    table.name,
    value,
  );

  _is.ColumnValue<String, String> email(String? value) => _is.ColumnValue(
    table.email,
    value,
  );

  _is.ColumnValue<String, String> phone(String? value) => _is.ColumnValue(
    table.phone,
    value,
  );

  _is.ColumnValue<String, String> taxNumber(String? value) => _is.ColumnValue(
    table.taxNumber,
    value,
  );

  _is.ColumnValue<String, String> addressLines(String? value) =>
      _is.ColumnValue(
        table.addressLines,
        value,
      );

  _is.ColumnValue<String, String> city(String? value) => _is.ColumnValue(
    table.city,
    value,
  );

  _is.ColumnValue<String, String> region(String? value) => _is.ColumnValue(
    table.region,
    value,
  );

  _is.ColumnValue<String, String> postalCode(String? value) => _is.ColumnValue(
    table.postalCode,
    value,
  );

  _is.ColumnValue<String, String> countryCode(String? value) => _is.ColumnValue(
    table.countryCode,
    value,
  );

  _is.ColumnValue<bool, bool> isCustomer(bool value) => _is.ColumnValue(
    table.isCustomer,
    value,
  );

  _is.ColumnValue<bool, bool> isSupplier(bool value) => _is.ColumnValue(
    table.isSupplier,
    value,
  );

  _is.ColumnValue<String, String> sourceId(String? value) => _is.ColumnValue(
    table.sourceId,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> archivedAt(DateTime? value) =>
      _is.ColumnValue(
        table.archivedAt,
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

class ContactTable extends _is.Table<_is.UuidValue?> {
  ContactTable({super.tableRelation}) : super(tableName: 'contact') {
    updateTable = ContactUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    name = _is.ColumnString(
      'name',
      this,
    );
    email = _is.ColumnString(
      'email',
      this,
    );
    phone = _is.ColumnString(
      'phone',
      this,
    );
    taxNumber = _is.ColumnString(
      'taxNumber',
      this,
    );
    addressLines = _is.ColumnString(
      'addressLines',
      this,
    );
    city = _is.ColumnString(
      'city',
      this,
    );
    region = _is.ColumnString(
      'region',
      this,
    );
    postalCode = _is.ColumnString(
      'postalCode',
      this,
    );
    countryCode = _is.ColumnString(
      'countryCode',
      this,
    );
    isCustomer = _is.ColumnBool(
      'isCustomer',
      this,
      hasDefault: true,
    );
    isSupplier = _is.ColumnBool(
      'isSupplier',
      this,
      hasDefault: true,
    );
    sourceId = _is.ColumnString(
      'sourceId',
      this,
    );
    archivedAt = _is.ColumnDateTime(
      'archivedAt',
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

  late final ContactUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  /// The name printed on invoices: a person or a business.
  late final _is.ColumnString name;

  /// Where invoices and reminders are emailed.
  late final _is.ColumnString email;

  late final _is.ColumnString phone;

  /// The customer's VAT or tax number, for business customers.
  late final _is.ColumnString taxNumber;

  /// Street lines, one per line.
  late final _is.ColumnString addressLines;

  late final _is.ColumnString city;

  late final _is.ColumnString region;

  late final _is.ColumnString postalCode;

  /// ISO 3166-1 alpha-2, upper case.
  late final _is.ColumnString countryCode;

  late final _is.ColumnBool isCustomer;

  late final _is.ColumnBool isSupplier;

  /// The record's id in the tool it was imported from, so a second import
  /// updates instead of duplicating.
  late final _is.ColumnString sourceId;

  late final _is.ColumnDateTime archivedAt;

  late final _is.ColumnDateTime createdAt;

  late final _is.ColumnDateTime updatedAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    name,
    email,
    phone,
    taxNumber,
    addressLines,
    city,
    region,
    postalCode,
    countryCode,
    isCustomer,
    isSupplier,
    sourceId,
    archivedAt,
    createdAt,
    updatedAt,
  ];
}

class ContactInclude extends _is.IncludeObject {
  ContactInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => Contact.t;
}

class ContactIncludeList extends _is.IncludeList {
  ContactIncludeList._({
    _is.WhereExpressionBuilder<ContactTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(Contact.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => Contact.t;
}

class ContactRepository {
  const ContactRepository._();

  /// Returns a list of [Contact]s matching the given query parameters.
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
  Future<List<Contact>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ContactTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ContactTable>? orderBy,
    _is.OrderByListBuilder<ContactTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<Contact>(
      where: where?.call(Contact.t),
      orderBy: orderBy?.call(Contact.t),
      orderByList: orderByList?.call(Contact.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [Contact]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `Contact.t`.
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
  _ida.Stream<List<Contact>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ContactTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ContactTable>? orderBy,
    _is.OrderByListBuilder<ContactTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<Contact>(
      where: where?.call(Contact.t),
      orderBy: orderBy?.call(Contact.t),
      orderByList: orderByList?.call(Contact.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [Contact] matching the given query parameters.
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
  Future<Contact?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ContactTable>? where,
    int? offset,
    _is.OrderByBuilder<ContactTable>? orderBy,
    _is.OrderByListBuilder<ContactTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<Contact>(
      where: where?.call(Contact.t),
      orderBy: orderBy?.call(Contact.t),
      orderByList: orderByList?.call(Contact.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [Contact] by its [id] or null if no such row exists.
  Future<Contact?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<Contact>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [Contact]s in the list and returns the inserted rows.
  ///
  /// The returned [Contact]s will have their `id` fields set.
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
  Future<List<Contact>> insert(
    _is.DatabaseSession session,
    List<Contact> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<Contact>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [Contact] and returns the inserted row.
  ///
  /// The returned [Contact] will have its `id` field set.
  Future<Contact> insertRow(
    _is.DatabaseSession session,
    Contact row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<Contact>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [Contact]s in the list and returns the resulting rows.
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
  /// The returned [Contact]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Contact>> upsert(
    _is.DatabaseSession session,
    List<Contact> rows, {
    required _is.ColumnSelections<ContactTable> conflictColumns,
    _is.ColumnSelections<ContactTable>? updateColumns,
    _is.WhereExpressionBuilder<ContactTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<Contact>(
      rows,
      conflictColumns: conflictColumns(Contact.t),
      updateColumns: updateColumns?.call(Contact.t),
      updateWhere: updateWhere?.call(Contact.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [Contact] and returns the resulting row.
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
  /// The returned [Contact] will have its `id` field set.
  Future<Contact?> upsertRow(
    _is.DatabaseSession session,
    Contact row, {
    required _is.ColumnSelections<ContactTable> conflictColumns,
    _is.ColumnSelections<ContactTable>? updateColumns,
    _is.WhereExpressionBuilder<ContactTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<Contact>(
      row,
      conflictColumns: conflictColumns(Contact.t),
      updateColumns: updateColumns?.call(Contact.t),
      updateWhere: updateWhere?.call(Contact.t),
      transaction: transaction,
    );
  }

  /// Updates all [Contact]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Contact>> update(
    _is.DatabaseSession session,
    List<Contact> rows, {
    _is.ColumnSelections<ContactTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<Contact>(
      rows,
      columns: columns?.call(Contact.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [Contact]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<Contact> updateRow(
    _is.DatabaseSession session,
    Contact row, {
    _is.ColumnSelections<ContactTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<Contact>(
      row,
      columns: columns?.call(Contact.t),
      transaction: transaction,
    );
  }

  /// Updates a single [Contact] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<Contact?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<ContactUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<Contact>(
      id,
      columnValues: columnValues(Contact.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [Contact]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Contact>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<ContactUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<ContactTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ContactTable>? orderBy,
    _is.OrderByListBuilder<ContactTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<Contact>(
      columnValues: columnValues(Contact.t.updateTable),
      where: where(Contact.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(Contact.t),
      orderByList: orderByList?.call(Contact.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [Contact]s in the list and returns the deleted rows.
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
  Future<List<Contact>> delete(
    _is.DatabaseSession session,
    List<Contact> rows, {
    _is.OrderByBuilder<ContactTable>? orderBy,
    _is.OrderByListBuilder<ContactTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<Contact>(
      rows,
      orderBy: orderBy?.call(Contact.t),
      orderByList: orderByList?.call(Contact.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [Contact].
  Future<Contact> deleteRow(
    _is.DatabaseSession session,
    Contact row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<Contact>(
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
  Future<List<Contact>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<ContactTable> where,
    _is.OrderByBuilder<ContactTable>? orderBy,
    _is.OrderByListBuilder<ContactTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<Contact>(
      where: where(Contact.t),
      orderBy: orderBy?.call(Contact.t),
      orderByList: orderByList?.call(Contact.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ContactTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<Contact>(
      where: where?.call(Contact.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [Contact] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<ContactTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<Contact>(
      where: where(Contact.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
