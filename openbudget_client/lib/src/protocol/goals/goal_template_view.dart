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

import '../goals/goal_input_view.dart' as _i8e27tsx;
import '../goals/life_goal_kind.dart' as _igpbji5o;

/// A built-in goal "Set a new goal" offers.
abstract class GoalTemplateView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  GoalTemplateView._({
    required this.kind,
    required this.title,
    required this.example,
    required this.defaultMonths,
    required this.inputs,
  });

  factory GoalTemplateView({
    required _igpbji5o.LifeGoalKind kind,
    required String title,
    required String example,
    required int defaultMonths,
    required List<_i8e27tsx.GoalInputView> inputs,
  }) = _GoalTemplateViewImpl;

  factory GoalTemplateView.fromJson(Map<String, dynamic> jsonSerialization) {
    return GoalTemplateView(
      kind: _igpbji5o.LifeGoalKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      title: jsonSerialization['title'] as String,
      example: jsonSerialization['example'] as String,
      defaultMonths: jsonSerialization['defaultMonths'] as int,
      inputs: _irkl4crj.Protocol().deserialize<List<_i8e27tsx.GoalInputView>>(
        jsonSerialization['inputs'],
      ),
    );
  }

  _igpbji5o.LifeGoalKind kind;

  String title;

  /// One concrete version, such as "Visit 10 countries this year".
  String example;

  int defaultMonths;

  List<_i8e27tsx.GoalInputView> inputs;

  /// Returns a shallow copy of this [GoalTemplateView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  GoalTemplateView copyWith({
    _igpbji5o.LifeGoalKind? kind,
    String? title,
    String? example,
    int? defaultMonths,
    List<_i8e27tsx.GoalInputView>? inputs,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'GoalTemplateView',
      'kind': kind.toJson(),
      'title': title,
      'example': example,
      'defaultMonths': defaultMonths,
      'inputs': inputs.toJson(valueToJson: (v) => v.toJson()),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'GoalTemplateView',
      'kind': kind.toJson(),
      'title': title,
      'example': example,
      'defaultMonths': defaultMonths,
      'inputs': inputs.toJson(valueToJson: (v) => v.toJsonForProtocol()),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _GoalTemplateViewImpl extends GoalTemplateView {
  _GoalTemplateViewImpl({
    required _igpbji5o.LifeGoalKind kind,
    required String title,
    required String example,
    required int defaultMonths,
    required List<_i8e27tsx.GoalInputView> inputs,
  }) : super._(
         kind: kind,
         title: title,
         example: example,
         defaultMonths: defaultMonths,
         inputs: inputs,
       );

  /// Returns a shallow copy of this [GoalTemplateView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  GoalTemplateView copyWith({
    _igpbji5o.LifeGoalKind? kind,
    String? title,
    String? example,
    int? defaultMonths,
    List<_i8e27tsx.GoalInputView>? inputs,
  }) {
    return GoalTemplateView(
      kind: kind ?? this.kind,
      title: title ?? this.title,
      example: example ?? this.example,
      defaultMonths: defaultMonths ?? this.defaultMonths,
      inputs: inputs ?? this.inputs.map((e0) => e0.copyWith()).toList(),
    );
  }
}
