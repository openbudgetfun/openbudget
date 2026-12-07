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

/// What the monthly saving might come to at one FCA projection rate.
abstract class GoalIllustrationView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  GoalIllustrationView._({
    required this.rateBps,
    required this.valueMinor,
  });

  factory GoalIllustrationView({
    required int rateBps,
    required int valueMinor,
  }) = _GoalIllustrationViewImpl;

  factory GoalIllustrationView.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return GoalIllustrationView(
      rateBps: jsonSerialization['rateBps'] as int,
      valueMinor: jsonSerialization['valueMinor'] as int,
    );
  }

  int rateBps;

  int valueMinor;

  /// Returns a shallow copy of this [GoalIllustrationView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  GoalIllustrationView copyWith({
    int? rateBps,
    int? valueMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'GoalIllustrationView',
      'rateBps': rateBps,
      'valueMinor': valueMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'GoalIllustrationView',
      'rateBps': rateBps,
      'valueMinor': valueMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _GoalIllustrationViewImpl extends GoalIllustrationView {
  _GoalIllustrationViewImpl({
    required int rateBps,
    required int valueMinor,
  }) : super._(
         rateBps: rateBps,
         valueMinor: valueMinor,
       );

  /// Returns a shallow copy of this [GoalIllustrationView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  GoalIllustrationView copyWith({
    int? rateBps,
    int? valueMinor,
  }) {
    return GoalIllustrationView(
      rateBps: rateBps ?? this.rateBps,
      valueMinor: valueMinor ?? this.valueMinor,
    );
  }
}
