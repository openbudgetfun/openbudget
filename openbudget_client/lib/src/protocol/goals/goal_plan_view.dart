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

import '../goals/goal_adjustment_view.dart' as _ibie5dqx;
import '../goals/goal_illustration_view.dart' as _in92gehy;
import '../goals/goal_source_view.dart' as _i4g25sjx;
import '../goals/life_goal_kind.dart' as _igpbji5o;
import '../goals/spending_question_view.dart' as _i9piiruo;

/// What a goal asks each month and where it could come from: the
/// person's own spending first, then more income.
abstract class GoalPlanView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  GoalPlanView._({
    required this.currencyCode,
    required this.kind,
    required this.title,
    required this.targetMinor,
    required this.savedMinor,
    required this.months,
    required this.targetDate,
    required this.growthBps,
    required this.monthlyNeededMinor,
    required this.surplusNowMinor,
    required this.gapMinor,
    required this.adjustments,
    required this.trimsMinor,
    required this.incomeNeededMinor,
    this.monthsAtCurrentPace,
    required this.pace,
    required this.workings,
    required this.illustrations,
    required this.spendingQuestions,
    required this.baselineNotes,
    required this.assumptions,
    required this.sources,
    required this.signposts,
    required this.disclaimerKey,
  });

  factory GoalPlanView({
    required String currencyCode,
    required _igpbji5o.LifeGoalKind kind,
    required String title,
    required int targetMinor,
    required int savedMinor,
    required int months,
    required DateTime targetDate,
    required int growthBps,
    required int monthlyNeededMinor,
    required int surplusNowMinor,
    required int gapMinor,
    required List<_ibie5dqx.GoalAdjustmentView> adjustments,
    required int trimsMinor,
    required int incomeNeededMinor,
    int? monthsAtCurrentPace,
    required String pace,
    required List<String> workings,
    required List<_in92gehy.GoalIllustrationView> illustrations,
    required List<_i9piiruo.SpendingQuestionView> spendingQuestions,
    required List<String> baselineNotes,
    required List<String> assumptions,
    required List<_i4g25sjx.GoalSourceView> sources,
    required List<_i4g25sjx.GoalSourceView> signposts,
    required String disclaimerKey,
  }) = _GoalPlanViewImpl;

  factory GoalPlanView.fromJson(Map<String, dynamic> jsonSerialization) {
    return GoalPlanView(
      currencyCode: jsonSerialization['currencyCode'] as String,
      kind: _igpbji5o.LifeGoalKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      title: jsonSerialization['title'] as String,
      targetMinor: jsonSerialization['targetMinor'] as int,
      savedMinor: jsonSerialization['savedMinor'] as int,
      months: jsonSerialization['months'] as int,
      targetDate: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['targetDate'],
      ),
      growthBps: jsonSerialization['growthBps'] as int,
      monthlyNeededMinor: jsonSerialization['monthlyNeededMinor'] as int,
      surplusNowMinor: jsonSerialization['surplusNowMinor'] as int,
      gapMinor: jsonSerialization['gapMinor'] as int,
      adjustments: _irkl4crj.Protocol()
          .deserialize<List<_ibie5dqx.GoalAdjustmentView>>(
            jsonSerialization['adjustments'],
          ),
      trimsMinor: jsonSerialization['trimsMinor'] as int,
      incomeNeededMinor: jsonSerialization['incomeNeededMinor'] as int,
      monthsAtCurrentPace: jsonSerialization['monthsAtCurrentPace'] as int?,
      pace: jsonSerialization['pace'] as String,
      workings: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['workings'],
      ),
      illustrations: _irkl4crj.Protocol()
          .deserialize<List<_in92gehy.GoalIllustrationView>>(
            jsonSerialization['illustrations'],
          ),
      spendingQuestions: _irkl4crj.Protocol()
          .deserialize<List<_i9piiruo.SpendingQuestionView>>(
            jsonSerialization['spendingQuestions'],
          ),
      baselineNotes: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['baselineNotes'],
      ),
      assumptions: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['assumptions'],
      ),
      sources: _irkl4crj.Protocol().deserialize<List<_i4g25sjx.GoalSourceView>>(
        jsonSerialization['sources'],
      ),
      signposts: _irkl4crj.Protocol()
          .deserialize<List<_i4g25sjx.GoalSourceView>>(
            jsonSerialization['signposts'],
          ),
      disclaimerKey: jsonSerialization['disclaimerKey'] as String,
    );
  }

  String currencyCode;

  _igpbji5o.LifeGoalKind kind;

  String title;

  int targetMinor;

  int savedMinor;

  int months;

  DateTime targetDate;

  int growthBps;

  int monthlyNeededMinor;

  /// Income less spending and debt payments today.
  int surplusNowMinor;

  int gapMinor;

  List<_ibie5dqx.GoalAdjustmentView> adjustments;

  int trimsMinor;

  int incomeNeededMinor;

  int? monthsAtCurrentPace;

  /// reached, onTrack, needsTrims or needsIncome.
  String pace;

  /// How the target was worked out.
  List<String> workings;

  /// Growth illustrations at 2%, 5% and 8% for investing goals.
  List<_in92gehy.GoalIllustrationView> illustrations;

  List<_i9piiruo.SpendingQuestionView> spendingQuestions;

  List<String> baselineNotes;

  List<String> assumptions;

  List<_i4g25sjx.GoalSourceView> sources;

  List<_i4g25sjx.GoalSourceView> signposts;

  String disclaimerKey;

  /// Returns a shallow copy of this [GoalPlanView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  GoalPlanView copyWith({
    String? currencyCode,
    _igpbji5o.LifeGoalKind? kind,
    String? title,
    int? targetMinor,
    int? savedMinor,
    int? months,
    DateTime? targetDate,
    int? growthBps,
    int? monthlyNeededMinor,
    int? surplusNowMinor,
    int? gapMinor,
    List<_ibie5dqx.GoalAdjustmentView>? adjustments,
    int? trimsMinor,
    int? incomeNeededMinor,
    int? monthsAtCurrentPace,
    String? pace,
    List<String>? workings,
    List<_in92gehy.GoalIllustrationView>? illustrations,
    List<_i9piiruo.SpendingQuestionView>? spendingQuestions,
    List<String>? baselineNotes,
    List<String>? assumptions,
    List<_i4g25sjx.GoalSourceView>? sources,
    List<_i4g25sjx.GoalSourceView>? signposts,
    String? disclaimerKey,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'GoalPlanView',
      'currencyCode': currencyCode,
      'kind': kind.toJson(),
      'title': title,
      'targetMinor': targetMinor,
      'savedMinor': savedMinor,
      'months': months,
      'targetDate': targetDate.toJson(),
      'growthBps': growthBps,
      'monthlyNeededMinor': monthlyNeededMinor,
      'surplusNowMinor': surplusNowMinor,
      'gapMinor': gapMinor,
      'adjustments': adjustments.toJson(valueToJson: (v) => v.toJson()),
      'trimsMinor': trimsMinor,
      'incomeNeededMinor': incomeNeededMinor,
      if (monthsAtCurrentPace != null)
        'monthsAtCurrentPace': monthsAtCurrentPace,
      'pace': pace,
      'workings': workings.toJson(),
      'illustrations': illustrations.toJson(valueToJson: (v) => v.toJson()),
      'spendingQuestions': spendingQuestions.toJson(
        valueToJson: (v) => v.toJson(),
      ),
      'baselineNotes': baselineNotes.toJson(),
      'assumptions': assumptions.toJson(),
      'sources': sources.toJson(valueToJson: (v) => v.toJson()),
      'signposts': signposts.toJson(valueToJson: (v) => v.toJson()),
      'disclaimerKey': disclaimerKey,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'GoalPlanView',
      'currencyCode': currencyCode,
      'kind': kind.toJson(),
      'title': title,
      'targetMinor': targetMinor,
      'savedMinor': savedMinor,
      'months': months,
      'targetDate': targetDate.toJson(),
      'growthBps': growthBps,
      'monthlyNeededMinor': monthlyNeededMinor,
      'surplusNowMinor': surplusNowMinor,
      'gapMinor': gapMinor,
      'adjustments': adjustments.toJson(
        valueToJson: (v) => v.toJsonForProtocol(),
      ),
      'trimsMinor': trimsMinor,
      'incomeNeededMinor': incomeNeededMinor,
      if (monthsAtCurrentPace != null)
        'monthsAtCurrentPace': monthsAtCurrentPace,
      'pace': pace,
      'workings': workings.toJson(),
      'illustrations': illustrations.toJson(
        valueToJson: (v) => v.toJsonForProtocol(),
      ),
      'spendingQuestions': spendingQuestions.toJson(
        valueToJson: (v) => v.toJsonForProtocol(),
      ),
      'baselineNotes': baselineNotes.toJson(),
      'assumptions': assumptions.toJson(),
      'sources': sources.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'signposts': signposts.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'disclaimerKey': disclaimerKey,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _GoalPlanViewImpl extends GoalPlanView {
  _GoalPlanViewImpl({
    required String currencyCode,
    required _igpbji5o.LifeGoalKind kind,
    required String title,
    required int targetMinor,
    required int savedMinor,
    required int months,
    required DateTime targetDate,
    required int growthBps,
    required int monthlyNeededMinor,
    required int surplusNowMinor,
    required int gapMinor,
    required List<_ibie5dqx.GoalAdjustmentView> adjustments,
    required int trimsMinor,
    required int incomeNeededMinor,
    int? monthsAtCurrentPace,
    required String pace,
    required List<String> workings,
    required List<_in92gehy.GoalIllustrationView> illustrations,
    required List<_i9piiruo.SpendingQuestionView> spendingQuestions,
    required List<String> baselineNotes,
    required List<String> assumptions,
    required List<_i4g25sjx.GoalSourceView> sources,
    required List<_i4g25sjx.GoalSourceView> signposts,
    required String disclaimerKey,
  }) : super._(
         currencyCode: currencyCode,
         kind: kind,
         title: title,
         targetMinor: targetMinor,
         savedMinor: savedMinor,
         months: months,
         targetDate: targetDate,
         growthBps: growthBps,
         monthlyNeededMinor: monthlyNeededMinor,
         surplusNowMinor: surplusNowMinor,
         gapMinor: gapMinor,
         adjustments: adjustments,
         trimsMinor: trimsMinor,
         incomeNeededMinor: incomeNeededMinor,
         monthsAtCurrentPace: monthsAtCurrentPace,
         pace: pace,
         workings: workings,
         illustrations: illustrations,
         spendingQuestions: spendingQuestions,
         baselineNotes: baselineNotes,
         assumptions: assumptions,
         sources: sources,
         signposts: signposts,
         disclaimerKey: disclaimerKey,
       );

  /// Returns a shallow copy of this [GoalPlanView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  GoalPlanView copyWith({
    String? currencyCode,
    _igpbji5o.LifeGoalKind? kind,
    String? title,
    int? targetMinor,
    int? savedMinor,
    int? months,
    DateTime? targetDate,
    int? growthBps,
    int? monthlyNeededMinor,
    int? surplusNowMinor,
    int? gapMinor,
    List<_ibie5dqx.GoalAdjustmentView>? adjustments,
    int? trimsMinor,
    int? incomeNeededMinor,
    Object? monthsAtCurrentPace = _Undefined,
    String? pace,
    List<String>? workings,
    List<_in92gehy.GoalIllustrationView>? illustrations,
    List<_i9piiruo.SpendingQuestionView>? spendingQuestions,
    List<String>? baselineNotes,
    List<String>? assumptions,
    List<_i4g25sjx.GoalSourceView>? sources,
    List<_i4g25sjx.GoalSourceView>? signposts,
    String? disclaimerKey,
  }) {
    return GoalPlanView(
      currencyCode: currencyCode ?? this.currencyCode,
      kind: kind ?? this.kind,
      title: title ?? this.title,
      targetMinor: targetMinor ?? this.targetMinor,
      savedMinor: savedMinor ?? this.savedMinor,
      months: months ?? this.months,
      targetDate: targetDate ?? this.targetDate,
      growthBps: growthBps ?? this.growthBps,
      monthlyNeededMinor: monthlyNeededMinor ?? this.monthlyNeededMinor,
      surplusNowMinor: surplusNowMinor ?? this.surplusNowMinor,
      gapMinor: gapMinor ?? this.gapMinor,
      adjustments:
          adjustments ?? this.adjustments.map((e0) => e0.copyWith()).toList(),
      trimsMinor: trimsMinor ?? this.trimsMinor,
      incomeNeededMinor: incomeNeededMinor ?? this.incomeNeededMinor,
      monthsAtCurrentPace: monthsAtCurrentPace is int?
          ? monthsAtCurrentPace
          : this.monthsAtCurrentPace,
      pace: pace ?? this.pace,
      workings: workings ?? this.workings.map((e0) => e0).toList(),
      illustrations:
          illustrations ??
          this.illustrations.map((e0) => e0.copyWith()).toList(),
      spendingQuestions:
          spendingQuestions ??
          this.spendingQuestions.map((e0) => e0.copyWith()).toList(),
      baselineNotes:
          baselineNotes ?? this.baselineNotes.map((e0) => e0).toList(),
      assumptions: assumptions ?? this.assumptions.map((e0) => e0).toList(),
      sources: sources ?? this.sources.map((e0) => e0.copyWith()).toList(),
      signposts:
          signposts ?? this.signposts.map((e0) => e0.copyWith()).toList(),
      disclaimerKey: disclaimerKey ?? this.disclaimerKey,
    );
  }
}
