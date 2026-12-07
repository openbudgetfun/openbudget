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

import '../goals/goal_suggestion_view.dart' as _ibz8xacm;
import '../goals/goal_template_view.dart' as _iwzjbzd0;

/// What "Set a new goal" opens with: every template and the goals the
/// person's spending points to.
abstract class GoalStartView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  GoalStartView._({
    required this.currencyCode,
    required this.templates,
    required this.suggestions,
    required this.essentialsMonthlyMinor,
  });

  factory GoalStartView({
    required String currencyCode,
    required List<_iwzjbzd0.GoalTemplateView> templates,
    required List<_ibz8xacm.GoalSuggestionView> suggestions,
    required int essentialsMonthlyMinor,
  }) = _GoalStartViewImpl;

  factory GoalStartView.fromJson(Map<String, dynamic> jsonSerialization) {
    return GoalStartView(
      currencyCode: jsonSerialization['currencyCode'] as String,
      templates: _irkl4crj.Protocol()
          .deserialize<List<_iwzjbzd0.GoalTemplateView>>(
            jsonSerialization['templates'],
          ),
      suggestions: _irkl4crj.Protocol()
          .deserialize<List<_ibz8xacm.GoalSuggestionView>>(
            jsonSerialization['suggestions'],
          ),
      essentialsMonthlyMinor:
          jsonSerialization['essentialsMonthlyMinor'] as int,
    );
  }

  String currencyCode;

  List<_iwzjbzd0.GoalTemplateView> templates;

  List<_ibz8xacm.GoalSuggestionView> suggestions;

  /// Bills and needs a month, for the safety-net template.
  int essentialsMonthlyMinor;

  /// Returns a shallow copy of this [GoalStartView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  GoalStartView copyWith({
    String? currencyCode,
    List<_iwzjbzd0.GoalTemplateView>? templates,
    List<_ibz8xacm.GoalSuggestionView>? suggestions,
    int? essentialsMonthlyMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'GoalStartView',
      'currencyCode': currencyCode,
      'templates': templates.toJson(valueToJson: (v) => v.toJson()),
      'suggestions': suggestions.toJson(valueToJson: (v) => v.toJson()),
      'essentialsMonthlyMinor': essentialsMonthlyMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'GoalStartView',
      'currencyCode': currencyCode,
      'templates': templates.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'suggestions': suggestions.toJson(
        valueToJson: (v) => v.toJsonForProtocol(),
      ),
      'essentialsMonthlyMinor': essentialsMonthlyMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _GoalStartViewImpl extends GoalStartView {
  _GoalStartViewImpl({
    required String currencyCode,
    required List<_iwzjbzd0.GoalTemplateView> templates,
    required List<_ibz8xacm.GoalSuggestionView> suggestions,
    required int essentialsMonthlyMinor,
  }) : super._(
         currencyCode: currencyCode,
         templates: templates,
         suggestions: suggestions,
         essentialsMonthlyMinor: essentialsMonthlyMinor,
       );

  /// Returns a shallow copy of this [GoalStartView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  GoalStartView copyWith({
    String? currencyCode,
    List<_iwzjbzd0.GoalTemplateView>? templates,
    List<_ibz8xacm.GoalSuggestionView>? suggestions,
    int? essentialsMonthlyMinor,
  }) {
    return GoalStartView(
      currencyCode: currencyCode ?? this.currencyCode,
      templates:
          templates ?? this.templates.map((e0) => e0.copyWith()).toList(),
      suggestions:
          suggestions ?? this.suggestions.map((e0) => e0.copyWith()).toList(),
      essentialsMonthlyMinor:
          essentialsMonthlyMinor ?? this.essentialsMonthlyMinor,
    );
  }
}
