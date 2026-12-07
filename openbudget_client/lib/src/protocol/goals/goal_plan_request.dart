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
import 'package:serverpod_client/serverpod_client.dart' as _isc;

import '../goals/life_goal_kind.dart' as _igpbji5o;

/// A goal to plan, from a template's answers or a target given outright.
abstract class GoalPlanRequest
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  GoalPlanRequest._({
    required this.kind,
    this.title,
    required this.answers,
    this.targetMinor,
    this.months,
    this.targetDate,
    this.savedMinor,
    this.growthBps,
  });

  factory GoalPlanRequest({
    required _igpbji5o.LifeGoalKind kind,
    String? title,
    required Map<String, int> answers,
    int? targetMinor,
    int? months,
    DateTime? targetDate,
    int? savedMinor,
    int? growthBps,
  }) = _GoalPlanRequestImpl;

  factory GoalPlanRequest.fromJson(Map<String, dynamic> jsonSerialization) {
    return GoalPlanRequest(
      kind: _igpbji5o.LifeGoalKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      title: jsonSerialization['title'] as String?,
      answers: _irkl4crj.Protocol().deserialize<Map<String, int>>(
        jsonSerialization['answers'],
      ),
      targetMinor: jsonSerialization['targetMinor'] as int?,
      months: jsonSerialization['months'] as int?,
      targetDate: jsonSerialization['targetDate'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['targetDate'],
            ),
      savedMinor: jsonSerialization['savedMinor'] as int?,
      growthBps: jsonSerialization['growthBps'] as int?,
    );
  }

  _igpbji5o.LifeGoalKind kind;

  /// The person's own name for it. Omit for the template's title.
  String? title;

  /// Template answers keyed by input id: money in base-currency minor
  /// units, counts as whole numbers, percents in basis points.
  Map<String, int> answers;

  /// Set the target outright instead of from the answers.
  int? targetMinor;

  /// Months from now. Omit with targetDate for the template's default.
  int? months;

  /// UTC calendar date the goal is for. Wins over months.
  DateTime? targetDate;

  /// Already set aside for it. Omit for nothing, or the goal's envelope
  /// balance when planning a saved goal.
  int? savedMinor;

  /// Yearly growth to assume on the savings, in basis points.
  int? growthBps;

  /// Returns a shallow copy of this [GoalPlanRequest]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  GoalPlanRequest copyWith({
    _igpbji5o.LifeGoalKind? kind,
    String? title,
    Map<String, int>? answers,
    int? targetMinor,
    int? months,
    DateTime? targetDate = const _isc.$UndefinedDateTime(),
    int? savedMinor,
    int? growthBps,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'GoalPlanRequest',
      'kind': kind.toJson(),
      if (title != null) 'title': title,
      'answers': answers.toJson(),
      if (targetMinor != null) 'targetMinor': targetMinor,
      if (months != null) 'months': months,
      if (targetDate != null) 'targetDate': targetDate?.toJson(),
      if (savedMinor != null) 'savedMinor': savedMinor,
      if (growthBps != null) 'growthBps': growthBps,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'GoalPlanRequest',
      'kind': kind.toJson(),
      if (title != null) 'title': title,
      'answers': answers.toJson(),
      if (targetMinor != null) 'targetMinor': targetMinor,
      if (months != null) 'months': months,
      if (targetDate != null) 'targetDate': targetDate?.toJson(),
      if (savedMinor != null) 'savedMinor': savedMinor,
      if (growthBps != null) 'growthBps': growthBps,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _GoalPlanRequestImpl extends GoalPlanRequest {
  _GoalPlanRequestImpl({
    required _igpbji5o.LifeGoalKind kind,
    String? title,
    required Map<String, int> answers,
    int? targetMinor,
    int? months,
    DateTime? targetDate,
    int? savedMinor,
    int? growthBps,
  }) : super._(
         kind: kind,
         title: title,
         answers: answers,
         targetMinor: targetMinor,
         months: months,
         targetDate: targetDate,
         savedMinor: savedMinor,
         growthBps: growthBps,
       );

  /// Returns a shallow copy of this [GoalPlanRequest]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  GoalPlanRequest copyWith({
    _igpbji5o.LifeGoalKind? kind,
    Object? title = _Undefined,
    Map<String, int>? answers,
    Object? targetMinor = _Undefined,
    Object? months = _Undefined,
    DateTime? targetDate = const _isc.$UndefinedDateTime(),
    Object? savedMinor = _Undefined,
    Object? growthBps = _Undefined,
  }) {
    return GoalPlanRequest(
      kind: kind ?? this.kind,
      title: title is String? ? title : this.title,
      answers:
          answers ??
          this.answers.map(
            (
              key0,
              value0,
            ) => MapEntry(
              key0,
              value0,
            ),
          ),
      targetMinor: targetMinor is int? ? targetMinor : this.targetMinor,
      months: months is int? ? months : this.months,
      targetDate: targetDate is _isc.UndefinedSentinel
          ? this.targetDate
          : targetDate,
      savedMinor: savedMinor is int? ? savedMinor : this.savedMinor,
      growthBps: growthBps is int? ? growthBps : this.growthBps,
    );
  }
}
