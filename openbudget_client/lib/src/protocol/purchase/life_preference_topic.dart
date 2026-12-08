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

/// What a remembered preference is about.
enum LifePreferenceTopic implements _isc.SerializableModel {
  home,
  travel,
  family,
  work,
  enjoyment,
  security,
  freedom,
  other;

  static LifePreferenceTopic fromJson(String name) {
    switch (name) {
      case 'home':
        return LifePreferenceTopic.home;
      case 'travel':
        return LifePreferenceTopic.travel;
      case 'family':
        return LifePreferenceTopic.family;
      case 'work':
        return LifePreferenceTopic.work;
      case 'enjoyment':
        return LifePreferenceTopic.enjoyment;
      case 'security':
        return LifePreferenceTopic.security;
      case 'freedom':
        return LifePreferenceTopic.freedom;
      case 'other':
        return LifePreferenceTopic.other;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "LifePreferenceTopic"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
