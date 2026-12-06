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

/// What a life goal is for. Each built-in kind has a template in
/// openbudget_core's goals library.
enum LifeGoalKind implements _isc.SerializableModel {
  travel,
  invest,
  savingsTarget,
  homeForFamily,
  firstHome,
  emergencyFund,
  custom;

  static LifeGoalKind fromJson(String name) {
    switch (name) {
      case 'travel':
        return LifeGoalKind.travel;
      case 'invest':
        return LifeGoalKind.invest;
      case 'savingsTarget':
        return LifeGoalKind.savingsTarget;
      case 'homeForFamily':
        return LifeGoalKind.homeForFamily;
      case 'firstHome':
        return LifeGoalKind.firstHome;
      case 'emergencyFund':
        return LifeGoalKind.emergencyFund;
      case 'custom':
        return LifeGoalKind.custom;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "LifeGoalKind"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
