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

/// Where an import stands.
enum DataImportStatus implements _isc.SerializableModel {
  /// Files are arriving; nothing has been read.
  collecting,

  /// Read and summarised; nothing has been written to the budget.
  previewed,

  /// Being written in steps. Each step commits on its own, so a stopped
  /// import continues where it left off.
  applying,

  /// Everything that could be written was written.
  applied,

  /// A step failed; the error says why. Applying again retries.
  failed,

  /// Thrown away before it was applied. Its files are gone.
  discarded;

  static DataImportStatus fromJson(String name) {
    switch (name) {
      case 'collecting':
        return DataImportStatus.collecting;
      case 'previewed':
        return DataImportStatus.previewed;
      case 'applying':
        return DataImportStatus.applying;
      case 'applied':
        return DataImportStatus.applied;
      case 'failed':
        return DataImportStatus.failed;
      case 'discarded':
        return DataImportStatus.discarded;
      default:
        throw ArgumentError(
          'Value "$name" cannot be converted to "DataImportStatus"',
        );
    }
  }

  @override
  String toJson() => name;

  @override
  String toString() => name;
}
