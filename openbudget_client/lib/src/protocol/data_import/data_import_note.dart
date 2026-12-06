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

/// Something an import left out or changed, said once with a count.
abstract class DataImportNote
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  DataImportNote._({
    required this.code,
    required this.message,
    required this.count,
  });

  factory DataImportNote({
    required String code,
    required String message,
    required int count,
  }) = _DataImportNoteImpl;

  factory DataImportNote.fromJson(Map<String, dynamic> jsonSerialization) {
    return DataImportNote(
      code: jsonSerialization['code'] as String,
      message: jsonSerialization['message'] as String,
      count: jsonSerialization['count'] as int,
    );
  }

  /// Stable code, such as `cardPayments` or `unpairedTransfer`.
  String code;

  /// One plain sentence for the person.
  String message;

  int count;

  /// Returns a shallow copy of this [DataImportNote]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  DataImportNote copyWith({
    String? code,
    String? message,
    int? count,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DataImportNote',
      'code': code,
      'message': message,
      'count': count,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DataImportNote',
      'code': code,
      'message': message,
      'count': count,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _DataImportNoteImpl extends DataImportNote {
  _DataImportNoteImpl({
    required String code,
    required String message,
    required int count,
  }) : super._(
         code: code,
         message: message,
         count: count,
       );

  /// Returns a shallow copy of this [DataImportNote]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  DataImportNote copyWith({
    String? code,
    String? message,
    int? count,
  }) {
    return DataImportNote(
      code: code ?? this.code,
      message: message ?? this.message,
      count: count ?? this.count,
    );
  }
}
