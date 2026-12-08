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

import '../data_import/ynab_plan_choice.dart' as _ibyw80m7;

/// The YNAB plans a personal access token can read, or why none could be
/// read. The app shows [error] as it is: the client does not copy server
/// exception text.
abstract class YnabPlanList
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  YnabPlanList._({
    required this.plans,
    this.error,
  });

  factory YnabPlanList({
    required List<_ibyw80m7.YnabPlanChoice> plans,
    String? error,
  }) = _YnabPlanListImpl;

  factory YnabPlanList.fromJson(Map<String, dynamic> jsonSerialization) {
    return YnabPlanList(
      plans: _irkl4crj.Protocol().deserialize<List<_ibyw80m7.YnabPlanChoice>>(
        jsonSerialization['plans'],
      ),
      error: jsonSerialization['error'] as String?,
    );
  }

  List<_ibyw80m7.YnabPlanChoice> plans;

  /// Why YNAB could not be read, in one sentence for the person.
  String? error;

  /// Returns a shallow copy of this [YnabPlanList]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  YnabPlanList copyWith({
    List<_ibyw80m7.YnabPlanChoice>? plans,
    String? error,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'YnabPlanList',
      'plans': plans.toJson(valueToJson: (v) => v.toJson()),
      if (error != null) 'error': error,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'YnabPlanList',
      'plans': plans.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      if (error != null) 'error': error,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _YnabPlanListImpl extends YnabPlanList {
  _YnabPlanListImpl({
    required List<_ibyw80m7.YnabPlanChoice> plans,
    String? error,
  }) : super._(
         plans: plans,
         error: error,
       );

  /// Returns a shallow copy of this [YnabPlanList]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  YnabPlanList copyWith({
    List<_ibyw80m7.YnabPlanChoice>? plans,
    Object? error = _Undefined,
  }) {
    return YnabPlanList(
      plans: plans ?? this.plans.map((e0) => e0.copyWith()).toList(),
      error: error is String? ? error : this.error,
    );
  }
}
