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

/// One spending line and how much of it could go to the goal.
abstract class GoalAdjustmentView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  GoalAdjustmentView._({
    this.envelopeId,
    required this.name,
    required this.monthlyMinor,
    required this.trimMinor,
    required this.enjoyed,
  });

  factory GoalAdjustmentView({
    _isc.UuidValue? envelopeId,
    required String name,
    required int monthlyMinor,
    required int trimMinor,
    required bool enjoyed,
  }) = _GoalAdjustmentViewImpl;

  factory GoalAdjustmentView.fromJson(Map<String, dynamic> jsonSerialization) {
    return GoalAdjustmentView(
      envelopeId: jsonSerialization['envelopeId'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(
              jsonSerialization['envelopeId'],
            ),
      name: jsonSerialization['name'] as String,
      monthlyMinor: jsonSerialization['monthlyMinor'] as int,
      trimMinor: jsonSerialization['trimMinor'] as int,
      enjoyed: _isc.BoolJsonExtension.fromJson(jsonSerialization['enjoyed']),
    );
  }

  _isc.UuidValue? envelopeId;

  String name;

  int monthlyMinor;

  int trimMinor;

  /// True when the person said they enjoy it, so it was asked last.
  bool enjoyed;

  /// Returns a shallow copy of this [GoalAdjustmentView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  GoalAdjustmentView copyWith({
    _isc.UuidValue? envelopeId = const _isc.$UndefinedUuidValue(),
    String? name,
    int? monthlyMinor,
    int? trimMinor,
    bool? enjoyed,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'GoalAdjustmentView',
      if (envelopeId != null) 'envelopeId': envelopeId?.toJson(),
      'name': name,
      'monthlyMinor': monthlyMinor,
      'trimMinor': trimMinor,
      'enjoyed': enjoyed,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'GoalAdjustmentView',
      if (envelopeId != null) 'envelopeId': envelopeId?.toJson(),
      'name': name,
      'monthlyMinor': monthlyMinor,
      'trimMinor': trimMinor,
      'enjoyed': enjoyed,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _GoalAdjustmentViewImpl extends GoalAdjustmentView {
  _GoalAdjustmentViewImpl({
    _isc.UuidValue? envelopeId,
    required String name,
    required int monthlyMinor,
    required int trimMinor,
    required bool enjoyed,
  }) : super._(
         envelopeId: envelopeId,
         name: name,
         monthlyMinor: monthlyMinor,
         trimMinor: trimMinor,
         enjoyed: enjoyed,
       );

  /// Returns a shallow copy of this [GoalAdjustmentView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  GoalAdjustmentView copyWith({
    _isc.UuidValue? envelopeId = const _isc.$UndefinedUuidValue(),
    String? name,
    int? monthlyMinor,
    int? trimMinor,
    bool? enjoyed,
  }) {
    return GoalAdjustmentView(
      envelopeId: envelopeId is _isc.UndefinedSentinel
          ? this.envelopeId
          : envelopeId,
      name: name ?? this.name,
      monthlyMinor: monthlyMinor ?? this.monthlyMinor,
      trimMinor: trimMinor ?? this.trimMinor,
      enjoyed: enjoyed ?? this.enjoyed,
    );
  }
}
