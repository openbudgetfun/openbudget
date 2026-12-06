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

import 'package:openbudget_core/openbudget_core.dart' as _ifz8weqz;
import 'package:openbudget_server/src/generated/protocol.dart' as _is0sbm8r;
import 'package:serverpod/serverpod.dart' as _is;

/// A fine, penalty or fee letter the person is tracking: what it is, what
/// it costs at each date, and the dated actions on it. Reminders come from
/// its stages and deadlines (docs/fines-and-deadlines.md).
abstract class Notice
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
  Notice._({
    this.id,
    required this.entityId,
    required this.kind,
    _ifz8weqz.NoticeStatus? status,
    required this.issuer,
    this.reference,
    required this.currencyCode,
    required this.fullAmountMinor,
    required this.issuedOn,
    this.offenceOn,
    required this.stages,
    required this.deadlines,
    this.appealTo,
    this.steps,
    this.paidMinor,
    this.paidOn,
    bool? remindByEmail,
    this.lastRemindedOn,
    this.note,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : status = status ?? _ifz8weqz.NoticeStatus.open,
       remindByEmail = remindByEmail ?? true,
       createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory Notice({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required _ifz8weqz.NoticeKind kind,
    _ifz8weqz.NoticeStatus? status,
    required String issuer,
    String? reference,
    required String currencyCode,
    required int fullAmountMinor,
    required DateTime issuedOn,
    DateTime? offenceOn,
    required List<_ifz8weqz.NoticeStage> stages,
    required List<_ifz8weqz.NoticeDeadline> deadlines,
    String? appealTo,
    List<String>? steps,
    int? paidMinor,
    DateTime? paidOn,
    bool? remindByEmail,
    DateTime? lastRemindedOn,
    String? note,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _NoticeImpl;

  factory Notice.fromJson(Map<String, dynamic> jsonSerialization) {
    return Notice(
      id: jsonSerialization['id'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _is.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      kind: _ifz8weqz.NoticeKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      status: jsonSerialization['status'] == null
          ? null
          : _ifz8weqz.NoticeStatus.fromJson(
              (jsonSerialization['status'] as String),
            ),
      issuer: jsonSerialization['issuer'] as String,
      reference: jsonSerialization['reference'] as String?,
      currencyCode: jsonSerialization['currencyCode'] as String,
      fullAmountMinor: jsonSerialization['fullAmountMinor'] as int,
      issuedOn: _is.DateTimeJsonExtension.fromJson(
        jsonSerialization['issuedOn'],
      ),
      offenceOn: jsonSerialization['offenceOn'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['offenceOn']),
      stages: _is0sbm8r.Protocol().deserialize<List<_ifz8weqz.NoticeStage>>(
        jsonSerialization['stages'],
      ),
      deadlines: _is0sbm8r.Protocol()
          .deserialize<List<_ifz8weqz.NoticeDeadline>>(
            jsonSerialization['deadlines'],
          ),
      appealTo: jsonSerialization['appealTo'] as String?,
      steps: jsonSerialization['steps'] == null
          ? null
          : _is0sbm8r.Protocol().deserialize<List<String>>(
              jsonSerialization['steps'],
            ),
      paidMinor: jsonSerialization['paidMinor'] as int?,
      paidOn: jsonSerialization['paidOn'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['paidOn']),
      remindByEmail: jsonSerialization['remindByEmail'] == null
          ? null
          : _is.BoolJsonExtension.fromJson(jsonSerialization['remindByEmail']),
      lastRemindedOn: jsonSerialization['lastRemindedOn'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(
              jsonSerialization['lastRemindedOn'],
            ),
      note: jsonSerialization['note'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  static final t = NoticeTable();

  static const db = NoticeRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue entityId;

  _ifz8weqz.NoticeKind kind;

  _ifz8weqz.NoticeStatus status;

  /// Who sent it, as printed: a council, an operator, a police force, a
  /// lender or a bank.
  String issuer;

  /// The notice, PCN or account reference, as printed.
  String? reference;

  /// ISO 4217 currency of every amount on the notice.
  String currencyCode;

  /// The full (undiscounted) amount in minor units.
  int fullAmountMinor;

  /// The civil date printed as the date of the notice.
  DateTime issuedOn;

  /// The civil date of the parking, offence or charge, when printed.
  DateTime? offenceOn;

  /// Price steps in date order; empty when the notice has one amount.
  List<_ifz8weqz.NoticeStage> stages;

  /// Dated actions in date order.
  List<_ifz8weqz.NoticeDeadline> deadlines;

  /// The independent body named for an appeal or complaint, as printed.
  String? appealTo;

  /// Short steps read from the letter (how to pay, challenge or name the
  /// driver), in the letter's order. Plain text, never markup or links.
  List<String>? steps;

  /// Amount paid in minor units, once paid.
  int? paidMinor;

  /// Civil date of payment, once paid.
  DateTime? paidOn;

  /// Whether the owner gets email reminders before each deadline.
  bool remindByEmail;

  /// The civil date of the last reminder sent, so a day sends one at most.
  DateTime? lastRemindedOn;

  /// The person's own note.
  String? note;

  DateTime createdAt;

  DateTime updatedAt;

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [Notice]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  Notice copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _ifz8weqz.NoticeKind? kind,
    _ifz8weqz.NoticeStatus? status,
    String? issuer,
    String? reference,
    String? currencyCode,
    int? fullAmountMinor,
    DateTime? issuedOn,
    DateTime? offenceOn = const _is.$UndefinedDateTime(),
    List<_ifz8weqz.NoticeStage>? stages,
    List<_ifz8weqz.NoticeDeadline>? deadlines,
    String? appealTo,
    List<String>? steps = const _is.$UndefinedList<String>(),
    int? paidMinor,
    DateTime? paidOn = const _is.$UndefinedDateTime(),
    bool? remindByEmail,
    DateTime? lastRemindedOn = const _is.$UndefinedDateTime(),
    String? note,
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'Notice',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'kind': kind.toJson(),
      'status': status.toJson(),
      'issuer': issuer,
      if (reference != null) 'reference': reference,
      'currencyCode': currencyCode,
      'fullAmountMinor': fullAmountMinor,
      'issuedOn': issuedOn.toJson(),
      if (offenceOn != null) 'offenceOn': offenceOn?.toJson(),
      'stages': stages.toJson(valueToJson: (v) => v.toJson()),
      'deadlines': deadlines.toJson(valueToJson: (v) => v.toJson()),
      if (appealTo != null) 'appealTo': appealTo,
      if (steps != null) 'steps': steps?.toJson(),
      if (paidMinor != null) 'paidMinor': paidMinor,
      if (paidOn != null) 'paidOn': paidOn?.toJson(),
      'remindByEmail': remindByEmail,
      if (lastRemindedOn != null) 'lastRemindedOn': lastRemindedOn?.toJson(),
      if (note != null) 'note': note,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'Notice',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'kind': kind.toJson(),
      'status': status.toJson(),
      'issuer': issuer,
      if (reference != null) 'reference': reference,
      'currencyCode': currencyCode,
      'fullAmountMinor': fullAmountMinor,
      'issuedOn': issuedOn.toJson(),
      if (offenceOn != null) 'offenceOn': offenceOn?.toJson(),
      'stages': stages.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'deadlines': deadlines.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      if (appealTo != null) 'appealTo': appealTo,
      if (steps != null) 'steps': steps?.toJson(),
      if (paidMinor != null) 'paidMinor': paidMinor,
      if (paidOn != null) 'paidOn': paidOn?.toJson(),
      'remindByEmail': remindByEmail,
      if (lastRemindedOn != null) 'lastRemindedOn': lastRemindedOn?.toJson(),
      if (note != null) 'note': note,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  static NoticeInclude include() {
    return NoticeInclude._();
  }

  static NoticeIncludeList includeList({
    _is.WhereExpressionBuilder<NoticeTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<NoticeTable>? orderBy,
    _is.OrderByListBuilder<NoticeTable>? orderByList,
    NoticeInclude? include,
  }) {
    return NoticeIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(Notice.t),
      orderByList: orderByList?.call(Notice.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _NoticeImpl extends Notice {
  _NoticeImpl({
    _is.UuidValue? id,
    required _is.UuidValue entityId,
    required _ifz8weqz.NoticeKind kind,
    _ifz8weqz.NoticeStatus? status,
    required String issuer,
    String? reference,
    required String currencyCode,
    required int fullAmountMinor,
    required DateTime issuedOn,
    DateTime? offenceOn,
    required List<_ifz8weqz.NoticeStage> stages,
    required List<_ifz8weqz.NoticeDeadline> deadlines,
    String? appealTo,
    List<String>? steps,
    int? paidMinor,
    DateTime? paidOn,
    bool? remindByEmail,
    DateTime? lastRemindedOn,
    String? note,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         kind: kind,
         status: status,
         issuer: issuer,
         reference: reference,
         currencyCode: currencyCode,
         fullAmountMinor: fullAmountMinor,
         issuedOn: issuedOn,
         offenceOn: offenceOn,
         stages: stages,
         deadlines: deadlines,
         appealTo: appealTo,
         steps: steps,
         paidMinor: paidMinor,
         paidOn: paidOn,
         remindByEmail: remindByEmail,
         lastRemindedOn: lastRemindedOn,
         note: note,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [Notice]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  Notice copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? entityId,
    _ifz8weqz.NoticeKind? kind,
    _ifz8weqz.NoticeStatus? status,
    String? issuer,
    Object? reference = _Undefined,
    String? currencyCode,
    int? fullAmountMinor,
    DateTime? issuedOn,
    DateTime? offenceOn = const _is.$UndefinedDateTime(),
    List<_ifz8weqz.NoticeStage>? stages,
    List<_ifz8weqz.NoticeDeadline>? deadlines,
    Object? appealTo = _Undefined,
    List<String>? steps = const _is.$UndefinedList<String>(),
    Object? paidMinor = _Undefined,
    DateTime? paidOn = const _is.$UndefinedDateTime(),
    bool? remindByEmail,
    DateTime? lastRemindedOn = const _is.$UndefinedDateTime(),
    Object? note = _Undefined,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return Notice(
      id: id is _is.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      kind: kind ?? this.kind,
      status: status ?? this.status,
      issuer: issuer ?? this.issuer,
      reference: reference is String? ? reference : this.reference,
      currencyCode: currencyCode ?? this.currencyCode,
      fullAmountMinor: fullAmountMinor ?? this.fullAmountMinor,
      issuedOn: issuedOn ?? this.issuedOn,
      offenceOn: offenceOn is _is.UndefinedSentinel
          ? this.offenceOn
          : offenceOn,
      stages: stages ?? this.stages.map((e0) => e0.copyWith()).toList(),
      deadlines:
          deadlines ?? this.deadlines.map((e0) => e0.copyWith()).toList(),
      appealTo: appealTo is String? ? appealTo : this.appealTo,
      steps: steps is _is.UndefinedSentinel
          ? this.steps?.map((e0) => e0).toList()
          : steps,
      paidMinor: paidMinor is int? ? paidMinor : this.paidMinor,
      paidOn: paidOn is _is.UndefinedSentinel ? this.paidOn : paidOn,
      remindByEmail: remindByEmail ?? this.remindByEmail,
      lastRemindedOn: lastRemindedOn is _is.UndefinedSentinel
          ? this.lastRemindedOn
          : lastRemindedOn,
      note: note is String? ? note : this.note,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}

class NoticeUpdateTable extends _is.UpdateTable<NoticeTable> {
  NoticeUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> entityId(_is.UuidValue value) =>
      _is.ColumnValue(
        table.entityId,
        value,
      );

  _is.ColumnValue<_ifz8weqz.NoticeKind, _ifz8weqz.NoticeKind> kind(
    _ifz8weqz.NoticeKind value,
  ) => _is.ColumnValue(
    table.kind,
    value,
  );

  _is.ColumnValue<_ifz8weqz.NoticeStatus, _ifz8weqz.NoticeStatus> status(
    _ifz8weqz.NoticeStatus value,
  ) => _is.ColumnValue(
    table.status,
    value,
  );

  _is.ColumnValue<String, String> issuer(String value) => _is.ColumnValue(
    table.issuer,
    value,
  );

  _is.ColumnValue<String, String> reference(String? value) => _is.ColumnValue(
    table.reference,
    value,
  );

  _is.ColumnValue<String, String> currencyCode(String value) => _is.ColumnValue(
    table.currencyCode,
    value,
  );

  _is.ColumnValue<int, int> fullAmountMinor(int value) => _is.ColumnValue(
    table.fullAmountMinor,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> issuedOn(DateTime value) =>
      _is.ColumnValue(
        table.issuedOn,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> offenceOn(DateTime? value) =>
      _is.ColumnValue(
        table.offenceOn,
        value,
      );

  _is.ColumnValue<List<_ifz8weqz.NoticeStage>, List<_ifz8weqz.NoticeStage>>
  stages(List<_ifz8weqz.NoticeStage> value) => _is.ColumnValue(
    table.stages,
    value,
  );

  _is.ColumnValue<
    List<_ifz8weqz.NoticeDeadline>,
    List<_ifz8weqz.NoticeDeadline>
  >
  deadlines(List<_ifz8weqz.NoticeDeadline> value) => _is.ColumnValue(
    table.deadlines,
    value,
  );

  _is.ColumnValue<String, String> appealTo(String? value) => _is.ColumnValue(
    table.appealTo,
    value,
  );

  _is.ColumnValue<List<String>, List<String>> steps(List<String>? value) =>
      _is.ColumnValue(
        table.steps,
        value,
      );

  _is.ColumnValue<int, int> paidMinor(int? value) => _is.ColumnValue(
    table.paidMinor,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> paidOn(DateTime? value) =>
      _is.ColumnValue(
        table.paidOn,
        value,
      );

  _is.ColumnValue<bool, bool> remindByEmail(bool value) => _is.ColumnValue(
    table.remindByEmail,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> lastRemindedOn(DateTime? value) =>
      _is.ColumnValue(
        table.lastRemindedOn,
        value,
      );

  _is.ColumnValue<String, String> note(String? value) => _is.ColumnValue(
    table.note,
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

class NoticeTable extends _is.Table<_is.UuidValue?> {
  NoticeTable({super.tableRelation}) : super(tableName: 'notice') {
    updateTable = NoticeUpdateTable(this);
    entityId = _is.ColumnUuid(
      'entityId',
      this,
    );
    kind = _is.ColumnEnum(
      'kind',
      this,
      _is.EnumSerialization.byName,
    );
    status = _is.ColumnEnum(
      'status',
      this,
      _is.EnumSerialization.byName,
      hasDefault: true,
    );
    issuer = _is.ColumnString(
      'issuer',
      this,
    );
    reference = _is.ColumnString(
      'reference',
      this,
    );
    currencyCode = _is.ColumnString(
      'currencyCode',
      this,
    );
    fullAmountMinor = _is.ColumnInt(
      'fullAmountMinor',
      this,
    );
    issuedOn = _is.ColumnDateTime(
      'issuedOn',
      this,
    );
    offenceOn = _is.ColumnDateTime(
      'offenceOn',
      this,
    );
    stages = _is.ColumnSerializable<List<_ifz8weqz.NoticeStage>>(
      'stages',
      this,
    );
    deadlines = _is.ColumnSerializable<List<_ifz8weqz.NoticeDeadline>>(
      'deadlines',
      this,
    );
    appealTo = _is.ColumnString(
      'appealTo',
      this,
    );
    steps = _is.ColumnSerializable<List<String>>(
      'steps',
      this,
    );
    paidMinor = _is.ColumnInt(
      'paidMinor',
      this,
    );
    paidOn = _is.ColumnDateTime(
      'paidOn',
      this,
    );
    remindByEmail = _is.ColumnBool(
      'remindByEmail',
      this,
      hasDefault: true,
    );
    lastRemindedOn = _is.ColumnDateTime(
      'lastRemindedOn',
      this,
    );
    note = _is.ColumnString(
      'note',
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

  late final NoticeUpdateTable updateTable;

  late final _is.ColumnUuid entityId;

  late final _is.ColumnEnum<_ifz8weqz.NoticeKind> kind;

  late final _is.ColumnEnum<_ifz8weqz.NoticeStatus> status;

  /// Who sent it, as printed: a council, an operator, a police force, a
  /// lender or a bank.
  late final _is.ColumnString issuer;

  /// The notice, PCN or account reference, as printed.
  late final _is.ColumnString reference;

  /// ISO 4217 currency of every amount on the notice.
  late final _is.ColumnString currencyCode;

  /// The full (undiscounted) amount in minor units.
  late final _is.ColumnInt fullAmountMinor;

  /// The civil date printed as the date of the notice.
  late final _is.ColumnDateTime issuedOn;

  /// The civil date of the parking, offence or charge, when printed.
  late final _is.ColumnDateTime offenceOn;

  /// Price steps in date order; empty when the notice has one amount.
  late final _is.ColumnSerializable<List<_ifz8weqz.NoticeStage>> stages;

  /// Dated actions in date order.
  late final _is.ColumnSerializable<List<_ifz8weqz.NoticeDeadline>> deadlines;

  /// The independent body named for an appeal or complaint, as printed.
  late final _is.ColumnString appealTo;

  /// Short steps read from the letter (how to pay, challenge or name the
  /// driver), in the letter's order. Plain text, never markup or links.
  late final _is.ColumnSerializable<List<String>> steps;

  /// Amount paid in minor units, once paid.
  late final _is.ColumnInt paidMinor;

  /// Civil date of payment, once paid.
  late final _is.ColumnDateTime paidOn;

  /// Whether the owner gets email reminders before each deadline.
  late final _is.ColumnBool remindByEmail;

  /// The civil date of the last reminder sent, so a day sends one at most.
  late final _is.ColumnDateTime lastRemindedOn;

  /// The person's own note.
  late final _is.ColumnString note;

  late final _is.ColumnDateTime createdAt;

  late final _is.ColumnDateTime updatedAt;

  @override
  List<_is.Column> get columns => [
    id,
    entityId,
    kind,
    status,
    issuer,
    reference,
    currencyCode,
    fullAmountMinor,
    issuedOn,
    offenceOn,
    stages,
    deadlines,
    appealTo,
    steps,
    paidMinor,
    paidOn,
    remindByEmail,
    lastRemindedOn,
    note,
    createdAt,
    updatedAt,
  ];
}

class NoticeInclude extends _is.IncludeObject {
  NoticeInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => Notice.t;
}

class NoticeIncludeList extends _is.IncludeList {
  NoticeIncludeList._({
    _is.WhereExpressionBuilder<NoticeTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(Notice.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => Notice.t;
}

class NoticeRepository {
  const NoticeRepository._();

  /// Returns a list of [Notice]s matching the given query parameters.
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
  Future<List<Notice>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<NoticeTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<NoticeTable>? orderBy,
    _is.OrderByListBuilder<NoticeTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<Notice>(
      where: where?.call(Notice.t),
      orderBy: orderBy?.call(Notice.t),
      orderByList: orderByList?.call(Notice.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [Notice]s matching the given query parameters every time the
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
  /// to that set. Pass [Table] instances such as `Notice.t`.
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
  _ida.Stream<List<Notice>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<NoticeTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<NoticeTable>? orderBy,
    _is.OrderByListBuilder<NoticeTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<Notice>(
      where: where?.call(Notice.t),
      orderBy: orderBy?.call(Notice.t),
      orderByList: orderByList?.call(Notice.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [Notice] matching the given query parameters.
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
  Future<Notice?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<NoticeTable>? where,
    int? offset,
    _is.OrderByBuilder<NoticeTable>? orderBy,
    _is.OrderByListBuilder<NoticeTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<Notice>(
      where: where?.call(Notice.t),
      orderBy: orderBy?.call(Notice.t),
      orderByList: orderByList?.call(Notice.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [Notice] by its [id] or null if no such row exists.
  Future<Notice?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<Notice>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [Notice]s in the list and returns the inserted rows.
  ///
  /// The returned [Notice]s will have their `id` fields set.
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
  Future<List<Notice>> insert(
    _is.DatabaseSession session,
    List<Notice> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<Notice>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [Notice] and returns the inserted row.
  ///
  /// The returned [Notice] will have its `id` field set.
  Future<Notice> insertRow(
    _is.DatabaseSession session,
    Notice row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<Notice>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [Notice]s in the list and returns the resulting rows.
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
  /// The returned [Notice]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Notice>> upsert(
    _is.DatabaseSession session,
    List<Notice> rows, {
    required _is.ColumnSelections<NoticeTable> conflictColumns,
    _is.ColumnSelections<NoticeTable>? updateColumns,
    _is.WhereExpressionBuilder<NoticeTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<Notice>(
      rows,
      conflictColumns: conflictColumns(Notice.t),
      updateColumns: updateColumns?.call(Notice.t),
      updateWhere: updateWhere?.call(Notice.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [Notice] and returns the resulting row.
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
  /// The returned [Notice] will have its `id` field set.
  Future<Notice?> upsertRow(
    _is.DatabaseSession session,
    Notice row, {
    required _is.ColumnSelections<NoticeTable> conflictColumns,
    _is.ColumnSelections<NoticeTable>? updateColumns,
    _is.WhereExpressionBuilder<NoticeTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<Notice>(
      row,
      conflictColumns: conflictColumns(Notice.t),
      updateColumns: updateColumns?.call(Notice.t),
      updateWhere: updateWhere?.call(Notice.t),
      transaction: transaction,
    );
  }

  /// Updates all [Notice]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Notice>> update(
    _is.DatabaseSession session,
    List<Notice> rows, {
    _is.ColumnSelections<NoticeTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<Notice>(
      rows,
      columns: columns?.call(Notice.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [Notice]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<Notice> updateRow(
    _is.DatabaseSession session,
    Notice row, {
    _is.ColumnSelections<NoticeTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<Notice>(
      row,
      columns: columns?.call(Notice.t),
      transaction: transaction,
    );
  }

  /// Updates a single [Notice] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<Notice?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<NoticeUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<Notice>(
      id,
      columnValues: columnValues(Notice.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [Notice]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<Notice>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<NoticeUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<NoticeTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<NoticeTable>? orderBy,
    _is.OrderByListBuilder<NoticeTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<Notice>(
      columnValues: columnValues(Notice.t.updateTable),
      where: where(Notice.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(Notice.t),
      orderByList: orderByList?.call(Notice.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [Notice]s in the list and returns the deleted rows.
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
  Future<List<Notice>> delete(
    _is.DatabaseSession session,
    List<Notice> rows, {
    _is.OrderByBuilder<NoticeTable>? orderBy,
    _is.OrderByListBuilder<NoticeTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<Notice>(
      rows,
      orderBy: orderBy?.call(Notice.t),
      orderByList: orderByList?.call(Notice.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [Notice].
  Future<Notice> deleteRow(
    _is.DatabaseSession session,
    Notice row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<Notice>(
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
  Future<List<Notice>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<NoticeTable> where,
    _is.OrderByBuilder<NoticeTable>? orderBy,
    _is.OrderByListBuilder<NoticeTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<Notice>(
      where: where(Notice.t),
      orderBy: orderBy?.call(Notice.t),
      orderByList: orderByList?.call(Notice.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<NoticeTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<Notice>(
      where: where?.call(Notice.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [Notice] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<NoticeTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<Notice>(
      where: where(Notice.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
