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

import '../purchase/life_preference_topic.dart' as _iblpn7e7;

/// Something the person told OpenBudget matters to them, so plans and the
/// Money guide can weigh decisions by it.
abstract class LifePreference
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  LifePreference._({
    this.id,
    required this.entityId,
    required this.topic,
    required this.statement,
    required this.importance,
    this.questionKey,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory LifePreference({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required _iblpn7e7.LifePreferenceTopic topic,
    required String statement,
    required int importance,
    String? questionKey,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _LifePreferenceImpl;

  factory LifePreference.fromJson(Map<String, dynamic> jsonSerialization) {
    return LifePreference(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      topic: _iblpn7e7.LifePreferenceTopic.fromJson(
        (jsonSerialization['topic'] as String),
      ),
      statement: jsonSerialization['statement'] as String,
      importance: jsonSerialization['importance'] as int,
      questionKey: jsonSerialization['questionKey'] as String?,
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

  _iblpn7e7.LifePreferenceTopic topic;

  /// The person's own words, at most 280 characters.
  String statement;

  /// 0 (not at all) to 5 (a lot).
  int importance;

  /// Set when the preference answers one of OpenBudget's questions, such
  /// as income.tutoring or spending.<envelope id>, so a new answer replaces
  /// the old one. An importance of 3 or more reads as yes.
  String? questionKey;

  DateTime createdAt;

  DateTime updatedAt;

  /// Returns a shallow copy of this [LifePreference]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  LifePreference copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _iblpn7e7.LifePreferenceTopic? topic,
    String? statement,
    int? importance,
    String? questionKey,
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'LifePreference',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'topic': topic.toJson(),
      'statement': statement,
      'importance': importance,
      if (questionKey != null) 'questionKey': questionKey,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'LifePreference',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'topic': topic.toJson(),
      'statement': statement,
      'importance': importance,
      if (questionKey != null) 'questionKey': questionKey,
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

class _LifePreferenceImpl extends LifePreference {
  _LifePreferenceImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required _iblpn7e7.LifePreferenceTopic topic,
    required String statement,
    required int importance,
    String? questionKey,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         topic: topic,
         statement: statement,
         importance: importance,
         questionKey: questionKey,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [LifePreference]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  LifePreference copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _iblpn7e7.LifePreferenceTopic? topic,
    String? statement,
    int? importance,
    Object? questionKey = _Undefined,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return LifePreference(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      topic: topic ?? this.topic,
      statement: statement ?? this.statement,
      importance: importance ?? this.importance,
      questionKey: questionKey is String? ? questionKey : this.questionKey,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}
