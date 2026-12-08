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

/// One readiness condition and how far off it is.
abstract class PlanCheckView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  PlanCheckView._({
    required this.id,
    required this.status,
    this.actual,
    required this.target,
    this.gapMinor,
  });

  factory PlanCheckView({
    required String id,
    required String status,
    int? actual,
    required int target,
    int? gapMinor,
  }) = _PlanCheckViewImpl;

  factory PlanCheckView.fromJson(Map<String, dynamic> jsonSerialization) {
    return PlanCheckView(
      id: jsonSerialization['id'] as String,
      status: jsonSerialization['status'] as String,
      actual: jsonSerialization['actual'] as int?,
      target: jsonSerialization['target'] as int,
      gapMinor: jsonSerialization['gapMinor'] as int?,
    );
  }

  /// cash-for-upfront, buffer-after-purchase, deposit-band, loan-to-income,
  /// payment-share, surplus-after or stressed-surplus.
  String id;

  /// met, notMet or unknown.
  String status;

  /// Money in minor units; loan-to-income in hundredths of a multiple;
  /// payment-share and deposit-band in basis points.
  int? actual;

  int target;

  int? gapMinor;

  /// Returns a shallow copy of this [PlanCheckView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  PlanCheckView copyWith({
    String? id,
    String? status,
    int? actual,
    int? target,
    int? gapMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'PlanCheckView',
      'id': id,
      'status': status,
      if (actual != null) 'actual': actual,
      'target': target,
      if (gapMinor != null) 'gapMinor': gapMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'PlanCheckView',
      'id': id,
      'status': status,
      if (actual != null) 'actual': actual,
      'target': target,
      if (gapMinor != null) 'gapMinor': gapMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _PlanCheckViewImpl extends PlanCheckView {
  _PlanCheckViewImpl({
    required String id,
    required String status,
    int? actual,
    required int target,
    int? gapMinor,
  }) : super._(
         id: id,
         status: status,
         actual: actual,
         target: target,
         gapMinor: gapMinor,
       );

  /// Returns a shallow copy of this [PlanCheckView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  PlanCheckView copyWith({
    String? id,
    String? status,
    Object? actual = _Undefined,
    int? target,
    Object? gapMinor = _Undefined,
  }) {
    return PlanCheckView(
      id: id ?? this.id,
      status: status ?? this.status,
      actual: actual is int? ? actual : this.actual,
      target: target ?? this.target,
      gapMinor: gapMinor is int? ? gapMinor : this.gapMinor,
    );
  }
}
