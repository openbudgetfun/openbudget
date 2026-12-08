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
import 'package:serverpod/serverpod.dart' as _is;

/// A spending line that would give up money to make room.
abstract class PlanCutView
    implements _is.SerializableModel, _is.ProtocolSerialization {
  PlanCutView._({
    required this.name,
    this.envelopeId,
    required this.monthlyMinor,
    required this.cutMinor,
  });

  factory PlanCutView({
    required String name,
    _is.UuidValue? envelopeId,
    required int monthlyMinor,
    required int cutMinor,
  }) = _PlanCutViewImpl;

  factory PlanCutView.fromJson(Map<String, dynamic> jsonSerialization) {
    return PlanCutView(
      name: jsonSerialization['name'] as String,
      envelopeId: jsonSerialization['envelopeId'] == null
          ? null
          : _is.UuidValueJsonExtension.fromJson(
              jsonSerialization['envelopeId'],
            ),
      monthlyMinor: jsonSerialization['monthlyMinor'] as int,
      cutMinor: jsonSerialization['cutMinor'] as int,
    );
  }

  String name;

  _is.UuidValue? envelopeId;

  int monthlyMinor;

  int cutMinor;

  /// Returns a shallow copy of this [PlanCutView]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  PlanCutView copyWith({
    String? name,
    _is.UuidValue? envelopeId = const _is.$UndefinedUuidValue(),
    int? monthlyMinor,
    int? cutMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'PlanCutView',
      'name': name,
      if (envelopeId != null) 'envelopeId': envelopeId?.toJson(),
      'monthlyMinor': monthlyMinor,
      'cutMinor': cutMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'PlanCutView',
      'name': name,
      if (envelopeId != null) 'envelopeId': envelopeId?.toJson(),
      'monthlyMinor': monthlyMinor,
      'cutMinor': cutMinor,
    };
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _PlanCutViewImpl extends PlanCutView {
  _PlanCutViewImpl({
    required String name,
    _is.UuidValue? envelopeId,
    required int monthlyMinor,
    required int cutMinor,
  }) : super._(
         name: name,
         envelopeId: envelopeId,
         monthlyMinor: monthlyMinor,
         cutMinor: cutMinor,
       );

  /// Returns a shallow copy of this [PlanCutView]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  PlanCutView copyWith({
    String? name,
    _is.UuidValue? envelopeId = const _is.$UndefinedUuidValue(),
    int? monthlyMinor,
    int? cutMinor,
  }) {
    return PlanCutView(
      name: name ?? this.name,
      envelopeId: envelopeId is _is.UndefinedSentinel
          ? this.envelopeId
          : envelopeId,
      monthlyMinor: monthlyMinor ?? this.monthlyMinor,
      cutMinor: cutMinor ?? this.cutMinor,
    );
  }
}
