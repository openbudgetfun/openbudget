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

import '../goals/life_goal.dart' as _i294l3ti;

/// A saved goal and how far along it is.
abstract class LifeGoalView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  LifeGoalView._({
    required this.goal,
    this.envelopeName,
    required this.savedMinor,
    required this.monthlyNeededMinor,
    required this.monthsLeft,
    required this.pace,
  });

  factory LifeGoalView({
    required _i294l3ti.LifeGoal goal,
    String? envelopeName,
    required int savedMinor,
    required int monthlyNeededMinor,
    required int monthsLeft,
    required String pace,
  }) = _LifeGoalViewImpl;

  factory LifeGoalView.fromJson(Map<String, dynamic> jsonSerialization) {
    return LifeGoalView(
      goal: _irkl4crj.Protocol().deserialize<_i294l3ti.LifeGoal>(
        jsonSerialization['goal'],
      ),
      envelopeName: jsonSerialization['envelopeName'] as String?,
      savedMinor: jsonSerialization['savedMinor'] as int,
      monthlyNeededMinor: jsonSerialization['monthlyNeededMinor'] as int,
      monthsLeft: jsonSerialization['monthsLeft'] as int,
      pace: jsonSerialization['pace'] as String,
    );
  }

  _i294l3ti.LifeGoal goal;

  String? envelopeName;

  /// The envelope's available balance this month.
  int savedMinor;

  int monthlyNeededMinor;

  int monthsLeft;

  /// reached, onTrack, needsTrims or needsIncome, against today's money.
  String pace;

  /// Returns a shallow copy of this [LifeGoalView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  LifeGoalView copyWith({
    _i294l3ti.LifeGoal? goal,
    String? envelopeName,
    int? savedMinor,
    int? monthlyNeededMinor,
    int? monthsLeft,
    String? pace,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'LifeGoalView',
      'goal': goal.toJson(),
      if (envelopeName != null) 'envelopeName': envelopeName,
      'savedMinor': savedMinor,
      'monthlyNeededMinor': monthlyNeededMinor,
      'monthsLeft': monthsLeft,
      'pace': pace,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'LifeGoalView',
      'goal': goal.toJsonForProtocol(),
      if (envelopeName != null) 'envelopeName': envelopeName,
      'savedMinor': savedMinor,
      'monthlyNeededMinor': monthlyNeededMinor,
      'monthsLeft': monthsLeft,
      'pace': pace,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _LifeGoalViewImpl extends LifeGoalView {
  _LifeGoalViewImpl({
    required _i294l3ti.LifeGoal goal,
    String? envelopeName,
    required int savedMinor,
    required int monthlyNeededMinor,
    required int monthsLeft,
    required String pace,
  }) : super._(
         goal: goal,
         envelopeName: envelopeName,
         savedMinor: savedMinor,
         monthlyNeededMinor: monthlyNeededMinor,
         monthsLeft: monthsLeft,
         pace: pace,
       );

  /// Returns a shallow copy of this [LifeGoalView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  LifeGoalView copyWith({
    _i294l3ti.LifeGoal? goal,
    Object? envelopeName = _Undefined,
    int? savedMinor,
    int? monthlyNeededMinor,
    int? monthsLeft,
    String? pace,
  }) {
    return LifeGoalView(
      goal: goal ?? this.goal.copyWith(),
      envelopeName: envelopeName is String? ? envelopeName : this.envelopeName,
      savedMinor: savedMinor ?? this.savedMinor,
      monthlyNeededMinor: monthlyNeededMinor ?? this.monthlyNeededMinor,
      monthsLeft: monthsLeft ?? this.monthsLeft,
      pace: pace ?? this.pace,
    );
  }
}
