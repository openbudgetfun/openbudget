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
import 'package:openbudget_client/src/protocol/protocol.dart' as _irkl4crj;
import 'package:openbudget_core/openbudget_core.dart' as _ifz8weqz;
import 'package:serverpod_client/serverpod_client.dart' as _isc;

/// A fine, penalty or fee letter the person is tracking: what it is, what
/// it costs at each date, and the dated actions on it. Reminders come from
/// its stages and deadlines (docs/fines-and-deadlines.md).
abstract class Notice
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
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
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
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
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _isc.UuidValueJsonExtension.fromJson(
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
      issuedOn: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['issuedOn'],
      ),
      offenceOn: jsonSerialization['offenceOn'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['offenceOn']),
      stages: _irkl4crj.Protocol().deserialize<List<_ifz8weqz.NoticeStage>>(
        jsonSerialization['stages'],
      ),
      deadlines: _irkl4crj.Protocol()
          .deserialize<List<_ifz8weqz.NoticeDeadline>>(
            jsonSerialization['deadlines'],
          ),
      appealTo: jsonSerialization['appealTo'] as String?,
      steps: jsonSerialization['steps'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<List<String>>(
              jsonSerialization['steps'],
            ),
      paidMinor: jsonSerialization['paidMinor'] as int?,
      paidOn: jsonSerialization['paidOn'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['paidOn']),
      remindByEmail: jsonSerialization['remindByEmail'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['remindByEmail']),
      lastRemindedOn: jsonSerialization['lastRemindedOn'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['lastRemindedOn'],
            ),
      note: jsonSerialization['note'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  /// The database id, set if the object has been inserted into the
  /// database or if it has been fetched from the database. Otherwise,
  /// the id will be null.
  _isc.UuidValue? id;

  _isc.UuidValue entityId;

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

  /// Returns a shallow copy of this [Notice]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  Notice copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _ifz8weqz.NoticeKind? kind,
    _ifz8weqz.NoticeStatus? status,
    String? issuer,
    String? reference,
    String? currencyCode,
    int? fullAmountMinor,
    DateTime? issuedOn,
    DateTime? offenceOn = const _isc.$UndefinedDateTime(),
    List<_ifz8weqz.NoticeStage>? stages,
    List<_ifz8weqz.NoticeDeadline>? deadlines,
    String? appealTo,
    List<String>? steps = const _isc.$UndefinedList<String>(),
    int? paidMinor,
    DateTime? paidOn = const _isc.$UndefinedDateTime(),
    bool? remindByEmail,
    DateTime? lastRemindedOn = const _isc.$UndefinedDateTime(),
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

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _NoticeImpl extends Notice {
  _NoticeImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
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
  @_isc.useResult
  @override
  Notice copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _ifz8weqz.NoticeKind? kind,
    _ifz8weqz.NoticeStatus? status,
    String? issuer,
    Object? reference = _Undefined,
    String? currencyCode,
    int? fullAmountMinor,
    DateTime? issuedOn,
    DateTime? offenceOn = const _isc.$UndefinedDateTime(),
    List<_ifz8weqz.NoticeStage>? stages,
    List<_ifz8weqz.NoticeDeadline>? deadlines,
    Object? appealTo = _Undefined,
    List<String>? steps = const _isc.$UndefinedList<String>(),
    Object? paidMinor = _Undefined,
    DateTime? paidOn = const _isc.$UndefinedDateTime(),
    bool? remindByEmail,
    DateTime? lastRemindedOn = const _isc.$UndefinedDateTime(),
    Object? note = _Undefined,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return Notice(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      kind: kind ?? this.kind,
      status: status ?? this.status,
      issuer: issuer ?? this.issuer,
      reference: reference is String? ? reference : this.reference,
      currencyCode: currencyCode ?? this.currencyCode,
      fullAmountMinor: fullAmountMinor ?? this.fullAmountMinor,
      issuedOn: issuedOn ?? this.issuedOn,
      offenceOn: offenceOn is _isc.UndefinedSentinel
          ? this.offenceOn
          : offenceOn,
      stages: stages ?? this.stages.map((e0) => e0.copyWith()).toList(),
      deadlines:
          deadlines ?? this.deadlines.map((e0) => e0.copyWith()).toList(),
      appealTo: appealTo is String? ? appealTo : this.appealTo,
      steps: steps is _isc.UndefinedSentinel
          ? this.steps?.map((e0) => e0).toList()
          : steps,
      paidMinor: paidMinor is int? ? paidMinor : this.paidMinor,
      paidOn: paidOn is _isc.UndefinedSentinel ? this.paidOn : paidOn,
      remindByEmail: remindByEmail ?? this.remindByEmail,
      lastRemindedOn: lastRemindedOn is _isc.UndefinedSentinel
          ? this.lastRemindedOn
          : lastRemindedOn,
      note: note is String? ? note : this.note,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}
