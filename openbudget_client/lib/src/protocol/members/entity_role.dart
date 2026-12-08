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

/// What a person may do in an entity they belong to.
///
/// The owner is the entity's `ownerId` and is never stored as a member row.
enum EntityRole implements _isc.SerializableModel {
  /// Holds the entity: everything an admin can do, plus deleting it,
  /// changing its base currency, exporting it and managing admins.
  owner,

  /// Moves money, keeps the books and manages editors, accountants and
  /// viewers.
  admin,

  /// Moves money and edits the plan.
  editor,

  /// Reads everything and keeps the books and tax records, but never moves
  /// envelope money.
  accountant,

  /// Reads everything and changes nothing.
  viewer;

  static EntityRole fromJson(String name) {
    switch (name) {
      case 'owner':
        return EntityRole.owner;
      case 'admin':
        return EntityRole.admin;
      case 'editor':
        return EntityRole.editor;
      case 'accountant':
        return EntityRole.accountant;
      case 'viewer':
        return EntityRole.viewer;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "EntityRole"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
