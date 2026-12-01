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

/// The journal no longer matches the draft the caller reviewed.
abstract class JournalDraftChangedException
    implements
        _isc.SerializableException,
        _isc.SerializableModel,
        _isc.ProtocolSerialization {
  JournalDraftChangedException._({String? message})
    : message =
          message ?? 'The draft changed. Refresh and review it before posting.';

  factory JournalDraftChangedException({String? message}) =
      _JournalDraftChangedExceptionImpl;

  factory JournalDraftChangedException.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return JournalDraftChangedException(
      message: jsonSerialization['message'] as String?,
    );
  }

  String message;

  /// Returns a shallow copy of this [JournalDraftChangedException]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  JournalDraftChangedException copyWith({String? message});
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'JournalDraftChangedException',
      'message': message,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'JournalDraftChangedException',
      'message': message,
    };
  }

  @override
  String toString() {
    return 'JournalDraftChangedException(message: $message)';
  }
}

class _JournalDraftChangedExceptionImpl extends JournalDraftChangedException {
  _JournalDraftChangedExceptionImpl({String? message})
    : super._(message: message);

  /// Returns a shallow copy of this [JournalDraftChangedException]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  JournalDraftChangedException copyWith({String? message}) {
    return JournalDraftChangedException(message: message ?? this.message);
  }
}
