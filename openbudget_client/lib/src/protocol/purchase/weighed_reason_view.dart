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

/// A reason for a purchase and how much it weighs.
abstract class WeighedReasonView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  WeighedReasonView._({
    required this.topic,
    required this.label,
    required this.importance,
    required this.fromPreference,
    this.monthlyValueMinor,
  });

  factory WeighedReasonView({
    required _iblpn7e7.LifePreferenceTopic topic,
    required String label,
    required int importance,
    required bool fromPreference,
    int? monthlyValueMinor,
  }) = _WeighedReasonViewImpl;

  factory WeighedReasonView.fromJson(Map<String, dynamic> jsonSerialization) {
    return WeighedReasonView(
      topic: _iblpn7e7.LifePreferenceTopic.fromJson(
        (jsonSerialization['topic'] as String),
      ),
      label: jsonSerialization['label'] as String,
      importance: jsonSerialization['importance'] as int,
      fromPreference: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['fromPreference'],
      ),
      monthlyValueMinor: jsonSerialization['monthlyValueMinor'] as int?,
    );
  }

  _iblpn7e7.LifePreferenceTopic topic;

  String label;

  int importance;

  bool fromPreference;

  int? monthlyValueMinor;

  /// Returns a shallow copy of this [WeighedReasonView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  WeighedReasonView copyWith({
    _iblpn7e7.LifePreferenceTopic? topic,
    String? label,
    int? importance,
    bool? fromPreference,
    int? monthlyValueMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'WeighedReasonView',
      'topic': topic.toJson(),
      'label': label,
      'importance': importance,
      'fromPreference': fromPreference,
      if (monthlyValueMinor != null) 'monthlyValueMinor': monthlyValueMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'WeighedReasonView',
      'topic': topic.toJson(),
      'label': label,
      'importance': importance,
      'fromPreference': fromPreference,
      if (monthlyValueMinor != null) 'monthlyValueMinor': monthlyValueMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _WeighedReasonViewImpl extends WeighedReasonView {
  _WeighedReasonViewImpl({
    required _iblpn7e7.LifePreferenceTopic topic,
    required String label,
    required int importance,
    required bool fromPreference,
    int? monthlyValueMinor,
  }) : super._(
         topic: topic,
         label: label,
         importance: importance,
         fromPreference: fromPreference,
         monthlyValueMinor: monthlyValueMinor,
       );

  /// Returns a shallow copy of this [WeighedReasonView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  WeighedReasonView copyWith({
    _iblpn7e7.LifePreferenceTopic? topic,
    String? label,
    int? importance,
    bool? fromPreference,
    Object? monthlyValueMinor = _Undefined,
  }) {
    return WeighedReasonView(
      topic: topic ?? this.topic,
      label: label ?? this.label,
      importance: importance ?? this.importance,
      fromPreference: fromPreference ?? this.fromPreference,
      monthlyValueMinor: monthlyValueMinor is int?
          ? monthlyValueMinor
          : this.monthlyValueMinor,
    );
  }
}
