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

/// Where the connect screen sends the browser after the person decides.
abstract class AgentOAuthDecision
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  AgentOAuthDecision._({required this.redirectUrl});

  factory AgentOAuthDecision({required String redirectUrl}) =
      _AgentOAuthDecisionImpl;

  factory AgentOAuthDecision.fromJson(Map<String, dynamic> jsonSerialization) {
    return AgentOAuthDecision(
      redirectUrl: jsonSerialization['redirectUrl'] as String,
    );
  }

  /// The app's redirect URI with the code or error, state and issuer.
  String redirectUrl;

  /// Returns a shallow copy of this [AgentOAuthDecision]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  AgentOAuthDecision copyWith({String? redirectUrl});
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AgentOAuthDecision',
      'redirectUrl': redirectUrl,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'AgentOAuthDecision',
      'redirectUrl': redirectUrl,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _AgentOAuthDecisionImpl extends AgentOAuthDecision {
  _AgentOAuthDecisionImpl({required String redirectUrl})
    : super._(redirectUrl: redirectUrl);

  /// Returns a shallow copy of this [AgentOAuthDecision]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  AgentOAuthDecision copyWith({String? redirectUrl}) {
    return AgentOAuthDecision(redirectUrl: redirectUrl ?? this.redirectUrl);
  }
}
