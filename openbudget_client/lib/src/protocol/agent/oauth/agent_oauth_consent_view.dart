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

import '../../agent/oauth/agent_access_level.dart' as _immzcuh0;

/// What the connect screen shows before the person approves an app.
abstract class AgentOAuthConsentView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  AgentOAuthConsentView._({
    required this.clientName,
    required this.redirectHost,
    required this.loopbackOnly,
    required this.requestedLevel,
    required this.suggestedLevel,
    required this.expiresAt,
  });

  factory AgentOAuthConsentView({
    required String clientName,
    required String redirectHost,
    required bool loopbackOnly,
    required _immzcuh0.AgentAccessLevel requestedLevel,
    required _immzcuh0.AgentAccessLevel suggestedLevel,
    required DateTime expiresAt,
  }) = _AgentOAuthConsentViewImpl;

  factory AgentOAuthConsentView.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return AgentOAuthConsentView(
      clientName: jsonSerialization['clientName'] as String,
      redirectHost: jsonSerialization['redirectHost'] as String,
      loopbackOnly: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['loopbackOnly'],
      ),
      requestedLevel: _immzcuh0.AgentAccessLevel.fromJson(
        (jsonSerialization['requestedLevel'] as String),
      ),
      suggestedLevel: _immzcuh0.AgentAccessLevel.fromJson(
        (jsonSerialization['suggestedLevel'] as String),
      ),
      expiresAt: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['expiresAt'],
      ),
    );
  }

  /// The app's own name for itself. Untrusted: show it with the host.
  String clientName;

  /// The host the person is sent back to, such as claude.ai.
  String redirectHost;

  /// True when the app only redirects to this computer, so any local
  /// program could be claiming its name.
  bool loopbackOnly;

  /// The highest level the app asked for.
  _immzcuh0.AgentAccessLevel requestedLevel;

  /// The level the screen starts on.
  _immzcuh0.AgentAccessLevel suggestedLevel;

  DateTime expiresAt;

  /// Returns a shallow copy of this [AgentOAuthConsentView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  AgentOAuthConsentView copyWith({
    String? clientName,
    String? redirectHost,
    bool? loopbackOnly,
    _immzcuh0.AgentAccessLevel? requestedLevel,
    _immzcuh0.AgentAccessLevel? suggestedLevel,
    DateTime? expiresAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AgentOAuthConsentView',
      'clientName': clientName,
      'redirectHost': redirectHost,
      'loopbackOnly': loopbackOnly,
      'requestedLevel': requestedLevel.toJson(),
      'suggestedLevel': suggestedLevel.toJson(),
      'expiresAt': expiresAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'AgentOAuthConsentView',
      'clientName': clientName,
      'redirectHost': redirectHost,
      'loopbackOnly': loopbackOnly,
      'requestedLevel': requestedLevel.toJson(),
      'suggestedLevel': suggestedLevel.toJson(),
      'expiresAt': expiresAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _AgentOAuthConsentViewImpl extends AgentOAuthConsentView {
  _AgentOAuthConsentViewImpl({
    required String clientName,
    required String redirectHost,
    required bool loopbackOnly,
    required _immzcuh0.AgentAccessLevel requestedLevel,
    required _immzcuh0.AgentAccessLevel suggestedLevel,
    required DateTime expiresAt,
  }) : super._(
         clientName: clientName,
         redirectHost: redirectHost,
         loopbackOnly: loopbackOnly,
         requestedLevel: requestedLevel,
         suggestedLevel: suggestedLevel,
         expiresAt: expiresAt,
       );

  /// Returns a shallow copy of this [AgentOAuthConsentView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  AgentOAuthConsentView copyWith({
    String? clientName,
    String? redirectHost,
    bool? loopbackOnly,
    _immzcuh0.AgentAccessLevel? requestedLevel,
    _immzcuh0.AgentAccessLevel? suggestedLevel,
    DateTime? expiresAt,
  }) {
    return AgentOAuthConsentView(
      clientName: clientName ?? this.clientName,
      redirectHost: redirectHost ?? this.redirectHost,
      loopbackOnly: loopbackOnly ?? this.loopbackOnly,
      requestedLevel: requestedLevel ?? this.requestedLevel,
      suggestedLevel: suggestedLevel ?? this.suggestedLevel,
      expiresAt: expiresAt ?? this.expiresAt,
    );
  }
}
