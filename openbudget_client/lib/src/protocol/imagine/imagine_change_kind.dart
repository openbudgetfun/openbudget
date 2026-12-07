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

/// What one imagined change does. Matches ImaginedChangeKind in
/// openbudget_core's imagine library.
enum ImagineChangeKind implements _isc.SerializableModel {
  salary,
  raise,
  extraIncome,
  pause,
  newCost,
  lifestyle,
  bigCost;

  static ImagineChangeKind fromJson(String name) {
    switch (name) {
      case 'salary':
        return ImagineChangeKind.salary;
      case 'raise':
        return ImagineChangeKind.raise;
      case 'extraIncome':
        return ImagineChangeKind.extraIncome;
      case 'pause':
        return ImagineChangeKind.pause;
      case 'newCost':
        return ImagineChangeKind.newCost;
      case 'lifestyle':
        return ImagineChangeKind.lifestyle;
      case 'bigCost':
        return ImagineChangeKind.bigCost;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "ImagineChangeKind"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
