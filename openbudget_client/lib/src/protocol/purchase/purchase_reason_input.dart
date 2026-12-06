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

/// A reason the person gives for a purchase.
abstract class PurchaseReasonInput
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  PurchaseReasonInput._({
    required this.topic,
    required this.label,
    this.monthlyValueMinor,
    this.importance,
  });

  factory PurchaseReasonInput({
    required _iblpn7e7.LifePreferenceTopic topic,
    required String label,
    int? monthlyValueMinor,
    int? importance,
  }) = _PurchaseReasonInputImpl;

  factory PurchaseReasonInput.fromJson(Map<String, dynamic> jsonSerialization) {
    return PurchaseReasonInput(
      topic: _iblpn7e7.LifePreferenceTopic.fromJson(
        (jsonSerialization['topic'] as String),
      ),
      label: jsonSerialization['label'] as String,
      monthlyValueMinor: jsonSerialization['monthlyValueMinor'] as int?,
      importance: jsonSerialization['importance'] as int?,
    );
  }

  _iblpn7e7.LifePreferenceTopic topic;

  String label;

  /// What it is worth to them a month, when they can say.
  int? monthlyValueMinor;

  /// 0 to 5. Null takes their saved preference on the topic.
  int? importance;

  /// Returns a shallow copy of this [PurchaseReasonInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  PurchaseReasonInput copyWith({
    _iblpn7e7.LifePreferenceTopic? topic,
    String? label,
    int? monthlyValueMinor,
    int? importance,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'PurchaseReasonInput',
      'topic': topic.toJson(),
      'label': label,
      if (monthlyValueMinor != null) 'monthlyValueMinor': monthlyValueMinor,
      if (importance != null) 'importance': importance,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'PurchaseReasonInput',
      'topic': topic.toJson(),
      'label': label,
      if (monthlyValueMinor != null) 'monthlyValueMinor': monthlyValueMinor,
      if (importance != null) 'importance': importance,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _PurchaseReasonInputImpl extends PurchaseReasonInput {
  _PurchaseReasonInputImpl({
    required _iblpn7e7.LifePreferenceTopic topic,
    required String label,
    int? monthlyValueMinor,
    int? importance,
  }) : super._(
         topic: topic,
         label: label,
         monthlyValueMinor: monthlyValueMinor,
         importance: importance,
       );

  /// Returns a shallow copy of this [PurchaseReasonInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  PurchaseReasonInput copyWith({
    _iblpn7e7.LifePreferenceTopic? topic,
    String? label,
    Object? monthlyValueMinor = _Undefined,
    Object? importance = _Undefined,
  }) {
    return PurchaseReasonInput(
      topic: topic ?? this.topic,
      label: label ?? this.label,
      monthlyValueMinor: monthlyValueMinor is int?
          ? monthlyValueMinor
          : this.monthlyValueMinor,
      importance: importance is int? ? importance : this.importance,
    );
  }
}
