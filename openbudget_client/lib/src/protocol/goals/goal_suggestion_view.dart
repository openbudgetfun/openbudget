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

/// A goal the budget's own spending points to.
abstract class GoalSuggestionView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  GoalSuggestionView._({
    required this.kind,
    required this.reason,
    required this.sentence,
    this.amountMinor,
  });

  factory GoalSuggestionView({
    required _igpbji5o.LifeGoalKind kind,
    required String reason,
    required String sentence,
    int? amountMinor,
  }) = _GoalSuggestionViewImpl;

  factory GoalSuggestionView.fromJson(Map<String, dynamic> jsonSerialization) {
    return GoalSuggestionView(
      kind: _igpbji5o.LifeGoalKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      reason: jsonSerialization['reason'] as String,
      sentence: jsonSerialization['sentence'] as String,
      amountMinor: jsonSerialization['amountMinor'] as int?,
    );
  }

  _igpbji5o.LifeGoalKind kind;

  /// thinSafetyNet, travelSpending, paysRent or spareMoney.
  String reason;

  String sentence;

  /// The monthly amount the sentence is about, in base-currency minor units.
  int? amountMinor;

  /// Returns a shallow copy of this [GoalSuggestionView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  GoalSuggestionView copyWith({
    _igpbji5o.LifeGoalKind? kind,
    String? reason,
    String? sentence,
    int? amountMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'GoalSuggestionView',
      'kind': kind.toJson(),
      'reason': reason,
      'sentence': sentence,
      if (amountMinor != null) 'amountMinor': amountMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'GoalSuggestionView',
      'kind': kind.toJson(),
      'reason': reason,
      'sentence': sentence,
      if (amountMinor != null) 'amountMinor': amountMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _GoalSuggestionViewImpl extends GoalSuggestionView {
  _GoalSuggestionViewImpl({
    required _igpbji5o.LifeGoalKind kind,
    required String reason,
    required String sentence,
    int? amountMinor,
  }) : super._(
         kind: kind,
         reason: reason,
         sentence: sentence,
         amountMinor: amountMinor,
       );

  /// Returns a shallow copy of this [GoalSuggestionView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  GoalSuggestionView copyWith({
    _igpbji5o.LifeGoalKind? kind,
    String? reason,
    String? sentence,
    Object? amountMinor = _Undefined,
  }) {
    return GoalSuggestionView(
      kind: kind ?? this.kind,
      reason: reason ?? this.reason,
      sentence: sentence ?? this.sentence,
      amountMinor: amountMinor is int? ? amountMinor : this.amountMinor,
    );
  }
}
