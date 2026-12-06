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

import '../receipts/receipt_review.dart' as _i0jtpr6i;

/// A private original staged for review, linked to one journal, or kept in the inbox.
abstract class ReceiptAttachment
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  ReceiptAttachment._({
    this.id,
    required this.entityId,
    this.journalId,
    required this.fileName,
    required this.mimeType,
    required this.sizeBytes,
    this.expiresAt,
    bool? inboxUpload,
    this.inboxKeptAt,
    this.digest,
    this.storagePath,
    bool? optimized,
    this.originalSizeBytes,
    this.review,
    this.title,
    this.pageCount,
    this.readDate,
    bool? read,
    DateTime? createdAt,
  }) : inboxUpload = inboxUpload ?? false,
       optimized = optimized ?? false,
       read = read ?? false,
       createdAt = createdAt ?? DateTime.now();

  factory ReceiptAttachment({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    _is.UuidValue? journalId,
    required String fileName,
    required String mimeType,
    required int sizeBytes,
    DateTime? expiresAt,
    bool? inboxUpload,
    DateTime? inboxKeptAt,
    String? digest,
    String? storagePath,
    bool? optimized,
    int? originalSizeBytes,
    _i0jtpr6i.ReceiptReview? review,
    String? title,
    int? pageCount,
    DateTime? readDate,
    bool? read,
    DateTime? createdAt,
  }) = _ReceiptAttachmentImpl;

  factory ReceiptAttachment.fromJson(Map<String, dynamic> jsonSerialization) {
    return ReceiptAttachment(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      journalId: jsonSerialization['journalId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['journalId']),
      fileName: jsonSerialization['fileName'] as String,
      mimeType: jsonSerialization['mimeType'] as String,
      sizeBytes: jsonSerialization['sizeBytes'] as int,
      expiresAt: jsonSerialization['expiresAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['expiresAt']),
      inboxUpload: jsonSerialization['inboxUpload'] == null
          ? null
          : _is.BoolJsonExtension.fromJson(jsonSerialization['inboxUpload']),
      inboxKeptAt: jsonSerialization['inboxKeptAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(
              jsonSerialization['inboxKeptAt'],
            ),
      digest: jsonSerialization['digest'] as String?,
      storagePath: jsonSerialization['storagePath'] as String?,
      optimized: jsonSerialization['optimized'] == null
          ? null
          : _is.BoolJsonExtension.fromJson(jsonSerialization['optimized']),
      originalSizeBytes: jsonSerialization['originalSizeBytes'] as int?,
      review: jsonSerialization['review'] == null
          ? null
          : _is0sbm8r.Protocol().deserialize<_i0jtpr6i.ReceiptReview>(
              jsonSerialization['review'],
            ),
      title: jsonSerialization['title'] as String?,
      pageCount: jsonSerialization['pageCount'] as int?,
      readDate: jsonSerialization['readDate'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['readDate']),
      read: jsonSerialization['read'] == null
          ? null
          : _is.BoolJsonExtension.fromJson(jsonSerialization['read']),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
    );
  }

  static final t = ReceiptAttachmentTable();

  static const db = ReceiptAttachmentRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  _is.UuidValue? journalId;

  String fileName;

  String mimeType;

  int sizeBytes;

  /// Null once this original has been linked or kept.
  DateTime? expiresAt;

  /// The upload was requested by the personal inbox flow.
  bool inboxUpload;

  /// Set only after a verified original has been kept in the inbox.
  DateTime? inboxKeptAt;

  /// SHA-256 of the immutable stored original (or optimised image).
  String? digest;

  /// The private storage object that holds the kept bytes. Null while staged
  /// and for originals kept exactly at the upload path.
  String? storagePath;

  /// True when the stored photo was normalised to a compact image. Prior
  /// originals keep false and their exact uploaded bytes.
  bool optimized;

  /// The uploaded photo's size before normalisation, when optimized is true.
  int? originalSizeBytes;

  _i0jtpr6i.ReceiptReview? review;

  /// The name shown in Documents. Null shows [fileName].
  String? title;

  /// Pages in a scanned PDF, as the scanner counted them. Null for photos
  /// and for files kept before multi-page scanning.
  int? pageCount;

  /// The date read from the document by the last suggestion pass, at UTC
  /// midnight, so later suggestions need not read it again.
  DateTime? readDate;

  /// True once a suggestion pass has read this document, even when it found
  /// nothing.
  bool read;

  DateTime createdAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [ReceiptAttachment]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  ReceiptAttachment copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? journalId = const _is.$UndefinedUuidValue(),
    String? fileName,
    String? mimeType,
    int? sizeBytes,
    DateTime? expiresAt = const _is.$UndefinedDateTime(),
    bool? inboxUpload,
    DateTime? inboxKeptAt = const _is.$UndefinedDateTime(),
    String? digest,
    String? storagePath,
    bool? optimized,
    int? originalSizeBytes,
    _i0jtpr6i.ReceiptReview? review =
        const _UndefinedReceiptAttachment$review(),
    String? title,
    int? pageCount,
    DateTime? readDate = const _is.$UndefinedDateTime(),
    bool? read,
    DateTime? createdAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ReceiptAttachment',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      if (journalId != null) 'journalId': journalId?.toJson(),
      'fileName': fileName,
      'mimeType': mimeType,
      'sizeBytes': sizeBytes,
      if (expiresAt != null) 'expiresAt': expiresAt?.toJson(),
      'inboxUpload': inboxUpload,
      if (inboxKeptAt != null) 'inboxKeptAt': inboxKeptAt?.toJson(),
      if (digest != null) 'digest': digest,
      if (storagePath != null) 'storagePath': storagePath,
      'optimized': optimized,
      if (originalSizeBytes != null) 'originalSizeBytes': originalSizeBytes,
      if (review != null) 'review': review?.toJson(),
      if (title != null) 'title': title,
      if (pageCount != null) 'pageCount': pageCount,
      if (readDate != null) 'readDate': readDate?.toJson(),
      'read': read,
      'createdAt': createdAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {};
  }

  static ReceiptAttachmentInclude include() {
    return ReceiptAttachmentInclude._();
  }

  static ReceiptAttachmentIncludeList includeList({
    _is.WhereExpressionBuilder<ReceiptAttachmentTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ReceiptAttachmentTable>? orderBy,
    _is.OrderByListBuilder<ReceiptAttachmentTable>? orderByList,
    ReceiptAttachmentInclude? include,
  }) {
    return ReceiptAttachmentIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(ReceiptAttachment.t),
      orderByList: orderByList?.call(ReceiptAttachment.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _UndefinedReceiptAttachment$review extends _is.UndefinedSentinel
    implements _i0jtpr6i.ReceiptReview {
  const _UndefinedReceiptAttachment$review();
}

class _ReceiptAttachmentImpl extends ReceiptAttachment {
  _ReceiptAttachmentImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    _is.UuidValue? journalId,
    required String fileName,
    required String mimeType,
    required int sizeBytes,
    DateTime? expiresAt,
    bool? inboxUpload,
    DateTime? inboxKeptAt,
    String? digest,
    String? storagePath,
    bool? optimized,
    int? originalSizeBytes,
    _i0jtpr6i.ReceiptReview? review,
    String? title,
    int? pageCount,
    DateTime? readDate,
    bool? read,
    DateTime? createdAt,
  }) : super._(
         id: id,
         entityId: entityId,
         journalId: journalId,
         fileName: fileName,
         mimeType: mimeType,
         sizeBytes: sizeBytes,
         expiresAt: expiresAt,
         inboxUpload: inboxUpload,
         inboxKeptAt: inboxKeptAt,
         digest: digest,
         storagePath: storagePath,
         optimized: optimized,
         originalSizeBytes: originalSizeBytes,
         review: review,
         title: title,
         pageCount: pageCount,
         readDate: readDate,
         read: read,
         createdAt: createdAt,
       );

  /// Returns a shallow copy of this [ReceiptAttachment]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  ReceiptAttachment copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _is.UuidValue? journalId = const _is.$UndefinedUuidValue(),
    String? fileName,
    String? mimeType,
    int? sizeBytes,
    DateTime? expiresAt = const _is.$UndefinedDateTime(),
    bool? inboxUpload,
    DateTime? inboxKeptAt = const _is.$UndefinedDateTime(),
    Object? digest = _Undefined,
    Object? storagePath = _Undefined,
    bool? optimized,
    Object? originalSizeBytes = _Undefined,
    _i0jtpr6i.ReceiptReview? review =
        const _UndefinedReceiptAttachment$review(),
    Object? title = _Undefined,
    Object? pageCount = _Undefined,
    DateTime? readDate = const _is.$UndefinedDateTime(),
    bool? read,
    DateTime? createdAt,
  }) {
    return ReceiptAttachment(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      journalId: journalId is _is.UndefinedSentinel
          ? this.journalId
          : journalId,
      fileName: fileName ?? this.fileName,
      mimeType: mimeType ?? this.mimeType,
      sizeBytes: sizeBytes ?? this.sizeBytes,
      expiresAt: expiresAt is _is.UndefinedSentinel
          ? this.expiresAt
          : expiresAt,
      inboxUpload: inboxUpload ?? this.inboxUpload,
      inboxKeptAt: inboxKeptAt is _is.UndefinedSentinel
          ? this.inboxKeptAt
          : inboxKeptAt,
      digest: digest is String? ? digest : this.digest,
      storagePath: storagePath is String? ? storagePath : this.storagePath,
      optimized: optimized ?? this.optimized,
      originalSizeBytes: originalSizeBytes is int?
          ? originalSizeBytes
          : this.originalSizeBytes,
      review: review is _is.UndefinedSentinel
          ? this.review?.copyWith()
          : review,
      title: title is String? ? title : this.title,
      pageCount: pageCount is int? ? pageCount : this.pageCount,
      readDate: readDate is _is.UndefinedSentinel ? this.readDate : readDate,
      read: read ?? this.read,
      createdAt: createdAt ?? this.createdAt,
    );
  }
}

class ReceiptAttachmentUpdateTable
    extends _is.UpdateTable<ReceiptAttachmentTable> {
  ReceiptAttachmentUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> journalId(
    _is.UuidValue? value,
  ) => _is.ColumnValue(
    table.journalId,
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

  _is.ColumnValue<bool, bool> inboxUpload(bool value) => _is.ColumnValue(
    table.inboxUpload,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> inboxKeptAt(DateTime? value) =>
      _is.ColumnValue(
        table.inboxKeptAt,
        value,
      );

  _is.ColumnValue<String, String> digest(String? value) => _is.ColumnValue(
    table.digest,
    value,
  );

  _is.ColumnValue<String, String> storagePath(String? value) => _is.ColumnValue(
    table.storagePath,
    value,
  );

  _is.ColumnValue<bool, bool> optimized(bool value) => _is.ColumnValue(
    table.optimized,
    value,
  );

  _is.ColumnValue<int, int> originalSizeBytes(int? value) => _is.ColumnValue(
    table.originalSizeBytes,
    value,
  );

  _is.ColumnValue<_i0jtpr6i.ReceiptReview, _i0jtpr6i.ReceiptReview> review(
    _i0jtpr6i.ReceiptReview? value,
  ) => _is.ColumnValue(
    table.review,
    value,
  );

  _is.ColumnValue<String, String> title(String? value) => _is.ColumnValue(
    table.title,
    value,
  );

  _is.ColumnValue<int, int> pageCount(int? value) => _is.ColumnValue(
    table.pageCount,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> readDate(DateTime? value) =>
      _is.ColumnValue(
        table.readDate,
        value,
      );

  _is.ColumnValue<bool, bool> read(bool value) => _is.ColumnValue(
    table.read,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );
}

class ReceiptAttachmentTable extends _is.Table<_is.UuidValue?> {
  ReceiptAttachmentTable({super.tableRelation})
    : super(tableName: 'receipt_attachment') {
    updateTable = ReceiptAttachmentUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    journalId = _is.ColumnUuid(
      'journalId',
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
    inboxUpload = _is.ColumnBool(
      'inboxUpload',
      this,
      hasDefault: true,
    );
    inboxKeptAt = _is.ColumnDateTime(
      'inboxKeptAt',
      this,
    );
    digest = _is.ColumnString(
      'digest',
      this,
    );
    storagePath = _is.ColumnString(
      'storagePath',
      this,
    );
    optimized = _is.ColumnBool(
      'optimized',
      this,
      hasDefault: true,
    );
    originalSizeBytes = _is.ColumnInt(
      'originalSizeBytes',
      this,
    );
    review = _is.ColumnSerializable<_i0jtpr6i.ReceiptReview>(
      'review',
      this,
    );
    title = _is.ColumnString(
      'title',
      this,
    );
    pageCount = _is.ColumnInt(
      'pageCount',
      this,
    );
    readDate = _is.ColumnDateTime(
      'readDate',
      this,
    );
    read = _is.ColumnBool(
      'read',
      this,
      hasDefault: true,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
  }

  late final ReceiptAttachmentUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  late final _is.ColumnUuid journalId;

  late final _is.ColumnString fileName;

  late final _is.ColumnString mimeType;

  late final _is.ColumnInt sizeBytes;

  /// Null once this original has been linked or kept.
  late final _is.ColumnDateTime expiresAt;

  /// The upload was requested by the personal inbox flow.
  late final _is.ColumnBool inboxUpload;

  /// Set only after a verified original has been kept in the inbox.
  late final _is.ColumnDateTime inboxKeptAt;

  /// SHA-256 of the immutable stored original (or optimised image).
  late final _is.ColumnString digest;

  /// The private storage object that holds the kept bytes. Null while staged
  /// and for originals kept exactly at the upload path.
  late final _is.ColumnString storagePath;

  /// True when the stored photo was normalised to a compact image. Prior
  /// originals keep false and their exact uploaded bytes.
  late final _is.ColumnBool optimized;

  /// The uploaded photo's size before normalisation, when optimized is true.
  late final _is.ColumnInt originalSizeBytes;

  late final _is.ColumnSerializable<_i0jtpr6i.ReceiptReview> review;

  /// The name shown in Documents. Null shows [fileName].
  late final _is.ColumnString title;

  /// Pages in a scanned PDF, as the scanner counted them. Null for photos
  /// and for files kept before multi-page scanning.
  late final _is.ColumnInt pageCount;

  /// The date read from the document by the last suggestion pass, at UTC
  /// midnight, so later suggestions need not read it again.
  late final _is.ColumnDateTime readDate;

  /// True once a suggestion pass has read this document, even when it found
  /// nothing.
  late final _is.ColumnBool read;

  late final _is.ColumnDateTime createdAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    journalId,
    fileName,
    mimeType,
    sizeBytes,
    expiresAt,
    inboxUpload,
    inboxKeptAt,
    digest,
    storagePath,
    optimized,
    originalSizeBytes,
    review,
    title,
    pageCount,
    readDate,
    read,
    createdAt,
  ];
}

class ReceiptAttachmentInclude extends _is.IncludeObject {
  ReceiptAttachmentInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => ReceiptAttachment.t;
}

class ReceiptAttachmentIncludeList extends _is.IncludeList {
  ReceiptAttachmentIncludeList._({
    _is.WhereExpressionBuilder<ReceiptAttachmentTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(ReceiptAttachment.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => ReceiptAttachment.t;
}

class ReceiptAttachmentRepository {
  const ReceiptAttachmentRepository._();

  /// Returns a list of [ReceiptAttachment]s matching the given query parameters.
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
  Future<List<ReceiptAttachment>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ReceiptAttachmentTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ReceiptAttachmentTable>? orderBy,
    _is.OrderByListBuilder<ReceiptAttachmentTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<ReceiptAttachment>(
      where: where?.call(ReceiptAttachment.t),
      orderBy: orderBy?.call(ReceiptAttachment.t),
      orderByList: orderByList?.call(ReceiptAttachment.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [ReceiptAttachment]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `ReceiptAttachment.t`.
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
  _ida.Stream<List<ReceiptAttachment>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ReceiptAttachmentTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ReceiptAttachmentTable>? orderBy,
    _is.OrderByListBuilder<ReceiptAttachmentTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<ReceiptAttachment>(
      where: where?.call(ReceiptAttachment.t),
      orderBy: orderBy?.call(ReceiptAttachment.t),
      orderByList: orderByList?.call(ReceiptAttachment.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [ReceiptAttachment] matching the given query parameters.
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
  Future<ReceiptAttachment?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ReceiptAttachmentTable>? where,
    int? offset,
    _is.OrderByBuilder<ReceiptAttachmentTable>? orderBy,
    _is.OrderByListBuilder<ReceiptAttachmentTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<ReceiptAttachment>(
      where: where?.call(ReceiptAttachment.t),
      orderBy: orderBy?.call(ReceiptAttachment.t),
      orderByList: orderByList?.call(ReceiptAttachment.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [ReceiptAttachment] by its [id] or null if no such row exists.
  Future<ReceiptAttachment?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<ReceiptAttachment>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [ReceiptAttachment]s in the list and returns the inserted rows.
  ///
  /// The returned [ReceiptAttachment]s will have their `id` fields set.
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
  Future<List<ReceiptAttachment>> insert(
    _is.DatabaseSession session,
    List<ReceiptAttachment> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<ReceiptAttachment>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [ReceiptAttachment] and returns the inserted row.
  ///
  /// The returned [ReceiptAttachment] will have its `id` field set.
  Future<ReceiptAttachment> insertRow(
    _is.DatabaseSession session,
    ReceiptAttachment row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<ReceiptAttachment>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [ReceiptAttachment]s in the list and returns the resulting rows.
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
  /// The returned [ReceiptAttachment]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<ReceiptAttachment>> upsert(
    _is.DatabaseSession session,
    List<ReceiptAttachment> rows, {
    required _is.ColumnSelections<ReceiptAttachmentTable> conflictColumns,
    _is.ColumnSelections<ReceiptAttachmentTable>? updateColumns,
    _is.WhereExpressionBuilder<ReceiptAttachmentTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<ReceiptAttachment>(
      rows,
      conflictColumns: conflictColumns(ReceiptAttachment.t),
      updateColumns: updateColumns?.call(ReceiptAttachment.t),
      updateWhere: updateWhere?.call(ReceiptAttachment.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [ReceiptAttachment] and returns the resulting row.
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
  /// The returned [ReceiptAttachment] will have its `id` field set.
  Future<ReceiptAttachment?> upsertRow(
    _is.DatabaseSession session,
    ReceiptAttachment row, {
    required _is.ColumnSelections<ReceiptAttachmentTable> conflictColumns,
    _is.ColumnSelections<ReceiptAttachmentTable>? updateColumns,
    _is.WhereExpressionBuilder<ReceiptAttachmentTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<ReceiptAttachment>(
      row,
      conflictColumns: conflictColumns(ReceiptAttachment.t),
      updateColumns: updateColumns?.call(ReceiptAttachment.t),
      updateWhere: updateWhere?.call(ReceiptAttachment.t),
      transaction: transaction,
    );
  }

  /// Updates all [ReceiptAttachment]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<ReceiptAttachment>> update(
    _is.DatabaseSession session,
    List<ReceiptAttachment> rows, {
    _is.ColumnSelections<ReceiptAttachmentTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<ReceiptAttachment>(
      rows,
      columns: columns?.call(ReceiptAttachment.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [ReceiptAttachment]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<ReceiptAttachment> updateRow(
    _is.DatabaseSession session,
    ReceiptAttachment row, {
    _is.ColumnSelections<ReceiptAttachmentTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<ReceiptAttachment>(
      row,
      columns: columns?.call(ReceiptAttachment.t),
      transaction: transaction,
    );
  }

  /// Updates a single [ReceiptAttachment] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<ReceiptAttachment?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<ReceiptAttachmentUpdateTable>
    columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<ReceiptAttachment>(
      id,
      columnValues: columnValues(ReceiptAttachment.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [ReceiptAttachment]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<ReceiptAttachment>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<ReceiptAttachmentUpdateTable>
    columnValues,
    required _is.WhereExpressionBuilder<ReceiptAttachmentTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<ReceiptAttachmentTable>? orderBy,
    _is.OrderByListBuilder<ReceiptAttachmentTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<ReceiptAttachment>(
      columnValues: columnValues(ReceiptAttachment.t.updateTable),
      where: where(ReceiptAttachment.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(ReceiptAttachment.t),
      orderByList: orderByList?.call(ReceiptAttachment.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [ReceiptAttachment]s in the list and returns the deleted rows.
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
  Future<List<ReceiptAttachment>> delete(
    _is.DatabaseSession session,
    List<ReceiptAttachment> rows, {
    _is.OrderByBuilder<ReceiptAttachmentTable>? orderBy,
    _is.OrderByListBuilder<ReceiptAttachmentTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<ReceiptAttachment>(
      rows,
      orderBy: orderBy?.call(ReceiptAttachment.t),
      orderByList: orderByList?.call(ReceiptAttachment.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [ReceiptAttachment].
  Future<ReceiptAttachment> deleteRow(
    _is.DatabaseSession session,
    ReceiptAttachment row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<ReceiptAttachment>(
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
  Future<List<ReceiptAttachment>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<ReceiptAttachmentTable> where,
    _is.OrderByBuilder<ReceiptAttachmentTable>? orderBy,
    _is.OrderByListBuilder<ReceiptAttachmentTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<ReceiptAttachment>(
      where: where(ReceiptAttachment.t),
      orderBy: orderBy?.call(ReceiptAttachment.t),
      orderByList: orderByList?.call(ReceiptAttachment.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<ReceiptAttachmentTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<ReceiptAttachment>(
      where: where?.call(ReceiptAttachment.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [ReceiptAttachment] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<ReceiptAttachmentTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<ReceiptAttachment>(
      where: where(ReceiptAttachment.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
