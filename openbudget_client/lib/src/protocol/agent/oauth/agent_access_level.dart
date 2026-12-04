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

/// How much an outside AI app may do in a person's budgets.
///
/// Each level includes the ones before it: propose can also read, and write
/// can also propose.
enum AgentAccessLevel implements _isc.SerializableModel {
  /// Read budgets, accounts, transactions, reports and guidance.
  read,

  /// Also suggest changes that wait in OpenBudget until the person applies
  /// them.
  propose,

  /// Also make changes directly. Every change is logged against the
  /// connection.
  write;

  static AgentAccessLevel fromJson(String name) {
    switch (name) {
      case 'read':
        return AgentAccessLevel.read;
      case 'propose':
        return AgentAccessLevel.propose;
      case 'write':
        return AgentAccessLevel.write;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "AgentAccessLevel"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
