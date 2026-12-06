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
import 'package:serverpod_client/serverpod_client.dart' as _isc;

import '../goals/life_goal_kind.dart' as _igpbji5o;

/// Something the person is saving towards, backed by an envelope whose
/// target-by-date goal holds the money. The envelope's available balance
/// is how much is saved; deleting the goal keeps the envelope and its money.
abstract class LifeGoal
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  LifeGoal._({
    this.id,
    required this.entityId,
    this.envelopeId,
    required this.kind,
    required this.title,
    required this.targetMinor,
    required this.currencyCode,
    required this.targetDate,
    required this.answersJson,
    int? growthBps,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : growthBps = growthBps ?? 0,
       createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory LifeGoal({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    _isc.UuidValue? envelopeId,
    required _igpbji5o.LifeGoalKind kind,
    required String title,
    required int targetMinor,
    required String currencyCode,
    required DateTime targetDate,
    required String answersJson,
    int? growthBps,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _LifeGoalImpl;

  factory LifeGoal.fromJson(Map<String, dynamic> jsonSerialization) {
    return LifeGoal(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      envelopeId: jsonSerialization['envelopeId'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(
              jsonSerialization['envelopeId'],
            ),
      kind: _igpbji5o.LifeGoalKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      title: jsonSerialization['title'] as String,
      targetMinor: jsonSerialization['targetMinor'] as int,
      currencyCode: jsonSerialization['currencyCode'] as String,
      targetDate: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['targetDate'],
      ),
      answersJson: jsonSerialization['answersJson'] as String,
      growthBps: jsonSerialization['growthBps'] as int?,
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

  /// The envelope the money is kept in. Null once that envelope is deleted.
  _isc.UuidValue? envelopeId;

  _igpbji5o.LifeGoalKind kind;

  /// The person's own name for it, at most 80 characters.
  String title;

  /// Base-currency minor units.
  int targetMinor;

  /// ISO 4217 base currency of the entity when the goal was set.
  String currencyCode;

  /// UTC calendar date the goal is for.
  DateTime targetDate;

  /// The template answers that made the target, as a JSON object of
  /// integers keyed by input id.
  String answersJson;

  /// Yearly growth assumed on the savings, in basis points. 0 for cash.
  int growthBps;

  DateTime createdAt;

  DateTime updatedAt;

  /// Returns a shallow copy of this [LifeGoal]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  LifeGoal copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _isc.UuidValue? envelopeId = const _isc.$UndefinedUuidValue(),
    _igpbji5o.LifeGoalKind? kind,
    String? title,
    int? targetMinor,
    String? currencyCode,
    DateTime? targetDate,
    String? answersJson,
    int? growthBps,
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'LifeGoal',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      if (envelopeId != null) 'envelopeId': envelopeId?.toJson(),
      'kind': kind.toJson(),
      'title': title,
      'targetMinor': targetMinor,
      'currencyCode': currencyCode,
      'targetDate': targetDate.toJson(),
      'answersJson': answersJson,
      'growthBps': growthBps,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'LifeGoal',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      if (envelopeId != null) 'envelopeId': envelopeId?.toJson(),
      'kind': kind.toJson(),
      'title': title,
      'targetMinor': targetMinor,
      'currencyCode': currencyCode,
      'targetDate': targetDate.toJson(),
      'answersJson': answersJson,
      'growthBps': growthBps,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _LifeGoalImpl extends LifeGoal {
  _LifeGoalImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    _isc.UuidValue? envelopeId,
    required _igpbji5o.LifeGoalKind kind,
    required String title,
    required int targetMinor,
    required String currencyCode,
    required DateTime targetDate,
    required String answersJson,
    int? growthBps,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         envelopeId: envelopeId,
         kind: kind,
         title: title,
         targetMinor: targetMinor,
         currencyCode: currencyCode,
         targetDate: targetDate,
         answersJson: answersJson,
         growthBps: growthBps,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [LifeGoal]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  LifeGoal copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _isc.UuidValue? envelopeId = const _isc.$UndefinedUuidValue(),
    _igpbji5o.LifeGoalKind? kind,
    String? title,
    int? targetMinor,
    String? currencyCode,
    DateTime? targetDate,
    String? answersJson,
    int? growthBps,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return LifeGoal(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      envelopeId: envelopeId is _isc.UndefinedSentinel
          ? this.envelopeId
          : envelopeId,
      kind: kind ?? this.kind,
      title: title ?? this.title,
      targetMinor: targetMinor ?? this.targetMinor,
      currencyCode: currencyCode ?? this.currencyCode,
      targetDate: targetDate ?? this.targetDate,
      answersJson: answersJson ?? this.answersJson,
      growthBps: growthBps ?? this.growthBps,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}
